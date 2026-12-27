//! Series data/coordinate queries mirroring the reference series API (`price_to_coordinate`,
//! `data_by_index`, `bars_in_logical_range`, ...). Extracted from `lib.rs`.

use super::*;

const MAX_AREA_BRUSH_RANGES: usize = 64;

impl ChartEngine {
    /// Select one standard price format for a pane price scale. Every live series on the scale
    /// takes it now, price-kind series that join the scale later adopt it, and every
    /// engine-built price label on the scale (trading, alert, drawing) formats through it.
    pub fn set_price_format_for_scale(
        &mut self,
        pane: usize,
        target: PriceScaleTarget,
        precision: u32,
        min_move: f64,
    ) -> bool {
        if !min_move.is_finite() || min_move <= 0.0 {
            return false;
        }
        let Some(entry) = self
            .panes
            .get_mut(pane)
            .filter(|entry| entry.scale(target).is_some())
        else {
            return false;
        };
        let format = ScalePriceFormat {
            precision: precision.min(15),
            min_move,
        };
        entry.set_explicit_price_format(target, Some(format));
        for series in self.series.iter_mut() {
            if !series.removed && series.pane_index == pane && series.price_scale_target == target {
                series.price_format.kind = PriceFormatKind::Price;
                series.price_format.precision = format.precision;
                series.price_format.min_move = format.min_move;
                series.price_format.increment = None;
                series.price_format.rounding = TickRounding::HalfAwayFromZero;
                series.price_format.tick_table = None;
                series.price_format.formatter = None;
            }
        }
        self.invalidate_frame_all();
        true
    }

    /// A price-kind series bound to a scale with a selected format takes that format. Volume,
    /// percent and custom formats are the series' own and stay untouched.
    pub(crate) fn adopt_scale_price_format(&mut self, id: SeriesId) {
        let Some((pane, target)) = self
            .series_entry(id)
            .map(|series| (series.pane_index, series.price_scale_target))
        else {
            return;
        };
        let Some(format) = self
            .panes
            .get(pane)
            .and_then(|entry| entry.explicit_price_format(target))
        else {
            return;
        };
        if let Some(series) = self.series_entry_mut(id)
            && series.price_format.kind == PriceFormatKind::Price
        {
            series.price_format.precision = format.precision;
            series.price_format.min_move = format.min_move;
            series.price_format.increment = None;
            series.price_format.rounding = TickRounding::HalfAwayFromZero;
            series.price_format.tick_table = None;
            series.price_format.formatter = None;
        }
    }

    /// Install transient brush styling on an ordinary Area series. Canonical data and all ordinary
    /// series behavior stay on the built-in Area path; an empty/absent interaction clears this state.
    pub fn set_area_brush_state(
        &mut self,
        id: SeriesId,
        outside: BrushStyle,
        ranges: Vec<BrushRange>,
    ) -> bool {
        let Some(series) = self.series.presentation_mut(|series| {
            series.id == id && !series.removed && series.kind == SeriesKind::Area
        }) else {
            return false;
        };
        if ranges.len() > MAX_AREA_BRUSH_RANGES
            || !outside.line_width.is_finite()
            || outside.line_width <= 0.0
            || ranges.iter().any(|range| {
                !range.from.is_finite()
                    || !range.to.is_finite()
                    || !range.style.line_width.is_finite()
                    || range.style.line_width <= 0.0
            })
        {
            return false;
        }
        series.area_brush = Some(AreaBrushState { outside, ranges });
        // Brush styling is presentation inside this series' geometry only; it never changes
        // layout, autoscale, grid, axes, or any other layer, so a drag rebuilds one series.
        self.invalidate_frame_series_geometry(id);
        true
    }

    /// Engine-owned default brush styles for an Area series, derived from its rendered stroke,
    /// its line width, and the canonical area-fill strength. Hosts override individual fields.
    pub fn area_brush_defaults(&self, id: SeriesId) -> Option<AreaBrushDefaults> {
        self.series
            .iter()
            .find(|series| series.id == id && !series.removed && series.kind == SeriesKind::Area)
            .map(|series| {
                crate::frame::area_brush_defaults(
                    series,
                    self.market_colors(),
                    self.surface_theme(),
                )
            })
    }

    pub fn clear_area_brush_state(&mut self, id: SeriesId) -> bool {
        let Some(series) = self
            .series
            .presentation_mut(|series| series.id == id && !series.removed)
        else {
            return false;
        };
        let changed = series.area_brush.take().is_some();
        if changed {
            self.invalidate_frame_series_geometry(id);
        }
        true
    }

    /// A unified value snapshot for every live series. `None` selects each engine-owned series' own
    /// latest non-whitespace row; `Some(index)` performs an exact merged-logical lookup and never
    /// borrows a neighboring value. Custom-series values are host-produced, so only their last
    /// recorded frame value is available in latest mode. The query retains only its result and does
    /// not copy series history.
    pub fn value_snapshot(&self, logical_index: Option<i64>) -> Vec<SeriesValueSnapshot> {
        self.series_order
            .iter()
            .filter_map(|&id| self.series_value_snapshot(id, logical_index))
            .collect()
    }

