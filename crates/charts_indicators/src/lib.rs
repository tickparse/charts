// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Devraj Mahar (Tickparse). Additional terms apply; see NOTICE.

//! Pure, allocation-contained built-in studies: simple and exponential moving averages, the
//! relative strength index, MACD, Bollinger Bands, ATR, the volume histogram with its moving average, and volume profiles.
//!
//! This layer knows
//! nothing about charts, panes, WebAssembly, or rendering. It consumes source columns and returns
//! derived value columns that the headless engine installs as ordinary series. `None` represents
//! the warm-up window.

pub mod volume_profile;

use std::{num::NonZeroUsize, sync::Arc};

/// Simple moving average. The first `period - 1` values are warm-up `None` entries.
pub fn sma(values: &[f64], period: usize) -> Vec<Option<f64>> {
    if period == 0 {
        return vec![None; values.len()];
    }
    let mut out = vec![None; values.len()];
    for i in period - 1..values.len() {
        out[i] = Some(values[i + 1 - period..=i].iter().sum::<f64>() / period as f64);
    }
    out
}

/// Weights 1 to `n` from oldest to newest. Whitespace anywhere in the window yields NaN.
fn wma_window(window: &[f64]) -> f64 {
    let n = window.len() as f64;
    let weighted: f64 = window
        .iter()
        .zip(1..)
        .map(|(value, weight)| value * f64::from(weight))
        .sum();
    weighted / (n * (n + 1.0) / 2.0)
}

/// Linearly weighted moving average. A window holding whitespace is blank.
pub fn wma(values: &[f64], period: usize) -> Vec<Option<f64>> {
    let mut out = vec![None; values.len()];
    if period > 0 {
        for (start, window) in values.windows(period).enumerate() {
            let value = wma_window(window);
            out[start + period - 1] = value.is_finite().then_some(value);
        }
    }
    out
}

/// Rows before the first Hull average value, `period + round(sqrt(period)) - 1`.
pub fn hma_warm_up_bars(period: usize) -> usize {
    period.saturating_add(hma_smooth(period).saturating_sub(1))
}

/// Volume-weighted mean of one window. Negative or missing volume weighs nothing, and a window
/// without traded volume or with a price gap yields NaN.
fn vwma_window(prices: &[f64], volumes: &[f64]) -> f64 {
    let (mut weighted, mut total) = (0.0, 0.0);
    for (price, volume) in prices.iter().zip(volumes) {
        let volume = volume.max(0.0);
        weighted += price * volume;
        total += volume;
    }
    weighted / total
}

/// Volume-weighted moving average through the shortest input column.
pub fn vwma(values: &[f64], volumes: &[f64], period: usize) -> Vec<Option<f64>> {
    let n = values.len().min(volumes.len());
    let mut out = vec![None; n];
    if period > 0 {
        for (start, (window, weights)) in values[..n]
            .windows(period)
            .zip(volumes[..n].windows(period))
            .enumerate()
        {
            let value = vwma_window(window, weights);
            out[start + period - 1] = value.is_finite().then_some(value);
        }
    }
    out
}

/// Money Flow Index of the `period` moves ending at `row`: the share of typical price times
/// volume that moved on rising typical prices, from 0 to 100. NaN before the window fills, with a
/// missing price in it, or when no money moved.
fn mfi_window([high, low, close, volume]: [&[f64]; 4], row: usize, period: usize) -> f64 {
    let Some(start) = row.checked_sub(period).filter(|_| period > 0) else {
        return f64::NAN;
    };
    let typical = |index: usize| (high[index] + low[index] + close[index]) / 3.0;
    let mut previous = typical(start);
    let (mut rising, mut falling) = (0.0, 0.0);
    for (index, weight) in volume.iter().enumerate().take(row + 1).skip(start + 1) {
        let price = typical(index);
        if !(previous.is_finite() && price.is_finite()) {
            return f64::NAN;
        }
        let flow = price * weight.max(0.0);
        if price > previous {
            rising += flow;
        } else if price < previous {
            falling += flow;
        }
        previous = price;
    }
    100.0 * rising / (rising + falling)
}

/// Money Flow Index through the shortest input column. Negative or missing volume weighs nothing.
pub fn mfi(
    high: &[f64],
    low: &[f64],
    close: &[f64],
    volume: &[f64],
    period: usize,
) -> Vec<Option<f64>> {
    let n = high.len().min(low.len()).min(close.len()).min(volume.len());
    (0..n)
        .map(|row| {
            let value = mfi_window([high, low, close, volume], row, period);
            value.is_finite().then_some(value)
        })
        .collect()
}

/// Commodity Channel Index of the `period` typical prices ending at `row`: the last price's
/// distance from their mean in units of 0.015 mean absolute deviations. 0 in a flat window; NaN
/// before the window fills or with a missing price in it.
fn cci_window([high, low, close]: [&[f64]; 3], row: usize, period: usize) -> f64 {
    let Some(start) = (row + 1).checked_sub(period).filter(|_| period > 0) else {
        return f64::NAN;
    };
    let typical = |index: usize| (high[index] + low[index] + close[index]) / 3.0;
    // Offsets from the first price keep a small spread on a large price level.
    let origin = typical(start);
    let offset = |index: usize| typical(index) - origin;
    let mean = (start..=row).map(offset).sum::<f64>() / period as f64;
    let deviation = (start..=row)
        .map(|index| (offset(index) - mean).abs())
        .sum::<f64>()
        / period as f64;
    if deviation == 0.0 {
        0.0
    } else {
        (offset(row) - mean) / (0.015 * deviation)
    }
}

/// Commodity Channel Index through the shortest input column.
pub fn cci(high: &[f64], low: &[f64], close: &[f64], period: usize) -> Vec<Option<f64>> {
    let n = high.len().min(low.len()).min(close.len());
    (0..n)
        .map(|row| {
            let value = cci_window([high, low, close], row, period);
            value.is_finite().then_some(value)
        })
        .collect()
}

/// Williams %R through the shortest input column: where the close sits in the `period` rows'
/// high-low range, from -100 at the low to 0 at the high. -50 in a flat window; blank before the
/// window fills or with a missing price in it.
pub fn williams_r(high: &[f64], low: &[f64], close: &[f64], period: usize) -> Vec<Option<f64>> {
    let n = high.len().min(low.len()).min(close.len());
    (0..n)
        .map(|row| {
            let value = raw_stochastic(high, low, close, row, period) - 100.0;
            value.is_finite().then_some(value)
        })
        .collect()
}

/// Percent change of the value at `row` from the one `period` rows earlier. NaN before that row
/// exists, when either value is missing, or when the earlier one is zero.
fn roc_at(values: &[f64], row: usize, period: usize) -> f64 {
    let Some(start) = row.checked_sub(period).filter(|_| period > 0) else {
        return f64::NAN;
    };
    let base = values[start];
    if base == 0.0 {
        f64::NAN
    } else {
        100.0 * (values[row] - base) / base
    }
}

/// Rate of change in percent over `period` rows. See [`roc_at`] for the blank cases.
pub fn roc(values: &[f64], period: usize) -> Vec<Option<f64>> {
    (0..values.len())
        .map(|row| {
            let value = roc_at(values, row, period);
            value.is_finite().then_some(value)
        })
        .collect()
}

/// `[upper, middle, lower]` of the `period` rows ending at `row`, NaN before the window fills or
/// with a missing high or low in it.
fn donchian_window(high: &[f64], low: &[f64], row: usize, period: usize) -> [f64; 3] {
    let Some(start) = (row + 1).checked_sub(period).filter(|_| period > 0) else {
        return [f64::NAN; 3];
    };
    let (mut upper, mut lower) = (f64::NEG_INFINITY, f64::INFINITY);
    for index in start..=row {
        if !(high[index].is_finite() && low[index].is_finite()) {
            return [f64::NAN; 3];
        }
        upper = upper.max(high[index]);
        lower = lower.min(low[index]);
    }
    [upper, (upper + lower) / 2.0, lower]
}

/// Donchian channels `[upper, middle, lower]`: the highest high, the lowest low and their midpoint
/// over `period` rows, the current one included.
pub fn donchian(high: &[f64], low: &[f64], period: usize) -> [Vec<Option<f64>>; 3] {
    let n = high.len().min(low.len());
    let mut out = std::array::from_fn(|_| vec![None; n]);
    for row in 0..n {
        for (column, value) in out.iter_mut().zip(donchian_window(high, low, row, period)) {
            column[row] = value.is_finite().then_some(value);
        }
    }
    out
}

/// Rows the Hull average smooths over, `round(sqrt(period))`.
fn hma_smooth(period: usize) -> usize {
    (period as f64).sqrt().round() as usize
}

/// `WMA(2 * WMA(n / 2) - WMA(n), round(sqrt(n)))` for rows `from..len`. Each row reads only its
/// own windows, so a suffix rebuild is bit-identical. `period` must be nonzero.
fn hma_line(values: &[f64], period: usize, from: usize) -> Vec<f64> {
    let n = values.len();
    let from = from.min(n);
    let (half, smooth) = ((period / 2).max(1), hma_smooth(period));
    let first = from.saturating_sub(smooth - 1);
    let raw = (first..n)
        .map(|row| {
            (row + 1).checked_sub(period).map_or(f64::NAN, |start| {
                2.0 * wma_window(&values[row + 1 - half..=row]) - wma_window(&values[start..=row])
            })
        })
        .collect::<Vec<_>>();
    (from..n)
        .map(|row| {
            let end = row - first + 1;
            end.checked_sub(smooth)
                .map_or(f64::NAN, |start| wma_window(&raw[start..end]))
        })
        .collect()
}

/// Hull moving average. A window holding whitespace is blank.
pub fn hma(values: &[f64], period: usize) -> Vec<Option<f64>> {
    if period == 0 {
        return vec![None; values.len()];
    }
    hma_line(values, period, 0)
        .into_iter()
        .map(|value| value.is_finite().then_some(value))
        .collect()
}

// Center first to retain small spreads on a large price baseline. Recompute each
// window in the same order on full history, tail replacement and repair.
fn bollinger_window(window: &[f64], deviation: f64) -> [f64; 3] {
    let origin = window[0];
    let n = window.len() as f64;
    let offset = window.iter().map(|x| x - origin).sum::<f64>() / n;
    let variance = window
        .iter()
        .map(|x| (x - origin - offset).powi(2))
        .sum::<f64>()
        / n;
    let width = deviation * variance.sqrt();
    let middle = origin + offset;
    [middle + width, middle, middle - width]
}

/// Upper, middle and lower Bollinger Bands using population variance.
pub fn bollinger(values: &[f64], period: usize, deviation: f64) -> [Vec<Option<f64>>; 3] {
    let mut out = std::array::from_fn(|_| vec![None; values.len()]);
    if period > 0 {
        for (start, window) in values.windows(period).enumerate() {
            for (column, value) in out.iter_mut().zip(bollinger_window(window, deviation)) {
                column[start + period - 1] = value.is_finite().then_some(value);
            }
        }
    }
    out
}

/// Position of the close inside its `period`-row high/low range, 0 to 100. A flat range reads
/// 50 and any whitespace inside the window leaves the row blank.
fn raw_stochastic(high: &[f64], low: &[f64], close: &[f64], row: usize, period: usize) -> f64 {
    let Some(start) = (row + 1).checked_sub(period) else {
        return f64::NAN;
    };
    let (mut highest, mut lowest) = (f64::NEG_INFINITY, f64::INFINITY);
    for index in start..=row {
        if !(high[index].is_finite() && low[index].is_finite() && close[index].is_finite()) {
            return f64::NAN;
        }
        highest = highest.max(high[index]);
        lowest = lowest.min(low[index]);
    }
    let range = highest - lowest;
    if range == 0.0 {
        50.0
    } else {
        (close[row] - lowest) / range * 100.0
    }
}

/// Simple mean of the `period` values ending at `end`, or NaN before the window fills.
fn trailing_mean(values: &[f64], end: usize, period: usize) -> f64 {
    (end + 1).checked_sub(period).map_or(f64::NAN, |start| {
        values[start..=end].iter().sum::<f64>() / period as f64
    })
}

/// `[%K, %D]` for rows `from..len`. Each row reads only its own windows, so a suffix rebuild is
/// bit-identical to a full one. Periods must be nonzero.
fn stochastic_lines(
    [high, low, close]: [&[f64]; 3],
    [period, smooth, signal]: [usize; 3],
    from: usize,
) -> [Vec<f64>; 2] {
    let n = close.len();
    // Zero periods start every output past the data, so they stop here.
    if from >= n {
        return Default::default();
    }
    let k_first = from.saturating_sub(signal - 1);
    let raw_first = k_first.saturating_sub(smooth - 1);
    let raw = (raw_first..n)
        .map(|row| raw_stochastic(high, low, close, row, period))
        .collect::<Vec<_>>();
    let k = (k_first..n)
        .map(|row| trailing_mean(&raw, row - raw_first, smooth))
        .collect::<Vec<_>>();
    let d = (from..n)
        .map(|row| trailing_mean(&k, row - k_first, signal))
        .collect();
    [k[from - k_first..].to_vec(), d]
}

/// Slow stochastic oscillator: `%K` is the raw value averaged over `smooth` rows and `%D` is `%K`
/// averaged over `signal` rows. A `smooth` of 1 gives the fast stochastic.
pub fn stochastic(
    high: &[f64],
    low: &[f64],
    close: &[f64],
    period: usize,
    smooth: usize,
    signal: usize,
) -> [Vec<Option<f64>>; 2] {
    let n = high.len().min(low.len()).min(close.len());
    if period == 0 || smooth == 0 || signal == 0 {
        return std::array::from_fn(|_| vec![None; n]);
    }
    let columns = [&high[..n], &low[..n], &close[..n]];
    stochastic_lines(columns, [period, smooth, signal], 0).map(|line| {
        line.into_iter()
            .map(|value| value.is_finite().then_some(value))
            .collect()
    })
}

/// Exponential moving average using the standard SMA seed, followed by the EMA recurrence.
pub fn ema(values: &[f64], period: usize) -> Vec<Option<f64>> {
    if period == 0 {
        return vec![None; values.len()];
    }
    let mut out = vec![None; values.len()];
    let mut state = EmaState::default();
    for (i, &value) in values.iter().enumerate() {
        out[i] = ema_step(&mut state, value, period);
    }
    out
}

/// Borrowed canonical source columns used by the private rolling runtime. The engine owns the
/// source storage; this crate owns only formula state and derived output.
#[derive(Clone, Copy)]
pub struct IndicatorInput<'a> {
    pub times: &'a [i64],
    pub open: &'a [f64],
    pub high: &'a [f64],
    pub low: &'a [f64],
    pub close: &'a [f64],
    pub volume: &'a [f64],
}

/// Recursive formulas keep one checkpoint per 1024 rows plus the two tail states needed by
/// current-bar replacement. This is small enough to be negligible at 1M rows while adding at
/// most 1023 rows of work to a historical repair.
const CHECKPOINT_INTERVAL: usize = 1024;

#[derive(Clone, Debug)]
struct Checkpoint<T> {
    row: usize,
    state: T,
}

#[derive(Clone, Debug)]
struct RecursiveHistory<T> {
    checkpoints: Arc<Vec<Checkpoint<T>>>,
    tail: Option<T>,
    before_tail: Option<T>,
    len: usize,
}

impl<T: Clone + Default> RecursiveHistory<T> {
    fn new() -> Self {
        Self {
            checkpoints: Arc::new(Vec::new()),
            tail: None,
            before_tail: None,
            len: 0,
        }
    }

    fn begin(&mut self, n: usize, from: usize) -> (usize, T) {
        let from = from.min(n);
        if n == self.len
            && from + 1 == n
            && let Some(state) = self.before_tail.as_ref()
        {
            if self
                .checkpoints
                .last()
                .is_some_and(|checkpoint| checkpoint.row >= from)
            {
                Arc::make_mut(&mut self.checkpoints).retain(|checkpoint| checkpoint.row < from);
            }
            return (from, state.clone());
        }
        if n >= self.len
            && from == self.len
            && let Some(state) = self.tail.as_ref()
        {
            return (from, state.clone());
        }
        let checkpoint = self
            .checkpoints
            .iter()
            .rposition(|checkpoint| checkpoint.row < from);
        if let Some(position) = checkpoint {
            let checkpoint = &self.checkpoints[position];
            let row = checkpoint.row;
            let saved = checkpoint.state.clone();
            if position + 1 < self.checkpoints.len() {
                Arc::make_mut(&mut self.checkpoints).truncate(position + 1);
            }
            (row + 1, saved)
        } else {
            if !self.checkpoints.is_empty() {
                Arc::make_mut(&mut self.checkpoints).clear();
            }
            (0, T::default())
        }
    }

    fn finish(&mut self, n: usize, tail: Option<T>, before_tail: Option<T>) {
        self.len = n;
        self.tail = tail;
        self.before_tail = before_tail;
    }

    fn checkpoint(&mut self, row: usize, state: T) {
        if (row + 1).is_multiple_of(CHECKPOINT_INTERVAL) {
            Arc::make_mut(&mut self.checkpoints).push(Checkpoint { row, state });
        }
    }

