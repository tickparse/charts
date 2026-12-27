//! Engine-owned indicator producers.
//!
//! Indicators are bound to a source series and recomputed on source updates; their outputs are
//! ordinary engine series (`charts_indicators` holds the pure math). Extracted from `lib.rs`.

use super::*;
use crate::custom_studies::{CustomBinding, CustomBindingState};
use std::borrow::Cow;

/// Scalar source selected by a study.  The aggregate sources are calculated from the source
/// bar's OHLC columns without changing the canonical source series or duplicating its storage.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IndicatorInputSource {
    Open,
    High,
    Low,
    #[default]
    Close,
    Hl2,
    Hlc3,
    Ohlc4,
    Hlcc4,
}

impl IndicatorInputSource {
    pub const ALL: [Self; 8] = [
        Self::Open,
        Self::High,
        Self::Low,
        Self::Close,
        Self::Hl2,
        Self::Hlc3,
        Self::Ohlc4,
        Self::Hlcc4,
    ];
}

/// Typed parameter kinds exposed to hosts when building study editors.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IndicatorParameterType {
    Integer,
    Number,
    Boolean,
    Source,
    Series,
    Choice,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct IndicatorParameterDescriptor {
    pub name: String,
    pub parameter_type: IndicatorParameterType,
    pub default: serde_json::Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub options: Option<Vec<String>>,
}

impl IndicatorParameterDescriptor {
    /// A choice has an ordered, nonempty option list and a default from that list.
    pub fn choice(name: &str, default: &str, options: &[&str]) -> Option<Self> {
        if options.is_empty() || !options.contains(&default) {
            return None;
        }
        Some(Self {
            name: name.into(),
            parameter_type: IndicatorParameterType::Choice,
            default: serde_json::json!(default),
            min: None,
            max: None,
            options: Some(options.iter().map(|option| (*option).into()).collect()),
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct IndicatorOutputDescriptor {
    pub name: String,
    pub index: usize,
    pub supports_style: bool,
}

/// Persistable presentation state for one output of an indicator binding.
///
/// The series store remains the owner of the live style. This compact snapshot is exposed with
/// the binding contract so a host can persist and restore a study without reconstructing styles
/// from indicator kind heuristics.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct IndicatorOutputStyle {
    pub visible: bool,
    pub line_color: Option<String>,
    pub line_width: Option<f64>,
    pub line_style: u8,
    pub point_markers: bool,
    pub up_color: Option<String>,
    pub down_color: Option<String>,
    pub area_top_color: Option<String>,
    pub area_bottom_color: Option<String>,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct IndicatorSchema {
    pub revision: u32,
    pub kind: String,
    pub parameters: Vec<IndicatorParameterDescriptor>,
    pub outputs: Vec<IndicatorOutputDescriptor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub catalog: Option<IndicatorCatalog>,
}

/// Built-in study metadata. Plot positions correspond to schema output indices.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct IndicatorCatalog {
    pub version: u32,
    pub category: String,
    pub allowed_sources: Vec<IndicatorInputSource>,
    pub recommended_pane: IndicatorPane,
    pub requires_volume: bool,
    pub levels: Vec<f64>,
    pub plots: Vec<IndicatorPlot>,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct IndicatorPlot {
    pub plot_type: String,
    /// Number of consecutive valid bars through the first defined output.
    pub warm_up_bars: usize,
}

pub const INDICATOR_SCHEMA_REVISION: u32 = 2;

const RSI_REGION: SeriesThresholdRegion = SeriesThresholdRegion {
    lower: 30.0,
    upper: 70.0,
};

/// The largest horizontal series displacement the engine draws.
const MAX_DISPLACEMENT: usize = 1_024;

const STOCHASTIC_REGION: SeriesThresholdRegion = SeriesThresholdRegion {
    lower: 20.0,
    upper: 80.0,
};

const CCI_REGION: SeriesThresholdRegion = SeriesThresholdRegion {
    lower: -100.0,
    upper: 100.0,
};

const WILLIAMS_R_REGION: SeriesThresholdRegion = SeriesThresholdRegion {
    lower: -80.0,
    upper: -20.0,
};

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum IndicatorKind {
    /// Wilder ADX with its +DI and -DI directional lines, all from 0 to 100.
    Adx {
        period: usize,
    },
    Atr {
        period: usize,
    },
    Bollinger {
        period: usize,
        deviation: f64,
    },
    Macd {
        fast: usize,
        slow: usize,
        signal: usize,
    },
    Rsi {
        period: usize,
    },
    /// VWAP restarting at each session, with bands `deviation` population deviations away.
    SessionVwap {
        /// Zero omits both bands.
        deviation: f64,
        /// Host-resolved trading windows sharing a `session_id`. Empty restarts at 00:00 UTC.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        sessions: Vec<crate::ResampleBoundary>,
        #[serde(default)]
        session_filter: crate::SessionFilter,
    },
    Sma {
        period: usize,
    },
    Ema {
        period: usize,
    },
    /// Wilder's moving average, also called SMMA.
    Rma {
        period: usize,
    },
    /// Hull moving average.
    Hma {
        period: usize,
    },
    /// Linearly weighted moving average.
    Wma {
        period: usize,
    },
    /// Volume-weighted moving average over a parallel volume series.
    Vwma {
        period: usize,
    },
    /// On-balance volume: a running total of volume signed by each close-to-close move.
    Obv,
    /// Money Flow Index over high, low, close and a parallel volume series, from 0 to 100.
    Mfi {
        period: usize,
    },
    /// Commodity Channel Index of the typical price, around zero with ±100 guides.
    Cci {
        period: usize,
    },
    /// Williams %R: the close's place in the trailing high-low range, from -100 to 0.
    WilliamsR {
        period: usize,
    },
    /// Rate of change of the source in percent, around a zero line.
    Roc {
        period: usize,
    },
    /// Donchian channels: the window's highest high, lowest low and their midpoint.
    Donchian {
        period: usize,
    },
    /// Keltner channels: an EMA of the close with bands at a multiple of Wilder's ATR.
    Keltner {
        period: usize,
        atr_period: usize,
        multiplier: f64,
    },
    /// ATR-banded trend line, colored by trend direction.
    Supertrend {
        period: usize,
        multiplier: f64,
    },
    /// Conversion, base, lagging and the two leading spans with the cloud between them.
    Ichimoku {
        conversion: usize,
        base: usize,
        span: usize,
        /// Bars the spans are drawn ahead and the lagging line behind.
        displacement: usize,
    },
    /// Triple exponential moving average.
    Tema {
        period: usize,
    },
    /// Double exponential moving average.
    Dema {
        period: usize,
    },
    /// Smoothed %K with its %D average, both from 0 to 100.
    Stochastic {
        period: usize,
        smooth: usize,
        signal: usize,
    },
    Volume {
        period: usize,
        /// Smooths the volume average exponentially instead of over a simple window. Earlier
        /// saved definitions carry no flag and keep the simple average.
        #[serde(default)]
        exponential: bool,
    },
    Custom {
        type_id: String,
        version: u32,
        parameters: BTreeMap<String, serde_json::Value>,
        output_count: usize,
    },
}

impl IndicatorKind {
    /// Native binding kinds with a schema in this build. Host plugins register separately.
    pub const BUILT_INS: &'static [&'static str] = &[
        "sma",
        "ema",
        "volume",
        "rsi",
        "macd",
        "bollinger",
        "atr",
        "session_vwap",
        "stochastic",
        "adx",
        "wma",
        "rma",
        "hma",
        "dema",
        "tema",
        "vwma",
        "supertrend",
        "ichimoku",
        "obv",
        "mfi",
        "cci",
        "williams_r",
        "roc",
        "donchian",
        "keltner",
    ];

    /// Whether the study reads a parallel volume series.
    pub(crate) fn requires_volume(&self) -> bool {
        matches!(
            self,
            Self::Volume { .. }
                | Self::SessionVwap { .. }
                | Self::Vwma { .. }
                | Self::Obv
                | Self::Mfi { .. }
        )
    }

    /// Studies that cannot compute on higher-timeframe bucket starts: session windows are tested
    /// against source bar times, and a displacement in higher-timeframe bars has no fixed bar
    /// count on the chart.
    pub(crate) fn requires_source_bars(&self) -> bool {
        matches!(self, Self::SessionVwap { sessions, .. } if !sessions.is_empty())
            || matches!(self, Self::Ichimoku { .. })
    }

    /// The scalar input used when a caller does not choose one.
    pub fn default_input_source(&self) -> IndicatorInputSource {
        match self {
            Self::SessionVwap { .. } => IndicatorInputSource::Hlc3,
            _ => IndicatorInputSource::Close,
        }
    }

    pub(crate) fn valid_native_parameters(&self) -> bool {
        match *self {
            Self::Bollinger { period, deviation } => {
                (1..=1_000_000).contains(&period) && deviation.is_finite() && deviation >= 0.0
            }
            Self::Macd { fast, slow, signal } => {
                fast > 0 && fast < slow && slow <= 1_000_000 && (1..=1_000_000).contains(&signal)
            }
            Self::Sma { period }
            | Self::Ema { period }
            | Self::Atr { period }
            | Self::Rsi { period }
            | Self::Volume { period, .. } => period > 0,
            Self::Wma { period }
            | Self::Rma { period }
            | Self::Hma { period }
            | Self::Dema { period }
            | Self::Tema { period }
            | Self::Vwma { period }
            | Self::Mfi { period }
            | Self::Cci { period }
            | Self::WilliamsR { period }
            | Self::Roc { period }
            | Self::Donchian { period } => (1..=1_000_000).contains(&period),
            Self::Adx { period } => (1..=1_000_000).contains(&period),
            Self::Supertrend { period, multiplier } => {
                (1..=1_000_000).contains(&period) && multiplier.is_finite() && multiplier >= 0.0
            }
            Self::Keltner {
                period,
                atr_period,
                multiplier,
            } => {
                [period, atr_period]
                    .iter()
                    .all(|period| (1..=1_000_000).contains(period))
                    && multiplier.is_finite()
                    && multiplier >= 0.0
            }
            Self::Stochastic {
                period,
                smooth,
                signal,
            } => [period, smooth, signal]
                .iter()
                .all(|length| (1..=1_000_000).contains(length)),
            Self::Ichimoku {
                conversion,
                base,
                span,
                displacement,
            } => {
                [conversion, base, span]
                    .iter()
                    .all(|length| (1..=1_000_000).contains(length))
                    && displacement <= MAX_DISPLACEMENT
            }
            Self::SessionVwap {
                deviation,
                ref sessions,
                ..
            } => {
                deviation.is_finite()
                    && deviation >= 0.0
                    && (sessions.is_empty()
                        || crate::resampling::validate_resample_boundaries(sessions, false).is_ok())
            }
            Self::Obv => true,
            Self::Custom { .. } => false,
        }
    }

    /// Resolve a browser schema query. Zero requests the catalog default period.
    pub fn schema_definition(kind: &str, period: usize, deviation: f64) -> Option<Self> {
        let period = match (period, kind) {
            (0, "bollinger" | "cci" | "donchian" | "keltner") => 20,
            (0, "supertrend") => 10,
            (0, _) => 14,
            _ => period,
        };
        Some(match kind {
            "bollinger" => Self::Bollinger { period, deviation },
            "sma" => Self::Sma { period },
            "ema" => Self::Ema { period },
            "wma" => Self::Wma { period },
            "rma" => Self::Rma { period },
            "hma" => Self::Hma { period },
            "dema" => Self::Dema { period },
            "tema" => Self::Tema { period },
            "vwma" => Self::Vwma { period },
            "adx" => Self::Adx { period },
            "obv" => Self::Obv,
            "mfi" => Self::Mfi { period },
            "cci" => Self::Cci { period },
            "williams_r" => Self::WilliamsR { period },
            "roc" => Self::Roc { period },
            "donchian" => Self::Donchian { period },
            "keltner" => Self::Keltner {
                period,
                atr_period: 10,
                multiplier: 2.0,
            },
            "supertrend" => Self::Supertrend {
                period,
                multiplier: 3.0,
            },
            "ichimoku" => Self::Ichimoku {
                conversion: 9,
                base: 26,
                span: 52,
                displacement: 26,
            },
            "atr" => Self::Atr { period },
            "rsi" => Self::Rsi { period },
            "stochastic" => Self::Stochastic {
                period,
                smooth: 3,
                signal: 3,
            },
            "session_vwap" => Self::SessionVwap {
                deviation,
                sessions: Vec::new(),
                session_filter: crate::SessionFilter::default(),
            },
            "macd" => Self::Macd {
                fast: 12,
                slow: 26,
                signal: 9,
            },
            "volume" => Self::Volume {
                period,
                exponential: true,
            },
            _ => return None,
        })
    }
}

/// Schedule defining how higher-timeframe buckets are formed for an MTF indicator.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum MtfSchedule {
    /// Fixed UTC-aligned interval buckets (`floor(t / interval_seconds) * interval_seconds`).
    #[serde(rename_all = "camelCase")]
    UtcInterval { interval_seconds: u32 },
    /// Host-resolved exchange session & calendar buckets sharing `ResampleOptions` semantics.
    #[serde(rename_all = "camelCase")]
    Calendar {
        #[serde(default)]
        period: crate::ResamplePeriod,
        #[serde(default)]
        interval_seconds: u32,
        boundaries: Vec<crate::ResampleBoundary>,
        #[serde(default)]
        session_filter: crate::SessionFilter,
        #[serde(default)]
        gap_policy: crate::SessionGapPolicy,
    },
}

fn default_mtf_partial_bar_policy() -> crate::PartialBarPolicy {
    crate::PartialBarPolicy::ConfirmedOnly
}

/// Complete higher-timeframe schedule and partial-bar policy for an MTF indicator binding.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MtfConfig {
    #[serde(flatten)]
    pub schedule: MtfSchedule,
    /// `ConfirmedOnly` (default) exposes higher-timeframe results strictly after each bucket
    /// closes (zero lookahead). `Include` exposes causal developing values for forming buckets.
    #[serde(default = "default_mtf_partial_bar_policy")]
    pub partial_bar_policy: crate::PartialBarPolicy,
}

impl MtfConfig {
    #[must_use]
    pub const fn utc_interval(interval_seconds: u32) -> Self {
        Self {
            schedule: MtfSchedule::UtcInterval { interval_seconds },
            partial_bar_policy: crate::PartialBarPolicy::ConfirmedOnly,
        }
    }

    #[must_use]
    pub fn calendar_intraday(
        interval_seconds: u32,
        boundaries: Vec<crate::ResampleBoundary>,
    ) -> Self {
        Self {
            schedule: MtfSchedule::Calendar {
                period: crate::ResamplePeriod::Intraday,
                interval_seconds,
                boundaries,
                session_filter: crate::SessionFilter::default(),
                gap_policy: crate::SessionGapPolicy::default(),
            },
            partial_bar_policy: crate::PartialBarPolicy::ConfirmedOnly,
        }
    }

    #[must_use]
    pub fn calendar_period(
        period: crate::ResamplePeriod,
        boundaries: Vec<crate::ResampleBoundary>,
    ) -> Self {
        Self {
            schedule: MtfSchedule::Calendar {
                period,
                interval_seconds: 0,
                boundaries,
                session_filter: crate::SessionFilter::default(),
                gap_policy: crate::SessionGapPolicy::default(),
            },
            partial_bar_policy: crate::PartialBarPolicy::ConfirmedOnly,
        }
    }

    #[must_use]
    pub fn with_partial_bar_policy(mut self, policy: crate::PartialBarPolicy) -> Self {
        self.partial_bar_policy = policy;
        self
    }

    #[must_use]
    pub fn with_session_filter(mut self, filter: crate::SessionFilter) -> Self {
        if let MtfSchedule::Calendar { session_filter, .. } = &mut self.schedule {
            *session_filter = filter;
        }
        self
    }

    #[must_use]
    pub fn with_gap_policy(mut self, policy: crate::SessionGapPolicy) -> Self {
        if let MtfSchedule::Calendar { gap_policy, .. } = &mut self.schedule {
            *gap_policy = policy;
        }
        self
    }

    #[must_use]
    pub fn interval_seconds(&self) -> Option<u32> {
        match &self.schedule {
            MtfSchedule::UtcInterval { interval_seconds } => Some(*interval_seconds),
            MtfSchedule::Calendar {
                period: crate::ResamplePeriod::Intraday,
                interval_seconds,
                ..
            } => Some(*interval_seconds),
            MtfSchedule::Calendar { .. } => None,
        }
    }

    pub(crate) fn validate(&self) -> bool {
        match &self.schedule {
            MtfSchedule::UtcInterval { interval_seconds } => *interval_seconds > 0,
            MtfSchedule::Calendar {
                period,
                interval_seconds,
                boundaries,
                ..
            } => {
                (*period != crate::ResamplePeriod::Intraday || *interval_seconds > 0)
                    && crate::resampling::validate_resample_boundaries(boundaries, false).is_ok()
            }
        }
    }