    fn series_value_snapshot(
        &self,
        id: SeriesId,
        requested_index: Option<i64>,
    ) -> Option<SeriesValueSnapshot> {
        let series = self.series_entry(id)?;
        let feature_kind = self.feature_series_kind(id);
        let price_scale_id = self
            .price_scale_id_for_target(series.pane_index, series.price_scale_target)
            .unwrap_or("")
            .to_string();
        let mut snapshot = SeriesValueSnapshot {
            series_id: id,
            kind: series.kind,
            feature_kind,
            pane_index: series.pane_index,
            price_scale_id,
            logical_index: requested_index,
            time: requested_index
                .and_then(|index| usize::try_from(index).ok())
                .and_then(|index| self.axis_time_key_at(index)),
            open: None,
            high: None,
            low: None,
            close: None,
            value: None,
            previous_value: None,
            formatted_open: None,
            formatted_high: None,
            formatted_low: None,
            formatted_close: None,
            formatted_value: None,
            formatted_previous_value: None,
        };

        if series.kind == SeriesKind::Custom {
            if requested_index.is_none() {
                let latest = series
                    .custom_frame
                    .last
                    .filter(|last| last.value.is_finite());
                if let Some(latest) = latest {
                    snapshot.logical_index = self
                        .data
                        .merged_times()
                        .binary_search(&latest.time)
                        .ok()
                        .and_then(|index| i64::try_from(index).ok());
                    snapshot.time = Some(latest.time);
                    snapshot.value = Some(latest.value);
                    snapshot.formatted_value =
                        Some(self.format_series_resolved(series, latest.value));
                }
            }
            return Some(snapshot);
        }

        let plot = self.data.plot(id);
        let row = match requested_index {
            Some(index) => plot
                .search(series.data_index(index), MismatchDirection::None)
                .filter(|&row| !plot.is_whitespace_row(row)),
            None => plot.last_non_whitespace_row(TimePointIndex::MAX),
        };
        let Some(row) = row else {
            return Some(snapshot);
        };
        // The slot the row is drawn at, which a displaced series moves away from its data index.
        let slot = plot.index_at(row)? + i64::from(series.bar_offset);
        snapshot.logical_index = Some(slot);
        snapshot.time = self.axis_time_key_at_logical(slot);

        let format = |value: f64| {
            value
                .is_finite()
                .then(|| self.format_series_resolved(series, value))
        };
        let close = plot.value_at(row, PlotValueIndex::Close);
        if matches!(
            series.kind,
            SeriesKind::Candlestick | SeriesKind::Bar | SeriesKind::Footprint | SeriesKind::Tpo
        ) {
            let open = plot.value_at(row, PlotValueIndex::Open);
            let high = plot.value_at(row, PlotValueIndex::High);
            let low = plot.value_at(row, PlotValueIndex::Low);
            snapshot.open = open.is_finite().then_some(open);
            snapshot.high = high.is_finite().then_some(high);
            snapshot.low = low.is_finite().then_some(low);
            snapshot.close = close.is_finite().then_some(close);
            snapshot.formatted_open = format(open);
            snapshot.formatted_high = format(high);
            snapshot.formatted_low = format(low);
            snapshot.formatted_close = format(close);
        } else {
            snapshot.value = close.is_finite().then_some(close);
            snapshot.formatted_value = format(close);
            // An HLC area has a real range beside its close value.
            if feature_kind == Some(FeatureSeriesKind::HlcArea) {
                let high = plot.value_at(row, PlotValueIndex::High);
                let low = plot.value_at(row, PlotValueIndex::Low);
                snapshot.high = high.is_finite().then_some(high);
                snapshot.low = low.is_finite().then_some(low);
                snapshot.close = snapshot.value;
                snapshot.formatted_high = format(high);
                snapshot.formatted_low = format(low);
                snapshot.formatted_close = format(close);
            }
        }
        if let Some(previous_row) = plot.last_non_whitespace_row_before(row) {
            let previous = plot.value_at(previous_row, PlotValueIndex::Close);
            snapshot.previous_value = previous.is_finite().then_some(previous);
            snapshot.formatted_previous_value = format(previous);
        }
        Some(snapshot)
    }

    pub fn series_price_to_coordinate(&self, id: SeriesId, price: f64) -> Option<f64> {
        if !price.is_finite() {
            return None;
        }
        let (pane, target) = self.series_price_scale(id)?;
        let scale = self.price_scale_for(pane, target)?;
        if scale.is_empty() {
            return None;
        }
        let base = self.visible_series_base_value(id)?;
        Some(scale.price_to_coordinate(price, base))
    }

    pub fn series_coordinate_to_price(&self, id: SeriesId, coordinate: f64) -> Option<f64> {
        if !coordinate.is_finite() {
            return None;
        }
        let (pane, target) = self.series_price_scale(id)?;
        let scale = self.price_scale_for(pane, target)?;
        if scale.is_empty() {
            return None;
        }
        let base = self.visible_series_base_value(id)?;
        Some(scale.coordinate_to_price(coordinate, base))
    }

    pub fn series_kind(&self, id: SeriesId) -> Option<SeriesKind> {
        self.series
            .iter()
            .find(|series| series.id == id && !series.removed)
            .map(|series| series.kind)
    }

    /// Apply a per-series `priceFormat` JSON patch (reference `series.applyOptions({ priceFormat })`):
    /// `{"type":"price"|"volume"|"percent"|"custom", "precision"?, "min_move"?,
    ///   "increment"?:{"numerator":u64,"denominator":u64}, "rounding"?}` (`minMove` accepted as an
    /// alias). Absent keys keep their current values (reference merge semantics). Validation is
    /// atomic: malformed or out-of-range fields leave series state unchanged.
    pub fn series_apply_price_format_checked(
        &mut self,
        id: SeriesId,
        json: &str,
    ) -> Result<(), ChartError> {
        self.price_format_patch(Some(id), json)
    }

    /// Whether [`Self::series_apply_price_format_checked`] would accept `json`, so a caller can
    /// reject a new series' options before creating it. Changes nothing.
    pub fn check_price_format_json(&mut self, json: &str) -> Result<(), ChartError> {
        self.price_format_patch(None, json)
    }