    fn bytes(&self) -> usize {
        self.checkpoints.capacity() * std::mem::size_of::<Checkpoint<T>>()
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct EmaState {
    seen: usize,
    seed_sum: f64,
    value: f64,
}

/// One step of an SMA-seeded recursive average with smoothing factor `alpha`.
fn smoothed_step(state: &mut EmaState, sample: f64, period: usize, alpha: f64) -> Option<f64> {
    if !sample.is_finite() {
        return None;
    }
    state.seen += 1;
    if state.seen <= period {
        state.seed_sum += sample;
        if state.seen == period {
            state.value = state.seed_sum / period as f64;
            Some(state.value)
        } else {
            None
        }
    } else {
        state.value = alpha * sample + (1.0 - alpha) * state.value;
        Some(state.value)
    }
}

fn ema_step(state: &mut EmaState, sample: f64, period: usize) -> Option<f64> {
    smoothed_step(state, sample, period, 2.0 / (period as f64 + 1.0))
}

/// Wilder's moving average, the EMA recurrence with `alpha = 1 / period`.
fn rma_step(state: &mut EmaState, sample: f64, period: usize) -> Option<f64> {
    smoothed_step(state, sample, period, 1.0 / period as f64)
}

/// Wilder's moving average (RMA/SMMA). Whitespace emits no value and leaves the state untouched.
pub fn rma(values: &[f64], period: usize) -> Vec<Option<f64>> {
    let mut state = EmaState::default();
    values
        .iter()
        .map(|&value| (period > 0).then(|| rma_step(&mut state, value, period))?)
        .collect()
}

/// EMA layers each average the previous one, so every layer seeds `period - 1` rows later.
/// `triple` selects `3 * E1 - 3 * E2 + E3`, otherwise `2 * E1 - E2`.
fn layered_step(
    state: &mut [EmaState; 3],
    sample: f64,
    period: usize,
    triple: bool,
) -> Option<f64> {
    let first = ema_step(&mut state[0], sample, period)?;
    let second = ema_step(&mut state[1], first, period)?;
    if !triple {
        return Some(2.0 * first - second);
    }
    let third = ema_step(&mut state[2], second, period)?;
    Some(3.0 * (first - second) + third)
}

fn layered(values: &[f64], period: usize, triple: bool) -> Vec<Option<f64>> {
    let mut state = Default::default();
    values
        .iter()
        .map(|&value| (period > 0).then(|| layered_step(&mut state, value, period, triple))?)
        .collect()
}

/// Double exponential average, `2 * EMA - EMA(EMA)`. Whitespace leaves the state untouched.
pub fn dema(values: &[f64], period: usize) -> Vec<Option<f64>> {
    layered(values, period, false)
}

/// Triple exponential average, `3 * EMA - 3 * EMA(EMA) + EMA(EMA(EMA))`. Whitespace leaves the
/// state untouched.
pub fn tema(values: &[f64], period: usize) -> Vec<Option<f64>> {
    layered(values, period, true)
}

/// Running volume-weighted mean and population variance for one anchor or session.
#[derive(Clone, Copy, Debug, Default)]
pub struct VwapState {
    origin: f64,
    weight: f64,
    mean_offset: f64,
    m2: f64,
}

impl VwapState {
    /// Return VWAP, upper and lower bands. Untraded rows leave the state untouched.
    pub fn step(&mut self, price: f64, volume: f64, multiplier: f64) -> Option<[f64; 3]> {
        if !price.is_finite() || !volume.is_finite() || volume <= 0.0 {
            return None;
        }
        if self.weight == 0.0 {
            self.origin = price;
        }
        // Weighted Welford update relative to the first traded price. This avoids
        // subtracting two nearly equal squared prices when the spread is small.
        let offset = price - self.origin;
        let delta = offset - self.mean_offset;
        self.weight += volume;
        self.mean_offset += delta * (volume / self.weight);
        self.m2 += volume * delta * (offset - self.mean_offset);
        let mean = self.origin + self.mean_offset;
        let width = (self.m2 / self.weight).max(0.0).sqrt() * multiplier;
        Some([mean, mean + width, mean - width])
    }
}

/// Half-open UTC-second trading window. Windows sharing `session` accumulate one VWAP.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SessionWindow {
    pub start: i64,
    pub end: i64,
    pub session: u64,
}

#[derive(Clone, Copy, Debug, Default)]
struct SessionVwapState {
    session: Option<u64>,
    vwap: VwapState,
}

impl SessionVwapState {
    /// Rows outside every window leave the session untouched. A session change restarts the sums
    /// even when its first rows carry no volume.
    fn step(
        &mut self,
        time: i64,
        price: f64,
        volume: f64,
        multiplier: f64,
        windows: Option<&[SessionWindow]>,
    ) -> Option<[f64; 3]> {
        let session = match windows {
            None => time.div_euclid(86_400) as u64,
            Some(windows) => {
                let window = windows.get(windows.partition_point(|window| window.end <= time))?;
                if time < window.start {
                    return None;
                }
                window.session
            }
        };
        if self.session != Some(session) {
            *self = Self {
                session: Some(session),
                vwap: VwapState::default(),
            };
        }
        self.vwap.step(price, volume, multiplier)
    }
}

/// Session-reset VWAP with standard-deviation bands: `[vwap, upper, lower]`. `windows` must be
/// sorted and non-overlapping; `None` resets at 00:00 UTC. A zero multiplier leaves bands empty.
pub fn session_vwap(
    times: &[i64],
    price: &[f64],
    volume: &[f64],
    multiplier: f64,
    windows: Option<&[SessionWindow]>,
) -> [Vec<Option<f64>>; 3] {
    let mut state = SessionVwapState::default();
    let mut output: [Vec<Option<f64>>; 3] = Default::default();
    for ((&time, &price), &volume) in times.iter().zip(price).zip(volume) {
        let value = state.step(time, price, volume, multiplier, windows);
        output[0].push(value.map(|value| value[0]));
        output[1].push(value.filter(|_| multiplier > 0.0).map(|value| value[1]));
        output[2].push(value.filter(|_| multiplier > 0.0).map(|value| value[2]));
    }
    output
}

/// Wilder ATR shared by the study and ATR-sized Renko. Use one period per state.
#[derive(Clone, Copy, Debug, Default)]
pub struct AtrState {
    previous: Option<f64>,
    seen: usize,
    value: f64,
}

impl AtrState {
    /// Missing bars leave the seed, average and previous price untouched.
    pub fn step(&mut self, high: f64, low: f64, close: f64, period: usize) -> Option<f64> {
        if period == 0 || !high.is_finite() || !low.is_finite() || !close.is_finite() {
            return None;
        }
        let range = self.previous.replace(close).map_or(high - low, |previous| {
            (high - low)
                .max((high - previous).abs())
                .max((low - previous).abs())
        });
        if self.seen < period {
            self.value += range;
            self.seen += 1;
            if self.seen < period {
                return None;
            }
            self.value /= period as f64;
        } else {
            self.value = (self.value * (period - 1) as f64 + range) / period as f64;
        }
        Some(self.value)
    }
}

/// Average true range through the shortest input column.
pub fn atr(high: &[f64], low: &[f64], close: &[f64], period: usize) -> Vec<Option<f64>> {
    let mut state = AtrState::default();
    high.iter()
        .zip(low)
        .zip(close)
        .map(|((&h, &l), &c)| state.step(h, l, c, period))
        .collect()
}

#[derive(Clone, Copy, Debug)]
struct SupertrendBands {
    upper: f64,
    lower: f64,
    close: f64,
    up: bool,
}

#[derive(Clone, Copy, Debug, Default)]
struct SupertrendState {
    atr: AtrState,
    bands: Option<SupertrendBands>,
}

impl SupertrendState {
    /// The line value and whether the trend is up. Missing bars leave the state untouched.
    fn step(
        &mut self,
        [high, low, close]: [f64; 3],
        period: usize,
        multiplier: f64,
    ) -> Option<(f64, bool)> {
        let width = self.atr.step(high, low, close, period)? * multiplier;
        let middle = f64::midpoint(high, low);
        let (mut upper, mut lower, mut up) = (middle + width, middle - width, false);
        if let Some(previous) = self.bands {
            // A band only tightens until the previous close breaks it.
            if upper >= previous.upper && previous.close <= previous.upper {
                upper = previous.upper;
            }
            if lower <= previous.lower && previous.close >= previous.lower {
                lower = previous.lower;
            }
            up = if previous.up {
                close >= lower
            } else {
                close > upper
            };
        }
        self.bands = Some(SupertrendBands {
            upper,
            lower,
            close,
            up,
        });
        Some((if up { lower } else { upper }, up))
    }
}

/// Supertrend over Wilder's ATR: `(line, up)` through the shortest input column. The bands are
/// `(high + low) / 2 ± multiplier * ATR`; the line follows the lower band in an uptrend and the
/// upper band in a downtrend. The first value starts in a downtrend and only a close strictly
/// beyond the band flips it.
pub fn supertrend(
    high: &[f64],
    low: &[f64],
    close: &[f64],
    period: usize,
    multiplier: f64,
) -> Vec<Option<(f64, bool)>> {
    let mut state = SupertrendState::default();
    high.iter()
        .zip(low)
        .zip(close)
        .map(|((&h, &l), &c)| state.step([h, l, c], period, multiplier))
        .collect()
}

#[derive(Clone, Copy, Debug, Default)]
struct KeltnerState {
    ema: EmaState,
    atr: AtrState,
}

impl KeltnerState {
    /// `[upper, middle, lower]`, NaN where an average is still warming up. A bar missing any price
    /// leaves both averages untouched.
    fn step(
        &mut self,
        [high, low, close]: [f64; 3],
        period: usize,
        atr_period: usize,
        multiplier: f64,
    ) -> [f64; 3] {
        if period == 0
            || atr_period == 0
            || !(high.is_finite() && low.is_finite() && close.is_finite())
        {
            return [f64::NAN; 3];
        }
        let middle = ema_step(&mut self.ema, close, period).unwrap_or(f64::NAN);
        let width = self
            .atr
            .step(high, low, close, atr_period)
            .map_or(f64::NAN, |atr| atr * multiplier);
        [middle + width, middle, middle - width]
    }
}

/// Keltner channels `[upper, middle, lower]`: an SMA-seeded EMA of `period` closes with bands
/// `multiplier` Wilder ATRs of `atr_period` bars away, through the shortest input column.
pub fn keltner(
    high: &[f64],
    low: &[f64],
    close: &[f64],
    period: usize,
    atr_period: usize,
    multiplier: f64,
) -> [Vec<Option<f64>>; 3] {
    let mut state = KeltnerState::default();
    let mut out: [Vec<Option<f64>>; 3] = Default::default();
    for ((&h, &l), &c) in high.iter().zip(low).zip(close) {
        let bands = state.step([h, l, c], period, atr_period, multiplier);
        for (column, value) in out.iter_mut().zip(bands) {
            column.push(value.is_finite().then_some(value));
        }
    }
    out
}

/// Midpoint of the highest high and lowest low over the `period` rows ending at `row`. NaN before
/// the window fills or with a missing price inside it.
fn range_midpoint(high: &[f64], low: &[f64], row: usize, period: usize) -> f64 {
    let Some(start) = (row + 1).checked_sub(period).filter(|_| period > 0) else {
        return f64::NAN;
    };
    let (mut highest, mut lowest) = (f64::NEG_INFINITY, f64::INFINITY);
    for index in start..=row {
        if !(high[index].is_finite() && low[index].is_finite()) {
            return f64::NAN;
        }
        highest = highest.max(high[index]);
        lowest = lowest.min(low[index]);
    }
    f64::midpoint(highest, lowest)
}

/// One row of `[span A, span B, conversion, base, lagging]`, before any displacement.
fn ichimoku_row(
    [high, low, close]: [&[f64]; 3],
    row: usize,
    [conversion, base, span]: [usize; 3],
) -> [f64; 5] {
    let conversion = range_midpoint(high, low, row, conversion);
    let base = range_midpoint(high, low, row, base);
    let lagging = if close[row].is_finite() {
        close[row]
    } else {
        f64::NAN
    };
    [
        f64::midpoint(conversion, base),
        range_midpoint(high, low, row, span),
        conversion,
        base,
        lagging,
    ]
}

/// Ichimoku `[span A, span B, conversion, base, lagging]` for `[conversion, base, span]` periods
/// through the shortest input column. Values stay on the row that produced them; charts draw the
/// spans ahead and the lagging line behind by the displacement.
pub fn ichimoku(
    high: &[f64],
    low: &[f64],
    close: &[f64],
    periods: [usize; 3],
) -> [Vec<Option<f64>>; 5] {
    let n = high.len().min(low.len()).min(close.len());
    let mut output: [Vec<Option<f64>>; 5] = Default::default();
    for row in 0..n {
        let values = ichimoku_row([high, low, close], row, periods);
        for (line, value) in output.iter_mut().zip(values) {
            line.push(value.is_finite().then_some(value));
        }
    }
    output
}

/// Running on-balance volume: the last close with a finite value and the total up to it.
#[derive(Clone, Copy, Debug, Default)]
struct ObvState {
    previous: Option<f64>,
    total: f64,
}

impl ObvState {
    fn step(&mut self, close: f64, volume: f64) -> Option<f64> {
        if !close.is_finite() {
            return None;
        }
        let volume = if volume.is_finite() {
            volume.max(0.0)
        } else {
            0.0
        };
        if let Some(previous) = self.previous {
            if close > previous {
                self.total += volume;
            } else if close < previous {
                self.total -= volume;
            }
        }
        self.previous = Some(close);
        Some(self.total)
    }
}

/// On-balance volume. It starts at zero on the first finite close, then adds the bar's volume on
/// a higher close and subtracts it on a lower one. Missing or negative volume counts as none; a
/// missing close is blank and the next one compares against the last finite close.
pub fn obv(close: &[f64], volume: &[f64]) -> Vec<Option<f64>> {
    let mut state = ObvState::default();
    close
        .iter()
        .enumerate()
        .map(|(row, &close)| state.step(close, volume.get(row).copied().unwrap_or(0.0)))
        .collect()
}

/// Wilder directional movement. A movement needs a previous bar, so the first bar only seeds it.
#[derive(Clone, Copy, Debug, Default)]
struct AdxState {
    previous: Option<[f64; 3]>,
    moves: usize,
    /// Smoothed true range, +DM and -DM. Each accumulates its seed mean over the first period.
    movement: [f64; 3],
    adx: f64,
}

impl AdxState {
    /// `[ADX, +DI, -DI]`, NaN while warming up. Missing bars leave the state untouched.
    fn step(&mut self, high: f64, low: f64, close: f64, period: usize) -> [f64; 3] {
        let mut out = [f64::NAN; 3];
        if period == 0 || !high.is_finite() || !low.is_finite() || !close.is_finite() {
            return out;
        }
        let Some([last_high, last_low, last_close]) = self.previous.replace([high, low, close])
        else {
            return out;
        };
        let (up, down) = (high - last_high, last_low - low);
        let sample = [
            (high - low)
                .max((high - last_close).abs())
                .max((low - last_close).abs()),
            if up > down && up > 0.0 { up } else { 0.0 },
            if down > up && down > 0.0 { down } else { 0.0 },
        ];
        self.moves += 1;
        let length = period as f64;
        for (average, value) in self.movement.iter_mut().zip(sample) {
            if self.moves <= period {
                *average += value / length;
            } else {
                *average += (value - *average) / length;
            }
        }
        if self.moves < period {
            return out;
        }
        let [range, plus, minus] = self.movement;
        let share = |movement: f64| {
            if range == 0.0 {
                0.0
            } else {
                movement / range * 100.0
            }
        };
        let (plus, minus) = (share(plus), share(minus));
        let total = plus + minus;
        let dx = if total == 0.0 {
            0.0
        } else {
            (plus - minus).abs() / total * 100.0
        };
        let samples = self.moves - period + 1;
        if samples <= period {
            self.adx += dx / length;
        } else {
            self.adx += (dx - self.adx) / length;
        }
        if samples >= period {
            out[0] = self.adx;
        }
        out[1] = plus;
        out[2] = minus;
        out
    }
}

/// Wilder `[ADX, +DI, -DI]` through the shortest input column. A range or directional total of
/// zero reads 0.
pub fn adx(high: &[f64], low: &[f64], close: &[f64], period: usize) -> [Vec<Option<f64>>; 3] {
    let mut state = AdxState::default();
    let mut output: [Vec<Option<f64>>; 3] = Default::default();
    for ((&high, &low), &close) in high.iter().zip(low).zip(close) {
        for (line, value) in output.iter_mut().zip(state.step(high, low, close, period)) {
            line.push(value.is_finite().then_some(value));
        }
    }
    output
}

#[derive(Clone, Copy, Debug, Default)]
struct RsiState {
    previous: Option<f64>,
    changes: usize,
    gain: f64,
    loss: f64,
}

impl RsiState {
    fn step(&mut self, close: f64, period: usize) -> Option<f64> {
        if !close.is_finite() || period == 0 {
            return None;
        }
        let change = close - self.previous.replace(close)?;
        let gain = change.max(0.0);
        let loss = (-change).max(0.0);
        if self.changes < period {
            self.changes += 1;
            self.gain += gain;
            self.loss += loss;
            if self.changes < period {
                return None;
            }
            self.gain /= period as f64;
            self.loss /= period as f64;
        } else {
            self.gain += (gain - self.gain) / period as f64;
            self.loss += (loss - self.loss) / period as f64;
        }
        let total = self.gain + self.loss;
        Some(if total == 0.0 {
            50.0
        } else {
            (self.gain / total) * 100.0
        })
    }
}

/// Wilder relative strength index. Missing closes emit whitespace and preserve the last sample.
pub fn rsi(values: &[f64], period: usize) -> Vec<Option<f64>> {
    let mut state = RsiState::default();
    values
        .iter()
        .map(|&value| state.step(value, period))
        .collect()
}

#[derive(Clone, Copy, Debug, Default)]
struct MacdState {
    fast: EmaState,
    slow: EmaState,
    signal: EmaState,
}

/// Full-history reference path. Each EMA is seeded with its own arithmetic average.
pub fn macd(values: &[f64], fast: usize, slow: usize, signal: usize) -> [Vec<Option<f64>>; 3] {
    let line = ema(values, fast)
        .into_iter()
        .zip(ema(values, slow))
        .map(|(a, b)| Some(a? - b?))
        .collect::<Vec<_>>();
    let signal = ema(
        &line
            .iter()
            .map(|value| value.unwrap_or(f64::NAN))
            .collect::<Vec<_>>(),
        signal,
    );
    let histogram = line
        .iter()
        .zip(&signal)
        .map(|(&a, &b)| Some(a? - b?))
        .collect();
    [line, signal, histogram]
}

impl<T: Default + Copy> RecursiveHistory<T> {
    fn repair_line(
        &mut self,
        values: &[f64],
        requested: usize,
        output_from: usize,
        output: &mut Vec<f64>,
        step: impl Fn(&mut T, f64) -> Option<f64>,
    ) -> usize {
        self.repair(values, requested, |state, row, value| {
            let result = step(state, value);
            if row >= output_from {
                output.push(result.unwrap_or(f64::NAN));
            }
        })
    }

    fn repair(
        &mut self,
        values: &[f64],
        requested: usize,
        mut step: impl FnMut(&mut T, usize, f64),
    ) -> usize {
        let n = values.len();
        let (start, mut accumulator) = self.begin(n, requested);
        let mut tail = None;
        let mut before_tail = None;
        for (row, &value) in values.iter().enumerate().skip(start) {
            let previous = accumulator;
            step(&mut accumulator, row, value);
            self.checkpoint(row, accumulator);
            if row + 1 == n {
                tail = Some(accumulator);
                before_tail = (row > 0).then_some(previous);
            }
        }
        self.finish(n, tail, before_tail);
        n - start
    }
}

/// Sparse incremental EMA state for host-owned indexed sources that may contain hard gaps.
///
/// `None` samples reset the recursive accumulator and emit `None`. A later non-gap run must
/// accumulate a fresh SMA seed before EMA values resume. Historical repairs replay from the nearest
/// sparse checkpoint before `from`, while the writer is called only for the requested suffix.
#[derive(Clone, Debug)]
pub struct IncrementalEmaState {
    period: NonZeroUsize,
    history: RecursiveHistory<EmaState>,
    last_work_rows: usize,
}

impl IncrementalEmaState {
    /// Creates one empty incremental EMA runtime with the supplied non-zero period.
    #[must_use]
    pub fn new(period: NonZeroUsize) -> Self {
        Self {
            period,
            history: RecursiveHistory::new(),
            last_work_rows: 0,
        }
    }

