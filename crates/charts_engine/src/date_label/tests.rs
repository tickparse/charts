use super::*;
use crate::{
    ChartInputEvent, ChartKey, DrawingInterval, InputDevice, InputModifiers, PointerInput,
    PriceScaleMode, SeriesKind, TimeHoursFormat,
};

const HOUR: i64 = 3_600;
const DAY: i64 = 86_400;

fn day(year: i64, month: u32, day: u32) -> i64 {
    days_from_civil(year, month, day).unwrap() * DAY
}

/// 2026-02-01, a Sunday, at 00:00 UTC.
fn feb1() -> i64 {
    day(2026, 2, 1)
}

fn layout(chart: &mut ChartEngine) {
    chart.recompute_layout_with_measure(true, |_, _| 48.0, |_, _| 48.0);
    chart.fit_content();
    chart.autoscale_visible();
}

/// Rising candles: bar `i` opens at `100 + i`, with high `+2`, low `-2`, close `+1`.
fn fixture(times: &[i64], interval: Option<(DrawingIntervalUnit, f64)>) -> ChartEngine {
    fixture_at(times, interval, 1.0)
}

fn fixture_at(
    times: &[i64],
    interval: Option<(DrawingIntervalUnit, f64)>,
    pixel_ratio: f64,
) -> ChartEngine {
    let mut chart = ChartEngine::new(800.0, 500.0, pixel_ratio);
    let (t, o, h, l, c) = columns(times);
    chart.set_series_data(0, &t, &o, &h, &l, &c).unwrap();
    chart.set_drawing_interval(interval.map(|(unit, value)| DrawingInterval { unit, value }));
    layout(&mut chart);
    chart
}

type Columns = (Vec<f64>, Vec<f64>, Vec<f64>, Vec<f64>, Vec<f64>);

fn columns(times: &[i64]) -> Columns {
    let open: Vec<f64> = (0..times.len()).map(|i| 100.0 + i as f64).collect();
    (
        times.iter().map(|&t| t as f64).collect(),
        open.clone(),
        open.iter().map(|v| v + 2.0).collect(),
        open.iter().map(|v| v - 2.0).collect(),
        open.iter().map(|v| v + 1.0).collect(),
    )
}

fn hourly() -> (Vec<i64>, ChartEngine) {
    let times: Vec<i64> = (0..24).map(|h| feb1() + h * HOUR).collect();
    let chart = fixture(&times, Some((DrawingIntervalUnit::Hours, 1.0)));
    (times, chart)
}

struct Painted {
    pane: usize,
    lines: Vec<String>,
    arrow_down: bool,
    tip_y: f64,
    left: f64,
    right: f64,
    /// Box top and bottom edges and each text line's y, in device px.
    top: f64,
    bottom: f64,
    text_ys: Vec<f64>,
}

/// Every painted date label: tooltip box, pointer, then its text lines.
fn painted(chart: &mut ChartEngine) -> Vec<Painted> {
    let frame = chart.build_frame();
    let mut found = Vec::new();
    for (pane, out) in frame.panes.iter().enumerate() {
        for (i, prim) in out.main.iter().enumerate() {
            let Prim::Triangle { a, c, .. } = prim else {
                continue;
            };
            let Some(Prim::RoundRect { x, y, w, h, .. }) = i.checked_sub(1).map(|j| &out.main[j])
            else {
                continue;
            };
            let (lines, text_ys): (Vec<String>, Vec<f64>) = out.main[i + 1..]
                .iter()
                .map_while(|prim| match prim {
                    Prim::Text { text, y, .. } => Some((text.clone(), f64::from(*y))),
                    _ => None,
                })
                .unzip();
            if lines.first().is_some_and(|line| line.contains('\'')) {
                found.push(Painted {
                    pane,
                    lines,
                    arrow_down: c[1] > a[1],
                    tip_y: f64::from(c[1]),
                    left: f64::from(*x),
                    right: f64::from(*x + *w),
                    top: f64::from(*y),
                    bottom: f64::from(*y + *h),
                    text_ys,
                });
            }
        }
    }
    found
}

