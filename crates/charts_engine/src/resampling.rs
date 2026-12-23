//! Engine-owned OHLCV resampling and host-calendar boundary aggregation.
//!
//! The host supplies UTC session/period boundaries (with session identity, optional trading date,
//! and segment type). The engine has no trading-session or timezone fallback: a row outside
//! active boundaries is treated as closed-exchange activity and excluded. Display time-zone
//! settings never influence aggregation.

use std::collections::{HashSet, VecDeque};
use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::{ChartEngine, SeriesId, SeriesKind};

pub const MAX_RESAMPLE_BOUNDARIES: usize = 20_000;
pub const MAX_RESAMPLED_SERIES: usize = 32;
/// Hard ceiling on emitted buckets (including open-session gap bars) to prevent unbounded memory
/// growth on degenerate boundary/interval combinations.
pub const MAX_RESAMPLED_BARS: usize = 200_000;

/// Civil trading date (`YYYY-MM-DD`) assigned by the host's exchange calendar.
///
/// An overnight futures session opening on Sunday evening (e.g. 2026-03-08 22:00 UTC) can carry
/// Monday's trading date (`2026-03-09`) so daily, weekly, monthly, and session-reset calculations
/// group it with Monday's trading day deterministically.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TradingDate {
    year: i16,
    month: u8,
    day: u8,
}

impl TradingDate {
    /// Construct a validated proleptic Gregorian calendar date in `0000-01-01..=9999-12-31`.
    #[must_use]
    pub const fn from_ymd(year: i32, month: u32, day: u32) -> Option<Self> {
        if year < 0 || year > 9999 || month < 1 || month > 12 || day < 1 {
            return None;
        }
        let max_day = days_in_month(year, month);
        if day > max_day {
            return None;
        }
        Some(Self {
            year: year as i16,
            month: month as u8,
            day: day as u8,
        })
    }

    /// Parse a strict ISO-8601 `"YYYY-MM-DD"` date string.
    #[must_use]
    pub fn parse(input: &str) -> Option<Self> {
        let bytes = input.as_bytes();
        if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
            return None;
        }
        if !bytes[0..4].iter().all(u8::is_ascii_digit)
            || !bytes[5..7].iter().all(u8::is_ascii_digit)
            || !bytes[8..10].iter().all(u8::is_ascii_digit)
        {
            return None;
        }
        let year = input[0..4].parse::<i32>().ok()?;
        let month = input[5..7].parse::<u32>().ok()?;
        let day = input[8..10].parse::<u32>().ok()?;
        Self::from_ymd(year, month, day)
    }

    /// Derive the UTC civil date of a UTC timestamp in seconds.
    #[must_use]
    pub const fn from_utc_timestamp(seconds: i64) -> Option<Self> {
        let days = seconds.div_euclid(86_400);
        let (year, month, day) = civil_from_days(days);
        Self::from_ymd(year, month, day)
    }

    #[must_use]
    pub const fn year(self) -> i32 {
        self.year as i32
    }

    #[must_use]
    pub const fn month(self) -> u32 {
        self.month as u32
    }

    #[must_use]
    pub const fn day(self) -> u32 {
        self.day as u32
    }

    /// Days since `1970-01-01` (Howard Hinnant's proleptic Gregorian formula).
    #[must_use]
    pub const fn days_since_epoch(self) -> i64 {
        days_from_civil(self.year as i32, self.month as u32, self.day as u32)
    }

    /// Days since `1970-01-01` of the Monday starting this trading date's calendar week.
    #[must_use]
    pub const fn week_start_days(self) -> i64 {
        let days = self.days_since_epoch();
        // 1970-01-01 was a Thursday (weekday 3 when Monday = 0).
        let weekday_mon0 = (days + 3).rem_euclid(7);
        days - weekday_mon0
    }

    #[must_use]
    pub fn to_iso_string(self) -> String {
        format!("{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

impl fmt::Display for TradingDate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

impl Serialize for TradingDate {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_iso_string())
    }
}

impl<'de> Deserialize<'de> for TradingDate {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        Self::parse(&raw).ok_or_else(|| {
            serde::de::Error::custom(format!("invalid trading date '{raw}', expected YYYY-MM-DD"))
        })
    }
}

const fn is_leap_year(year: i32) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

const fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap_year(year) {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

const fn days_from_civil(year: i32, month: u32, day: u32) -> i64 {
    let y = year as i64 - if month <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 }.div_euclid(400);
    let yoe = y - era * 400;
    let m = month as i64;
    let d = day as i64;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2).div_euclid(5) + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

const fn civil_from_days(days: i64) -> (i32, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 }.div_euclid(146_097);
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + if m <= 2 { 1 } else { 0 };
    (year as i32, m as u32, d as u32)
}

/// Exchange trading-window segment classification supplied by the host calendar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionSegment {
    /// Regular trading hours (default when omitted).
    #[default]
    Regular,
    /// Pre-market extended hours.
    PreMarket,
    /// Post-market / after-hours extended session.
    PostMarket,
    /// Overnight electronic session (e.g., Globex evening session assigned to next trading day).
    Overnight,
    /// Exchange opening, closing, or intraday auction window.
    Auction,
}

/// Regular vs. extended trading-hours scope for calendar aggregation and analytics.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionHoursMode {
    /// Regular trading hours (`Regular`) only.
    #[default]
    Regular,
    /// Regular plus extended hours (`Regular`, `PreMarket`, `PostMarket`, `Overnight`).
    Extended,
}

/// Deterministic filter selecting which host-supplied trading windows participate in aggregation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SessionFilter {
    pub hours: SessionHoursMode,
    pub include_auctions: bool,
}

impl SessionFilter {
    #[must_use]
    pub const fn regular() -> Self {
        Self {
            hours: SessionHoursMode::Regular,
            include_auctions: false,
        }
    }

    #[must_use]
    pub const fn extended() -> Self {
        Self {
            hours: SessionHoursMode::Extended,
            include_auctions: false,
        }
    }

    #[must_use]
    pub const fn all() -> Self {
        Self {
            hours: SessionHoursMode::Extended,
            include_auctions: true,
        }
    }

    #[must_use]
    pub const fn with_auctions(mut self, include_auctions: bool) -> Self {
        self.include_auctions = include_auctions;
        self
    }