    /// Validate a `priceFormat` patch and, when a series is named, apply it.
    fn price_format_patch(&mut self, id: Option<SeriesId>, json: &str) -> Result<(), ChartError> {
        let serde_json::Value::Object(patch) = serde_json::from_str::<serde_json::Value>(json)
            .map_err(|_| {
                ChartError::new(ErrorCode::InvalidOptions, "price_format must be valid JSON")
            })?
        else {
            return Err(ChartError::new(
                ErrorCode::InvalidOptions,
                "price_format must be a JSON object",
            ));
        };
        if id.is_some_and(|id| !self.series.iter().any(|s| s.id == id && !s.removed)) {
            return Err(ChartError::new(
                ErrorCode::InvalidHandle,
                "unknown or removed series id",
            ));
        }
        let kind_str = patch
            .get("type")
            .and_then(serde_json::Value::as_str)
            .ok_or_else(|| {
                ChartError::new(ErrorCode::InvalidOptions, "price_format.type is required")
            })?;
        let kind = match kind_str {
            "price" => PriceFormatKind::Price,
            "volume" => PriceFormatKind::Volume,
            "percent" => PriceFormatKind::Percent,
            "fractional" => PriceFormatKind::Fractional,
            "custom" => PriceFormatKind::Custom,
            _ => {
                return Err(ChartError::new(
                    ErrorCode::InvalidOptions,
                    format!("unsupported price_format.type '{kind_str}'"),
                ));
            }
        };
        let parsed_precision = match patch.get("precision") {
            None | Some(serde_json::Value::Null) => None,
            Some(v) => {
                let p = v.as_u64().ok_or_else(|| {
                    ChartError::new(
                        ErrorCode::InvalidOptions,
                        "price_format.precision must be a non-negative integer",
                    )
                })?;
                if p > 15 {
                    return Err(ChartError::new(
                        ErrorCode::InvalidOptions,
                        "price_format.precision must be in 0..=15",
                    ));
                }
                Some(p as u32)
            }
        };
        let parsed_min_move = match patch.get("min_move").or_else(|| patch.get("minMove")) {
            None | Some(serde_json::Value::Null) => None,
            Some(v) => {
                let mv = v.as_f64().ok_or_else(|| {
                    ChartError::new(
                        ErrorCode::InvalidOptions,
                        "price_format.min_move must be a finite positive number",
                    )
                })?;
                if !mv.is_finite() || mv <= 0.0 || PriceIncrement::from_decimal(mv).is_none() {
                    return Err(ChartError::new(
                        ErrorCode::InvalidOptions,
                        "price_format.min_move must be a finite positive representable increment",
                    ));
                }
                Some(mv)
            }
        };
        let parsed_increment = match patch.get("increment") {
            None | Some(serde_json::Value::Null) => None,
            Some(serde_json::Value::Object(obj)) => {
                let num = obj
                    .get("numerator")
                    .and_then(serde_json::Value::as_u64)
                    .ok_or_else(|| {
                        ChartError::new(
                            ErrorCode::InvalidOptions,
                            "price_format.increment.numerator must be a positive integer",
                        )
                    })?;
                let den = obj
                    .get("denominator")
                    .and_then(serde_json::Value::as_u64)
                    .ok_or_else(|| {
                        ChartError::new(
                            ErrorCode::InvalidOptions,
                            "price_format.increment.denominator must be a positive integer",
                        )
                    })?;
                let inc = PriceIncrement::rational(num, den).ok_or_else(|| {
                    ChartError::new(
                        ErrorCode::InvalidOptions,
                        "price_format.increment must be a positive rational with denominator <= 10^15",
                    )
                })?;
                Some(inc)
            }
            Some(_) => {
                return Err(ChartError::new(
                    ErrorCode::InvalidOptions,
                    "price_format.increment must be { numerator, denominator }",
                ));
            }
        };
        let parsed_rounding = match patch.get("rounding") {
            None | Some(serde_json::Value::Null) => None,
            Some(v) => {
                let name = v.as_str().ok_or_else(|| {
                    ChartError::new(
                        ErrorCode::InvalidOptions,
                        "price_format.rounding must be a string",
                    )
                })?;
                let mode = TickRounding::parse(name).ok_or_else(|| {
                    ChartError::new(
                        ErrorCode::InvalidOptions,
                        format!("unsupported price_format.rounding '{name}'"),
                    )
                })?;
                Some(mode)
            }
        };
        let parsed_denominator = match patch.get("denominator") {
            None | Some(serde_json::Value::Null) => None,
            Some(v) => {
                let d = v.as_u64().ok_or_else(|| {
                    ChartError::new(
                        ErrorCode::InvalidOptions,
                        "price_format.denominator must be an integer in 2..=1024",
                    )
                })?;
                if !(2..=u64::from(MAX_FRACTIONAL_DENOMINATOR)).contains(&d) {
                    return Err(ChartError::new(
                        ErrorCode::InvalidOptions,
                        "price_format.denominator must be in 2..=1024",
                    ));
                }
                Some(d as u32)
            }
        };
        let parsed_style = match patch.get("style") {
            None | Some(serde_json::Value::Null) => None,
            Some(v) => {
                let name = v.as_str().ok_or_else(|| {
                    ChartError::new(
                        ErrorCode::InvalidOptions,
                        "price_format.style must be 'slash' or 'quote'",
                    )
                })?;
                let style = FractionalStyle::parse(name).ok_or_else(|| {
                    ChartError::new(
                        ErrorCode::InvalidOptions,
                        format!("unsupported price_format.style '{name}'"),
                    )
                })?;
                Some(style)
            }
        };

        enum TickTablePatch {
            Keep,
            Clear,
            Set(TickTable),
        }
        let parsed_tick_table = match patch.get("tick_table") {
            None => TickTablePatch::Keep,
            Some(serde_json::Value::Null) => TickTablePatch::Clear,
            Some(serde_json::Value::Array(items)) => {
                if items.is_empty() || items.len() > MAX_TICK_TABLE_TIERS {
                    return Err(ChartError::new(
                        ErrorCode::InvalidOptions,
                        format!(
                            "price_format.tick_table must contain 1..={MAX_TICK_TABLE_TIERS} tiers"
                        ),
                    ));
                }
                let mut tiers = Vec::with_capacity(items.len());
                for (index, item) in items.iter().enumerate() {
                    let obj = item.as_object().ok_or_else(|| {
                        ChartError::new(
                            ErrorCode::InvalidOptions,
                            format!("price_format.tick_table[{index}] must be an object"),
                        )
                    })?;
                    let min_price = obj
                        .get("min_price")
                        .and_then(serde_json::Value::as_f64)
                        .filter(|v| v.is_finite())
                        .ok_or_else(|| {
                            ChartError::new(
                                ErrorCode::InvalidOptions,
                                format!(
                                    "price_format.tick_table[{index}].min_price must be a finite number"
                                ),
                            )
                        })?;
                    let tier_inc = match obj.get("increment") {
                        None | Some(serde_json::Value::Null) => None,
                        Some(serde_json::Value::Object(inc_obj)) => {
                            let num = inc_obj
                                .get("numerator")
                                .and_then(serde_json::Value::as_u64)
                                .ok_or_else(|| {
                                    ChartError::new(
                                        ErrorCode::InvalidOptions,
                                        format!(
                                            "price_format.tick_table[{index}].increment.numerator must be a positive integer"
                                        ),
                                    )
                                })?;
                            let den = inc_obj
                                .get("denominator")
                                .and_then(serde_json::Value::as_u64)
                                .ok_or_else(|| {
                                    ChartError::new(
                                        ErrorCode::InvalidOptions,
                                        format!(
                                            "price_format.tick_table[{index}].increment.denominator must be a positive integer"
                                        ),
                                    )
                                })?;
                            let inc = PriceIncrement::rational(num, den).ok_or_else(|| {
                                ChartError::new(
                                    ErrorCode::InvalidOptions,
                                    format!(
                                        "price_format.tick_table[{index}].increment must be a positive rational with denominator <= 10^15"
                                    ),
                                )
                            })?;
                            Some(inc)
                        }
                        Some(_) => {
                            return Err(ChartError::new(
                                ErrorCode::InvalidOptions,
                                format!(
                                    "price_format.tick_table[{index}].increment must be {{ numerator, denominator }}"
                                ),
                            ));
                        }
                    };
                    let tier_mv = match obj.get("min_move") {
                        None | Some(serde_json::Value::Null) => None,
                        Some(v) => {
                            let mv = v.as_f64().ok_or_else(|| {
                                ChartError::new(
                                    ErrorCode::InvalidOptions,
                                    format!(
                                        "price_format.tick_table[{index}].min_move must be a finite positive number"
                                    ),
                                )
                            })?;
                            let inc = PriceIncrement::from_decimal(mv).ok_or_else(|| {
                                ChartError::new(
                                    ErrorCode::InvalidOptions,
                                    format!(
                                        "price_format.tick_table[{index}].min_move must be a finite positive representable increment"
                                    ),
                                )
                            })?;
                            Some(inc)
                        }
                    };
                    let increment = tier_inc.or(tier_mv).ok_or_else(|| {
                        ChartError::new(
                            ErrorCode::InvalidOptions,
                            format!(
                                "price_format.tick_table[{index}] requires min_move or increment"
                            ),
                        )
                    })?;
                    let precision = match obj.get("precision") {
                        None | Some(serde_json::Value::Null) => None,
                        Some(v) => {
                            let p = v.as_u64().ok_or_else(|| {
                                ChartError::new(
                                    ErrorCode::InvalidOptions,
                                    format!(
                                        "price_format.tick_table[{index}].precision must be an integer in 0..=15"
                                    ),
                                )
                            })?;
                            if p > 15 {
                                return Err(ChartError::new(
                                    ErrorCode::InvalidOptions,
                                    format!(
                                        "price_format.tick_table[{index}].precision must be <= 15"
                                    ),
                                ));
                            }
                            Some(p as u32)
                        }
                    };
                    tiers.push(TickTableTier {
                        min_price,
                        increment,
                        precision,
                    });
                }
                let table = TickTable::new(tiers).ok_or_else(|| {
                    ChartError::new(
                        ErrorCode::InvalidOptions,
                        "price_format.tick_table min_price values must be finite and strictly ascending",
                    )
                })?;
                TickTablePatch::Set(table)
            }
            Some(_) => {
                return Err(ChartError::new(
                    ErrorCode::InvalidOptions,
                    "price_format.tick_table must be an array of tiers or null",
                ));
            }
        };

        let Some(id) = id else {
            return Ok(());
        };
        let s = self
            .series
            .iter_mut()
            .find(|s| s.id == id && !s.removed)
            .expect("validated live series");
        if let Some(precision) = parsed_precision {
            s.price_format.precision = precision;
        }
        if let Some(denominator) = parsed_denominator {
            s.price_format.fractional_denominator = denominator;
        } else if kind == PriceFormatKind::Fractional {
            let inferred =
                parsed_increment.or_else(|| parsed_min_move.and_then(PriceIncrement::from_decimal));
            if let Some(inc) = inferred
                && (2..=u64::from(MAX_FRACTIONAL_DENOMINATOR)).contains(&inc.denominator())
            {
                s.price_format.fractional_denominator = inc.denominator() as u32;
            }
        }
        if let Some(style) = parsed_style {
            s.price_format.fractional_style = style;
        }
        if let Some(inc) = parsed_increment {
            s.price_format.increment = Some(inc);
            s.price_format.min_move = inc.as_f64();
        } else if let Some(min_move) = parsed_min_move {
            s.price_format.increment = None;
            s.price_format.min_move = min_move;
        } else if kind == PriceFormatKind::Fractional
            && !matches!(parsed_tick_table, TickTablePatch::Set(_))
        {
            let inc = PriceIncrement::rational(1, u64::from(s.price_format.fractional_denominator))
                .expect("validated fractional denominator");
            s.price_format.increment = Some(inc);
            s.price_format.min_move = inc.as_f64();
        }
        match parsed_tick_table {
            TickTablePatch::Set(table) => {
                s.price_format.min_move = table.min_increment().as_f64();
                s.price_format.increment = None;
                s.price_format.tick_table = Some(table);
            }
            TickTablePatch::Clear => {
                s.price_format.tick_table = None;
            }
            TickTablePatch::Keep => {
                if parsed_increment.is_some()
                    || parsed_min_move.is_some()
                    || (kind == PriceFormatKind::Fractional && parsed_denominator.is_some())
                {
                    s.price_format.tick_table = None;
                }
            }
        }
        if let Some(rounding) = parsed_rounding {
            s.price_format.rounding = rounding;
        }
        s.price_format.kind = kind;
        if kind != PriceFormatKind::Custom {
            s.price_format.formatter = None;
        }
        self.invalidate_frame_all();
        Ok(())
    }

