//! Portable drawing documents. A host persists every committed drawing with the chart position
//! each anchor denotes, then restores the drawings onto a chart showing another history window,
//! interval, or session of the same instrument.
//!
//! Live anchors stay in `{logical, price}` space. The document adds what a bar index cannot carry
//! across data sets: on a time axis, the UTC time of each anchor (bar open times inside the
//! loaded bars, whole projection steps beyond either edge, linear in between); on a sequence
//! axis, the identity of the anchor's bar. Restoring resolves those against the receiving chart,
//! so a shape keeps its time extent instead of stretching with whatever bar gap happens to sit at
//! the edge of the loaded history.

use std::collections::HashMap;

use serde_json::Value;

use super::{
    BarsPatternBar, Drawing, DrawingAnchorTime, DrawingId, DrawingKind, DrawingPatch, DrawingPoint,
    valid_bars_pattern,
};
use crate::persistence::{
    DrawingRestoreBudget, PERSISTENCE_MAX_DOCUMENT_BYTES, validate_color_bytes,
};
use crate::{ChartEngine, ChartError, ErrorCode};

/// `schema` of a document written by [`ChartEngine::export_drawings_json`].
pub const DRAWINGS_DOCUMENT_SCHEMA: &str = "charts-drawings";
/// `schema_version` of a document written by [`ChartEngine::export_drawings_json`].
pub const DRAWINGS_DOCUMENT_VERSION: u32 = 1;

/// One drawing restored by [`ChartEngine::import_drawings_json`]. Drawing ids are chart-local
/// handles, so every restored drawing receives a fresh one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImportedDrawing {
    /// The `id` the drawing carried in the document, when present.
    pub document_id: Option<DrawingId>,
    /// The live id the drawing has now.
    pub id: DrawingId,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct DocumentPoint {
    logical: f64,
    price: f64,
    /// UTC seconds the anchor denotes on a time axis.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    time: Option<f64>,
    /// The anchor's bar on a sequence (non-time) axis.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sequence_bar: Option<DrawingAnchorTime>,
}

#[derive(serde::Deserialize)]
struct DocumentItem {
    #[serde(default)]
    id: Option<DrawingId>,
    kind: String,
    pane_index: usize,
    points: Vec<DocumentPoint>,
    #[serde(default)]
    bars_pattern: Vec<BarsPatternBar>,
}

fn invalid(message: impl Into<String>) -> ChartError {
    ChartError::new(ErrorCode::InvalidData, message)
}

fn resource(message: impl Into<String>) -> ChartError {
    ChartError::new(ErrorCode::ResourceLimit, message)
}

fn serialization(message: impl Into<String>) -> ChartError {
    ChartError::new(ErrorCode::SerializationError, message)
}

/// Rejects the parts of a drawing's options that exceed what any restore accepts: its text
/// against the document text budget and every color string against the color size limit.
/// Values that are merely invalid (an unparseable color, an out-of-range width) are left to
/// [`Drawing::apply_patch`], which ignores them as every other option write does.
fn admit_patch(
    budget: &mut DrawingRestoreBudget,
    label: &str,
    patch: &DrawingPatch,
) -> Result<(), ChartError> {
    if let Some(text) = &patch.text {
        budget.text(label, text)?;
    }
    for color in [
        &patch.color,
        &patch.fill_color,
        &patch.preview_fill_color,
        &patch.middle_line_color,
        &patch.label_color,
        &patch.label_text_color,
        &patch.text_color,
        &patch.box_color,
        &patch.box_border_color,
        &patch.level_trend_line_color,
        &patch.position_profit_color,
        &patch.position_loss_color,
        &patch.profile_value_area_color,
        &patch.profile_volume_color,
        &patch.profile_positive_color,
        &patch.profile_negative_color,
        &patch.profile_poc_color,
    ]
    .into_iter()
    .flatten()
    {
        validate_color_bytes(color, &format!("{label} color"))?;
    }
    Ok(())
}

fn pending_at<T: Copy>(pending: Option<&Vec<Option<T>>>, index: usize) -> Option<T> {
    pending?.get(index).copied().flatten()
}