fn lines(chart: &mut ChartEngine) -> Vec<String> {
    let mut labels = painted(chart);
    assert_eq!(labels.len(), 1, "exactly one date label paints");
    labels.remove(0).lines
}

#[test]
fn daily_bar_at_1700_shows_the_date_only_and_a_new_call_replaces_it() {
    let times: Vec<i64> = (0..10).map(|d| day(2026, 1, 26) + d * DAY).collect();
    let mut chart = fixture(&times, Some((DrawingIntervalUnit::Days, 1.0)));
    assert_eq!(
        chart.show_date_label((feb1() + 17 * HOUR) as f64),
        Some(feb1())
    );
    assert_eq!(lines(&mut chart), ["Sun 01 Feb '26"]);
    assert_eq!(chart.date_label_text().as_deref(), Some("Sun 01 Feb '26"));
    assert_eq!(chart.show_date_label(times[2] as f64), Some(times[2]));
    assert_eq!(lines(&mut chart), ["Wed 28 Jan '26"]);
}

#[test]
fn hourly_bar_at_1740_uses_zone_and_hour_format_but_not_the_time_formatter() {
    let (_, mut chart) = hourly();
    let bar = feb1() + 17 * HOUR;
    assert_eq!(chart.show_date_label((bar + 40 * 60) as f64), Some(bar));
    assert_eq!(lines(&mut chart), ["Sun 01 Feb '26", "17:00"]);
    assert_eq!(
        chart.date_label_text().as_deref(),
        Some("Sun 01 Feb '26 17:00")
    );
    chart.set_time_formatter(Some(Box::new(|_| Some("custom".to_string()))));
    assert_eq!(lines(&mut chart), ["Sun 01 Feb '26", "17:00"]);
    chart.set_time_hours_format(TimeHoursFormat::TwelveHours);
    assert_eq!(lines(&mut chart), ["Sun 01 Feb '26", "05:00 PM"]);
    chart.set_time_zone("Asia/Kolkata").unwrap();
    assert_eq!(lines(&mut chart), ["Sun 01 Feb '26", "10:30 PM"]);
}

#[test]
fn newest_bar_period_bounds_the_label_and_nothing_shows_outside_the_data() {
    let (times, mut chart) = hourly();
    let last = *times.last().unwrap();
    assert_eq!(chart.show_date_label((last + 1_800) as f64), Some(last));
    assert_eq!(chart.show_date_label((last + HOUR) as f64), None);
    assert!(painted(&mut chart).is_empty());
    assert_eq!(chart.date_label_text(), None);
    assert_eq!(chart.show_date_label((times[0] - 1) as f64), None);
    assert_eq!(chart.show_date_label(f64::NAN), None);
}

#[test]
fn a_time_in_a_weekend_gap_labels_the_nearest_bar() {
    let times: Vec<i64> = [2, 3, 4, 5, 6, 9, 10, 11, 12, 13]
        .iter()
        .map(|&d| day(2026, 2, d))
        .collect();
    let mut chart = fixture(&times, Some((DrawingIntervalUnit::Days, 1.0)));
    let friday = day(2026, 2, 6);
    let monday = day(2026, 2, 9);
    assert_eq!(
        chart.show_date_label((day(2026, 2, 7) + 10 * HOUR) as f64),
        Some(friday)
    );
    assert_eq!(lines(&mut chart), ["Fri 06 Feb '26"]);
    assert_eq!(
        chart.show_date_label((day(2026, 2, 8) + 20 * HOUR) as f64),
        Some(monday)
    );
}