    /// Boolean wrapper over [`Self::series_apply_price_format_checked`].
    pub fn series_apply_price_format_json(&mut self, id: SeriesId, json: &str) -> bool {
        self.series_apply_price_format_checked(id, json).is_ok()
    }

    /// Install the host formatter fn for a custom price format (reference
    /// `priceFormat: {type:'custom', formatter}`): switches the series to
    /// [`PriceFormatKind::Custom`], keeping its precision/min_move. A `None` return from the
    /// callback falls back to the built-in price formatter. Returns false for an
    /// unknown/removed id.
    pub fn set_series_price_formatter(&mut self, id: SeriesId, f: PriceFormatterFn) -> bool {
        let Some(s) = self.series.iter_mut().find(|s| s.id == id && !s.removed) else {
            return false;
        };
        s.price_format.kind = PriceFormatKind::Custom;
        s.price_format.formatter = Some(f);
        self.invalidate_frame_all();
        true
    }

    /// Reconstruct the series' current options as a snake_case JSON object (TS
    /// `series_options` field names). Unset color overrides serialize as `""` — the
    /// follow-body/engine-default state the setters already accept. Every color slot is
    /// stored as a verbatim CSS string and returned exactly as applied (reference `options()`
    /// parity); unparseable strings fall back to their default at render time. `None` for
    /// an unknown or removed series.
    pub fn series_options_json(&self, id: SeriesId) -> Option<String> {
        let s = self.series.iter().find(|s| s.id == id && !s.removed)?;
        // Verbatim CSS color slots (reference stores the applied string): `""` when unset.
        let verbatim = |value: &Option<String>| value.clone().unwrap_or_default();
        let line_type = match s.line_type {
            LineType::WithSteps => "stepped",
            LineType::StepBefore => "step_before",
            LineType::StepMiddle => "step_middle",
            LineType::Curved => "curved",
            LineType::Monotone => "monotone",
            LineType::Natural => "natural",
            LineType::Simple => "simple",
        };
        let price_scale_id = self
            .panes
            .get(s.pane_index)
            .and_then(|pane| pane.public_id_for_target(s.price_scale_target))
            .unwrap_or("right");
        // reference PriceFormat wire form; a custom format's fn is not serializable (reference `options()`
        // returns it, but the JSON boundary carries only the declarative keys).
        let price_format = {
            let mut pf = match s.price_format.kind {
                PriceFormatKind::Price => serde_json::json!({
                    "type": "price",
                    "precision": s.price_format.precision,
                    "min_move": s.price_format.min_move,
                }),
                PriceFormatKind::Volume => serde_json::json!({
                    "type": "volume",
                }),
                PriceFormatKind::Percent => serde_json::json!({
                    "type": "percent",
                    "precision": s.price_format.precision,
                }),
                PriceFormatKind::Fractional => serde_json::json!({
                    "type": "fractional",
                    "denominator": s.price_format.fractional_denominator,
                    "style": s.price_format.fractional_style.as_str(),
                    "min_move": s.price_format.min_move,
                }),
                PriceFormatKind::Custom => serde_json::json!({
                    "type": "custom",
                    "min_move": s.price_format.min_move,
                }),
            };
            if matches!(
                s.price_format.kind,
                PriceFormatKind::Price | PriceFormatKind::Fractional | PriceFormatKind::Custom
            ) && let serde_json::Value::Object(map) = &mut pf
            {
                if let Some(inc) = s.price_format.increment {
                    map.insert(
                        "increment".to_string(),
                        serde_json::json!({
                            "numerator": inc.numerator(),
                            "denominator": inc.denominator(),
                        }),
                    );
                }
                if s.price_format.rounding != TickRounding::HalfAwayFromZero {
                    map.insert(
                        "rounding".to_string(),
                        serde_json::json!(s.price_format.rounding.as_str()),
                    );
                }
                if let Some(table) = &s.price_format.tick_table {
                    let tiers: Vec<serde_json::Value> = table
                        .tiers()
                        .iter()
                        .map(|tier| {
                            let mut obj = serde_json::Map::new();
                            obj.insert("min_price".to_string(), serde_json::json!(tier.min_price));
                            obj.insert(
                                "min_move".to_string(),
                                serde_json::json!(tier.increment.as_f64()),
                            );
                            obj.insert(
                                "increment".to_string(),
                                serde_json::json!({
                                    "numerator": tier.increment.numerator(),
                                    "denominator": tier.increment.denominator(),
                                }),
                            );
                            if let Some(p) = tier.precision {
                                obj.insert("precision".to_string(), serde_json::json!(p));
                            }
                            serde_json::Value::Object(obj)
                        })
                        .collect();
                    map.insert("tick_table".to_string(), serde_json::Value::Array(tiers));
                }
            }
            pf
        };
        // Built imperatively: the field set outgrows the `json!` macro's recursion limit.
        let mut out = serde_json::Map::new();
        let mut insert = |key: &str, value: serde_json::Value| {
            out.insert(key.to_string(), value);
        };
        insert(
            "color",
            s.line_color
                .clone()
                // The color this series actually strokes (an unset Area reports its Area hue).
                .unwrap_or_else(|| {
                    crate::frame::series_stroke_color(s, self.market_colors(), self.surface_theme())
                        .to_css()
                })
                .into(),
        );
        insert("up_color", verbatim(&s.up_color).into());
        insert("down_color", verbatim(&s.down_color).into());
        insert("wick_up_color", verbatim(&s.wick_up_color).into());
        insert("wick_down_color", verbatim(&s.wick_down_color).into());
        insert("border_up_color", verbatim(&s.border_up_color).into());
        insert("border_down_color", verbatim(&s.border_down_color).into());
        insert("wick_visible", s.wick_visible.unwrap_or(true).into());
        insert("border_visible", s.border_visible.unwrap_or(true).into());
        insert(
            "line_width",
            s.line_width.unwrap_or(crate::frame::LINE_WIDTH).into(),
        );
        insert("line_type", line_type.into());
        insert("line_style", s.line_style.into());
        insert("line_visible", s.line_visible.into());
        insert("area_top_color", verbatim(&s.area_top_color).into());
        insert("area_bottom_color", verbatim(&s.area_bottom_color).into());
        insert("invert_filled_area", s.invert_filled_area.into());
        insert("histogram_updown", s.histogram_updown.into());
        insert("base", s.base.into());
        insert(
            "baseline_value",
            s.baseline.map_or(serde_json::Value::Null, Into::into),
        );
        insert("top_fill_color1", verbatim(&s.top_fill_color1).into());
        insert("top_fill_color2", verbatim(&s.top_fill_color2).into());
        insert("top_line_color", verbatim(&s.top_line_color).into());
        insert(
            "top_line_width",
            s.top_line_width.map_or(serde_json::Value::Null, Into::into),
        );
        insert("top_line_style", s.top_line_style.into());
        insert("bottom_fill_color1", verbatim(&s.bottom_fill_color1).into());
        insert("bottom_fill_color2", verbatim(&s.bottom_fill_color2).into());
        insert("bottom_line_color", verbatim(&s.bottom_line_color).into());
        insert(
            "bottom_line_width",
            s.bottom_line_width
                .map_or(serde_json::Value::Null, Into::into),
        );
        insert("bottom_line_style", s.bottom_line_style.into());
        insert("open_visible", s.open_visible.into());
        insert("close_visible", s.close_visible.into());
        insert("thin_bars", s.thin_bars.into());
        insert("heikin_ashi", s.heikin_ashi.into());
        insert("candle_body", s.candle_body.as_str().into());
        insert("candle_color_basis", s.candle_color_basis.as_str().into());
        insert("point_markers", s.point_markers.into());
        insert(
            "point_markers_radius",
            s.point_markers_radius
                .map_or(serde_json::Value::Null, Into::into),
        );
        insert(
            "crosshair_marker_visible",
            s.crosshair_marker_visible.into(),
        );
        insert("crosshair_marker_radius", s.crosshair_marker_radius.into());
        insert(
            "crosshair_marker_border_color",
            verbatim(&s.crosshair_marker_border_color).into(),
        );
        insert(
            "crosshair_marker_background_color",
            verbatim(&s.crosshair_marker_background_color).into(),
        );
        insert(
            "crosshair_marker_border_width",
            s.crosshair_marker_border_width.into(),
        );
        insert("last_value_visible", s.last_value_visible.into());
        insert("title", s.title.clone().into());
        insert("title_visible", s.title_visible.into());
        insert("countdown_visible", s.countdown_visible.into());
        insert("price_line_visible", s.price_line_visible.into());
        insert("price_line_source", s.price_line_source.into());
        insert("price_line_extent", s.price_line_extent.as_str().into());
        insert("price_line_width", s.price_line_width.into());
        insert("price_line_color", verbatim(&s.price_line_color).into());
        insert("price_line_style", s.price_line_style.into());
        insert("bid_ask_visible", s.bid_ask_visible.into());
        insert("bid_color", s.bid_color.clone().into());
        insert("ask_color", s.ask_color.clone().into());
        insert("bid_ask_line_width", s.bid_ask_line_width.into());
        insert("bid_ask_line_style", s.bid_ask_line_style.into());
        insert("bid", s.bid.map_or(serde_json::Value::Null, Into::into));
        insert("ask", s.ask.map_or(serde_json::Value::Null, Into::into));
        insert("last_price_animation", s.last_price_animation.into());
        insert("visible", s.visible.into());
        insert("price_scale_id", price_scale_id.into());
        insert("pane", s.pane_index.into());
        insert("price_format", price_format);
        Some(serde_json::Value::Object(out).to_string())
    }