impl ChartEngine {
    /// Every committed drawing as a versioned document, in z-order. Each entry is the
    /// [`Self::drawings_json`] item plus restore data: anchors carry `time` (UTC seconds) on a
    /// time axis or `sequence_bar` on a sequence axis, and bars patterns carry their frozen bars.
    ///
    /// # Errors
    ///
    /// Returns an error, and never a partial document, when the document cannot be serialized
    /// or would exceed a limit [`Self::import_drawings_json`] enforces: `resource_limit` for
    /// too many drawings, anchors, text or bytes.
    pub fn export_drawings_json(&self) -> Result<String, ChartError> {
        // The same budget import applies, so every exported document can be imported again.
        let mut budget = DrawingRestoreBudget::new(self.drawings.len())?;
        for drawing in &self.drawings {
            let label = format!("drawing {}", drawing.id);
            budget.id(drawing.id)?;
            budget.anchors(
                &label,
                drawing.points.len(),
                drawing
                    .points
                    .iter()
                    .flat_map(|point| [point.logical, point.price]),
            )?;
            budget.text(&label, &drawing.text)?;
        }
        let time_axis = self.sequence_points().is_none();
        let history = self.data.canonical_merged_times();
        let drawings = self
            .drawings
            .iter()
            .map(|drawing| {
                let sequence_bars = self.drawing_anchor_times_for(drawing);
                let pending_bars = self.drawing_anchor_times.get(&drawing.id);
                let pending_times = self.drawing_time_anchors.get(&drawing.id);
                let points = drawing
                    .points
                    .iter()
                    .enumerate()
                    .map(|(index, point)| DocumentPoint {
                        logical: point.logical,
                        price: point.price,
                        time: pending_at(pending_times, index).or_else(|| {
                            time_axis
                                .then(|| self.drawing_time_on(&history, point.logical))
                                .flatten()
                        }),
                        sequence_bar: pending_at(pending_bars, index)
                            .or_else(|| sequence_bars.get(index).copied().flatten()),
                    })
                    .collect::<Vec<_>>();
                let mut item = serde_json::json!({
                    "id": drawing.id,
                    "kind": drawing.kind.name(),
                    "pane_index": drawing.pane_index,
                    "points": points,
                });
                if let (Value::Object(map), Value::Object(options)) =
                    (&mut item, drawing.options_json())
                {
                    map.extend(options);
                }
                if drawing.kind == DrawingKind::BarsPattern {
                    item["bars_pattern"] = serde_json::json!(drawing.bars_pattern);
                }
                item
            })
            .collect::<Vec<_>>();
        let document = serde_json::to_string(&serde_json::json!({
            "schema": DRAWINGS_DOCUMENT_SCHEMA,
            "schema_version": DRAWINGS_DOCUMENT_VERSION,
            "drawings": drawings,
        }))
        .map_err(|error| serialization(error.to_string()))?;
        if document.len() > PERSISTENCE_MAX_DOCUMENT_BYTES {
            return Err(resource(
                "drawings document exceeds the persistence size limit",
            ));
        }
        Ok(document)
    }