#[test]
fn a_shortened_session_labels_its_last_bar_after_the_early_close() {
    let mut times = Vec::new();
    for (date, close) in [(2, 16), (3, 13), (4, 16)] {
        times.extend((9..close).map(|h| day(2026, 2, date) + h * HOUR));
    }
    let mut chart = fixture(&times, Some((DrawingIntervalUnit::Hours, 1.0)));
    let last_short = day(2026, 2, 3) + 12 * HOUR;
    assert_eq!(
        chart.show_date_label((day(2026, 2, 3) + 14 * HOUR + 1_800) as f64),
        Some(last_short)
    );
    assert_eq!(lines(&mut chart), ["Tue 03 Feb '26", "12:00"]);
}

#[test]
fn weekly_and_monthly_bars_contain_their_whole_period() {
    let weeks: Vec<i64> = (0..8).map(|w| day(2026, 2, 2) + w * 7 * DAY).collect();
    let mut chart = fixture(&weeks, Some((DrawingIntervalUnit::Weeks, 1.0)));
    assert_eq!(
        chart.show_date_label((day(2026, 2, 5) + 12 * HOUR) as f64),
        Some(weeks[0])
    );
    assert_eq!(lines(&mut chart), ["Mon 02 Feb '26"]);

    let months: Vec<i64> = (1..=6).map(|m| day(2026, m, 1)).collect();
    let mut chart = fixture(&months, Some((DrawingIntervalUnit::Months, 1.0)));
    assert_eq!(
        chart.show_date_label((day(2026, 3, 31) + 23 * HOUR) as f64),
        Some(months[2])
    );
    assert_eq!(lines(&mut chart), ["Sun 01 Mar '26"]);
    assert_eq!(
        chart.show_date_label(day(2026, 4, 1) as f64),
        Some(months[3])
    );
    assert_eq!(chart.show_date_label(day(2026, 7, 1) as f64), None);
}

#[test]
fn bars_without_a_fixed_interval_end_at_the_next_bar() {
    let start = feb1();
    let times = [start, start + 100, start + 400, start + 450];
    let mut chart = fixture(&times, None);
    assert_eq!(
        chart.show_date_label((start + 350) as f64),
        Some(start + 100)
    );
    // The newest bar lasts the median spacing (100 s).
    assert_eq!(
        chart.show_date_label((start + 549) as f64),
        Some(start + 450)
    );
    assert_eq!(chart.show_date_label((start + 550) as f64), None);
    // Ticks fix no period either.
    chart.set_drawing_interval(Some(DrawingInterval {
        unit: DrawingIntervalUnit::Ticks,
        value: 100.0,
    }));
    assert_eq!(
        chart.show_date_label((start + 350) as f64),
        Some(start + 100)
    );
}

#[test]
fn first_and_last_bars_keep_the_label_inside_the_chart() {
    let (times, mut chart) = hourly();
    for time in [times[0], *times.last().unwrap()] {
        assert_eq!(chart.show_date_label(time as f64), Some(time));
        let label = painted(&mut chart).remove(0);
        assert!(
            label.left >= 0.0 && label.right <= chart.pane_w,
            "{} {}",
            label.left,
            label.right
        );
    }
}

#[test]
fn split_panes_label_only_the_main_series_pane() {
    let (times, mut chart) = hourly();
    let line = chart.add_series(SeriesKind::Line);
    let (t, _, _, _, c) = columns(&times);
    chart.set_series_data(line, &t, &c, &c, &c, &c).unwrap();
    chart.add_pane(true).unwrap();
    chart.set_series_pane(line, 1, None);
    layout(&mut chart);
    chart.show_date_label(times[5] as f64).unwrap();
    let labels = painted(&mut chart);
    assert_eq!(labels.len(), 1);
    assert_eq!(labels[0].pane, 0);
}

fn tip_points_down_at(chart: &mut ChartEngine, y: f64) {
    let label = painted(chart).remove(0);
    assert!(label.arrow_down);
    assert!(
        label.tip_y < y && label.tip_y > y - TOOLTIP_GAP,
        "tip {} bar top {y}",
        label.tip_y
    );
}