    pub(crate) fn capacity_bytes(&self) -> usize {
        match &self.schedule {
            MtfSchedule::UtcInterval { .. } => 0,
            MtfSchedule::Calendar { boundaries, .. } => {
                boundaries.capacity() * std::mem::size_of::<crate::ResampleBoundary>()
            }
        }
    }
}

/// One live indicator producer's typed, runtime-independent definition.
///
/// Bindings are enumerated in creation order, which is also dependency order: an output must
/// exist before it can become a later binding's source. Hosts can therefore recreate bindings in
/// this order while remapping each old output identity to the newly returned output identity.
#[derive(Clone, Debug, PartialEq)]
pub struct IndicatorBindingInfo {
    /// Stable chart-local binding identity, equal to the first output identity.
    pub binding_id: SeriesId,
    pub kind: IndicatorKind,
    pub source: SeriesId,
    pub source_input: IndicatorInputSource,
    /// Parallel volume column source for the Volume study; `None` means no volume column.
    pub volume_source: Option<SeriesId>,
    /// Higher-timeframe bucket interval in seconds when bound as an intraday/UTC MTF indicator.
    pub mtf_interval_seconds: Option<u32>,
    /// Full MTF schedule and partial-bar policy when bound as an MTF indicator.
    pub mtf_config: Option<MtfConfig>,
    /// Output identities in the indicator's documented order.
    pub outputs: Vec<SeriesId>,
    /// Per-output presentation snapshots in the same order as `outputs`.
    pub styles: Vec<IndicatorOutputStyle>,
}

pub(crate) struct IndicatorBinding {
    pub(crate) source: SeriesId,
    pub(crate) source_input: IndicatorInputSource,
    pub(crate) kind: IndicatorKind,
    pub(crate) outputs: Vec<SeriesId>,
    /// Parallel volume column source (Volume); `None` = no volume column.
    pub(crate) volume_source: Option<SeriesId>,
    /// Optional higher-timeframe resampling interval in seconds (intraday/UTC MTF).
    pub(crate) mtf_interval_seconds: Option<u32>,
    /// Optional higher-timeframe schedule and partial-bar policy (UTC or calendar-aligned).
    pub(crate) mtf_config: Option<MtfConfig>,
    /// Effective higher-timeframe buckets last computed for this MTF binding.
    pub(crate) mtf_bars: Vec<crate::ResampledBar>,
    pub(crate) runtime: BindingRuntime,
    pub(crate) source_generation: u64,
    pub(crate) volume_generation: Option<u64>,
    pub(crate) inputs: BindingInputs,
    /// Supertrend's per-output-row direction, which colors the line; empty for other studies.
    pub(crate) trend_up: Vec<bool>,
}

/// A binding's derived price input (HL2 and the other averages) and its volume aligned to the
/// source timestamps. Both persist between updates and are rewritten from the first changed source
/// row, so a live tick never rebuilds a full-length column.
#[derive(Default)]
pub(crate) struct BindingInputs {
    derived: Vec<f64>,
    volume: Vec<f64>,
    /// First source row with a finite selected input, when one exists.
    leading: Option<usize>,
    last_rows: usize,
}

impl BindingInputs {
    /// Rewrite rows from source row `from` on. Source and volume rows before `from` must be
    /// unchanged since the previous refresh. Source rows without a volume sample at their
    /// timestamp take `missing_volume`.
    pub(crate) fn refresh(
        &mut self,
        from: usize,
        source_input: IndicatorInputSource,
        times: &[i64],
        values: [&[f64]; 4],
        volume: Option<(&[i64], &[f64])>,
        missing_volume: f64,
    ) {
        let n = times.len();
        let from = from.min(n);
        self.last_rows = 0;
        if let Some(price) = derived_price(source_input) {
            self.derived.truncate(from);
            let start = self.derived.len();
            self.last_rows += n - start;
            self.derived.extend((start..n).map(|row| {
                price([
                    values[0][row],
                    values[1][row],
                    values[2][row],
                    values[3][row],
                ])
            }));
        } else if self.derived.capacity() > 0 {
            self.derived = Vec::new();
        }
        if let Some((volume_times, volume_values)) = volume {
            self.volume.truncate(from);
            let start = self.volume.len();
            self.last_rows += n - start;
            let mut volume_row = times.get(start).map_or(volume_times.len(), |&time| {
                volume_times.partition_point(|&volume_time| volume_time < time)
            });
            for &time in &times[start..] {
                while volume_times.get(volume_row).is_some_and(|&t| t < time) {
                    volume_row += 1;
                }
                let value = if volume_times.get(volume_row) == Some(&time) {
                    volume_values.get(volume_row).copied()
                } else {
                    None
                };
                self.volume.push(value.unwrap_or(missing_volume));
            }
        } else if self.volume.capacity() > 0 {
            self.volume = Vec::new();
        }
        if !self.leading.is_some_and(|leading| leading < from) {
            let close = self.close(source_input, values);
            self.leading = close.iter().position(|value| value.is_finite());
        }
    }

    pub(crate) fn close<'a>(
        &'a self,
        source_input: IndicatorInputSource,
        values: [&'a [f64]; 4],
    ) -> &'a [f64] {
        match source_input {
            IndicatorInputSource::Open => values[0],
            IndicatorInputSource::High => values[1],
            IndicatorInputSource::Low => values[2],
            IndicatorInputSource::Close => values[3],
            IndicatorInputSource::Hl2
            | IndicatorInputSource::Hlc3
            | IndicatorInputSource::Ohlc4
            | IndicatorInputSource::Hlcc4 => &self.derived,
        }
    }

    /// Volume per source row, or empty when the binding has no volume source.
    pub(crate) fn volume(&self) -> &[f64] {
        &self.volume
    }

    /// First source row with a finite selected input, or `None` when every row is a gap.
    pub(crate) fn leading(&self) -> Option<usize> {
        self.leading
    }

    /// Rows rewritten by the last refresh.
    pub(crate) fn last_rows(&self) -> usize {
        self.last_rows
    }

    pub(crate) fn capacity_bytes(&self) -> usize {
        (self.derived.capacity() + self.volume.capacity()) * std::mem::size_of::<f64>()
    }
}

fn derived_price(source: IndicatorInputSource) -> Option<fn([f64; 4]) -> f64> {
    match source {
        IndicatorInputSource::Open
        | IndicatorInputSource::High
        | IndicatorInputSource::Low
        | IndicatorInputSource::Close => None,
        IndicatorInputSource::Hl2 => Some(|[_, high, low, _]| (high + low) * 0.5),
        IndicatorInputSource::Hlc3 => Some(|[_, high, low, close]| (high + low + close) / 3.0),
        IndicatorInputSource::Ohlc4 => {
            Some(|[open, high, low, close]| (open + high + low + close) * 0.25)
        }
        IndicatorInputSource::Hlcc4 => {
            Some(|[_, high, low, close]| (high + low + 2.0 * close) * 0.25)
        }
    }
}

pub(crate) enum BindingRuntime {
    BuiltIn(Box<charts_indicators::IncrementalState>),
    Custom(CustomBinding),
}

impl BindingRuntime {
    pub(crate) fn custom(&self) -> Option<&CustomBinding> {
        match self {
            Self::Custom(custom) => Some(custom),
            Self::BuiltIn(_) => None,
        }
    }

    pub(crate) fn custom_mut(&mut self) -> Option<&mut CustomBinding> {
        match self {
            Self::Custom(custom) => Some(custom),
            Self::BuiltIn(_) => None,
        }
    }

    fn built_in(&mut self) -> &mut charts_indicators::IncrementalState {
        match self {
            Self::BuiltIn(runtime) => runtime.as_mut(),
            Self::Custom(_) => unreachable!("custom bindings are dispatched before built-in work"),
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct IndicatorChange {
    pub(crate) from: usize,
    pub(crate) previous_generation: u64,
    pub(crate) full_replace: bool,
}

/// Chart-wide chrome policy for engine-owned indicator bindings.
///
/// The engine retains this policy so newly-created and restored bindings cannot silently diverge
/// from existing outputs. Hosts choose the preference; they do not walk output series to enforce
/// it themselves.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct IndicatorChromeOptions {
    pub name_labels_visible: bool,
    pub value_labels_visible: bool,
    pub price_lines_visible: bool,
}

/// Where an indicator binding draws relative to the series it is computed from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IndicatorPane {
    /// Over the source's pane on its overlay scale, without a price axis of its own. Volume
    /// keeps to the bottom fifth of the pane so it never covers the bars it was traded in.
    Source,
    /// In a pane of its own below the chart.
    Separate,
}

impl Default for IndicatorChromeOptions {
    fn default() -> Self {
        Self {
            name_labels_visible: true,
            value_labels_visible: true,
            // A last-value line per indicator plot crowds the price pane; hosts opt in.
            price_lines_visible: false,
        }
    }
}

/// Share of the source pane kept clear above volume drawn over it.
const VOLUME_OVERLAY_TOP_MARGIN: f64 = 0.8;
/// Top headroom on a dedicated volume pane; bottom stays at 0.0 so columns rest on the pane floor.
const VOLUME_SEPARATE_TOP_MARGIN: f64 = 0.2;

/// An indicator output series' lineage: which binding it belongs to (kind + params), the
/// source series it derives from, and which output slot it is (Bollinger: 0 = upper,
/// 1 = middle, 2 = lower; SMA/EMA: always 0). Platforms read this to render their own
/// indicator chrome (legend chips, counts, settings) without the engine owning any UI.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct IndicatorInfo {
    /// Stable identity shared by every output of this binding. The first output's opaque series
    /// identity is safe because output identities are monotonic and the binding owns all outputs.
    pub binding_id: SeriesId,
    pub kind: Cow<'static, str>,
    pub parameters: IndicatorParameters,
    pub period: usize,
    pub source: SeriesId,
    pub source_input: IndicatorInputSource,
    pub volume_source: Option<SeriesId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mtf_interval_seconds: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mtf_config: Option<MtfConfig>,
    /// Current engine-owned presentation state for this output.
    pub style: IndicatorOutputStyle,
    pub output_name: Cow<'static, str>,
    /// The output's display label in the chart's [`ChartLanguage`] (see
    /// [`indicator_output_label`]), recomputed on every query.
    pub output_label: Cow<'static, str>,
    pub output_index: usize,
    pub output_count: usize,
}

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
pub struct IndicatorParameters {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deviation: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fast: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slow: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub signal: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub smooth: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub multiplier: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub atr_period: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub conversion: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub span: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub displacement: Option<usize>,
    pub period: Option<usize>,
    pub exponential: Option<bool>,
    pub custom: Option<BTreeMap<String, serde_json::Value>>,
}

fn indicator_default_line_width(kind: &IndicatorKind, output_index: usize) -> f64 {
    // The volume average is a thin guide, like EMA.
    if matches!(kind, IndicatorKind::Volume { .. }) && output_index == 1 {
        return 1.0;
    }
    if matches!(
        kind,
        IndicatorKind::Ema { .. } | IndicatorKind::Ichimoku { .. }
    ) {
        1.0
    } else {
        2.0
    }
}

/// Deterministic MA palette cycle (slot 0 keeps canonical `DEFAULT_LINE_COLOR` so single-MA
/// charts stay consistent; subsequent MAs step through distinct high-contrast hues).
const MA_PALETTE: [SeriesDefaultColor; 6] = [
    SeriesDefaultColor::Fixed(crate::DEFAULT_LINE_COLOR),
    SeriesDefaultColor::Themed {
        dark: Color::rgb(0xff, 0x98, 0x00),
        light: Color::rgb(0xe6, 0x51, 0x00),
    },
    SeriesDefaultColor::Themed {
        dark: Color::rgb(0xab, 0x47, 0xbc),
        light: Color::rgb(0x8e, 0x24, 0xaa),
    },
    SeriesDefaultColor::Themed {
        dark: Color::rgb(0x00, 0xbc, 0xd4),
        light: Color::rgb(0x00, 0x83, 0x8f),
    },
    SeriesDefaultColor::Themed {
        dark: Color::rgb(0xec, 0x40, 0x7a),
        light: Color::rgb(0xc2, 0x18, 0x5b),
    },
    SeriesDefaultColor::Themed {
        dark: Color::rgb(0x66, 0xbb, 0x6a),
        light: Color::rgb(0x2e, 0x7d, 0x32),
    },
];

/// The number format a study's outputs open with. Overlays read as prices and take the source's
/// format. Volume quantities abbreviate. Bounded and percentage oscillators take the default two
/// decimals. MACD and ATR are price differences, so they never show fewer decimals than the price
/// or fewer than two.
fn study_price_format(kind: &IndicatorKind, source: SeriesPriceFormat) -> SeriesPriceFormat {
    use IndicatorKind as Kind;
    match kind {
        Kind::Volume { .. } | Kind::Obv if source.kind == PriceFormatKind::Price => {
            SeriesPriceFormat {
                kind: PriceFormatKind::Volume,
                ..source
            }
        }
        Kind::Rsi { .. }
        | Kind::Stochastic { .. }
        | Kind::Mfi { .. }
        | Kind::Adx { .. }
        | Kind::Cci { .. }
        | Kind::WilliamsR { .. }
        | Kind::Roc { .. } => SeriesPriceFormat::default(),
        Kind::Macd { .. } | Kind::Atr { .. }
            if source.kind == PriceFormatKind::Price && source.precision <= 2 =>
        {
            SeriesPriceFormat::default()
        }
        _ => source,
    }
}

fn is_moving_average_kind(kind: &IndicatorKind) -> bool {
    matches!(
        kind,
        IndicatorKind::Sma { .. }
            | IndicatorKind::Ema { .. }
            | IndicatorKind::Wma { .. }
            | IndicatorKind::Rma { .. }
            | IndicatorKind::Hma { .. }
            | IndicatorKind::Dema { .. }
            | IndicatorKind::Tema { .. }
            | IndicatorKind::Vwma { .. }
    )
}

fn indicator_default_color(
    kind: &IndicatorKind,
    output_index: usize,
    ma_cycle_index: usize,
) -> Option<SeriesDefaultColor> {
    match kind {
        IndicatorKind::Sma { .. }
        | IndicatorKind::Ema { .. }
        | IndicatorKind::Wma { .. }
        | IndicatorKind::Rma { .. }
        | IndicatorKind::Hma { .. }
        | IndicatorKind::Dema { .. }
        | IndicatorKind::Tema { .. }
        | IndicatorKind::Vwma { .. } => Some(MA_PALETTE[ma_cycle_index % MA_PALETTE.len()]),
        // Colored by trend direction at frame time.
        IndicatorKind::Supertrend { .. } => None,
        // Span A green, span B red, then conversion, base and lagging.
        IndicatorKind::Ichimoku { .. } => Some(MA_PALETTE[[5, 4, 0, 1, 2][output_index]]),
        IndicatorKind::Volume { .. } => match output_index {
            1 => Some(SeriesDefaultColor::Fixed(crate::frame::ACCENT)),
            _ => None,
        },
        IndicatorKind::Bollinger { .. }
        | IndicatorKind::Donchian { .. }
        | IndicatorKind::Keltner { .. } => Some(MA_PALETTE[usize::from(output_index == 1)]),
        IndicatorKind::SessionVwap { .. } => Some(MA_PALETTE[usize::from(output_index == 0)]),
        IndicatorKind::Stochastic { .. } | IndicatorKind::Adx { .. } => {
            Some(MA_PALETTE[output_index])
        }
        IndicatorKind::Macd { .. } if output_index < 2 => Some(MA_PALETTE[output_index]),
        IndicatorKind::Atr { .. }
        | IndicatorKind::Macd { .. }
        | IndicatorKind::Obv
        | IndicatorKind::Mfi { .. }
        | IndicatorKind::Cci { .. }
        | IndicatorKind::WilliamsR { .. }
        | IndicatorKind::Roc { .. }
        | IndicatorKind::Rsi { .. }
        | IndicatorKind::Custom { .. } => None,
    }
}

impl ChartEngine {
    pub(crate) fn reset_indicator_output_styles_to_defaults(&mut self) {
        let outputs = self
            .indicators
            .iter()
            .map(|binding| (binding.kind.clone(), binding.outputs.clone()))
            .collect::<Vec<_>>();
        for (kind, ids) in outputs {
            for (output_index, id) in ids.into_iter().enumerate() {
                let custom_style = match &kind {
                    IndicatorKind::Custom {
                        type_id, version, ..
                    } => self
                        .custom_studies
                        .get(type_id)
                        .filter(|registration| registration.definition.version == *version)
                        .and_then(|registration| registration.definition.outputs.get(output_index))
                        .map(|output| output.default_style.clone()),
                    _ => None,
                };
                let Some(series) = self.series_entry_mut(id) else {
                    continue;
                };
                series.countdown_visible = false;
                series.line_width = Some(indicator_default_line_width(&kind, output_index));
                series.line_style = 0;
                series.line_color = None;
                if let Some(style) = custom_style {
                    series.visible = style.visible;
                    series.line_width = style.line_width;
                    series.line_color = style.line_color;
                    series.line_style = style.line_style;
                    series.point_markers = style.point_markers;
                    series.up_color = style.up_color;
                    series.down_color = style.down_color;
                    series.area_top_color = style.area_top_color;
                    series.area_bottom_color = style.area_bottom_color;
                }
            }
        }
    }

    /// Applies the engine's canonical four-state momentum palette to an existing histogram series.
    ///
    /// Colors are derived from each value's sign and whether it moved toward or away from zero.
    /// The caller owns only the semantic request; the engine retains palette and row-style ownership.
    pub fn apply_momentum_histogram_colors(&mut self, id: SeriesId) -> bool {
        if self
            .series_entry(id)
            .is_none_or(|series| series.kind != SeriesKind::Histogram)
        {
            return false;
        }
        let market = self.market_colors();
        let Some(colors) = self
            .data
            .series_data(id)
            .map(|(_, values)| momentum_histogram_colors(values[3], market))
        else {
            return false;
        };
        self.set_series_point_colors(id, Some(colors), None, None)
    }