    #[must_use]
    pub const fn matches(self, segment: SessionSegment) -> bool {
        match segment {
            SessionSegment::Regular => true,
            SessionSegment::PreMarket | SessionSegment::PostMarket | SessionSegment::Overnight => {
                matches!(self.hours, SessionHoursMode::Extended)
            }
            SessionSegment::Auction => self.include_auctions,
        }
    }
}

/// Aggregation cadence driven by host-resolved trading windows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResamplePeriod {
    /// Fixed-width intraday buckets (`interval_seconds`), restarting at each active trading window.
    #[default]
    Intraday,
    /// One bar per trading day (grouped by `trading_date`, falling back to `session_id`).
    Day,
    /// One bar per trading week (Monday-anchored week of `trading_date`, or UTC week of `start_time`).
    Week,
    /// One bar per trading month (`(year, month)` of `trading_date`, or UTC month of `start_time`).
    Month,
}

/// How buckets with absent data during an open trading session are handled.
///
/// Closed-exchange intervals (weekends, holidays, lunch breaks, out-of-scope segments) are NEVER
/// synthesized under any policy.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionGapPolicy {
    /// Omit open-session buckets with no finite source rows (legacy default).
    #[default]
    Omit,
    /// Emit explicit whitespace (`NaN` OHLC, `0.0` volume, `source_rows = 0`, `is_gap = true`)
    /// for empty open-session buckets within the active data span.
    Whitespace,
    /// Carry forward the prior bucket's close (`O=H=L=C=prev_close`, `volume = 0.0`,
    /// `source_rows = 0`, `is_gap = true`) for empty open-session buckets within the active span.
    CarryForward,
}

/// Whether in-progress (unclosed) buckets are exposed or withheld until bucket close.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PartialBarPolicy {
    /// Include forming/developing partial buckets.
    #[default]
    Include,
    /// Expose a bucket / higher-timeframe result only after its effective `end_time` has closed.
    ConfirmedOnly,
}

/// Host-resolved UTC trading window.
///
/// All windows are start-inclusive (`[start_time, end_time)`) in UTC seconds. Multiple windows
/// sharing a `session_id` (and `trading_date`) model split sessions (e.g. morning + afternoon
/// across a lunch break) or multi-segment sessions (e.g. overnight + regular + auctions).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResampleBoundary {
    /// Inclusive UTC timestamp in seconds.
    pub start_time: i64,
    /// Exclusive UTC timestamp in seconds.
    pub end_time: i64,
    /// Opaque host identity shared by windows belonging to the same trading session.
    pub session_id: u64,
    /// Exchange-assigned trading date (`YYYY-MM-DD`). Optional for legacy boundaries.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trading_date: Option<TradingDate>,
    /// Segment classification (`regular` by default when omitted).
    #[serde(default)]
    pub segment: SessionSegment,
}

impl ResampleBoundary {
    #[must_use]
    pub const fn new(start_time: i64, end_time: i64, session_id: u64) -> Self {
        Self {
            start_time,
            end_time,
            session_id,
            trading_date: None,
            segment: SessionSegment::Regular,
        }
    }

    #[must_use]
    pub const fn with_trading_date(mut self, trading_date: TradingDate) -> Self {
        self.trading_date = Some(trading_date);
        self
    }