    /// Merge a snake_case JSON patch of series style options into the series (reference
    /// `ISeriesApi.applyOptions` semantics): only keys present in the patch are touched, keys
    /// with the wrong type are ignored, and unknown keys are skipped silently. Colors follow
    /// the keep/clear/pin contract of the candle part colors (`""` clears an override back to
    /// its follow state). Returns false for a malformed patch or an unknown/removed id.
    pub fn series_apply_options_json(&mut self, id: SeriesId, json: &str) -> bool {
        self.invalidate_frame_scene();
        let Ok(serde_json::Value::Object(patch)) = serde_json::from_str::<serde_json::Value>(json)
        else {
            return false;
        };
        let Some(s) = self.series.iter_mut().find(|s| s.id == id && !s.removed) else {
            return false;
        };
        // Verbatim CSS color slots (reference parity): any non-empty string is stored as-is —
        // including named colors the renderer cannot parse, which fall back to the default
        // at render time — so `options()` returns exactly what was applied. `""` clears.
        let color_string_slot = |slot: &mut Option<String>, value: &serde_json::Value| {
            if let Some(css) = value.as_str() {
                *slot = (!css.is_empty()).then(|| css.to_string());
            }
        };
        let finite = |value: &serde_json::Value| value.as_f64().filter(|v| v.is_finite());
        let positive = |value: &serde_json::Value| finite(value).filter(|&v| v > 0.0);
        let non_negative = |value: &serde_json::Value| finite(value).filter(|&v| v >= 0.0);
        let u8_bounded = |value: &serde_json::Value, max: u8| {
            value
                .as_u64()
                .and_then(|v| u8::try_from(v).ok())
                .filter(|&v| v <= max)
        };
        let optional_finite = |slot: &mut Option<f64>, value: &serde_json::Value| match value {
            serde_json::Value::Null => *slot = None,
            value => {
                if let Some(v) = positive(value) {
                    *slot = Some(v);
                }
            }
        };
        for (key, value) in &patch {
            match key.as_str() {
                "color" => color_string_slot(&mut s.line_color, value),
                "up_color" => color_string_slot(&mut s.up_color, value),
                "down_color" => color_string_slot(&mut s.down_color, value),
                "wick_up_color" => color_string_slot(&mut s.wick_up_color, value),
                "wick_down_color" => color_string_slot(&mut s.wick_down_color, value),
                "border_up_color" => color_string_slot(&mut s.border_up_color, value),
                "border_down_color" => color_string_slot(&mut s.border_down_color, value),
                "wick_visible" => {
                    if let Some(v) = value.as_bool() {
                        s.wick_visible = Some(v);
                    }
                }
                "border_visible" => {
                    if let Some(v) = value.as_bool() {
                        s.border_visible = Some(v);
                    }
                }
                "line_width" => {
                    if let Some(v) = positive(value) {
                        s.line_width = Some(v);
                    }
                }
                "area_top_color" => color_string_slot(&mut s.area_top_color, value),
                "area_bottom_color" => color_string_slot(&mut s.area_bottom_color, value),
                "last_value_visible" => {
                    if let Some(v) = value.as_bool() {
                        s.last_value_visible = v;
                    }
                }
                "title" => {
                    if let Some(v) = value.as_str() {
                        s.title = v.to_string();
                    }
                }
                "title_visible" => {
                    if let Some(v) = value.as_bool() {
                        s.title_visible = v;
                    }
                }
                "countdown_visible" => {
                    if let Some(v) = value.as_bool() {
                        s.countdown_visible = v;
                    }
                }
                "price_line_visible" => {
                    if let Some(v) = value.as_bool() {
                        s.price_line_visible = v;
                    }
                }
                // reference PriceLineSource (0 LastBar, 1 LastVisible).
                "price_line_source" => {
                    if let Some(v) = u8_bounded(value, 1) {
                        s.price_line_source = v;
                    }
                }
                "price_line_extent" => {
                    if let Some(v) = value.as_str().and_then(PriceLineExtent::parse) {
                        s.price_line_extent = v;
                    }
                }
                "price_line_width" => {
                    if let Some(v) = positive(value) {
                        s.price_line_width = v;
                    }
                }
                "price_line_color" => color_string_slot(&mut s.price_line_color, value),
                "price_line_style" => {
                    if let Some(v) = u8_bounded(value, 4) {
                        s.price_line_style = v;
                    }
                }
                "bid_ask_visible" => {
                    if let Some(v) = value.as_bool() {
                        s.bid_ask_visible = v;
                    }
                }
                // Verbatim CSS like the part colors: any string stored as-is (`""` restores
                // the default at render time); renderer parses, falling back when invalid.
                "bid_color" => {
                    if let Some(v) = value.as_str() {
                        s.bid_color = if v.is_empty() {
                            charts_core::style::DEFAULT_PRIMARY_CSS.to_string()
                        } else {
                            v.to_string()
                        };
                    }
                }
                "ask_color" => {
                    if let Some(v) = value.as_str() {
                        s.ask_color = if v.is_empty() {
                            charts_core::style::DEFAULT_NEGATIVE_CSS.to_string()
                        } else {
                            v.to_string()
                        };
                    }
                }
                "bid_ask_line_width" => {
                    if let Some(v) = positive(value) {
                        s.bid_ask_line_width = v;
                    }
                }
                "bid_ask_line_style" => {
                    if let Some(v) = u8_bounded(value, 4) {
                        s.bid_ask_line_style = v;
                    }
                }
                "bid" => match value {
                    serde_json::Value::Null => s.bid = None,
                    value => {
                        if let Some(v) = finite(value) {
                            s.bid = Some(v);
                        }
                    }
                },
                "ask" => match value {
                    serde_json::Value::Null => s.ask = None,
                    value => {
                        if let Some(v) = finite(value) {
                            s.ask = Some(v);
                        }
                    }
                },
                "line_style" => {
                    if let Some(v) = u8_bounded(value, 4) {
                        s.line_style = v;
                    }
                }
                "line_visible" => {
                    if let Some(v) = value.as_bool() {
                        s.line_visible = v;
                    }
                }
                "point_markers_radius" => match value {
                    serde_json::Value::Null => s.point_markers_radius = None,
                    value => {
                        if let Some(v) = positive(value) {
                            s.point_markers_radius = Some(v);
                        }
                    }
                },
                "crosshair_marker_visible" => {
                    if let Some(v) = value.as_bool() {
                        s.crosshair_marker_visible = v;
                    }
                }
                "crosshair_marker_radius" => {
                    if let Some(v) = non_negative(value) {
                        s.crosshair_marker_radius = v;
                    }
                }
                "crosshair_marker_border_color" => {
                    color_string_slot(&mut s.crosshair_marker_border_color, value)
                }
                "crosshair_marker_background_color" => {
                    color_string_slot(&mut s.crosshair_marker_background_color, value)
                }
                "crosshair_marker_border_width" => {
                    if let Some(v) = non_negative(value) {
                        s.crosshair_marker_border_width = v;
                    }
                }
                "top_fill_color1" => color_string_slot(&mut s.top_fill_color1, value),
                "top_fill_color2" => color_string_slot(&mut s.top_fill_color2, value),
                "top_line_color" => color_string_slot(&mut s.top_line_color, value),
                "top_line_width" => optional_finite(&mut s.top_line_width, value),
                "top_line_style" => {
                    if let Some(v) = u8_bounded(value, 4) {
                        s.top_line_style = v;
                    }
                }
                "bottom_fill_color1" => color_string_slot(&mut s.bottom_fill_color1, value),
                "bottom_fill_color2" => color_string_slot(&mut s.bottom_fill_color2, value),
                "bottom_line_color" => color_string_slot(&mut s.bottom_line_color, value),
                "bottom_line_width" => optional_finite(&mut s.bottom_line_width, value),
                "bottom_line_style" => {
                    if let Some(v) = u8_bounded(value, 4) {
                        s.bottom_line_style = v;
                    }
                }
                "base" => {
                    if let Some(v) = finite(value) {
                        s.base = v;
                    }
                }
                "invert_filled_area" => {
                    if let Some(v) = value.as_bool() {
                        s.invert_filled_area = v;
                    }
                }
                "open_visible" => {
                    if let Some(v) = value.as_bool() {
                        s.open_visible = v;
                    }
                }
                "close_visible" => {
                    if let Some(v) = value.as_bool() {
                        s.close_visible = v;
                    }
                }
                "thin_bars" => {
                    if let Some(v) = value.as_bool() {
                        s.thin_bars = v;
                    }
                }
                "heikin_ashi" => {
                    if let Some(v) = value.as_bool() {
                        s.heikin_ashi = v;
                    }
                }
                "candle_body" => {
                    if let Some(v) = value.as_str().and_then(crate::CandleBody::parse) {
                        s.candle_body = v;
                    }
                }
                "candle_color_basis" => {
                    if let Some(v) = value.as_str().and_then(crate::CandleColorBasis::parse) {
                        s.candle_color_basis = v;
                    }
                }
                // Unknown keys are ignored gracefully (reference applyOptions merge semantics).
                _ => {}
            }
        }
        if let Some(value) = patch.get("price_format") {
            // Nested object patch — routed to the dedicated price-format applier so the
            // declarative keys round-trip through `series_options_json`.
            self.series_apply_price_format_json(id, &value.to_string());
        }
        true
    }