    /// Per-point palettes are stored on the data layer, so a market-color change recolors every
    /// external momentum histogram from its values.
    pub(crate) fn refresh_momentum_histogram_colors(&mut self) {
        for id in self.external_momentum_histogram_series() {
            self.apply_momentum_histogram_colors(id);
        }
    }

    /// Supertrend's per-row direction and its `[down, up]` colors; a line color paints both
    /// directions alike. `None` for every other series.
    pub(crate) fn trend_palette(
        &self,
        series: &crate::SeriesEntry,
    ) -> Option<(&[bool], [Color; 2])> {
        let binding = self.indicators.iter().find(|binding| {
            !binding.trend_up.is_empty() && binding.outputs.first() == Some(&series.id)
        })?;
        let market = self.market_colors();
        let line = series.line_color.as_deref().and_then(Color::parse_css);
        let colors = line.map_or_else(
            || {
                [
                    crate::frame::verbatim_color(&series.down_color, market.down),
                    crate::frame::verbatim_color(&series.up_color, market.up),
                ]
            },
            |line| [line; 2],
        );
        Some((&binding.trend_up, colors))
    }

    /// The trend color a series shows at `index`, for chrome that names one bar.
    pub(crate) fn trend_color_at(&self, id: SeriesId, index: TimePointIndex) -> Option<Color> {
        let (up, colors) = self.trend_palette(self.series_entry(id)?)?;
        let row = self.data.plot(id).search(index, MismatchDirection::None)?;
        Some(colors[usize::from(*up.get(row)?)])
    }

    pub(crate) fn indicator_memory_usage(&self) -> (usize, usize) {
        self.indicators.iter().fold((0, 0), |usage, binding| {
            (
                usage.0
                    + match &binding.runtime {
                        BindingRuntime::BuiltIn(runtime) => runtime.runtime_bytes(),
                        BindingRuntime::Custom(_) => 0,
                    }
                    + binding.inputs.capacity_bytes()
                    + binding.trend_up.capacity()
                    + match &binding.kind {
                        IndicatorKind::SessionVwap { sessions, .. } => {
                            sessions.capacity() * std::mem::size_of::<crate::ResampleBoundary>()
                        }
                        _ => 0,
                    }
                    + binding
                        .mtf_config
                        .as_ref()
                        .map_or(0, MtfConfig::capacity_bytes)
                    + binding.mtf_bars.capacity() * std::mem::size_of::<crate::ResampledBar>(),
                usage.1
                    + match &binding.runtime {
                        BindingRuntime::BuiltIn(runtime) => runtime.transfer_capacity_bytes(),
                        BindingRuntime::Custom(_) => 0,
                    },
            )
        })
    }

    /// Source rows read by each binding's last update, including derived-input and aligned-volume
    /// rows it rewrote, summed over bindings.
    pub fn last_indicator_work_rows(&self) -> usize {
        self.indicators
            .iter()
            .map(|binding| {
                binding.inputs.last_rows()
                    + match &binding.runtime {
                        BindingRuntime::BuiltIn(runtime) => runtime.last_work_rows(),
                        BindingRuntime::Custom(_) => 0,
                    }
            })
            .sum()
    }

    /// Return one typed definition for each live indicator binding in creation/dependency order.
    pub fn indicator_bindings(&self) -> Vec<IndicatorBindingInfo> {
        self.indicators
            .iter()
            .map(|binding| IndicatorBindingInfo {
                binding_id: binding.outputs[0],
                kind: binding.kind.clone(),
                source: binding.source,
                source_input: binding.source_input,
                volume_source: binding.volume_source,
                mtf_interval_seconds: binding.mtf_interval_seconds,
                mtf_config: binding.mtf_config.clone(),
                outputs: binding.outputs.clone(),
                styles: binding
                    .outputs
                    .iter()
                    .filter_map(|&id| self.series_entry(id).map(indicator_output_style))
                    .collect(),
            })
            .collect()
    }

    /// Whether the chart currently owns at least one live native indicator binding.
    #[must_use]
    pub fn has_indicator_bindings(&self) -> bool {
        !self.indicators.is_empty()
    }

    /// Remove every native indicator binding as one engine-owned operation.
    pub fn clear_indicator_bindings(&mut self) -> bool {
        let binding_ids = self
            .indicators
            .iter()
            .filter_map(|binding| binding.outputs.first().copied())
            .collect::<Vec<_>>();
        if binding_ids.is_empty() {
            return false;
        }
        // One undo brings every binding back.
        self.begin_history_group();
        for binding_id in binding_ids {
            let _ = self.remove_indicator_binding(binding_id);
        }
        self.end_history_group();
        true
    }

    /// Current chart-wide chrome policy inherited by every engine-owned indicator output.
    #[must_use]
    pub const fn indicator_chrome_options(&self) -> IndicatorChromeOptions {
        self.indicator_chrome
    }

    /// Apply one chart-wide indicator chrome policy to current and future bindings.
    pub fn set_indicator_chrome_options(&mut self, options: IndicatorChromeOptions) -> bool {
        let mut changed = self.indicator_chrome != options;
        self.indicator_chrome = options;
        let outputs = self
            .indicators
            .iter()
            .flat_map(|binding| binding.outputs.iter().copied())
            .collect::<Vec<_>>();
        for output in outputs {
            if let Some(series) = self.series_entry_mut(output) {
                changed |= series.title_visible != options.name_labels_visible
                    || series.last_value_visible != options.value_labels_visible
                    || series.price_line_visible != options.price_lines_visible;
                series.title_visible = options.name_labels_visible;
                series.last_value_visible = options.value_labels_visible;
                series.price_line_visible = options.price_lines_visible;
            }
        }
        changed |= self.apply_indicator_chrome_to_external_studies(options);
        if changed {
            self.invalidate_frame_layout_and_axis();
        }
        changed
    }

    /// Set every output in one binding visible or hidden as one engine-owned operation.
    pub fn set_indicator_binding_visible(&mut self, binding_id: SeriesId, visible: bool) -> bool {
        let Some(outputs) = self
            .indicators
            .iter()
            .find(|binding| binding.outputs.first() == Some(&binding_id))
            .map(|binding| binding.outputs.clone())
        else {
            return false;
        };
        let changed = outputs.iter().any(|&output| {
            self.series_entry(output)
                .is_some_and(|series| series.visible != visible)
        });
        for output in outputs {
            self.set_series_visible(output, visible);
        }
        changed
    }

    /// Where one binding currently draws: over its source's pane or in a pane of its own.
    #[must_use]
    pub fn indicator_binding_pane(&self, binding_id: SeriesId) -> Option<IndicatorPane> {
        let binding = self
            .indicators
            .iter()
            .find(|binding| binding.outputs.first() == Some(&binding_id))?;
        let source_pane = self.series_entry(binding.source)?.pane_index;
        let output_pane = self.series_entry(binding_id)?.pane_index;
        Some(if output_pane == source_pane {
            IndicatorPane::Source
        } else {
            IndicatorPane::Separate
        })
    }

    /// Move every output of one binding over its source's pane or into a fresh pane of its own,
    /// as one engine-owned operation. A pane the outputs leave empty collapses. Returns whether
    /// the placement changed.
    pub fn set_indicator_binding_pane(
        &mut self,
        binding_id: SeriesId,
        pane: IndicatorPane,
    ) -> bool {
        let Some((source, outputs, volume)) = self
            .indicators
            .iter()
            .find(|binding| binding.outputs.first() == Some(&binding_id))
            .map(|binding| {
                (
                    binding.source,
                    binding.outputs.clone(),
                    matches!(binding.kind, IndicatorKind::Volume { .. }),
                )
            })
        else {
            return false;
        };
        if self.indicator_binding_pane(binding_id) == Some(pane)
            || pane == IndicatorPane::Separate && !self.has_pane_capacity()
        {
            return false;
        }
        match pane {
            IndicatorPane::Source => {
                for &output in &outputs {
                    // Collapsing the pane an output leaves renumbers the panes below it.
                    let Some(source_pane) = self.series_entry(source).map(|s| s.pane_index) else {
                        return false;
                    };
                    // The source pane exists, so no pane is created and no stretch applies.
                    if !self.try_set_series_pane(output, source_pane, None) {
                        return false;
                    }
                    self.set_series_price_scale(output, PriceScaleTarget::Overlay);
                }
                self.apply_volume_overlay_margins(binding_id);
            }
            IndicatorPane::Separate => {
                self.place_outputs_in_oscillator_pane(&outputs);
                for &output in &outputs {
                    self.set_series_price_scale(output, PriceScaleTarget::Right);
                }
                if volume && let Some(pane) = self.series_entry(binding_id).map(|s| s.pane_index) {
                    self.set_price_scale_margins_for(
                        pane,
                        PriceScaleTarget::Right,
                        VOLUME_SEPARATE_TOP_MARGIN,
                        0.0,
                    );
                }
            }
        }
        self.invalidate_frame_layout_and_axis();
        self.indicator_binding_pane(binding_id) == Some(pane)
    }

    /// Keep a Volume binding drawn over its source in the bottom part of the source pane.
    /// Does nothing for other bindings.
    pub(crate) fn apply_volume_overlay_margins(&mut self, binding_id: SeriesId) {
        let Some(source) = self
            .indicators
            .iter()
            .find(|binding| {
                binding.outputs.first() == Some(&binding_id)
                    && matches!(binding.kind, IndicatorKind::Volume { .. })
            })
            .map(|binding| binding.source)
        else {
            return;
        };
        if let Some(source_pane) = self.series_entry(source).map(|s| s.pane_index) {
            self.set_price_scale_margins_for(
                source_pane,
                PriceScaleTarget::Overlay,
                VOLUME_OVERLAY_TOP_MARGIN,
                0.0,
            );
        }
    }

    /// Remove one complete indicator binding by its stable binding identity.
    pub fn remove_indicator_binding(&mut self, binding_id: SeriesId) -> bool {
        if !self
            .indicators
            .iter()
            .any(|binding| binding.outputs.first() == Some(&binding_id))
        {
            return false;
        }
        self.remove_series(binding_id)
    }

    /// Remove the complete native indicator binding that owns one output series.
    pub fn remove_indicator_for_series(&mut self, series_id: SeriesId) -> bool {
        let Some(binding_id) = self.indicator_binding_id(series_id) else {
            return false;
        };
        self.remove_indicator_binding(binding_id)
    }

    /// Replace one output's presentation atomically while retaining the binding and output id.
    /// Invalid widths are rejected before any series state is changed.
    pub fn set_indicator_output_style(
        &mut self,
        output: SeriesId,
        style: IndicatorOutputStyle,
    ) -> bool {
        if !output_style_is_valid(&style)
            || !self
                .indicators
                .iter()
                .any(|binding| binding.outputs.contains(&output))
        {
            return false;
        }
        let visible = style.visible;
        self.write_output_style(output, style, visible)
    }

    /// Write a validated output style. `painted_visible` is the series' resulting visibility; it
    /// goes through `set_series_visible` so autoscale and axes stop following a hidden line.
    pub(crate) fn write_output_style(
        &mut self,
        output: SeriesId,
        style: IndicatorOutputStyle,
        painted_visible: bool,
    ) -> bool {
        let Some(series) = self.series_entry_mut(output) else {
            return false;
        };
        series.line_color = style.line_color;
        series.line_width = style.line_width;
        series.line_style = style.line_style;
        series.point_markers = style.point_markers;
        series.up_color = style.up_color;
        series.down_color = style.down_color;
        series.area_top_color = style.area_top_color;
        series.area_bottom_color = style.area_bottom_color;
        self.invalidate_frame_series(output);
        self.set_series_visible(output, painted_visible);
        true
    }

    /// The binding an output series belongs to, or `None` when `id` is not an indicator output
    /// (a plain series, an unknown/removed id, or a source series itself).
    pub fn indicator_info(&self, id: SeriesId) -> Option<IndicatorInfo> {
        self.indicators.iter().find_map(|binding| {
            binding
                .outputs
                .iter()
                .position(|&output| output == id)
                .map(|output_index| {
                    let (kind, period, parameters) = match binding.kind {
                        IndicatorKind::Bollinger { period, deviation } => (
                            "bollinger",
                            period,
                            IndicatorParameters {
                                period: Some(period),
                                deviation: Some(deviation),
                                ..Default::default()
                            },
                        ),
                        IndicatorKind::SessionVwap { deviation, .. } => (
                            "session_vwap",
                            0,
                            IndicatorParameters {
                                deviation: Some(deviation),
                                ..Default::default()
                            },
                        ),
                        IndicatorKind::Stochastic {
                            period,
                            smooth,
                            signal,
                        } => (
                            "stochastic",
                            period,
                            IndicatorParameters {
                                period: Some(period),
                                smooth: Some(smooth),
                                signal: Some(signal),
                                ..Default::default()
                            },
                        ),
                        IndicatorKind::Ichimoku {
                            conversion,
                            base,
                            span,
                            displacement,
                        } => (
                            "ichimoku",
                            base,
                            IndicatorParameters {
                                conversion: Some(conversion),
                                base: Some(base),
                                span: Some(span),
                                displacement: Some(displacement),
                                ..Default::default()
                            },
                        ),
                        IndicatorKind::Keltner {
                            period,
                            atr_period,
                            multiplier,
                        } => (
                            "keltner",
                            period,
                            IndicatorParameters {
                                period: Some(period),
                                atr_period: Some(atr_period),
                                multiplier: Some(multiplier),
                                ..Default::default()
                            },
                        ),
                        IndicatorKind::Supertrend { period, multiplier } => (
                            "supertrend",
                            period,
                            IndicatorParameters {
                                period: Some(period),
                                multiplier: Some(multiplier),
                                ..Default::default()
                            },
                        ),
                        IndicatorKind::Macd { fast, slow, signal } => (
                            "macd",
                            slow,
                            IndicatorParameters {
                                fast: Some(fast),
                                slow: Some(slow),
                                signal: Some(signal),
                                ..Default::default()
                            },
                        ),
                        IndicatorKind::Custom { ref parameters, .. } => (
                            "custom",
                            0,
                            IndicatorParameters {
                                custom: Some(parameters.clone()),
                                ..Default::default()
                            },
                        ),
                        IndicatorKind::Sma { period }
                        | IndicatorKind::Ema { period }
                        | IndicatorKind::Wma { period }
                        | IndicatorKind::Rma { period }
                        | IndicatorKind::Hma { period }
                        | IndicatorKind::Dema { period }
                        | IndicatorKind::Tema { period }
                        | IndicatorKind::Vwma { period }
                        | IndicatorKind::Mfi { period }
                        | IndicatorKind::Cci { period }
                        | IndicatorKind::WilliamsR { period }
                        | IndicatorKind::Roc { period }
                        | IndicatorKind::Donchian { period }
                        | IndicatorKind::Atr { period }
                        | IndicatorKind::Adx { period }
                        | IndicatorKind::Rsi { period } => (
                            indicator_kind_name(&binding.kind),
                            period,
                            IndicatorParameters {
                                period: Some(period),
                                ..IndicatorParameters::default()
                            },
                        ),
                        IndicatorKind::Obv => ("obv", 0, IndicatorParameters::default()),
                        IndicatorKind::Volume {
                            period,
                            exponential,
                        } => (
                            "volume",
                            period,
                            IndicatorParameters {
                                period: Some(period),
                                exponential: Some(exponential),
                                ..IndicatorParameters::default()
                            },
                        ),
                    };
                    let output_name = if let IndicatorKind::Custom {
                        ref type_id,
                        ref version,
                        ..
                    } = binding.kind
                    {
                        Cow::Owned(
                            self.custom_studies
                                .get(type_id)
                                .filter(|d| d.definition.version == *version)
                                .and_then(|d| d.definition.outputs.get(output_index))
                                .map_or_else(
                                    || format!("Output {}", output_index + 1),
                                    |o| o.name.clone(),
                                ),
                        )
                    } else {
                        Cow::Borrowed(indicator_output_name(&binding.kind, output_index))
                    };
                    // A custom study's output names are the host's own words in every language.
                    let output_label = if matches!(binding.kind, IndicatorKind::Custom { .. }) {
                        output_name.clone()
                    } else {
                        Cow::Owned(indicator_output_label(
                            &binding.kind,
                            output_index,
                            self.language,
                        ))
                    };
                    IndicatorInfo {
                        binding_id: binding.outputs[0],
                        kind: if let IndicatorKind::Custom { ref type_id, .. } = binding.kind {
                            Cow::Owned(type_id.clone())
                        } else {
                            Cow::Borrowed(kind)
                        },
                        parameters,
                        period,
                        source: binding.source,
                        source_input: binding.source_input,
                        volume_source: binding.volume_source,
                        mtf_interval_seconds: binding.mtf_interval_seconds,
                        mtf_config: binding.mtf_config.clone(),
                        style: self
                            .series_entry(binding.outputs[output_index])
                            .map(indicator_output_style)
                            .unwrap_or_default(),
                        output_name,
                        output_label,
                        output_index,
                        output_count: binding.outputs.len(),
                    }
                })
        })
    }

    /// Add a Rust-native simple moving-average producer. The returned line series is owned by the
    /// engine and is recomputed whenever its source series changes.
    pub fn add_sma(&mut self, source: SeriesId, period: usize) -> Option<SeriesId> {
        self.add_indicator_kind(source, IndicatorKind::Sma { period }, None)
            .into_iter()
            .next()
    }