    /// Rebuilds or repairs an indexed source without requiring a contiguous temporary value slice.
    ///
    /// `sample_at` is called for every source row that must be replayed to restore recursive state.
    /// `write` is called only for rows in the requested `from..len` suffix. This lets a host convert
    /// fixed-point values lazily for the rows actually visited and patch only the dirty output range.
    pub fn rebuild_from_indexed<S, W>(
        &mut self,
        len: usize,
        from: usize,
        mut sample_at: S,
        mut write: W,
    ) where
        S: FnMut(usize) -> Option<f64>,
        W: FnMut(usize, Option<f64>),
    {
        let requested = from.min(len);
        let (start, mut accumulator) = self.history.begin(len, requested);
        self.last_work_rows = len.saturating_sub(start);
        let mut tail = None;
        let mut before_tail = None;
        for row in start..len {
            let previous = accumulator;
            let value = match sample_at(row) {
                Some(sample) => ema_step(&mut accumulator, sample, self.period.get()),
                None => {
                    accumulator = EmaState::default();
                    None
                }
            };
            self.history.checkpoint(row, accumulator);
            if row >= requested {
                write(row, value);
            }
            if row + 1 == len {
                tail = Some(accumulator);
                before_tail = (row > 0).then_some(previous);
            }
        }
        self.history.finish(len, tail, before_tail);
    }

    /// Heap bytes retained by sparse recursive checkpoints.
    #[must_use]
    pub fn runtime_bytes(&self) -> usize {
        self.history.bytes()
    }

    /// Number of source rows replayed by the most recent rebuild or repair.
    #[must_use]
    pub fn last_work_rows(&self) -> usize {
        self.last_work_rows
    }
}

/// Maximum number of output columns retained by one built-in indicator runtime.
pub const MAX_OUTPUTS: usize = 5;

#[derive(Clone, Debug)]
enum IncrementalKind {
    Adx {
        period: usize,
        state: RecursiveHistory<AdxState>,
    },
    Atr {
        period: usize,
        state: RecursiveHistory<AtrState>,
    },
    Bollinger {
        period: usize,
        deviation: f64,
    },
    Macd {
        fast: usize,
        slow: usize,
        signal: usize,
        state: RecursiveHistory<MacdState>,
    },
    SessionVwap {
        multiplier: f64,
        windows: Option<Vec<SessionWindow>>,
        state: RecursiveHistory<SessionVwapState>,
    },
    Sma {
        period: usize,
    },
    Obv {
        state: RecursiveHistory<ObvState>,
    },
    /// `conversion`, `base` and `span` rows.
    Ichimoku {
        periods: [usize; 3],
    },
    /// Column 0 is the line; column 1 is its direction (`1` up, `-1` down).
    Supertrend {
        period: usize,
        multiplier: f64,
        state: RecursiveHistory<SupertrendState>,
    },
    Wma {
        period: usize,
    },
    Vwma {
        period: usize,
    },
    Mfi {
        period: usize,
    },
    Cci {
        period: usize,
    },
    WilliamsR {
        period: usize,
    },
    Roc {
        period: usize,
    },
    Donchian {
        period: usize,
    },
    Keltner {
        period: usize,
        atr_period: usize,
        multiplier: f64,
        state: RecursiveHistory<KeltnerState>,
    },
    Hma {
        period: usize,
    },
    /// DEMA, or TEMA when `triple` is set.
    Layered {
        period: usize,
        triple: bool,
        state: RecursiveHistory<[EmaState; 3]>,
    },
    /// `period`, `smooth` and `signal` rows.
    Stochastic {
        periods: [usize; 3],
    },
    /// EMA, or RMA when `wilder` is set.
    Ema {
        period: usize,
        wilder: bool,
        state: RecursiveHistory<EmaState>,
    },
    Rsi {
        period: usize,
        state: RecursiveHistory<RsiState>,
    },
    Volume {
        period: usize,
        /// Present when the volume average is exponential; `None` keeps the simple window.
        ema_state: Option<RecursiveHistory<EmaState>>,
    },
}

/// Incremental formula state. Output columns are short-lived transfer buffers: a full rebuild
/// moves them into the engine's canonical output series, and tail updates reuse only tail-sized
/// capacity. Historical formula state is sparse rather than source-row aligned.
#[derive(Clone, Debug)]
pub struct IncrementalState {
    kind: IncrementalKind,
    outputs: [Vec<f64>; MAX_OUTPUTS],
    output_from: [usize; MAX_OUTPUTS],
    output_count: usize,
    last_work_rows: usize,
}

impl IncrementalState {
    fn new(kind: IncrementalKind, output_count: usize) -> Self {
        Self {
            kind,
            outputs: std::array::from_fn(|_| Vec::new()),
            output_from: [0; MAX_OUTPUTS],
            output_count,
            last_work_rows: 0,
        }
    }

    pub fn sma(period: usize) -> Self {
        Self::new(IncrementalKind::Sma { period }, 1)
    }

    pub fn wma(period: usize) -> Self {
        Self::new(IncrementalKind::Wma { period }, 1)
    }

    /// See [`vwma`] for the conventions.
    pub fn vwma(period: usize) -> Self {
        Self::new(IncrementalKind::Vwma { period }, 1)
    }

    /// See [`mfi`] for the conventions.
    pub fn mfi(period: usize) -> Self {
        Self::new(IncrementalKind::Mfi { period }, 1)
    }

    /// See [`cci`] for the conventions.
    pub fn cci(period: usize) -> Self {
        Self::new(IncrementalKind::Cci { period }, 1)
    }

    /// See [`williams_r`] for the conventions.
    pub fn williams_r(period: usize) -> Self {
        Self::new(IncrementalKind::WilliamsR { period }, 1)
    }

    /// See [`roc`] for the conventions.
    pub fn roc(period: usize) -> Self {
        Self::new(IncrementalKind::Roc { period }, 1)
    }

    /// See [`donchian`] for the conventions.
    pub fn donchian(period: usize) -> Self {
        Self::new(IncrementalKind::Donchian { period }, 3)
    }

    /// See [`keltner`] for the conventions.
    pub fn keltner(period: usize, atr_period: usize, multiplier: f64) -> Self {
        Self::new(
            IncrementalKind::Keltner {
                period,
                atr_period,
                multiplier,
                state: RecursiveHistory::new(),
            },
            3,
        )
    }

    /// See [`hma`] for the conventions.
    pub fn hma(period: usize) -> Self {
        Self::new(IncrementalKind::Hma { period }, 1)
    }

    /// See [`dema`] for the conventions.
    pub fn dema(period: usize) -> Self {
        Self::layered(period, false)
    }

    /// See [`tema`] for the conventions.
    pub fn tema(period: usize) -> Self {
        Self::layered(period, true)
    }

    fn layered(period: usize, triple: bool) -> Self {
        Self::new(
            IncrementalKind::Layered {
                period,
                triple,
                state: RecursiveHistory::new(),
            },
            1,
        )
    }

    /// See [`stochastic`] for the conventions.
    pub fn stochastic(period: usize, smooth: usize, signal: usize) -> Self {
        Self::new(
            IncrementalKind::Stochastic {
                periods: [period, smooth, signal],
            },
            2,
        )
    }

    pub fn ema(period: usize) -> Self {
        Self::smoothed(period, false)
    }

    /// See [`rma`] for the conventions.
    pub fn rma(period: usize) -> Self {
        Self::smoothed(period, true)
    }

    fn smoothed(period: usize, wilder: bool) -> Self {
        Self::new(
            IncrementalKind::Ema {
                period,
                wilder,
                state: RecursiveHistory::new(),
            },
            1,
        )
    }

    pub fn bollinger(period: usize, deviation: f64) -> Self {
        Self::new(IncrementalKind::Bollinger { period, deviation }, 3)
    }

    /// See [`session_vwap`] for the window and band conventions.
    pub fn session_vwap(multiplier: f64, windows: Option<Vec<SessionWindow>>) -> Self {
        Self::new(
            IncrementalKind::SessionVwap {
                multiplier,
                windows,
                state: RecursiveHistory::new(),
            },
            3,
        )
    }

    pub fn macd(fast: usize, slow: usize, signal: usize) -> Self {
        Self::new(
            IncrementalKind::Macd {
                fast,
                slow,
                signal,
                state: RecursiveHistory::new(),
            },
            3,
        )
    }

    /// See [`adx`] for the conventions.
    pub fn adx(period: usize) -> Self {
        Self::new(
            IncrementalKind::Adx {
                period,
                state: RecursiveHistory::new(),
            },
            3,
        )
    }

    pub fn atr(period: usize) -> Self {
        Self::new(
            IncrementalKind::Atr {
                period,
                state: RecursiveHistory::new(),
            },
            1,
        )
    }

    pub fn rsi(period: usize) -> Self {
        Self::new(
            IncrementalKind::Rsi {
                period,
                state: RecursiveHistory::new(),
            },
            1,
        )
    }

    /// Volume columns and their moving average, simple or exponential.
    pub fn volume(period: usize, exponential: bool) -> Self {
        Self::new(
            IncrementalKind::Volume {
                period,
                ema_state: exponential.then(RecursiveHistory::new),
            },
            2,
        )
    }

    /// See [`obv`] for the conventions.
    pub fn obv() -> Self {
        let state = RecursiveHistory::new();
        Self::new(IncrementalKind::Obv { state }, 1)
    }

    /// See [`ichimoku`] for the conventions.
    pub fn ichimoku(periods: [usize; 3]) -> Self {
        Self::new(IncrementalKind::Ichimoku { periods }, 5)
    }

    /// See [`supertrend`] for the conventions. The direction is the extra column after the line.
    pub fn supertrend(period: usize, multiplier: f64) -> Self {
        Self::new(
            IncrementalKind::Supertrend {
                period,
                multiplier,
                state: RecursiveHistory::new(),
            },
            1,
        )
    }

    pub fn output_count(&self) -> usize {
        self.output_count
    }

    /// Plotted outputs followed by any per-row column that only styles them.
    pub fn column_count(&self) -> usize {
        self.output_count + usize::from(matches!(self.kind, IncrementalKind::Supertrend { .. }))
    }

    pub fn output(&self, index: usize) -> &[f64] {
        self.outputs
            .get(index)
            .filter(|_| index < self.column_count())
            .map(Vec::as_slice)
            .expect("indicator output index")
    }

    pub fn output_from(&self, index: usize) -> usize {
        *self
            .output_from
            .get(index)
            .filter(|_| index < self.column_count())
            .expect("indicator output index")
    }

    pub fn take_output(&mut self, index: usize) -> Vec<f64> {
        assert!(index < self.column_count(), "indicator output index");
        std::mem::take(&mut self.outputs[index])
    }

    /// Drop historical transfer capacity after the caller has copied a partial repair. Realtime
    /// batches retain up to 64K rows; larger suffix buffers must not become permanent state.
    pub fn release_transfer_capacity(&mut self) {
        const MAX_RETAINED_ROWS: usize = 65_536;
        for output in &mut self.outputs {
            output.clear();
            if output.capacity() > MAX_RETAINED_ROWS {
                output.shrink_to(MAX_RETAINED_ROWS);
            }
        }
    }

    pub fn runtime_bytes(&self) -> usize {
        match &self.kind {
            IncrementalKind::Sma { .. }
            | IncrementalKind::Wma { .. }
            | IncrementalKind::Hma { .. }
            | IncrementalKind::Vwma { .. }
            | IncrementalKind::Mfi { .. }
            | IncrementalKind::Cci { .. }
            | IncrementalKind::WilliamsR { .. }
            | IncrementalKind::Roc { .. }
            | IncrementalKind::Donchian { .. }
            | IncrementalKind::Bollinger { .. }
            | IncrementalKind::Stochastic { .. }
            | IncrementalKind::Ichimoku { .. } => 0,
            IncrementalKind::Ema { state, .. } => state.bytes(),
            IncrementalKind::Layered { state, .. } => state.bytes(),
            IncrementalKind::Adx { state, .. } => state.bytes(),
            IncrementalKind::Obv { state } => state.bytes(),
            IncrementalKind::Atr { state, .. } => state.bytes(),
            IncrementalKind::Supertrend { state, .. } => state.bytes(),
            IncrementalKind::Keltner { state, .. } => state.bytes(),
            IncrementalKind::Rsi { state, .. } => state.bytes(),
            IncrementalKind::Macd { state, .. } => state.bytes(),
            IncrementalKind::SessionVwap { windows, state, .. } => {
                state.bytes()
                    + windows.as_ref().map_or(0, |windows| {
                        windows.capacity() * std::mem::size_of::<SessionWindow>()
                    })
            }
            IncrementalKind::Volume { ema_state, .. } => {
                ema_state.as_ref().map_or(0, RecursiveHistory::bytes)
            }
        }
    }

    pub fn transfer_capacity_bytes(&self) -> usize {
        self.outputs
            .iter()
            .map(|output| output.capacity() * std::mem::size_of::<f64>())
            .sum()
    }

    pub fn last_work_rows(&self) -> usize {
        self.last_work_rows
    }

