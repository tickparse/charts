//! The date label a host jump shows on one bar of the main price series: the date on line one and
//! the time on line two ("Sun 01 Feb '26" / "17:00"), drawn with the trading tooltip chrome so
//! every executor paints it from the same ordered frame. View state only: it is never saved in
//! chart state, drawings, sync or undo.

use crate::frame::median_bar_interval;
use crate::frame::trading_geometry::{TOOLTIP_GAP, TradingChipLayout};
use crate::{ChartEngine, DrawingIntervalUnit};
use charts_core::format::time_formatter::{format_clock, format_date_with_options};
use charts_core::model::data_layer::SeriesId;
use charts_core::model::plot_list::{MismatchDirection, PlotValueIndex};
use charts_core::scale::time_tick_marks::{civil_from_timestamp, days_from_civil};
use charts_render::draw_list::Prim;

/// The fixed layout of line one; a host `time_formatter` never changes it.
const DATE_PATTERN: &str = "ddd dd MMM ''yy";

/// The labelled bar. The bar is stored by time, never by index, so the label follows it through
/// panning, zooming, resizing and older bars loading in front of it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct DateLabel {
    series: SeriesId,
    time: i64,
    /// Canonical OHLC at show time; a full data replacement keeps the label only if they remain.
    ohlc: [f64; 4],
    date_only: bool,
}

/// The labelled bar on screen: pane, bar center x and the drawn candle's top and bottom y.
struct Anchor {
    pane: usize,
    x: f64,
    top: f64,
    bottom: f64,
}

/// Bar length the host interval fixes.
#[derive(Clone, Copy)]
enum Period {
    Seconds(i64),
    Months(i64),
}

/// The newest bar times [`median_bar_interval`] reads.
const RECENT_BARS: usize = 11;

/// The newest [`RECENT_BARS`] bar times, oldest first, right-aligned in the array, and how many
/// there are. Whitespace rows are skipped without copying the history.
fn recent_bar_times(times: &[i64], is_bar: impl Fn(usize) -> bool) -> ([i64; RECENT_BARS], usize) {
    let mut recent = [0; RECENT_BARS];
    let mut count = 0;
    for row in (0..times.len())
        .rev()
        .filter(|&row| is_bar(row))
        .take(RECENT_BARS)
    {
        count += 1;
        recent[RECENT_BARS - count] = times[row];
    }
    (recent, count)
}

/// `start` moved by whole calendar months, clamping the day to the target month's length.
fn add_months(start: i64, months: i64) -> i64 {
    let (year, month, day) = civil_from_timestamp(start);
    let total = year * 12 + i64::from(month) - 1 + months;
    let (year, month) = (total.div_euclid(12), (total.rem_euclid(12) + 1) as u32);
    let days = (1..=day)
        .rev()
        .find_map(|day| days_from_civil(year, month, day))
        .unwrap_or(0);
    days.saturating_mul(86_400)
        .saturating_add(start.rem_euclid(86_400))
}

impl ChartEngine {
    /// Show the date label on the main price series bar whose period contains `time` (UTC
    /// seconds) and return that bar's time. A time in a gap between bars labels the nearest bar.
    /// Before the first bar, after the newest bar's period, or past the replay clock nothing
    /// shows and `None` returns. A new call replaces the label; the chart does not scroll.
    pub fn show_date_label(&mut self, time: f64) -> Option<i64> {
        let label = self.date_label_bar(time);
        if self.date_label.is_some() || label.is_some() {
            self.invalidate_frame_overlay();
        }
        self.date_label = label;
        label.map(|label| label.time)
    }

    /// Remove the date label. Returns whether one was showing.
    pub fn clear_date_label(&mut self) -> bool {
        let had = self.date_label.take().is_some();
        if had {
            self.invalidate_frame_overlay();
        }
        had
    }