    /// Add a Rust-native exponential moving-average producer.
    pub fn add_ema(&mut self, source: SeriesId, period: usize) -> Option<SeriesId> {
        self.add_indicator_kind(source, IndicatorKind::Ema { period }, None)
            .into_iter()
            .next()
    }

    /// Add an engine-owned volume histogram and exponential moving-average line in its own pane.
    pub fn add_volume(
        &mut self,
        source: SeriesId,
        volume_source: SeriesId,
        period: usize,
    ) -> Vec<SeriesId> {
        self.add_indicator_kind(
            source,
            IndicatorKind::Volume {
                period,
                exponential: true,
            },
            Some(volume_source),
        )
    }

    /// Add an indicator from its typed definition, applying the same output, pane, and chrome
    /// defaults as the specialized convenience methods. Invalid definitions return no outputs and
    /// leave the chart unchanged.
    pub fn add_indicator_kind(
        &mut self,
        source: SeriesId,
        kind: IndicatorKind,
        volume_source: Option<SeriesId>,
    ) -> Vec<SeriesId> {
        self.add_indicator_kind_with_input(source, kind.default_input_source(), kind, volume_source)
    }

    /// Add an indicator with an explicit scalar source. Existing convenience methods use close;
    /// this typed path is used for hlc3/hl2 and other study-input selections.
    pub fn add_indicator_kind_with_input(
        &mut self,
        source: SeriesId,
        source_input: IndicatorInputSource,
        kind: IndicatorKind,
        volume_source: Option<SeriesId>,
    ) -> Vec<SeriesId> {
        self.add_indicator_kind_internal(source, source_input, kind, volume_source, None)
    }

    /// Add a Multi-Timeframe (MTF) indicator computed on UTC-aligned `interval_seconds` resampled
    /// bars and projected onto the source timeline as a non-repainting stepped series (completed
    /// higher-timeframe bars only — strictly zero lookahead).
    pub fn add_mtf_indicator(
        &mut self,
        source: SeriesId,
        interval_seconds: u32,
        kind: IndicatorKind,
        volume_source: Option<SeriesId>,
    ) -> Vec<SeriesId> {
        self.add_mtf_indicator_with_input_and_config(
            source,
            kind.default_input_source(),
            MtfConfig::utc_interval(interval_seconds),
            kind,
            volume_source,
        )
    }

    /// Add a Multi-Timeframe (MTF) indicator with an explicit scalar source input.
    pub fn add_mtf_indicator_with_input(
        &mut self,
        source: SeriesId,
        source_input: IndicatorInputSource,
        interval_seconds: u32,
        kind: IndicatorKind,
        volume_source: Option<SeriesId>,
    ) -> Vec<SeriesId> {
        self.add_mtf_indicator_with_input_and_config(
            source,
            source_input,
            MtfConfig::utc_interval(interval_seconds),
            kind,
            volume_source,
        )
    }

    /// Add a Multi-Timeframe (MTF) indicator configured with either a UTC-aligned fixed interval
    /// or host-resolved calendar/session boundaries and an explicit partial-bar policy.
    pub fn add_mtf_indicator_with_config(
        &mut self,
        source: SeriesId,
        config: MtfConfig,
        kind: IndicatorKind,
        volume_source: Option<SeriesId>,
    ) -> Vec<SeriesId> {
        self.add_mtf_indicator_with_input_and_config(
            source,
            kind.default_input_source(),
            config,
            kind,
            volume_source,
        )
    }

    /// Add a Multi-Timeframe (MTF) indicator with an explicit scalar source input, schedule, and
    /// partial-bar policy.
    pub fn add_mtf_indicator_with_input_and_config(
        &mut self,
        source: SeriesId,
        source_input: IndicatorInputSource,
        config: MtfConfig,
        kind: IndicatorKind,
        volume_source: Option<SeriesId>,
    ) -> Vec<SeriesId> {
        if !config.validate()
            || matches!(kind, IndicatorKind::Custom { .. })
            || kind.requires_source_bars()
        {
            return Vec::new();
        }
        self.add_indicator_kind_internal(source, source_input, kind, volume_source, Some(config))
    }

    /// Effective higher-timeframe buckets last computed for an MTF indicator binding (accepts
    /// either the binding ID or any output series ID owned by the binding).
    ///
    /// In `PartialBarPolicy::ConfirmedOnly` mode only closed buckets are returned; in
    /// `PartialBarPolicy::Include` mode forming buckets are included with `is_partial: true`.
    pub fn mtf_indicator_bars(&self, id: SeriesId) -> Option<&[crate::ResampledBar]> {
        self.indicators
            .iter()
            .find(|binding| binding.mtf_config.is_some() && binding.outputs.contains(&id))
            .map(|binding| binding.mtf_bars.as_slice())
    }

    fn add_indicator_kind_internal(
        &mut self,
        source: SeriesId,
        source_input: IndicatorInputSource,
        kind: IndicatorKind,
        volume_source: Option<SeriesId>,
        mtf_config: Option<MtfConfig>,
    ) -> Vec<SeriesId> {
        // A study that needs its own pane is refused before it creates anything. Undo and state
        // import bring back studies that already existed, so they are placed instead.
        if !self.has_pane_capacity()
            && self.history.recording()
            && self.study_restore_pane_cursor.is_none()
            && !matches!(kind, IndicatorKind::Custom { .. })
            && kind.valid_native_parameters()
            && Self::indicator_schema(&kind)
                .catalog
                .is_some_and(|catalog| catalog.recommended_pane == IndicatorPane::Separate)
        {
            return Vec::new();
        }
        let ids = self.add_indicator(
            source,
            source_input,
            kind.clone(),
            volume_source,
            mtf_config,
        );
        match kind {
            IndicatorKind::Volume { .. } => {
                if let Some(&histogram) = ids.first() {
                    self.convert_series_kind(histogram, SeriesKind::Histogram);
                    // Volume columns read in the direction of the bar that traded them.
                    if let Some(series) = self.series_entry_mut(histogram) {
                        series.histogram_updown = true;
                    }
                    if self.place_outputs_in_oscillator_pane(&ids)
                        && let Some(pane) = self.series_entry(histogram).map(|s| s.pane_index)
                    {
                        self.set_price_scale_margins_for(
                            pane,
                            PriceScaleTarget::Right,
                            VOLUME_SEPARATE_TOP_MARGIN,
                            0.0,
                        );
                    }
                }
            }
            IndicatorKind::Macd { .. } => {
                if let [line, _, histogram] = ids.as_slice() {
                    self.convert_series_kind(*histogram, SeriesKind::Histogram);
                    self.place_outputs_in_oscillator_pane(&ids);
                    self.set_series_reference_lines(
                        *line,
                        &[SeriesReferenceLine {
                            value: 0.0,
                            style: LineStyle::Dotted,
                            color: None,
                        }],
                    );
                }
            }
            IndicatorKind::Roc { .. } => {
                if let Some(&id) = ids.first() {
                    self.place_outputs_in_oscillator_pane(&ids);
                    self.set_series_reference_lines(
                        id,
                        &[SeriesReferenceLine {
                            value: 0.0,
                            style: LineStyle::Dotted,
                            color: None,
                        }],
                    );
                }
            }
            IndicatorKind::Atr { .. } | IndicatorKind::Adx { .. } | IndicatorKind::Obv => {
                if !ids.is_empty() {
                    self.place_outputs_in_oscillator_pane(&ids);
                }
            }
            IndicatorKind::Rsi { .. } => {
                if let Some(&id) = ids.first() {
                    self.place_outputs_in_oscillator_pane(&ids);
                    self.set_series_threshold_region(id, Some(RSI_REGION));
                }
            }
            IndicatorKind::Stochastic { .. } | IndicatorKind::Mfi { .. } => {
                if let Some(&id) = ids.first() {
                    self.place_outputs_in_oscillator_pane(&ids);
                    self.set_series_threshold_region(id, Some(STOCHASTIC_REGION));
                }
            }
            IndicatorKind::Cci { .. } => {
                if let Some(&id) = ids.first() {
                    self.place_outputs_in_oscillator_pane(&ids);
                    self.set_series_threshold_region(id, Some(CCI_REGION));
                }
            }
            IndicatorKind::WilliamsR { .. } => {
                if let Some(&id) = ids.first() {
                    self.place_outputs_in_oscillator_pane(&ids);
                    self.set_series_threshold_region(id, Some(WILLIAMS_R_REGION));
                }
            }
            IndicatorKind::Sma { .. }
            | IndicatorKind::Ema { .. }
            | IndicatorKind::Wma { .. }
            | IndicatorKind::Rma { .. }
            | IndicatorKind::Hma { .. }
            | IndicatorKind::Dema { .. }
            | IndicatorKind::Tema { .. }
            | IndicatorKind::Vwma { .. }
            | IndicatorKind::Supertrend { .. }
            | IndicatorKind::Ichimoku { .. }
            | IndicatorKind::Bollinger { .. }
            | IndicatorKind::Donchian { .. }
            | IndicatorKind::Keltner { .. }
            | IndicatorKind::SessionVwap { .. } => {
                if let Some((pane, target)) = self.series_price_scale(source) {
                    for &id in &ids {
                        if let Some((output_pane, output_target)) = self.series_price_scale(id) {
                            if output_pane != pane {
                                self.set_series_pane(id, pane, None);
                            }
                            if output_target != target {
                                self.set_series_price_scale(id, target);
                            }
                        }
                    }
                }
            }
            IndicatorKind::Custom { .. } => {}
        }
        if let Some(&binding) = ids.first() {
            self.record_indicator_added(binding);
        }
        ids
    }

    /// Change the scalar source of an existing binding while retaining all output identities.
    /// The owner rebuilds from the source and propagates the revision to chained studies.
    pub fn set_indicator_input_source(
        &mut self,
        output: SeriesId,
        source_input: IndicatorInputSource,
    ) -> bool {
        let Some(index) = self
            .indicators
            .iter()
            .position(|binding| binding.outputs.contains(&output))
        else {
            return false;
        };
        if self.indicators[index].source_input == source_input {
            return true;
        }
        self.indicators[index].source_input = source_input;
        if let BindingRuntime::Custom(custom) = &mut self.indicators[index].runtime {
            custom.state = CustomBindingState::Pending;
        }
        self.refresh_indicator(index);
        true
    }

    /// Edit a native study in place. Only Volume accepts an averaging mode.
    pub fn update_indicator(
        &mut self,
        binding_id: SeriesId,
        period: usize,
        exponential: Option<bool>,
    ) -> bool {
        let Some(index) = self.indicator_index(binding_id) else {
            return false;
        };
        if !(1..=1_000_000).contains(&period) {
            return false;
        }
        let binding = &self.indicators[index];
        let kind = match binding.kind {
            IndicatorKind::Bollinger { deviation, .. } if exponential.is_none() => {
                IndicatorKind::Bollinger { period, deviation }
            }
            IndicatorKind::Sma { .. } if exponential.is_none() => IndicatorKind::Sma { period },
            IndicatorKind::Ema { .. } if exponential.is_none() => IndicatorKind::Ema { period },
            IndicatorKind::Wma { .. } if exponential.is_none() => IndicatorKind::Wma { period },
            IndicatorKind::Rma { .. } if exponential.is_none() => IndicatorKind::Rma { period },
            IndicatorKind::Hma { .. } if exponential.is_none() => IndicatorKind::Hma { period },
            IndicatorKind::Dema { .. } if exponential.is_none() => IndicatorKind::Dema { period },
            IndicatorKind::Tema { .. } if exponential.is_none() => IndicatorKind::Tema { period },
            IndicatorKind::Vwma { .. } if exponential.is_none() => IndicatorKind::Vwma { period },
            IndicatorKind::Mfi { .. } if exponential.is_none() => IndicatorKind::Mfi { period },
            IndicatorKind::Cci { .. } if exponential.is_none() => IndicatorKind::Cci { period },
            IndicatorKind::WilliamsR { .. } if exponential.is_none() => {
                IndicatorKind::WilliamsR { period }
            }
            IndicatorKind::Roc { .. } if exponential.is_none() => IndicatorKind::Roc { period },
            IndicatorKind::Donchian { .. } if exponential.is_none() => {
                IndicatorKind::Donchian { period }
            }
            IndicatorKind::Keltner {
                atr_period,
                multiplier,
                ..
            } if exponential.is_none() => IndicatorKind::Keltner {
                period,
                atr_period,
                multiplier,
            },
            IndicatorKind::Atr { .. } if exponential.is_none() => IndicatorKind::Atr { period },
            IndicatorKind::Adx { .. } if exponential.is_none() => IndicatorKind::Adx { period },
            IndicatorKind::Supertrend { multiplier, .. } if exponential.is_none() => {
                IndicatorKind::Supertrend { period, multiplier }
            }
            IndicatorKind::Rsi { .. } if exponential.is_none() => IndicatorKind::Rsi { period },
            IndicatorKind::Stochastic { smooth, signal, .. } if exponential.is_none() => {
                IndicatorKind::Stochastic {
                    period,
                    smooth,
                    signal,
                }
            }
            IndicatorKind::Volume {
                exponential: current,
                ..
            } => IndicatorKind::Volume {
                period,
                exponential: exponential.unwrap_or(current),
            },
            _ => return false,
        };
        self.replace_indicator_kind(binding_id, kind)
    }

    /// Replace parameters only within the same native study. Its plots retain their identities.
    pub fn replace_indicator_kind(&mut self, binding_id: SeriesId, kind: IndicatorKind) -> bool {
        let Some(index) = self.indicator_index(binding_id) else {
            return false;
        };
        let binding = &self.indicators[index];
        if std::mem::discriminant(&binding.kind) != std::mem::discriminant(&kind)
            || !kind.valid_native_parameters()
            || (binding.mtf_config.is_some() && kind.requires_source_bars())
        {
            return false;
        }
        if binding.kind == kind {
            return true;
        }
        self.retitle_indicator(index, self.language, Some(&kind));
        self.apply_output_displacement(&kind, &self.indicators[index].outputs.clone());
        self.indicators[index].kind = kind;
        self.refresh_indicator(index);
        true
    }

    /// Overlay the named parameters onto a native study's definition. Omitted parameters, such
    /// as a session calendar, keep their current values.
    pub fn patch_indicator(&mut self, binding_id: SeriesId, patch: &serde_json::Value) -> bool {
        let Some(index) = self.indicator_index(binding_id) else {
            return false;
        };
        let (Ok(serde_json::Value::Object(mut definition)), Some(patch)) = (
            serde_json::to_value(&self.indicators[index].kind),
            patch.as_object(),
        ) else {
            return false;
        };
        definition.extend(patch.clone());
        serde_json::from_value(serde_json::Value::Object(definition))
            .is_ok_and(|kind| self.replace_indicator_kind(binding_id, kind))
    }

    /// Refresh only generated titles when the language or definition changes.
    pub(super) fn retitle_indicator(
        &mut self,
        index: usize,
        previous: ChartLanguage,
        replacement: Option<&IndicatorKind>,
    ) {
        let binding = &self.indicators[index];
        for (slot, &id) in binding.outputs.iter().enumerate() {
            let Some(entry) = self
                .data
                .series_slot(id)
                .and_then(|i| self.series.get_mut(i))
            else {
                continue;
            };
            let title = |kind: &IndicatorKind, language| {
                indicator_series_title(
                    kind,
                    slot,
                    language,
                    binding.mtf_config.as_ref(),
                    binding.mtf_interval_seconds,
                )
            };
            if entry.title == title(&binding.kind, previous) {
                entry.title = title(replacement.unwrap_or(&binding.kind), self.language);
            }
        }
    }

    fn refresh_indicator(&mut self, index: usize) {
        self.indicator_changes.clear();
        let changes = self.rebuild_indicator(index, 0, true);
        self.indicator_changes.extend(changes.into_iter().flatten());
        self.propagate_indicator_changes();
        self.sync_time_points();
    }