    pub fn rebuild_from(&mut self, input: IndicatorInput<'_>, from: usize) {
        let n = input
            .close
            .len()
            .min(input.times.len())
            .min(input.high.len())
            .min(input.low.len());
        let requested = from.min(n);
        self.last_work_rows = 0;
        let starts = output_starts(&self.kind);
        let columns = self.column_count();
        for (index, &start) in starts.iter().enumerate().take(columns) {
            self.output_from[index] = requested.max(start).min(n);
            self.outputs[index].clear();
            let rows = n - self.output_from[index];
            if self.outputs[index].capacity() < rows {
                self.outputs[index].reserve(rows);
            }
        }

        match &mut self.kind {
            IncrementalKind::Bollinger { period, deviation } => {
                let start = self.output_from[0];
                self.last_work_rows = n - start;
                for row in start..n {
                    let window = &input.close[row + 1 - *period..=row];
                    for (output, value) in self
                        .outputs
                        .iter_mut()
                        .zip(bollinger_window(window, *deviation))
                    {
                        output.push(value);
                    }
                }
            }
            IncrementalKind::Stochastic { periods } => {
                let start = self.output_from[0];
                self.last_work_rows = n - start;
                let columns = [&input.high[..n], &input.low[..n], &input.close[..n]];
                let [k, d] = stochastic_lines(columns, *periods, start);
                self.outputs[0].extend_from_slice(&k);
                self.outputs[1].extend_from_slice(&d[self.output_from[1] - start..]);
            }
            IncrementalKind::Ichimoku { periods } => {
                // The lagging line starts first, so its start is the first row any line needs.
                let start = self.output_from[4];
                self.last_work_rows = n - start;
                let columns = [&input.high[..n], &input.low[..n], &input.close[..n]];
                for row in start..n {
                    let values = ichimoku_row(columns, row, *periods);
                    for (slot, value) in values.into_iter().enumerate() {
                        if row >= self.output_from[slot] {
                            self.outputs[slot].push(value);
                        }
                    }
                }
            }
            IncrementalKind::Sma { period } => {
                let start = self.output_from[0];
                self.last_work_rows = n - start;
                for row in start..n {
                    let sum = input.close[row + 1 - *period..=row].iter().sum::<f64>();
                    self.outputs[0].push(sum / *period as f64);
                }
            }
            IncrementalKind::Wma { period } => {
                let start = self.output_from[0];
                self.last_work_rows = n - start;
                for row in start..n {
                    self.outputs[0].push(wma_window(&input.close[row + 1 - *period..=row]));
                }
            }
            IncrementalKind::Vwma { period } => {
                let start = self.output_from[0];
                self.last_work_rows = n - start;
                for row in start..n {
                    let window = row + 1 - *period..=row;
                    self.outputs[0].push(vwma_window(
                        &input.close[window.clone()],
                        &input.volume[window],
                    ));
                }
            }
            IncrementalKind::Mfi { period } => {
                let start = self.output_from[0];
                self.last_work_rows = n - start;
                let columns = [
                    &input.high[..n],
                    &input.low[..n],
                    &input.close[..n],
                    &input.volume[..n],
                ];
                for row in start..n {
                    self.outputs[0].push(mfi_window(columns, row, *period));
                }
            }
            IncrementalKind::Cci { period } => {
                let start = self.output_from[0];
                self.last_work_rows = n - start;
                let columns = [&input.high[..n], &input.low[..n], &input.close[..n]];
                for row in start..n {
                    self.outputs[0].push(cci_window(columns, row, *period));
                }
            }
            IncrementalKind::WilliamsR { period } => {
                let start = self.output_from[0];
                self.last_work_rows = n - start;
                let (high, low, close) = (&input.high[..n], &input.low[..n], &input.close[..n]);
                for row in start..n {
                    self.outputs[0].push(raw_stochastic(high, low, close, row, *period) - 100.0);
                }
            }
            IncrementalKind::Roc { period } => {
                let start = self.output_from[0];
                self.last_work_rows = n - start;
                for row in start..n {
                    self.outputs[0].push(roc_at(&input.close[..n], row, *period));
                }
            }
            IncrementalKind::Donchian { period } => {
                let start = self.output_from[0];
                self.last_work_rows = n - start;
                let (high, low) = (&input.high[..n], &input.low[..n]);
                for row in start..n {
                    let bands = donchian_window(high, low, row, *period);
                    for (output, value) in self.outputs.iter_mut().zip(bands) {
                        output.push(value);
                    }
                }
            }
            IncrementalKind::Hma { period } => {
                let start = self.output_from[0];
                self.last_work_rows = n - start;
                if *period > 0 {
                    let line = hma_line(&input.close[..n], *period, start);
                    self.outputs[0].extend_from_slice(&line);
                }
            }
            IncrementalKind::Ema {
                period,
                wilder,
                state,
            } => {
                let step = if *wilder { rma_step } else { ema_step };
                self.last_work_rows = state.repair_line(
                    &input.close[..n],
                    requested,
                    self.output_from[0],
                    &mut self.outputs[0],
                    |s, v| step(s, v, *period),
                );
            }
            IncrementalKind::Layered {
                period,
                triple,
                state,
            } => {
                self.last_work_rows = state.repair_line(
                    &input.close[..n],
                    requested,
                    self.output_from[0],
                    &mut self.outputs[0],
                    |s, v| layered_step(s, v, *period, *triple),
                );
            }
            IncrementalKind::Macd {
                fast,
                slow,
                signal,
                state,
            } => {
                self.last_work_rows =
                    state.repair(&input.close[..n], requested, |s, row, close| {
                        let short = ema_step(&mut s.fast, close, *fast);
                        let long = ema_step(&mut s.slow, close, *slow);
                        let line = short.zip(long).map_or(f64::NAN, |(a, b)| a - b);
                        let average = ema_step(&mut s.signal, line, *signal).unwrap_or(f64::NAN);
                        if row >= self.output_from[0] {
                            self.outputs[0].push(line);
                        }
                        if row >= self.output_from[1] {
                            self.outputs[1].push(average);
                            self.outputs[2].push(line - average);
                        }
                    });
            }
            IncrementalKind::SessionVwap {
                multiplier,
                windows,
                state,
            } => {
                self.last_work_rows =
                    state.repair(&input.close[..n], requested, |s, row, price| {
                        let value = s.step(
                            input.times[row],
                            price,
                            input.volume.get(row).copied().unwrap_or(0.0),
                            *multiplier,
                            windows.as_deref(),
                        );
                        if row >= self.output_from[0] {
                            let [mean, upper, lower] = value.unwrap_or([f64::NAN; 3]);
                            let banded = *multiplier > 0.0;
                            self.outputs[0].push(mean);
                            self.outputs[1].push(if banded { upper } else { f64::NAN });
                            self.outputs[2].push(if banded { lower } else { f64::NAN });
                        }
                    });
            }
            IncrementalKind::Obv { state } => {
                self.last_work_rows =
                    state.repair(&input.close[..n], requested, |s, row, close| {
                        let volume = input.volume.get(row).copied().unwrap_or(0.0);
                        let value = s.step(close, volume);
                        if row >= self.output_from[0] {
                            self.outputs[0].push(value.unwrap_or(f64::NAN));
                        }
                    });
            }
            IncrementalKind::Adx { period, state } => {
                self.last_work_rows =
                    state.repair(&input.close[..n], requested, |s, row, close| {
                        let values = s.step(input.high[row], input.low[row], close, *period);
                        for (slot, value) in values.into_iter().enumerate() {
                            if row >= self.output_from[slot] {
                                self.outputs[slot].push(value);
                            }
                        }
                    });
            }
            IncrementalKind::Atr { period, state } => {
                self.last_work_rows =
                    state.repair(&input.close[..n], requested, |s, row, close| {
                        let value = s.step(input.high[row], input.low[row], close, *period);
                        if row >= self.output_from[0] {
                            self.outputs[0].push(value.unwrap_or(f64::NAN));
                        }
                    });
            }
            IncrementalKind::Keltner {
                period,
                atr_period,
                multiplier,
                state,
            } => {
                self.last_work_rows =
                    state.repair(&input.close[..n], requested, |s, row, close| {
                        let bar = [input.high[row], input.low[row], close];
                        let bands = s.step(bar, *period, *atr_period, *multiplier);
                        for (output, value) in bands.into_iter().enumerate() {
                            if row >= self.output_from[output] {
                                self.outputs[output].push(value);
                            }
                        }
                    });
            }
            IncrementalKind::Supertrend {
                period,
                multiplier,
                state,
            } => {
                let start = self.output_from[0];
                self.last_work_rows =
                    state.repair(&input.close[..n], requested, |s, row, close| {
                        let bar = [input.high[row], input.low[row], close];
                        let value = s.step(bar, *period, *multiplier);
                        if row >= start {
                            let (line, up) = value.map_or((f64::NAN, f64::NAN), |(line, up)| {
                                (line, if up { 1.0 } else { -1.0 })
                            });
                            self.outputs[0].push(line);
                            self.outputs[1].push(up);
                        }
                    });
            }
            IncrementalKind::Rsi { period, state } => {
                self.last_work_rows = state.repair_line(
                    &input.close[..n],
                    requested,
                    self.output_from[0],
                    &mut self.outputs[0],
                    |s, v| s.step(v, *period),
                );
            }
            IncrementalKind::Volume { period, ema_state } => {
                let volume = input.volume;
                let volume_start = self.output_from[0];
                let average_start = self.output_from[1];
                let column = |row: usize| {
                    if input.close[row].is_finite() {
                        volume.get(row).copied().unwrap_or(0.0).max(0.0)
                    } else {
                        f64::NAN
                    }
                };
                for row in volume_start..n {
                    self.outputs[0].push(column(row));
                }
                if let Some(state) = ema_state {
                    let (start, mut accumulator) = state.begin(n, requested);
                    self.last_work_rows = n.saturating_sub(volume_start.min(start));
                    let mut tail = None;
                    let mut before_tail = None;
                    for row in start..n {
                        let previous = accumulator;
                        let value = ema_step(&mut accumulator, column(row), *period);
                        state.checkpoint(row, accumulator);
                        if row >= average_start {
                            self.outputs[1].push(value.unwrap_or(f64::NAN));
                        }
                        if row + 1 == n {
                            tail = Some(accumulator);
                            before_tail = (row > 0).then_some(previous);
                        }
                    }
                    state.finish(n, tail, before_tail);
                } else {
                    self.last_work_rows = n.saturating_sub(volume_start.min(average_start));
                    for row in average_start..n {
                        let window = &volume[row + 1 - *period..=row];
                        self.outputs[1].push(
                            if input.close[row + 1 - *period..=row]
                                .iter()
                                .all(|v| v.is_finite())
                            {
                                window.iter().map(|value| value.max(0.0)).sum::<f64>()
                                    / *period as f64
                            } else {
                                f64::NAN
                            },
                        );
                    }
                }
            }
        }
    }
}

fn output_starts(kind: &IncrementalKind) -> [usize; MAX_OUTPUTS] {
    match kind {
        IncrementalKind::Sma { period }
        | IncrementalKind::Wma { period }
        | IncrementalKind::Vwma { period }
        | IncrementalKind::Ema { period, .. }
        | IncrementalKind::Atr { period, .. }
        | IncrementalKind::Cci { period }
        | IncrementalKind::WilliamsR { period } => [period.saturating_sub(1), 0, 0, 0, 0],
        IncrementalKind::Obv { .. } => [0; MAX_OUTPUTS],
        // The first money flow needs the bar before it.
        IncrementalKind::Mfi { period } => [*period, 0, 0, 0, 0],
        IncrementalKind::Roc { period } => [*period, 0, 0, 0, 0],
        IncrementalKind::Ichimoku {
            periods: [conversion, base, span],
        } => {
            let start = |period: usize| period.checked_sub(1).unwrap_or(usize::MAX);
            let (conversion, base) = (start(*conversion), start(*base));
            [conversion.max(base), start(*span), conversion, base, 0]
        }
        IncrementalKind::Keltner {
            period, atr_period, ..
        } => {
            // The middle line needs only its average; the bands also wait for the ATR.
            let middle = period.checked_sub(1).unwrap_or(usize::MAX);
            let bands = atr_period
                .checked_sub(1)
                .map_or(usize::MAX, |atr| atr.max(middle));
            [bands, middle, bands, 0, 0]
        }
        IncrementalKind::Supertrend { period, .. } => {
            let start = period.checked_sub(1).unwrap_or(usize::MAX);
            [start, start, 0, 0, 0]
        }
        IncrementalKind::Hma { period } => {
            let start = hma_warm_up_bars(*period)
                .checked_sub(1)
                .unwrap_or(usize::MAX);
            [start, 0, 0, 0, 0]
        }
        IncrementalKind::Layered { period, triple, .. } => {
            let start = period.checked_sub(1).map_or(usize::MAX, |last| {
                last.saturating_mul(2 + usize::from(*triple))
            });
            [start, 0, 0, 0, 0]
        }
        IncrementalKind::Bollinger { period, .. } | IncrementalKind::Donchian { period } => {
            let start = period.checked_sub(1).unwrap_or(usize::MAX);
            [start, start, start, 0, 0]
        }
        IncrementalKind::Macd { slow, signal, .. } => {
            let line = slow.saturating_sub(1);
            let average = line.saturating_add(signal.saturating_sub(1));
            [line, average, average, 0, 0]
        }
        IncrementalKind::Rsi { period, .. } => [*period, 0, 0, 0, 0],
        IncrementalKind::Adx { period, .. } => {
            let Some(last) = period.checked_sub(1) else {
                return [usize::MAX, usize::MAX, usize::MAX, 0, 0];
            };
            [period.saturating_add(last), *period, *period, 0, 0]
        }
        IncrementalKind::Stochastic {
            periods: [period, smooth, signal],
        } => {
            // A zero period never fills its window, matching `stochastic`.
            if *period == 0 || *smooth == 0 || *signal == 0 {
                return [usize::MAX, usize::MAX, 0, 0, 0];
            }
            let k = period.saturating_add(smooth - 1) - 1;
            [k, k.saturating_add(signal - 1), 0, 0, 0]
        }
        IncrementalKind::SessionVwap { .. } => [0; MAX_OUTPUTS],
        IncrementalKind::Volume { period, .. } => [0, period.saturating_sub(1), 0, 0, 0],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    mod live_work;
    mod window_exactness;

    #[test]
    fn sma_has_a_warmup_window() {
        assert_eq!(
            sma(&[1.0, 2.0, 3.0, 4.0], 3),
            vec![None, None, Some(2.0), Some(3.0)]
        );
    }

    #[test]
    fn bollinger_uses_population_variance_and_recovers_after_gaps() {
        // The first eight samples have mean 5 and population variance 4.
        let bands = bollinger(&[2., 4., 4., 4., 5., 5., 7., 9.], 8, 1.5);
        for (line, expected) in bands.iter().zip([8., 5., 2.]) {
            assert!(line[..7].iter().all(Option::is_none));
            assert!((line[7].unwrap() - expected).abs() < 1e-10);
        }
        let base = 1e12;
        let bands = bollinger(&[base - 1., base + 1., f64::NAN, 3., 3.], 2, 2.);
        for (line, expected) in bands.iter().zip([base + 2., base, base - 2.]) {
            assert_eq!(line, &[None, Some(expected), None, None, Some(3.)]);
        }
    }

    #[test]
    fn macd_signal_is_seeded_from_valid_differences_only() {
        let [line, signal, histogram] = macd(&[1., 2., 3., f64::NAN, 5., 4.], 2, 3, 2);
        for (actual, reference) in [
            (
                line,
                [None, None, Some(0.5), None, Some(2. / 3.), Some(11. / 36.)],
            ),
            (
                signal,
                [None, None, None, None, Some(7. / 12.), Some(43. / 108.)],
            ),
            (
                histogram,
                [None, None, None, None, Some(1. / 12.), Some(-5. / 54.)],
            ),
        ] {
            for (value, expected) in actual.into_iter().zip(reference) {
                assert_eq!(value.is_some(), expected.is_some());
                if let Some(expected) = expected {
                    assert!(
                        (value.unwrap() - expected).abs() < 1e-10,
                        "{value:?} vs {expected}"
                    );
                }
            }
        }
    }

    #[test]
    fn weighted_vwap_preserves_small_spreads_and_ignores_untraded_rows() {
        let mut state = VwapState::default();
        let base = 1e12;
        assert_eq!(state.step(base, 0., 2.), None);
        assert_eq!(state.step(base, 1., 2.), Some([base; 3]));
        assert_eq!(state.step(base + 100., -1., 2.), None);
        assert_eq!(state.step(f64::NAN, 2., 2.), None);
        let mean = base + 1.5;
        let width = 3_f64.sqrt();
        assert_eq!(
            state.step(base + 2., 3., 2.),
            Some([mean, mean + width, mean - width])
        );
        // Weights 1, 3, 2 at offsets 0, 2, 3 give mean 2 and variance 1.
        assert_eq!(
            state.step(base + 3., 2., 1.),
            Some([base + 2., base + 3., base + 1.])
        );
    }

    #[test]
    fn session_vwap_resets_by_window_and_repairs_like_a_full_pass() {
        let window = |start, end, session| SessionWindow {
            start,
            end,
            session,
        };
        // One split session, a closed lunch row, then a session whose first row is untraded.
        let windows = [window(0, 20, 1), window(30, 50, 1), window(50, 90, 2)];
        let times = [0, 10, 20, 30, 50, 60, 70, 90];
        let price = [10., 14., 1000., 12., 500., 20., 24., 7.];
        let volume = [1., 3., 5., 4., 0., 2., 2., 1.];
        let [vwap, upper, lower] = session_vwap(&times, &price, &volume, 1.0, Some(&windows));
        let expected = [
            Some(10.),
            Some(13.),
            None,
            Some(12.5),
            None,
            Some(20.),
            Some(22.),
            None,
        ];
        assert_eq!(vwap, expected);
        // Prices 10 and 14 with weights 1 and 3 have variance 3.
        assert_eq!(upper[1], Some(13. + 3_f64.sqrt()));
        assert_eq!(lower[1], Some(13. - 3_f64.sqrt()));
        assert_eq!((upper[6], lower[6]), (Some(24.), Some(20.)));
        let bare = session_vwap(&times, &price, &volume, 0.0, Some(&windows));
        assert_eq!(bare[0], expected);
        assert!(bare[1].iter().chain(&bare[2]).all(Option::is_none));
        // Without windows the sums restart at 00:00 UTC.
        let days = session_vwap(&[86_399, 86_400], &[10., 30.], &[1., 1.], 1.0, None);
        assert_eq!(days[0], [Some(10.), Some(30.)]);

        let rows = 3_000;
        let times = (0..rows as i64).map(|row| row * 600).collect::<Vec<_>>();
        let mut price = (0..rows)
            .map(|row| 100. + (row % 17) as f64)
            .collect::<Vec<_>>();
        let volume = (0..rows).map(|row| (row % 5) as f64).collect::<Vec<_>>();
        let mut state = IncrementalState::session_vwap(2.0, None);
        fn input<'a>(times: &'a [i64], price: &'a [f64], volume: &'a [f64]) -> IndicatorInput<'a> {
            IndicatorInput {
                times,
                open: price,
                high: price,
                low: price,
                close: price,
                volume,
            }
        }
        state.rebuild_from(input(&times, &price, &volume), 0);
        for from in [rows - 1, 1_500] {
            price[from] += 50.;
            state.rebuild_from(input(&times, &price, &volume), from);
            let full = session_vwap(&times, &price, &volume, 2.0, None);
            for (slot, line) in full.iter().enumerate() {
                for (value, expected) in state.output(slot).iter().zip(&line[from..]) {
                    assert_eq!(value.to_bits(), expected.unwrap_or(f64::NAN).to_bits());
                }
            }
        }
        assert!(state.last_work_rows() < rows);
    }

    #[test]
    fn stochastic_smooths_raw_positions_and_reads_flat_and_gapped_windows() {
        let high = [10., 12., 14., 13., 15.];
        let low = [8., 9., 11., 10., 12.];
        let close = [9., 11., 13., 11., 15.];
        // Raw positions from row 2 are 500/6, 40 and 100.
        let [k, d] = stochastic(&high, &low, &close, 3, 2, 2);
        let first = (500. / 6. + 40.) / 2.;
        assert_eq!(k[..3], [None; 3]);
        assert!((k[3].unwrap() - first).abs() < 1e-10);
        assert_eq!(k[4], Some(70.));
        assert_eq!(d[..4], [None; 4]);
        assert!((d[4].unwrap() - (first + 70.) / 2.).abs() < 1e-10);

        let [flat, _] = stochastic(&[5.; 3], &[5.; 3], &[5.; 3], 2, 1, 1);
        assert_eq!(flat, [None, Some(50.), Some(50.)]);
        let gapped = [9., f64::NAN, 13., 11., 15.];
        let [k, _] = stochastic(&high, &low, &gapped, 2, 1, 1);
        assert_eq!(k[..3], [None; 3]);
        assert_eq!(k[3], Some(25.));
        assert!(
            stochastic(&high, &low, &close, 0, 1, 1)[0]
                .iter()
                .all(Option::is_none)
        );

        let rows = 2_000;
        let close = (0..rows)
            .map(|row| 100. + (row % 23) as f64)
            .collect::<Vec<_>>();
        let mut high = close.iter().map(|value| value + 2.).collect::<Vec<_>>();
        let low = close.iter().map(|value| value - 3.).collect::<Vec<_>>();
        let times = (0..rows as i64).collect::<Vec<_>>();
        let input = IndicatorInput {
            times: &times,
            open: &close,
            high: &high,
            low: &low,
            close: &close,
            volume: &[],
        };
        for [period, smooth, signal] in [[0, 3, 3], [14, 0, 3], [14, 3, 0]] {
            let mut empty = IncrementalState::stochastic(period, smooth, signal);
            empty.rebuild_from(input, 0);
            assert!(empty.output(0).is_empty() && empty.output(1).is_empty());
        }
        let mut state = IncrementalState::stochastic(14, 3, 3);
        for from in [0, rows - 1, 700] {
            high[from] += 9.;
            state.rebuild_from(
                IndicatorInput {
                    times: &times,
                    open: &close,
                    high: &high,
                    low: &low,
                    close: &close,
                    volume: &[],
                },
                from,
            );
            let full = stochastic(&high, &low, &close, 14, 3, 3);
            for (slot, line) in full.iter().enumerate() {
                let start = state.output_from(slot);
                assert_eq!(state.output(slot).len(), rows - start);
                for (value, expected) in state.output(slot).iter().zip(&line[start..]) {
                    assert_eq!(Some(value.to_bits()), expected.map(f64::to_bits));
                }
            }
        }
    }