    /// Replace every committed drawing with a document written by [`Self::export_drawings_json`],
    /// as one restore rather than a user edit: undo history starts empty and the drawing revision
    /// advances once. Anchors resolve by time (or sequence bar) against the bars installed now;
    /// on a chart without bars yet they resolve when the first bars arrive. Bars patterns keep
    /// their frozen bars. The whole document is validated before anything changes.
    ///
    /// # Errors
    ///
    /// Returns an error, leaving the drawings untouched, when the document is malformed, has an
    /// unsupported schema or version, exceeds the persistence limits, names an unknown kind or a
    /// pane this chart lacks, or carries invalid anchors or options.
    pub fn import_drawings_json(&mut self, json: &str) -> Result<Vec<ImportedDrawing>, ChartError> {
        if json.len() > PERSISTENCE_MAX_DOCUMENT_BYTES {
            return Err(resource(
                "drawings document exceeds the persistence size limit",
            ));
        }
        let envelope: Value = serde_json::from_str(json)
            .map_err(|error| serialization(format!("malformed drawings document: {error}")))?;
        if envelope.get("schema").and_then(Value::as_str) != Some(DRAWINGS_DOCUMENT_SCHEMA) {
            return Err(serialization(
                "unsupported or missing drawings document schema",
            ));
        }
        // Clipboard payloads share the schema name but carry no version; they paste by offset.
        let Some(version) = envelope.get("schema_version") else {
            return Err(serialization(
                "this is clipboard data from copy_drawings, not a drawings document; \
                 use paste_drawings to paste it",
            ));
        };
        let version = version
            .as_u64()
            .ok_or_else(|| serialization("schema_version must be an integer"))?;
        if version != u64::from(DRAWINGS_DOCUMENT_VERSION) {
            return Err(ChartError::new(
                ErrorCode::PersistenceVersionError,
                format!("unsupported drawings document version {version}"),
            ));
        }
        let items = envelope
            .get("drawings")
            .and_then(Value::as_array)
            .ok_or_else(|| serialization("drawings document has no drawings array"))?;
        let mut budget = DrawingRestoreBudget::new(items.len())?;
        let first_id = self.next_drawing_id;
        let next_drawing_id = u32::try_from(items.len())
            .ok()
            .and_then(|count| first_id.checked_add(count))
            .ok_or_else(|| resource("drawing identity space is exhausted"))?;
        let sequence_index = self
            .sequence_points()
            .map(DrawingAnchorTime::sequence_lookup);
        let history = self.data.canonical_merged_times();
        let time_axis_has_bars = sequence_index.is_none() && history.len() >= 2;

        let mut drawings = Vec::with_capacity(items.len());
        let mut imported = Vec::with_capacity(items.len());
        let mut pending_bars = HashMap::new();
        let mut pending_times = HashMap::new();
        for ((position, value), id) in items.iter().enumerate().zip(first_id..) {
            let item = serde_json::from_value::<DocumentItem>(value.clone())
                .map_err(|error| invalid(format!("drawing {position} is malformed: {error}")))?;
            let patch = DrawingPatch::from_value(value).map_err(|error| {
                invalid(format!("drawing {position} has malformed options: {error}"))
            })?;
            let kind = DrawingKind::from_name(&item.kind).ok_or_else(|| {
                invalid(format!(
                    "drawing {position} has unknown kind {:?}",
                    item.kind
                ))
            })?;
            if item.pane_index >= self.panes.len()
                || !self.pane_uses_financial_time(item.pane_index)
            {
                return Err(invalid(format!(
                    "drawing {position} references pane {} which this chart lacks",
                    item.pane_index
                )));
            }
            if let Some(document_id) = item.id {
                budget.id(document_id)?;
            }
            let label = format!("drawing {position}");
            budget.anchors(
                &label,
                item.points.len(),
                item.points
                    .iter()
                    .flat_map(|point| [point.logical, point.price]),
            )?;
            if !kind.valid_point_count(item.points.len()) {
                return Err(invalid(format!("{label} has an invalid anchor count")));
            }
            if item
                .points
                .iter()
                .any(|point| point.time.is_some_and(|time| !time.is_finite()))
            {
                return Err(invalid(format!("{label} has an invalid anchor")));
            }
            admit_patch(&mut budget, &label, &patch)?;

            let mut points = Vec::with_capacity(item.points.len());
            let mut unresolved_times = Vec::with_capacity(item.points.len());
            let mut unresolved_bars = Vec::with_capacity(item.points.len());
            for point in &item.points {
                let mut logical = point.logical;
                let mut unresolved_time = None;
                let mut unresolved_bar = point.sequence_bar;
                if let Some(index) = &sequence_index {
                    if let Some(found) = point.sequence_bar.and_then(|bar| bar.resolve(index)) {
                        logical = found as f64 + (point.logical - point.logical.round());
                        unresolved_bar = None;
                    }
                } else if let Some(time) = point.time {
                    if time_axis_has_bars {
                        if let Some(resolved) = self.drawing_logical_on(&history, time) {
                            logical = resolved;
                        }
                    } else {
                        unresolved_time = Some(time);
                    }
                }
                points.push(DrawingPoint {
                    logical,
                    price: point.price,
                });
                unresolved_times.push(unresolved_time);
                unresolved_bars.push(unresolved_bar);
            }
            if unresolved_times.iter().any(Option::is_some) {
                pending_times.insert(id, unresolved_times);
            }
            if unresolved_bars.iter().any(Option::is_some) {
                pending_bars.insert(id, unresolved_bars);
            }

            let mut drawing = Drawing::saved(id, kind, item.pane_index, points);
            if kind == DrawingKind::AnchoredText
                && let (Some(pane), Some(&point)) =
                    (self.panes.get(item.pane_index), drawing.points.first())
                && let Some((x, y)) =
                    self.drawing_to_px_for(item.pane_index, drawing.price_scale, point)
            {
                drawing.screen_x = (x / self.pane_w.max(1.0)).clamp(0.0, 1.0);
                drawing.screen_y = ((y - pane.top) / pane.height.max(1.0)).clamp(0.0, 1.0);
            }
            if !drawing.apply_patch(patch) {
                return Err(invalid(format!("drawing {position} has invalid options")));
            }
            if kind == DrawingKind::BarsPattern {
                drawing.bars_pattern = if item.bars_pattern.is_empty() {
                    self.capture_bars_pattern(&drawing).ok_or_else(|| {
                        invalid(format!(
                            "drawing {position} has no bars pattern and no source bars"
                        ))
                    })?
                } else if !valid_bars_pattern(&item.bars_pattern) {
                    return Err(invalid(format!(
                        "drawing {position} has an invalid bars pattern"
                    )));
                } else {
                    item.bars_pattern
                };
            }
            imported.push(ImportedDrawing {
                document_id: item.id,
                id,
            });
            drawings.push(drawing);
        }

        self.invalidate_frame_drawings();
        self.note_drawing_selection(super::DrawingChangeCause::Edit);
        let before = std::mem::replace(&mut self.drawings, drawings);
        self.drawing_anchor_times = pending_bars;
        self.drawing_time_anchors = pending_times;
        self.next_drawing_id = next_drawing_id;
        // Ids from before the restore no longer name drawings. An armed tool and an in-flight
        // placement survive: they create a new drawing rather than edit a replaced one.
        self.selected_drawing = None;
        self.selected_drawings.clear();
        self.drawing_drag = None;
        self.editing_drawing = None;
        self.drawing_text_edit = None;
        self.hovered_drawing = None;
        self.hovered_text = None;
        self.history.forget_drawings();
        self.drawing_revision = self.drawing_revision.wrapping_add(1);
        self.note_drawing_replacement(&before, super::DrawingChangeCause::Import);
        self.bump_drawing_sync_revision();
        self.drawing_runtime
            .borrow_mut()
            .rebuild_all(&self.drawings, self.panes.len());
        Ok(imported)
    }