    /// Return the bounded typed editor schema for an indicator definition.
    pub fn indicator_schema(kind: &IndicatorKind) -> IndicatorSchema {
        if let IndicatorKind::Custom {
            type_id,
            parameters,
            output_count,
            ..
        } = kind
        {
            return IndicatorSchema {
                revision: INDICATOR_SCHEMA_REVISION,
                kind: type_id.clone(),
                catalog: None,
                parameters: parameters
                    .iter()
                    .map(|(name, default)| IndicatorParameterDescriptor {
                        name: name.clone(),
                        parameter_type: IndicatorParameterType::Number,
                        default: default.clone(),
                        min: None,
                        max: None,
                        options: None,
                    })
                    .collect(),
                outputs: (0..*output_count)
                    .map(|index| IndicatorOutputDescriptor {
                        name: format!("Output {}", index + 1),
                        index,
                        supports_style: true,
                    })
                    .collect(),
            };
        }
        let mut parameters = vec![IndicatorParameterDescriptor {
            name: "source".into(),
            parameter_type: IndicatorParameterType::Source,
            default: serde_json::json!(kind.default_input_source()),
            min: None,
            max: None,
            options: None,
        }];
        let integer = |name: &str, default: usize| IndicatorParameterDescriptor {
            name: name.into(),
            parameter_type: IndicatorParameterType::Integer,
            default: serde_json::json!(default),
            min: Some(1.0),
            max: Some(1_000_000.0),
            options: None,
        };
        let number = |name: &str, default: f64| IndicatorParameterDescriptor {
            name: name.into(),
            parameter_type: IndicatorParameterType::Number,
            default: serde_json::json!(default),
            min: Some(0.0),
            max: None,
            options: None,
        };
        let volume_parameter = || IndicatorParameterDescriptor {
            name: "volume_source".into(),
            parameter_type: IndicatorParameterType::Series,
            default: serde_json::Value::Null,
            min: None,
            max: None,
            options: None,
        };
        match *kind {
            IndicatorKind::Bollinger { period, deviation } => {
                parameters.push(integer("period", period));
                parameters.push(number("deviation", deviation));
            }
            IndicatorKind::SessionVwap { deviation, .. } => {
                parameters.push(number("deviation", deviation));
                parameters.push(volume_parameter());
            }
            IndicatorKind::Macd { fast, slow, signal } => {
                parameters.extend([
                    integer("fast", fast),
                    integer("slow", slow),
                    integer("signal", signal),
                ]);
            }
            IndicatorKind::Sma { period }
            | IndicatorKind::Ema { period }
            | IndicatorKind::Wma { period }
            | IndicatorKind::Rma { period }
            | IndicatorKind::Hma { period }
            | IndicatorKind::Dema { period }
            | IndicatorKind::Tema { period }
            | IndicatorKind::Atr { period }
            | IndicatorKind::Adx { period }
            | IndicatorKind::Rsi { period }
            | IndicatorKind::Cci { period }
            | IndicatorKind::WilliamsR { period }
            | IndicatorKind::Roc { period }
            | IndicatorKind::Donchian { period } => parameters.push(integer("period", period)),
            IndicatorKind::Vwma { period } | IndicatorKind::Mfi { period } => {
                parameters.push(integer("period", period));
                parameters.push(volume_parameter());
            }
            IndicatorKind::Obv => parameters.push(volume_parameter()),
            IndicatorKind::Supertrend { period, multiplier } => {
                parameters.push(integer("period", period));
                parameters.push(number("multiplier", multiplier));
            }
            IndicatorKind::Keltner {
                period,
                atr_period,
                multiplier,
            } => {
                parameters.push(integer("period", period));
                parameters.push(integer("atr_period", atr_period));
                parameters.push(number("multiplier", multiplier));
            }
            IndicatorKind::Ichimoku {
                conversion,
                base,
                span,
                displacement,
            } => {
                parameters.extend([
                    integer("conversion", conversion),
                    integer("base", base),
                    integer("span", span),
                ]);
                parameters.push(IndicatorParameterDescriptor {
                    min: Some(0.0),
                    max: Some(MAX_DISPLACEMENT as f64),
                    ..integer("displacement", displacement)
                });
            }
            IndicatorKind::Stochastic {
                period,
                smooth,
                signal,
            } => parameters.extend([
                integer("period", period),
                integer("smooth", smooth),
                integer("signal", signal),
            ]),
            IndicatorKind::Volume {
                period,
                exponential,
            } => {
                parameters.push(integer("period", period));
                parameters.push(IndicatorParameterDescriptor {
                    name: "exponential".into(),
                    parameter_type: IndicatorParameterType::Boolean,
                    default: serde_json::json!(exponential),
                    min: None,
                    max: None,
                    options: None,
                });
                parameters.push(volume_parameter());
            }
            IndicatorKind::Custom { .. } => unreachable!("custom schema handled above"),
        }
        let line = |period| IndicatorPlot {
            plot_type: "line".into(),
            warm_up_bars: period,
        };
        let (category, recommended_pane, plots) = match *kind {
            IndicatorKind::Bollinger { period, .. } | IndicatorKind::Donchian { period } => {
                ("volatility", IndicatorPane::Source, vec![line(period); 3])
            }
            IndicatorKind::SessionVwap { .. } => {
                ("volume", IndicatorPane::Source, vec![line(1); 3])
            }
            IndicatorKind::Macd { slow, signal, .. } => {
                let warm = slow.saturating_add(signal.saturating_sub(1));
                (
                    "momentum",
                    IndicatorPane::Separate,
                    vec![
                        line(slow),
                        line(warm),
                        IndicatorPlot {
                            plot_type: "histogram".into(),
                            warm_up_bars: warm,
                        },
                    ],
                )
            }
            IndicatorKind::Sma { period }
            | IndicatorKind::Ema { period }
            | IndicatorKind::Wma { period }
            | IndicatorKind::Rma { period } => ("trend", IndicatorPane::Source, vec![line(period)]),
            IndicatorKind::Hma { period } => (
                "trend",
                IndicatorPane::Source,
                vec![line(charts_indicators::hma_warm_up_bars(period))],
            ),
            IndicatorKind::Vwma { period } => ("trend", IndicatorPane::Source, vec![line(period)]),
            IndicatorKind::Tema { period } => (
                "trend",
                IndicatorPane::Source,
                vec![line(period.saturating_mul(3).saturating_sub(2))],
            ),
            IndicatorKind::Dema { period } => (
                "trend",
                IndicatorPane::Source,
                vec![line(period.saturating_mul(2).saturating_sub(1))],
            ),
            IndicatorKind::Supertrend { period, .. } => {
                ("trend", IndicatorPane::Source, vec![line(period)])
            }
            IndicatorKind::Keltner {
                period, atr_period, ..
            } => {
                let band = line(period.max(atr_period));
                (
                    "volatility",
                    IndicatorPane::Source,
                    vec![band.clone(), line(period), band],
                )
            }
            IndicatorKind::Ichimoku {
                conversion,
                base,
                span,
                ..
            } => (
                "trend",
                IndicatorPane::Source,
                vec![
                    line(conversion.max(base)),
                    line(span),
                    line(conversion),
                    line(base),
                    line(1),
                ],
            ),
            IndicatorKind::Atr { period } => {
                ("volatility", IndicatorPane::Separate, vec![line(period)])
            }
            IndicatorKind::Obv => ("volume", IndicatorPane::Separate, vec![line(1)]),
            IndicatorKind::Cci { period } | IndicatorKind::WilliamsR { period } => {
                ("momentum", IndicatorPane::Separate, vec![line(period)])
            }
            IndicatorKind::Roc { period } => (
                "momentum",
                IndicatorPane::Separate,
                vec![line(period.saturating_add(1))],
            ),
            IndicatorKind::Mfi { period } => (
                "volume",
                IndicatorPane::Separate,
                vec![line(period.saturating_add(1))],
            ),
            IndicatorKind::Adx { period } => {
                let directional = line(period.saturating_add(1));
                (
                    "trend",
                    IndicatorPane::Separate,
                    vec![
                        line(period.saturating_mul(2)),
                        directional.clone(),
                        directional,
                    ],
                )
            }
            IndicatorKind::Rsi { period } => (
                "momentum",
                IndicatorPane::Separate,
                vec![line(period.saturating_add(1))],
            ),
            IndicatorKind::Stochastic {
                period,
                smooth,
                signal,
            } => {
                let warm = period.saturating_add(smooth.saturating_sub(1));
                (
                    "momentum",
                    IndicatorPane::Separate,
                    vec![
                        line(warm),
                        line(warm.saturating_add(signal.saturating_sub(1))),
                    ],
                )
            }
            IndicatorKind::Volume { period, .. } => (
                "volume",
                IndicatorPane::Separate,
                vec![
                    IndicatorPlot {
                        plot_type: "histogram".into(),
                        warm_up_bars: 1,
                    },
                    line(period),
                ],
            ),
            IndicatorKind::Custom { .. } => unreachable!("custom schema handled above"),
        };
        let output_count = plots.len();
        IndicatorSchema {
            catalog: Some(IndicatorCatalog {
                version: 1,
                category: category.into(),
                allowed_sources: IndicatorInputSource::ALL.to_vec(),
                recommended_pane,
                requires_volume: kind.requires_volume(),
                levels: match kind {
                    IndicatorKind::Rsi { .. } => vec![RSI_REGION.lower, RSI_REGION.upper],
                    IndicatorKind::Macd { .. } | IndicatorKind::Roc { .. } => vec![0.0],
                    IndicatorKind::Stochastic { .. } | IndicatorKind::Mfi { .. } => {
                        vec![STOCHASTIC_REGION.lower, STOCHASTIC_REGION.upper]
                    }
                    IndicatorKind::Cci { .. } => vec![CCI_REGION.lower, CCI_REGION.upper],
                    IndicatorKind::WilliamsR { .. } => {
                        vec![WILLIAMS_R_REGION.lower, WILLIAMS_R_REGION.upper]
                    }
                    _ => vec![],
                },
                plots,
            }),
            revision: INDICATOR_SCHEMA_REVISION,
            kind: indicator_kind_name(kind).into(),
            parameters,
            outputs: (0..output_count)
                .map(|index| IndicatorOutputDescriptor {
                    name: indicator_output_name(kind, index).into(),
                    index,
                    supports_style: true,
                })
                .collect(),
        }
    }

    /// Move output series into a fresh oscillator pane below everything (the public reference
    /// separate-pane default, reduced stretch).
    /// Callers refuse a new study when no pane fits. A study that is being brought back then
    /// joins the overlay scale of the bottom financial pane that stays when the study leaves it,
    /// which leaves that pane's own scales alone and never takes over an empty pane the user
    /// made. The source's pane always qualifies. Returns whether the outputs got a pane of their
    /// own.
    pub(crate) fn place_outputs_in_oscillator_pane(&mut self, ids: &[SeriesId]) -> bool {
        let restored = self.study_restore_pane_cursor.and_then(|index| {
            self.study_restore_pane_cursor = Some(index + 1);
            (index > 0 && index < self.panes.len()).then_some(index)
        });
        let created = match restored {
            Some(_) => None,
            None => self.add_pane(false),
        };
        let own = restored.or(created);
        let Some(pane) = own.or_else(|| {
            (0..self.panes.len())
                .rev()
                .find(|&index| self.pane_outlives_outputs(index, ids))
        }) else {
            return false;
        };
        let stretch = created.map(|_| self.separate_pane_stretch());
        if let (Some(stretch), Some(p)) = (stretch, self.panes.get_mut(pane)) {
            p.stretch_factor = stretch;
        }
        for &id in ids {
            self.set_series_pane(id, pane, stretch);
            if own.is_none() {
                self.set_series_price_scale(id, PriceScaleTarget::Overlay);
            }
        }
        own.is_some()
    }

    /// Whether a financial pane keeps existing once `ids` leave it again: it is preserved, holds
    /// named scales, or holds another live series. Mirrors `cleanup_if_pane_is_empty`.
    fn pane_outlives_outputs(&self, index: usize, ids: &[SeriesId]) -> bool {
        self.pane_uses_financial_time(index)
            && (self.panes[index].preserve_empty
                || !self.panes[index].named_scales.is_empty()
                || self.series.iter().any(|series| {
                    !series.removed && series.pane_index == index && !ids.contains(&series.id)
                }))
    }

    /// Drop every indicator binding that reads from or writes to `id`, returning the output series
    /// ids those bindings owned so the caller can tombstone them alongside `id`. Used by
    /// `remove_series`: removing a source drops its derived indicators; removing an indicator's own
    /// output series drops the whole binding (and its sibling outputs).
    pub(crate) fn drop_indicators_touching(&mut self, id: SeriesId) -> Vec<SeriesId> {
        let mut dropped_outputs = Vec::new();
        self.indicators.retain(|binding| {
            let touches_removed = binding.source == id
                || binding.volume_source == Some(id)
                || binding.outputs.contains(&id)
                || dropped_outputs.contains(&binding.source)
                || binding
                    .volume_source
                    .is_some_and(|source| dropped_outputs.contains(&source));
            if touches_removed {
                dropped_outputs.extend(binding.outputs.iter().copied());
                false
            } else {
                true
            }
        });
        dropped_outputs
    }

    fn add_indicator(
        &mut self,
        source: SeriesId,
        source_input: IndicatorInputSource,
        kind: IndicatorKind,
        volume_source: Option<SeriesId>,
        mtf_config: Option<MtfConfig>,
    ) -> Vec<SeriesId> {
        let mtf_interval_seconds = mtf_config.as_ref().and_then(MtfConfig::interval_seconds);
        if self.series_entry(source).is_none()
            || match &kind {
                // The volume series may also be the source: its columns then follow traded
                // volume even where a presentation leaves the price rows as whitespace.
                kind if kind.requires_volume() => volume_source.is_none_or(|id| {
                    self.series_entry(id)
                        .is_none_or(|series| !series.kind.stores_scalar_values())
                }),
                _ => volume_source.is_some(),
            }
            || !kind.valid_native_parameters()
        {
            return Vec::new();
        }
        let runtime = incremental_state(&kind);
        let output_count = runtime.output_count();
        // Volume columns and their average are quantities, formatted like the volume they read.
        let format_source = match kind {
            IndicatorKind::Volume { .. } | IndicatorKind::Obv => volume_source.unwrap_or(source),
            _ => source,
        };
        let output_price_format = self
            .series_entry(format_source)
            .map(|series| study_price_format(&kind, series.price_format.clone_declarative()));
        let ma_cycle_index = if is_moving_average_kind(&kind) {
            self.indicators
                .iter()
                .filter(|binding| binding.source == source && is_moving_average_kind(&binding.kind))
                .count()
        } else {
            0
        };
        let ids = (0..output_count)
            .map(|_| self.add_series(SeriesKind::Line))
            .collect::<Vec<_>>();
        // Indicator chrome defaults: no candle-close countdown (theirs is a line value, not a
        // bar close), the auto-generated name chip shows (platforms override the name through
        // the series `title` option — custom-script indicators will set their own), and each
        // output gets its semantic default palette and stroke width — every visual default remains overridable through ordinary series options.
        for (output_index, &id) in ids.iter().enumerate() {
            if let Some(s) = self.series.iter_mut().find(|s| s.id == id) {
                s.countdown_visible = false;
                s.title_visible = self.indicator_chrome.name_labels_visible;
                s.last_value_visible = self.indicator_chrome.value_labels_visible;
                s.price_line_visible = self.indicator_chrome.price_lines_visible;
                s.title = indicator_series_title(
                    &kind,
                    output_index,
                    self.language,
                    mtf_config.as_ref(),
                    mtf_interval_seconds,
                );
                if mtf_config.is_some() {
                    s.line_type = LineType::WithSteps;
                }
                if matches!(kind, IndicatorKind::Supertrend { .. }) {
                    s.line_break_mode = crate::LineBreakMode::OnSegmentBreak;
                }
                s.line_width = Some(indicator_default_line_width(&kind, output_index));
                s.default_line_color = indicator_default_color(&kind, output_index, ma_cycle_index);
                // The last-price pulse marks the traded series, never a derived study line.
                s.last_price_animation = false;
                if let Some(format) = output_price_format.as_ref() {
                    s.price_format = format.clone_declarative();
                }
            }
            self.adopt_scale_price_format(id);
        }
        self.apply_output_displacement(&kind, &ids);
        self.indicators.push(IndicatorBinding {
            source,
            source_input,
            runtime: BindingRuntime::BuiltIn(Box::new(runtime)),
            kind,
            outputs: ids.clone(),
            volume_source,
            mtf_interval_seconds,
            mtf_config,
            mtf_bars: Vec::new(),
            source_generation: 0,
            volume_generation: None,
            inputs: BindingInputs::default(),
            trend_up: Vec::new(),
        });
        self.rebuild_indicator(self.indicators.len() - 1, 0, true);
        ids
    }

    /// Draw Ichimoku's spans ahead of the bars that produced them and its lagging line behind.
    fn apply_output_displacement(&mut self, kind: &IndicatorKind, outputs: &[SeriesId]) {
        let IndicatorKind::Ichimoku { displacement, .. } = *kind else {
            return;
        };
        let offset = displacement as i32;
        for (&id, offset) in outputs.iter().zip([offset, offset, 0, 0, -offset]) {
            self.set_series_bar_offset(id, offset);
        }
    }

    /// The span A and span B series of the Ichimoku study whose span A output is `id`.
    pub(crate) fn ichimoku_cloud(&self, id: SeriesId) -> Option<[SeriesId; 2]> {
        let binding = self.indicators.iter().find(|binding| {
            matches!(binding.kind, IndicatorKind::Ichimoku { .. })
                && binding.outputs.first() == Some(&id)
        })?;
        Some([id, *binding.outputs.get(1)?])
    }

    pub(crate) fn recompute_indicators_for(&mut self, dependency: SeriesId) {
        self.propagate_series_changes(&[(
            dependency,
            IndicatorChange {
                from: 0,
                previous_generation: 0,
                full_replace: true,
            },
        )]);
    }

    pub(crate) fn recompute_all_indicators(&mut self) {
        self.indicator_changes.clear();
        for binding in &self.indicators {
            for dependency in [Some(binding.source), binding.volume_source]
                .into_iter()
                .flatten()
            {
                if !self
                    .indicator_changes
                    .iter()
                    .any(|(existing, _)| *existing == dependency)
                {
                    self.indicator_changes.push((
                        dependency,
                        IndicatorChange {
                            from: 0,
                            previous_generation: 0,
                            full_replace: true,
                        },
                    ));
                }
            }
        }
        self.propagate_indicator_changes();
        self.sync_time_points();
    }

    pub(crate) fn update_indicators_after_change(
        &mut self,
        dependency: SeriesId,
        change: IndicatorChange,
    ) {
        self.propagate_series_changes(&[(dependency, change)]);
    }

    /// Coherently invalidate and recompute every dependent calculation (Heikin Ashi, TPO,
    /// profile drawings, visible-range and periodic volume profiles, built-in/MTF/custom
    /// studies, and deduplicated resampled series) across one or more mutated source series.
    pub(crate) fn propagate_series_changes(&mut self, changes: &[(SeriesId, IndicatorChange)]) {
        self.propagate_series_changes_no_resample(changes);
        let sources: Vec<SeriesId> = changes.iter().map(|&(id, _)| id).collect();
        self.refresh_resampled_dependents_for(&sources);
    }