#[test]
fn log_and_inverted_scales_point_at_the_drawn_top() {
    let (times, mut chart) = hourly();
    chart.set_price_scale_mode(0, false, PriceScaleMode::Logarithmic);
    layout(&mut chart);
    chart.show_date_label(times[3] as f64).unwrap();
    let high = chart.series_price_to_coordinate(0, 105.0).unwrap();
    tip_points_down_at(&mut chart, high);

    chart.set_price_scale_mode(0, false, PriceScaleMode::Normal);
    chart.set_price_scale_inverted(0, false, true);
    layout(&mut chart);
    let low = chart.series_price_to_coordinate(0, 101.0).unwrap();
    assert!(low < chart.series_price_to_coordinate(0, 105.0).unwrap());
    tip_points_down_at(&mut chart, low);
}

#[test]
fn a_bar_at_the_pane_top_flips_the_label_below() {
    let (times, mut chart) = hourly();
    chart.set_price_scale_margins(0, false, 0.0, 0.0);
    layout(&mut chart);
    let last = *times.last().unwrap();
    chart.show_date_label(last as f64).unwrap();
    let low = chart.series_price_to_coordinate(0, 121.0).unwrap();
    let label = painted(&mut chart).remove(0);
    assert!(!label.arrow_down);
    assert!(
        label.tip_y > low && label.tip_y < low + TOOLTIP_GAP,
        "tip {}",
        label.tip_y
    );
}

#[test]
fn the_label_hides_off_screen_and_follows_the_bar_back() {
    let (times, mut chart) = hourly();
    chart.show_date_label(times[0] as f64).unwrap();
    chart.set_visible_logical_range(10.0, 23.0);
    assert!(painted(&mut chart).is_empty());
    assert!(chart.date_label_text().is_some());
    chart.set_visible_logical_range(-2.0, 23.0);
    assert_eq!(lines(&mut chart), ["Sun 01 Feb '26", "00:00"]);
    // Older bars loading in front keep the label on the same bar.
    let mut older: Vec<i64> = (1..=5).rev().map(|h| feb1() - h * HOUR).collect();
    older.extend(&times);
    let (t, o, h, l, c) = columns(&older);
    let shift = |v: &Vec<f64>| v.iter().map(|x| x - 5.0).collect::<Vec<f64>>();
    chart
        .set_series_data(0, &t, &shift(&o), &shift(&h), &shift(&l), &shift(&c))
        .unwrap();
    layout(&mut chart);
    assert_eq!(lines(&mut chart), ["Sun 01 Feb '26", "00:00"]);
}

#[test]
fn full_data_replacement_keeps_only_the_same_bar_and_an_interval_change_drops_it() {
    let (times, mut chart) = hourly();
    let (t, o, mut h, l, c) = columns(&times);
    chart.show_date_label(times[4] as f64).unwrap();
    chart.set_series_data(0, &t, &o, &h, &l, &c).unwrap();
    assert!(chart.date_label_text().is_some());
    h[4] += 1.0;
    chart.set_series_data(0, &t, &o, &h, &l, &c).unwrap();
    assert_eq!(chart.date_label_text(), None);

    chart.show_date_label(times[4] as f64).unwrap();
    chart.set_drawing_interval(Some(DrawingInterval {
        unit: DrawingIntervalUnit::Minutes,
        value: 30.0,
    }));
    assert_eq!(chart.date_label_text(), None);
}

#[test]
fn escape_and_a_click_close_the_label_and_the_click_still_lands() {
    let (times, mut chart) = hourly();
    chart.show_date_label(times[4] as f64).unwrap();
    assert!(chart.input_key_down(ChartKey::Escape, InputModifiers::default(), false, 0.0));
    assert_eq!(chart.date_label_text(), None);

    chart.show_date_label(times[4] as f64).unwrap();
    chart.take_input_events();
    let pane = &chart.panes[0];
    let at = PointerInput {
        x: chart.pane_w / 2.0,
        y: pane.top + pane.height / 2.0,
        ..PointerInput::default()
    };
    chart.input_pointer_down(at, 1);
    chart.input_pointer_up(at);
    assert_eq!(chart.date_label_text(), None);
    assert!(
        chart
            .take_input_events()
            .iter()
            .any(|event| matches!(event, ChartInputEvent::Click { .. }))
    );
}