    /// Drops the persisted identities of a drawing whose anchors were edited or removed.
    pub(crate) fn forget_persisted_anchors(&mut self, id: DrawingId) {
        self.drawing_anchor_times.remove(&id);
        self.drawing_time_anchors.remove(&id);
    }

    /// The UTC time each anchor of `drawing` denotes, for a saved or synced payload. Empty on a
    /// sequence axis and while the chart has neither bars nor times still waiting for them.
    /// `history` is [`DataLayer::canonical_merged_times`], built once for all drawings.
    ///
    /// [`DataLayer::canonical_merged_times`]: charts_core::model::data_layer::DataLayer::canonical_merged_times
    pub(crate) fn drawing_anchor_unix_times(
        &self,
        history: &[i64],
        drawing: &Drawing,
    ) -> Vec<Option<f64>> {
        if self.sequence_points().is_some() {
            return Vec::new();
        }
        let pending = self.drawing_time_anchors.get(&drawing.id);
        let times = drawing
            .points
            .iter()
            .enumerate()
            .map(|(index, point)| {
                pending_at(pending, index).or_else(|| self.drawing_time_on(history, point.logical))
            })
            .collect::<Vec<_>>();
        if times.iter().all(Option::is_none) {
            return Vec::new();
        }
        times
    }

    /// Places a restored or synced drawing at its saved anchor times, keeping a saved index that
    /// already denotes its time. Returns the times when they still have to wait for bars.
    pub(crate) fn place_drawing_at_times(
        &self,
        history: &[i64],
        drawing: &mut Drawing,
        times: &[Option<f64>],
    ) -> Option<Vec<Option<f64>>> {
        if self.sequence_points().is_some() {
            return None;
        }
        // A single bar gives no axis step to place other times with, so they keep waiting.
        if history.len() < 2 {
            return times.iter().any(Option::is_some).then(|| times.to_vec());
        }
        for (point, time) in drawing.points.iter_mut().zip(times) {
            if let Some(time) = *time
                && self.drawing_time_on(history, point.logical) != Some(time)
                && let Some(logical) = self.drawing_logical_on(history, time)
            {
                point.logical = logical;
            }
        }
        None
    }

    /// Resolves imported time anchors once a time axis first has bars.
    pub(crate) fn resolve_pending_drawing_times(&mut self) {
        if self.drawing_time_anchors.is_empty()
            || self.sequence_points().is_some()
            || self.data.canonical_merged_times().len() < 2
        {
            return;
        }
        let pending = std::mem::take(&mut self.drawing_time_anchors);
        let history = self.data.canonical_merged_times();
        let resolved = self
            .drawings
            .iter()
            .enumerate()
            .filter_map(|(index, drawing)| {
                let times = pending.get(&drawing.id)?;
                Some((
                    index,
                    times
                        .iter()
                        .map(|time| time.and_then(|time| self.drawing_logical_on(&history, time)))
                        .collect::<Vec<_>>(),
                ))
            })
            .collect::<Vec<_>>();
        let mut changed = false;
        for (index, logicals) in resolved {
            for (point, logical) in self.drawings[index].points.iter_mut().zip(logicals) {
                if let Some(logical) = logical
                    && logical != point.logical
                {
                    point.logical = logical;
                    changed = true;
                }
            }
        }
        if changed {
            self.drawing_runtime
                .borrow_mut()
                .rebuild_all(&self.drawings, self.panes.len());
            self.invalidate_frame_drawings();
        }
    }

    /// Seconds between whole axis slots past the newest bar (`future`) or before the oldest: the
    /// host's projection cadence, else the gap between the two outermost bars.
    fn drawing_edge_step(&self, times: &[i64], future: bool) -> Option<f64> {
        let projection = if future {
            self.future_time_projection
        } else {
            self.past_time_projection
        };
        if let Some((step, _)) = projection {
            return Some(step as f64);
        }
        let gap = if future {
            let before_last = times.len().checked_sub(2)?;
            times[before_last + 1] - times[before_last]
        } else {
            times.get(1)? - times[0]
        };
        (gap > 0).then_some(gap as f64)
    }

    /// UTC seconds a fractional logical index denotes on a time axis.
    pub(crate) fn drawing_time_at_logical(&self, logical: f64) -> Option<f64> {
        self.drawing_time_on(self.data.merged_times(), logical)
    }

    fn drawing_time_on(&self, times: &[i64], logical: f64) -> Option<f64> {
        if !logical.is_finite() {
            return None;
        }
        let (first, last) = (*times.first()? as f64, *times.last()? as f64);
        let last_index = (times.len() - 1) as f64;
        let time = if logical >= last_index {
            let beyond = logical - last_index;
            if beyond == 0.0 {
                last
            } else {
                beyond.mul_add(self.drawing_edge_step(times, true)?, last)
            }
        } else if logical <= 0.0 {
            if logical == 0.0 {
                first
            } else {
                logical.mul_add(self.drawing_edge_step(times, false)?, first)
            }
        } else {
            let index = logical.floor() as usize;
            let (start, end) = (times[index] as f64, times[index + 1] as f64);
            (logical - index as f64).mul_add(end - start, start)
        };
        time.is_finite().then_some(time)
    }