    #[test]
    fn adx_follows_wilder_seeding_and_repairs_match_a_full_run() {
        let high = [10., 12., 11., 13., 14.];
        let low = [8., 9., 7., 10., 11.];
        let close = [9., 11., 8., 12., 13.];
        let expected = [
            [None, None, None, Some(25.), Some(275. / 6.)],
            [
                None,
                None,
                Some(200. / 7.),
                Some(600. / 17.),
                Some(1000. / 29.),
            ],
            [
                None,
                None,
                Some(200. / 7.),
                Some(200. / 17.),
                Some(200. / 29.),
            ],
        ];
        for (line, expected) in adx(&high, &low, &close, 2).iter().zip(expected) {
            assert_eq!(line.len(), expected.len());
            for (value, expected) in line.iter().zip(expected) {
                assert_eq!(value.is_some(), expected.is_some());
                assert!((value.unwrap_or(0.) - expected.unwrap_or(0.)).abs() < 1e-10);
            }
        }
        // A flat market has no range or direction, and a zero period produces nothing.
        assert_eq!(adx(&[5.; 3], &[5.; 3], &[5.; 3], 1)[0][2], Some(0.));
        assert!(
            adx(&high, &low, &close, 0)
                .iter()
                .flatten()
                .all(Option::is_none)
        );

        let rows = 3_000;
        let close = (0..rows)
            .map(|row| 100. + (row % 23) as f64)
            .collect::<Vec<_>>();
        let mut high = close.iter().map(|value| value + 2.).collect::<Vec<_>>();
        let low = close.iter().map(|value| value - 3.).collect::<Vec<_>>();
        let times = (0..rows as i64).collect::<Vec<_>>();
        let mut state = IncrementalState::adx(14);
        for from in [0, rows - 1, 1_500] {
            high[from] += 9.;
            state.rebuild_from(
                IndicatorInput {
                    times: &times,
                    open: &close,
                    high: &high,
                    low: &low,
                    close: &close,
                    volume: &[],
                },
                from,
            );
            for (slot, line) in adx(&high, &low, &close, 14).iter().enumerate() {
                let start = state.output_from(slot);
                assert_eq!(state.output(slot).len(), rows - start);
                for (value, expected) in state.output(slot).iter().zip(&line[start..]) {
                    assert_eq!(Some(value.to_bits()), expected.map(f64::to_bits));
                }
            }
        }
    }

    #[test]
    fn vwma_weights_by_volume_and_repairs_match_a_full_run() {
        let values = [1., 2., 4., 7., 11.];
        let volumes = [1., 3., 1., 2., 2.];
        let out = vwma(&values, &volumes, 2);
        assert_eq!(out, [None, Some(1.75), Some(2.5), Some(6.), Some(9.)]);
        // No traded volume, or a price gap, leaves the window blank.
        let quiet = vwma(&values, &[0., 0., -5., f64::NAN, 2.], 2);
        assert_eq!(quiet, [None, None, None, None, Some(11.)]);
        assert_eq!(vwma(&[1., f64::NAN], &[1., 0.], 2), [None, None]);
        assert!(vwma(&values, &volumes, 0).iter().all(Option::is_none));

        let rows = 500;
        let mut close = (0..rows)
            .map(|row| 100. + (row % 23) as f64)
            .collect::<Vec<_>>();
        let volume = (0..rows).map(|row| (row % 7) as f64).collect::<Vec<_>>();
        let times = (0..rows as i64).collect::<Vec<_>>();
        let mut state = IncrementalState::vwma(14);
        for from in [0, rows - 1, 250] {
            close[from] += 9.;
            state.rebuild_from(
                IndicatorInput {
                    times: &times,
                    open: &close,
                    high: &close,
                    low: &close,
                    close: &close,
                    volume: &volume,
                },
                from,
            );
            let start = state.output_from(0);
            assert_eq!(state.output(0).len(), rows - start);
            let full = vwma(&close, &volume, 14);
            for (value, expected) in state.output(0).iter().zip(&full[start..]) {
                assert_eq!(Some(value.to_bits()), expected.map(f64::to_bits));
            }
        }
    }

    #[test]
    fn wma_weights_the_newest_row_most_and_repairs_match_a_full_run() {
        let values = [1., 2., 3., 5., f64::NAN, 6., 9.];
        let out = wma(&values, 3);
        // Weights 1, 2, 3 over a sum of 6.
        assert_eq!(out[..4], [None, None, Some(14. / 6.), Some(23. / 6.)]);
        assert_eq!(out[4..], [None; 3]);
        assert_eq!(wma(&values, 2)[6], Some(8.));
        assert!(wma(&values, 0).iter().all(Option::is_none));

        let rows = 500;
        let mut close = (0..rows)
            .map(|row| 100. + (row % 23) as f64)
            .collect::<Vec<_>>();
        let times = (0..rows as i64).collect::<Vec<_>>();
        let mut state = IncrementalState::wma(14);
        for from in [0, rows - 1, 250] {
            close[from] += 9.;
            state.rebuild_from(
                IndicatorInput {
                    times: &times,
                    open: &close,
                    high: &close,
                    low: &close,
                    close: &close,
                    volume: &[],
                },
                from,
            );
            let start = state.output_from(0);
            assert_eq!(state.output(0).len(), rows - start);
            for (value, expected) in state.output(0).iter().zip(&wma(&close, 14)[start..]) {
                assert_eq!(Some(value.to_bits()), expected.map(f64::to_bits));
            }
        }
    }

    #[test]
    fn tema_seeds_three_layers_and_repairs_match_a_full_run() {
        let values = [1., 2., 4., f64::NAN, 7., 11., 16.];
        // Period 2 layers give TEMA 185/27 on the fourth sample.
        let out = tema(&values, 2);
        assert_eq!(out[..4], [None; 4]);
        for (row, expected) in [(4, 185. / 27.), (5, 2656. / 243.), (6, 11641. / 729.)] {
            assert!((out[row].unwrap() - expected).abs() < 1e-10);
        }
        assert!(tema(&values, 0).iter().all(Option::is_none));

        let rows = 3_000;
        let mut close = (0..rows)
            .map(|row| 100. + (row % 23) as f64)
            .collect::<Vec<_>>();
        let times = (0..rows as i64).collect::<Vec<_>>();
        let mut state = IncrementalState::tema(14);
        for from in [0, rows - 1, 1_500] {
            close[from] += 9.;
            state.rebuild_from(
                IndicatorInput {
                    times: &times,
                    open: &close,
                    high: &close,
                    low: &close,
                    close: &close,
                    volume: &[],
                },
                from,
            );
            let start = state.output_from(0);
            assert_eq!(state.output(0).len(), rows - start);
            for (value, expected) in state.output(0).iter().zip(&tema(&close, 14)[start..]) {
                assert_eq!(Some(value.to_bits()), expected.map(f64::to_bits));
            }
        }
    }

    #[test]
    fn dema_seeds_each_layer_in_turn_and_repairs_match_a_full_run() {
        let values = [1., 2., 4., f64::NAN, 7., 11.];
        // Period 2: EMA is 3/2, 19/6, 103/18, 499/54 and EMA of that is 7/3, 124/27, 623/81.
        let out = dema(&values, 2);
        assert_eq!(out[..2], [None; 2]);
        assert_eq!(out[3], None);
        for (row, expected) in [(2, 4.), (4, 185. / 27.), (5, 874. / 81.)] {
            assert!((out[row].unwrap() - expected).abs() < 1e-10);
        }
        assert!(dema(&values, 0).iter().all(Option::is_none));

        let rows = 3_000;
        let mut close = (0..rows)
            .map(|row| 100. + (row % 23) as f64)
            .collect::<Vec<_>>();
        let times = (0..rows as i64).collect::<Vec<_>>();
        let mut state = IncrementalState::dema(14);
        for from in [0, rows - 1, 1_500] {
            close[from] += 9.;
            state.rebuild_from(
                IndicatorInput {
                    times: &times,
                    open: &close,
                    high: &close,
                    low: &close,
                    close: &close,
                    volume: &[],
                },
                from,
            );
            let start = state.output_from(0);
            assert_eq!(state.output(0).len(), rows - start);
            for (value, expected) in state.output(0).iter().zip(&dema(&close, 14)[start..]) {
                assert_eq!(Some(value.to_bits()), expected.map(f64::to_bits));
            }
        }
    }

    #[test]
    fn hma_combines_half_and_full_windows_and_repairs_match_a_full_run() {
        let values = [1., 2., 4., 7., 11., 16.];
        // Period 4 smooths 2 * WMA(2) - WMA(4) = [7.5, 71/6, 103/6] over two rows.
        let out = hma(&values, 4);
        assert_eq!(out[..4], [None; 4]);
        for (value, expected) in out[4..].iter().zip([187. / 18., 277. / 18.]) {
            assert!((value.unwrap() - expected).abs() < 1e-10);
        }
        assert_eq!(hma(&values, 1)[5], Some(16.));
        assert!(hma(&values, 0).iter().all(Option::is_none));
        assert!(
            hma(&[1., 2., f64::NAN, 4., 5.], 4)
                .iter()
                .all(Option::is_none)
        );

        let rows = 500;
        let mut close = (0..rows)
            .map(|row| 100. + (row % 23) as f64)
            .collect::<Vec<_>>();
        let times = (0..rows as i64).collect::<Vec<_>>();
        let mut state = IncrementalState::hma(14);
        for from in [0, rows - 1, 250] {
            close[from] += 9.;
            state.rebuild_from(
                IndicatorInput {
                    times: &times,
                    open: &close,
                    high: &close,
                    low: &close,
                    close: &close,
                    volume: &[],
                },
                from,
            );
            let start = state.output_from(0);
            assert_eq!(state.output(0).len(), rows - start);
            for (value, expected) in state.output(0).iter().zip(&hma(&close, 14)[start..]) {
                assert_eq!(Some(value.to_bits()), expected.map(f64::to_bits));
            }
        }
    }

    #[test]
    fn rma_seeds_with_the_mean_and_repairs_match_a_full_run() {
        let values = [1., 2., 6., f64::NAN, 9., 3.];
        // Seed (1 + 2 + 6) / 3 = 3, then move a third of the way to each new value.
        let expected = [None, None, Some(3.), None, Some(5.), Some(5. - 2. / 3.)];
        let actual = rma(&values, 3);
        assert_eq!(actual.len(), expected.len());
        for (value, expected) in actual.into_iter().zip(expected) {
            assert_eq!(value.is_some(), expected.is_some());
            assert!((value.unwrap_or(0.) - expected.unwrap_or(0.)).abs() < 1e-10);
        }
        assert!(rma(&values, 0).iter().all(Option::is_none));

        let rows = 3_000;
        let mut close = (0..rows)
            .map(|row| 100. + (row % 23) as f64)
            .collect::<Vec<_>>();
        let times = (0..rows as i64).collect::<Vec<_>>();
        let mut state = IncrementalState::rma(14);
        for from in [0, rows - 1, 1_500] {
            close[from] += 9.;
            state.rebuild_from(
                IndicatorInput {
                    times: &times,
                    open: &close,
                    high: &close,
                    low: &close,
                    close: &close,
                    volume: &[],
                },
                from,
            );
            let start = state.output_from(0);
            assert_eq!(state.output(0).len(), rows - start);
            for (value, expected) in state.output(0).iter().zip(&rma(&close, 14)[start..]) {
                assert_eq!(Some(value.to_bits()), expected.map(f64::to_bits));
            }
        }
    }

    #[test]
    fn mfi_splits_money_flow_by_typical_price_and_repairs_match_a_full_run() {
        // Typical prices 10, 12, 11, 11, 15 and a gap. High, low and close share one column.
        let price = [10., 12., 11., 11., 15., f64::NAN];
        let volume = [100., 50., 30., 20., -4., 10.];
        let values = mfi(&price, &price, &price, &volume, 2);
        // Row 2 weighs 600 rising against 330 falling; row 3's flat bar moves nothing.
        assert_eq!(values[..2], [None, None]);
        assert!((values[2].unwrap() - 100. * 600. / 930.).abs() < 1e-10);
        assert_eq!(values[3], Some(0.));
        // Negative volume leaves the last window without money flow.
        assert_eq!(values[4..], [None, None]);
        assert!(
            mfi(&price, &price, &price, &volume, 0)
                .iter()
                .all(Option::is_none)
        );

        let rows = 300;
        let mut close = (0..rows)
            .map(|row| 100. + (row % 23) as f64)
            .collect::<Vec<_>>();
        let volume = (0..rows).map(|row| (row % 7) as f64).collect::<Vec<_>>();
        let times = (0..rows as i64).collect::<Vec<_>>();
        let mut state = IncrementalState::mfi(14);
        for from in [0, rows - 1, 150] {
            close[from] += 9.;
            state.rebuild_from(
                IndicatorInput {
                    times: &times,
                    open: &close,
                    high: &close,
                    low: &close,
                    close: &close,
                    volume: &volume,
                },
                from,
            );
            let full = mfi(&close, &close, &close, &volume, 14);
            let start = state.output_from(0);
            assert_eq!(state.output(0).len(), rows - start);
            for (value, expected) in state.output(0).iter().zip(&full[start..]) {
                assert_eq!(Some(value.to_bits()), expected.map(f64::to_bits));
            }
        }
    }

    #[test]
    fn cci_scales_by_mean_deviation_and_repairs_match_a_full_run() {
        let price = [1., 2., 3., 6., 6., 6., f64::NAN];
        let values = cci(&price, &price, &price, 3);
        assert_eq!(values[..2], [None, None]);
        for (row, expected) in [(2, 100.), (3, 100.), (4, 50.), (5, 0.)] {
            assert!((values[row].unwrap() - expected).abs() < 1e-10, "{row}");
        }
        assert_eq!(values[6], None);
        assert!(cci(&price, &price, &price, 0).iter().all(Option::is_none));

        let rows = 300;
        let mut close = (0..rows)
            .map(|row| 100. + (row % 23) as f64)
            .collect::<Vec<_>>();
        let times = (0..rows as i64).collect::<Vec<_>>();
        let mut state = IncrementalState::cci(20);
        for from in [0, rows - 1, 150] {
            close[from] += 9.;
            state.rebuild_from(
                IndicatorInput {
                    times: &times,
                    open: &close,
                    high: &close,
                    low: &close,
                    close: &close,
                    volume: &[],
                },
                from,
            );
            let full = cci(&close, &close, &close, 20);
            let start = state.output_from(0);
            assert_eq!(state.output(0).len(), rows - start);
            for (value, expected) in state.output(0).iter().zip(&full[start..]) {
                assert_eq!(Some(value.to_bits()), expected.map(f64::to_bits));
            }
        }
    }

    #[test]
    fn williams_r_places_the_close_in_its_range_and_repairs_match_a_full_run() {
        let high = [10., 12., 11., 15., 7., 7., 7.];
        let low = [8., 9., 7., 10., 7., 7., 7.];
        let close = [9., 12., 8., 15., 7., 7., f64::NAN];
        let values = williams_r(&high, &low, &close, 2);
        assert_eq!(values[0], None);
        for (row, expected) in [(1, 0.), (2, -80.), (3, 0.), (4, -100.), (5, -50.)] {
            assert!((values[row].unwrap() - expected).abs() < 1e-10, "{row}");
        }
        assert_eq!(values[6], None);
        assert!(
            williams_r(&high, &low, &close, 0)
                .iter()
                .all(Option::is_none)
        );

        let rows = 300;
        let mut close = (0..rows)
            .map(|row| 100. + (row % 23) as f64)
            .collect::<Vec<_>>();
        let times = (0..rows as i64).collect::<Vec<_>>();
        let mut state = IncrementalState::williams_r(14);
        for from in [0, rows - 1, 150] {
            close[from] += 9.;
            state.rebuild_from(
                IndicatorInput {
                    times: &times,
                    open: &close,
                    high: &close,
                    low: &close,
                    close: &close,
                    volume: &[],
                },
                from,
            );
            let full = williams_r(&close, &close, &close, 14);
            let start = state.output_from(0);
            assert_eq!(state.output(0).len(), rows - start);
            for (value, expected) in state.output(0).iter().zip(&full[start..]) {
                assert_eq!(Some(value.to_bits()), expected.map(f64::to_bits));
            }
        }
    }

    #[test]
    fn roc_compares_with_the_earlier_row_and_repairs_match_a_full_run() {
        let values = roc(&[10., 12., 0., 9., 5., f64::NAN, 6.], 2);
        assert_eq!(values[..2], [None, None]);
        assert_eq!(values[2], Some(-100.));
        assert_eq!(values[3], Some(-25.));
        // A zero base and a missing value are blank; row 6 compares with row 4.
        assert_eq!(values[4..6], [None, None]);
        assert!((values[6].unwrap() - 20.).abs() < 1e-10);
        assert!(roc(&[1., 2.], 0).iter().all(Option::is_none));

        let rows = 300;
        let mut close = (0..rows)
            .map(|row| 100. + (row % 23) as f64)
            .collect::<Vec<_>>();
        let times = (0..rows as i64).collect::<Vec<_>>();
        let mut state = IncrementalState::roc(14);
        for from in [0, rows - 1, 150] {
            close[from] += 9.;
            state.rebuild_from(
                IndicatorInput {
                    times: &times,
                    open: &close,
                    high: &close,
                    low: &close,
                    close: &close,
                    volume: &[],
                },
                from,
            );
            let full = roc(&close, 14);
            let start = state.output_from(0);
            assert_eq!(state.output(0).len(), rows - start);
            for (value, expected) in state.output(0).iter().zip(&full[start..]) {
                assert_eq!(Some(value.to_bits()), expected.map(f64::to_bits));
            }
        }
    }

    #[test]
    fn donchian_tracks_window_extremes_and_repairs_match_a_full_run() {
        let high = [10., 12., 11., 15., 9., f64::NAN];
        let low = [8., 9., 7., 10., 6., 5.];
        let [upper, middle, lower] = donchian(&high, &low, 3);
        assert_eq!(upper, [None, None, Some(12.), Some(15.), Some(15.), None]);
        assert_eq!(middle, [None, None, Some(9.5), Some(11.), Some(10.5), None]);
        assert_eq!(lower, [None, None, Some(7.), Some(7.), Some(6.), None]);
        assert!(donchian(&high, &low, 0)[0].iter().all(Option::is_none));

        let rows = 300;
        let mut close = (0..rows)
            .map(|row| 100. + (row % 23) as f64)
            .collect::<Vec<_>>();
        let times = (0..rows as i64).collect::<Vec<_>>();
        let mut state = IncrementalState::donchian(20);
        for from in [0, rows - 1, 150] {
            close[from] += 9.;
            state.rebuild_from(
                IndicatorInput {
                    times: &times,
                    open: &close,
                    high: &close,
                    low: &close,
                    close: &close,
                    volume: &[],
                },
                from,
            );
            let full = donchian(&close, &close, 20);
            for (output, column) in full.iter().enumerate() {
                let start = state.output_from(output);
                assert_eq!(state.output(output).len(), rows - start);
                for (value, expected) in state.output(output).iter().zip(&column[start..]) {
                    assert_eq!(Some(value.to_bits()), expected.map(f64::to_bits));
                }
            }
        }
    }