    fn series_point_at_row(&self, id: SeriesId, row: usize) -> Option<SeriesDataPoint> {
        let plot = self.data.plot(id);
        let index = plot.index_at(row)?;
        let time = self.axis_time_key_at(index as usize)?;
        Some(SeriesDataPoint {
            time,
            open: plot.value_at(row, PlotValueIndex::Open),
            high: plot.value_at(row, PlotValueIndex::High),
            low: plot.value_at(row, PlotValueIndex::Low),
            close: plot.value_at(row, PlotValueIndex::Close),
        })
    }

    pub fn series_data_by_index(
        &self,
        id: SeriesId,
        logical_index: i64,
        mismatch: MismatchDirection,
    ) -> Option<SeriesDataPoint> {
        let row = self.data.plot(id).search_value(logical_index, mismatch)?;
        self.series_point_at_row(id, row)
    }

    /// Retained UTC seconds and OHLC columns, including rows hidden by replay.
    /// Only ordinary host-fed time series have an independent numeric history.
    pub fn series_raw_history(&self, id: SeriesId) -> Option<(&[i64], [&[f64]; 4])> {
        if !matches!(
            self.series_kind(id)?,
            SeriesKind::Candlestick
                | SeriesKind::Bar
                | SeriesKind::Line
                | SeriesKind::Area
                | SeriesKind::Histogram
                | SeriesKind::Baseline
        ) || self.is_source_owned_series(id)
            || self.is_trade_bar_dependent(id)
            || self.sequence_points().is_some()
        {
            return None;
        }
        self.data.series_raw_history(id)
    }