    /// Fractional logical index of a UTC time on a time axis; the inverse of
    /// [`Self::drawing_time_at_logical`] for the installed bars.
    pub(crate) fn drawing_logical_at_time(&self, time: f64) -> Option<f64> {
        self.drawing_logical_on(self.data.merged_times(), time)
    }

    fn drawing_logical_on(&self, times: &[i64], time: f64) -> Option<f64> {
        if !time.is_finite() {
            return None;
        }
        let (first, last) = (*times.first()? as f64, *times.last()? as f64);
        let last_index = (times.len() - 1) as f64;
        let logical = if time >= last {
            if time == last {
                last_index
            } else {
                last_index + (time - last) / self.drawing_edge_step(times, true)?
            }
        } else if time <= first {
            if time == first {
                0.0
            } else {
                (time - first) / self.drawing_edge_step(times, false)?
            }
        } else {
            let index = times.partition_point(|&bar| (bar as f64) <= time) - 1;
            let (start, end) = (times[index] as f64, times[index + 1] as f64);
            index as f64 + (time - start) / (end - start)
        };
        logical.is_finite().then_some(logical)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINUTE: i64 = 60;

    fn chart_with_bar_times(times: &[i64], cadence: Option<i64>) -> ChartEngine {
        let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
        chart.set_future_time_projection(cadence, 512);
        chart.set_past_time_projection(cadence, 512);
        let times = times.iter().map(|&time| time as f64).collect::<Vec<_>>();
        let values = vec![100.0; times.len()];
        chart
            .set_series_data(0, &times, &values, &values, &values, &values)
            .unwrap();
        chart.time_scale.set_width(800.0);
        chart.fit_content();
        chart.build_frame();
        chart
    }

    fn minute_bars(first: i64, count: i64) -> Vec<i64> {
        (0..count).map(|index| first + index * MINUTE).collect()
    }

    fn point(logical: f64, price: f64) -> DrawingPoint {
        DrawingPoint { logical, price }
    }

    fn stair_path(chart: &mut ChartEngine, logicals: [f64; 5]) -> DrawingId {
        let prices = [100.0, 100.0, 101.0, 101.0, 102.0];
        chart
            .add_drawing(
                DrawingKind::Path,
                0,
                logicals
                    .iter()
                    .zip(prices)
                    .map(|(&logical, price)| point(logical, price))
                    .collect(),
                None,
            )
            .unwrap()
    }

    fn logicals(chart: &ChartEngine, index: usize) -> Vec<f64> {
        chart.drawings[index]
            .points
            .iter()
            .map(|point| point.logical)
            .collect()
    }

    fn assert_logicals(actual: &[f64], expected: &[f64]) {
        assert_eq!(actual.len(), expected.len(), "{actual:?} vs {expected:?}");
        for (actual_value, expected_value) in actual.iter().zip(expected) {
            assert!(
                (actual_value - expected_value).abs() < 1e-9,
                "{actual:?} vs {expected:?}"
            );
        }
    }

    #[test]
    fn a_stair_path_past_the_newest_bar_keeps_its_shape_when_the_edge_gap_changes() {
        // Saved with an even one-minute edge; restored where the last bar follows a gap
        // (sparse second bars, a session break). The steps must keep their time extent.
        let mut source = chart_with_bar_times(&minute_bars(0, 11), Some(MINUTE));
        stair_path(&mut source, [12.0, 14.0, 14.0, 16.0, 16.0]);
        let document = source.export_drawings_json().unwrap();

        let mut sparse_tail = minute_bars(0, 9);
        sparse_tail.push(10 * MINUTE);
        let mut restored = chart_with_bar_times(&sparse_tail, Some(MINUTE));
        restored.import_drawings_json(&document).unwrap();

        // 10 bars end at 10 minutes, so the anchors at 12, 14 and 16 minutes sit 2, 4 and 6
        // projection steps past the newest bar.
        assert_logicals(&logicals(&restored, 0), &[11.0, 13.0, 13.0, 15.0, 15.0]);
        let prices = restored.drawings[0]
            .points
            .iter()
            .map(|point| point.price)
            .collect::<Vec<_>>();
        assert_eq!(prices, vec![100.0, 100.0, 101.0, 101.0, 102.0]);
    }

    #[test]
    fn anchors_keep_their_time_across_intervals_and_history_windows() {
        let mut minute = chart_with_bar_times(&minute_bars(0, 30), Some(MINUTE));
        minute
            .add_drawing(
                DrawingKind::TrendLine,
                0,
                vec![point(2.5, 100.0), point(33.0, 101.0)],
                None,
            )
            .unwrap();
        minute
            .add_drawing(
                DrawingKind::TrendLine,
                0,
                vec![point(-4.0, 99.0), point(10.0, 100.0)],
                None,
            )
            .unwrap();
        let document = minute.export_drawings_json().unwrap();

        // Five-minute bars covering the same half hour.
        let five_minutes = (0..6).map(|index| index * 5 * MINUTE).collect::<Vec<_>>();
        let mut restored = chart_with_bar_times(&five_minutes, Some(5 * MINUTE));
        restored.import_drawings_json(&document).unwrap();
        assert_logicals(&logicals(&restored, 0), &[0.5, 6.6]);
        assert_logicals(&logicals(&restored, 1), &[-0.8, 2.0]);

        // A later one-minute window: the same times sit 20 bars earlier.
        let mut later = chart_with_bar_times(&minute_bars(20 * MINUTE, 30), Some(MINUTE));
        later.import_drawings_json(&document).unwrap();
        assert_logicals(&logicals(&later, 0), &[-17.5, 13.0]);
        assert_logicals(&logicals(&later, 1), &[-24.0, -10.0]);
    }

    #[test]
    fn a_document_restored_before_bars_arrive_resolves_against_the_first_bars() {
        let mut source = chart_with_bar_times(&minute_bars(0, 11), Some(MINUTE));
        stair_path(&mut source, [4.0, 6.0, 6.0, 12.0, 12.0]);
        let document = source.export_drawings_json().unwrap();

        let mut restored = ChartEngine::new(800.0, 500.0, 1.0);
        restored.set_future_time_projection(Some(MINUTE), 512);
        restored.import_drawings_json(&document).unwrap();
        // Still waiting for bars, the document round-trips the saved times unchanged.
        let waiting: Value =
            serde_json::from_str(&restored.export_drawings_json().unwrap()).unwrap();
        assert_eq!(waiting["drawings"][0]["points"][3]["time"], 720.0);

        let window = minute_bars(3 * MINUTE, 6);
        let times = window.iter().map(|&time| time as f64).collect::<Vec<_>>();
        let values = vec![100.0; times.len()];
        restored
            .set_series_data(0, &times, &values, &values, &values, &values)
            .unwrap();
        assert_logicals(&logicals(&restored, 0), &[1.0, 3.0, 3.0, 9.0, 9.0]);
    }

    #[test]
    fn import_replaces_drawings_as_a_restore_not_an_edit() {
        let mut source = chart_with_bar_times(&minute_bars(0, 11), Some(MINUTE));
        let path = stair_path(&mut source, [1.0, 2.0, 2.0, 3.0, 3.0]);
        source.set_drawing_locked(path, true);
        source
            .add_drawing(
                DrawingKind::BarsPattern,
                0,
                vec![point(2.0, 100.0), point(5.0, 100.0), point(7.0, 100.0)],
                None,
            )
            .unwrap();
        let frozen = source.drawings[1].bars_pattern.clone();
        assert!(!frozen.is_empty());
        let document = source.export_drawings_json().unwrap();

        let mut restored = chart_with_bar_times(&minute_bars(0, 11), Some(MINUTE));
        let existing = stair_path(&mut restored, [5.0, 6.0, 6.0, 7.0, 7.0]);
        let revision = restored.drawing_revision();
        let imported = restored.import_drawings_json(&document).unwrap();

        assert_eq!(imported.len(), 2);
        assert_eq!(imported[0].document_id, Some(path));
        assert!(imported.iter().all(|drawing| drawing.id > existing));
        assert_eq!(restored.drawings.len(), 2);
        assert!(restored.drawings[0].locked);
        assert_eq!(restored.drawings[1].bars_pattern, frozen);
        assert_ne!(restored.drawing_revision(), revision);
        assert!(!restored.undo(), "a restore is not an undoable edit");
        assert_eq!(restored.drawings.len(), 2);
    }

    #[test]
    fn an_invalid_document_leaves_the_drawings_untouched() {
        let mut chart = chart_with_bar_times(&minute_bars(0, 11), Some(MINUTE));
        stair_path(&mut chart, [1.0, 2.0, 2.0, 3.0, 3.0]);
        let mut document: Value =
            serde_json::from_str(&chart.export_drawings_json().unwrap()).unwrap();
        let revision = chart.drawing_revision();

        document["drawings"][0]["pane_index"] = Value::from(3);
        let error = chart
            .import_drawings_json(&document.to_string())
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidData);

        document["schema_version"] = Value::from(2);
        let error = chart
            .import_drawings_json(&document.to_string())
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::PersistenceVersionError);