    /// Same as [`Self::propagate_series_changes`] without triggering resampled-target refreshes
    /// (used by [`Self::refresh_resampled_target`] itself to avoid recursion).
    pub(crate) fn propagate_series_changes_no_resample(
        &mut self,
        changes: &[(SeriesId, IndicatorChange)],
    ) {
        if changes.is_empty() {
            return;
        }
        for &(dependency, change) in changes {
            if let (Some(series), Some(generation)) = (
                self.series_entry(dependency),
                self.data.series_generation(dependency),
            ) {
                let from = if change.full_replace { 0 } else { change.from };
                series.heikin_ashi_cache.borrow_mut().note_change(
                    change.previous_generation,
                    generation,
                    from,
                );
                if let Some(tpo) = series.tpo.as_ref() {
                    tpo.cache.borrow_mut().note_change(
                        change.previous_generation,
                        generation,
                        from,
                    );
                }
            }
            self.invalidate_profile_drawings_using_series(dependency);
        }
        self.indicator_changes.clear();
        self.indicator_changes.extend_from_slice(changes);
        self.propagate_indicator_changes();
        self.sync_time_points();
    }

    pub(crate) fn propagate_indicator_changes(&mut self) {
        // Bindings are topological by construction: an indicator output must exist before it can
        // be selected as a later indicator's source. One forward pass therefore updates direct
        // dependencies and every downstream chain without repeatedly scanning the whole graph.
        for index in 0..self.indicators.len() {
            let update = {
                let binding = &self.indicators[index];
                self.indicator_changes
                    .iter()
                    .filter_map(|&(dependency, change)| {
                        let (tracked, from) = if binding.source == dependency {
                            (binding.source_generation, change.from)
                        } else if binding.volume_source == Some(dependency) {
                            (
                                binding.volume_generation.unwrap_or(0),
                                self.volume_change_source_row(
                                    binding.source,
                                    dependency,
                                    change.from,
                                ),
                            )
                        } else {
                            return None;
                        };
                        let stale = tracked != change.previous_generation;
                        Some((if stale { 0 } else { from }, change.full_replace || stale))
                    })
                    .reduce(|left, right| (left.0.min(right.0), left.1 || right.1))
            };
            if let Some((from, full_replace)) = update {
                let changes = self.rebuild_indicator(index, from, full_replace);
                self.indicator_changes.extend(changes.into_iter().flatten());
            }
        }
    }

    /// First source row whose aligned volume may differ after the volume series changed from its
    /// own row `volume_from`. Volume rows keep their own timeline, so the row numbers differ when
    /// the two series do not share every timestamp.
    fn volume_change_source_row(
        &self,
        source: SeriesId,
        volume: SeriesId,
        volume_from: usize,
    ) -> usize {
        let (Some((source_times, _)), Some((volume_times, _))) =
            (self.data.series_data(source), self.data.series_data(volume))
        else {
            return 0;
        };
        volume_times[..volume_from.min(volume_times.len())]
            .last()
            .map_or(0, |&unchanged| {
                source_times.partition_point(|&time| time <= unchanged)
            })
    }

    fn rebuild_mtf_indicator(
        &mut self,
        index: usize,
        config: &MtfConfig,
        outputs: [Option<SeriesId>; charts_indicators::MAX_OUTPUTS],
    ) -> [Option<(SeriesId, IndicatorChange)>; charts_indicators::MAX_OUTPUTS] {
        let mut changes = [None; charts_indicators::MAX_OUTPUTS];
        let source = self.indicators[index].source;
        let source_input = self.indicators[index].source_input;
        let volume_source = self.indicators[index].volume_source;
        let kind = self.indicators[index].kind.clone();
        let source_generation = self.data.series_generation(source).unwrap_or(0);
        let volume_generation = volume_source.and_then(|id| self.data.series_generation(id));
        let replay_cutoff = self.data.time_cutoff();
        let Some((ltf_times, ltf_values)) = self.data.series_data(source) else {
            return changes;
        };
        let ltf_len = ltf_times.len();
        let missing_volume = 0.0;
        let volume_full = volume_source.and_then(|id| self.data.series_data(id));
        let volume_data = volume_full.map(|(t, v)| (t, v[3]));
        let effective_clock = replay_cutoff.or_else(|| ltf_times.last().copied());

        // 1. Aggregate LTF rows into HTF buckets using either UTC fixed intervals or host
        //    calendar boundaries.
        let (htf_bars, row_to_bucket) = match &config.schedule {
            MtfSchedule::UtcInterval { interval_seconds } => {
                let interval = i64::from((*interval_seconds).max(1));
                let mut bars: Vec<crate::ResampledBar> = Vec::new();
                let mut mapping: Vec<Option<usize>> = vec![None; ltf_len];
                let mut vol_row = 0usize;
                for row in 0..ltf_len {
                    let t = ltf_times[row];
                    let (o, h, l, c) = (
                        ltf_values[0][row],
                        ltf_values[1][row],
                        ltf_values[2][row],
                        ltf_values[3][row],
                    );
                    if !o.is_finite() || !h.is_finite() || !l.is_finite() || !c.is_finite() {
                        continue;
                    }
                    let bar_vol = if let Some((vt, vv)) = volume_data {
                        while vol_row < vt.len() && vt[vol_row] < t {
                            vol_row += 1;
                        }
                        if vt.get(vol_row) == Some(&t) {
                            vv.get(vol_row)
                                .copied()
                                .filter(|v| v.is_finite())
                                .unwrap_or(missing_volume)
                                .max(0.0)
                        } else {
                            missing_volume
                        }
                    } else {
                        missing_volume
                    };
                    let bucket_start = t.div_euclid(interval) * interval;
                    let bucket_end = bucket_start.saturating_add(interval);
                    if bars
                        .last()
                        .is_some_and(|bar| bar.start_time == bucket_start)
                    {
                        let idx = bars.len() - 1;
                        let bar = &mut bars[idx];
                        bar.high = bar.high.max(h);
                        bar.low = bar.low.min(l);
                        bar.close = c;
                        bar.volume += bar_vol;
                        bar.source_rows = bar.source_rows.saturating_add(1);
                        mapping[row] = Some(idx);
                    } else {
                        let idx = bars.len();
                        bars.push(crate::ResampledBar {
                            timestamp: bucket_start,
                            start_time: bucket_start,
                            end_time: bucket_end,
                            session_id: 0,
                            trading_date: None,
                            segment: crate::SessionSegment::Regular,
                            open: o,
                            high: h,
                            low: l,
                            close: c,
                            volume: bar_vol,
                            source_rows: 1,
                            is_gap: false,
                            is_partial: effective_clock.is_none_or(|clock| bucket_end > clock),
                        });
                        mapping[row] = Some(idx);
                    }
                }
                (bars, mapping)
            }
            MtfSchedule::Calendar {
                period,
                interval_seconds,
                boundaries,
                session_filter,
                gap_policy,
            } => {
                let resample_options = crate::ResampleOptions {
                    period: *period,
                    interval_seconds: *interval_seconds,
                    boundaries: boundaries.clone(),
                    session_filter: *session_filter,
                    gap_policy: *gap_policy,
                    partial_bar_policy: crate::PartialBarPolicy::Include,
                };
                crate::resampling::resample_rows_with_mapping(
                    ltf_times,
                    ltf_values,
                    volume_full,
                    &resample_options,
                    replay_cutoff,
                )
            }
        };

        let select_price = |o: f64, h: f64, l: f64, c: f64| match derived_price(source_input) {
            Some(f) => f([o, h, l, c]),
            None => match source_input {
                IndicatorInputSource::Open => o,
                IndicatorInputSource::High => h,
                IndicatorInputSource::Low => l,
                _ => c,
            },
        };
        // Plotted outputs plus Supertrend's direction column, which projects the same way.
        let column_count = incremental_state(&kind).column_count();

        // 2. Compute and project HTF indicator columns according to `partial_bar_policy`.
        let mut projected_cols: Vec<Vec<f64>> = vec![vec![f64::NAN; ltf_len]; column_count];
        match config.partial_bar_policy {
            crate::PartialBarPolicy::ConfirmedOnly => {
                let htf_len = htf_bars.len();
                let htf_times: Vec<i64> = htf_bars.iter().map(|b| b.start_time).collect();
                let htf_open: Vec<f64> = htf_bars.iter().map(|b| b.open).collect();
                let htf_high: Vec<f64> = htf_bars.iter().map(|b| b.high).collect();
                let htf_low: Vec<f64> = htf_bars.iter().map(|b| b.low).collect();
                let htf_selected: Vec<f64> = htf_bars
                    .iter()
                    .map(|b| select_price(b.open, b.high, b.low, b.close))
                    .collect();
                let htf_vol: Vec<f64> = htf_bars.iter().map(|b| b.volume.max(0.0)).collect();
                let htf_input = charts_indicators::IndicatorInput {
                    times: &htf_times,
                    open: &htf_open,
                    high: &htf_high,
                    low: &htf_low,
                    close: &htf_selected,
                    volume: if volume_source.is_some() {
                        &htf_vol
                    } else {
                        &[]
                    },
                };
                let mut htf_cols: Vec<Vec<f64>> = vec![vec![f64::NAN; htf_len]; column_count];
                {
                    let mut state = incremental_state(&kind);
                    state.rebuild_from(htf_input, 0);
                    for (slot, col) in htf_cols.iter_mut().enumerate() {
                        let start = state.output_from(slot);
                        for (offset, &value) in state.output(slot).iter().enumerate() {
                            if let Some(dst) = col.get_mut(start + offset) {
                                *dst = value;
                            }
                        }
                    }
                }
                let mut htf_cursor = 0usize;
                for (row, &t) in ltf_times.iter().enumerate() {
                    while htf_cursor < htf_bars.len() && htf_bars[htf_cursor].end_time <= t {
                        htf_cursor += 1;
                    }
                    if let Some(completed) = htf_cursor.checked_sub(1) {
                        for slot in 0..column_count {
                            projected_cols[slot][row] =
                                htf_cols[slot].get(completed).copied().unwrap_or(f64::NAN);
                        }
                    }
                }
            }
            crate::PartialBarPolicy::Include => {
                let mut state = incremental_state(&kind);
                let cap = htf_bars.len();
                let mut dev_times = Vec::with_capacity(cap);
                let mut dev_open = Vec::with_capacity(cap);
                let mut dev_high = Vec::with_capacity(cap);
                let mut dev_low = Vec::with_capacity(cap);
                let mut dev_selected = Vec::with_capacity(cap);
                let mut dev_vol = Vec::with_capacity(cap);
                let mut closed_count = 0usize;
                let mut last_closed_outputs = [f64::NAN; charts_indicators::MAX_OUTPUTS];
                let mut active_bucket: Option<usize> = None;
                let mut dev_o = f64::NAN;
                let mut dev_h = f64::NEG_INFINITY;
                let mut dev_l = f64::INFINITY;
                let mut dev_c = f64::NAN;
                let mut dev_v = 0.0;
                let mut dev_finite = 0u32;
                let mut vol_row = 0usize;
                let has_volume = volume_source.is_some();

                let eval_slot = |state: &mut charts_indicators::IncrementalState,
                                 times: &mut Vec<i64>,
                                 open: &mut Vec<f64>,
                                 high: &mut Vec<f64>,
                                 low: &mut Vec<f64>,
                                 selected: &mut Vec<f64>,
                                 vol: &mut Vec<f64>,
                                 slot: usize,
                                 bar_t: i64,
                                 o: f64,
                                 h: f64,
                                 l: f64,
                                 sel: f64,
                                 v: f64|
                 -> [f64; charts_indicators::MAX_OUTPUTS] {
                    if slot < times.len() {
                        times[slot] = bar_t;
                        open[slot] = o;
                        high[slot] = h;
                        low[slot] = l;
                        selected[slot] = sel;
                        vol[slot] = v;
                    } else {
                        times.push(bar_t);
                        open.push(o);
                        high.push(h);
                        low.push(l);
                        selected.push(sel);
                        vol.push(v);
                    }
                    let input = charts_indicators::IndicatorInput {
                        times: &times[..=slot],
                        open: &open[..=slot],
                        high: &high[..=slot],
                        low: &low[..=slot],
                        close: &selected[..=slot],
                        volume: if has_volume { &vol[..=slot] } else { &[] },
                    };
                    state.rebuild_from(input, slot);
                    let mut out = [f64::NAN; charts_indicators::MAX_OUTPUTS];
                    for (s, item) in out.iter_mut().enumerate().take(column_count) {
                        let start = state.output_from(s);
                        if slot >= start
                            && let Some(&val) = state.output(s).get(slot - start)
                        {
                            *item = val;
                        }
                    }
                    out
                };

                for row in 0..ltf_len {
                    let t = ltf_times[row];
                    while closed_count < htf_bars.len() && htf_bars[closed_count].end_time <= t {
                        let b = &htf_bars[closed_count];
                        let sel = select_price(b.open, b.high, b.low, b.close);
                        last_closed_outputs = eval_slot(
                            &mut state,
                            &mut dev_times,
                            &mut dev_open,
                            &mut dev_high,
                            &mut dev_low,
                            &mut dev_selected,
                            &mut dev_vol,
                            closed_count,
                            b.start_time,
                            b.open,
                            b.high,
                            b.low,
                            sel,
                            b.volume.max(0.0),
                        );
                        if active_bucket == Some(closed_count) {
                            active_bucket = None;
                        }
                        closed_count += 1;
                    }
                    if let Some(bucket_idx) = row_to_bucket[row]
                        && bucket_idx == closed_count
                    {
                        if active_bucket != Some(bucket_idx) {
                            active_bucket = Some(bucket_idx);
                            dev_o = f64::NAN;
                            dev_h = f64::NEG_INFINITY;
                            dev_l = f64::INFINITY;
                            dev_c = f64::NAN;
                            dev_v = 0.0;
                            dev_finite = 0;
                        }
                        let (o, h, l, c) = (
                            ltf_values[0][row],
                            ltf_values[1][row],
                            ltf_values[2][row],
                            ltf_values[3][row],
                        );
                        let bar_vol = if let Some((vt, vv)) = volume_data {
                            while vol_row < vt.len() && vt[vol_row] < t {
                                vol_row += 1;
                            }
                            if vt.get(vol_row) == Some(&t) {
                                vv.get(vol_row)
                                    .copied()
                                    .filter(|v| v.is_finite())
                                    .unwrap_or(missing_volume)
                                    .max(0.0)
                            } else {
                                missing_volume
                            }
                        } else {
                            missing_volume
                        };
                        if o.is_finite() && h.is_finite() && l.is_finite() && c.is_finite() {
                            if dev_finite == 0 {
                                dev_o = o;
                            }
                            dev_h = dev_h.max(h);
                            dev_l = dev_l.min(l);
                            dev_c = c;
                            dev_v += bar_vol;
                            dev_finite = dev_finite.saturating_add(1);
                        }
                        let vals = if dev_finite > 0 {
                            let sel = select_price(dev_o, dev_h, dev_l, dev_c);
                            eval_slot(
                                &mut state,
                                &mut dev_times,
                                &mut dev_open,
                                &mut dev_high,
                                &mut dev_low,
                                &mut dev_selected,
                                &mut dev_vol,
                                closed_count,
                                htf_bars[bucket_idx].start_time,
                                dev_o,
                                dev_h,
                                dev_l,
                                sel,
                                dev_v,
                            )
                        } else if htf_bars[bucket_idx].is_gap
                            && htf_bars[bucket_idx].close.is_finite()
                        {
                            let b = &htf_bars[bucket_idx];
                            let sel = select_price(b.open, b.high, b.low, b.close);
                            eval_slot(
                                &mut state,
                                &mut dev_times,
                                &mut dev_open,
                                &mut dev_high,
                                &mut dev_low,
                                &mut dev_selected,
                                &mut dev_vol,
                                closed_count,
                                b.start_time,
                                b.open,
                                b.high,
                                b.low,
                                sel,
                                0.0,
                            )
                        } else {
                            [f64::NAN; charts_indicators::MAX_OUTPUTS]
                        };
                        for slot in 0..column_count {
                            projected_cols[slot][row] = vals[slot];
                        }
                    } else {
                        for slot in 0..column_count {
                            projected_cols[slot][row] = last_closed_outputs[slot];
                        }
                    }
                }
            }
        }

        let exposed_bars = match config.partial_bar_policy {
            crate::PartialBarPolicy::ConfirmedOnly => {
                htf_bars.into_iter().filter(|bar| !bar.is_partial).collect()
            }
            crate::PartialBarPolicy::Include => htf_bars,
        };
        {
            let binding = &mut self.indicators[index];
            binding.source_generation = source_generation;
            binding.volume_generation = volume_generation;
            binding.mtf_bars = exposed_bars;
        }

        for (output_index, output) in outputs.iter().flatten().copied().enumerate() {
            let previous_generation = self.data.series_generation(output).unwrap_or(0);
            let mut projected = std::mem::take(&mut projected_cols[output_index]);
            let first = projected
                .iter()
                .position(|value| !value.is_nan())
                .unwrap_or(projected.len());
            projected.drain(..first);
            self.data
                .set_single_data_aligned(output, source, first, projected);
            if matches!(kind, IndicatorKind::Supertrend { .. }) {
                let directions = projected_cols[1].iter().skip(first);
                self.indicators[index].trend_up =
                    directions.map(|&direction| direction > 0.0).collect();
            }
            if self.data.series_generation(output).unwrap_or(0) != previous_generation {
                changes[output_index] = Some((
                    output,
                    IndicatorChange {
                        from: 0,
                        previous_generation,
                        full_replace: true,
                    },
                ));
            }
        }
        changes
    }