fn touch(id: u32, x: f64, y: f64, timestamp_ms: f64) -> PointerInput {
    PointerInput {
        id,
        device: InputDevice::Touch,
        x,
        y,
        timestamp_ms,
        ..PointerInput::default()
    }
}

#[test]
fn a_touch_tap_closes_the_label_also_while_touch_tracking() {
    let (times, mut chart) = hourly();
    let pane = &chart.panes[0];
    let (x, y) = (chart.pane_w / 2.0, pane.top + pane.height / 2.0);
    chart.show_date_label(times[4] as f64).unwrap();
    chart.input_pointer_down(touch(1, x, y, 100.0), 1);
    chart.input_pointer_up(touch(1, x, y, 120.0));
    assert_eq!(chart.date_label_text(), None, "a plain tap closes it");

    // Long-press into touch tracking: lifting that finger is not a tap and keeps the label.
    chart.show_date_label(times[4] as f64).unwrap();
    chart.input_pointer_down(touch(2, x, y, 2_000.0), 1);
    assert!(chart.input_tick(2_000.0 + crate::chart_input::TOUCH_LONG_PRESS_MS + 10.0));
    chart.input_pointer_up(touch(2, x, y, 2_600.0));
    assert!(chart.crosshair.is_some(), "tracking stays dormant");
    assert!(chart.date_label_text().is_some());
    // The tap that dismisses dormant tracking closes the label too.
    chart.input_pointer_down(touch(3, x + 60.0, y, 3_000.0), 1);
    chart.input_pointer_up(touch(3, x + 60.0, y, 3_020.0));
    assert_eq!(chart.crosshair, None);
    assert_eq!(chart.date_label_text(), None);
}

#[test]
fn a_moved_press_pans_and_keeps_the_label() {
    let (times, mut chart) = hourly();
    let pane = &chart.panes[0];
    let (x, y) = (chart.pane_w / 2.0, pane.top + pane.height / 2.0);
    chart.show_date_label(times[4] as f64).unwrap();
    let mouse = |x| PointerInput {
        x,
        y,
        ..PointerInput::default()
    };
    let before = chart.visible_logical_range();
    // Panning opens on the threshold sample and moves on the next one.
    chart.input_pointer_down(mouse(x), 1);
    chart.input_pointer_move(mouse(x + 10.0), true);
    chart.input_pointer_move(mouse(x + 40.0), true);
    chart.input_pointer_up(mouse(x + 40.0));
    assert_ne!(chart.visible_logical_range(), before, "the drag panned");
    assert!(chart.date_label_text().is_some());

    let before = chart.visible_logical_range();
    chart.input_pointer_down(touch(5, x, y, 5_000.0), 1);
    chart.input_pointer_move(touch(5, x - 10.0, y, 5_010.0), true);
    chart.input_pointer_move(touch(5, x - 40.0, y, 5_020.0), true);
    chart.input_pointer_up(touch(5, x - 40.0, y, 5_040.0));
    assert_ne!(chart.visible_logical_range(), before, "the swipe panned");
    assert!(chart.date_label_text().is_some());
}

#[test]
fn a_bar_scrolled_above_the_pane_keeps_the_box_inside_it() {
    let (times, mut chart) = hourly();
    chart.show_date_label(times[12] as f64).unwrap();
    // Bars sit at 100..125; a 0..50 range puts every bar above the pane top.
    chart.set_price_scale_visible_range(0, false, 0.0, 50.0);
    let high = chart.series_price_to_coordinate(0, 116.0).unwrap();
    let pane = &chart.panes[0];
    let (top, bottom) = (pane.top, pane.top + pane.height);
    assert!(high < top, "bar top {high} is above the pane top {top}");
    let label = painted(&mut chart).remove(0);
    assert!(
        label.top >= top && label.bottom <= bottom,
        "box {}..{} pane {top}..{bottom}",
        label.top,
        label.bottom
    );
}