        let error = chart.import_drawings_json("[]").unwrap_err();
        assert_eq!(error.code, ErrorCode::SerializationError);

        assert_eq!(chart.drawings.len(), 1);
        assert_eq!(chart.drawing_revision(), revision);
    }

    const FIXTURE_DOCUMENT: &str = include_str!("../../fixtures/drawings/v0_1_1_document.json");
    const FIXTURE_CLIPBOARD: &str = include_str!("../../fixtures/drawings/v0_1_1_clipboard.json");
    const FIXTURE_SYNC: &str = include_str!("../../fixtures/drawings/v0_1_1_sync.json");

    /// The bars the 0.1.1 fixtures were saved over, with an RSI study in pane 1.
    fn rsi_chart() -> ChartEngine {
        let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
        let times = (0..20)
            .map(|index| f64::from(1_700_000_000 + index * 60))
            .collect::<Vec<_>>();
        let values = (0..20)
            .map(|index| 100.0 + f64::from(index))
            .collect::<Vec<_>>();
        chart
            .set_series_data(0, &times, &values, &values, &values, &values)
            .unwrap();
        let rsi = chart.add_indicator_kind(0, crate::IndicatorKind::Rsi { period: 14 }, None);
        assert_eq!(chart.series_entry(rsi[0]).unwrap().pane_index, 1);
        chart.build_frame();
        chart
    }

    /// A chart with one undoable drawing in the main pane and one in the RSI pane.
    fn edited_rsi_chart() -> ChartEngine {
        let mut chart = rsi_chart();
        chart
            .add_drawing(
                DrawingKind::TrendLine,
                0,
                vec![point(2.0, 101.0), point(8.0, 107.0)],
                None,
            )
            .unwrap();
        chart
            .add_drawing(DrawingKind::HorizontalLine, 1, vec![point(5.0, 70.0)], None)
            .unwrap();
        chart
    }

    fn expect_rejected(chart: &mut ChartEngine, document: &str, code: ErrorCode) -> ChartError {
        let before = chart.drawings_json();
        let revision = chart.drawing_revision();
        let next_id = chart.next_drawing_id;
        let error = chart.import_drawings_json(document).unwrap_err();
        assert_eq!(error.code, code, "{}", error.message());
        assert_eq!(chart.drawings_json(), before);
        assert_eq!(chart.drawing_revision(), revision);
        assert_eq!(chart.next_drawing_id, next_id);
        error
    }

    fn exported(chart: &ChartEngine) -> Value {
        serde_json::from_str(&chart.export_drawings_json().unwrap()).unwrap()
    }

    #[test]
    fn drawings_return_to_their_indicator_pane() {
        let source = edited_rsi_chart();
        let document = source.export_drawings_json().unwrap();
        let mut restored = rsi_chart();
        restored.import_drawings_json(&document).unwrap();
        let panes = restored
            .drawings
            .iter()
            .map(|drawing| drawing.pane_index)
            .collect::<Vec<_>>();
        assert_eq!(panes, vec![0, 1]);

        // Without the RSI pane the import is refused rather than moving the drawing.
        let mut bare = chart_with_bar_times(&minute_bars(0, 11), Some(MINUTE));
        expect_rejected(&mut bare, &document, ErrorCode::InvalidData);
        assert!(bare.drawings.is_empty());
    }

    #[test]
    fn undoing_the_indicator_under_imported_drawings_detaches_them_like_remove_pane() {
        let mut chart = rsi_chart();
        let line = chart.add_series(crate::SeriesKind::Line);
        chart.set_series_pane(line, 2, None);
        assert_eq!(chart.series_entry(line).unwrap().pane_index, 2);
        for pane in [1, 2] {
            chart
                .add_drawing(
                    DrawingKind::HorizontalLine,
                    pane,
                    vec![point(5.0, 70.0)],
                    None,
                )
                .unwrap();
        }
        let document = chart.export_drawings_json().unwrap();
        chart.import_drawings_json(&document).unwrap();

        // The drawing edits are forgotten, so undo removes the RSI study and its pane collapses.
        assert!(chart.undo());
        assert_eq!(chart.panes.len(), 2);
        assert_eq!(chart.series_entry(line).unwrap().pane_index, 1);
        let panes = chart
            .drawings
            .iter()
            .map(|drawing| drawing.pane_index)
            .collect::<Vec<_>>();
        assert_eq!(panes, vec![crate::PANELESS, 1]);
        chart.build_frame();
    }

    /// A named corruption of a valid document and the error code import must report for it.
    type RejectionCase = (&'static str, fn(&mut Value), ErrorCode);

    #[test]
    fn every_rejection_leaves_drawings_and_undo_intact() {
        let mut chart = edited_rsi_chart();
        let valid = exported(&chart);
        let cases: [RejectionCase; 7] = [
            (
                "duplicate id",
                |doc| doc["drawings"][1]["id"] = doc["drawings"][0]["id"].clone(),
                ErrorCode::InvalidData,
            ),
            (
                "unsafe value",
                |doc| doc["drawings"][0]["points"][0]["price"] = Value::from(1e300),
                ErrorCode::InvalidData,
            ),
            (
                "oversized color",
                |doc| doc["drawings"][0]["color"] = Value::from("#".repeat(300)),
                ErrorCode::ResourceLimit,
            ),
            (
                "oversized text",
                |doc| doc["drawings"][0]["text"] = Value::from("x".repeat(70_000)),
                ErrorCode::ResourceLimit,
            ),
            (
                "missing pane",
                |doc| doc["drawings"][1]["pane_index"] = Value::from(2),
                ErrorCode::InvalidData,
            ),
            (
                "version",
                |doc| doc["schema_version"] = Value::from(2),
                ErrorCode::PersistenceVersionError,
            ),
            (
                "too many drawings",
                |doc| {
                    let item = doc["drawings"][1].clone();
                    let items = (1..=crate::PERSISTENCE_MAX_DRAWINGS + 1)
                        .map(|id| {
                            let mut item = item.clone();
                            item["id"] = Value::from(id);
                            item
                        })
                        .collect::<Vec<_>>();
                    doc["drawings"] = Value::from(items);
                },
                ErrorCode::ResourceLimit,
            ),
        ];
        for (name, edit, code) in cases {
            let mut document = valid.clone();
            edit(&mut document);
            let error = expect_rejected(&mut chart, &document.to_string(), code);
            assert!(!error.message().is_empty(), "{name}");
        }
        assert!(chart.undo(), "a failed import keeps the undo history");
        assert_eq!(chart.drawings.len(), 1);
    }

    #[test]
    fn invalid_known_option_values_stay_ignored() {
        let mut chart = edited_rsi_chart();
        let mut document = exported(&chart);
        document["drawings"][0]["color"] = Value::from("not a color");
        document["drawings"][0]["width"] = Value::from(-4);
        chart.import_drawings_json(&document.to_string()).unwrap();
        assert_eq!(chart.drawings[0].color, crate::DRAWING_DEFAULT_COLOR);
        assert!(chart.drawings[0].width > 0.0);
    }

    #[test]
    fn clipboard_data_is_refused_with_a_pointer_to_paste() {
        let mut chart = edited_rsi_chart();
        let error = expect_rejected(&mut chart, FIXTURE_CLIPBOARD, ErrorCode::SerializationError);
        assert!(
            error.message().contains("paste_drawings"),
            "{}",
            error.message()
        );
    }

    #[test]
    fn export_refuses_more_drawings_than_import_accepts() {
        let mut chart = rsi_chart();
        chart.drawings = (1..=u32::try_from(crate::PERSISTENCE_MAX_DRAWINGS).unwrap() + 1)
            .map(|id| Drawing::saved(id, DrawingKind::HorizontalLine, 0, vec![point(1.0, 1.0)]))
            .collect();
        let error = chart.export_drawings_json().unwrap_err();
        assert_eq!(error.code, ErrorCode::ResourceLimit);
        assert!(error.message().contains("drawings"), "{}", error.message());

        // At the count limit, full option sets already pass the byte limit: still refused whole.
        chart.drawings.pop();
        let error = chart.export_drawings_json().unwrap_err();
        assert_eq!(error.code, ErrorCode::ResourceLimit);

        // Whatever export does write, import accepts.
        chart.drawings.truncate(5_000);
        let document = chart.export_drawings_json().unwrap();
        assert!(document.len() <= PERSISTENCE_MAX_DOCUMENT_BYTES);
        let mut restored = rsi_chart();
        assert_eq!(
            restored.import_drawings_json(&document).unwrap().len(),
            5_000
        );
    }

    #[test]
    fn copy_above_the_clipboard_limit_reports_the_limit() {
        let mut chart = rsi_chart();
        let ids = (0..2)
            .map(|_| {
                chart
                    .add_drawing(
                        DrawingKind::Text,
                        0,
                        vec![point(1.0, 101.0)],
                        Some(&serde_json::json!({ "text": "x".repeat(40_000) }).to_string()),
                    )
                    .unwrap()
            })
            .collect::<Vec<_>>();
        let error = chart.copy_drawings_json(&ids).unwrap_err();
        assert_eq!(error.code, ErrorCode::ResourceLimit);
        assert!(
            error.message().contains("size limit"),
            "{}",
            error.message()
        );
        assert!(chart.copy_drawings_json(&ids[..1]).is_ok());
    }

    #[test]
    fn saves_written_by_0_1_1_still_load() {
        let mut restored = rsi_chart();
        let imported = restored.import_drawings_json(FIXTURE_DOCUMENT).unwrap();
        assert_eq!(imported.len(), 2);
        assert_eq!(restored.drawings[1].pane_index, 1);
        assert_eq!(restored.drawings[0].text, "main");
        assert_logicals(&logicals(&restored, 0), &[2.0, 8.0]);

        let mut synced = rsi_chart();
        assert!(synced.apply_drawing_sync_payload_json(FIXTURE_SYNC));
        assert_eq!(synced.drawings.len(), 2);
        assert_eq!(synced.drawings[1].pane_index, 1);

        let mut pasted = rsi_chart();
        let ids = pasted
            .paste_drawings_json(FIXTURE_CLIPBOARD, 0, 1.0, 0.0)
            .unwrap();
        assert_eq!(ids.len(), 2);
        assert_eq!(pasted.drawings[0].color, "#ff0000");
    }
}