    /// Replace directions from output row `from` with the direction column, skipping the rows the
    /// line dropped. A no-op for studies without one.
    fn store_trend_directions(&mut self, index: usize, from: usize, skip: usize) {
        let binding = &mut self.indicators[index];
        if !matches!(binding.kind, IndicatorKind::Supertrend { .. }) {
            return;
        }
        let column = binding.runtime.built_in().output(1);
        binding.trend_up.truncate(from);
        binding
            .trend_up
            .extend(column.iter().skip(skip).map(|&direction| direction > 0.0));
    }

    pub(crate) fn rebuild_indicator(
        &mut self,
        index: usize,
        from: usize,
        full_replace: bool,
    ) -> [Option<(SeriesId, IndicatorChange)>; charts_indicators::MAX_OUTPUTS] {
        let mut changes = [None; charts_indicators::MAX_OUTPUTS];
        let outputs: [Option<SeriesId>; charts_indicators::MAX_OUTPUTS] =
            std::array::from_fn(|slot| self.indicators[index].outputs.get(slot).copied());
        for &output in outputs.iter().flatten() {
            self.invalidate_frame_series(output);
        }

        let source = self.indicators[index].source;
        let source_input = self.indicators[index].source_input;
        let volume_source = self.indicators[index].volume_source;
        let source_generation = self.data.series_generation(source).unwrap_or(0);
        if let Some(config) = self.indicators[index].mtf_config.clone() {
            return self.rebuild_mtf_indicator(index, &config, outputs);
        }
        if matches!(self.indicators[index].runtime, BindingRuntime::Custom(_)) {
            return self.rebuild_custom_indicator(index, from, full_replace, outputs);
        }
        let leading_source = {
            let Some((times, values)) = self.data.series_data(source) else {
                return changes;
            };
            let binding = &mut self.indicators[index];
            // Missing volume counts as no volume.
            let missing_volume = 0.0;
            binding.inputs.refresh(
                if full_replace { 0 } else { from },
                source_input,
                times,
                values,
                volume_source
                    .and_then(|id| self.data.series_data(id))
                    .map(|(volume_times, volume)| (volume_times, volume[3])),
                missing_volume,
            );
            let selected_close = binding.inputs.close(source_input, values);
            let volume = binding.inputs.volume();
            // A leading source gap is not a sample, nor may it contribute a phantom
            // previous bar to formulas with a prior-close reference.
            let first_source = binding.inputs.leading().unwrap_or(times.len());
            let reset = full_replace || from <= first_source;
            if reset {
                binding.runtime =
                    BindingRuntime::BuiltIn(Box::new(incremental_state(&binding.kind)));
            }
            binding.runtime.built_in().rebuild_from(
                charts_indicators::IndicatorInput {
                    times: &times[first_source..],
                    open: &values[0][first_source..],
                    high: &values[1][first_source..],
                    low: &values[2][first_source..],
                    close: &selected_close[first_source..],
                    volume: volume.get(first_source..).unwrap_or(&[]),
                },
                if reset { 0 } else { from - first_source },
            );
            first_source
        };
        self.indicators[index].source_generation = source_generation;
        self.indicators[index].volume_generation =
            volume_source.and_then(|id| self.data.series_generation(id));

        for (output_index, output) in outputs.iter().flatten().copied().enumerate() {
            let previous_generation = self.data.series_generation(output).unwrap_or(0);
            let source_from = leading_source
                + self.indicators[index]
                    .runtime
                    .built_in()
                    .output_from(output_index);
            let existing_start = self
                .data
                .series_data(output)
                .and_then(|(output_times, _)| output_times.first().copied())
                .and_then(|first| {
                    self.data
                        .series_data(source)
                        .and_then(|(times, _)| times.binary_search(&first).ok())
                })
                .unwrap_or_else(|| {
                    self.data
                        .series_data(source)
                        .map_or(0, |(times, _)| times.len())
                });
            let output_replace =
                full_replace || from <= existing_start || source_from <= existing_start;
            let output_from = if output_replace {
                let mut values = self.indicators[index]
                    .runtime
                    .built_in()
                    .take_output(output_index);
                let first = values
                    .iter()
                    .position(|value| !value.is_nan())
                    .unwrap_or(values.len());
                values.drain(..first);
                self.data
                    .set_single_data_aligned(output, source, source_from + first, values);
                self.store_trend_directions(index, 0, first);
                0
            } else {
                let values = self.indicators[index]
                    .runtime
                    .built_in()
                    .output(output_index);
                let output_from = self
                    .data
                    .update_single_aligned(output, source, source_from, values)
                    .expect("indicator output remains aligned to its source");
                self.store_trend_directions(index, output_from, 0);
                output_from
            };
            if self.data.series_generation(output).unwrap_or(0) != previous_generation {
                changes[output_index] = Some((
                    output,
                    IndicatorChange {
                        from: output_from,
                        previous_generation,
                        full_replace: output_replace,
                    },
                ));
            }
        }

        self.indicators[index]
            .runtime
            .built_in()
            .release_transfer_capacity();
        changes
    }
}

fn momentum_histogram_colors(values: &[f64], market: crate::frame::MarketColors) -> Vec<u32> {
    let mut colors = Vec::with_capacity(values.len());
    let mut previous = None;
    for &value in values {
        if value.is_finite() {
            colors.push(momentum_histogram_color(value, previous, market));
            previous = Some(value);
        } else {
            colors.push(charts_core::model::data_layer::POINT_COLOR_ABSENT);
            previous = None;
        }
    }
    colors
}

fn indicator_kind_name(kind: &IndicatorKind) -> &'static str {
    match kind {
        IndicatorKind::Sma { .. } => "sma",
        IndicatorKind::Ema { .. } => "ema",
        IndicatorKind::Wma { .. } => "wma",
        IndicatorKind::Rma { .. } => "rma",
        IndicatorKind::Hma { .. } => "hma",
        IndicatorKind::Dema { .. } => "dema",
        IndicatorKind::Tema { .. } => "tema",
        IndicatorKind::Vwma { .. } => "vwma",
        IndicatorKind::Supertrend { .. } => "supertrend",
        IndicatorKind::Ichimoku { .. } => "ichimoku",
        IndicatorKind::Obv => "obv",
        IndicatorKind::Mfi { .. } => "mfi",
        IndicatorKind::Cci { .. } => "cci",
        IndicatorKind::WilliamsR { .. } => "williams_r",
        IndicatorKind::Roc { .. } => "roc",
        IndicatorKind::Donchian { .. } => "donchian",
        IndicatorKind::Keltner { .. } => "keltner",
        IndicatorKind::Adx { .. } => "adx",
        IndicatorKind::Atr { .. } => "atr",
        IndicatorKind::Rsi { .. } => "rsi",
        IndicatorKind::Bollinger { .. } => "bollinger",
        IndicatorKind::SessionVwap { .. } => "session_vwap",
        IndicatorKind::Stochastic { .. } => "stochastic",
        IndicatorKind::Macd { .. } => "macd",
        IndicatorKind::Volume { .. } => "volume",
        IndicatorKind::Custom { .. } => "custom",
    }
}

pub(crate) fn incremental_state(kind: &IndicatorKind) -> charts_indicators::IncrementalState {
    match *kind {
        IndicatorKind::Bollinger { period, deviation } => {
            charts_indicators::IncrementalState::bollinger(period, deviation)
        }
        IndicatorKind::SessionVwap {
            deviation,
            ref sessions,
            session_filter,
        } => charts_indicators::IncrementalState::session_vwap(
            deviation,
            session_windows(sessions, session_filter),
        ),
        IndicatorKind::Sma { period } => charts_indicators::IncrementalState::sma(period),
        IndicatorKind::Ema { period } => charts_indicators::IncrementalState::ema(period),
        IndicatorKind::Wma { period } => charts_indicators::IncrementalState::wma(period),
        IndicatorKind::Rma { period } => charts_indicators::IncrementalState::rma(period),
        IndicatorKind::Hma { period } => charts_indicators::IncrementalState::hma(period),
        IndicatorKind::Dema { period } => charts_indicators::IncrementalState::dema(period),
        IndicatorKind::Tema { period } => charts_indicators::IncrementalState::tema(period),
        IndicatorKind::Vwma { period } => charts_indicators::IncrementalState::vwma(period),
        IndicatorKind::Supertrend { period, multiplier } => {
            charts_indicators::IncrementalState::supertrend(period, multiplier)
        }
        IndicatorKind::Ichimoku {
            conversion,
            base,
            span,
            ..
        } => charts_indicators::IncrementalState::ichimoku([conversion, base, span]),
        IndicatorKind::Obv => charts_indicators::IncrementalState::obv(),
        IndicatorKind::Mfi { period } => charts_indicators::IncrementalState::mfi(period),
        IndicatorKind::Cci { period } => charts_indicators::IncrementalState::cci(period),
        IndicatorKind::WilliamsR { period } => {
            charts_indicators::IncrementalState::williams_r(period)
        }
        IndicatorKind::Roc { period } => charts_indicators::IncrementalState::roc(period),
        IndicatorKind::Donchian { period } => charts_indicators::IncrementalState::donchian(period),
        IndicatorKind::Keltner {
            period,
            atr_period,
            multiplier,
        } => charts_indicators::IncrementalState::keltner(period, atr_period, multiplier),
        IndicatorKind::Adx { period } => charts_indicators::IncrementalState::adx(period),
        IndicatorKind::Atr { period } => charts_indicators::IncrementalState::atr(period),
        IndicatorKind::Rsi { period } => charts_indicators::IncrementalState::rsi(period),
        IndicatorKind::Stochastic {
            period,
            smooth,
            signal,
        } => charts_indicators::IncrementalState::stochastic(period, smooth, signal),
        IndicatorKind::Macd { fast, slow, signal } => {
            charts_indicators::IncrementalState::macd(fast, slow, signal)
        }
        IndicatorKind::Volume {
            period,
            exponential,
        } => charts_indicators::IncrementalState::volume(period, exponential),
        IndicatorKind::Custom { .. } => unreachable!("custom runtime is dispatched separately"),
    }
}

/// Calendar windows for the formula. `None` means no calendar; a filter that excludes every
/// window yields an empty list, which produces no values.
pub(crate) fn session_windows(
    sessions: &[crate::ResampleBoundary],
    filter: crate::SessionFilter,
) -> Option<Vec<charts_indicators::SessionWindow>> {
    (!sessions.is_empty()).then(|| {
        sessions
            .iter()
            .filter(|boundary| filter.matches(boundary.segment))
            .map(|boundary| charts_indicators::SessionWindow {
                start: boundary.start_time,
                end: boundary.end_time,
                session: boundary.session_id,
            })
            .collect()
    })
}

/// Four-state momentum palette: strong when moving away from zero, weak when falling back toward
/// it (industry-standard). Packed `0xRRGGBBAA`.
pub(crate) fn momentum_histogram_color(
    value: f64,
    previous: Option<f64>,
    market: crate::frame::MarketColors,
) -> u32 {
    let rising = previous.is_none_or(|previous| value >= previous);
    let color = if value >= 0.0 {
        if rising {
            market.up.solid()
        } else {
            market.volume_up()
        }
    } else if rising {
        market.volume_down()
    } else {
        market.down.solid()
    };
    color.0
}

/// Compact human-readable timeframe badge for MTF indicator titles (e.g. `15m`, `1H`, `4H`, `1D`).
pub(crate) fn format_mtf_badge(interval_seconds: u32) -> String {
    if interval_seconds >= 604_800 && interval_seconds.is_multiple_of(604_800) {
        format!("{}W", interval_seconds / 604_800)
    } else if interval_seconds >= 86_400 && interval_seconds.is_multiple_of(86_400) {
        format!("{}D", interval_seconds / 86_400)
    } else if interval_seconds >= 3_600 && interval_seconds.is_multiple_of(3_600) {
        format!("{}H", interval_seconds / 3_600)
    } else if interval_seconds >= 60 && interval_seconds.is_multiple_of(60) {
        format!("{}m", interval_seconds / 60)
    } else {
        format!("{interval_seconds}s")
    }
}

pub(crate) fn format_mtf_config_badge(config: &MtfConfig) -> String {
    match &config.schedule {
        MtfSchedule::UtcInterval { interval_seconds } => format_mtf_badge(*interval_seconds),
        MtfSchedule::Calendar {
            period: crate::ResamplePeriod::Intraday,
            interval_seconds,
            ..
        } => format_mtf_badge(*interval_seconds),
        MtfSchedule::Calendar {
            period: crate::ResamplePeriod::Day,
            ..
        } => "1D".into(),
        MtfSchedule::Calendar {
            period: crate::ResamplePeriod::Week,
            ..
        } => "1W".into(),
        MtfSchedule::Calendar {
            period: crate::ResamplePeriod::Month,
            ..
        } => "1M".into(),
    }
}

/// The auto-generated indicator name behind the (hidden-by-default) name chip — what
/// the public reference shows in its indicator legend ("SMA 20", "MACD 12 26 9") — in the
/// chart's display language. Platforms can read it via the series options or override it with
/// their own `title`; a custom study keeps its host type id.
pub(crate) fn indicator_title(kind: &IndicatorKind, language: ChartLanguage) -> String {
    use crate::text::indicators as t;
    let period_only = |template: crate::text::Template, period: &usize| {
        template.format(language, &[("period", period)])
    };
    match kind {
        IndicatorKind::Bollinger { period, deviation } => format!("BB {period} {deviation}"),
        IndicatorKind::Sma { period } => period_only(t::SMA, period),
        IndicatorKind::Ema { period } => period_only(t::EMA, period),
        IndicatorKind::Wma { period } => format!("WMA {period}"),
        IndicatorKind::Rma { period } => format!("RMA {period}"),
        IndicatorKind::Hma { period } => format!("HMA {period}"),
        IndicatorKind::Dema { period } => format!("DEMA {period}"),
        IndicatorKind::Tema { period } => format!("TEMA {period}"),
        IndicatorKind::Vwma { period } => format!("VWMA {period}"),
        IndicatorKind::Supertrend { period, multiplier } => {
            format!("Supertrend {period} {multiplier}")
        }
        IndicatorKind::Ichimoku {
            conversion,
            base,
            span,
            displacement,
        } => format!("Ichimoku {conversion} {base} {span} {displacement}"),
        IndicatorKind::Obv => "OBV".into(),
        IndicatorKind::Mfi { period } => format!("MFI {period}"),
        IndicatorKind::Cci { period } => format!("CCI {period}"),
        IndicatorKind::WilliamsR { period } => format!("Williams %R {period}"),
        IndicatorKind::Roc { period } => format!("ROC {period}"),
        IndicatorKind::Donchian { period } => format!("DC {period}"),
        IndicatorKind::Keltner {
            period,
            atr_period,
            multiplier,
        } => format!("KC {period} {atr_period} {multiplier}"),
        IndicatorKind::Adx { period } => format!("ADX {period}"),
        IndicatorKind::Atr { period } => format!("ATR {period}"),
        IndicatorKind::Rsi { period } => format!("RSI {period}"),
        IndicatorKind::SessionVwap { .. } => "VWAP".into(),
        IndicatorKind::Stochastic {
            period,
            smooth,
            signal,
        } => format!("Stoch {period} {smooth} {signal}"),
        IndicatorKind::Macd { fast, slow, signal } => format!("MACD {fast} {slow} {signal}"),
        IndicatorKind::Volume { .. } => t::VOLUME.text(language).to_string(),
        IndicatorKind::Custom { type_id, .. } => type_id.clone(),
    }
}

pub(crate) fn indicator_series_title(
    kind: &IndicatorKind,
    slot: usize,
    language: ChartLanguage,
    config: Option<&MtfConfig>,
    interval: Option<u32>,
) -> String {
    let base = indicator_output_title(kind, slot, language);
    if let Some(config) = config {
        format!("{base} ({})", format_mtf_config_badge(config))
    } else if let Some(interval) = interval {
        format!("{base} ({})", format_mtf_badge(interval))
    } else {
        base
    }
}

/// The title an indicator output series receives at bind time, in the chart's display language.
pub(crate) fn indicator_output_title(
    kind: &IndicatorKind,
    output_index: usize,
    language: ChartLanguage,
) -> String {
    use crate::text::indicators as t;
    match kind {
        IndicatorKind::Volume {
            period,
            exponential,
        } if output_index == 1 => t::VOLUME_AVERAGE.format(
            language,
            &[
                ("average", &if *exponential { "EMA" } else { "SMA" }),
                ("period", period),
            ],
        ),
        IndicatorKind::SessionVwap { .. } if output_index == 0 => indicator_title(kind, language),
        IndicatorKind::Bollinger { .. }
        | IndicatorKind::Donchian { .. }
        | IndicatorKind::Keltner { .. }
        | IndicatorKind::SessionVwap { .. } => format!(
            "{} {}",
            indicator_title(kind, language),
            indicator_output_name(kind, output_index)
        ),
        IndicatorKind::Macd { .. }
        | IndicatorKind::Stochastic { .. }
        | IndicatorKind::Adx { .. }
        | IndicatorKind::Ichimoku { .. }
            if output_index > 0 =>
        {
            indicator_output_name(kind, output_index).into()
        }
        _ => indicator_title(kind, language),
    }
}