    #[test]
    fn keltner_bands_an_ema_by_atr_and_repairs_match_a_full_run() {
        let close = [10., 12., 11., 15.];
        let high = close.map(|value| value + 1.);
        let low = close.map(|value| value - 1.);
        // True ranges 2, 3, 2, 5 give ATR(3) of 7/3 and 29/9; EMA(2) is 11, 11, 41/3.
        let [upper, middle, lower] = keltner(&high, &low, &close, 2, 3, 2.);
        let expected = [
            (&upper, [None, None, Some(47. / 3.), Some(181. / 9.)]),
            (&middle, [None, Some(11.), Some(11.), Some(41. / 3.)]),
            (&lower, [None, None, Some(19. / 3.), Some(65. / 9.)]),
        ];
        for (column, expected) in expected {
            for (value, expected) in column.iter().zip(expected) {
                assert_eq!(value.is_some(), expected.is_some());
                assert!((value.unwrap_or(0.) - expected.unwrap_or(0.)).abs() < 1e-10);
            }
        }
        for (period, atr_period) in [(0, 3), (2, 0)] {
            let bands = keltner(&high, &low, &close, period, atr_period, 2.);
            assert!(bands.iter().flatten().all(Option::is_none));
        }

        let rows = 2_600;
        let mut close = (0..rows)
            .map(|row| 100. + (row % 23) as f64)
            .collect::<Vec<_>>();
        close[40] = f64::NAN;
        let times = (0..rows as i64).collect::<Vec<_>>();
        let mut state = IncrementalState::keltner(20, 10, 2.);
        for from in [0, rows - 1, 1_500] {
            close[from] += 9.;
            state.rebuild_from(
                IndicatorInput {
                    times: &times,
                    open: &close,
                    high: &close,
                    low: &close,
                    close: &close,
                    volume: &[],
                },
                from,
            );
            let full = keltner(&close, &close, &close, 20, 10, 2.);
            for (output, column) in full.iter().enumerate() {
                let start = state.output_from(output);
                assert_eq!(state.output(output).len(), rows - start);
                for (value, expected) in state.output(output).iter().zip(&column[start..]) {
                    assert_eq!(
                        value.is_finite().then(|| value.to_bits()),
                        expected.map(f64::to_bits)
                    );
                }
            }
        }
    }

    #[test]
    fn obv_accumulates_signed_volume_and_repairs_match_a_full_run() {
        let close = [10., 12., f64::NAN, 11., 11., 15., 9.];
        let volume = [100., 50., 70., 30., 40., -5., 20.];
        // The first bar counts nothing; row 3 compares against 12, the last finite close.
        assert_eq!(
            obv(&close, &volume),
            [
                Some(0.),
                Some(50.),
                None,
                Some(20.),
                Some(20.),
                Some(20.),
                Some(0.)
            ]
        );

        let rows = 3_000;
        let mut close = (0..rows)
            .map(|row| 100. + (row % 23) as f64)
            .collect::<Vec<_>>();
        let volume = (0..rows).map(|row| (row % 7) as f64).collect::<Vec<_>>();
        let times = (0..rows as i64).collect::<Vec<_>>();
        let mut state = IncrementalState::obv();
        for from in [0, rows - 1, 1_500] {
            close[from] += 9.;
            state.rebuild_from(
                IndicatorInput {
                    times: &times,
                    open: &close,
                    high: &close,
                    low: &close,
                    close: &close,
                    volume: &volume,
                },
                from,
            );
            let full = obv(&close, &volume);
            let start = state.output_from(0);
            assert_eq!(state.output(0).len(), rows - start);
            for (value, expected) in state.output(0).iter().zip(&full[start..]) {
                assert_eq!(Some(value.to_bits()), expected.map(f64::to_bits));
            }
        }
    }

    #[test]
    fn ichimoku_takes_window_midpoints_and_repairs_match_a_full_run() {
        let high = [4., 6., 8., f64::NAN, 10., 12.];
        let low = [2., 3., 4., 5., 6., 7.];
        let close = [3., 5., 7., 6., 9., f64::NAN];
        let [span_a, span_b, conversion, base, lagging] = ichimoku(&high, &low, &close, [1, 2, 3]);
        // A missing high blanks every window holding it, but not the close.
        assert_eq!(
            conversion,
            [Some(3.), Some(4.5), Some(6.), None, Some(8.), Some(9.5)]
        );
        assert_eq!(base, [None, Some(4.), Some(5.5), None, None, Some(9.)]);
        assert_eq!(
            span_a,
            [None, Some(4.25), Some(5.75), None, None, Some(9.25)]
        );
        assert_eq!(span_b, [None, None, Some(5.), None, None, None]);
        assert_eq!(
            lagging,
            [Some(3.), Some(5.), Some(7.), Some(6.), Some(9.), None]
        );
        assert!(
            ichimoku(&high, &low, &close, [0; 3])[..4]
                .iter()
                .all(|line| line.iter().all(Option::is_none))
        );

        let rows = 300;
        let mut close = (0..rows)
            .map(|row| 100. + (row % 23) as f64)
            .collect::<Vec<_>>();
        let times = (0..rows as i64).collect::<Vec<_>>();
        let mut state = IncrementalState::ichimoku([9, 26, 52]);
        for from in [0, rows - 1, 150] {
            close[from] += 9.;
            state.rebuild_from(
                IndicatorInput {
                    times: &times,
                    open: &close,
                    high: &close,
                    low: &close,
                    close: &close,
                    volume: &[],
                },
                from,
            );
            for (slot, full) in ichimoku(&close, &close, &close, [9, 26, 52])
                .iter()
                .enumerate()
            {
                let start = state.output_from(slot);
                assert_eq!(state.output(slot).len(), rows - start);
                for (value, expected) in state.output(slot).iter().zip(&full[start..]) {
                    assert_eq!(Some(value.to_bits()), expected.map(f64::to_bits));
                }
            }
        }
    }

    #[test]
    fn supertrend_tightens_its_bands_flips_on_a_close_and_repairs_match_a_full_run() {
        let high = [11., 13., f64::NAN, 18., 17., 16., 11.];
        let low = [9., 11., f64::NAN, 16., 15., 14., 9.];
        let close = [10., 12., f64::NAN, 17., 16., 15., 10.];
        // Period 2, multiplier 1. The missing bar changes nothing; the close at 17 breaks the
        // upper band 14.5, and the close at 10 breaks the lower band held at 12.875.
        let expected = [
            None,
            Some((14.5, false)),
            None,
            Some((12.75, true)),
            Some((12.875, true)),
            Some((12.875, true)),
            Some((14.28125, false)),
        ];
        assert_eq!(supertrend(&high, &low, &close, 2, 1.), expected);
        assert!(
            supertrend(&high, &low, &close, 0, 1.)
                .iter()
                .all(Option::is_none)
        );

        let rows = 3_000;
        let mut close = (0..rows)
            .map(|row| 100. + (row % 41) as f64)
            .collect::<Vec<_>>();
        let times = (0..rows as i64).collect::<Vec<_>>();
        let mut state = IncrementalState::supertrend(10, 3.);
        for from in [0, rows - 1, 1_500] {
            close[from] += 90.;
            let high = close.iter().map(|value| value + 1.).collect::<Vec<_>>();
            let low = close.iter().map(|value| value - 1.).collect::<Vec<_>>();
            state.rebuild_from(
                IndicatorInput {
                    times: &times,
                    open: &close,
                    high: &high,
                    low: &low,
                    close: &close,
                    volume: &[],
                },
                from,
            );
            let start = state.output_from(0);
            assert_eq!(state.output(0).len(), rows - start);
            let full = supertrend(&high, &low, &close, 10, 3.);
            for ((line, up), expected) in state
                .output(0)
                .iter()
                .zip(state.output(1))
                .zip(&full[start..])
            {
                let (expected, rising) = expected.expect("warm row");
                assert_eq!(line.to_bits(), expected.to_bits());
                assert_eq!(*up > 0., rising);
            }
        }
    }

    #[test]
    fn atr_preserves_the_previous_valid_close_and_smooths_both_gap_directions() {
        let high = [12., f64::NAN, 17., 16., 11., 10.];
        let low = [10., f64::NAN, 15., 14., 10., 10.];
        let close = [11., f64::NAN, 16., 15., 10., 10.];
        // True ranges 2, missing, 6, 2, 5, 0.
        let values = atr(&high, &low, &close, 3);
        assert_eq!(values[..3], [None; 3]);
        for (actual, expected) in values[3..].iter().zip([10. / 3., 35. / 9., 70. / 27.]) {
            assert!((actual.unwrap() - expected).abs() < 1e-10);
        }
        assert_eq!(atr(&high, &low, &close, 1)[5], Some(0.));
    }

    #[test]
    fn rsi_matches_hand_weighted_price_changes_and_skips_whitespace() {
        let actual = rsi(&[10., 12., 11., 14., f64::NAN, 13., 13., 16.], 3);
        // Gain/loss totals weighted by powers of 2/3 after the first three changes.
        let expected = [
            None,
            None,
            None,
            Some(500. / 6.),
            None,
            Some(200. / 3.),
            Some(200. / 3.),
            Some(12100. / 141.),
        ];
        for (value, reference) in actual.into_iter().zip(expected) {
            assert_eq!(value.is_some(), reference.is_some());
            if let Some(reference) = reference {
                assert!((value.unwrap() - reference).abs() < 1e-10);
            }
        }
        assert_eq!(rsi(&[1., 1., 1.], 2)[2], Some(50.));
        assert_eq!(rsi(&[1., 2., 1.], 1), [None, Some(100.), Some(0.)]);
        assert_eq!(rsi(&[1., 2.], 0), [None, None]);
    }

    #[test]
    fn ema_uses_sma_seed() {
        assert_eq!(
            ema(&[1.0, 2.0, 3.0, 5.0], 3),
            vec![None, None, Some(2.0), Some(3.5)]
        );
    }

    #[test]
    fn indexed_ema_resets_on_hard_gaps_and_requires_a_fresh_seed() {
        let samples = [
            Some(1.0),
            Some(2.0),
            Some(3.0),
            Some(4.0),
            None,
            Some(10.0),
            Some(20.0),
            Some(30.0),
            Some(40.0),
        ];
        let mut output = vec![None; samples.len()];
        let mut state = IncrementalEmaState::new(NonZeroUsize::new(3).expect("period"));

        state.rebuild_from_indexed(
            samples.len(),
            0,
            |index| samples[index],
            |index, value| output[index] = value,
        );

        assert_eq!(
            output,
            vec![
                None,
                None,
                Some(2.0),
                Some(3.0),
                None,
                None,
                None,
                Some(20.0),
                Some(30.0),
            ]
        );
    }

    #[test]
    fn indexed_ema_tail_updates_are_constant_work_and_historical_repairs_are_checkpointed() {
        let mut samples = (0..5_000)
            .map(|index| 100.0 + index as f64 * 0.01)
            .collect::<Vec<_>>();
        let mut output = vec![None; samples.len()];
        let mut state = IncrementalEmaState::new(NonZeroUsize::new(20).expect("period"));

        state.rebuild_from_indexed(
            samples.len(),
            0,
            |index| Some(samples[index]),
            |index, value| output[index] = value,
        );
        assert_eq!(output, ema(&samples, 20));
        assert!(state.runtime_bytes() < 4 * 1024);

        let last = samples.len() - 1;
        samples[last] += 3.0;
        state.rebuild_from_indexed(
            samples.len(),
            last,
            |index| Some(samples[index]),
            |index, value| output[index] = value,
        );
        assert_eq!(state.last_work_rows(), 1);
        assert_eq!(output, ema(&samples, 20));

        samples.push(222.0);
        output.push(None);
        let appended = samples.len() - 1;
        state.rebuild_from_indexed(
            samples.len(),
            appended,
            |index| Some(samples[index]),
            |index, value| output[index] = value,
        );
        assert_eq!(state.last_work_rows(), 1);
        assert_eq!(output, ema(&samples, 20));

        let repaired = 2_500;
        samples[repaired] -= 7.5;
        state.rebuild_from_indexed(
            samples.len(),
            repaired,
            |index| Some(samples[index]),
            |index, value| output[index] = value,
        );
        assert!(state.last_work_rows() >= samples.len() - repaired);
        assert!(state.last_work_rows() < samples.len() - repaired + CHECKPOINT_INTERVAL);
        assert_eq!(output, ema(&samples, 20));
    }

    #[test]
    fn indexed_ema_transaction_clone_shares_sparse_checkpoints_for_ordinary_tail_work() {
        let samples = (0..5_000)
            .map(|index| 100.0 + index as f64 * 0.01)
            .collect::<Vec<_>>();
        let mut state = IncrementalEmaState::new(NonZeroUsize::new(20).expect("period"));
        state.rebuild_from_indexed(samples.len(), 0, |index| Some(samples[index]), |_, _| {});

        let mut candidate = state.clone();
        assert!(Arc::ptr_eq(
            &state.history.checkpoints,
            &candidate.history.checkpoints
        ));
        let last = samples.len() - 1;
        candidate.rebuild_from_indexed(
            samples.len(),
            last,
            |index| Some(samples[index]),
            |_, _| {},
        );

        assert_eq!(candidate.last_work_rows(), 1);
        assert!(Arc::ptr_eq(
            &state.history.checkpoints,
            &candidate.history.checkpoints
        ));
    }

    #[test]
    fn an_exponential_volume_average_seeds_on_the_simple_window_then_smooths() {
        let close = [10.0, 11.0, 12.0, 13.0, 14.0];
        let volume = [2.0, 4.0, 6.0, 12.0, -3.0];
        let times = [0, 60, 120, 180, 240];
        let mut state = IncrementalState::volume(3, true);
        state.rebuild_from(
            IndicatorInput {
                times: &times,
                open: &close,
                high: &close,
                low: &close,
                close: &close,
                volume: &volume,
            },
            0,
        );
        assert_eq!(state.output(0), &[2.0, 4.0, 6.0, 12.0, 0.0]);
        assert_eq!(state.output_from(1), 2);
        // Seed: SMA(2, 4, 6) = 4; then alpha 0.5 smooths 12 and the clamped zero.
        assert_eq!(state.output(1), &[4.0, 8.0, 4.0]);
        let expected = ema(&[2.0, 4.0, 6.0, 12.0, 0.0], 3);
        assert_eq!(
            state
                .output(1)
                .iter()
                .copied()
                .map(Some)
                .collect::<Vec<_>>(),
            expected[2..]
        );
    }