    /// Current projection, including only rows revealed by the replay clock.
    pub fn series_data(&self, id: SeriesId) -> Vec<SeriesDataPoint> {
        let size = self.data.plot(id).size();
        (0..size)
            .filter_map(|row| self.series_point_at_row(id, row))
            .collect()
    }

    /// Format one value with the series' resolved price format, backing reference
    /// `series.priceFormatter()` (series.ts `_recreateFormatter`): the custom fn when the
    /// format is `custom` (a `None`/declining return falls through), then the built-in for
    /// the format kind, then the chart-level `localization.priceFormatter`, and finally the
    /// plain built-in price formatter. `None` for an unknown/removed id or non-finite value.
    pub fn series_format_price(&self, id: SeriesId, value: f64) -> Option<String> {
        if !value.is_finite() {
            return None;
        }
        let series = self.series.iter().find(|s| s.id == id && !s.removed)?;
        Some(self.format_series_resolved(series, value))
    }

    /// Quantize `value` onto the series' shared rational tick grid using its configured
    /// [`TickRounding`] rule. Returns `None` for an unknown/removed id or non-finite value.
    pub fn series_quantize_price(&self, id: SeriesId, value: f64) -> Option<f64> {
        if !value.is_finite() {
            return None;
        }
        let series = self.series.iter().find(|s| s.id == id && !s.removed)?;
        Some(series.price_format.quantize_price(value))
    }

    /// Quantize `value` onto the series' shared rational tick grid (or active `tick_table`) under
    /// an explicit [`TickRounding`] policy. Returns `None` for an unknown/removed id or non-finite
    /// value.
    pub fn series_quantize_price_with_rounding(
        &self,
        id: SeriesId,
        value: f64,
        rounding: TickRounding,
    ) -> Option<f64> {
        if !value.is_finite() {
            return None;
        }
        let series = self.series.iter().find(|s| s.id == id && !s.removed)?;
        Some(
            series
                .price_format
                .quantize_price_with_rounding(value, rounding),
        )
    }

    /// Quantize `value` onto the series' shared tick grid (or active `tick_table`) under `rounding`
    /// and step by `delta_ticks` valid ticks across any tier boundaries without drift. Returns
    /// `None` for an unknown/removed id or non-finite value.
    pub fn series_step_price(
        &self,
        id: SeriesId,
        value: f64,
        delta_ticks: i64,
        rounding: Option<TickRounding>,
    ) -> Option<f64> {
        if !value.is_finite() {
            return None;
        }
        let series = self.series.iter().find(|s| s.id == id && !s.removed)?;
        let mode = rounding.unwrap_or(series.price_format.rounding);
        let stepped =
            series
                .price_format
                .step_price_with_rounding(value, i128::from(delta_ticks), mode);
        stepped.is_finite().then_some(stepped)
    }