/// The localized display label of one output (`"Upper"`/`"Верхняя"`, `"Signal"`/`"Сигнал"`),
/// for legends and host chrome in the chart's display language. This is a presentation string:
/// the stable schema identifier stays [`IndicatorOutputDescriptor::name`], and English shows
/// that identifier itself. Acronym labels (`RSI`, `%K`, `R1`) are language-neutral and pass
/// through.
pub fn indicator_output_label(
    kind: &IndicatorKind,
    output_index: usize,
    language: ChartLanguage,
) -> String {
    use crate::text::indicators as t;
    let phrase = match (kind, output_index) {
        (IndicatorKind::Volume { .. }, 0) => t::OUTPUT_VOLUME,
        _ => return indicator_output_name(kind, output_index).to_string(),
    };
    phrase.text(language).to_string()
}

pub(crate) fn indicator_output_style(series: &SeriesEntry) -> IndicatorOutputStyle {
    IndicatorOutputStyle {
        visible: series.visible,
        line_color: series.line_color.clone(),
        line_width: series.line_width,
        line_style: series.line_style,
        point_markers: series.point_markers,
        up_color: series.up_color.clone(),
        down_color: series.down_color.clone(),
        area_top_color: series.area_top_color.clone(),
        area_bottom_color: series.area_bottom_color.clone(),
    }
}

/// Whether every width, line style, and color in a host style is acceptable, checked before any
/// series state changes.
pub(crate) fn output_style_is_valid(style: &IndicatorOutputStyle) -> bool {
    style
        .line_width
        .is_none_or(|width| width.is_finite() && width > 0.0)
        && style.line_style <= 4
        && style_color_is_valid(style.line_color.as_deref())
        && style_color_is_valid(style.up_color.as_deref())
        && style_color_is_valid(style.down_color.as_deref())
        && style_color_is_valid(style.area_top_color.as_deref())
        && style_color_is_valid(style.area_bottom_color.as_deref())
}

fn style_color_is_valid(value: Option<&str>) -> bool {
    value.is_none_or(|value| {
        value.len() <= 256 && charts_render::color::Color::parse_css(value).is_some()
    })
}

fn indicator_output_name(kind: &IndicatorKind, output_index: usize) -> &'static str {
    match kind {
        IndicatorKind::Sma { .. } => "SMA",
        IndicatorKind::Ema { .. } => "EMA",
        IndicatorKind::Wma { .. } => "WMA",
        IndicatorKind::Rma { .. } => "RMA",
        IndicatorKind::Hma { .. } => "HMA",
        IndicatorKind::Dema { .. } => "DEMA",
        IndicatorKind::Tema { .. } => "TEMA",
        IndicatorKind::Vwma { .. } => "VWMA",
        IndicatorKind::Supertrend { .. } => "Supertrend",
        IndicatorKind::Ichimoku { .. } => {
            ["Span A", "Span B", "Conversion", "Base", "Lagging"][output_index]
        }
        IndicatorKind::Obv => "OBV",
        IndicatorKind::Mfi { .. } => "MFI",
        IndicatorKind::Cci { .. } => "CCI",
        IndicatorKind::WilliamsR { .. } => "%R",
        IndicatorKind::Roc { .. } => "ROC",
        IndicatorKind::Adx { .. } => ["ADX", "+DI", "-DI"][output_index],
        IndicatorKind::Atr { .. } => "ATR",
        IndicatorKind::Rsi { .. } => "RSI",
        IndicatorKind::Bollinger { .. }
        | IndicatorKind::Donchian { .. }
        | IndicatorKind::Keltner { .. } => ["Upper", "Middle", "Lower"][output_index],
        IndicatorKind::Macd { .. } => ["MACD", "Signal", "Histogram"][output_index],
        IndicatorKind::SessionVwap { .. } => ["VWAP", "Upper", "Lower"][output_index],
        IndicatorKind::Stochastic { .. } => ["%K", "%D"][output_index],
        IndicatorKind::Volume { .. } => ["Volume", "MA"][output_index],
        IndicatorKind::Custom { .. } => "Custom",
    }
}

#[cfg(test)]
mod schema_revision_tests {
    use super::*;

    #[test]
    fn schema_revision_two_exposes_only_choice_options() {
        assert_eq!(INDICATOR_SCHEMA_REVISION, 2);
        let choice =
            IndicatorParameterDescriptor::choice("calendar", "host", &["utc", "host"]).unwrap();
        assert_eq!(
            choice.options.as_deref(),
            Some(&["utc".into(), "host".into()][..])
        );
        assert_eq!(choice.default, serde_json::json!("host"));
        assert!(
            IndicatorParameterDescriptor::choice("calendar", "local", &["utc", "host"]).is_none()
        );
        let schema = ChartEngine::indicator_schema(&IndicatorKind::Sma { period: 14 });
        assert_eq!(schema.revision, 2);
        assert!(
            schema
                .parameters
                .iter()
                .all(|parameter| parameter.options.is_none())
        );
    }
}

#[cfg(test)]
mod schema_mapping_tests {
    use super::*;
    use serde_json::{Value, json};

    #[test]
    fn advertised_studies_resolve_to_native_schemas() {
        for &name in IndicatorKind::BUILT_INS {
            let definition = IndicatorKind::schema_definition(name, 14, 2.0).unwrap();
            let schema = ChartEngine::indicator_schema(&definition);
            assert_eq!(schema.kind, name);
            assert!(!schema.outputs.is_empty());
        }
    }

    #[test]
    fn session_vwap_edits_keep_the_calendar_and_outputs_and_survive_restore() {
        let setup = || {
            let mut chart = ChartEngine::new(640.0, 320.0, 1.0);
            let volume = chart.add_series(SeriesKind::Histogram);
            let times = [0.0, 60.0, 120.0];
            let price = [10.0, 14.0, 20.0];
            chart
                .set_series_data(0, &times, &price, &price, &price, &price)
                .unwrap();
            let weights = [1.0, 3.0, 2.0];
            chart
                .set_series_data(volume, &times, &weights, &weights, &weights, &weights)
                .unwrap();
            (chart, volume)
        };
        let values = |chart: &ChartEngine, id| chart.data.series_data(id).unwrap().1[3].to_vec();
        let (mut chart, volume) = setup();
        let sessions = vec![
            crate::ResampleBoundary::new(0, 120, 1),
            crate::ResampleBoundary::new(120, 180, 2),
        ];
        let kind = IndicatorKind::SessionVwap {
            deviation: 1.0,
            sessions,
            session_filter: Default::default(),
        };
        assert!(chart.add_indicator_kind(0, kind.clone(), None).is_empty());
        let outputs = chart.add_indicator_kind(0, kind, Some(volume));
        assert_eq!(values(&chart, outputs[0]), [10.0, 13.0, 20.0]);
        assert!(chart.patch_indicator(outputs[0], &json!({"deviation": 0.0})));
        assert_eq!(chart.indicator_bindings()[0].outputs, outputs);
        assert_eq!(values(&chart, outputs[0]), [10.0, 13.0, 20.0]);
        assert!(values(&chart, outputs[1]).is_empty());
        for invalid in [
            json!({"deviation": -1.0}),
            json!({"kind": "sma", "period": 2}),
        ] {
            assert!(!chart.patch_indicator(outputs[0], &invalid));
        }
        let state = chart.export_state_json().unwrap();
        let (mut restored, _) = setup();
        restored.import_state_json(&state).unwrap();
        let binding = restored.indicator_bindings().remove(0);
        assert_eq!(binding.kind, chart.indicator_bindings()[0].kind);
        assert_eq!(values(&restored, binding.outputs[0]), [10.0, 13.0, 20.0]);
    }

    #[test]
    fn session_calendar_patches_keep_omitted_values_and_exclude_mtf() {
        let mut chart = ChartEngine::new(640.0, 320.0, 1.0);
        let volume = chart.add_series(SeriesKind::Histogram);
        let kind = IndicatorKind::schema_definition("session_vwap", 0, 2.0).unwrap();
        let id = chart.add_indicator_kind(0, kind.clone(), Some(volume))[0];
        let calendar = json!({"sessions":[{"startTime":0,"endTime":60,"sessionId":1}]});
        assert!(chart.patch_indicator(id, &calendar));
        assert!(chart.patch_indicator(id, &json!({"deviation":1.0})));
        let edited = chart.indicator_bindings()[0].kind.clone();
        assert!(matches!(
            &edited,
            IndicatorKind::SessionVwap { deviation, sessions, .. }
                if *deviation == 1.0 && sessions.len() == 1
        ));
        assert!(!chart.patch_indicator(id, &json!({"deviation":-1.0})));
        assert!(!chart.patch_indicator(id, &json!({"kind":"sma","period":2})));
        assert_eq!(chart.indicator_bindings()[0].kind, edited);
        assert!(
            chart
                .add_mtf_indicator(0, 3_600, edited, Some(volume))
                .is_empty()
        );
        let higher = chart.add_mtf_indicator(0, 3_600, kind, Some(volume))[0];
        assert!(!chart.patch_indicator(higher, &calendar));
    }

    #[test]
    fn removing_one_ema_by_binding_keeps_the_other_on_the_same_source() {
        let mut chart = ChartEngine::new(640.0, 320.0, 1.0);
        let fast = chart.add_indicator_kind(0, IndicatorKind::Ema { period: 2 }, None)[0];
        let slow = chart.add_ema(0, 3).unwrap();
        let id = chart.indicator_info(fast).unwrap().binding_id;
        assert_ne!(id, chart.indicator_info(slow).unwrap().binding_id);
        assert!(!chart.remove_indicator_binding(0));
        assert!(chart.remove_indicator_binding(id));
        assert!(!chart.remove_indicator_binding(id));
        assert!(chart.indicator_info(fast).is_none());
        let remaining = chart.indicator_bindings();
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].binding_id, slow);
        assert_eq!(remaining[0].kind, IndicatorKind::Ema { period: 3 });
    }

    #[test]
    fn rsi_schema_matches_the_wilder_seed_and_separate_pane() {
        let kind = IndicatorKind::schema_definition("rsi", 3, 2.0).unwrap();
        let schema = ChartEngine::indicator_schema(&kind);
        assert_eq!(schema.outputs[0].name, "RSI");
        let catalog = schema.catalog.unwrap();
        assert_eq!(catalog.levels, [30.0, 70.0]);
        assert_eq!(catalog.plots[0].warm_up_bars, 4);
        let mut chart = ChartEngine::new(640.0, 320.0, 1.0);
        let output = chart.add_indicator_kind(0, kind, None)[0];
        assert_eq!(
            chart.indicator_binding_pane(output),
            Some(IndicatorPane::Separate)
        );
        let region = chart
            .series_entry(output)
            .unwrap()
            .threshold_region
            .unwrap();
        assert_eq!([region.lower, region.upper], [30.0, 70.0]);
    }

    #[test]
    fn study_outputs_take_number_formats_that_fit_their_values() {
        let price = |precision: u32| {
            let mut chart = ChartEngine::new(640.0, 320.0, 1.0);
            let json = format!(
                r#"{{"type":"price","precision":{precision},"min_move":{}}}"#,
                10f64.powi(-(precision as i32))
            );
            assert!(chart.series_apply_price_format_json(0, &json));
            chart
        };
        let text = |chart: &mut ChartEngine, name: &str, value: f64| {
            let kind = IndicatorKind::schema_definition(name, 3, 2.0).unwrap();
            let volume = kind
                .requires_volume()
                .then(|| chart.add_series(SeriesKind::Histogram));
            let output = chart.add_indicator_kind(0, kind, volume)[0];
            chart.series_format_price(output, value).unwrap()
        };
        let mut fx = price(5);
        assert_eq!(text(&mut fx, "rsi", 55.123456), "55.12");
        assert_eq!(text(&mut fx, "sma", 1.084_561), "1.08456");
        assert_eq!(text(&mut fx, "macd", 0.000_123), "0.00012");
        let mut whole = price(0);
        assert_eq!(text(&mut whole, "atr", 1.25), "1.25");
        assert_eq!(text(&mut whole, "sma", 65_000.4), "65,000");
        assert_eq!(text(&mut whole, "volume", 200_000.0), "200K");
        assert_eq!(text(&mut whole, "obv", -4_000_000.0), "-4M");
    }

    #[test]
    fn native_catalog_describes_each_plot_in_output_order() {
        for name in ["sma", "ema", "volume"] {
            let definition = IndicatorKind::schema_definition(name, 7, 2.0).unwrap();
            let schema = ChartEngine::indicator_schema(&definition);
            let catalog = serde_json::to_value(&schema).unwrap()["catalog"].clone();
            assert_eq!(catalog["version"], 1);
            assert_eq!(catalog["allowed_sources"], json!(IndicatorInputSource::ALL));
            assert_eq!(catalog["requires_volume"], name == "volume");
            let plots = catalog["plots"].as_array().unwrap();
            assert_eq!(plots.len(), schema.outputs.len());
            assert_eq!(
                plots.last().unwrap(),
                &json!({"plot_type":"line","warm_up_bars":7})
            );
            if name == "volume" {
                assert_eq!(plots[0], json!({"plot_type":"histogram","warm_up_bars":1}));
            }
        }
    }

    #[test]
    fn catalog_levels_list_each_oscillators_guides() {
        for (name, expected) in [
            ("rsi", vec![30.0, 70.0]),
            ("stochastic", vec![20.0, 80.0]),
            ("mfi", vec![20.0, 80.0]),
            ("cci", vec![-100.0, 100.0]),
            ("williams_r", vec![-80.0, -20.0]),
            ("roc", vec![0.0]),
            ("obv", vec![]),
        ] {
            let definition = IndicatorKind::schema_definition(name, 0, 2.0).unwrap();
            let catalog = ChartEngine::indicator_schema(&definition).catalog.unwrap();
            assert_eq!(catalog.levels, expected, "{name}");
        }
    }

    #[test]
    fn named_schema_uses_canonical_defaults_and_rejects_removed_kinds() {
        for (name, expected) in [
            ("sma", json!({"period":14})),
            ("ema", json!({"period":14})),
            ("wma", json!({"period":14})),
            ("rma", json!({"period":14})),
            ("hma", json!({"period":14})),
            ("dema", json!({"period":14})),
            ("tema", json!({"period":14})),
            ("vwma", json!({"period":14})),
            ("adx", json!({"period":14})),
            ("supertrend", json!({"period":10,"multiplier":3.0})),
            (
                "ichimoku",
                json!({"conversion":9,"base":26,"span":52,"displacement":26}),
            ),
            ("obv", json!({})),
            ("mfi", json!({"period":14})),
            ("cci", json!({"period":20})),
            ("williams_r", json!({"period":14})),
            ("roc", json!({"period":14})),
            ("donchian", json!({"period":20})),
            (
                "keltner",
                json!({"period":20,"atr_period":10,"multiplier":2.0}),
            ),
            ("atr", json!({"period":14})),
            ("rsi", json!({"period":14})),
            ("bollinger", json!({"period":20,"deviation":2.0})),
            ("macd", json!({"fast":12,"slow":26,"signal":9})),
            ("volume", json!({"period":14,"exponential":true})),
            ("session_vwap", json!({"deviation":2.0})),
            ("stochastic", json!({"period":14,"smooth":3,"signal":3})),
        ] {
            let definition = IndicatorKind::schema_definition(name, 0, 2.0).unwrap();
            let schema = ChartEngine::indicator_schema(&definition);
            assert_eq!(schema.kind, name);
            let actual: serde_json::Map<String, Value> = schema
                .parameters
                .into_iter()
                .filter(|parameter| parameter.name != "source" && parameter.name != "volume_source")
                .map(|parameter| (parameter.name, parameter.default))
                .collect();
            let expected = expected.as_object().unwrap();
            for (parameter, default) in expected {
                assert_eq!(actual.get(parameter), Some(default), "{name}.{parameter}");
            }
            assert_eq!(actual.len(), expected.len(), "{name}");
        }
        assert_eq!(
            IndicatorKind::schema_definition("sma", 21, 2.0),
            Some(IndicatorKind::Sma { period: 21 })
        );
        for removed in ["unknown", "vwap", "pivot_points", "aroon"] {
            assert!(
                IndicatorKind::schema_definition(removed, 14, 2.0).is_none(),
                "{removed}"
            );
        }
    }

    #[test]
    fn volume_indicator_defaults_to_separate_pane() {
        let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
        let volume = chart.add_series(SeriesKind::Histogram);
        let times = [1.0, 2.0, 3.0, 4.0];
        let prices = [100.0, 102.0, 101.0, 103.0];
        let vols = [10.0, 20.0, 15.0, 25.0];
        chart
            .set_series_data(0, &times, &prices, &prices, &prices, &prices)
            .unwrap();
        chart
            .set_series_data(volume, &times, &vols, &vols, &vols, &vols)
            .unwrap();
        let outputs = chart.add_volume(0, volume, 2);
        assert_eq!(outputs.len(), 2);
        assert_eq!(
            chart.indicator_binding_pane(outputs[0]),
            Some(IndicatorPane::Separate)
        );
        assert_ne!(
            chart.series_entry(outputs[0]).unwrap().pane_index,
            chart.series_entry(0).unwrap().pane_index
        );
        assert_eq!(
            chart.series_entry(outputs[0]).unwrap().pane_index,
            chart.series_entry(outputs[1]).unwrap().pane_index
        );
    }
}