    #[must_use]
    pub const fn with_segment(mut self, segment: SessionSegment) -> Self {
        self.segment = segment;
        self
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResampleOptions {
    /// Aggregation period (`intraday` by default when omitted).
    #[serde(default)]
    pub period: ResamplePeriod,
    /// Width of one intraday bar in seconds. Required (`> 0`) for `ResamplePeriod::Intraday`;
    /// ignored for `Day`, `Week`, and `Month`.
    #[serde(default)]
    pub interval_seconds: u32,
    pub boundaries: Vec<ResampleBoundary>,
    /// Session segment filter (regular hours without auctions by default).
    #[serde(default)]
    pub session_filter: SessionFilter,
    /// Open-session absent-data handling (never synthesizes closed-exchange intervals).
    #[serde(default)]
    pub gap_policy: SessionGapPolicy,
    /// Partial-bar policy (`include` by default for resampled series).
    #[serde(default)]
    pub partial_bar_policy: PartialBarPolicy,
}

impl ResampleOptions {
    #[must_use]
    pub fn intraday(interval_seconds: u32, boundaries: Vec<ResampleBoundary>) -> Self {
        Self {
            period: ResamplePeriod::Intraday,
            interval_seconds,
            boundaries,
            ..Self::default()
        }
    }

    #[must_use]
    pub fn daily(boundaries: Vec<ResampleBoundary>) -> Self {
        Self {
            period: ResamplePeriod::Day,
            interval_seconds: 0,
            boundaries,
            ..Self::default()
        }
    }

    #[must_use]
    pub fn weekly(boundaries: Vec<ResampleBoundary>) -> Self {
        Self {
            period: ResamplePeriod::Week,
            interval_seconds: 0,
            boundaries,
            ..Self::default()
        }
    }

    #[must_use]
    pub fn monthly(boundaries: Vec<ResampleBoundary>) -> Self {
        Self {
            period: ResamplePeriod::Month,
            interval_seconds: 0,
            boundaries,
            ..Self::default()
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResampledBar {
    /// Effective bucket start time (inclusive UTC seconds; equals `start_time`).
    pub timestamp: i64,
    /// Effective bucket start time (inclusive UTC seconds).
    pub start_time: i64,
    /// Effective bucket close time (exclusive UTC seconds, clamped to active window close).
    pub end_time: i64,
    pub session_id: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trading_date: Option<TradingDate>,
    pub segment: SessionSegment,
    pub open: f64,
    pub high: f64,
    pub low: f64,
    pub close: f64,
    pub volume: f64,
    pub source_rows: u32,
    /// True when this bar represents absent data during an open trading session.
    pub is_gap: bool,
    /// True when the bucket has not closed relative to the latest observed clock/timestamp.
    pub is_partial: bool,
}

/// Classification of a UTC timestamp against host-supplied trading windows and series data.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum SessionTimestampStatus {
    /// Exchange is closed (weekend, holiday, lunch break, or filtered-out segment).
    Closed,
    /// Exchange is open and the queried series contains a finite bar at `timestamp`.
    #[serde(rename_all = "camelCase")]
    OpenWithData {
        session_id: u64,
        #[serde(skip_serializing_if = "Option::is_none")]
        trading_date: Option<TradingDate>,
        segment: SessionSegment,
        window_start_time: i64,
        window_end_time: i64,
    },
    /// Exchange is open, but the queried series has absent/whitespace data at `timestamp`.
    #[serde(rename_all = "camelCase")]
    OpenNoData {
        session_id: u64,
        #[serde(skip_serializing_if = "Option::is_none")]
        trading_date: Option<TradingDate>,
        segment: SessionSegment,
        window_start_time: i64,
        window_end_time: i64,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ResampleError {
    UnknownSeries(SeriesId),
    UnsupportedSource(SeriesId),
    UnsupportedTarget(SeriesId),
    InvalidInterval,
    InvalidBoundaries,
    TooManyBoundaries,
    TooManySeries,
    DependencyCycle,
}

impl std::fmt::Display for ResampleError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnknownSeries(id) => write!(f, "unknown series {id}"),
            Self::UnsupportedSource(id) => write!(f, "series {id} is not an OHLC source"),
            Self::UnsupportedTarget(id) => write!(f, "series {id} is not a compatible target"),
            Self::InvalidInterval => write!(f, "resample interval must be greater than zero"),
            Self::InvalidBoundaries => write!(
                f,
                "resample boundaries must be ordered, disjoint, monotonic in trading_date, and non-empty"
            ),
            Self::TooManyBoundaries => write!(f, "resample boundary limit exceeded"),
            Self::TooManySeries => write!(f, "resampled-series limit exceeded"),
            Self::DependencyCycle => {
                write!(f, "resampling dependencies may not be chained or cyclic")
            }
        }
    }
}

impl std::error::Error for ResampleError {}

#[derive(Clone, Debug)]
pub(crate) struct ResampleBinding {
    pub(crate) source: SeriesId,
    pub(crate) volume_source: Option<SeriesId>,
    pub(crate) target: SeriesId,
    pub(crate) volume_target: Option<SeriesId>,
    pub(crate) options: ResampleOptions,
    pub(crate) bars: Vec<ResampledBar>,
}

impl ChartEngine {
    pub fn configure_resampled_series(
        &mut self,
        source: SeriesId,
        volume_source: Option<SeriesId>,
        target: SeriesId,
        volume_target: Option<SeriesId>,
        options: ResampleOptions,
    ) -> Result<(), ResampleError> {
        validate_resample_options(&options)?;
        if self.resampled_series.len() >= MAX_RESAMPLED_SERIES
            && !self.resampled_series.contains_key(&target)
        {
            return Err(ResampleError::TooManySeries);
        }
        let kind = |id| self.series_entry(id).map(|entry| entry.kind);
        if !matches!(
            kind(source),
            Some(SeriesKind::Candlestick | SeriesKind::Bar)
        ) {
            return Err(if kind(source).is_none() {
                ResampleError::UnknownSeries(source)
            } else {
                ResampleError::UnsupportedSource(source)
            });
        }
        if !matches!(
            kind(target),
            Some(SeriesKind::Candlestick | SeriesKind::Bar)
        ) {
            return Err(if kind(target).is_none() {
                ResampleError::UnknownSeries(target)
            } else {
                ResampleError::UnsupportedTarget(target)
            });
        }
        for id in [volume_source, volume_target].into_iter().flatten() {
            if !matches!(kind(id), Some(SeriesKind::Histogram)) {
                return Err(if kind(id).is_none() {
                    ResampleError::UnknownSeries(id)
                } else {
                    ResampleError::UnsupportedTarget(id)
                });
            }
        }
        let owned = self
            .resampled_series
            .values()
            .flat_map(|binding| [Some(binding.target), binding.volume_target])
            .flatten()
            .collect::<HashSet<_>>();
        if source == target
            || volume_source == Some(target)
            || volume_source.is_some_and(|id| volume_target == Some(id))
            || owned.contains(&source)
            || volume_source.is_some_and(|id| owned.contains(&id))
            || self.resampled_series.values().any(|binding| {
                binding.target == target && binding.source != source
                    || binding.volume_target == Some(target)
                    || volume_target
                        .is_some_and(|id| binding.target == id || binding.volume_target == Some(id))
            })
        {
            return Err(ResampleError::DependencyCycle);
        }
        self.resampled_series.insert(
            target,
            ResampleBinding {
                source,
                volume_source,
                target,
                volume_target,
                options,
                bars: Vec::new(),
            },
        );
        self.refresh_resampled_target(target)
    }

    pub fn resampled_bars(&self, target: SeriesId) -> Option<&[ResampledBar]> {
        Some(&self.resampled_series.get(&target)?.bars)
    }

    /// Classify a UTC timestamp (seconds) against host-resolved trading windows and a live series,
    /// explicitly distinguishing a closed exchange from absent data during an open session.
    pub fn classify_session_timestamp(
        &self,
        series: SeriesId,
        boundaries: &[ResampleBoundary],
        filter: SessionFilter,
        timestamp: i64,
    ) -> Result<SessionTimestampStatus, ResampleError> {
        validate_resample_boundaries(boundaries, false)?;
        let (times, values) = self
            .data
            .series_data(series)
            .ok_or(ResampleError::UnknownSeries(series))?;
        let active = filter_boundaries(boundaries, filter);
        let idx = active.partition_point(|boundary| boundary.end_time <= timestamp);
        let Some(window) = active
            .get(idx)
            .filter(|boundary| boundary.start_time <= timestamp)
        else {
            return Ok(SessionTimestampStatus::Closed);
        };
        let has_finite = times
            .binary_search(&timestamp)
            .ok()
            .is_some_and(|row| values[3][row].is_finite());
        if has_finite {
            Ok(SessionTimestampStatus::OpenWithData {
                session_id: window.session_id,
                trading_date: window.trading_date,
                segment: window.segment,
                window_start_time: window.start_time,
                window_end_time: window.end_time,
            })
        } else {
            Ok(SessionTimestampStatus::OpenNoData {
                session_id: window.session_id,
                trading_date: window.trading_date,
                segment: window.segment,
                window_start_time: window.start_time,
                window_end_time: window.end_time,
            })
        }
    }

    pub(crate) fn refresh_resampled_dependents_for(&mut self, sources: &[SeriesId]) {
        let (target_changes, need_reindex) = self.refresh_resampled_dependents_deferred(sources);
        if target_changes.is_empty() {
            return;
        }
        if need_reindex {
            self.data.finish_deferred_reindex();
        }
        self.propagate_series_changes_no_resample(&target_changes);
        self.invalidate_frame_scene();
    }

    /// Recompute every resampled target depending on `sources` and install its columns without
    /// rebuilding the shared merged timeline yet, so a parent commit can execute one final
    /// `finish_deferred_reindex()` covering both sources and derived targets together.
    pub(crate) fn refresh_resampled_dependents_deferred(
        &mut self,
        sources: &[SeriesId],
    ) -> (Vec<(SeriesId, crate::indicators::IndicatorChange)>, bool) {
        if sources.is_empty() || self.resampled_series.is_empty() {
            return (Vec::new(), false);
        }
        let mut targets = self
            .resampled_series
            .values()
            .filter(|binding| {
                sources.contains(&binding.source)
                    || binding
                        .volume_source
                        .is_some_and(|vol| sources.contains(&vol))
            })
            .map(|binding| binding.target)
            .collect::<Vec<_>>();
        targets.sort_unstable();
        targets.dedup();
        let mut all_changes = Vec::new();
        let mut any_need_reindex = false;
        for target in targets {
            if let Ok((changes, need_reindex)) = self.refresh_resampled_target_deferred(target) {
                all_changes.extend(changes);
                any_need_reindex |= need_reindex;
            }
        }
        (all_changes, any_need_reindex)
    }

    /// Rebuild every resampled target from its currently visible source rows. A replay clock
    /// change must do this: a target bar built from the full source would otherwise keep the
    /// high, low, and close of source rows the clock hides.
    pub(crate) fn refresh_all_resampled_targets(&mut self) {
        let mut targets = self.resampled_series.keys().copied().collect::<Vec<_>>();
        targets.sort_unstable();
        if targets.is_empty() {
            return;
        }
        let mut all_changes = Vec::new();
        let mut any_need_reindex = false;
        for target in targets {
            if let Ok((changes, need_reindex)) = self.refresh_resampled_target_deferred(target) {
                all_changes.extend(changes);
                any_need_reindex |= need_reindex;
            }
        }
        if any_need_reindex {
            self.data.finish_deferred_reindex();
        }
        if !all_changes.is_empty() {
            self.propagate_series_changes_no_resample(&all_changes);
            self.invalidate_frame_scene();
        }
    }

    fn refresh_resampled_target(&mut self, target: SeriesId) -> Result<(), ResampleError> {
        let (target_changes, need_reindex) = self.refresh_resampled_target_deferred(target)?;
        if need_reindex {
            self.data.finish_deferred_reindex();
        }
        self.propagate_series_changes_no_resample(&target_changes);
        self.invalidate_frame_scene();
        Ok(())
    }

    fn refresh_resampled_target_deferred(
        &mut self,
        target: SeriesId,
    ) -> Result<(Vec<(SeriesId, crate::indicators::IndicatorChange)>, bool), ResampleError> {
        let (source, volume_source, volume_target, options) = {
            let binding = self
                .resampled_series
                .get(&target)
                .ok_or(ResampleError::UnknownSeries(target))?;
            (
                binding.source,
                binding.volume_source,
                binding.volume_target,
                binding.options.clone(),
            )
        };
        let (times, columns) = self
            .data
            .series_data(source)
            .ok_or(ResampleError::UnknownSeries(source))?;
        let volume = volume_source.and_then(|id| self.data.series_data(id));
        let replay_cutoff = self.data.time_cutoff();
        let (bars, _) = resample_rows_with_mapping(times, columns, volume, &options, replay_cutoff);
        let out_times = bars.iter().map(|bar| bar.timestamp).collect::<Vec<_>>();
        let open = bars.iter().map(|bar| bar.open).collect::<Vec<_>>();
        let high = bars.iter().map(|bar| bar.high).collect::<Vec<_>>();
        let low = bars.iter().map(|bar| bar.low).collect::<Vec<_>>();
        let close = bars.iter().map(|bar| bar.close).collect::<Vec<_>>();
        let target_times_unchanged =
            self.data.series_all_times(target) == Some(out_times.as_slice());
        let vol_times_unchanged = volume_target
            .is_none_or(|vt| self.data.series_all_times(vt) == Some(out_times.as_slice()));
        let target_prev_gen = self.data.series_generation(target).unwrap_or(0);
        self.install_series_columns_deferred(target, out_times.clone(), open, high, low, close);
        let target_evicted = self.enforce_series_cap_deferred(target).is_some();
        let mut target_changes = vec![(
            target,
            crate::indicators::IndicatorChange {
                from: 0,
                previous_generation: target_prev_gen,
                full_replace: true,
            },
        )];
        let mut vol_evicted = false;
        if let Some(volume_target) = volume_target {
            let vol_prev_gen = self.data.series_generation(volume_target).unwrap_or(0);
            let values = bars.iter().map(|bar| bar.volume).collect::<Vec<_>>();
            self.install_series_columns_deferred(
                volume_target,
                out_times,
                values.clone(),
                values.clone(),
                values.clone(),
                values,
            );
            vol_evicted = self.enforce_series_cap_deferred(volume_target).is_some();
            target_changes.push((
                volume_target,
                crate::indicators::IndicatorChange {
                    from: 0,
                    previous_generation: vol_prev_gen,
                    full_replace: true,
                },
            ));
        }
        let need_reindex =
            !target_times_unchanged || !vol_times_unchanged || target_evicted || vol_evicted;
        if !need_reindex {
            self.data.invalidate_series_min_max_cache(target);
            if let Some(volume_target) = volume_target {
                self.data.invalidate_series_min_max_cache(volume_target);
            }
        }
        // Always invalidate each resampled target's retained frame layer so in-place value
        // corrections repaint updated OHLCV geometry without losing the zero-reindex path.
        self.invalidate_frame_series(target);
        if let Some(volume_target) = volume_target {
            self.invalidate_frame_series(volume_target);
        }
        self.resampled_series
            .get_mut(&target)
            .expect("binding exists")
            .bars = bars;
        Ok((target_changes, need_reindex))
    }

    pub(crate) fn resampling_capacity_bytes(&self) -> usize {
        self.resampled_series
            .values()
            .map(|binding| {
                binding.options.boundaries.capacity() * std::mem::size_of::<ResampleBoundary>()
                    + binding.bars.capacity() * std::mem::size_of::<ResampledBar>()
            })
            .sum::<usize>()
    }
}

pub(crate) fn validate_resample_options(options: &ResampleOptions) -> Result<(), ResampleError> {
    if options.period == ResamplePeriod::Intraday && options.interval_seconds == 0 {
        return Err(ResampleError::InvalidInterval);
    }
    validate_resample_boundaries(&options.boundaries, false)
}

pub(crate) fn validate_resample_boundaries(
    boundaries: &[ResampleBoundary],
    allow_empty: bool,
) -> Result<(), ResampleError> {
    if boundaries.len() > MAX_RESAMPLE_BOUNDARIES {
        return Err(ResampleError::TooManyBoundaries);
    }
    if (!allow_empty && boundaries.is_empty())
        || boundaries
            .iter()
            .any(|boundary| boundary.start_time >= boundary.end_time)
        || boundaries
            .windows(2)
            .any(|pair| pair[0].end_time > pair[1].start_time)
    {
        return Err(ResampleError::InvalidBoundaries);
    }
    let mut last_date: Option<TradingDate> = None;
    for boundary in boundaries {
        if let Some(date) = boundary.trading_date {
            if last_date.is_some_and(|prev| date < prev) {
                return Err(ResampleError::InvalidBoundaries);
            }
            last_date = Some(date);
        }
    }
    Ok(())
}

pub(crate) fn filter_boundaries(
    boundaries: &[ResampleBoundary],
    filter: SessionFilter,
) -> Vec<ResampleBoundary> {
    boundaries
        .iter()
        .copied()
        .filter(|boundary| filter.matches(boundary.segment))
        .collect()
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum CalendarGroupKey {
    Session(u64),
    Day(TradingDate),
    Week(i64),
    Month(i32, u32),
}

pub(crate) fn boundary_day_key(boundary: &ResampleBoundary) -> CalendarGroupKey {
    match boundary.trading_date {
        Some(date) => CalendarGroupKey::Day(date),
        None => CalendarGroupKey::Session(boundary.session_id),
    }
}

pub(crate) fn boundary_week_key(boundary: &ResampleBoundary) -> CalendarGroupKey {
    let date = boundary
        .trading_date
        .or_else(|| TradingDate::from_utc_timestamp(boundary.start_time));
    match date {
        Some(date) => CalendarGroupKey::Week(date.week_start_days()),
        None => CalendarGroupKey::Session(boundary.session_id),
    }
}

pub(crate) fn boundary_month_key(boundary: &ResampleBoundary) -> CalendarGroupKey {
    let date = boundary
        .trading_date
        .or_else(|| TradingDate::from_utc_timestamp(boundary.start_time));
    match date {
        Some(date) => CalendarGroupKey::Month(date.year(), date.month()),
        None => CalendarGroupKey::Session(boundary.session_id),
    }
}

fn resolved_group_segment(group: &[ResampleBoundary]) -> SessionSegment {
    if group
        .iter()
        .any(|boundary| boundary.segment == SessionSegment::Regular)
    {
        SessionSegment::Regular
    } else {
        group[0].segment
    }
}

fn row_ohlc_is_finite(columns: [&[f64]; 4], row: usize) -> bool {
    columns[0][row].is_finite()
        && columns[1][row].is_finite()
        && columns[2][row].is_finite()
        && columns[3][row].is_finite()
}

/// Find the earliest and latest finite source timestamps that fall inside any active boundary.
fn active_finite_time_span(
    times: &[i64],
    columns: [&[f64]; 4],
    active: &[ResampleBoundary],
) -> Option<(i64, i64)> {
    let mut first = None;
    let mut last = None;
    let mut row = 0usize;
    for boundary in active {
        row = row.max(times.partition_point(|&time| time < boundary.start_time));
        while row < times.len() && times[row] < boundary.end_time {
            if row_ohlc_is_finite(columns, row) {
                let t = times[row];
                first.get_or_insert(t);
                last = Some(t);
            }
            row += 1;
        }
    }
    first.zip(last)
}

fn sum_volume_in_range(volume: Option<(&[i64], [&[f64]; 4])>, start: i64, end: i64) -> f64 {
    volume.map_or(0.0, |(volume_times, volume_columns)| {
        let first = volume_times.partition_point(|&time| time < start);
        let finish = volume_times.partition_point(|&time| time < end);
        volume_columns[3][first..finish]
            .iter()
            .copied()
            .filter(|v| v.is_finite())
            .sum()
    })
}

/// Bounded collector retaining the newest `MAX_RESAMPLED_BARS` buckets in chronological order.
///
/// When total emitted buckets exceed `MAX_RESAMPLED_BARS`, oldest buckets are evicted from the
/// front rather than dropping newest market data or subsequent live appends.
struct BoundedBarCollector {
    bars: VecDeque<ResampledBar>,
    dropped: usize,
}

impl BoundedBarCollector {
    fn new() -> Self {
        Self {
            bars: VecDeque::new(),
            dropped: 0,
        }
    }

    fn push(
        &mut self,
        bar: ResampledBar,
        row_ranges: &[std::ops::Range<usize>],
        row_to_bucket: &mut [Option<usize>],
    ) {
        let logical_index = self.dropped + self.bars.len();
        for range in row_ranges {
            for slot in &mut row_to_bucket[range.clone()] {
                *slot = Some(logical_index);
            }
        }
        if self.bars.len() == MAX_RESAMPLED_BARS {
            self.bars.pop_front();
            self.dropped += 1;
        }
        self.bars.push_back(bar);
    }

    fn push_range(
        &mut self,
        bar: ResampledBar,
        range: std::ops::Range<usize>,
        row_to_bucket: &mut [Option<usize>],
    ) {
        self.push(bar, std::slice::from_ref(&range), row_to_bucket);
    }

    fn finish(self, row_to_bucket: &mut [Option<usize>]) -> Vec<ResampledBar> {
        if self.dropped > 0 {
            for slot in row_to_bucket {
                *slot = slot.and_then(|idx| idx.checked_sub(self.dropped));
            }
        }
        Vec::from(self.bars)
    }
}

/// Find the last finite close strictly before `before_time` that lies inside any active boundary.
fn last_finite_close_before(
    times: &[i64],
    columns: [&[f64]; 4],
    active: &[ResampleBoundary],
    before_time: i64,
) -> Option<f64> {
    for boundary in active.iter().rev() {
        if boundary.start_time >= before_time {
            continue;
        }
        let end = boundary.end_time.min(before_time);
        let first = times.partition_point(|&time| time < boundary.start_time);
        let finish = times.partition_point(|&time| time < end);
        for row in (first..finish).rev() {
            if row_ohlc_is_finite(columns, row) {
                return Some(columns[3][row]);
            }
        }
    }
    None
}

/// Aggregate source OHLCV rows over host-resolved trading windows according to `options`.
///
/// Returns `(bars, row_to_bucket)` where `row_to_bucket[r]` is `Some(bar_idx)` when `times[r]`
/// falls inside an emitted bucket's active trading segment(s), or `None` when `times[r]` lies in
/// a closed exchange, was evicted by `MAX_RESAMPLED_BARS`, or was withheld by `ConfirmedOnly`.
pub(crate) fn resample_rows_with_mapping(
    times: &[i64],
    columns: [&[f64]; 4],
    volume: Option<(&[i64], [&[f64]; 4])>,
    options: &ResampleOptions,
    replay_cutoff: Option<i64>,
) -> (Vec<ResampledBar>, Vec<Option<usize>>) {
    let active = filter_boundaries(&options.boundaries, options.session_filter);
    let mut row_to_bucket = vec![None; times.len()];
    if active.is_empty() || times.is_empty() {
        return (Vec::new(), row_to_bucket);
    }
    let effective_clock = replay_cutoff.or_else(|| times.last().copied());
    let mut collector = BoundedBarCollector::new();
    match options.period {
        ResamplePeriod::Intraday => {
            resample_intraday(
                (times, columns),
                volume,
                &active,
                options,
                &mut collector,
                &mut row_to_bucket,
            );
        }
        ResamplePeriod::Day | ResamplePeriod::Week | ResamplePeriod::Month => {
            resample_calendar_groups(
                (times, columns),
                volume,
                &active,
                options,
                &mut collector,
                &mut row_to_bucket,
            );
        }
    }
    let mut output = collector.finish(&mut row_to_bucket);

    for bar in &mut output {
        bar.is_partial = effective_clock.is_none_or(|clock| bar.end_time > clock);
    }
    if options.partial_bar_policy == PartialBarPolicy::ConfirmedOnly {
        let mut remap = vec![None; output.len()];
        let mut kept = Vec::with_capacity(output.len());
        for (old_idx, bar) in output.into_iter().enumerate() {
            if !bar.is_partial {
                remap[old_idx] = Some(kept.len());
                kept.push(bar);
            }
        }
        for slot in &mut row_to_bucket {
            *slot = slot.and_then(|old_idx| remap[old_idx]);
        }
        output = kept;
    }
    (output, row_to_bucket)
}

fn resample_intraday(
    (times, columns): (&[i64], [&[f64]; 4]),
    volume: Option<(&[i64], [&[f64]; 4])>,
    active: &[ResampleBoundary],
    options: &ResampleOptions,
    output: &mut BoundedBarCollector,
    row_to_bucket: &mut [Option<usize>],
) {
    let interval = i64::from(options.interval_seconds.max(1));
    let gap_policy = options.gap_policy;
    if gap_policy == SessionGapPolicy::Omit {
        let mut row = 0usize;
        for boundary in active {
            row = row.max(times.partition_point(|&time| time < boundary.start_time));
            while row < times.len() && times[row] < boundary.end_time {
                let bucket = (i128::from(times[row]) - i128::from(boundary.start_time))
                    / i128::from(interval);
                let start_time =
                    (i128::from(boundary.start_time) + bucket * i128::from(interval)) as i64;
                let end_time = boundary.end_time.min(start_time.saturating_add(interval));
                let first = row;
                while row < times.len() && times[row] < end_time {
                    row += 1;
                }
                if let Some((open, high, low, close, count)) =
                    aggregate_finite_slice(columns, first..row)
                {
                    let volume_sum = sum_volume_in_range(volume, start_time, end_time);
                    output.push_range(
                        ResampledBar {
                            timestamp: start_time,
                            start_time,
                            end_time,
                            session_id: boundary.session_id,
                            trading_date: boundary.trading_date,
                            segment: boundary.segment,
                            open,
                            high,
                            low,
                            close,
                            volume: volume_sum,
                            source_rows: count,
                            is_gap: false,
                            is_partial: false,
                        },
                        first..row,
                        row_to_bucket,
                    );
                }
            }
        }
        return;
    }

    let Some((first_active_time, last_active_time)) =
        active_finite_time_span(times, columns, active)
    else {
        return;
    };

    // Plan open-session bucket index ranges across active boundaries first so we can skip oldest
    // overflow buckets arithmetically in O(active.len()) and ALWAYS preserve the newest
    // `MAX_RESAMPLED_BARS` buckets (including the latest real candle and live appends).
    let mut spans: Vec<(usize, i128, i128)> = Vec::new();
    let mut total_buckets: u128 = 0;
    for (idx, boundary) in active.iter().enumerate() {
        if boundary.end_time <= first_active_time {
            continue;
        }
        if boundary.start_time > last_active_time {
            break;
        }
        let span_start = boundary.start_time.max(first_active_time);
        let span_end_inclusive = (boundary.end_time - 1).min(last_active_time);
        if span_start > span_end_inclusive {
            continue;
        }
        let k_start =
            (i128::from(span_start) - i128::from(boundary.start_time)) / i128::from(interval);
        let k_end = (i128::from(span_end_inclusive) - i128::from(boundary.start_time))
            / i128::from(interval);
        total_buckets = total_buckets.saturating_add((k_end - k_start + 1) as u128);
        spans.push((idx, k_start, k_end));
    }

    let mut skip = total_buckets.saturating_sub(MAX_RESAMPLED_BARS as u128);
    let mut last_close: Option<f64> = None;
    let mut seeded_prior_close = skip == 0;
    let mut row = 0usize;
    for (boundary_idx, mut k_start, k_end) in spans {
        let count = (k_end - k_start + 1) as u128;
        if skip >= count {
            skip -= count;
            continue;
        }
        if skip > 0 {
            k_start += skip as i128;
            skip = 0;
        }
        let boundary = &active[boundary_idx];
        let first_bucket_start =
            (i128::from(boundary.start_time) + k_start * i128::from(interval)) as i64;
        if !seeded_prior_close {
            if gap_policy == SessionGapPolicy::CarryForward {
                last_close = last_finite_close_before(times, columns, active, first_bucket_start);
            }
            seeded_prior_close = true;
        }
        row = row.max(times.partition_point(|&time| time < first_bucket_start));
        for k in k_start..=k_end {
            let start_time = (i128::from(boundary.start_time) + k * i128::from(interval)) as i64;
            let end_time = boundary.end_time.min(start_time.saturating_add(interval));
            while row < times.len() && times[row] < start_time {
                row += 1;
            }
            let first = row;
            while row < times.len() && times[row] < end_time {
                row += 1;
            }
            if let Some((open, high, low, close, count)) =
                aggregate_finite_slice(columns, first..row)
            {
                let volume_sum = sum_volume_in_range(volume, start_time, end_time);
                output.push_range(
                    ResampledBar {
                        timestamp: start_time,
                        start_time,
                        end_time,
                        session_id: boundary.session_id,
                        trading_date: boundary.trading_date,
                        segment: boundary.segment,
                        open,
                        high,
                        low,
                        close,
                        volume: volume_sum,
                        source_rows: count,
                        is_gap: false,
                        is_partial: false,
                    },
                    first..row,
                    row_to_bucket,
                );
                last_close = Some(close);
            } else {
                let gap_bar = make_gap_bar(
                    gap_policy,
                    last_close,
                    start_time,
                    end_time,
                    boundary.session_id,
                    boundary.trading_date,
                    boundary.segment,
                );
                if let Some(bar) = gap_bar {
                    output.push_range(bar, first..row, row_to_bucket);
                }
            }
        }
    }
}

fn resample_calendar_groups(
    (times, columns): (&[i64], [&[f64]; 4]),
    volume: Option<(&[i64], [&[f64]; 4])>,
    active: &[ResampleBoundary],
    options: &ResampleOptions,
    output: &mut BoundedBarCollector,
    row_to_bucket: &mut [Option<usize>],
) {
    let period = options.period;
    let gap_policy = options.gap_policy;
    let key_of = |boundary: &ResampleBoundary| match period {
        ResamplePeriod::Day => boundary_day_key(boundary),
        ResamplePeriod::Week => boundary_week_key(boundary),
        ResamplePeriod::Month => boundary_month_key(boundary),
        ResamplePeriod::Intraday => unreachable!(),
    };
    let active_span = if gap_policy != SessionGapPolicy::Omit {
        active_finite_time_span(times, columns, active)
    } else {
        None
    };
    let mut last_close: Option<f64> = None;
    let mut group_start = 0usize;
    while group_start < active.len() {
        let key = key_of(&active[group_start]);
        let mut group_end = group_start + 1;
        while group_end < active.len() && key_of(&active[group_end]) == key {
            group_end += 1;
        }
        let group = &active[group_start..group_end];
        group_start = group_end;
        let start_time = group[0].start_time;
        let end_time = group[group.len() - 1].end_time;
        let session_id = group[0].session_id;
        let trading_date = group[0].trading_date;
        let segment = resolved_group_segment(group);

        let mut open = f64::NAN;
        let mut high = f64::NEG_INFINITY;
        let mut low = f64::INFINITY;
        let mut close = f64::NAN;
        let mut count = 0u32;
        let mut volume_sum = 0.0;
        let mut row_ranges: Vec<std::ops::Range<usize>> = Vec::with_capacity(group.len());

        for seg in group {
            let first = times.partition_point(|&time| time < seg.start_time);
            let finish = times.partition_point(|&time| time < seg.end_time);
            if first < finish {
                row_ranges.push(first..finish);
                if let Some((seg_o, seg_h, seg_l, seg_c, seg_count)) =
                    aggregate_finite_slice(columns, first..finish)
                {
                    if count == 0 {
                        open = seg_o;
                    }
                    high = high.max(seg_h);
                    low = low.min(seg_l);
                    close = seg_c;
                    count = count.saturating_add(seg_count);
                }
            }
            volume_sum += sum_volume_in_range(volume, seg.start_time, seg.end_time);
        }

        if count > 0 {
            output.push(
                ResampledBar {
                    timestamp: start_time,
                    start_time,
                    end_time,
                    session_id,
                    trading_date,
                    segment,
                    open,
                    high,
                    low,
                    close,
                    volume: volume_sum,
                    source_rows: count,
                    is_gap: false,
                    is_partial: false,
                },
                &row_ranges,
                row_to_bucket,
            );
            last_close = Some(close);
        } else if let Some((first_active_time, last_active_time)) = active_span
            && end_time > first_active_time
            && start_time <= last_active_time
            && let Some(bar) = make_gap_bar(
                gap_policy,
                last_close,
                start_time,
                end_time,
                session_id,
                trading_date,
                segment,
            )
        {
            output.push(bar, &row_ranges, row_to_bucket);
        }
    }
}

fn aggregate_finite_slice(
    columns: [&[f64]; 4],
    range: std::ops::Range<usize>,
) -> Option<(f64, f64, f64, f64, u32)> {
    let mut open = f64::NAN;
    let mut high = f64::NEG_INFINITY;
    let mut low = f64::INFINITY;
    let mut close = f64::NAN;
    let mut count = 0u32;
    for row in range {
        let (o, h, l, c) = (
            columns[0][row],
            columns[1][row],
            columns[2][row],
            columns[3][row],
        );
        if !o.is_finite() || !h.is_finite() || !l.is_finite() || !c.is_finite() {
            continue;
        }
        if count == 0 {
            open = o;
        }
        high = high.max(h);
        low = low.min(l);
        close = c;
        count = count.saturating_add(1);
    }
    (count > 0).then_some((open, high, low, close, count))
}

fn make_gap_bar(
    gap_policy: SessionGapPolicy,
    last_close: Option<f64>,
    start_time: i64,
    end_time: i64,
    session_id: u64,
    trading_date: Option<TradingDate>,
    segment: SessionSegment,
) -> Option<ResampledBar> {
    match gap_policy {
        SessionGapPolicy::Omit => None,
        SessionGapPolicy::Whitespace => Some(ResampledBar {
            timestamp: start_time,
            start_time,
            end_time,
            session_id,
            trading_date,
            segment,
            open: f64::NAN,
            high: f64::NAN,
            low: f64::NAN,
            close: f64::NAN,
            volume: 0.0,
            source_rows: 0,
            is_gap: true,
            is_partial: false,
        }),
        SessionGapPolicy::CarryForward => {
            let prev = last_close?;
            Some(ResampledBar {
                timestamp: start_time,
                start_time,
                end_time,
                session_id,
                trading_date,
                segment,
                open: prev,
                high: prev,
                low: prev,
                close: prev,
                volume: 0.0,
                source_rows: 0,
                is_gap: true,
                is_partial: false,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SeriesKind;

    #[test]
    fn trading_date_round_trip_and_week_math() {
        let d = TradingDate::parse("2026-03-09").unwrap();
        assert_eq!((d.year(), d.month(), d.day()), (2026, 3, 9));
        assert_eq!(d.to_iso_string(), "2026-03-09");
        // 2026-03-09 is Monday, 2026-03-15 is Sunday of the same week, 2026-03-16 is next Monday.
        let sun = TradingDate::parse("2026-03-15").unwrap();
        let next_mon = TradingDate::parse("2026-03-16").unwrap();
        assert_eq!(d.week_start_days(), sun.week_start_days());
        assert_eq!(d.week_start_days() + 7, next_mon.week_start_days());
        // Leap year & invalid dates.
        assert!(TradingDate::parse("2024-02-29").is_some());
        assert!(TradingDate::parse("2026-02-29").is_none());
        assert!(TradingDate::parse("2026-13-01").is_none());
        assert!(TradingDate::parse("2026-3-9").is_none());
        // UTC timestamp conversion.
        assert_eq!(
            TradingDate::from_utc_timestamp(0),
            TradingDate::parse("1970-01-01")
        );
    }

    #[test]
    fn derived_volume_cannot_overwrite_its_source() {
        let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
        let source = chart.add_series(SeriesKind::Candlestick);
        let volume_source = chart.add_series(SeriesKind::Histogram);
        let target = chart.add_series(SeriesKind::Candlestick);
        chart
            .set_series_data(source, &[10.0], &[1.0], &[2.0], &[0.5], &[1.5])
            .unwrap();
        chart
            .set_series_data(volume_source, &[10.0], &[7.0], &[7.0], &[7.0], &[7.0])
            .unwrap();
        let result = chart.configure_resampled_series(
            source,
            Some(volume_source),
            target,
            Some(volume_source),
            ResampleOptions::intraday(60, vec![ResampleBoundary::new(0, 60, 1)]),
        );
        assert_eq!(result, Err(ResampleError::DependencyCycle));
        assert!(chart.resampled_bars(target).is_none());
        assert_eq!(chart.data.series_data(volume_source).unwrap().1[3], &[7.0]);
    }

    #[test]
    fn boundaries_restart_buckets_and_exclude_out_of_session_rows() {
        let times = vec![0, 60, 120, 1_000, 1_060, 2_000];
        let columns = [
            vec![10.0, 11.0, 12.0, 20.0, 21.0, 99.0],
            vec![11.0, 13.0, 14.0, 21.0, 23.0, 100.0],
            vec![9.0, 10.0, 11.0, 19.0, 20.0, 98.0],
            vec![10.5, 12.0, 13.0, 20.5, 22.0, 99.5],
        ];
        let volume_times = times.clone();
        let volume = [
            vec![1.0; 6],
            vec![1.0; 6],
            vec![1.0; 6],
            vec![2.0, 3.0, 5.0, 7.0, 11.0, 13.0],
        ];
        let (bars, _) = resample_rows_with_mapping(
            &times,
            columns.each_ref().map(Vec::as_slice),
            Some((&volume_times, volume.each_ref().map(Vec::as_slice))),
            &ResampleOptions::intraday(
                120,
                vec![
                    ResampleBoundary::new(0, 180, 7),
                    ResampleBoundary::new(1_000, 1_120, 8),
                ],
            ),
            None,
        );
        assert_eq!(bars.len(), 3);
        assert_eq!(
            (
                bars[0].start_time,
                bars[0].end_time,
                bars[0].open,
                bars[0].high,
                bars[0].low,
                bars[0].close,
                bars[0].volume
            ),
            (0, 120, 10.0, 13.0, 9.0, 12.0, 5.0)
        );
        assert_eq!((bars[1].start_time, bars[1].end_time), (120, 180));
        assert_eq!(
            (
                bars[2].timestamp,
                bars[2].end_time,
                bars[2].session_id,
                bars[2].volume
            ),
            (1_000, 1_120, 8, 18.0)
        );
    }

    #[test]
    fn volume_uses_full_bucket_instead_of_last_price_timestamp() {
        let times = [0, 60];
        let prices = [1.0, 2.0];
        let volume_times = [0, 30, 90, 120];
        let volume = [2.0, 3.0, 5.0, 11.0];
        let (bars, _) = resample_rows_with_mapping(
            &times,
            [&prices; 4],
            Some((&volume_times, [&volume; 4])),
            &ResampleOptions::intraday(120, vec![ResampleBoundary::new(0, 120, 1)]),
            None,
        );
        assert_eq!(bars.len(), 1);
        assert_eq!(bars[0].volume, 10.0);
        assert_eq!((bars[0].start_time, bars[0].end_time), (0, 120));
        assert!(bars[0].is_partial);
    }
}