    #[test]
    fn an_exponential_volume_average_updates_and_repairs_like_a_fresh_rebuild() {
        let mut close = (0..30)
            .map(|row| {
                if row == 11 {
                    f64::NAN
                } else {
                    100.0 + row as f64
                }
            })
            .collect::<Vec<_>>();
        let mut volume = (0..30)
            .map(|row| (row % 7) as f64 * 10.0)
            .collect::<Vec<_>>();
        let mut times = (0..30).map(|row| row * 60).collect::<Vec<_>>();
        let mut live = IncrementalState::volume(4, true);
        let check =
            |live: &mut IncrementalState, times: &[i64], close: &[f64], volume: &[f64], from| {
                let input = IndicatorInput {
                    times,
                    open: close,
                    high: close,
                    low: close,
                    close,
                    volume,
                };
                live.rebuild_from(input, from);
                let mut fresh = IncrementalState::volume(4, true);
                fresh.rebuild_from(input, 0);
                let tail = |state: &IncrementalState| {
                    let start = close.len() - state.output(1).len();
                    state.output(1)[from.max(start) - start..]
                        .iter()
                        .map(|value| value.to_bits())
                        .collect::<Vec<_>>()
                };
                assert_eq!(tail(live), tail(&fresh), "average from row {from}");
            };
        check(&mut live, &times, &close, &volume, 0);
        for row in 30..36 {
            times.push(row * 60);
            close.push(130.0 + row as f64);
            volume.push(row as f64);
            check(&mut live, &times, &close, &volume, row as usize);
        }
        for replacement in 0..20 {
            let last = volume.len() - 1;
            volume[last] = replacement as f64 * 3.0;
            check(&mut live, &times, &close, &volume, last);
        }
        volume[9] = 500.0;
        check(&mut live, &times, &close, &volume, 9);
        let masked = close
            .iter()
            .zip(&volume)
            .map(|(close, volume)| {
                if close.is_finite() {
                    volume.max(0.0)
                } else {
                    f64::NAN
                }
            })
            .collect::<Vec<_>>();
        let reference = ema(&masked, 4);
        let average = live.output(1);
        let start = close.len() - average.len();
        for (offset, &actual) in average.iter().enumerate() {
            match reference[start + offset] {
                Some(expected) => assert!((actual - expected).abs() < 1e-9),
                None => assert!(actual.is_nan()),
            }
        }
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum TestKind {
        Sma,
        Ema,
        Volume,
    }

    fn expected(kind: TestKind, input: IndicatorInput<'_>) -> Vec<Vec<Option<f64>>> {
        match kind {
            TestKind::Sma => vec![sma(input.close, 5)],
            TestKind::Ema => vec![ema(input.close, 5)],
            TestKind::Volume => {
                let values = (0..input.close.len())
                    .map(|row| {
                        input.close[row]
                            .is_finite()
                            .then(|| input.volume[row].max(0.0))
                    })
                    .collect::<Vec<_>>();
                let average = (0..values.len())
                    .map(|row| {
                        (row >= 4).then(|| {
                            let window = &values[row - 4..=row];
                            if window.iter().all(Option::is_some) {
                                window.iter().map(|v| v.unwrap()).sum::<f64>() / 5.0
                            } else {
                                f64::NAN
                            }
                        })
                    })
                    .collect();
                vec![values, average]
            }
        }
    }

    fn assert_incremental_matches_full(
        states: &mut [(TestKind, IncrementalState)],
        input: IndicatorInput<'_>,
        from: usize,
    ) {
        for (kind, state) in states {
            state.rebuild_from(input, from);
            let expected = expected(*kind, input);
            assert_eq!(state.output_count(), expected.len());
            for (output, expected) in expected.iter().enumerate() {
                let output_from = state.output_from(output);
                assert_eq!(state.output(output).len(), expected.len() - output_from);
                for (offset, (&actual, &expected)) in state
                    .output(output)
                    .iter()
                    .zip(&expected[output_from..])
                    .enumerate()
                {
                    let index = output_from + offset;
                    match expected {
                        Some(expected) if expected.is_nan() => assert!(
                            actual.is_nan(),
                            "{kind:?} output {output} row {index}: expected NaN, got {actual}"
                        ),
                        Some(expected) => assert!(
                            (actual - expected).abs() < 1e-10,
                            "{kind:?} output {output} row {index}: {actual} != {expected}"
                        ),
                        None => assert!(
                            actual.is_nan(),
                            "{kind:?} output {output} row {index}: expected warmup NaN, got {actual}"
                        ),
                    }
                }
            }
        }
    }

    // Deleting source whitespace is an independent metamorphic oracle: the compact run never
    // sees a NaN, so it cannot inherit the gapped formula's accidentally reset/poisoned state.
    fn assert_continues_across_gaps(
        kind: TestKind,
        state: &mut IncrementalState,
        input: IndicatorInput<'_>,
        from: usize,
    ) {
        let kept = (0..input.close.len())
            .filter(|&row| input.close[row].is_finite())
            .collect::<Vec<_>>();
        let times = kept.iter().map(|&row| input.times[row]).collect::<Vec<_>>();
        let open = kept.iter().map(|&row| input.open[row]).collect::<Vec<_>>();
        let high = kept.iter().map(|&row| input.high[row]).collect::<Vec<_>>();
        let low = kept.iter().map(|&row| input.low[row]).collect::<Vec<_>>();
        let close = kept.iter().map(|&row| input.close[row]).collect::<Vec<_>>();
        let volume = kept
            .iter()
            .map(|&row| input.volume[row])
            .collect::<Vec<_>>();
        let compact = expected(
            kind,
            IndicatorInput {
                times: &times,
                open: &open,
                high: &high,
                low: &low,
                close: &close,
                volume: &volume,
            },
        );
        let actual = expected(kind, input);
        state.rebuild_from(input, from);
        assert_eq!(actual.len(), compact.len(), "{kind:?} output count");
        for output in 0..actual.len() {
            let mut compact_row = 0;
            for (row, &observed) in actual[output].iter().enumerate() {
                let want = if kept.binary_search(&row).is_ok() {
                    let value = compact[output][compact_row];
                    compact_row += 1;
                    value
                } else {
                    None
                };
                let compare = |found: Option<f64>, path: &str| match (
                    want.filter(|v| v.is_finite()),
                    found.filter(|v| v.is_finite()),
                ) {
                    (None, None) => {}
                    (Some(a), Some(b)) if (a - b).abs() <= 1e-9 * a.abs().max(1.0) => {}
                    _ => panic!("{kind:?} {path} output {output} row {row}: {found:?} != {want:?}"),
                };
                compare(observed, "batch");
                let incremental = if row >= state.output_from(output) {
                    Some(state.output(output)[row - state.output_from(output)])
                } else {
                    None
                };
                if row >= from {
                    compare(incremental, "incremental");
                }
            }
        }
    }

    #[test]
    fn ema_family_deleted_rows_oracle() {
        gap_family_oracle(&[(TestKind::Ema, IncrementalState::ema(5))]);
    }

    #[test]
    fn window_kinds_blank_until_their_input_windows_clear() {
        let kinds = [TestKind::Sma];
        let lookback = |_kind, _output| 4;
        for (n, gap) in [
            (220, 75..76),      // single interior row
            (220, 75..77),      // consecutive rows
            (220, 75..80),      // exactly the five-row lag
            (220, 75..83),      // longer than the lag
            (220, 75..109),     // exactly the largest 34-row moving window
            (220, 75..111),     // longer than the largest moving window
            (220, 3..5),        // warm-up
            (1100, 1023..1026), // across a checkpoint
        ] {
            let times = (0..n as i64).collect::<Vec<_>>();
            let mut close = (0..n)
                .map(|row| 100.0 + (row as f64 * 0.33).sin() * 2.0 + row as f64 * 0.13)
                .collect::<Vec<_>>();
            let mut high = close.iter().map(|v| v + 1.0).collect::<Vec<_>>();
            let mut low = close.iter().map(|v| v - 1.0).collect::<Vec<_>>();
            let volume = (0..n).map(|row| (row % 11 + 2) as f64).collect::<Vec<_>>();
            for row in gap.clone() {
                close[row] = f64::NAN;
                high[row] = f64::NAN;
                low[row] = f64::NAN;
            }
            let input = IndicatorInput {
                times: &times,
                open: &close,
                high: &high,
                low: &low,
                close: &close,
                volume: &volume,
            };
            let kept = (0..n)
                .filter(|&row| close[row].is_finite())
                .collect::<Vec<_>>();
            let compact_times = kept.iter().map(|&row| times[row]).collect::<Vec<_>>();
            let compact_close = kept.iter().map(|&row| close[row]).collect::<Vec<_>>();
            let compact_high = kept.iter().map(|&row| high[row]).collect::<Vec<_>>();
            let compact_low = kept.iter().map(|&row| low[row]).collect::<Vec<_>>();
            let compact_volume = kept.iter().map(|&row| volume[row]).collect::<Vec<_>>();
            let compact = IndicatorInput {
                times: &compact_times,
                open: &compact_close,
                high: &compact_high,
                low: &compact_low,
                close: &compact_close,
                volume: &compact_volume,
            };
            for kind in kinds {
                let full = expected(kind, input);
                let deleted = expected(kind, compact);
                let mut states = all_test_states();
                let state = &mut states
                    .iter_mut()
                    .find(|(candidate, _)| *candidate == kind)
                    .expect("window kind has an incremental state")
                    .1;
                state.rebuild_from(input, 0);
                for (output, values) in full.iter().enumerate() {
                    assert!(
                        gap.clone()
                            .all(|row| !values[row].is_some_and(f64::is_finite)),
                        "{kind:?} output {output} emits in {gap:?}"
                    );
                    for row in gap.clone() {
                        if row >= state.output_from(output) {
                            assert!(
                                state.output(output)[row - state.output_from(output)].is_nan(),
                                "{kind:?} incremental output {output} emits in {gap:?} at {row}"
                            );
                        }
                    }
                    let lag = lookback(kind, output);
                    for (row, value) in values
                        .iter()
                        .enumerate()
                        .take((gap.end + lag).min(n))
                        .skip(gap.end)
                    {
                        assert!(
                            !value.is_some_and(f64::is_finite),
                            "{kind:?} output {output} reads {gap:?} at row {row}"
                        );
                        if row >= state.output_from(output) {
                            assert!(
                                state.output(output)[row - state.output_from(output)].is_nan(),
                                "{kind:?} incremental output {output} reads {gap:?} at row {row}"
                            );
                        }
                    }
                    // Check the FIRST cleared row and EVERY subsequent row, rather
                    // than sampling a late row that hides positional lag errors.
                    for (row, value) in values.iter().enumerate().skip(gap.end + lag) {
                        let observed = value.filter(|v| v.is_finite());
                        let compact_row = row - (gap.end - gap.start);
                        let want = deleted[output][compact_row].filter(|v| v.is_finite());
                        match (observed, want) {
                            (None, None) => {}
                            (Some(a), Some(b)) if (a - b).abs() <= 1e-9 * b.abs().max(1.0) => {}
                            _ => panic!(
                                "{kind:?} output {output} gap {gap:?} row {row}: {observed:?} != {want:?}"
                            ),
                        }
                        let actual = state.output(output)[row - state.output_from(output)];
                        assert!(
                            (actual.is_nan() && want.is_none())
                                || want
                                    .is_some_and(|v| (actual - v).abs() <= 1e-9 * v.abs().max(1.0)),
                            "{kind:?} incremental gap {gap:?} row {row}: {actual:?} != {want:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn sliding_window_states_match_dense_on_seeded_degenerate_series() {
        // Fixed seed, including long flat runs straddling the 1,024-row
        // checkpoint, near-flat and large prices, alternating moves, and
        // gaps. Check every physical row, not just the final recovered row.
        let window_kinds = [TestKind::Sma, TestKind::Volume];
        let n = 1300;
        let times = (0..n as i64).map(|row| row * 3_600).collect::<Vec<_>>();
        for shape in 0..4 {
            for gaps in [false, true] {
                let mut seed = 0xc015_5206_u64;
                let mut close = Vec::with_capacity(n);
                let mut high = Vec::with_capacity(n);
                let mut low = Vec::with_capacity(n);
                let mut volume = Vec::with_capacity(n);
                for row in 0..n {
                    seed ^= seed << 13;
                    seed ^= seed >> 7;
                    seed ^= seed << 17;
                    let small = (seed % 11) as f64 - 5.0;
                    let price = match shape {
                        0 => 100.0 + ((row / 109) % 3) as f64 * 0.01,
                        1 => 100.0 + small * 1e-8,
                        2 => 1e6 + small * 1e-7,
                        _ => 1e6 + if row % 2 == 0 { 0.001 } else { -0.001 },
                    };
                    let gap = gaps && [7, 171, 333, 899, 1021, 1022, 1090].contains(&row);
                    close.push(if gap { f64::NAN } else { price });
                    high.push(if gap { f64::NAN } else { price + 0.5 });
                    low.push(if gap { f64::NAN } else { price - 0.5 });
                    volume.push(if row % 17 == 0 {
                        0.0
                    } else {
                        (seed % 47 + 1) as f64
                    });
                }
                let input = IndicatorInput {
                    times: &times,
                    open: &close,
                    high: &high,
                    low: &low,
                    close: &close,
                    volume: &volume,
                };
                for (kind, mut state) in all_test_states()
                    .into_iter()
                    .filter(|(kind, _)| window_kinds.contains(kind))
                {
                    state.rebuild_from(input, 0);
                    let dense = expected(kind, input);
                    for (output, expected) in dense.iter().enumerate() {
                        for (row, &value) in
                            expected.iter().enumerate().skip(state.output_from(output))
                        {
                            let actual = state.output(output)[row - state.output_from(output)];
                            match value {
                                Some(value) if value.is_finite() => assert!(
                                    actual.is_finite()
                                        && (actual - value).abs()
                                            <= 1e-12_f64.max(1e-9 * value.abs()),
                                    "{kind:?} shape={shape} gaps={gaps} out={output} row={row}: {actual} != {value}"
                                ),
                                _ => assert!(
                                    actual.is_nan(),
                                    "{kind:?} shape={shape} gaps={gaps} out={output} row={row}: expected whitespace, got {actual}"
                                ),
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn seeded_parameterized_gap_oracle_covers_window_and_continue_kinds() {
        // A compact (gap rows deleted) run is independent of whitespace handling.
        // Fixed seeds and small bounded series keep the complete catalog inexpensive.
        let kinds = all_test_states();
        assert_eq!(kinds.len(), 3, "update the oracle when a kind is added");
        for seed in [0x4b53_5421_u64, 0x8acd_2026] {
            let mut random = seed;
            let mut next = || {
                random ^= random << 13;
                random ^= random >> 7;
                random ^= random << 17;
                random
            };
            for (kind, _) in &kinds {
                // Valid short and long periods, plus independent multi-term settings.
                let period = if next() & 1 == 0 {
                    3 + next() as usize % 8
                } else {
                    18 + next() as usize % 15
                };
                // The former catalog drew two multi-term settings here. Keep consuming them so
                // the SMA and EMA cases stay on the same seeded parameters.
                let _ = next();
                let _ = next();
                for shape in 0..10 {
                    let n = 155;
                    let mut close = (0..n)
                        .map(|row| {
                            100.0
                                + row as f64 * 0.09
                                + (row as f64 * 0.29 + seed as f64 * 1e-9).sin() * 2.0
                        })
                        .collect::<Vec<_>>();
                    let mut high = close.iter().map(|v| v + 1.4).collect::<Vec<_>>();
                    let mut low = close.iter().map(|v| v - 1.1).collect::<Vec<_>>();
                    let mut volume = (0..n)
                        .map(|row| 3.0 + (row * 7 % 19) as f64)
                        .collect::<Vec<_>>();
                    let times = (0..n as i64).map(|row| row * 3_600).collect::<Vec<_>>();
                    let middle = 64 + next() as usize % 16;
                    // Retain real candles for the baseline repair, including degenerate
                    // candles; the only difference in that path is the introduced gaps.
                    match shape {
                        5 => {
                            for row in middle - 40..middle + 42 {
                                high[row] = 100.0;
                                low[row] = 100.0;
                                close[row] = 100.0;
                            }
                        }
                        6 => {
                            for row in middle - 40..middle {
                                high[row] = 102.0;
                                low[row] = 98.0;
                                close[row] = 101.0;
                            }
                            for row in middle + 1..middle + 42 {
                                high[row] = 100.0;
                                low[row] = 100.0;
                                close[row] = 100.0;
                            }
                        }
                        7 => {
                            close.fill(100.0);
                            for row in middle - 38..middle + 40 {
                                high[row] = 100.0;
                                low[row] = 100.0;
                            }
                        }
                        8 => {
                            volume[middle - 42..middle + 42].fill(0.0);
                        }
                        9 => {
                            for row in middle - 38..middle + 40 {
                                close[row] = 100.0;
                                high[row] = 100.0;
                                low[row] = 100.0;
                                volume[row] = 0.0;
                            }
                        }
                        _ => {}
                    }
                    let initial_close = close.clone();
                    let initial_high = high.clone();
                    let initial_low = low.clone();
                    let gaps: Vec<usize> = match shape {
                        0 => vec![middle],
                        1 => vec![middle, middle + 1],
                        2 => vec![1, 2, 3],
                        3 => vec![middle, middle + 1, middle + 4, middle + 5],
                        4 => vec![n - 4, n - 3],
                        _ => vec![middle],
                    };
                    for &row in &gaps {
                        close[row] = f64::NAN;
                        high[row] = f64::NAN;
                        low[row] = f64::NAN;
                    }
                    let input = IndicatorInput {
                        times: &times,
                        open: &close,
                        high: &high,
                        low: &low,
                        close: &close,
                        volume: &volume,
                    };
                    let kept = (0..n).filter(|row| !gaps.contains(row)).collect::<Vec<_>>();
                    let compact_times = kept.iter().map(|&row| times[row]).collect::<Vec<_>>();
                    let compact_close = kept.iter().map(|&row| close[row]).collect::<Vec<_>>();
                    let compact_high = kept.iter().map(|&row| high[row]).collect::<Vec<_>>();
                    let compact_low = kept.iter().map(|&row| low[row]).collect::<Vec<_>>();
                    let compact_volume = kept.iter().map(|&row| volume[row]).collect::<Vec<_>>();
                    let compact = IndicatorInput {
                        times: &compact_times,
                        open: &compact_close,
                        high: &compact_high,
                        low: &compact_low,
                        close: &compact_close,
                        volume: &compact_volume,
                    };
                    let (full, mut state) = parameterized_gap_case(*kind, period, input);
                    let (deleted, _) = parameterized_gap_case(*kind, period, compact);
                    let mut repaired = state.clone();
                    state.rebuild_from(input, 0);
                    repaired.rebuild_from(
                        IndicatorInput {
                            times: &times,
                            open: &initial_close,
                            high: &initial_high,
                            low: &initial_low,
                            close: &initial_close,
                            volume: &volume,
                        },
                        0,
                    );
                    repaired.rebuild_from(input, gaps[0]);
                    for (output, values) in full.iter().enumerate() {
                        let width = gap_window_width(*kind, output, period);
                        let mut compact_row = 0;
                        for (row, &value) in values.iter().enumerate() {
                            let is_gap = gaps.contains(&row);
                            let window_has_gap = width.is_some_and(|width| {
                                row + 1 >= width
                                    && gaps.iter().any(|&gap| gap <= row && row - gap < width)
                            });
                            let want = if is_gap || window_has_gap {
                                None
                            } else {
                                deleted[output][compact_row].filter(|v| v.is_finite())
                            };
                            if !is_gap {
                                compact_row += 1;
                            }
                            let check = |found: Option<f64>, path: &str| {
                                let found = found.filter(|v| v.is_finite());
                                assert!(
                                    matches!((found, want), (None, None) | (Some(_), Some(_)))
                                        && found.zip(want).is_none_or(|(a, b)| {
                                            (a - b).abs() <= 1e-9 * b.abs().max(1.0)
                                        }),
                                    "{kind:?} {path} seed {seed:#x} period {period} shape {shape} output {output} row {row}: {found:?} != {want:?}, width {width:?}"
                                );
                            };
                            check(value, "dense");
                            let from = state.output_from(output);
                            check(
                                (row >= from).then(|| state.output(output)[row - from]),
                                "incremental",
                            );
                            if row >= gaps[0] {
                                let from = repaired.output_from(output);
                                check(
                                    (row >= from).then(|| repaired.output(output)[row - from]),
                                    "incremental repair",
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    fn gap_window_width(kind: TestKind, output: usize, period: usize) -> Option<usize> {
        Some(match kind {
            TestKind::Volume => {
                if output == 0 {
                    1
                } else {
                    period
                }
            }
            TestKind::Sma => period,
            TestKind::Ema => return None, // Recursive kinds use every compact row.
        })
    }

    fn parameterized_gap_case(
        kind: TestKind,
        period: usize,
        input: IndicatorInput<'_>,
    ) -> (Vec<Vec<Option<f64>>>, IncrementalState) {
        let c = input.close;
        let v = input.volume;
        let p = period;
        match kind {
            TestKind::Sma => (vec![sma(c, p)], IncrementalState::sma(p)),
            TestKind::Ema => (vec![ema(c, p)], IncrementalState::ema(p)),
            TestKind::Volume => {
                let values = v
                    .iter()
                    .zip(c)
                    .map(|(&volume, &close)| close.is_finite().then_some(volume.max(0.0)))
                    .collect::<Vec<_>>();
                let average = (0..c.len())
                    .map(|row| {
                        if row + 1 < p {
                            None
                        } else {
                            let window = &values[row + 1 - p..=row];
                            Some(if window.iter().all(Option::is_some) {
                                window.iter().map(|item| item.unwrap()).sum::<f64>() / p as f64
                            } else {
                                f64::NAN
                            })
                        }
                    })
                    .collect();
                (vec![values, average], IncrementalState::volume(p, false))
            }
        }
    }

    #[test]
    fn volume_follows_declared_gap_rules() {
        // Volume: instantaneous volume, and a 5-row volume-average window.
        let kinds = [(TestKind::Volume, 5)];
        let n = 225;
        let times = (0..n as i64).map(|row| row * 3_600).collect::<Vec<_>>();
        let mut close = (0..n)
            .map(|row| 100.0 + row as f64 * 0.15 + (row as f64 * 0.23).sin())
            .collect::<Vec<_>>();
        let mut high = close.iter().map(|v| v + 1.0).collect::<Vec<_>>();
        let mut low = close.iter().map(|v| v - 1.0).collect::<Vec<_>>();
        let volume = (0..n).map(|row| (row % 11 + 2) as f64).collect::<Vec<_>>();
        for row in 75..77 {
            close[row] = f64::NAN;
            high[row] = f64::NAN;
            low[row] = f64::NAN;
        }
        let input = IndicatorInput {
            times: &times,
            open: &close,
            high: &high,
            low: &low,
            close: &close,
            volume: &volume,
        };
        let kept = (0..n)
            .filter(|&row| close[row].is_finite())
            .collect::<Vec<_>>();
        let compact_times = kept.iter().map(|&row| times[row]).collect::<Vec<_>>();
        let compact_close = kept.iter().map(|&row| close[row]).collect::<Vec<_>>();
        let compact_high = kept.iter().map(|&row| high[row]).collect::<Vec<_>>();
        let compact_low = kept.iter().map(|&row| low[row]).collect::<Vec<_>>();
        let compact_volume = kept.iter().map(|&row| volume[row]).collect::<Vec<_>>();
        let compact = IndicatorInput {
            times: &compact_times,
            open: &compact_close,
            high: &compact_high,
            low: &compact_low,
            close: &compact_close,
            volume: &compact_volume,
        };
        for (kind, width) in kinds {
            let actual = expected(kind, input);
            let deleted = expected(kind, compact);
            for (output, values) in actual.iter().enumerate() {
                for (row, &value) in values.iter().enumerate().take(77).skip(75) {
                    assert!(
                        !value.is_some_and(f64::is_finite),
                        "{kind:?} output {output} at gap {row}"
                    );
                }
                for row in 76 + width..n {
                    let observed = values[row].filter(|v| v.is_finite());
                    let want = deleted[output][row - 2].filter(|v| v.is_finite());
                    match (observed, want) {
                        (None, None) => {}
                        (Some(a), Some(b)) if (a - b).abs() <= 1e-9 * b.abs().max(1.0) => {}
                        _ => panic!("{kind:?} output {output} row {row}: {observed:?} != {want:?}"),
                    }
                }
            }
        }
    }

    fn gap_family_oracle(kinds: &[(TestKind, IncrementalState)]) {
        let n = 1100;
        let times = (0..n as i64).collect::<Vec<_>>();
        let mut close = (0..n)
            .map(|row| 100.0 + (row as f64 * 0.43).sin() * 3.0 + row as f64 * 0.05)
            .collect::<Vec<_>>();
        let mut high = close.iter().map(|v| v + 1.4).collect::<Vec<_>>();
        let mut low = close.iter().map(|v| v - 1.2).collect::<Vec<_>>();
        let volume = (0..n).map(|row| (row % 13 + 1) as f64).collect::<Vec<_>>();
        for &gap in &[3, 29, 70, 71, 72, 1023, 1024, 1025] {
            close[gap] = f64::NAN;
            high[gap] = f64::NAN;
            low[gap] = f64::NAN;
        }
        // Inverted but finite ranges are observations; a missing required field is not.
        high[8] = low[8] - 0.5;
        high[31] = f64::NAN;
        low[37] = f64::NAN;
        close[43] = f64::NAN;
        for &(kind, ref fresh_state) in kinds {
            let mut state = fresh_state.clone();
            let check =
                |state: &mut IncrementalState, close: &[f64], high: &[f64], low: &[f64], from| {
                    assert_continues_across_gaps(
                        kind,
                        state,
                        IndicatorInput {
                            times: &times,
                            open: close,
                            high,
                            low,
                            close,
                            volume: &volume,
                        },
                        from,
                    );
                };
            // Each prefix is an append, including the whitespace tip and the first post-gap row.
            for len in 1..=36 {
                assert_continues_across_gaps(
                    kind,
                    &mut state,
                    IndicatorInput {
                        times: &times[..len],
                        open: &close[..len],
                        high: &high[..len],
                        low: &low[..len],
                        close: &close[..len],
                        volume: &volume[..len],
                    },
                    len - 1,
                );
            }
            check(&mut state, &close, &high, &low, 36);
            close[1099] = f64::NAN;
            high[1099] = f64::NAN;
            low[1099] = f64::NAN;
            check(&mut state, &close, &high, &low, 1099);
            close[1099] = 151.0;
            high[1099] = 153.0;
            low[1099] = 149.0;
            check(&mut state, &close, &high, &low, 1099);
            close[1024] = 124.0;
            high[1024] = 126.0;
            low[1024] = 122.0;
            check(&mut state, &close, &high, &low, 1024);
            close[1010] = f64::NAN;
            high[1010] = f64::NAN;
            low[1010] = f64::NAN;
            check(&mut state, &close, &high, &low, 1010);
            close[1010] = 138.0;
            high[1010] = 140.0;
            low[1010] = 136.0;
            check(&mut state, &close, &high, &low, 1010);
            // Restore the shared fixture for the next kind.
            close[1099] = 100.0 + (1099.0_f64 * 0.43).sin() * 3.0 + 1099.0 * 0.05;
            high[1099] = close[1099] + 1.4;
            low[1099] = close[1099] - 1.2;
            close[1024] = f64::NAN;
            high[1024] = f64::NAN;
            low[1024] = f64::NAN;
            close[1010] = 100.0 + (1010.0_f64 * 0.43).sin() * 3.0 + 1010.0 * 0.05;
            high[1010] = close[1010] + 1.4;
            low[1010] = close[1010] - 1.2;
        }
    }

    #[test]
    fn every_scalar_kind_has_whitespace_gap_rows_and_matches_incremental_after_repairs() {
        let mut states = all_test_states();
        let n = 1100;
        let mut times = (0..n as i64).map(|row| row * 3_600).collect::<Vec<_>>();
        let mut close = (0..n)
            .map(|row| 100.0 + (row as f64 * 0.43).sin() * 3.0 + row as f64 * 0.05)
            .collect::<Vec<_>>();
        let mut high = close.iter().map(|v| v + 1.4).collect::<Vec<_>>();
        let mut low = close.iter().map(|v| v - 1.2).collect::<Vec<_>>();
        let mut volume = (0..n).map(|row| (row % 13 + 1) as f64).collect::<Vec<_>>();
        // Two rows, the 52-row Ichimoku window, longer than the window, and a
        // run straddling the 1024-row checkpoint (including warm-up and tip gaps).
        for row in (3..5).chain(70..122).chain(140..204).chain(1023..1026) {
            close[row] = f64::NAN;
            high[row] = f64::NAN;
            low[row] = f64::NAN;
        }
        let input = IndicatorInput {
            times: &times,
            open: &close,
            high: &high,
            low: &low,
            close: &close,
            volume: &volume,
        };
        assert_incremental_matches_full(&mut states, input, 0);
        for (kind, state) in &states {
            let batch = expected(*kind, input);
            for (output, batch_output) in batch.iter().enumerate().take(state.output_count()) {
                for row in (3..5).chain(70..122).chain(140..204).chain(1023..1026) {
                    assert!(
                        !batch_output[row].is_some_and(f64::is_finite),
                        "{kind:?} batch output {output} gap row {row}"
                    );
                    if row >= state.output_from(output) {
                        assert!(
                            state.output(output)[row - state.output_from(output)].is_nan(),
                            "{kind:?} incremental output {output} gap row {row}"
                        );
                    }
                }
            }
        }
        // All kinds are checked on both sides of a sparse checkpoint, on
        // a newly created gap, on a filled gap, and after a whitespace tip
        // is followed by another append.
        let check = |states: &mut [(TestKind, IncrementalState)],
                     times: &[i64],
                     close: &[f64],
                     high: &[f64],
                     low: &[f64],
                     volume: &[f64],
                     from: usize| {
            assert_incremental_matches_full(
                states,
                IndicatorInput {
                    times,
                    open: close,
                    high,
                    low,
                    close,
                    volume,
                },
                from,
            );
        };
        close[1024] = 149.0;
        high[1024] = 150.4;
        low[1024] = 147.8;
        check(&mut states, &times, &close, &high, &low, &volume, 1024);
        close[1010] = f64::NAN;
        high[1010] = f64::NAN;
        low[1010] = f64::NAN;
        check(&mut states, &times, &close, &high, &low, &volume, 1010);
        close[1010] = 148.0;
        high[1010] = 149.4;
        low[1010] = 146.8;
        check(&mut states, &times, &close, &high, &low, &volume, 1010);
        close[1099] = f64::NAN;
        high[1099] = f64::NAN;
        low[1099] = f64::NAN;
        check(&mut states, &times, &close, &high, &low, &volume, 1099);
        times.push(1100 * 3_600);
        close.push(155.0);
        high.push(156.4);
        low.push(153.8);
        volume.push(3.0);
        check(&mut states, &times, &close, &high, &low, &volume, 1100);
    }
    #[test]
    fn every_runtime_mutation_matches_fresh_full_recomputation() {
        let mut states = all_test_states();
        let mut times = (0..40).map(|index| index * 3_600).collect::<Vec<_>>();
        let mut close = (0..40)
            .map(|index| 100.0 + (index as f64 * 0.37).sin() * 8.0 + index as f64 * 0.1)
            .collect::<Vec<_>>();
        let mut high = close.iter().map(|value| value + 1.5).collect::<Vec<_>>();
        let mut low = close.iter().map(|value| value - 1.25).collect::<Vec<_>>();
        let mut volume = (0..40).map(|index| (index % 7) as f64).collect::<Vec<_>>();

        let check = |states: &mut [(TestKind, IncrementalState)],
                     times: &[i64],
                     high: &[f64],
                     low: &[f64],
                     close: &[f64],
                     volume: &[f64],
                     from| {
            assert_incremental_matches_full(
                states,
                IndicatorInput {
                    times,
                    open: close,
                    high,
                    low,
                    close,
                    volume,
                },
                from,
            );
        };

        check(&mut states, &times, &high, &low, &close, &volume, 0);

        times.push(40 * 3_600);
        close.push(108.0);
        high.push(109.0);
        low.push(106.0);
        volume.push(0.0);
        check(&mut states, &times, &high, &low, &close, &volume, 40);

        for index in 41..50 {
            times.push(index * 3_600);
            close.push(100.0 + index as f64 * 0.2);
            high.push(close[index as usize] + 1.0);
            low.push(close[index as usize] - 1.0);
            volume.push((index % 5) as f64);
        }
        check(&mut states, &times, &high, &low, &close, &volume, 41);

        for replacement in 0..1_000 {
            let last = close.len() - 1;
            close[last] = 111.0 + replacement as f64 * 0.001;
            high[last] = close[last] + 2.0;
            low[last] = close[last] - 2.0;
            volume[last] = (replacement % 11) as f64;
            check(&mut states, &times, &high, &low, &close, &volume, last);
        }

        close[17] += 4.0;
        high[17] = close[17] + 1.0;
        low[17] = close[17] - 1.0;
        check(&mut states, &times, &high, &low, &close, &volume, 17);

        let last_ten = close.len() - 10;
        close[last_ten] -= 2.5;
        high[last_ten] = close[last_ten] + 1.0;
        low[last_ten] = close[last_ten] - 1.0;
        check(&mut states, &times, &high, &low, &close, &volume, last_ten);

        close[2] += 1.75;
        high[2] = close[2] + 1.0;
        low[2] = close[2] - 1.0;
        check(&mut states, &times, &high, &low, &close, &volume, 2);

        times.insert(9, times[8] + 1_800);
        close.insert(9, 93.0);
        high.insert(9, 95.0);
        low.insert(9, 91.0);
        volume.insert(9, 3.0);
        check(&mut states, &times, &high, &low, &close, &volume, 9);

        times.truncate(23);
        close.truncate(23);
        high.truncate(23);
        low.truncate(23);
        volume.truncate(23);
        check(&mut states, &times, &high, &low, &close, &volume, 23);

        times = (0..31).map(|index| 86_400 + index * 1_800).collect();
        close = (0..31).map(|index| 80.0 + index as f64 * 0.75).collect();
        high = close.iter().map(|value| value + 3.0).collect();
        low = close.iter().map(|value| value - 2.0).collect();
        volume = (0..31).map(|index| (index % 4 + 1) as f64).collect();
        check(&mut states, &times, &high, &low, &close, &volume, 0);
    }

    #[test]
    fn new_studies_repair_gaps_across_sparse_checkpoints() {
        let mut states = all_test_states();
        let times = (0..1100).map(i64::from).collect::<Vec<_>>();
        let mut close = (0..1100)
            .map(|row| 100.0 + (row as f64 / 7.0).sin() * 4.0)
            .collect::<Vec<_>>();
        let mut high = close.iter().map(|value| value + 2.0).collect::<Vec<_>>();
        let mut low = close.iter().map(|value| value - 2.0).collect::<Vec<_>>();
        let volume = vec![1.0; 1100];
        let check = |states: &mut [(TestKind, IncrementalState)],
                     close: &[f64],
                     high: &[f64],
                     low: &[f64],
                     from| {
            assert_incremental_matches_full(
                states,
                IndicatorInput {
                    times: &times,
                    open: close,
                    high,
                    low,
                    close,
                    volume: &volume,
                },
                from,
            );
        };
        check(&mut states, &close, &high, &low, 0);
        close[1030] = f64::NAN;
        high[1030] = f64::NAN;
        low[1030] = f64::NAN;
        check(&mut states, &close, &high, &low, 1030);
        close[1030] = 99.0;
        high[1030] = 101.0;
        low[1030] = 97.0;
        check(&mut states, &close, &high, &low, 1030);
        close[1099] += 3.0;
        high[1099] += 3.0;
        low[1099] += 3.0;
        check(&mut states, &close, &high, &low, 1099);
    }

    #[test]
    fn every_study_handles_short_inputs_and_gap_repair() {
        let mut states = all_test_states();
        let times = (0..80).map(i64::from).collect::<Vec<_>>();
        let mut close = (0..80)
            .map(|row| 100.0 + row as f64 * 0.1 + (row as f64 * 0.37).sin())
            .collect::<Vec<_>>();
        let mut high = close.iter().map(|value| value + 1.0).collect::<Vec<_>>();
        let mut low = close.iter().map(|value| value - 1.0).collect::<Vec<_>>();
        let volume = vec![5.0; 80];
        let check = |states: &mut [(TestKind, IncrementalState)],
                     n: usize,
                     close: &[f64],
                     high: &[f64],
                     low: &[f64],
                     from: usize| {
            assert_incremental_matches_full(
                states,
                IndicatorInput {
                    times: &times[..n],
                    open: &close[..n],
                    high: &high[..n],
                    low: &low[..n],
                    close: &close[..n],
                    volume: &volume[..n],
                },
                from,
            );
        };
        for len in [0, 1, 4, 80] {
            check(&mut states, len, &close, &high, &low, 0);
        }
        for (row, value) in [
            (24, f64::NAN), // create a historical gap
            (32, f64::NAN), // create another gap inside the short windows
            (79, f64::NAN), // replace the tip with whitespace
            (79, 119.0),    // fill the tip
            (24, 112.0),    // fill the historical gap
            (32, 114.0),
        ] {
            close[row] = value;
            high[row] = if value.is_finite() {
                value + 1.0
            } else {
                f64::NAN
            };
            low[row] = if value.is_finite() {
                value - 1.0
            } else {
                f64::NAN
            };
            check(&mut states, 80, &close, &high, &low, row);
            if !value.is_finite() {
                for (kind, state) in &states {
                    for output in 0..state.output_count() {
                        if row >= state.output_from(output) {
                            assert!(
                                state.output(output)[row - state.output_from(output)].is_nan(),
                                "{kind:?} output {output} emits at gap row {row}"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn i1_and_i2_reference_fixture_covers_catalog_outputs() {
        // These values are a fixed external reference fixture. The assertions intentionally do
        // not call the dense formula functions, so a shared implementation defect cannot make
        // the incremental and reference paths agree by construction.
        let rows = 60;
        let times = (0..rows)
            .map(|index| index as i64 * 86_400)
            .collect::<Vec<_>>();
        let close = (0..rows)
            .map(|index| 100.0 + (index as f64 * 0.63).sin() * 5.0 + index as f64 * 0.08)
            .collect::<Vec<_>>();
        let open = close
            .iter()
            .enumerate()
            .map(|(index, value)| value + (index as f64 * 0.41).cos() * 0.7)
            .collect::<Vec<_>>();
        let high = close.iter().map(|value| value + 1.4).collect::<Vec<_>>();
        let low = close.iter().map(|value| value - 1.1).collect::<Vec<_>>();
        let volume = (0..rows)
            .map(|index| (index % 9 + 1) as f64 * 10.0)
            .collect::<Vec<_>>();
        let input = IndicatorInput {
            times: &times,
            open: &open,
            high: &high,
            low: &low,
            close: &close,
            volume: &volume,
        };
        let assert_final =
            |label: &str, mut state: IncrementalState, output: usize, expected: f64| {
                state.rebuild_from(input, 0);
                let actual = *state.output(output).last().expect("reference output row");
                assert!(
                    (actual - expected).abs() < 1e-9,
                    "{label}: {actual} != {expected}"
                );
            };

        // Independently calculated from the fixture OHLCV rows (not from dense indicator
        // implementations).
        assert_final("SMA", IncrementalState::sma(5), 0, 101.40892465759661);
        assert_final("EMA", IncrementalState::ema(5), 0, 101.96328975462541);
        assert_final("Volume", IncrementalState::volume(5, false), 0, 60.0);
        assert_final("Volume MA", IncrementalState::volume(5, false), 1, 40.0);
    }

    #[test]
    fn million_row_ema_runtime_is_sparse_and_tail_updates_are_constant_work() {
        let rows = 1_000_000;
        let times = (0..rows).map(|row| row as i64 * 60).collect::<Vec<_>>();
        let close = (0..rows)
            .map(|row| 100.0 + (row as f64 * 0.01).sin())
            .collect::<Vec<_>>();
        let high = close.iter().map(|value| value + 1.0).collect::<Vec<_>>();
        let low = close.iter().map(|value| value - 1.0).collect::<Vec<_>>();
        let input = IndicatorInput {
            times: &times,
            open: &close,
            high: &high,
            low: &low,
            close: &close,
            volume: &[],
        };
        let mut state = IncrementalState::ema(14);

        state.rebuild_from(input, 0);
        let canonical_output = state.take_output(0);
        // EMA(14) warms up over its first 13 rows.
        assert_eq!(canonical_output.len(), rows - 13);
        state.release_transfer_capacity();
        // Retained bytes scale with 1,024-row checkpoints, not rows.
        assert!(state.runtime_bytes() < 64 * 1024);
        assert!(
            state.runtime_bytes()
                <= 2 * rows.div_ceil(CHECKPOINT_INTERVAL)
                    * std::mem::size_of::<Checkpoint<EmaState>>()
        );
        assert_eq!(state.transfer_capacity_bytes(), 0);

        state.rebuild_from(input, rows - 1);
        assert_eq!(state.last_work_rows(), 1);
        state.release_transfer_capacity();

        state.rebuild_from(input, rows / 2);
        assert!(state.last_work_rows() >= rows / 2);
        assert!(state.last_work_rows() < rows / 2 + CHECKPOINT_INTERVAL);
    }

    fn all_test_states() -> Vec<(TestKind, IncrementalState)> {
        vec![
            (TestKind::Sma, IncrementalState::sma(5)),
            (TestKind::Ema, IncrementalState::ema(5)),
            (TestKind::Volume, IncrementalState::volume(5, false)),
        ]
    }
}