    /// The label's text for screen readers ("Sun 01 Feb '26 17:00"), or `None` while no label
    /// is active or replay hides its bar.
    pub fn date_label_text(&self) -> Option<String> {
        let label = self.date_label?;
        self.date_label_anchor(&label)?;
        Some(match self.date_label_lines(&label) {
            (date, Some(time)) => format!("{date} {time}"),
            (date, None) => date,
        })
    }

    /// A full replacement of `id`'s data keeps the label only while the same bar, with the same
    /// OHLC, remains.
    pub(crate) fn date_label_after_replacement(&mut self, id: SeriesId) {
        let Some(label) = self.date_label.filter(|label| label.series == id) else {
            return;
        };
        let kept = self
            .data
            .series_raw_history(id)
            .is_some_and(|(times, columns)| {
                times.binary_search(&label.time).is_ok_and(|row| {
                    columns
                        .iter()
                        .zip(label.ohlc)
                        .all(|(column, value)| column[row].to_bits() == value.to_bits())
                })
            });
        if !kept {
            self.clear_date_label();
        }
    }

    /// Paint the label above the bar's drawn top, below its bottom when the pane has no room
    /// above, always inside the pane; nothing while the bar is off screen.
    pub(crate) fn build_date_label_frame(
        &self,
        pane_index: usize,
        hpr: f64,
        vpr: f64,
        out: &mut Vec<Prim>,
    ) {
        let Some(label) = self.date_label else {
            return;
        };
        let Some(anchor) = self
            .date_label_anchor(&label)
            .filter(|anchor| anchor.pane == pane_index && (0.0..=self.pane_w).contains(&anchor.x))
        else {
            return;
        };
        let Some(pane) = self.panes.get(pane_index) else {
            return;
        };
        let (text, lines) = match self.date_label_lines(&label) {
            (date, Some(time)) => (format!("{date}\n{time}"), 2),
            (date, None) => (date, 1),
        };
        let height = Self::trading_tooltip_height(self.options.get().layout.font_size, lines);
        let min_y = pane.top + 2.0;
        let max_y = (pane.top + pane.height - 2.0 - height).max(min_y);
        let above = anchor.top - TOOLTIP_GAP - height;
        // A bar scrolled past either pane edge still keeps the box inside the pane.
        let (y, arrow_down) = if above >= min_y {
            (above.clamp(min_y, max_y), true)
        } else {
            ((anchor.bottom + TOOLTIP_GAP).clamp(min_y, max_y), false)
        };
        let layout = TradingChipLayout {
            x: anchor.x,
            y,
            hpr,
            vpr,
        };
        self.push_trading_tooltip_box(out, &text, layout, arrow_down);
    }

    fn date_label_bar(&self, time: f64) -> Option<DateLabel> {
        if !time.is_finite() {
            return None;
        }
        let time = time.floor() as i64;
        let series = self.primary_series()?;
        if !self.pane_uses_financial_time(series.pane_index)
            || self
                .replay_clock_micros()
                .is_some_and(|clock| time > clock.div_euclid(1_000_000))
        {
            return None;
        }
        // Replay-visible rows only, so a replay never reveals a later bar.
        let (times, columns) = self.data.series_data(series.id)?;
        // Whitespace rows (every column NaN) are not bars; step past them next to the hit.
        let is_bar = |row: usize| !columns.iter().all(|column| column[row].is_nan());
        let bar = (0..times.partition_point(|&start| start <= time))
            .rev()
            .find(|&row| is_bar(row))?;
        let next = (bar + 1..times.len()).find(|&row| is_bar(row));
        let (recent, count) = recent_bar_times(times, is_bar);
        let recent = &recent[RECENT_BARS - count..];
        let end = self.date_label_period_end(times[bar], next.map(|row| times[row]), recent);
        let row = if time < end {
            bar
        } else {
            let next = next?;
            if time - end <= times[next] - time {
                bar
            } else {
                next
            }
        };
        Some(DateLabel {
            series: series.id,
            time: times[row],
            ohlc: columns.map(|column| column[row]),
            date_only: self.date_label_date_only(recent),
        })
    }