    /// Quantize `value` and format its consumer label through the series' single shared path so
    /// consumer overlays, order tickets, and readouts never diverge between numeric value and
    /// displayed text. Returns `None` for an unknown/removed id or non-finite value.
    pub fn series_format_price_label(
        &self,
        id: SeriesId,
        value: f64,
        rounding: Option<TickRounding>,
    ) -> Option<FormattedPriceLabel> {
        if !value.is_finite() {
            return None;
        }
        let series = self.series.iter().find(|s| s.id == id && !s.removed)?;
        let mode = rounding.unwrap_or(series.price_format.rounding);
        let quantized = series
            .price_format
            .quantize_price_with_rounding(value, mode);
        let text = self.format_series_resolved(series, quantized);
        Some(FormattedPriceLabel {
            price: quantized,
            text,
        })
    }

    /// Parse a formatted price label (decimal, slash fraction, Treasury/CBOT quote, percent, or
    /// volume suffix) back into its finite `f64` value using the series' active format.
    pub fn series_parse_price(&self, id: SeriesId, text: &str) -> Option<f64> {
        let series = self.series.iter().find(|s| s.id == id && !s.removed)?;
        match series.price_format.kind {
            PriceFormatKind::Fractional => FractionalFormatter::new(
                series.price_format.effective_increment(),
                series.price_format.fractional_denominator,
                series.price_format.fractional_style,
                series.price_format.rounding,
            )?
            .parse(text),
            PriceFormatKind::Percent => {
                let trimmed = text.trim();
                let stripped = trimmed.strip_suffix('%').unwrap_or(trimmed);
                parse_decimal_price(stripped)
            }
            PriceFormatKind::Volume => {
                let trimmed = text.trim();
                let (body, mult) = if let Some(b) = trimmed.strip_suffix('B') {
                    (b, 1_000_000_000.0)
                } else if let Some(b) = trimmed.strip_suffix('M') {
                    (b, 1_000_000.0)
                } else if let Some(b) = trimmed.strip_suffix('K') {
                    (b, 1_000.0)
                } else {
                    (trimmed, 1.0)
                };
                let v = parse_decimal_price(body)?;
                let out = v * mult;
                out.is_finite()
                    .then_some(if out == 0.0 { 0.0 } else { out })
            }
            PriceFormatKind::Price | PriceFormatKind::Custom => parse_decimal_price(text),
        }
    }

    /// The shared series price-format resolution chain (custom fn / built-in series format →
    /// explicit scale format → chart formatter → default built-in). Used by
    /// `series_format_price`, `last_value_data`, `value_snapshot`, and axis/crosshair series
    /// labels.
    pub(crate) fn format_series_resolved(&self, series: &SeriesEntry, value: f64) -> String {
        if let Some(s) = self.format_with_price_format(&series.price_format, value) {
            return s;
        }
        if series.price_format.kind == PriceFormatKind::Price
            && let Some(format) = self.panes.get(series.pane_index).and_then(|pane| {
                pane.explicit_price_format(crate::frame::series_scale_target(series))
            })
        {
            return PriceFormatter::from_precision(format.precision, format.min_move).format(value);
        }
        if let Some(f) = &self.price_formatter_fn
            && let Some(s) = f(value)
        {
            return s;
        }
        self.price_formatter.format(value)
    }

    /// reference `ISeriesApi.lastValueData(globalLast)` (iseries-api.ts:321, series.ts:158-211):
    /// the last (global) or last VISIBLE non-whitespace bar's close, formatted with the
    /// series' price format, plus its UTC-seconds time. Whitespace bars are skipped exactly
    /// like the reference's whitespace-filtered plot list. `None` (serialized as "" at the boundary)
    /// when the series is unknown/removed, has no real bars, or (visible mode) no real bar
    /// at or left of the visible right edge.
    pub fn series_last_value_data(&self, id: SeriesId, global_last: bool) -> Option<String> {
        let series = self.series.iter().find(|s| s.id == id && !s.removed)?;
        // A custom series' last value is the host-recorded one (Phase C-c; the plugin's
        // current value of the last / last-visible non-whitespace item), formatted with the
        // series' price format like a built-in close.
        if series.kind == SeriesKind::Custom {
            let last = if global_last {
                series.custom_frame.last
            } else {
                series.custom_frame.last_visible
            }?;
            let formatted = self.format_series_resolved(series, last.value);
            return Some(
                serde_json::json!({
                    "value": last.value,
                    "formatted": formatted,
                    "time": last.time,
                })
                .to_string(),
            );
        }
        let plot = self.data.plot(id);
        if plot.is_empty() {
            return None;
        }
        let row = if global_last {
            plot.last_non_whitespace_row(TimePointIndex::MAX)
        } else {
            let to = self.time_scale.visible_strict_range()?.right();
            plot.last_non_whitespace_row(series.data_index(to))
        }?;
        let value = plot.value_at(row, PlotValueIndex::Close);
        if !value.is_finite() {
            return None;
        }
        let time =
            self.axis_time_key_at_logical(plot.index_at(row)? + i64::from(series.bar_offset))?;
        let formatted = self.format_series_resolved(series, value);
        Some(
            serde_json::json!({
                "value": value,
                "formatted": formatted,
                "time": time,
            })
            .to_string(),
        )
    }

    /// reference `barsInLogicalRange`, including its gap behavior and fractional bars-before/after
    /// results. Times are source UTC seconds of the first/last series bars inside the range.
    pub fn series_bars_in_logical_range(
        &self,
        id: SeriesId,
        from: f64,
        to: f64,
    ) -> Option<BarsInLogicalRange> {
        if !from.is_finite() || !to.is_finite() || from > to {
            return None;
        }
        let plot = self.data.plot(id);
        let data_first = plot.first_index()?;
        let data_last = plot.last_index()?;
        let strict = LogicalRange::new(from, to).to_strict();
        let first_row = plot.search(strict.left(), MismatchDirection::NearestRight);
        let last_row = plot.search(strict.right(), MismatchDirection::NearestLeft);
        let first_index = first_row.and_then(|row| plot.index_at(row));
        let last_index = last_row.and_then(|row| plot.index_at(row));

        if first_index
            .zip(last_index)
            .is_some_and(|(first, last)| first > last)
        {
            return Some(BarsInLogicalRange {
                bars_before: from - data_first as f64,
                bars_after: data_last as f64 - to,
                from: None,
                to: None,
            });
        }

        let bars_before = match first_index {
            None => from - data_first as f64,
            Some(index) if index == data_first => from - data_first as f64,
            Some(index) => (index - data_first) as f64,
        };
        let bars_after = match last_index {
            None => data_last as f64 - to,
            Some(index) if index == data_last => data_last as f64 - to,
            Some(index) => (data_last - index) as f64,
        };
        let times = first_index.zip(last_index).and_then(|(first, last)| {
            Some((
                self.axis_time_key_at(first as usize)?,
                self.axis_time_key_at(last as usize)?,
            ))
        });
        Some(BarsInLogicalRange {
            bars_before,
            bars_after,
            from: times.map(|times| times.0),
            to: times.map(|times| times.1),
        })
    }
}