#[test]
fn device_pixel_ratio_2_scales_the_tip_and_line_spacing() {
    let times: Vec<i64> = (0..24).map(|h| feb1() + h * HOUR).collect();
    let interval = Some((DrawingIntervalUnit::Hours, 1.0));
    let mut one = fixture_at(&times, interval, 1.0);
    let mut two = fixture_at(&times, interval, 2.0);
    for chart in [&mut one, &mut two] {
        chart.show_date_label(times[3] as f64).unwrap();
    }
    let high = two.series_price_to_coordinate(0, 105.0).unwrap();
    let (a, b) = (painted(&mut one).remove(0), painted(&mut two).remove(0));
    assert_eq!(b.lines, ["Sun 01 Feb '26", "03:00"]);
    assert!(b.arrow_down);
    assert!(
        b.tip_y < high * 2.0 && b.tip_y > (high - TOOLTIP_GAP) * 2.0,
        "device tip {} bar top {high} css",
        b.tip_y
    );
    assert!(
        (b.tip_y - a.tip_y * 2.0).abs() <= 1.0,
        "{} {}",
        a.tip_y,
        b.tip_y
    );
    assert_eq!(b.bottom - b.top, (a.bottom - a.top) * 2.0);
    let step = |label: &Painted| label.text_ys[1] - label.text_ys[0];
    assert!(step(&a) > 0.0);
    assert_eq!(step(&b), step(&a) * 2.0);
}

#[test]
fn whitespace_rows_next_to_the_hit_are_stepped_past() {
    let times: Vec<i64> = (0..24).map(|h| feb1() + h * HOUR).collect();
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    let (t, mut o, mut h, mut l, mut c) = columns(&times);
    for row in [10, 11] {
        for column in [&mut o, &mut h, &mut l, &mut c] {
            column[row] = f64::NAN;
        }
    }
    chart.set_series_data(0, &t, &o, &h, &l, &c).unwrap();
    chart.set_drawing_interval(Some(DrawingInterval {
        unit: DrawingIntervalUnit::Hours,
        value: 1.0,
    }));
    layout(&mut chart);
    assert_eq!(chart.show_date_label(times[10] as f64), Some(times[9]));
    assert_eq!(
        chart.show_date_label((times[11] + 1_800) as f64),
        Some(times[12])
    );
    // Without an interval the whitespace rows add no spacing either.
    chart.set_drawing_interval(None);
    assert_eq!(
        chart.show_date_label((times[9] + 1_000) as f64),
        Some(times[9])
    );
    assert_eq!(
        chart.show_date_label((times[23] + HOUR - 1) as f64),
        Some(times[23])
    );
    assert_eq!(chart.show_date_label((times[23] + HOUR) as f64), None);
}

#[test]
fn replay_never_reveals_a_later_bar_and_stepping_back_hides_the_label() {
    let (times, mut chart) = hourly();
    chart
        .set_replay_clock_micros(Some(times[5] * 1_000_000))
        .unwrap();
    assert_eq!(chart.show_date_label(times[8] as f64), None);
    assert_eq!(chart.show_date_label(times[5] as f64), Some(times[5]));
    assert_eq!(lines(&mut chart), ["Sun 01 Feb '26", "05:00"]);
    chart
        .set_replay_clock_micros(Some(times[3] * 1_000_000))
        .unwrap();
    assert!(painted(&mut chart).is_empty());
    assert_eq!(chart.date_label_text(), None);
}

#[test]
fn the_label_is_never_saved_or_undone() {
    let (times, mut chart) = hourly();
    let before = chart.export_state_json().unwrap();
    chart.show_date_label(times[4] as f64).unwrap();
    assert_eq!(chart.export_state_json().unwrap(), before);
    assert!(!chart.can_undo());
}