    /// The bar length the host interval fixes; ticks, ranges and no interval fix none.
    fn date_label_period(&self) -> Option<Period> {
        let interval = self.drawing_interval?;
        let unit = match interval.unit {
            DrawingIntervalUnit::Seconds => 1.0,
            DrawingIntervalUnit::Minutes => 60.0,
            DrawingIntervalUnit::Hours => 3_600.0,
            DrawingIntervalUnit::Days => 86_400.0,
            DrawingIntervalUnit::Weeks => 604_800.0,
            DrawingIntervalUnit::Months => {
                return Some(Period::Months(interval.value.round().max(1.0) as i64));
            }
            DrawingIntervalUnit::Ticks | DrawingIntervalUnit::Ranges => return None,
        };
        Some(Period::Seconds(
            (interval.value * unit).round().max(1.0) as i64
        ))
    }

    /// Exclusive end of the period of the bar opening at `start`. Without a fixed interval a bar
    /// lasts until the `next` one, and the newest bar for the median spacing of the `recent` bar
    /// times.
    fn date_label_period_end(&self, start: i64, next: Option<i64>, recent: &[i64]) -> i64 {
        match self.date_label_period() {
            Some(Period::Seconds(seconds)) => start.saturating_add(seconds),
            Some(Period::Months(months)) => add_months(start, months),
            None => next
                .or_else(|| {
                    median_bar_interval(recent).map(|span| start.saturating_add(span as i64))
                })
                .unwrap_or(start.saturating_add(1)),
        }
    }

    fn date_label_date_only(&self, recent: &[i64]) -> bool {
        match self.date_label_period() {
            Some(Period::Seconds(seconds)) => seconds >= 86_400,
            Some(Period::Months(_)) => true,
            None => median_bar_interval(recent).is_some_and(|span| span >= 86_400.0),
        }
    }

    /// The labelled bar's position, or `None` once it is no longer on the main series (replay
    /// stepped back past it, or the main series changed).
    fn date_label_anchor(&self, label: &DateLabel) -> Option<Anchor> {
        let series = self
            .primary_series()
            .filter(|series| series.id == label.series)?;
        let index = self.time_to_index(label.time as f64, false)?;
        let plot = self.data.plot(series.id);
        let row = plot.search(index, MismatchDirection::None)?;
        let (high, low) = self.heikin_ashi_row(series.id, row).map_or_else(
            || {
                (
                    plot.value_at(row, PlotValueIndex::High),
                    plot.value_at(row, PlotValueIndex::Low),
                )
            },
            |values| (values[1], values[2]),
        );
        let high = self.series_price_to_coordinate(series.id, high)?;
        let low = self.series_price_to_coordinate(series.id, low)?;
        if !high.is_finite() || !low.is_finite() {
            return None;
        }
        // An inverted scale draws the low on top, so the top is whichever end paints higher.
        Some(Anchor {
            pane: series.pane_index,
            x: self
                .time_scale
                .index_to_coordinate(index + i64::from(series.bar_offset)),
            top: high.min(low),
            bottom: high.max(low),
        })
    }

    /// Line one is the date, line two the time of day unless bars are daily or longer, in the
    /// chart's time zone, names and hour convention.
    fn date_label_lines(&self, label: &DateLabel) -> (String, Option<String>) {
        let zone = self.axis_time_zone();
        let date = format_date_with_options(
            label.time,
            DATE_PATTERN,
            &self.month_names,
            &self.weekday_names,
            zone,
        );
        let time = (!label.date_only).then(|| {
            zone.local_parts(label.time).map_or_else(
                || "--:--".to_string(),
                |parts| format_clock(parts.hour, parts.minute, None, self.time_hours_format),
            )
        });
        (date, time)
    }
}

#[cfg(test)]
mod tests;
