//! Headless-engine unit tests (extracted from `lib.rs`; `super` is the crate root).

use super::*;
use charts_render::canvas2d::{Canvas2d, Viewport, execute};
use charts_render::color::Color;

#[derive(Default)]
struct CountingCanvas {
    calls: usize,
}

impl Canvas2d for CountingCanvas {
    fn set_fill_solid(&mut self, _color: Color) {
        self.calls += 1;
    }
    fn set_fill_vgradient(&mut self, _y_top: f32, _y_bottom: f32, _top: Color, _bottom: Color) {
        self.calls += 1;
    }
    fn set_stroke(&mut self, _color: Color) {
        self.calls += 1;
    }
    fn set_line_width(&mut self, _width: f32) {
        self.calls += 1;
    }
    fn set_line_dash(&mut self, _pattern: &[f32]) {
        self.calls += 1;
    }
    fn fill_rect(&mut self, _x: f32, _y: f32, _w: f32, _h: f32) {
        self.calls += 1;
    }
    fn begin_path(&mut self) {
        self.calls += 1;
    }
    fn move_to(&mut self, _x: f32, _y: f32) {
        self.calls += 1;
    }
    fn line_to(&mut self, _x: f32, _y: f32) {
        self.calls += 1;
    }
    fn close_path(&mut self) {
        self.calls += 1;
    }
    fn arc(&mut self, _cx: f32, _cy: f32, _r: f32, _start: f32, _end: f32) {
        self.calls += 1;
    }
    fn stroke(&mut self) {
        self.calls += 1;
    }
    fn fill(&mut self) {
        self.calls += 1;
    }
    fn fill_rotated_text(
        &mut self,
        _: &str,
        _: f32,
        _: f32,
        _: &str,
        _: Color,
        _: charts_render::draw_list::TextAlign,
        _: f32,
    ) {
        self.calls += 1;
    }
}

#[test]
fn constructs_without_a_browser_or_gpu() {
    let chart = ChartEngine::new(800.0, 500.0, 2.0);
    assert_eq!(chart.series.len(), 1);
    assert_eq!(chart.panes.len(), 1);
    assert_eq!(chart.css_width, 800.0);
    assert_eq!(chart.dpr, 2.0);
}

#[test]
fn heikin_ashi_live_tip_updates_recompute_only_the_tip_rows() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    let rows = 2_000;
    let times = (0..rows).map(|row| 60.0 * row as f64).collect::<Vec<_>>();
    let close = (0..rows)
        .map(|row| 100.0 + (row as f64 * 0.37).sin() * 4.0)
        .collect::<Vec<_>>();
    let open = close.iter().map(|value| value - 0.5).collect::<Vec<_>>();
    let high = close.iter().map(|value| value + 1.0).collect::<Vec<_>>();
    let low = open.iter().map(|value| value - 1.0).collect::<Vec<_>>();
    chart
        .set_series_data(0, &times, &open, &high, &low, &close)
        .expect("valid candlestick data");
    assert!(chart.series_apply_options_json(0, r#"{"heikin_ashi":true}"#));
    chart.time_scale.fit_content();
    chart.build_frame();
    assert!(chart.heikin_ashi_row(0, 0).is_some());
    let computed = |chart: &ChartEngine| {
        chart
            .series_entry(0)
            .unwrap()
            .heikin_ashi_cache
            .borrow()
            .computed_rows()
    };
    let baseline = computed(&chart);
    assert_eq!(baseline, rows);

    let tip = 60.0 * (rows - 1) as f64;
    assert!(chart.update_series_bar(0, tip, [99.0, 104.0, 98.0, 103.0]));
    assert!(chart.update_series_bar(0, tip + 60.0, [103.0, 105.0, 101.0, 102.0]));
    chart.build_frame();
    assert_eq!(
        chart.heikin_ashi_row(0, rows - 1).map(|row| row[3]),
        Some(101.0)
    );
    assert_eq!(computed(&chart), baseline + 2);

    // The projection is time-preserving and equals a projection rebuilt from scratch.
    let (row_times, columns) = chart.data.series_data(0).unwrap();
    assert_eq!(row_times.len(), rows + 1);
    let mut rebuilt = heikin_ashi::HeikinAshiCache::default();
    for row in 0..=rows {
        assert_eq!(
            chart.heikin_ashi_row(0, row),
            rebuilt.row(0, columns, row),
            "row {row}"
        );
    }
}

#[test]
fn heikin_ashi_frame_projection_preserves_raw_queries() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    let times = [1.0, 2.0];
    let open = [10.0, 12.0];
    let high = [14.0, 16.0];
    let low = [8.0, 10.0];
    let close = [12.0, 14.0];
    chart
        .set_series_data(0, &times, &open, &high, &low, &close)
        .expect("valid candlestick data");
    assert!(chart.series_apply_options_json(0, r#"{"heikin_ashi":true}"#));
    chart.time_scale.fit_content();
    chart.build_frame();

    assert_eq!(chart.heikin_ashi_row(0, 0), Some([11.0, 14.0, 8.0, 11.0]));
    assert_eq!(chart.heikin_ashi_row(0, 1), Some([11.0, 16.0, 10.0, 13.0]));
    let (_, raw_columns) = chart.data.series_data(0).expect("raw series data");
    assert_eq!(raw_columns[0], &open);
    assert_eq!(raw_columns[1], &high);
    assert_eq!(raw_columns[2], &low);
    assert_eq!(raw_columns[3], &close);
}

#[test]
fn series_kind_selects_canonical_scalar_storage_without_collapsing_flat_ohlc() {
    let mut chart = ChartEngine::new(800.0, 600.0, 1.0);
    let times = [1.0, 2.0, 3.0];
    let values = [10.0, 10.0, 10.0];
    chart
        .set_series_data(0, &times, &values, &values, &values, &values)
        .unwrap();
    assert_eq!(
        chart
            .data_layer()
            .series_memory_usage(0)
            .unwrap()
            .canonical_value_bytes,
        3 * 4 * std::mem::size_of::<f64>()
    );

    let line = chart.add_series(SeriesKind::Line);
    chart
        .set_series_data(line, &times, &values, &values, &values, &values)
        .unwrap();
    assert_eq!(
        chart
            .data_layer()
            .series_memory_usage(line)
            .unwrap()
            .canonical_value_bytes,
        3 * std::mem::size_of::<f64>()
    );
}

#[test]
fn pane_layout_is_host_independent() {
    let mut pane = Pane::new();
    pane.top = 100.0;
    pane.height = 200.0;
    pane.layout();
    pane.price_scale.apply_autoscale_range(
        Some(charts_core::model::price_range::PriceRange::new(0.0, 2.0)),
        0.01,
    );
    let y = pane.price_scale.price_to_coordinate(1.0, 1.0);
    assert!(y.is_finite() && (100.0..=300.0).contains(&y));
}

#[test]
fn ingests_data_without_a_host_runtime() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    let report = chart
        .set_series_data(
            0,
            &[3.0, 1.0, 2.0],
            &[12.0, 10.0, 11.0],
            &[13.0, 11.0, 12.0],
            &[9.0, 8.0, 10.0],
            &[11.0, 10.0, 11.5],
        )
        .unwrap();
    assert!(report.reordered);
    assert_eq!(chart.data.merged_times(), &[1, 2, 3]);
    chart.time_scale.set_width(800.0);
    chart.fit_content();
    assert!(chart.time_scale.visible_logical_range().is_some());
    let frame = chart.build_frame();
    assert_eq!(frame.panes.len(), 1);
    assert!(!frame.panes[0].main.is_empty());
}

fn installed_tick_weights(chart: &mut ChartEngine) -> Vec<u8> {
    let mut weights = chart
        .tick_marks
        .build(1.0, 0.0)
        .iter()
        .map(|mark| (mark.index as usize, mark.weight))
        .collect::<Vec<_>>();
    weights.sort_unstable_by_key(|(index, _)| *index);
    weights.into_iter().map(|(_, weight)| weight).collect()
}

#[test]
fn timestamp_replacement_rebuilds_weights_for_every_sequence_change() {
    use charts_core::scale::time_tick_marks::fill_weights_for_points;

    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    let values = [1.0; 4];
    let install = |chart: &mut ChartEngine, times: &[f64]| {
        chart
            .set_series_data(0, times, &values, &values, &values, &values)
            .unwrap();
    };
    let expected = |times: &[i64]| {
        let mut weights = vec![0; times.len()];
        fill_weights_for_points(times, &mut weights, 0);
        weights
    };

    install(&mut chart, &[0.0, 60.0, 120.0, 86_400.0]);
    assert_eq!(
        installed_tick_weights(&mut chart),
        expected(&[0, 60, 120, 86_400])
    );

    // Same length and endpoints, but different interior calendar boundaries.
    install(&mut chart, &[0.0, 3_600.0, 7_200.0, 86_400.0]);
    let interior = installed_tick_weights(&mut chart);
    assert_eq!(interior, expected(&[0, 3_600, 7_200, 86_400]));

    install(&mut chart, &[-60.0, 3_600.0, 7_200.0, 86_400.0]);
    assert_eq!(
        installed_tick_weights(&mut chart),
        expected(&[-60, 3_600, 7_200, 86_400])
    );

    install(&mut chart, &[-60.0, 3_600.0, 7_200.0, 172_800.0]);
    assert_eq!(
        installed_tick_weights(&mut chart),
        expected(&[-60, 3_600, 7_200, 172_800])
    );

    // Identical timestamps and a current-bar value replacement keep the time generation stable.
    let generation = chart.synced_time_points_generation;
    let before = installed_tick_weights(&mut chart);
    install(&mut chart, &[-60.0, 3_600.0, 7_200.0, 172_800.0]);
    assert_eq!(chart.synced_time_points_generation, generation);
    assert_eq!(installed_tick_weights(&mut chart), before);
    assert!(chart.update_series_bar(0, 172_800.0, [2.0; 4]));
    assert_eq!(chart.synced_time_points_generation, generation);
    assert_eq!(installed_tick_weights(&mut chart), before);

    assert!(chart.update_series_bar(0, 259_200.0, [3.0; 4]));
    assert_ne!(chart.synced_time_points_generation, generation);
    assert_eq!(
        installed_tick_weights(&mut chart),
        expected(&[-60, 3_600, 7_200, 172_800, 259_200])
    );
}

// Compare installed tick weights, not only the visible subset selected by the time-axis layout.
#[derive(Debug, PartialEq)]
struct AxisSyncSnapshot {
    marks: Vec<(i64, u8)>,
    points_len: usize,
    base_index: i64,
    first: Option<i64>,
    last: Option<i64>,
    labels: Vec<AxisLabel>,
}

fn axis_sync_snapshot(chart: &mut ChartEngine) -> AxisSyncSnapshot {
    let marks = chart
        .tick_marks
        .build(1.0, 0.0)
        .iter()
        .map(|mark| (mark.index, mark.weight))
        .collect();
    let points_len = chart.time_scale.points_len();
    let base_index = chart.time_scale.base_index();
    let first = chart.synced_first_time;
    let last = chart.synced_last_time;
    let labels = chart
        .build_axis_frame(
            80.0,
            |text, _| text.len() as f64 * 7.0,
            |text, _| text.len() as f64 * 6.0,
        )
        .labels
        .into_iter()
        .filter(|label| label.y >= chart.css_height - chart.time_axis_height())
        .collect();
    AxisSyncSnapshot {
        marks,
        points_len,
        base_index,
        first,
        last,
        labels,
    }
}

#[test]
fn irregular_append_reclassifies_first_tick_like_fresh_install() {
    let mut chart = ChartEngine::new(900.0, 400.0, 1.0);
    chart.time_scale.set_width(800.0);
    let initial = [86_280.0, 86_340.0, 86_400.0, 86_460.0];
    chart
        .set_series_data(0, &initial, &initial, &initial, &initial, &initial)
        .unwrap();
    assert!(chart.update_series_bar(0, 172_800.0, [172_800.0; 4]));

    let final_times = [86_280.0, 86_340.0, 86_400.0, 86_460.0, 172_800.0];
    let mut fresh = ChartEngine::new(900.0, 400.0, 1.0);
    fresh.time_scale.set_width(800.0);
    fresh
        .set_series_data(
            0,
            &final_times,
            &final_times,
            &final_times,
            &final_times,
            &final_times,
        )
        .unwrap();
    fresh.set_right_offset(chart.right_offset());
    assert_eq!(installed_tick_weights(&mut fresh), [32, 20, 50, 20, 50]);
    assert_eq!(
        axis_sync_snapshot(&mut chart),
        axis_sync_snapshot(&mut fresh)
    );
}

#[test]
fn capped_batch_append_rebuilds_shifted_tick_weights() {
    let mut chart = ChartEngine::new(900.0, 400.0, 1.0);
    chart.time_scale.set_width(800.0);
    let initial = (0..10)
        .map(|i| 86_280.0 + i as f64 * 61.0)
        .collect::<Vec<_>>();
    chart
        .set_series_data(0, &initial, &initial, &initial, &initial, &initial)
        .unwrap();
    assert!(chart.set_series_max_points(0, Some(64)));
    let rows = (0..60)
        .map(|i| {
            let time = 172_800.0 + i as f64 * 3_600.0;
            (time, [time; 4])
        })
        .collect::<Vec<_>>();
    assert_eq!(chart.update_series_bars(0, rows), 60);
    let retained = chart
        .data
        .merged_times()
        .iter()
        .map(|&t| t as f64)
        .collect::<Vec<_>>();
    assert_eq!(retained.len(), 62);
    let mut fresh = ChartEngine::new(900.0, 400.0, 1.0);
    fresh.time_scale.set_width(800.0);
    fresh
        .set_series_data(0, &retained, &retained, &retained, &retained, &retained)
        .unwrap();
    fresh.set_right_offset(chart.right_offset());
    assert_eq!(
        axis_sync_snapshot(&mut chart),
        axis_sync_snapshot(&mut fresh)
    );
}

#[test]
fn seeded_irregular_axis_mutations_match_fresh_install() {
    // Fixed xorshift seed; spacings span near-duplicates, minute/day boundaries and weeks.
    let mut seed = 0x7ac3_19d2_4e86_502bu64;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    let cadences = [1, 2, 59, 60, 61, 299, 300, 3_600, 43_200, 86_400, 604_800];
    for projection in [0, 1, -1] {
        let mut times = vec![86_280.0, 86_340.0, 86_400.0, 86_460.0];
        let mut values = times.clone();
        let mut chart = ChartEngine::new(900.0, 400.0, 1.0);
        chart.time_scale.set_width(800.0);
        if projection > 0 {
            chart.set_future_time_projection(Some(60), 3);
        } else if projection < 0 {
            chart.set_past_time_projection(Some(60), 3);
        }
        chart
            .set_series_data(0, &times, &values, &values, &values, &values)
            .unwrap();
        let compare = |chart: &mut ChartEngine, times: &[f64], values: &[f64], step: &str| {
            let mut fresh = ChartEngine::new(900.0, 400.0, 1.0);
            fresh.time_scale.set_width(800.0);
            if projection > 0 {
                fresh.set_future_time_projection(Some(60), 3);
            } else if projection < 0 {
                fresh.set_past_time_projection(Some(60), 3);
            }
            fresh
                .set_series_data(0, times, values, values, values, values)
                .unwrap();
            fresh.set_right_offset(chart.right_offset());
            assert_eq!(
                axis_sync_snapshot(chart),
                axis_sync_snapshot(&mut fresh),
                "{step}, projection {projection}, times {times:?}"
            );
        };
        compare(&mut chart, &times, &values, "initial");
        for round in 0..40 {
            let cadence = cadences[next() as usize % cadences.len()] as f64;
            let last = times.last().copied().unwrap();
            times.push(last + cadence);
            values.push(last + cadence);
            assert!(chart.update_series_bar(0, last + cadence, [last + cadence; 4]));
            compare(&mut chart, &times, &values, &format!("{round} append"));

            let tip = times.len() - 1;
            values[tip] += (next() % 3 + 1) as f64;
            assert!(chart.update_series_bar(0, times[tip], [values[tip]; 4]));
            compare(&mut chart, &times, &values, &format!("{round} tip"));

            let middle = 1 + next() as usize % (times.len() - 2);
            values[middle] += 1.0;
            assert!(chart.update_series_bar(0, times[middle], [values[middle]; 4]));
            compare(&mut chart, &times, &values, &format!("{round} correction"));

            if let Some((index, window)) = times
                .windows(2)
                .enumerate()
                .find(|(_, pair)| pair[1] - pair[0] >= 2.0)
            {
                let inserted = window[0] + ((window[1] - window[0]) / 2.0).floor();
                times.insert(index + 1, inserted);
                values.insert(index + 1, inserted);
                assert!(chart.update_series_bar(0, inserted, [inserted; 4]));
                compare(&mut chart, &times, &values, &format!("{round} mid insert"));
            }

            assert_eq!(chart.series_pop(0, 1), Some(times.len() - 1));
            times.pop();
            values.pop();
            compare(&mut chart, &times, &values, &format!("{round} pop"));

            if times.len() > 8 {
                let limit = 4 + next() as usize % 5;
                assert!(chart.set_series_max_points(0, Some(limit)));
                times.drain(..times.len() - limit);
                values.drain(..values.len() - limit);
                compare(&mut chart, &times, &values, &format!("{round} trim"));
                assert!(chart.set_series_max_points(0, None));
            }
            // An append batch can grow the retained series while trimming its front
            // in the same transaction, unlike an explicit set_series_max_points trim.
            if round % 8 == 0 && times.len() < 60 {
                assert!(chart.set_series_max_points(0, Some(64)));
                let count = 70 - times.len();
                let mut rows = Vec::with_capacity(count);
                for _ in 0..count {
                    let cadence = cadences[next() as usize % cadences.len()] as f64;
                    let time = times.last().unwrap() + cadence;
                    times.push(time);
                    values.push(time);
                    rows.push((time, [time; 4]));
                }
                assert_eq!(chart.update_series_bars(0, rows), count);
                times.drain(..times.len() - 62);
                values.drain(..values.len() - 62);
                compare(
                    &mut chart,
                    &times,
                    &values,
                    &format!("{round} capped batch"),
                );
                assert!(chart.set_series_max_points(0, None));
            }
        }
    }
}

#[test]
fn irregular_second_series_union_reclassifies_first_tick_on_add_and_remove() {
    let base = [86_280.0, 86_340.0, 86_400.0, 86_460.0];
    let other = [86_280.0, 172_800.0];
    for projection in [0, 1, -1] {
        let mut chart = ChartEngine::new(900.0, 400.0, 1.0);
        chart.time_scale.set_width(800.0);
        if projection > 0 {
            chart.set_future_time_projection(Some(60), 3);
        } else if projection < 0 {
            chart.set_past_time_projection(Some(60), 3);
        }
        chart
            .set_series_data(0, &base, &base, &base, &base, &base)
            .unwrap();
        let second = chart.add_series(SeriesKind::Line);
        chart
            .set_series_data(second, &other, &other, &other, &other, &other)
            .unwrap();
        let mut fresh = ChartEngine::new(900.0, 400.0, 1.0);
        fresh.time_scale.set_width(800.0);
        if projection > 0 {
            fresh.set_future_time_projection(Some(60), 3);
        } else if projection < 0 {
            fresh.set_past_time_projection(Some(60), 3);
        }
        fresh
            .set_series_data(0, &base, &base, &base, &base, &base)
            .unwrap();
        let fresh_second = fresh.add_series(SeriesKind::Line);
        fresh
            .set_series_data(fresh_second, &other, &other, &other, &other, &other)
            .unwrap();
        fresh.set_right_offset(chart.right_offset());
        assert_eq!(
            axis_sync_snapshot(&mut chart),
            axis_sync_snapshot(&mut fresh),
            "add {projection}"
        );
        assert!(chart.remove_series(second));
        assert!(fresh.remove_series(fresh_second));
        assert_eq!(
            axis_sync_snapshot(&mut chart),
            axis_sync_snapshot(&mut fresh),
            "remove {projection}"
        );
    }
}

#[test]
fn incremental_axis_matches_fresh_install_across_mutations_and_projections() {
    let base = [86_160.0, 86_220.0, 86_280.0, 86_340.0];
    let mut times = base.to_vec();
    let mut values = vec![10.0, 11.0, 12.0, 13.0];
    for projection in [0, 1, -1] {
        let mut chart = ChartEngine::new(900.0, 400.0, 1.0);
        chart.time_scale.set_width(800.0);
        if projection > 0 {
            chart.set_future_time_projection(Some(60), 4);
        } else if projection < 0 {
            chart.set_past_time_projection(Some(60), 4);
        }
        chart
            .set_series_data(0, &times, &values, &values, &values, &values)
            .unwrap();
        let compare = |chart: &mut ChartEngine, times: &[f64], values: &[f64], case: &str| {
            let mut fresh = ChartEngine::new(900.0, 400.0, 1.0);
            fresh.time_scale.set_width(800.0);
            if projection > 0 {
                fresh.set_future_time_projection(Some(60), 4);
            } else if projection < 0 {
                fresh.set_past_time_projection(Some(60), 4);
            }
            fresh
                .set_series_data(0, times, values, values, values, values)
                .unwrap();
            fresh.set_right_offset(chart.right_offset());
            assert_eq!(
                axis_sync_snapshot(chart),
                axis_sync_snapshot(&mut fresh),
                "{case}, projection {projection}"
            );
            assert_eq!(chart.data.merged_times().len(), times.len());
            for &time in times {
                let x = chart.time_to_coordinate(time).unwrap();
                assert_eq!(chart.coordinate_to_time(x), Some(time));
                let logical = chart.time_to_index(time, false).unwrap() as f64;
                let x = chart.logical_to_coordinate(logical).unwrap();
                assert_eq!(chart.coordinate_to_time(x), Some(time));
            }
            for logical in -4..(times.len() as i64 + 4) {
                let label_time = chart.axis_time_key_at_logical(logical);
                assert_eq!(
                    label_time,
                    fresh.axis_time_key_at_logical(logical),
                    "{case}: projected label at {logical}"
                );
                if let Some(time) = label_time {
                    let x = chart.logical_to_coordinate(logical as f64).unwrap();
                    assert_eq!(chart.coordinate_to_logical(x), Some(logical as f64));
                    assert_eq!(chart.coordinate_to_time(x), Some(time as f64));
                    if logical < 0 || logical >= times.len() as i64 {
                        assert_eq!(chart.time_to_index(time as f64, false), None);
                    }
                }
            }
        };
        compare(&mut chart, &times, &values, "initial");
        values[3] = 14.0;
        assert!(chart.update_series_bar(0, times[3], [14.0; 4]));
        compare(&mut chart, &times, &values, "tip replacement");
        times.push(86_400.0);
        values.push(15.0);
        assert!(chart.update_series_bar(0, 86_400.0, [15.0; 4]));
        compare(&mut chart, &times, &values, "day-boundary append");
        values[1] = 16.0;
        assert!(chart.update_series_bar(0, times[1], [16.0; 4]));
        compare(&mut chart, &times, &values, "mid correction");
        times.insert(3, 86_310.0);
        values.insert(3, 17.0);
        assert!(chart.update_series_bar(0, 86_310.0, [17.0; 4]));
        compare(&mut chart, &times, &values, "mid insert");
        times.push(86_460.0);
        values.push(f64::NAN);
        assert!(chart.update_series_bar(0, 86_460.0, [f64::NAN; 4]));
        // NaN is whitespace in the source; compare with a separately installed blank row.
        // The equality helper compares the stored source state and the derived axis.
        compare(&mut chart, &times, &values, "trailing whitespace");
        *values.last_mut().unwrap() = 18.0;
        assert!(chart.update_series_bar(0, 86_460.0, [18.0; 4]));
        compare(&mut chart, &times, &values, "whitespace replaced");
        assert_eq!(chart.series_pop(0, 1), Some(times.len() - 1));
        times.pop();
        values.pop();
        compare(&mut chart, &times, &values, "pop");
        assert!(chart.set_series_max_points(0, Some(4)));
        times.drain(..times.len() - 4);
        values.drain(..values.len() - 4);
        compare(&mut chart, &times, &values, "retention trim");
        times = base.to_vec();
        values = vec![10.0, 11.0, 12.0, 13.0];
    }
}

#[test]
fn axis_sync_tracks_second_series_indicator_and_projection_revision() {
    let base = [86_160.0, 86_220.0, 86_280.0, 86_340.0];
    let other = [86_220.0, 86_250.0, 86_400.0];
    for projection in [0, 1, -1] {
        let mut chart = ChartEngine::new(900.0, 400.0, 1.0);
        chart.time_scale.set_width(800.0);
        if projection == 1 {
            chart.set_future_time_projection(Some(60), 4);
        } else if projection == -1 {
            chart.set_past_time_projection(Some(60), 4);
        }
        chart
            .set_series_data(0, &base, &base, &base, &base, &base)
            .unwrap();
        let second = chart.add_series(SeriesKind::Line);
        chart
            .set_series_data(second, &other, &other, &other, &other, &other)
            .unwrap();
        let mut fresh = ChartEngine::new(900.0, 400.0, 1.0);
        fresh.time_scale.set_width(800.0);
        if projection == 1 {
            fresh.set_future_time_projection(Some(60), 4);
        } else if projection == -1 {
            fresh.set_past_time_projection(Some(60), 4);
        }
        fresh
            .set_series_data(0, &base, &base, &base, &base, &base)
            .unwrap();
        let fresh_second = fresh.add_series(SeriesKind::Line);
        fresh
            .set_series_data(fresh_second, &other, &other, &other, &other, &other)
            .unwrap();
        fresh.set_right_offset(chart.right_offset());
        assert_eq!(
            axis_sync_snapshot(&mut chart),
            axis_sync_snapshot(&mut fresh),
            "second series added with projection {projection}"
        );
        let reinstall = |second_values: Option<Vec<f64>>| {
            let mut installed = ChartEngine::new(900.0, 400.0, 1.0);
            installed.time_scale.set_width(800.0);
            if projection == 1 {
                installed.set_future_time_projection(Some(60), 4);
            } else if projection == -1 {
                installed.set_past_time_projection(Some(60), 4);
            }
            installed
                .set_series_data(0, &base, &base, &base, &base, &base)
                .unwrap();
            if let Some(values) = second_values {
                let series = installed.add_series(SeriesKind::Line);
                installed
                    .set_series_data(series, &other, &values, &values, &values, &values)
                    .unwrap();
            }
            installed
        };
        let mut installed = reinstall(Some(other.to_vec()));
        installed.set_right_offset(chart.right_offset());
        assert_eq!(
            axis_sync_snapshot(&mut chart),
            axis_sync_snapshot(&mut installed)
        );
        let generation = chart.synced_time_points_generation;
        assert!(chart.update_series_bar(second, 86_400.0, [86_401.0; 4]));
        assert_eq!(chart.synced_time_points_generation, generation);
        assert!(fresh.update_series_bar(fresh_second, 86_400.0, [86_401.0; 4]));
        assert_eq!(
            axis_sync_snapshot(&mut chart),
            axis_sync_snapshot(&mut fresh),
            "data-only tip with unchanged projection {projection}"
        );
        let mut changed_other = other.to_vec();
        changed_other[2] = 86_401.0;
        let mut installed = reinstall(Some(changed_other));
        installed.set_right_offset(chart.right_offset());
        assert_eq!(
            axis_sync_snapshot(&mut chart),
            axis_sync_snapshot(&mut installed)
        );
        assert!(chart.remove_series(second));
        assert!(fresh.remove_series(fresh_second));
        assert_eq!(
            axis_sync_snapshot(&mut chart),
            axis_sync_snapshot(&mut fresh),
            "second series removed with projection {projection}"
        );
        let mut installed = reinstall(None);
        installed.set_right_offset(chart.right_offset());
        assert_eq!(
            axis_sync_snapshot(&mut chart),
            axis_sync_snapshot(&mut installed)
        );
        // A dependent output has a separate synchronization after source mutation. Its
        // trimming and base-index moves must leave the same axis as a fresh install.
        let output = chart.add_sma(0, 2).unwrap();
        assert!(chart.update_series_bar(0, 86_400.0, [86_400.0; 4]));
        let fresh_output = fresh.add_sma(0, 2).unwrap();
        assert!(fresh.update_series_bar(0, 86_400.0, [86_400.0; 4]));
        assert_eq!(
            axis_sync_snapshot(&mut chart),
            axis_sync_snapshot(&mut fresh),
            "indicator propagation {projection}"
        );
        assert!(chart.remove_series(output));
        assert!(fresh.remove_series(fresh_output));
        if projection == 1 {
            assert!(chart.set_future_time_projection(Some(120), 3));
            assert!(fresh.set_future_time_projection(Some(120), 3));
            assert!(chart.update_series_bar(0, 86_400.0, [86_401.0; 4]));
            assert!(fresh.update_series_bar(0, 86_400.0, [86_401.0; 4]));
            assert_eq!(
                axis_sync_snapshot(&mut chart),
                axis_sync_snapshot(&mut fresh)
            );
            assert!(chart.set_future_time_projection(None, 0));
            assert!(fresh.set_future_time_projection(None, 0));
        } else if projection == -1 {
            assert!(chart.set_past_time_projection(Some(120), 3));
            assert!(fresh.set_past_time_projection(Some(120), 3));
            assert!(chart.update_series_bar(0, 86_400.0, [86_401.0; 4]));
            assert!(fresh.update_series_bar(0, 86_400.0, [86_401.0; 4]));
            assert_eq!(
                axis_sync_snapshot(&mut chart),
                axis_sync_snapshot(&mut fresh)
            );
            assert!(chart.set_past_time_projection(None, 0));
            assert!(fresh.set_past_time_projection(None, 0));
        }
        assert!(chart.update_series_bar(0, 86_400.0, [86_402.0; 4]));
        assert!(fresh.update_series_bar(0, 86_400.0, [86_402.0; 4]));
        assert_eq!(
            axis_sync_snapshot(&mut chart),
            axis_sync_snapshot(&mut fresh),
            "projection cleared {projection}"
        );
    }
}

#[test]
fn sequence_axis_round_trip_and_clear_match_fresh_install() {
    let points = |middle| {
        [86_160, middle, 86_400]
            .into_iter()
            .enumerate()
            .map(|(index, time)| BarSequencePoint {
                logical_index: index as u64,
                open_timestamp_micros: time * 1_000_000,
                close_timestamp_micros: (time + 30) * 1_000_000,
            })
            .collect()
    };
    let install = |chart: &mut ChartEngine, middle| {
        let values = vec![10.0, 11.0, 12.0];
        assert!(chart.install_trade_bar_sequence_projection(
            0,
            points(middle),
            values.clone(),
            values.clone(),
            values.clone(),
            values
        ));
    };
    let mut chart = ChartEngine::new(900.0, 400.0, 1.0);
    chart.time_scale.set_width(800.0);
    install(&mut chart, 86_220);
    install(&mut chart, 86_280);
    let mut fresh = ChartEngine::new(900.0, 400.0, 1.0);
    fresh.time_scale.set_width(800.0);
    install(&mut fresh, 86_280);
    assert_eq!(
        axis_sync_snapshot(&mut chart),
        axis_sync_snapshot(&mut fresh)
    );
    for time in [86_160.0, 86_280.0, 86_400.0] {
        let x = chart.time_to_coordinate(time).unwrap();
        assert_eq!(chart.coordinate_to_time(x), Some(time));
        let index = chart.time_to_index(time, false).unwrap();
        assert_eq!(
            chart.coordinate_to_time(chart.logical_to_coordinate(index as f64).unwrap()),
            Some(time)
        );
    }
    chart.clear_sequence_axis_if_unused();
    fresh.clear_sequence_axis_if_unused();
    assert!(chart.sequence_points().is_none());
    assert_eq!(
        axis_sync_snapshot(&mut chart),
        axis_sync_snapshot(&mut fresh)
    );
    assert_eq!(chart.synced_first_time, Some(0));
    assert_eq!(chart.synced_last_time, Some(2));
}

#[test]
fn series_primitive_autoscale_contribution_expands_the_owning_scale() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    chart
        .set_series_data(
            0,
            &[1.0, 2.0],
            &[5.0, 6.0],
            &[10.0, 9.0],
            &[0.0, 1.0],
            &[7.0, 8.0],
        )
        .unwrap();
    chart.time_scale.set_width(800.0);
    chart.fit_content();
    chart.autoscale_visible();
    let base = chart.panes[0].price_scale.price_range().unwrap();
    let base = (base.min_value(), base.max_value());
    assert_eq!(base, (0.0, 10.0));

    // A primitive on the series reaches past the data on both ends; the merged range unions in.
    chart.add_autoscale_contribution(PrimitiveAutoscaleContribution {
        series: 0,
        pane: 0,
        target: PriceScaleTarget::Right,
        min: -50.0,
        max: 60.0,
    });
    chart.autoscale_visible();
    let merged = chart.panes[0].price_scale.price_range().unwrap();
    assert_eq!((merged.min_value(), merged.max_value()), (-50.0, 60.0));

    // Contributions are per-frame: clearing them returns the scale to the data range.
    chart.clear_autoscale_contributions();
    chart.autoscale_visible();
    let restored = chart.panes[0].price_scale.price_range().unwrap();
    assert_eq!((restored.min_value(), restored.max_value()), base);
}

#[test]
fn series_primitive_autoscale_is_gated_on_owning_series_visibility() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    chart
        .set_series_data(
            0,
            &[1.0, 2.0],
            &[5.0, 6.0],
            &[10.0, 9.0],
            &[0.0, 1.0],
            &[7.0, 8.0],
        )
        .unwrap();
    chart.time_scale.set_width(800.0);
    chart.fit_content();

    // reference price-scale.ts `_recalculatePriceRangeImpl` skips invisible sources, and series.ts
    // merges primitive ranges into the series' own autoscale info — a hidden owning series
    // therefore silences its primitives' contributions.
    chart.set_series_visible(0, false);
    chart.add_autoscale_contribution(PrimitiveAutoscaleContribution {
        series: 0,
        pane: 0,
        target: PriceScaleTarget::Right,
        min: -50.0,
        max: 60.0,
    });
    chart.autoscale_visible();
    let range = chart.panes[0].price_scale.price_range();
    assert!(
        range.is_none_or(|r| r.max_value() <= 10.0),
        "hidden series must not contribute: {range:?}"
    );

    chart.set_series_visible(0, true);
    chart.add_autoscale_contribution(PrimitiveAutoscaleContribution {
        series: 0,
        pane: 0,
        target: PriceScaleTarget::Right,
        min: -50.0,
        max: 60.0,
    });
    chart.autoscale_visible();
    let merged = chart.panes[0].price_scale.price_range().unwrap();
    assert_eq!((merged.min_value(), merged.max_value()), (-50.0, 60.0));
}

#[test]
fn series_primitive_autoscale_routes_to_the_owning_scale() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    chart
        .set_series_data(
            0,
            &[1.0, 2.0],
            &[5.0, 6.0],
            &[10.0, 9.0],
            &[0.0, 1.0],
            &[7.0, 8.0],
        )
        .unwrap();
    let left = chart.add_series(SeriesKind::Line);
    chart
        .set_series_data(
            left,
            &[1.0, 2.0],
            &[100.0, 100.0],
            &[100.0, 100.0],
            &[100.0, 100.0],
            &[100.0, 100.0],
        )
        .unwrap();
    chart.set_series_price_scale(left, PriceScaleTarget::Left);
    chart.time_scale.set_width(800.0);
    chart.fit_content();

    // The left-bound series' primitive grows only the left scale; the right scale is untouched.
    chart.add_autoscale_contribution(PrimitiveAutoscaleContribution {
        series: left,
        pane: 0,
        target: PriceScaleTarget::Left,
        min: 0.0,
        max: 500.0,
    });
    chart.autoscale_visible();
    assert_eq!(
        chart
            .price_scale_visible_range_for(0, PriceScaleTarget::Left)
            .unwrap(),
        (0.0, 500.0)
    );
    assert_eq!(
        chart
            .price_scale_visible_range_for(0, PriceScaleTarget::Right)
            .unwrap(),
        (0.0, 10.0)
    );

    // A contribution recorded against a pane the series no longer occupies is stale and skipped.
    chart.clear_autoscale_contributions();
    chart.add_autoscale_contribution(PrimitiveAutoscaleContribution {
        series: left,
        pane: 3,
        target: PriceScaleTarget::Left,
        min: -999.0,
        max: 999.0,
    });
    chart.autoscale_visible();
    // (Flat 100 data yields the scale's degenerate ±0.05 range, not the stale contribution.)
    assert_eq!(
        chart
            .price_scale_visible_range_for(0, PriceScaleTarget::Left)
            .unwrap(),
        (99.95, 100.05)
    );
}

#[test]
fn series_primitive_autoscale_rejects_non_finite_bounds() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    chart
        .set_series_data(
            0,
            &[1.0, 2.0],
            &[5.0, 6.0],
            &[10.0, 9.0],
            &[0.0, 1.0],
            &[7.0, 8.0],
        )
        .unwrap();
    chart.time_scale.set_width(800.0);
    chart.fit_content();
    for (min, max) in [(f64::NAN, 10.0), (0.0, f64::INFINITY), (f64::NAN, f64::NAN)] {
        chart.add_autoscale_contribution(PrimitiveAutoscaleContribution {
            series: 0,
            pane: 0,
            target: PriceScaleTarget::Right,
            min,
            max,
        });
    }
    chart.autoscale_visible();
    assert_eq!(
        chart
            .price_scale_visible_range_for(0, PriceScaleTarget::Right)
            .unwrap(),
        (0.0, 10.0)
    );
}

#[test]
fn hidden_series_do_not_expand_autoscale() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    chart
        .set_series_data(
            0,
            &[1.0, 2.0],
            &[5.0, 6.0],
            &[10.0, 9.0],
            &[0.0, 1.0],
            &[7.0, 8.0],
        )
        .unwrap();
    let hidden = chart.add_series(SeriesKind::Line);
    chart
        .set_series_data(
            hidden,
            &[1.0, 2.0],
            &[1000.0, 1001.0],
            &[1000.0, 1001.0],
            &[1000.0, 1001.0],
            &[1000.0, 1001.0],
        )
        .unwrap();
    chart.set_series_visible(hidden, false);
    chart.time_scale.set_width(800.0);
    chart.fit_content();
    chart.autoscale_visible();
    assert_eq!(
        chart.panes[0]
            .price_scale
            .price_range()
            .unwrap()
            .max_value(),
        10.0
    );

    chart.set_series_visible(hidden, true);
    chart.autoscale_visible();
    assert_eq!(
        chart.panes[0]
            .price_scale
            .price_range()
            .unwrap()
            .max_value(),
        1001.0
    );
}

#[test]
fn marker_autoscale_margins_are_headless_and_can_be_disabled() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    chart
        .set_series_data(
            0,
            &[1.0, 2.0],
            &[100.0, 101.0],
            &[102.0, 103.0],
            &[99.0, 100.0],
            &[101.0, 102.0],
        )
        .unwrap();
    chart.set_series_markers(
        0,
        vec![Marker {
            time: 2,
            position: marker_pos::ABOVE,
            shape: marker_shape::CIRCLE,
            color: Color::rgb(0x21, 0x96, 0xf3),
            text: String::new(),
            id: String::new(),
            size: 1.0,
            price: None,
        }],
    );
    chart.time_scale.set_width(800.0);
    chart.fit_content();
    chart.build_frame();
    // Two fitted bars clamp marker geometry to the reference's maximum spacing bucket.
    assert_eq!(chart.panes[0].marker_margin_above, 48.0);
    assert_eq!(chart.panes[0].marker_margin_below, 0.0);

    chart.set_series_markers_auto_scale(0, false);
    chart.build_frame();
    assert_eq!(chart.panes[0].marker_margin_above, 0.0);
    assert_eq!(chart.panes[0].marker_margin_below, 0.0);
}

#[test]
fn public_time_scale_options_are_validated_and_headless() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    chart.time_scale.set_width(800.0);
    chart.set_bar_spacing(50.0);
    chart.set_right_offset(3.5);
    assert_eq!(chart.bar_spacing(), 50.0);
    assert_eq!(chart.right_offset(), 3.5);
    chart.set_bar_spacing(f64::NAN);
    chart.set_right_offset(f64::INFINITY);
    assert_eq!(chart.bar_spacing(), 50.0);
    assert_eq!(chart.right_offset(), 3.5);
}

#[test]
fn richer_time_scale_queries_and_mutations_are_headless() {
    let mut chart = ChartEngine::new(300.0, 200.0, 1.0);
    chart
        .set_series_data(
            0,
            &[10.0, 20.0, 30.0],
            &[1.0, 2.0, 3.0],
            &[1.0, 2.0, 3.0],
            &[1.0, 2.0, 3.0],
            &[1.0, 2.0, 3.0],
        )
        .unwrap();
    chart.time_scale.set_width(300.0);
    chart.fit_content();

    assert_eq!(chart.time_to_index(20.0, false), Some(1));
    assert_eq!(chart.time_to_index(15.0, false), None);
    assert_eq!(chart.time_to_index(15.0, true), Some(1));
    assert_eq!(chart.time_to_index(35.0, true), Some(2));
    let x = chart.logical_to_coordinate(1.0).unwrap();
    assert_eq!(chart.coordinate_to_logical(x), Some(1.0));
    assert_eq!(chart.logical_to_coordinate(1.25), Some(0.0));
    assert_eq!(
        chart.time_to_coordinate(20.0),
        chart.logical_to_coordinate(1.0)
    );
    assert_eq!(
        chart.coordinate_to_time(chart.logical_to_coordinate(2.0).unwrap()),
        Some(30.0)
    );

    chart.scroll_to_position(4.0);
    // The core clamps excessive future whitespace for a three-point data set.
    assert_eq!(chart.scroll_position(), 1.0);
    chart.scroll_to_real_time();
    assert_eq!(chart.scroll_position(), 0.0);
    chart.set_bar_spacing(20.0);
    chart.set_right_offset(2.0);
    chart.reset_time_scale();
    assert_eq!(chart.bar_spacing(), 6.0);
    assert_eq!(chart.right_offset(), 0.0);

    chart.set_visible_time_range(10.0, 20.0);
    assert_eq!(chart.visible_time_range(), Some((10.0, 20.0)));
}

#[test]
fn public_price_scale_state_is_headless_and_manual_ranges_survive_rendering() {
    let mut chart = ChartEngine::new(300.0, 200.0, 1.0);
    chart
        .set_series_data(
            0,
            &[10.0, 20.0, 30.0],
            &[100.0, 101.0, 102.0],
            &[101.0, 102.0, 103.0],
            &[99.0, 100.0, 101.0],
            &[100.5, 101.5, 102.5],
        )
        .unwrap();
    chart.time_scale.set_width(300.0);
    chart.layout_panes(172.0);
    chart.fit_content();
    chart.build_frame();
    assert_eq!(chart.price_scale_margins(0, false), Some((0.2, 0.1)));

    chart.set_price_scale_visible_range(0, false, 90.0, 110.0);
    assert_eq!(chart.price_scale_auto_scale(0, false), Some(false));
    chart.build_frame();
    assert_eq!(
        chart.price_scale_visible_range(0, false),
        Some((90.0, 110.0))
    );

    chart.set_price_scale_inverted(0, false, true);
    chart.set_price_scale_margins(0, false, 0.25, 0.15);
    assert_eq!(chart.price_scale_inverted(0, false), Some(true));
    assert_eq!(chart.price_scale_margins(0, false), Some((0.25, 0.15)));

    chart.set_price_scale_auto_scale(0, false, true);
    chart.build_frame();
    assert_eq!(chart.price_scale_auto_scale(0, false), Some(true));
    assert_ne!(
        chart.price_scale_visible_range(0, false),
        Some((90.0, 110.0))
    );
    assert_eq!(
        chart.series_price_scale(0),
        Some((0, PriceScaleTarget::Right))
    );

    chart.set_price_scale_mode(0, false, PriceScaleMode::Percentage);
    chart.build_frame();
    assert_eq!(
        chart.price_scale_mode(0, false),
        Some(PriceScaleMode::Percentage)
    );
    assert_eq!(chart.price_scale_auto_scale(0, false), Some(true));
    let coordinate = chart.series_price_to_coordinate(0, 101.5).unwrap();
    assert!((chart.series_coordinate_to_price(0, coordinate).unwrap() - 101.5).abs() < 1e-9);
    let axis = chart.build_axis_frame(
        80.0,
        |text, _bold| text.len() as f64 * 7.0,
        |text, _bold| text.len() as f64 * 6.0,
    );
    assert!(axis.labels.iter().any(|label| label.text.ends_with('%')));

    chart.set_price_scale_mode(0, false, PriceScaleMode::Logarithmic);
    chart.build_frame();
    let coordinate = chart.series_price_to_coordinate(0, 102.5).unwrap();
    assert!((chart.series_coordinate_to_price(0, coordinate).unwrap() - 102.5).abs() < 1e-8);
}

#[test]
fn reset_view_restores_time_defaults_and_reenables_autoscale() {
    let mut chart = ChartEngine::new(300.0, 200.0, 1.0);
    chart
        .set_series_data(
            0,
            &[10.0, 20.0, 30.0],
            &[100.0, 101.0, 102.0],
            &[101.0, 102.0, 103.0],
            &[99.0, 100.0, 101.0],
            &[100.5, 101.5, 102.5],
        )
        .unwrap();
    let comparison = chart
        .add_price_scale(0, "comparison", PriceScaleSide::Left, Some(0), false)
        .unwrap();
    chart.time_scale.set_width(300.0);
    chart.layout_panes(172.0);
    chart.fit_content();
    chart.build_frame();

    // Simulate a user zoom/pan: custom spacing+offset and a manual (contracted) price range.
    chart.set_bar_spacing(20.0);
    chart.set_right_offset(2.0);
    chart.set_price_scale_visible_range(0, false, 101.0, 101.2);
    chart.set_price_scale_visible_range_for(0, PriceScaleTarget::Left, 90.0, 91.0);
    chart.set_price_scale_visible_range_for(0, PriceScaleTarget::Overlay, 80.0, 81.0);
    chart.set_price_scale_visible_range_for(0, comparison, 70.0, 71.0);
    assert_eq!(chart.price_scale_auto_scale(0, false), Some(false));
    assert_eq!(
        chart.price_scale_auto_scale_for(0, PriceScaleTarget::Left),
        Some(false)
    );
    assert_eq!(
        chart.price_scale_auto_scale_for(0, PriceScaleTarget::Overlay),
        Some(false)
    );
    assert_eq!(chart.price_scale_auto_scale_for(0, comparison), Some(false));
    chart.build_frame();
    assert_eq!(
        chart.price_scale_visible_range(0, false),
        Some((101.0, 101.2))
    );

    chart.reset_view();
    // Time scale back to the configured defaults (the public resetTimeScale behavior)…
    assert_eq!(chart.bar_spacing(), 6.0);
    // …except that a view reset leaves a right margin worth 10% of the plot width instead of
    // pinning the newest bar to the axis under its own live-price cluster (industry-standard).
    // 300px plot / 6px bars => 5 empty bars.
    assert_eq!(chart.right_offset(), 5.0);
    assert!(
        chart.right_offset() * chart.bar_spacing() - chart.pane_w * 0.10 < 1e-9,
        "the margin is a fraction of the plot width, not a fixed bar count"
    );
    // The reference `resetTimeScale` itself keeps its zero-offset semantics for direct callers.
    chart.reset_time_scale();
    assert_eq!(chart.right_offset(), 0.0);
    // …and every pane's price scales autoscale again (the public pane resetPriceScale behavior); the next
    // frame recalculates the range, so the contracted data fits the pane once more.
    assert_eq!(chart.price_scale_auto_scale(0, false), Some(true));
    assert_eq!(
        chart.price_scale_auto_scale_for(0, PriceScaleTarget::Left),
        Some(true)
    );
    assert_eq!(
        chart.price_scale_auto_scale_for(0, PriceScaleTarget::Overlay),
        Some(true)
    );
    assert_eq!(chart.price_scale_auto_scale_for(0, comparison), Some(true));
    chart.build_frame();
    let (min, max) = chart.price_scale_visible_range(0, false).unwrap();
    assert!(
        min <= 99.0 && max >= 103.0,
        "range must fit the data, got ({min}, {max})"
    );
}

#[test]
fn chart_time_zone_rebuilds_tick_weights_and_formats_live_clock() {
    let mut chart = ChartEngine::new(300.0, 200.0, 1.0);
    chart
        .set_series_data(
            0,
            &[1_767_329_940.0, 1_767_330_000.0],
            &[100.0, 101.0],
            &[101.0, 102.0],
            &[99.0, 100.0],
            &[100.5, 101.5],
        )
        .unwrap();
    assert_eq!(chart.time_zone_id(), DEFAULT_TIME_ZONE);
    assert!(chart.set_time_zone("America/New_York").unwrap());
    assert_eq!(chart.time_zone_id(), "America/New_York");
    chart.set_date_format("yyyy-MM-dd");
    assert_eq!(
        chart.format_crosshair_ts(1_767_229_200),
        "2025-12-31   20:00"
    );
    let marks = chart.time_marks(1.0);
    assert!(marks.iter().any(|&(index, weight)| {
        index == 1 && weight == charts_core::scale::time_tick_marks::TickMarkWeight::Day as u8
    }));
    assert_eq!(
        chart.time_zone_clock_text(1_784_116_800, true),
        "08:00:00 EDT"
    );
    assert!(!chart.set_time_zone("America/New_York").unwrap());
    assert!(chart.set_time_zone("Mars/Olympus_Mons").is_err());
}

#[test]
fn future_time_projection_labels_empty_space_without_creating_data() {
    let mut chart = ChartEngine::new(600.0, 300.0, 1.0);
    chart
        .set_series_data(
            0,
            &[1_000.0, 1_060.0, 1_120.0],
            &[100.0, 101.0, 102.0],
            &[101.0, 102.0, 103.0],
            &[99.0, 100.0, 101.0],
            &[100.5, 101.5, 102.5],
        )
        .unwrap();
    let canonical_len = chart.data_layer().merged_times().len();
    let base_index = chart.time_scale.base_index();

    assert!(chart.set_future_time_projection(Some(60), 32));
    assert_eq!(chart.axis_time_key_at(3), Some(1_180));
    assert_eq!(chart.axis_time_key_at(34), Some(3_040));
    assert_eq!(chart.axis_time_key_at(35), None);
    assert_eq!(chart.data_layer().merged_times().len(), canonical_len);
    assert_eq!(chart.time_scale.base_index(), base_index);
    assert_eq!(chart.time_scale.points_len(), canonical_len);
    assert!(
        chart
            .time_marks(1.0)
            .iter()
            .any(|(index, _)| *index > base_index)
    );
}

#[test]
fn past_time_projection_labels_left_whitespace_without_creating_data() {
    let mut chart = ChartEngine::new(600.0, 300.0, 1.0);
    chart
        .set_series_data(
            0,
            &[1_000.0, 1_060.0, 1_120.0],
            &[100.0, 101.0, 102.0],
            &[101.0, 102.0, 103.0],
            &[99.0, 100.0, 101.0],
            &[100.5, 101.5, 102.5],
        )
        .unwrap();
    let canonical_len = chart.data_layer().merged_times().len();
    let base_index = chart.time_scale.base_index();

    assert!(chart.set_past_time_projection(Some(60), 32));
    assert_eq!(chart.axis_time_key_at_logical(-1), Some(940));
    assert_eq!(chart.axis_time_key_at_logical(-32), Some(-920));
    assert_eq!(chart.axis_time_key_at_logical(-33), None);
    assert_eq!(chart.data_layer().merged_times().len(), canonical_len);
    assert_eq!(chart.time_scale.base_index(), base_index);
    assert_eq!(chart.time_scale.points_len(), canonical_len);
    assert!(chart.time_marks(1.0).iter().any(|(index, _)| *index < 0));
}

#[test]
fn only_the_canonical_primary_series_owns_countdown_by_default() {
    let mut chart = ChartEngine::new(640.0, 400.0, 1.0);
    assert!(chart.series_entry(0).unwrap().countdown_visible);

    let overlay = chart.add_series(SeriesKind::Line);
    assert!(!chart.series_entry(overlay).unwrap().countdown_visible);

    assert!(chart.series_apply_options_json(overlay, r#"{"countdown_visible":true}"#));
    chart.reset_style_to_defaults();
    assert!(
        chart.series_entry(overlay).unwrap().countdown_visible,
        "style reset must preserve explicit countdown ownership"
    );
}

#[test]
fn price_reset_restores_every_scale_across_panes_without_resetting_time() {
    let mut chart = ChartEngine::new(300.0, 240.0, 1.0);
    chart
        .set_series_data(
            0,
            &[10.0, 20.0, 30.0],
            &[100.0, 101.0, 102.0],
            &[101.0, 102.0, 103.0],
            &[99.0, 100.0, 101.0],
            &[100.5, 101.5, 102.5],
        )
        .unwrap();
    let named = chart
        .add_price_scale(0, "comparison-reset", PriceScaleSide::Left, Some(0), false)
        .unwrap();
    let pane = chart.add_pane(true).expect("second pane");
    let pane_named = chart
        .add_price_scale(pane, "pane-reset", PriceScaleSide::Right, Some(0), false)
        .unwrap();

    chart.set_bar_spacing(18.0);
    chart.set_right_offset(3.0);
    let spacing_before = chart.bar_spacing();
    let offset_before = chart.right_offset();
    for (pane, target, from) in [
        (0, PriceScaleTarget::Right, 100.0),
        (0, PriceScaleTarget::Left, 90.0),
        (0, PriceScaleTarget::Overlay, 80.0),
        (0, named, 70.0),
        (pane, PriceScaleTarget::Right, 60.0),
        (pane, PriceScaleTarget::Left, 50.0),
        (pane, PriceScaleTarget::Overlay, 40.0),
        (pane, pane_named, 30.0),
    ] {
        chart.set_price_scale_visible_range_for(pane, target, from, from + 1.0);
        assert_eq!(chart.price_scale_auto_scale_for(pane, target), Some(false));
    }
    chart.price_axis_start_scroll(0, PriceScaleTarget::Right, 100.0);

    chart.reset_price_scales();
    for (pane, target) in [
        (0, PriceScaleTarget::Right),
        (0, PriceScaleTarget::Left),
        (0, PriceScaleTarget::Overlay),
        (0, named),
        (pane, PriceScaleTarget::Right),
        (pane, PriceScaleTarget::Left),
        (pane, PriceScaleTarget::Overlay),
        (pane, pane_named),
    ] {
        assert_eq!(chart.price_scale_auto_scale_for(pane, target), Some(true));
    }
    assert_eq!(chart.bar_spacing(), spacing_before);
    assert_eq!(chart.right_offset(), offset_before);

    // Reset must discard the in-flight manual snapshot. Turning manual mode back on without
    // starting a new drag cannot resume the stale session.
    chart.build_frame();
    let reset_range = chart
        .price_scale_visible_range_for(0, PriceScaleTarget::Right)
        .unwrap();
    chart.set_price_scale_auto_scale_for(0, PriceScaleTarget::Right, false);
    chart.price_axis_scroll_to(0, PriceScaleTarget::Right, 140.0);
    assert_eq!(
        chart.price_scale_visible_range_for(0, PriceScaleTarget::Right),
        Some(reset_range)
    );
}

#[test]
fn left_price_scale_owns_range_axis_labels_and_pane_offset() {
    let mut chart = ChartEngine::new(300.0, 200.0, 1.0);
    chart
        .set_series_data(
            0,
            &[10.0, 20.0, 30.0],
            &[100.0, 101.0, 102.0],
            &[101.0, 102.0, 103.0],
            &[99.0, 100.0, 101.0],
            &[100.5, 101.5, 102.5],
        )
        .unwrap();
    chart.set_series_price_scale(0, PriceScaleTarget::Left);
    chart
        .options
        .apply_str(r#"{"leftPriceScale":{"visible":true},"rightPriceScale":{"visible":false}}"#)
        .unwrap();
    chart.pane_left = 58.0;
    chart.left_axis_w = 58.0;
    chart.pane_w = 242.0;
    chart.time_scale.set_width(242.0);
    chart.layout_panes(172.0);
    chart.fit_content();

    let frame = chart.build_frame();
    assert_eq!(
        chart.series_price_scale(0),
        Some((0, PriceScaleTarget::Left))
    );
    assert!(
        chart
            .price_scale_visible_range_for(0, PriceScaleTarget::Left)
            .is_some()
    );
    assert!(
        chart
            .price_scale_visible_range_for(0, PriceScaleTarget::Right)
            .is_none()
    );
    assert_eq!(frame.width, 300.0);
    assert_eq!(frame.panes[0].scissor[0], 58);
    assert!(frame.panes[0].main.iter().any(|prim| matches!(
        prim,
        charts_render::draw_list::Prim::Rect { rect, .. } if rect.x >= 58
    )));

    let axis = chart.build_axis_frame(
        80.0,
        |text, _bold| text.len() as f64 * 7.0,
        |text, _bold| text.len() as f64 * 6.0,
    );
    assert!(
        axis.labels
            .iter()
            .any(|label| label.align == AxisTextAlign::Right)
    );
    assert!(
        !axis
            .labels
            .iter()
            .any(|label| label.align == AxisTextAlign::Left)
    );
    let coordinate = chart.series_price_to_coordinate(0, 101.5).unwrap();
    assert!((chart.series_coordinate_to_price(0, coordinate).unwrap() - 101.5).abs() < 1e-9);
}

#[test]
fn series_data_and_logical_range_queries_match_reference_gap_semantics() {
    let mut chart = ChartEngine::new(300.0, 200.0, 1.0);
    let times = (0..=10).map(|time| time as f64 * 10.0).collect::<Vec<_>>();
    let values = (0..=10).map(|value| value as f64).collect::<Vec<_>>();
    chart
        .set_series_data(0, &times, &values, &values, &values, &values)
        .unwrap();
    let sparse = chart.add_series(SeriesKind::Line);
    chart
        .set_series_data(
            sparse,
            &[0.0, 100.0],
            &[5.0, 15.0],
            &[5.0, 15.0],
            &[5.0, 15.0],
            &[5.0, 15.0],
        )
        .unwrap();

    assert_eq!(chart.series_kind(sparse), Some(SeriesKind::Line));
    assert_eq!(chart.series_data(sparse).len(), 2);
    assert_eq!(
        chart.series_data_by_index(sparse, 5, MismatchDirection::NearestLeft),
        Some(SeriesDataPoint {
            time: 0,
            open: 5.0,
            high: 5.0,
            low: 5.0,
            close: 5.0,
        })
    );
    assert_eq!(
        chart
            .series_data_by_index(sparse, 5, MismatchDirection::NearestRight)
            .map(|point| point.time),
        Some(100)
    );
    assert_eq!(
        chart.series_bars_in_logical_range(sparse, 3.0, 7.0),
        Some(BarsInLogicalRange {
            bars_before: 3.0,
            bars_after: 3.0,
            from: None,
            to: None,
        })
    );
    assert_eq!(
        chart.series_bars_in_logical_range(sparse, -1.5, 5.25),
        Some(BarsInLogicalRange {
            bars_before: -1.5,
            bars_after: 10.0,
            from: Some(0),
            to: Some(0),
        })
    );
}

#[test]
fn value_snapshot_unifies_latest_exact_predecessor_format_and_placement() {
    let nan = f64::NAN;
    let mut chart = ChartEngine::new(300.0, 200.0, 1.0);
    chart
        .set_series_data(
            0,
            &[10.0, 20.0, 30.0],
            &[10.0, 20.0, nan],
            &[13.0, 23.0, nan],
            &[9.0, 19.0, nan],
            &[11.0, 21.0, nan],
        )
        .unwrap();
    assert!(chart.series_apply_price_format_json(0, r#"{"type":"price","precision":1}"#));
    let comparison = chart.add_series(SeriesKind::Line);
    chart
        .set_series_data(
            comparison,
            &[10.0, 30.0],
            &[100.0, 300.0],
            &[100.0, 300.0],
            &[100.0, 300.0],
            &[100.0, 300.0],
        )
        .unwrap();
    chart.convert_series_kind(comparison, SeriesKind::Area);
    chart.set_series_pane(comparison, 1, Some(0.5));
    chart.set_series_price_scale(comparison, PriceScaleTarget::Left);

    let latest = chart.value_snapshot(None);
    assert_eq!(latest.len(), 2);
    assert_eq!(
        (latest[0].logical_index, latest[0].time, latest[0].close),
        (Some(1), Some(20), Some(21.0))
    );
    assert_eq!(latest[0].previous_value, Some(11.0));
    assert_eq!(latest[0].formatted_close.as_deref(), Some("21.0"));
    assert_eq!(latest[0].formatted_previous_value.as_deref(), Some("11.0"));
    assert_eq!(
        (latest[1].logical_index, latest[1].time, latest[1].value),
        (Some(2), Some(30), Some(300.0))
    );
    assert_eq!(latest[1].previous_value, Some(100.0));
    assert_eq!(latest[1].kind, SeriesKind::Area);
    assert_eq!(latest[1].pane_index, 1);
    assert_eq!(latest[1].price_scale_id, "left");

    let exact_gap = chart.value_snapshot(Some(1));
    assert_eq!(exact_gap[0].close, Some(21.0));
    assert_eq!(exact_gap[0].previous_value, Some(11.0));
    assert_eq!(exact_gap[1].logical_index, Some(1));
    assert_eq!(exact_gap[1].time, Some(20));
    assert_eq!(exact_gap[1].value, None, "a gap never borrows a value");
    assert_eq!(exact_gap[1].previous_value, None);

    let exact_whitespace = chart.value_snapshot(Some(2));
    assert_eq!(exact_whitespace[0].time, Some(30));
    assert_eq!(exact_whitespace[0].close, None);
    assert_eq!(exact_whitespace[0].previous_value, None);
    assert_eq!(exact_whitespace[1].value, Some(300.0));
    assert_eq!(exact_whitespace[1].previous_value, Some(100.0));

    assert!(chart.update_series_bar(comparison, 40.0, [400.0; 4]));
    let fresh = chart.value_snapshot(None);
    assert_eq!(fresh[1].time, Some(40));
    assert_eq!(fresh[1].value, Some(400.0));
    assert_eq!(fresh[1].previous_value, Some(300.0));
}

#[test]
fn crosshair_geometry_is_host_independent() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    chart.series[0].kind = SeriesKind::Line;
    chart
        .set_series_data(
            0,
            &[1.0, 2.0, 3.0],
            &[10.0, 11.0, 12.0],
            &[11.0, 12.0, 13.0],
            &[9.0, 10.0, 11.0],
            &[10.5, 11.5, 12.5],
        )
        .unwrap();
    chart.time_scale.set_width(800.0);
    chart.fit_content();
    chart.series[0].crosshair_marker_visible = true;
    chart.crosshair = Some((200.0, 120.0));
    let frame = chart.build_frame();
    assert!(
        frame.panes[0]
            .main
            .iter()
            .any(|p| matches!(p, charts_render::draw_list::Prim::VLine { .. }))
    );
    assert!(
        frame.panes[0]
            .main
            .iter()
            .any(|p| matches!(p, charts_render::draw_list::Prim::HLine { .. }))
    );
    assert!(
        frame.panes[0]
            .main
            .iter()
            .any(|p| matches!(p, charts_render::draw_list::Prim::Circle { .. }))
    );

    let mut canvas = CountingCanvas::default();
    for pane in &frame.panes {
        execute(
            &pane.under,
            &pane.points,
            &mut canvas,
            Viewport {
                width: 800.0,
                height: 500.0,
            },
        );
        execute(
            &pane.main,
            &pane.points,
            &mut canvas,
            Viewport {
                width: 800.0,
                height: 500.0,
            },
        );
    }
    assert!(
        canvas.calls > 0,
        "the shared frame must be executable by a Canvas2D backend"
    );
}

#[test]
fn indicators_are_engine_owned_series() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    chart
        .set_series_data(
            0,
            &[1.0, 2.0, 3.0, 4.0],
            &[1.0, 2.0, 3.0, 4.0],
            &[1.0, 2.0, 3.0, 4.0],
            &[1.0, 2.0, 3.0, 4.0],
            &[1.0, 2.0, 3.0, 4.0],
        )
        .unwrap();
    let sma = chart.add_sma(0, 2).expect("valid indicator");
    let rows = chart.data.series_data(sma).unwrap();
    assert_eq!(rows.0, &[2, 3, 4]);
    assert_eq!(rows.1[3], &[1.5, 2.5, 3.5]);

    chart.update_series_bar(0, 4.0, [4.0, 5.0, 3.0, 5.0]);
    let rows = chart.data.series_data(sma).unwrap();
    assert_eq!(rows.1[3], &[1.5, 2.5, 4.0]);

    let ema = chart.add_ema(0, 2).expect("valid indicator");
    let initial_ema = chart.data.series_data(ema).unwrap().1[3];
    assert_eq!(initial_ema.len(), 3);
    assert!((initial_ema[2] - 4.166666666666667).abs() < 1e-12);
    chart.update_series_bar(0, 5.0, [5.0, 6.0, 4.0, 6.0]);
    let ema_rows = chart.data.series_data(ema).unwrap();
    assert!((ema_rows.1[3].last().copied().unwrap() - 5.388888888888889).abs() < 1e-12);
}

#[test]
fn ema_family_defaults_to_one_pixel_and_respects_explicit_widths() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    let times = (0..30).map(|i| i as f64).collect::<Vec<_>>();
    let values = times.iter().map(|v| v + 100.0).collect::<Vec<_>>();
    chart
        .set_series_data(0, &times, &values, &values, &values, &values)
        .unwrap();

    let sma = chart.add_sma(0, 5).unwrap();
    let ema_outputs = vec![chart.add_ema(0, 5).unwrap()];
    assert_eq!(chart.series_entry(sma).unwrap().line_width, Some(2.0));
    for &id in &ema_outputs {
        assert_eq!(chart.series_entry(id).unwrap().line_width, Some(1.0));
    }

    let customized = ema_outputs[0];
    assert!(chart.series_apply_options_json(customized, r#"{"line_width":3}"#));
    assert_eq!(
        chart.series_entry(customized).unwrap().line_width,
        Some(3.0)
    );
    chart.reset_style_to_defaults();
    for &id in &ema_outputs {
        assert_eq!(chart.series_entry(id).unwrap().line_width, Some(1.0));
    }
    assert_eq!(chart.series_entry(sma).unwrap().line_width, Some(2.0));
}

#[test]
fn indicator_source_can_be_replaced_below_warmup_and_repopulated() {
    for replacement_rows in [0usize, 10] {
        let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
        let times = (0..20)
            .map(|index| (1_700_000_000 + index * 60) as f64)
            .collect::<Vec<_>>();
        let values = (0..20)
            .map(|index| 100.0 + index as f64)
            .collect::<Vec<_>>();
        chart
            .set_series_data(0, &times, &values, &values, &values, &values)
            .unwrap();
        let sma = chart.add_sma(0, 20).expect("valid indicator");

        chart
            .set_series_data(
                0,
                &times[..replacement_rows],
                &values[..replacement_rows],
                &values[..replacement_rows],
                &values[..replacement_rows],
                &values[..replacement_rows],
            )
            .unwrap();
        assert!(chart.series_data(sma).is_empty());

        for row in replacement_rows..20 {
            assert!(chart.update_series_bar(0, times[row], [values[row]; 4]));
        }
        let output = chart.series_data(sma);
        assert_eq!(output.len(), 1);
        assert_eq!(output[0].time, times[19] as i64);
        assert_eq!(output[0].close, 109.5);
    }
}

#[test]
fn indicator_source_can_stream_after_retention_trims_below_warmup() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    let times = (0..20).map(|index| index as f64).collect::<Vec<_>>();
    let values = (0..20).map(|index| index as f64).collect::<Vec<_>>();
    chart
        .set_series_data(0, &times, &values, &values, &values, &values)
        .unwrap();
    let sma = chart.add_sma(0, 20).expect("valid indicator");

    assert!(chart.set_series_max_points(0, Some(1)));
    assert!(chart.series_data(sma).is_empty());
    for time in 20..40 {
        assert!(chart.update_series_bar(0, time as f64, [time as f64; 4]));
        assert!(chart.series_data(sma).is_empty());
    }
}

/// Source bars, a volume series on the same timestamps, and a volume series that skips every
/// tenth history row, kept alongside the engine so a fresh engine can be loaded with the same data.
struct LiveIndicatorFixture {
    chart: ChartEngine,
    aligned_volume: SeriesId,
    sparse_volume: SeriesId,
    times: Vec<f64>,
    bars: Vec<[f64; 4]>,
    volumes: Vec<f64>,
    sparse_rows: Vec<usize>,
    outputs: Vec<Vec<SeriesId>>,
}

impl LiveIndicatorFixture {
    fn bar(row: usize) -> [f64; 4] {
        let x = row as f64;
        if row % 97 == 41 {
            return [f64::NAN; 4];
        }
        let close = 100.0 + (x * 0.0031).sin() * 25.0 + (x * 0.17).sin() * 1.5;
        let open = close - (x * 0.53).sin() * 0.6;
        [open, close.max(open) + 0.4, close.min(open) - 0.4, close]
    }

    fn new(rows: usize) -> Self {
        let times = (0..rows)
            .map(|row| row as f64 * 3_600.0)
            .collect::<Vec<_>>();
        let bars = (0..rows).map(Self::bar).collect::<Vec<_>>();
        let volumes = (0..rows)
            .map(|row| 100.0 + (row % 37) as f64 * 7.0)
            .collect::<Vec<_>>();
        let sparse_rows = (0..rows).filter(|row| row % 10 != 9).collect();
        let mut fixture = Self {
            chart: ChartEngine::new(800.0, 500.0, 1.0),
            aligned_volume: 0,
            sparse_volume: 0,
            times,
            bars,
            volumes,
            sparse_rows,
            outputs: Vec::new(),
        };
        fixture.load();
        fixture.attach();
        fixture
    }

    /// Every kind at once, plus each derived price input and volume on its own timeline.
    fn attach(&mut self) {
        let kinds = all_engine_indicator_kinds();
        let chart = &mut self.chart;
        let mut outputs = kinds
            .iter()
            .map(|kind| add_test_indicator(chart, kind, Some(self.aligned_volume)))
            .collect::<Vec<_>>();
        for input in [
            IndicatorInputSource::Hl2,
            IndicatorInputSource::Hlc3,
            IndicatorInputSource::Ohlc4,
            IndicatorInputSource::Hlcc4,
        ] {
            outputs.push(chart.add_indicator_kind_with_input(
                0,
                input,
                IndicatorKind::Sma { period: 5 },
                None,
            ));
        }
        outputs.push(chart.add_indicator_kind(
            0,
            IndicatorKind::Volume {
                period: 5,
                exponential: false,
            },
            Some(self.sparse_volume),
        ));
        outputs.push(chart.add_indicator_kind_with_input(
            0,
            IndicatorInputSource::Hlc3,
            IndicatorKind::Volume {
                period: 5,
                exponential: true,
            },
            Some(self.sparse_volume),
        ));
        assert!(outputs.iter().all(|outputs| !outputs.is_empty()));
        self.outputs = outputs;
    }

    fn assert_matches_fresh_engine(&self, stage: &str) {
        let mut fresh = Self {
            chart: ChartEngine::new(800.0, 500.0, 1.0),
            aligned_volume: 0,
            sparse_volume: 0,
            times: self.times.clone(),
            bars: self.bars.clone(),
            volumes: self.volumes.clone(),
            sparse_rows: self.sparse_rows.clone(),
            outputs: Vec::new(),
        };
        fresh.load();
        fresh.attach();
        for (live, expected) in self.outputs.iter().zip(&fresh.outputs) {
            for (&id, &reference) in live.iter().zip(expected) {
                let kind = &self
                    .chart
                    .indicators
                    .iter()
                    .find(|binding| binding.outputs.contains(&id))
                    .unwrap()
                    .kind;
                let (actual_times, actual) = self.chart.data.series_data(id).unwrap();
                let (expected_times, values) = fresh.chart.data.series_data(reference).unwrap();
                assert_eq!(actual_times, expected_times, "{kind:?} {stage} output {id}");
                for (row, (&a, &b)) in actual[3].iter().zip(values[3]).enumerate() {
                    assert!(
                        (a.is_nan() && b.is_nan()) || (a - b).abs() <= 1e-9 * b.abs().max(1.0),
                        "{kind:?} {stage} output {id} row {row}: {a:?} != {b:?}"
                    );
                }
            }
        }
    }

    fn load(&mut self) {
        let column = |index: usize| self.bars.iter().map(|bar| bar[index]).collect::<Vec<_>>();
        let chart = &mut self.chart;
        self.aligned_volume = chart.add_series(SeriesKind::Histogram);
        self.sparse_volume = chart.add_series(SeriesKind::Histogram);
        chart
            .set_series_data(
                0,
                &self.times,
                &column(0),
                &column(1),
                &column(2),
                &column(3),
            )
            .unwrap();
        let volumes = &self.volumes;
        chart
            .set_series_data(
                self.aligned_volume,
                &self.times,
                volumes,
                volumes,
                volumes,
                volumes,
            )
            .unwrap();
        let sparse_times = self
            .sparse_rows
            .iter()
            .map(|&row| self.times[row])
            .collect::<Vec<_>>();
        let sparse = self
            .sparse_rows
            .iter()
            .map(|&row| self.volumes[row])
            .collect::<Vec<_>>();
        chart
            .set_series_data(
                self.sparse_volume,
                &sparse_times,
                &sparse,
                &sparse,
                &sparse,
                &sparse,
            )
            .unwrap();
    }

    /// Write one row to the source and then to both volume series, as a host feeding one
    /// stream does.
    fn write(&mut self, row: usize, bar: [f64; 4], volume: f64) {
        let time = row as f64 * 3_600.0;
        if row == self.times.len() {
            self.times.push(time);
            self.bars.push(bar);
            self.volumes.push(volume);
            self.sparse_rows.push(row);
        } else {
            self.bars[row] = bar;
            self.volumes[row] = volume;
            if let Err(position) = self.sparse_rows.binary_search(&row) {
                self.sparse_rows.insert(position, row);
            }
        }
        assert!(self.chart.update_series_bar(0, time, bar));
        for series in [self.aligned_volume, self.sparse_volume] {
            assert!(self.chart.update_series_bar(series, time, [volume; 4]));
        }
    }

    /// Indicator source rows read and the largest output LOD rewrite of the last update.
    fn work(&self) -> (usize, usize) {
        let lod_nodes = self
            .outputs
            .iter()
            .flatten()
            .map(|&id| self.chart.data.last_lod_update_nodes(id).unwrap())
            .max()
            .unwrap();
        (self.chart.last_indicator_work_rows(), lod_nodes)
    }
}

#[test]
fn host_formatters_override_builtin_labels() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    chart.series[0].kind = SeriesKind::Line;
    chart
        .set_series_data(
            0,
            &[1.0, 2.0, 3.0],
            &[10.0, 11.0, 12.0],
            &[11.0, 12.0, 13.0],
            &[9.0, 10.0, 11.0],
            &[10.5, 11.5, 12.5],
        )
        .unwrap();
    chart.time_scale.set_width(800.0);
    chart.fit_content();
    chart.crosshair = Some((200.0, 120.0));

    // priceFormatter prefixes every non-percentage price label; tickMarkFormatter tags the tick
    // type; timeFormatter replaces the crosshair time label.
    chart.set_price_formatter(Some(Box::new(|price| Some(format!("${price:.0}")))));
    chart.set_tick_mark_formatter(Some(Box::new(|_ts, kind| Some(format!("T{kind}")))));
    chart.set_time_formatter(Some(Box::new(|_ts| Some("XHAIR".to_string()))));

    let axis = chart.build_axis_frame(
        80.0,
        |t, _bold| t.len() as f64 * 7.0,
        |t, _bold| t.len() as f64 * 6.0,
    );
    assert!(axis.labels.iter().any(|l| l.text.starts_with('$')));
    let time_ticks: Vec<_> = axis
        .labels
        .iter()
        .filter(|l| l.align == AxisTextAlign::Center && l.midpoint == AxisTextMidpoint::None)
        .collect();
    assert!(
        !time_ticks.is_empty(),
        "expected at least one time tick label"
    );
    assert!(time_ticks.iter().all(|l| l.text.starts_with('T')));
    assert!(
        axis.labels
            .iter()
            .any(|l| l.midpoint == AxisTextMidpoint::StableTime && l.text == "XHAIR")
    );

    // Clearing a formatter restores the built-in output.
    chart.set_price_formatter(None);
    let axis = chart.build_axis_frame(
        80.0,
        |t, _bold| t.len() as f64 * 7.0,
        |t, _bold| t.len() as f64 * 6.0,
    );
    assert!(!axis.labels.iter().any(|l| l.text.starts_with('$')));
}

#[test]
fn time_scale_option_setters_are_headless_and_clamp() {
    let mut chart = ChartEngine::new(300.0, 200.0, 1.0);
    chart
        .set_series_data(
            0,
            &[10.0, 20.0, 30.0],
            &[1.0, 2.0, 3.0],
            &[1.0, 2.0, 3.0],
            &[1.0, 2.0, 3.0],
            &[1.0, 2.0, 3.0],
        )
        .unwrap();
    chart.time_scale.set_width(300.0);
    chart.fit_content();

    // minBarSpacing floors how far the scale can zoom out.
    chart.set_min_bar_spacing(20.0);
    chart.set_bar_spacing(1.0);
    assert!(chart.bar_spacing() >= 20.0);

    // fixRightEdge pins the right offset to zero (no future whitespace).
    chart.set_fix_right_edge(true);
    chart.set_right_offset(5.0);
    assert_eq!(chart.right_offset(), 0.0);

    // timeVisible/secondsVisible are recorded on the engine and drive label formatting.
    chart.set_time_visible(true);
    chart.set_seconds_visible(true);
    assert!(chart.time_visible);
    assert!(chart.seconds_visible);
}

#[test]
fn interaction_disabled_flag_reaches_the_time_scale() {
    let mut chart = ChartEngine::new(300.0, 200.0, 1.0);
    chart
        .set_series_data(
            0,
            &[10.0, 20.0, 30.0],
            &[1.0, 2.0, 3.0],
            &[1.0, 2.0, 3.0],
            &[1.0, 2.0, 3.0],
            &[1.0, 2.0, 3.0],
        )
        .unwrap();
    chart.time_scale.set_width(300.0);
    chart.fit_content();
    chart.set_bar_spacing(10.0);

    // reference `_isAllScalingAndScrollingDisabled` (time-scale.ts:975-986): the aggregate only
    // feeds tick-label alignment — it must NOT force fix-edge semantics on the scale math, so
    // offsets and spacing stay put (a non-interactive chart never reacts to resizes).
    chart.set_interaction_disabled(true);
    assert!(chart.time_scale.interaction_disabled());
    chart.set_right_offset(5.0);
    assert_eq!(chart.right_offset(), 5.0);
    chart.set_interaction_disabled(false);
    assert!(!chart.time_scale.interaction_disabled());
    chart.set_bar_spacing(10.0);
    chart.set_right_offset(5.0);
    assert_eq!(chart.right_offset(), 5.0);
}

#[test]
fn remove_series_releases_slot_and_drops_derived_indicators() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    chart
        .set_series_data(
            0,
            &[1.0, 2.0],
            &[10.0, 11.0],
            &[10.0, 11.0],
            &[10.0, 11.0],
            &[10.0, 11.0],
        )
        .unwrap();
    // A second series with a far larger range, plus an indicator derived from it.
    let extra = chart.add_series(SeriesKind::Line);
    chart
        .set_series_data(
            extra,
            &[1.0, 2.0],
            &[1000.0, 1001.0],
            &[1000.0, 1001.0],
            &[1000.0, 1001.0],
            &[1000.0, 1001.0],
        )
        .unwrap();
    let sma = chart.add_sma(extra, 2).expect("valid indicator");
    assert_eq!(chart.series_kind(sma), Some(SeriesKind::Line));

    chart.time_scale.set_width(800.0);
    chart.fit_content();
    chart.autoscale_visible();
    // The extra series drives autoscale up to 1001 before removal.
    assert_eq!(
        chart.panes[0]
            .price_scale
            .price_range()
            .unwrap()
            .max_value(),
        1001.0
    );

    // Removing it succeeds, reports absent, and cascades to its derived indicator.
    assert!(chart.remove_series(extra));
    assert_eq!(chart.series_kind(extra), None);
    assert_eq!(chart.series_kind(sma), None);
    assert!(chart.series_data(extra).is_empty());
    // Idempotent â€” removing the same series twice reports false.
    assert!(!chart.remove_series(extra));

    // The released slot is inert: autoscale now reflects only the primary series.
    chart.autoscale_visible();
    assert_eq!(
        chart.panes[0]
            .price_scale
            .price_range()
            .unwrap()
            .max_value(),
        11.0
    );

    // Data mutations through a removed identity fail and can never silently revive it.
    assert!(!chart.update_series_bar(extra, 3.0, [5.0, 5.0, 5.0, 5.0]));
    let error = chart
        .set_series_data(extra, &[3.0], &[5.0], &[5.0], &[5.0], &[5.0])
        .unwrap_err();
    assert_eq!(error, ValidationError::StaleSeries(extra));
    assert!(chart.series_data(extra).is_empty());

    // reference `removeSeries` accepts any series: even the primary (id 0) can be released.
    assert!(chart.remove_series(0));
    assert!(!chart.remove_series(0));
}

#[test]
fn unknown_series_id_is_recoverable_and_does_not_mutate() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    let times_before = chart.data.merged_times().to_vec();
    let order_before = chart.series_order().to_vec();

    assert_eq!(
        chart.validate_series_id(u32::MAX),
        Err(SeriesIdError::Unknown(u32::MAX))
    );
    assert!(!chart.update_series_bar(u32::MAX, 1.0, [1.0; 4]));
    assert_eq!(
        chart
            .set_series_data(u32::MAX, &[1.0], &[1.0], &[1.0], &[1.0], &[1.0])
            .unwrap_err(),
        ValidationError::UnknownSeries(u32::MAX)
    );
    assert_eq!(chart.data.merged_times(), times_before);
    assert_eq!(chart.series_order(), order_before);
}

#[test]
fn stale_series_identity_never_mutates_reused_storage() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    let old = chart.add_series(SeriesKind::Line);
    chart
        .set_series_data(old, &[1.0], &[10.0], &[10.0], &[10.0], &[10.0])
        .unwrap();
    let old_slot = chart.data.series_slot(old).unwrap();
    assert!(chart.remove_series(old));

    let replacement = chart.add_series(SeriesKind::Line);
    assert_ne!(replacement, old);
    assert_eq!(chart.data.series_slot(replacement), Some(old_slot));
    chart
        .set_series_data(replacement, &[2.0], &[20.0], &[20.0], &[20.0], &[20.0])
        .unwrap();

    assert_eq!(
        chart.validate_series_id(old),
        Err(SeriesIdError::Stale(old))
    );
    assert!(!chart.update_series_bar(old, 3.0, [30.0; 4]));
    assert_eq!(
        chart
            .set_series_data(old, &[3.0], &[30.0], &[30.0], &[30.0], &[30.0])
            .unwrap_err(),
        ValidationError::StaleSeries(old)
    );
    let (_, columns) = chart.data.series_data(replacement).unwrap();
    assert_eq!(columns[3], &[20.0]);
}

#[test]
fn ten_thousand_add_remove_cycles_reuse_bounded_storage() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    let first = chart.add_series(SeriesKind::Line);
    assert!(chart.remove_series(first));

    for value in 0..10_000 {
        let id = chart.add_series(SeriesKind::Line);
        assert_ne!(id, first);
        assert!(chart.update_series_bar(id, value as f64, [value as f64; 4]));
        assert!(chart.remove_series(id));
    }

    assert_eq!(chart.data.series_count(), 1);
    assert_eq!(chart.data.slot_count(), 2);
    assert_eq!(chart.series.len(), 2);
    assert_eq!(
        chart.validate_series_id(first),
        Err(SeriesIdError::Stale(first))
    );
    assert!(!chart.update_series_bar(first, 20_000.0, [9.0; 4]));
    assert!(chart.data.series_data(first).is_none());
}

#[test]
fn indicator_price_lines_ship_hidden_and_a_style_reset_keeps_the_chrome_policy() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    let values = [1.0, 2.0, 3.0, 4.0, 5.0];
    chart
        .set_series_data(
            0,
            &[1.0, 2.0, 3.0, 4.0, 5.0],
            &values,
            &values,
            &values,
            &values,
        )
        .unwrap();
    assert!(!chart.indicator_chrome_options().price_lines_visible);
    let sma = chart.add_sma(0, 2).expect("valid SMA");
    let defaults = chart.series_entry(sma).expect("SMA output exists");
    assert!(defaults.title_visible && defaults.last_value_visible);
    assert!(!defaults.price_line_visible);
    assert!(
        chart.series_entry(0).unwrap().price_line_visible,
        "the symbol keeps its own price line"
    );

    let chrome = IndicatorChromeOptions {
        name_labels_visible: false,
        value_labels_visible: true,
        price_lines_visible: false,
    };
    chart.set_indicator_chrome_options(chrome);
    chart.reset_style_to_defaults();

    let output = chart.series_entry(sma).expect("SMA output exists");
    assert_eq!(chart.indicator_chrome_options(), chrome);
    assert!(
        !output.title_visible,
        "reset must not bring back hidden names"
    );
    assert!(output.last_value_visible);
    assert!(
        !output.price_line_visible,
        "reset must not bring back hidden indicator price lines"
    );
    assert!(chart.series_entry(0).unwrap().price_line_visible);
}

#[test]
fn price_scale_series_operations_are_typed_and_atomic() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    let values = [10.0, 11.0, 12.0];
    chart
        .set_series_data(0, &[1.0, 2.0, 3.0], &values, &values, &values, &values)
        .unwrap();
    let second = chart.add_series(SeriesKind::Line);
    chart
        .set_series_data(second, &[1.0, 2.0, 3.0], &values, &values, &values, &values)
        .unwrap();
    chart.set_series_price_scale(second, PriceScaleTarget::Left);

    assert_eq!(
        chart
            .primary_series_on_price_scale(0, PriceScaleTarget::Right)
            .map(|series| series.series_id),
        Some(0)
    );
    assert_eq!(
        chart
            .primary_series_on_price_scale(0, PriceScaleTarget::Left)
            .map(|series| series.series_id),
        Some(second)
    );
    assert_eq!(chart.series_visible(second), Some(true));
    let align = chart
        .price_scale_for(0, PriceScaleTarget::Right)
        .unwrap()
        .options()
        .align_labels;
    assert!(chart.toggle_price_scale_align_labels(0, PriceScaleTarget::Right));
    assert_eq!(
        chart
            .price_scale_for(0, PriceScaleTarget::Right)
            .unwrap()
            .options()
            .align_labels,
        !align
    );
    assert!(chart.toggle_series_chrome(0, SeriesChromeFlag::PriceLine));
    assert!(!chart.series_entry(0).unwrap().price_line_visible);

    assert!(chart.set_price_format_for_scale(0, PriceScaleTarget::Right, 4, 0.0001));
    assert_eq!(chart.series_entry(0).unwrap().price_format.precision, 4);
    assert_eq!(
        chart.series_entry(second).unwrap().price_format.precision,
        2
    );
    assert!(!chart.set_price_format_for_scale(0, PriceScaleTarget::Right, 4, f64::NAN));

    assert!(chart.rebind_price_scale_series(0, PriceScaleTarget::Right, PriceScaleTarget::Left));
    assert_eq!(
        chart.series_entry(0).unwrap().price_scale_target,
        PriceScaleTarget::Left
    );
    assert!(!chart.price_scale_visible_for(0, PriceScaleTarget::Right));
    assert!(chart.price_scale_visible_for(0, PriceScaleTarget::Left));
}

#[test]
fn the_volume_average_defaults_to_a_thin_line_over_thicker_columns() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    let times = [1.0, 2.0, 3.0, 4.0];
    let price = [10.0, 11.0, 12.0, 13.0];
    chart
        .set_series_data(0, &times, &price, &price, &price, &price)
        .unwrap();
    let weights = chart.add_series(SeriesKind::Histogram);
    chart
        .set_series_data(weights, &times, &price, &price, &price, &price)
        .unwrap();
    let outputs = chart.add_indicator_kind(
        weights,
        IndicatorKind::Volume {
            period: 2,
            exponential: false,
        },
        Some(weights),
    );
    let width = |chart: &ChartEngine, id| {
        chart
            .series
            .iter()
            .find(|series| series.id == id)
            .and_then(|series| series.line_width)
    };
    assert_eq!(width(&chart, outputs[0]), Some(2.0));
    assert_eq!(width(&chart, outputs[1]), Some(1.0));
}

#[test]
fn generic_threshold_region_is_series_owned_and_validated() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    let line = chart.add_series(SeriesKind::Line);
    let times = [1.0, 2.0, 3.0];
    let values = [20.0, 50.0, 80.0];
    chart
        .set_series_data(line, &times, &values, &values, &values, &values)
        .unwrap();
    let region = SeriesThresholdRegion {
        lower: 30.0,
        upper: 70.0,
    };
    assert!(chart.set_series_threshold_region(line, Some(region)));
    assert_eq!(
        chart.series_entry(line).unwrap().threshold_region,
        Some(region)
    );
    chart.time_scale.set_width(800.0);
    chart.fit_content();
    let frame = chart.build_frame();
    let boundary_lines = frame.panes[0]
        .main
        .iter()
        .filter(|prim| {
            matches!(
                prim,
                charts_render::draw_list::Prim::HLine {
                    style: LineStyle::Dotted,
                    color,
                    ..
                } if *color == Color::rgb(0x78, 0x7B, 0x86)
            )
        })
        .count();
    assert_eq!(boundary_lines, 2);
    assert!(!chart.set_series_threshold_region(line, Some(region)));
    assert!(!chart.set_series_threshold_region(
        line,
        Some(SeriesThresholdRegion {
            lower: 70.0,
            upper: 30.0,
        })
    ));
    assert_eq!(
        chart.series_entry(line).unwrap().threshold_region,
        Some(region)
    );

    let histogram = chart.add_series(SeriesKind::Histogram);
    assert!(!chart.set_series_threshold_region(histogram, Some(region)));
    assert!(chart.set_series_threshold_region(line, None));
    assert_eq!(chart.series_entry(line).unwrap().threshold_region, None);
}

#[test]
fn macd_histogram_tracks_momentum_until_a_color_is_set() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    let price = chart.add_series(SeriesKind::Line);
    let times = [1., 2., 3., 4., 5.];
    let values = [1., 2., 3., 5., 4.];
    chart
        .set_series_data(price, &times, &values, &values, &values, &values)
        .unwrap();
    let histogram = chart.add_indicator_kind(
        price,
        IndicatorKind::Macd {
            fast: 2,
            slow: 3,
            signal: 2,
        },
        None,
    )[2];
    let market = chart.market_colors();
    assert_eq!(chart.histogram_column_color_at(histogram, 2), None);
    assert_eq!(
        chart.histogram_column_color_at(histogram, 3),
        Some(market.up.solid())
    );
    assert_eq!(
        chart.histogram_column_color_at(histogram, 4),
        Some(market.down.solid())
    );
    let mut style =
        crate::indicators::indicator_output_style(chart.series_entry(histogram).unwrap());
    style.line_color = Some("#123456".into());
    assert!(chart.set_indicator_output_style(histogram, style));
    assert_eq!(
        chart.histogram_column_color_at(histogram, 4).unwrap().0,
        0x123456ff
    );
}

#[test]
fn generic_momentum_histogram_style_uses_the_canonical_four_state_palette() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    let histogram = chart.add_series(SeriesKind::Histogram);
    let times = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0];
    let values = [1.0, 2.0, 1.0, -1.0, -2.0, -1.0];
    chart
        .set_series_data(histogram, &times, &values, &values, &values, &values)
        .unwrap();
    assert!(chart.apply_momentum_histogram_colors(histogram));
    let pack = |(r, g, b): (u8, u8, u8), a: u8| u32::from_be_bytes([r, g, b, a]);
    let palette = [
        pack(charts_core::style::DEFAULT_POSITIVE_RGB, 0xff),
        pack(charts_core::style::DEFAULT_POSITIVE_RGB, 0x80),
        pack(charts_core::style::DEFAULT_NEGATIVE_RGB, 0xff),
        pack(charts_core::style::DEFAULT_NEGATIVE_RGB, 0x80),
    ];
    for row in 0..values.len() {
        let color = chart
            .data
            .point_color(
                histogram,
                charts_core::model::data_layer::PointColorChannel::Body,
                row,
            )
            .expect("every histogram row is colored");
        assert!(palette.contains(&color));
    }

    let values = [f64::NAN, 1.0, 2.0, f64::NAN, -1.0, -2.0];
    chart
        .set_series_data(histogram, &times, &values, &values, &values, &values)
        .unwrap();
    assert!(chart.apply_momentum_histogram_colors(histogram));
    let color = |row| {
        chart.data.point_color(
            histogram,
            charts_core::model::data_layer::PointColorChannel::Body,
            row,
        )
    };
    assert_eq!(color(0), None);
    assert_eq!(color(1), Some(palette[0]));
    assert_eq!(color(2), Some(palette[0]));
    assert_eq!(color(3), None);
    assert_eq!(color(4), Some(palette[3]));
    assert_eq!(color(5), Some(palette[2]));
}

#[test]
fn retained_frame_reuses_pane_buffers() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    chart
        .set_series_data(
            0,
            &[1.0, 2.0, 3.0],
            &[1.0, 2.0, 3.0],
            &[2.0, 3.0, 4.0],
            &[0.0, 1.0, 2.0],
            &[1.5, 2.5, 3.5],
        )
        .unwrap();
    chart.time_scale.set_width(800.0);
    chart.fit_content();
    let mut frame = ChartFrame::default();
    chart.build_frame_into(&mut frame);
    let first_capacity = frame.panes[0].main.capacity();
    chart.crosshair = Some((300.0, 100.0));
    chart.build_frame_into(&mut frame);
    assert!(frame.panes[0].main.capacity() >= first_capacity);
}

#[test]
fn frame_pane_top_layer_is_retained_per_frame() {
    // The `top` layer is host-appended (pane primitives, reference zOrder "top") after frame
    // construction; the engine owns clearing it between retained-frame rebuilds exactly like
    // `under`/`main`, so a stale top prim can never survive into the next frame.
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    chart
        .set_series_data(
            0,
            &[1.0, 2.0, 3.0],
            &[1.0, 2.0, 3.0],
            &[2.0, 3.0, 4.0],
            &[0.0, 1.0, 2.0],
            &[1.5, 2.5, 3.5],
        )
        .unwrap();
    chart.time_scale.set_width(800.0);
    chart.fit_content();
    let mut frame = ChartFrame::default();
    chart.build_frame_into(&mut frame);
    assert!(frame.panes[0].top_prims.is_empty());
    // Simulate a host appending a top-layer prim: it survives in the frame output until the
    // next rebuild, which must reset the layer.
    frame.panes[0]
        .top_prims
        .push(charts_render::draw_list::Prim::Rect {
            rect: charts_render::draw_list::IRect {
                x: 0,
                y: 0,
                w: 4,
                h: 4,
            },
            color: charts_render::color::Color::rgb(0xff, 0x00, 0x00),
        });
    assert_eq!(frame.panes[0].top_prims.len(), 1);
    chart.build_frame_into(&mut frame);
    assert!(frame.panes[0].top_prims.is_empty());
    assert!(!frame.panes[0].main.is_empty());
}

#[test]
fn axis_frame_owns_label_content_and_positions() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    chart
        .set_series_data(
            0,
            &[1.0, 2.0],
            &[10.0, 11.0],
            &[11.0, 12.0],
            &[9.0, 10.0],
            &[10.0, 11.0],
        )
        .unwrap();
    chart.time_scale.set_width(760.0);
    chart.fit_content();
    let axes = chart.build_axis_frame(
        80.0,
        |text, _bold| text.len() as f64,
        |text, _bold| text.len() as f64,
    );
    assert!(!axes.labels.is_empty());
    assert!(axes.labels.iter().any(|label| label.text.contains("11")));
}

#[test]
fn grid_line_style_and_color_flow_from_options() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    chart
        .set_series_data(
            0,
            &[1.0, 2.0, 3.0],
            &[10.0, 11.0, 12.0],
            &[9.0, 10.0, 11.0],
            &[8.0, 9.0, 10.0],
            &[9.5, 10.5, 11.5],
        )
        .unwrap();
    chart.time_scale.set_width(760.0);
    chart.fit_content();

    // Canonical default: both grid families retain dashed styling but ship disabled.
    use charts_render::draw_list::Prim;
    let mut frame = ChartFrame::default();
    chart.build_frame_into(&mut frame);
    let grid_lines: Vec<_> = frame.panes[0]
        .under
        .iter()
        .filter(|p| matches!(p, Prim::VLine { .. } | Prim::HLine { .. }))
        .collect();
    assert!(grid_lines.is_empty());

    // Explicit visibility, numeric styles (2 dashed, 3 large-dashed), and per-family colors reach
    // the frame without any renderer-specific policy.
    chart
        .options
        .apply_str(
            r##"{"grid": {
                "vertLines": { "visible": true, "style": 2, "color": "#112233" },
                "horzLines": { "visible": true, "style": 3, "color": "#445566" }
            }}"##,
        )
        .unwrap();
    chart.build_frame_into(&mut frame);
    let under = &frame.panes[0].under;
    assert!(under.iter().any(|p| matches!(
        p,
        Prim::VLine { style: LineStyle::Dashed, color, .. } if *color == Color::rgb(0x11, 0x22, 0x33)
    )));
    assert!(under.iter().any(|p| matches!(
        p,
        Prim::HLine { style: LineStyle::Dashed, color, .. } if *color == Color::rgb(0x44, 0x55, 0x66)
    )));
}

#[test]
fn crosshair_line_style_and_width_flow_from_options() {
    use charts_render::draw_list::Prim;
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    chart.series[0].kind = SeriesKind::Line;
    chart
        .set_series_data(
            0,
            &[1.0, 2.0, 3.0],
            &[10.0, 11.0, 12.0],
            &[11.0, 12.0, 13.0],
            &[9.0, 10.0, 11.0],
            &[10.5, 11.5, 12.5],
        )
        .unwrap();
    chart.time_scale.set_width(800.0);
    chart.fit_content();
    chart.crosshair = Some((200.0, 120.0));

    // Default: the engine's dashed crosshair at the crisp 1px width.
    let mut frame = ChartFrame::default();
    chart.build_frame_into(&mut frame);
    assert!(frame.panes[0].main.iter().any(|p| matches!(
        p,
        Prim::VLine {
            style: LineStyle::Dashed,
            width: 1,
            ..
        }
    )));
    assert!(frame.panes[0].main.iter().any(|p| matches!(
        p,
        Prim::HLine {
            style: LineStyle::Dashed,
            width: 1,
            ..
        }
    )));

    // Per-line reference numeric style (1 dotted / 2 dashed) and lineWidth reach the frame.
    chart
        .options
        .apply_str(
            r##"{"crosshair": {
                "vertLine": { "style": 1, "width": 3 },
                "horzLine": { "style": 2, "width": 2 }
            }}"##,
        )
        .unwrap();
    chart.build_frame_into(&mut frame);
    assert!(frame.panes[0].main.iter().any(|p| matches!(
        p,
        Prim::VLine {
            style: LineStyle::Dotted,
            width: 3,
            ..
        }
    )));
    assert!(frame.panes[0].main.iter().any(|p| matches!(
        p,
        Prim::HLine {
            style: LineStyle::Dashed,
            width: 2,
            ..
        }
    )));
}

#[test]
fn crosshair_label_visibility_and_background_flow_from_options() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    chart.series[0].kind = SeriesKind::Line;
    chart
        .set_series_data(
            0,
            &[1.0, 2.0, 3.0],
            &[10.0, 11.0, 12.0],
            &[11.0, 12.0, 13.0],
            &[9.0, 10.0, 11.0],
            &[10.5, 11.5, 12.5],
        )
        .unwrap();
    chart.time_scale.set_width(800.0);
    chart.fit_content();
    chart.crosshair = Some((200.0, 120.0));

    let axis = chart.build_axis_frame(
        80.0,
        |text, _bold| text.len() as f64 * 7.0,
        |text, _bold| text.len() as f64 * 6.0,
    );
    let label_background = charts_core::style::DEFAULT_CROSSHAIR_LABEL_RGB;
    let label_background = Color::rgb(label_background.0, label_background.1, label_background.2);
    let foreground = label_background.contrast_text();
    let time_label = axis
        .labels
        .iter()
        .find(|label| label.midpoint == AxisTextMidpoint::StableTime)
        .expect("default crosshair time label");
    assert_eq!(time_label.color, foreground);
    assert!(matches!(time_label.background, Some((.., color)) if color == label_background));
    assert!(axis.labels.iter().any(|label| {
        label.midpoint == AxisTextMidpoint::Label
            && label.color == foreground
            && matches!(label.background, Some((.., color)) if color == label_background)
    }));

    // Distinctive per-line label backgrounds prove each honors `labelBackgroundColor`. The price
    // label follows the horizontal line; the time label is the unique `StableTime` midpoint label.
    chart
        .options
        .apply_str(
            r##"{"crosshair": {
                "horzLine": { "labelBackgroundColor": "#010203" },
                "vertLine": { "labelBackgroundColor": "#040506" }
            }}"##,
        )
        .unwrap();
    let axis = chart.build_axis_frame(
        80.0,
        |text, _bold| text.len() as f64 * 7.0,
        |text, _bold| text.len() as f64 * 6.0,
    );
    let price_bg = Color::rgb(0x01, 0x02, 0x03);
    let time_bg = Color::rgb(0x04, 0x05, 0x06);
    assert!(
        axis.labels
            .iter()
            .any(|l| matches!(l.background, Some((.., c)) if c == price_bg))
    );
    assert!(
        axis.labels
            .iter()
            .any(|l| l.midpoint == AxisTextMidpoint::StableTime
                && matches!(l.background, Some((.., c)) if c == time_bg))
    );

    // `labelVisible: false` suppresses each label independently.
    chart
        .options
        .apply_str(
            r##"{"crosshair": {
                "horzLine": { "labelVisible": false },
                "vertLine": { "labelVisible": false }
            }}"##,
        )
        .unwrap();
    let axis = chart.build_axis_frame(
        80.0,
        |text, _bold| text.len() as f64 * 7.0,
        |text, _bold| text.len() as f64 * 6.0,
    );
    assert!(
        !axis
            .labels
            .iter()
            .any(|l| matches!(l.background, Some((.., c)) if c == price_bg))
    );
    assert!(
        !axis
            .labels
            .iter()
            .any(|l| l.midpoint == AxisTextMidpoint::StableTime)
    );
}

#[test]
fn layout_font_size_scales_axis_label_box_heights() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    chart
        .set_series_data(
            0,
            &[1.0, 2.0],
            &[10.0, 11.0],
            &[11.0, 12.0],
            &[9.0, 10.0],
            &[10.0, 11.0],
        )
        .unwrap();
    chart.time_scale.set_width(760.0);
    chart.fit_content();

    // The last-value badge is the only boxed label here; its box height is fontSize + padding.
    let tallest_box = |chart: &AxisFrame| {
        chart
            .labels
            .iter()
            .filter_map(|l| l.background.map(|b| b.3))
            .fold(0.0_f64, f64::max)
    };
    let axis = chart.build_axis_frame(80.0, |t, _bold| t.len() as f64, |t, _bold| t.len() as f64);
    // Price tags resolve at layout.fontSize plus proportional padding.
    assert_eq!(tallest_box(&axis), 17.0);

    chart
        .options
        .apply_str(r#"{"layout": {"fontSize": 20}}"#)
        .unwrap();
    let axis = chart.build_axis_frame(80.0, |t, _bold| t.len() as f64, |t, _bold| t.len() as f64);
    assert_eq!(tallest_box(&axis), 20.0 * 17.0 / 12.0);
}

#[test]
fn series_color_alpha_survives_into_line_and_histogram_strokes() {
    use charts_render::draw_list::Prim;
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    chart.series[0].kind = SeriesKind::Line;
    chart
        .set_series_data(
            0,
            &[1.0, 2.0, 3.0],
            &[10.0, 11.0, 12.0],
            &[10.0, 11.0, 12.0],
            &[10.0, 11.0, 12.0],
            &[10.0, 11.0, 12.0],
        )
        .unwrap();
    let histogram = chart.add_series(SeriesKind::Histogram);
    chart
        .set_series_data(
            histogram,
            &[1.0, 2.0, 3.0],
            &[1.0, 2.0, 3.0],
            &[1.0, 2.0, 3.0],
            &[1.0, 2.0, 3.0],
            &[1.0, 2.0, 3.0],
        )
        .unwrap();
    // The TS boundary passes the full CSS color; the engine keeps its alpha channel.
    let translucent = Color::parse_css("rgba(10, 20, 30, 0.5)").unwrap();
    assert_eq!(translucent.a(), 128);
    chart.series[0].line_color = Some(translucent.to_css());
    chart.series_entry_mut(histogram).unwrap().line_color = Some(translucent.to_css());
    chart.time_scale.set_width(800.0);
    chart.fit_content();

    let frame = chart.build_frame();
    assert!(
        frame.panes[0]
            .main
            .iter()
            .any(|p| matches!(p, Prim::Polyline { color, .. } if *color == translucent))
    );
    assert!(
        frame.panes[0]
            .main
            .iter()
            .any(|p| matches!(p, Prim::Rect { color, .. } if *color == translucent))
    );

    // And the options getter round-trips the alpha channel back through CSS.
    let options: serde_json::Value =
        serde_json::from_str(&chart.series_options_json(0).unwrap()).unwrap();
    assert_eq!(
        Color::parse_css(options["color"].as_str().unwrap()),
        Some(translucent)
    );
}

#[test]
fn price_line_extras_drive_line_and_axis_label_rendering() {
    use charts_render::draw_list::Prim;
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    chart
        .set_series_data(
            0,
            &[1.0, 2.0],
            &[10.0, 11.0],
            &[11.0, 12.0],
            &[9.0, 10.0],
            &[10.0, 11.0],
        )
        .unwrap();
    chart.time_scale.set_width(800.0);
    chart.fit_content();
    let line_color = Color::rgb(0x12, 0x34, 0x56);
    let id = chart.create_price_line(0, 10.5, line_color, 2, LineStyle::Solid, "target");
    let has_line = |chart: &mut ChartEngine| {
        chart.build_frame().panes[0]
            .main
            .iter()
            .any(|p| matches!(p, Prim::HLine { color, .. } if *color == line_color))
    };
    let find_label = |chart: &mut ChartEngine| {
        chart
            .build_axis_frame(
                80.0,
                |t, _bold| t.len() as f64 * 7.0,
                |t, _bold| t.len() as f64 * 6.0,
            )
            .labels
            .into_iter()
            .find(|l| l.text == "target")
    };

    // Defaults: line drawn, boxed label in the line color with contrasting text.
    assert!(has_line(&mut chart));
    let label = find_label(&mut chart).expect("price-line label");
    assert!(matches!(label.background, Some((.., c)) if c == line_color));
    assert_eq!(label.color, line_color.contrast_text());

    // `lineVisible: false` skips only the HLine; the axis label stays.
    assert!(chart.price_line_apply_options(id, r#"{"line_visible":false}"#));
    assert!(!has_line(&mut chart));
    assert!(find_label(&mut chart).is_some());

    // `axisLabelVisible: false` drops only the label; the line comes back on its own.
    assert!(
        chart.price_line_apply_options(id, r#"{"line_visible":true,"axis_label_visible":false}"#)
    );
    assert!(has_line(&mut chart));
    assert!(find_label(&mut chart).is_none());

    // A custom light background without a text override automatically selects black.
    assert!(chart.price_line_apply_options(
        id,
        r##"{"axis_label_visible":true,"axis_label_color":"#f0e68c"}"##
    ));
    let label = find_label(&mut chart).expect("price-line label");
    assert!(matches!(label.background, Some((.., c)) if c == Color::rgb(0xf0, 0xe6, 0x8c)));
    assert_eq!(label.color, Color::rgb(0, 0, 0));

    // Translucent label colors contrast against the actual theme surface.
    assert!(
        chart.price_line_apply_options(id, r##"{"axis_label_color":"rgba(255,255,255,0.25)"}"##)
    );
    chart
        .apply_options(r##"{"layout":{"background":{"type":"solid","color":"#000000"}}}"##)
        .unwrap();
    assert_eq!(
        find_label(&mut chart).expect("price-line label").color,
        Color::rgb(255, 255, 255)
    );
    chart
        .apply_options(r##"{"layout":{"background":{"type":"solid","color":"#ffffff"}}}"##)
        .unwrap();
    assert_eq!(
        find_label(&mut chart).expect("price-line label").color,
        Color::rgb(0, 0, 0)
    );

    // An explicit text color remains independent of the background and line color.
    assert!(chart.price_line_apply_options(
        id,
        r##"{"axis_label_visible":true,"axis_label_color":"#010203","axis_label_text_color":"#aabbcc"}"##
    ));
    let label = find_label(&mut chart).expect("price-line label");
    assert!(matches!(label.background, Some((.., c)) if c == Color::rgb(0x01, 0x02, 0x03)));
    assert_eq!(label.color, Color::rgb(0xaa, 0xbb, 0xcc));
}

#[test]
fn price_line_options_merge_and_serialize_round_trip() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    let id = chart.create_price_line(
        0,
        42.0,
        Color::rgb(0x21, 0x96, 0xf3),
        1,
        LineStyle::Solid,
        "",
    );

    // A partial patch merges: untouched keys keep their values (reference merge semantics).
    assert!(chart.price_line_apply_options(
        id,
        r#"{"price":43.5,"line_style":"large_dashed","line_width":3,"title":"T","line_visible":false}"#
    ));
    let options: serde_json::Value =
        serde_json::from_str(&chart.price_line_options_json(id).unwrap()).unwrap();
    assert_eq!(options["price"], 43.5);
    // The retired `large_dashed` name folds into its renamed equivalent: it serializes `dashed`.
    assert_eq!(options["line_style"], "dashed");
    assert_eq!(options["line_width"], 3);
    assert_eq!(options["title"], "T");
    assert_eq!(options["line_visible"], false);
    // Untouched defaults survive the merge.
    assert_eq!(options["axis_label_visible"], true);
    assert_eq!(options["color"], "#2196f3");
    assert_eq!(options["axis_label_color"], "");
    assert_eq!(options["axis_label_text_color"], "");

    // CamelCase aliases are accepted, and `""` clears a pinned label color back to
    // following the line color.
    assert!(chart.price_line_apply_options(id, r##"{"axisLabelColor":"#ff0000"}"##));
    let options: serde_json::Value =
        serde_json::from_str(&chart.price_line_options_json(id).unwrap()).unwrap();
    assert_eq!(options["axis_label_color"], "#ff0000");
    assert!(chart.price_line_apply_options(id, r#"{"axis_label_color":""}"#));
    let options: serde_json::Value =
        serde_json::from_str(&chart.price_line_options_json(id).unwrap()).unwrap();
    assert_eq!(options["axis_label_color"], "");

    // Unknown ids and malformed JSON are rejected without touching state.
    assert!(!chart.price_line_apply_options(999, "{}"));
    assert!(!chart.price_line_apply_options(id, "{ nope"));
    assert!(chart.price_line_options_json(999).is_none());
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&chart.price_line_options_json(id).unwrap())
            .unwrap()["price"],
        43.5
    );
}

#[test]
fn chart_json_routes_timescale_behavioral_options_patch_driven_only() {
    let mut chart = ChartEngine::new(300.0, 200.0, 1.0);
    chart
        .set_series_data(
            0,
            &[10.0, 20.0, 30.0],
            &[1.0, 2.0, 3.0],
            &[1.0, 2.0, 3.0],
            &[1.0, 2.0, 3.0],
            &[1.0, 2.0, 3.0],
        )
        .unwrap();
    chart.time_scale.set_width(300.0);
    chart.fit_content();

    chart
        .apply_options(
            r#"{"timeScale":{"barSpacing":12,"fixLeftEdge":true,"timeVisible":false,"secondsVisible":true}}"#,
        )
        .unwrap();
    assert_eq!(chart.bar_spacing(), 12.0);
    assert!(chart.time_scale.options().fix_left_edge);
    assert!(!chart.time_visible);
    assert!(chart.seconds_visible);
    // The store still deep-merges the patch for round-tripping.
    assert_eq!(
        chart.options.value()["timeScale"]["barSpacing"],
        serde_json::json!(12)
    );

    // An unrelated patch must NOT re-apply the merged store over live scale state.
    chart.set_bar_spacing(20.0);
    chart
        .apply_options(r##"{"grid":{"vertLines":{"color":"#000000"}}}"##)
        .unwrap();
    assert_eq!(chart.bar_spacing(), 20.0);

    // A patch carrying only border cosmetics leaves behavior alone too.
    chart
        .apply_options(r##"{"timeScale":{"borderColor":"#123456"}}"##)
        .unwrap();
    assert_eq!(chart.bar_spacing(), 20.0);

    // Malformed patches error out without touching state.
    assert!(chart.apply_options("{ nope").is_err());
    assert_eq!(chart.bar_spacing(), 20.0);
}

#[test]
fn max_bar_spacing_and_right_offset_pixels_setters_follow_reference() {
    let mut chart = ChartEngine::new(300.0, 200.0, 1.0);
    chart
        .set_series_data(
            0,
            &[10.0, 20.0, 30.0],
            &[1.0, 2.0, 3.0],
            &[1.0, 2.0, 3.0],
            &[1.0, 2.0, 3.0],
            &[1.0, 2.0, 3.0],
        )
        .unwrap();
    chart.time_scale.set_width(300.0);
    chart.fit_content();

    // maxBarSpacing caps zoom-in; 0 restores the default half-width cap; invalid is ignored.
    chart.set_max_bar_spacing(10.0);
    chart.set_bar_spacing(50.0);
    assert_eq!(chart.bar_spacing(), 10.0);
    chart.set_max_bar_spacing(0.0);
    chart.set_bar_spacing(10_000.0);
    assert_eq!(chart.bar_spacing(), 150.0);
    chart.set_max_bar_spacing(f64::NAN);
    chart.set_bar_spacing(10_000.0);
    assert_eq!(chart.bar_spacing(), 150.0);

    // rightOffsetPixels converts to bars through the current spacing; invalid is ignored.
    chart.set_bar_spacing(6.0);
    chart.set_right_offset_pixels(60.0);
    assert_eq!(chart.right_offset(), 10.0);
    chart.set_right_offset_pixels(f64::INFINITY);
    assert_eq!(chart.right_offset(), 10.0);
}

#[test]
fn series_options_json_covers_the_ts_field_set() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);

    // Defaults on the primary candle series.
    let options: serde_json::Value =
        serde_json::from_str(&chart.series_options_json(0).unwrap()).unwrap();
    for key in [
        "color",
        "up_color",
        "down_color",
        "wick_up_color",
        "wick_down_color",
        "border_up_color",
        "border_down_color",
        "wick_visible",
        "border_visible",
        "line_width",
        "line_type",
        "area_top_color",
        "area_bottom_color",
        "histogram_updown",
        "baseline_value",
        "point_markers",
        "last_price_animation",
        "visible",
        "price_scale_id",
        "pane",
        "title",
        "title_visible",
        "countdown_visible",
        "heikin_ashi",
    ] {
        assert!(options.get(key).is_some(), "missing key {key}");
    }
    assert_eq!(options["color"], "#2196f3");
    // Unset optional colors are the follow-body/default state: "".
    assert_eq!(options["up_color"], "");
    assert_eq!(options["down_color"], "");
    assert_eq!(options["wick_up_color"], "");
    assert_eq!(options["border_down_color"], "");
    assert_eq!(options["area_top_color"], "");
    assert_eq!(options["area_bottom_color"], "");
    assert_eq!(options["wick_visible"], true);
    assert_eq!(options["border_visible"], true);
    assert_eq!(options["line_width"], 2.0);
    assert_eq!(options["line_type"], "simple");
    assert_eq!(options["histogram_updown"], false);
    assert_eq!(options["baseline_value"], serde_json::Value::Null);
    assert_eq!(options["point_markers"], false);
    assert_eq!(options["last_price_animation"], false);
    assert_eq!(options["visible"], true);
    assert_eq!(options["price_scale_id"], "right");
    assert_eq!(options["pane"], 0);
    // industry-standard last-value cluster options: reference-informed defaults.
    assert_eq!(options["title"], "");
    assert_eq!(options["title_visible"], true);
    assert_eq!(options["countdown_visible"], true);

    // Set state round-trips with colors and flags intact.
    chart.series[0].up_color = Some("#089981".to_string());
    chart.series[0].wick_up_color = Some(Color::rgba(1, 2, 3, 0x80).to_css());
    chart.series[0].border_visible = Some(false);
    chart.series[0].line_width = Some(5.0);
    chart.series[0].line_type = LineType::WithSteps;
    chart.series[0].baseline = Some(9.5);
    chart.series[0].point_markers = true;
    chart.set_series_visible(0, false);
    let options: serde_json::Value =
        serde_json::from_str(&chart.series_options_json(0).unwrap()).unwrap();
    assert_eq!(options["up_color"], "#089981");
    assert_eq!(
        Color::parse_css(options["wick_up_color"].as_str().unwrap()),
        Some(Color::rgba(1, 2, 3, 0x80))
    );
    assert_eq!(options["border_visible"], false);
    assert_eq!(options["line_width"], 5.0);
    assert_eq!(options["line_type"], "stepped");
    assert_eq!(options["baseline_value"], 9.5);
    assert_eq!(options["point_markers"], true);
    assert_eq!(options["visible"], false);

    // Scale targeting maps to the reference priceScaleId values; removed series report nothing.
    let overlay = chart.add_series(SeriesKind::Histogram);
    chart.series_entry_mut(overlay).unwrap().price_scale_target = PriceScaleTarget::Overlay;
    let left = chart.add_series(SeriesKind::Line);
    chart.series_entry_mut(left).unwrap().price_scale_target = PriceScaleTarget::Left;
    let options: serde_json::Value =
        serde_json::from_str(&chart.series_options_json(overlay).unwrap()).unwrap();
    assert_eq!(options["price_scale_id"], "");
    let options: serde_json::Value =
        serde_json::from_str(&chart.series_options_json(left).unwrap()).unwrap();
    assert_eq!(options["price_scale_id"], "left");
    assert!(chart.remove_series(left));
    assert!(chart.series_options_json(left).is_none());
}

#[test]
fn time_scale_options_json_covers_all_fields() {
    let mut chart = ChartEngine::new(300.0, 200.0, 1.0);
    chart
        .apply_options(
            r#"{"timeScale":{"minBarSpacing":2,"fixRightEdge":true,"lockVisibleTimeRangeOnResize":true,"rightBarStaysOnScroll":true,"timeVisible":true,"secondsVisible":true,"rightOffsetPixels":30}}"#,
        )
        .unwrap();
    chart.set_max_bar_spacing(50.0);

    let options: serde_json::Value =
        serde_json::from_str(&chart.time_scale_options_json()).unwrap();
    for key in [
        "bar_spacing",
        "right_offset",
        "min_bar_spacing",
        "max_bar_spacing",
        "right_offset_pixels",
        "time_visible",
        "seconds_visible",
        "fix_left_edge",
        "fix_right_edge",
        "lock_visible_time_range_on_resize",
        "right_bar_stays_on_scroll",
    ] {
        assert!(options.get(key).is_some(), "missing key {key}");
    }
    assert_eq!(options["bar_spacing"], 6.0);
    assert_eq!(options["right_offset"], 0.0);
    assert_eq!(options["min_bar_spacing"], 2.0);
    assert_eq!(options["max_bar_spacing"], 50.0);
    assert_eq!(options["right_offset_pixels"], 30.0);
    assert_eq!(options["time_visible"], true);
    assert_eq!(options["seconds_visible"], true);
    assert_eq!(options["fix_left_edge"], false);
    assert_eq!(options["fix_right_edge"], true);
    assert_eq!(options["lock_visible_time_range_on_resize"], true);
    assert_eq!(options["right_bar_stays_on_scroll"], true);
}

#[test]
fn series_style_options_use_theme_defaults() {
    let chart = ChartEngine::new(800.0, 500.0, 1.0);
    let options: serde_json::Value =
        serde_json::from_str(&chart.series_options_json(0).unwrap()).unwrap();
    for key in [
        "last_value_visible",
        "price_line_visible",
        "price_line_source",
        "price_line_extent",
        "price_line_width",
        "price_line_color",
        "price_line_style",
        "line_style",
        "line_visible",
        "point_markers_radius",
        "crosshair_marker_visible",
        "crosshair_marker_radius",
        "crosshair_marker_border_color",
        "crosshair_marker_background_color",
        "crosshair_marker_border_width",
        "top_fill_color1",
        "top_fill_color2",
        "top_line_color",
        "top_line_width",
        "top_line_style",
        "bottom_fill_color1",
        "bottom_fill_color2",
        "bottom_line_color",
        "bottom_line_width",
        "bottom_line_style",
        "base",
        "invert_filled_area",
        "open_visible",
        "close_visible",
        "thin_bars",
    ] {
        assert!(options.get(key).is_some(), "missing key {key}");
    }
    assert_eq!(options["last_value_visible"], true);
    assert_eq!(options["price_line_visible"], true);
    assert_eq!(options["price_line_source"], 0); // PriceLineSource.LastBar
    assert_eq!(options["price_line_extent"], "partial");
    assert_eq!(options["price_line_width"], 1.0);
    assert_eq!(options["price_line_color"], "");
    assert_eq!(options["price_line_style"], 1); // LineStyle.Dotted
    assert_eq!(options["line_style"], 0); // LineStyle.Solid
    assert_eq!(options["line_visible"], true);
    assert_eq!(options["point_markers_radius"], serde_json::Value::Null);
    assert_eq!(options["crosshair_marker_visible"], false);
    assert_eq!(options["crosshair_marker_radius"], 4.0);
    assert_eq!(options["crosshair_marker_border_color"], "");
    assert_eq!(options["crosshair_marker_background_color"], "");
    assert_eq!(options["crosshair_marker_border_width"], 2.0);
    assert_eq!(options["top_fill_color1"], "");
    assert_eq!(options["top_fill_color2"], "");
    assert_eq!(options["top_line_color"], "");
    assert_eq!(options["top_line_width"], serde_json::Value::Null);
    assert_eq!(options["top_line_style"], 0);
    assert_eq!(options["bottom_fill_color1"], "");
    assert_eq!(options["bottom_fill_color2"], "");
    assert_eq!(options["bottom_line_color"], "");
    assert_eq!(options["bottom_line_width"], serde_json::Value::Null);
    assert_eq!(options["bottom_line_style"], 0);
    assert_eq!(options["base"], 0.0);
    assert_eq!(options["invert_filled_area"], false);
    assert_eq!(options["open_visible"], true);
    assert_eq!(options["close_visible"], true);
    assert_eq!(options["thin_bars"], true);
}

#[test]
fn series_apply_options_json_round_trips_all_new_fields() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    let patch = r##"{
        "last_value_visible": false,
        "price_line_visible": false,
        "price_line_source": 1,
        "price_line_extent": "full",
        "price_line_width": 2,
        "price_line_color": "#112233",
        "price_line_style": 0,
        "line_style": 2,
        "line_visible": false,
        "point_markers_radius": 6.5,
        "crosshair_marker_visible": false,
        "crosshair_marker_radius": 7,
        "crosshair_marker_border_color": "#445566",
        "crosshair_marker_background_color": "#778899",
        "crosshair_marker_border_width": 3,
        "top_fill_color1": "rgba(1,2,3,0.5)",
        "top_fill_color2": "#040506",
        "top_line_color": "#070809",
        "top_line_width": 5,
        "top_line_style": 1,
        "bottom_fill_color1": "#0a0b0c",
        "bottom_fill_color2": "#0d0e0f",
        "bottom_line_color": "#101112",
        "bottom_line_width": 6,
        "bottom_line_style": 3,
        "base": 42.5,
        "invert_filled_area": true,
        "open_visible": false,
        "close_visible": false,
        "thin_bars": false,
        "heikin_ashi": true,
        "title": "NDQ",
        "title_visible": false,
        "countdown_visible": true
    }"##;
    assert!(chart.series_apply_options_json(0, patch));
    let options: serde_json::Value =
        serde_json::from_str(&chart.series_options_json(0).unwrap()).unwrap();
    assert_eq!(options["last_value_visible"], false);
    assert_eq!(options["price_line_visible"], false);
    assert_eq!(options["price_line_source"], 1);
    assert_eq!(options["price_line_extent"], "full");
    assert_eq!(options["price_line_width"], 2.0);
    assert_eq!(options["price_line_color"], "#112233");
    assert_eq!(options["price_line_style"], 0);
    assert_eq!(options["line_style"], 2);
    assert_eq!(options["line_visible"], false);
    assert_eq!(options["point_markers_radius"], 6.5);
    assert_eq!(options["crosshair_marker_visible"], false);
    assert_eq!(options["crosshair_marker_radius"], 7.0);
    assert_eq!(options["crosshair_marker_border_color"], "#445566");
    assert_eq!(options["crosshair_marker_background_color"], "#778899");
    assert_eq!(options["crosshair_marker_border_width"], 3.0);
    assert_eq!(options["top_fill_color1"], "rgba(1,2,3,0.5)");
    assert_eq!(options["top_fill_color2"], "#040506");
    assert_eq!(options["top_line_color"], "#070809");
    assert_eq!(options["top_line_width"], 5.0);
    assert_eq!(options["top_line_style"], 1);
    assert_eq!(options["bottom_fill_color1"], "#0a0b0c");
    assert_eq!(options["bottom_fill_color2"], "#0d0e0f");
    assert_eq!(options["bottom_line_color"], "#101112");
    assert_eq!(options["bottom_line_width"], 6.0);
    assert_eq!(options["bottom_line_style"], 3);
    assert_eq!(options["base"], 42.5);
    assert_eq!(options["invert_filled_area"], true);
    assert_eq!(options["open_visible"], false);
    assert_eq!(options["close_visible"], false);
    assert_eq!(options["thin_bars"], false);
    assert_eq!(options["heikin_ashi"], true);
    assert_eq!(options["title"], "NDQ");
    assert_eq!(options["title_visible"], false);
    assert_eq!(options["countdown_visible"], true);

    // Round-trip parity: re-applying the serialized options is a fixed point.
    let serialized = chart.series_options_json(0).unwrap();
    assert!(chart.series_apply_options_json(0, &serialized));
    assert_eq!(chart.series_options_json(0).unwrap(), serialized);

    // "" clears a pinned color, null restores an auto/follow numeric slot.
    assert!(chart.series_apply_options_json(
        0,
        r#"{"price_line_color": "", "point_markers_radius": null, "top_line_width": null}"#
    ));
    let options: serde_json::Value =
        serde_json::from_str(&chart.series_options_json(0).unwrap()).unwrap();
    assert_eq!(options["price_line_color"], "");
    assert_eq!(options["point_markers_radius"], serde_json::Value::Null);
    assert_eq!(options["top_line_width"], serde_json::Value::Null);
}

#[test]
fn series_apply_options_json_round_trips_color_strings_verbatim() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    // reference stores the user's color string verbatim: hex case, rgba() spacing, and named colors
    // all come back from options() exactly as applied (named colors the renderer cannot parse
    // fall back to the default at render time, but still round-trip).
    assert!(chart.series_apply_options_json(
        0,
        r##"{"price_line_color": "#FF0000",
             "top_line_color": "#FF0000",
             "top_fill_color1": "rgba(1, 2, 3, 0.5)",
             "top_fill_color2": "red",
             "bottom_line_color": "#FF0000",
             "bottom_fill_color1": "rgba(1, 2, 3, 0.5)",
             "bottom_fill_color2": "red"}"##
    ));
    let options: serde_json::Value =
        serde_json::from_str(&chart.series_options_json(0).unwrap()).unwrap();
    assert_eq!(options["price_line_color"], "#FF0000");
    assert_eq!(options["top_line_color"], "#FF0000");
    assert_eq!(options["top_fill_color1"], "rgba(1, 2, 3, 0.5)");
    assert_eq!(options["top_fill_color2"], "red");
    assert_eq!(options["bottom_line_color"], "#FF0000");
    assert_eq!(options["bottom_fill_color1"], "rgba(1, 2, 3, 0.5)");
    assert_eq!(options["bottom_fill_color2"], "red");

    // The serialized options remain a fixed point under re-apply.
    let serialized = chart.series_options_json(0).unwrap();
    assert!(chart.series_apply_options_json(0, &serialized));
    assert_eq!(chart.series_options_json(0).unwrap(), serialized);
}

#[test]
fn series_apply_options_json_ignores_unknown_keys_and_bad_input() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    // Unknown keys, wrong types, and out-of-range enum values leave state untouched.
    assert!(chart.series_apply_options_json(
        0,
        r#"{"unknown_key": 1, "line_style": 9, "price_line_source": 4, "price_line_extent": "wide", "line_visible": "yes",
            "price_line_width": -2, "price_line_color": 7}"#
    ));
    let options: serde_json::Value =
        serde_json::from_str(&chart.series_options_json(0).unwrap()).unwrap();
    assert_eq!(options["line_style"], 0);
    assert_eq!(options["price_line_source"], 0);
    assert_eq!(options["price_line_extent"], "partial");
    assert_eq!(options["line_visible"], true);
    assert_eq!(options["price_line_width"], 1.0);
    assert_eq!(options["price_line_color"], "");

    // A partial patch merges: untouched keys keep their values (reference merge semantics).
    assert!(chart.series_apply_options_json(0, r#"{"line_style": 3}"#));
    let options: serde_json::Value =
        serde_json::from_str(&chart.series_options_json(0).unwrap()).unwrap();
    assert_eq!(options["line_style"], 3);
    assert_eq!(options["last_value_visible"], true);

    // Malformed JSON and unknown/removed ids report failure without touching state.
    assert!(!chart.series_apply_options_json(0, "{ nope"));
    assert!(!chart.series_apply_options_json(999, "{}"));
    assert!(!chart.series_apply_options_json(0, "[]"));
    let options: serde_json::Value =
        serde_json::from_str(&chart.series_options_json(0).unwrap()).unwrap();
    assert_eq!(options["line_style"], 3);
}

// --- per-data-point colors (reference data-item colors) ---

/// Line chart with four bars and a red body override on bar 1.
fn point_colored_chart() -> ChartEngine {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    chart.series[0].kind = SeriesKind::Line;
    let times = [1.0, 2.0, 3.0, 4.0];
    let values = [10.0, 11.0, 12.0, 13.0];
    chart
        .set_series_data(0, &times, &values, &values, &values, &values)
        .unwrap();
    assert!(chart.set_series_point_colors(0, Some(vec![0, 0xFF0000FF, 0, 0]), None, None));
    chart.time_scale.set_width(800.0);
    chart.fit_content();
    chart
}

#[test]
fn point_colors_validate_lengths_and_reset_on_set_data() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    let times = [1.0, 2.0, 3.0];
    let values = [10.0, 11.0, 12.0];
    chart
        .set_series_data(0, &times, &values, &values, &values, &values)
        .unwrap();

    // A channel that does not match the row count rejects the whole call (no partial state).
    assert!(!chart.set_series_point_colors(0, Some(vec![1, 2]), None, None));
    assert!(!chart.data.has_point_colors(0));
    // Unknown series ids reject.
    assert!(!chart.set_series_point_colors(99, Some(vec![1, 2, 3]), None, None));

    assert!(chart.set_series_point_colors(0, Some(vec![1, 2, 3]), None, None));
    assert!(chart.data.has_point_colors(0));

    // set_series_data invalidates the point colors (the host re-installs them after).
    chart
        .set_series_data(0, &times, &values, &values, &values, &values)
        .unwrap();
    assert!(!chart.data.has_point_colors(0));
}

/// Body-channel override at `row` (reference data-item color), for the point-color tests.
fn body_color_at(chart: &ChartEngine, id: SeriesId, row: usize) -> Option<u32> {
    chart.data.point_color(
        id,
        charts_core::model::data_layer::PointColorChannel::Body,
        row,
    )
}

#[test]
fn point_colors_stay_aligned_through_updates() {
    let mut chart = point_colored_chart();
    assert_eq!(body_color_at(&chart, 0, 1), Some(0xFF0000FF));

    // Append with a styled update: the new bar carries its own channels.
    assert!(chart.update_series_bar_styled(
        0,
        5.0,
        [14.0, 14.0, 14.0, 14.0],
        [Some(0x00FF00FF), None, None],
    ));
    assert_eq!(body_color_at(&chart, 0, 4), Some(0x00FF00FF));
    assert_eq!(body_color_at(&chart, 0, 1), Some(0xFF0000FF));

    // Append with a plain update: no override on the new bar, channels stay aligned.
    assert!(chart.update_series_bar(0, 6.0, [15.0, 15.0, 15.0, 15.0]));
    assert_eq!(body_color_at(&chart, 0, 5), None);
    assert_eq!(body_color_at(&chart, 0, 4), Some(0x00FF00FF));

    // Replace-last with a styled update retargets the bar's channels.
    assert!(chart.update_series_bar_styled(
        0,
        6.0,
        [15.0, 15.0, 15.0, 15.0],
        [Some(0x0000FFFF), None, None],
    ));
    assert_eq!(body_color_at(&chart, 0, 5), Some(0x0000FFFF));

    // Insert ahead of the first bar with a plain update (the rebuild path): existing
    // overrides shift with their rows.
    assert!(chart.update_series_bar(0, 0.0, [8.0, 8.0, 8.0, 8.0]));
    assert_eq!(body_color_at(&chart, 0, 0), None); // the inserted bar
    assert_eq!(body_color_at(&chart, 0, 2), Some(0xFF0000FF)); // old row 1
    assert_eq!(body_color_at(&chart, 0, 6), Some(0x0000FFFF)); // old row 5
}

#[test]
fn point_colors_follow_the_winning_row_under_dedupe() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    // Duplicate time 2: the later row (value 25, color 99) wins, taking its color along.
    let report = chart
        .set_series_data_styled(
            0,
            &[1.0, 2.0, 2.0, 3.0],
            &[10.0, 20.0, 25.0, 30.0],
            &[10.0, 20.0, 25.0, 30.0],
            &[10.0, 20.0, 25.0, 30.0],
            &[10.0, 20.0, 25.0, 30.0],
            [Some(vec![10, 20, 99, 30]), None, None],
        )
        .unwrap();
    assert_eq!(report.dropped_duplicate, 1);
    assert_eq!(
        (0..3)
            .map(|row| body_color_at(&chart, 0, row))
            .collect::<Vec<_>>(),
        vec![Some(10), Some(99), Some(30)]
    );

    // A color channel length mismatch rejects the ingest like a column mismatch.
    assert!(
        chart
            .set_series_data_styled(
                0,
                &[1.0, 2.0],
                &[1.0, 2.0],
                &[1.0, 2.0],
                &[1.0, 2.0],
                &[1.0, 2.0],
                [Some(vec![1]), None, None],
            )
            .is_err()
    );
}

// --- per-series price_format (reference PriceFormat) ---

#[test]
fn price_format_defaults_and_options_round_trip() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    // reference series-options-defaults.ts: {type:'price', precision:2, minMove:0.01}.
    let options: serde_json::Value =
        serde_json::from_str(&chart.series_options_json(0).unwrap()).unwrap();
    assert_eq!(
        options["price_format"],
        serde_json::json!({"type": "price", "precision": 2, "min_move": 0.01})
    );

    // Applying each built-in type round-trips through series_options_json; a nested
    // price_format key in a general options patch routes to the same applier.
    assert!(chart.series_apply_price_format_json(0, r#"{"type": "volume", "precision": 1}"#));
    let options: serde_json::Value =
        serde_json::from_str(&chart.series_options_json(0).unwrap()).unwrap();
    // the reference's PriceFormatVolume is exactly {type:"volume"}; the apply-time precision superset is
    // kept by the formatter but not serialized.
    assert_eq!(
        options["price_format"],
        serde_json::json!({"type": "volume"})
    );
    assert!(chart.series_apply_options_json(0, &chart.series_options_json(0).unwrap()));

    assert!(chart.series_apply_options_json(
        0,
        r#"{"price_format": {"type": "percent", "precision": 3}}"#
    ));
    let options: serde_json::Value =
        serde_json::from_str(&chart.series_options_json(0).unwrap()).unwrap();
    assert_eq!(
        options["price_format"],
        serde_json::json!({"type": "percent", "precision": 3})
    );

    assert!(chart.series_apply_price_format_json(
        0,
        r#"{"type": "price", "precision": 4, "min_move": 0.0001}"#
    ));
    let options: serde_json::Value =
        serde_json::from_str(&chart.series_options_json(0).unwrap()).unwrap();
    assert_eq!(
        options["price_format"],
        serde_json::json!({"type": "price", "precision": 4, "min_move": 0.0001})
    );
    // Fixed-point round-trip.
    let serialized = chart.series_options_json(0).unwrap();
    assert!(chart.series_apply_options_json(0, &serialized));
    assert_eq!(chart.series_options_json(0).unwrap(), serialized);

    // Malformed patches and unknown types/ids report failure.
    assert!(!chart.series_apply_price_format_json(0, "{ nope"));
    assert!(!chart.series_apply_price_format_json(0, r#"{"type": "nope"}"#));
    assert!(!chart.series_apply_price_format_json(0, r#"{"precision": 2}"#));
    assert!(!chart.series_apply_price_format_json(999, r#"{"type": "price"}"#));
}

#[test]
fn price_format_check_matches_apply_and_changes_nothing() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    let before = chart.series_options_json(0).unwrap();
    let valid = r#"{"type":"price","precision":4,"min_move":0.0001}"#;
    assert!(chart.check_price_format_json(valid).is_ok());
    for bad in [
        "{ nope",
        r#"{"type":"nope"}"#,
        r#"{"precision":2}"#,
        r#"{"type":"price","precision":99}"#,
        r#"{"type":"price","tick_table":[]}"#,
    ] {
        assert!(chart.check_price_format_json(bad).is_err(), "{bad}");
    }
    assert_eq!(chart.series_options_json(0).unwrap(), before);
}

#[test]
fn price_format_drives_last_value_label_and_ticks() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    chart.series[0].kind = SeriesKind::Line;
    let times = [1.0, 2.0, 3.0];
    let values = [1500.0, 2500.0, 2_500_000.0];
    chart
        .set_series_data(0, &times, &values, &values, &values, &values)
        .unwrap();
    chart.time_scale.set_width(800.0);
    chart.fit_content();

    let label_texts = |chart: &mut ChartEngine| {
        chart
            .build_axis_frame(
                80.0,
                |t, _bold| t.len() as f64 * 7.0,
                |t, _bold| t.len() as f64 * 6.0,
            )
            .labels
            .into_iter()
            .map(|l| l.text)
            .collect::<Vec<_>>()
    };

    // Default: two-decimal price labels.
    let texts = label_texts(&mut chart);
    assert!(texts.iter().any(|t| t == "2,500,000.00"), "{texts:?}");

    // Volume format: K/M/B suffixes on the series' last-value label and the axis ticks
    // (the series is the scale's primary source).
    assert!(chart.series_apply_price_format_json(0, r#"{"type": "volume", "precision": 1}"#));
    let texts = label_texts(&mut chart);
    assert!(texts.iter().any(|t| t == "2.5M"), "{texts:?}");
    assert!(!texts.iter().any(|t| t == "2,500,000.00"), "{texts:?}");

    // Percent format: a % sign (precision as decimal digits; see the reference-quirk note at
    // `format_with_price_format`).
    assert!(chart.series_apply_price_format_json(0, r#"{"type": "percent", "precision": 0}"#));
    let texts = label_texts(&mut chart);
    assert!(texts.iter().any(|t| t.ends_with('%')), "{texts:?}");

    // Price format with four decimals.
    assert!(chart.series_apply_price_format_json(
        0,
        r#"{"type": "price", "precision": 4, "min_move": 0.0001}"#
    ));
    let texts = label_texts(&mut chart);
    assert!(texts.iter().any(|t| t == "2,500,000.0000"), "{texts:?}");
}

#[test]
fn price_format_custom_fn_invocation_and_clearing() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    chart.series[0].kind = SeriesKind::Line;
    let times = [1.0, 2.0, 3.0];
    let values = [10.0, 11.0, 12.0];
    chart
        .set_series_data(0, &times, &values, &values, &values, &values)
        .unwrap();
    chart.time_scale.set_width(800.0);
    chart.fit_content();

    let label_texts = |chart: &mut ChartEngine| {
        chart
            .build_axis_frame(
                80.0,
                |t, _bold| t.len() as f64 * 7.0,
                |t, _bold| t.len() as f64 * 6.0,
            )
            .labels
            .into_iter()
            .map(|l| l.text)
            .collect::<Vec<_>>()
    };

    // The custom fn drives the series' labels (reference priceFormat.formatter).
    assert!(chart.set_series_price_formatter(0, Box::new(|price| Some(format!("P{price:.1}"))),));
    let texts = label_texts(&mut chart);
    assert!(texts.iter().any(|t| t == "P12.0"), "{texts:?}");
    // Custom serializes without the fn.
    let options: serde_json::Value =
        serde_json::from_str(&chart.series_options_json(0).unwrap()).unwrap();
    assert_eq!(
        options["price_format"],
        serde_json::json!({"type": "custom", "min_move": 0.01})
    );

    // `{type:"custom"}` keeps the installed fn (reference merge of a partial priceFormat patch).
    assert!(chart.series_apply_price_format_json(0, r#"{"type": "custom", "min_move": 0.5}"#));
    let texts = label_texts(&mut chart);
    assert!(texts.iter().any(|t| t == "P12.0"), "{texts:?}");

    // A declining fn (None return, e.g. a throw at the JS boundary) falls back to built-in.
    assert!(chart.set_series_price_formatter(0, Box::new(|_| None)));
    let texts = label_texts(&mut chart);
    assert!(texts.iter().any(|t| t == "12.00"), "{texts:?}");

    // Switching to a non-custom type clears the fn: back to custom, no fn remains.
    assert!(chart.series_apply_price_format_json(0, r#"{"type": "price"}"#));
    assert!(chart.series_apply_price_format_json(0, r#"{"type": "custom"}"#));
    let texts = label_texts(&mut chart);
    assert!(texts.iter().any(|t| t == "12.00"), "{texts:?}");
    assert!(!texts.iter().any(|t| t == "P12.0"), "{texts:?}");
}

#[test]
fn price_format_labels_follow_their_owning_series() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    chart.series[0].kind = SeriesKind::Line;
    let times = [1.0, 2.0, 3.0];
    let values = [10.0, 11.0, 12.0];
    chart
        .set_series_data(0, &times, &values, &values, &values, &values)
        .unwrap();
    let second = chart.add_series(SeriesKind::Line);
    chart
        .set_series_data(second, &times, &values, &values, &values, &values)
        .unwrap();
    chart.time_scale.set_width(800.0);
    chart.fit_content();

    // The second series formats with four decimals; the primary stays at the default.
    assert!(chart.series_apply_price_format_json(
        second,
        r#"{"type": "price", "precision": 4, "min_move": 0.0001}"#
    ));
    // Its price-line label uses its OWN format.
    let line_id = chart.create_price_line(
        second,
        11.0,
        Color::rgb(0, 0, 0),
        1,
        charts_render::draw_list::LineStyle::Solid,
        "",
    );
    assert!(line_id > 0);
    let axis = chart.build_axis_frame(
        80.0,
        |t, _bold| t.len() as f64 * 7.0,
        |t, _bold| t.len() as f64 * 6.0,
    );
    let boxed: Vec<_> = axis
        .labels
        .iter()
        .filter(|l| l.background.is_some())
        .map(|l| l.text.clone())
        .collect();
    assert!(
        boxed.iter().any(|t| t == "12.0000"),
        "second series' own last-value label: {boxed:?}"
    );
    assert!(
        boxed.iter().any(|t| t == "11.0000"),
        "second series' price-line label: {boxed:?}"
    );
    assert!(
        boxed.iter().any(|t| t == "12.00"),
        "primary series' default-format label: {boxed:?}"
    );

    // The crosshair price label uses the label source's format: restore the second series to
    // the default, give the ACCENT series the four-decimal format, and magnet-snap the
    // crosshair to the 11.0 close â€” "11.0000" is a text no other label produces.
    assert!(chart.series_apply_price_format_json(
        second,
        r#"{"type": "price", "precision": 2, "min_move": 0.01}"#
    ));
    assert!(chart.series_apply_price_format_json(
        0,
        r#"{"type": "price", "precision": 4, "min_move": 0.0001}"#
    ));
    chart.crosshair_mode = CrosshairMode::Magnet;
    let y11 = chart.series_price_to_coordinate(0, 11.0).unwrap();
    let x1 = chart.time_to_coordinate(2.0).unwrap();
    chart.crosshair = Some((x1, y11));
    let axis = chart.build_axis_frame(
        80.0,
        |t, _bold| t.len() as f64 * 7.0,
        |t, _bold| t.len() as f64 * 6.0,
    );
    assert!(
        axis.labels
            .iter()
            .any(|l| l.background.is_some() && l.text == "11.0000"),
        "crosshair label in the primary (label source) series' format"
    );
    assert!(
        axis.labels
            .iter()
            .any(|l| l.background.is_some() && l.text == "12.00"),
        "second series back to the default format"
    );
}

// ---- wave: shiftVisibleRangeOnNewBar / whitespace / pop / lastValueData / programmatic ----
// ---- crosshair / locale / series order / verbatim colors (reference ports; see item refs)   ----

/// Install `n` ascending real bars (close = 100 + i) on series 0 and lay out the scale.
fn install_bars(chart: &mut ChartEngine, n: usize) {
    chart.time_scale.set_width(800.0);
    let times: Vec<f64> = (1..=n).map(|i| i as f64).collect();
    let values: Vec<f64> = (0..n).map(|i| 100.0 + i as f64).collect();
    chart
        .set_series_data(0, &times, &values, &values, &values, &values)
        .unwrap();
}

#[test]
fn new_bar_shift_follows_at_the_right_edge() {
    // reference chart-model.ts:968-983: last bar visible + shiftVisibleRangeOnNewBar (default
    // true) -> no right-offset compensation, the view follows the new bar.
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    install_bars(&mut chart, 10);
    assert_eq!(chart.right_offset(), 0.0);
    chart.update_series_bar(0, 11.0, [109.0, 110.0, 108.0, 109.0]);
    assert_eq!(chart.right_offset(), 0.0, "right edge follows new bars");
    assert_eq!(chart.time_scale.base_index(), 10);
}

#[test]
fn new_bar_compensation_keeps_bars_when_scrolled_back() {
    // Scrolled into the past (last bar not visible): the right offset compensates by the
    // number of new bars so the same bars stay in view (no drift).
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    install_bars(&mut chart, 10);
    chart.set_right_offset(-5.0);
    let before = chart.time_scale.visible_strict_range().unwrap();
    chart.update_series_bar(0, 11.0, [109.0, 110.0, 108.0, 109.0]);
    assert_eq!(chart.right_offset(), -6.0);
    let after = chart.time_scale.visible_strict_range().unwrap();
    assert_eq!(
        (before.left(), before.right()),
        (after.left(), after.right()),
        "same bars stay in view after compensation"
    );
}

#[test]
fn new_bar_compensation_when_shift_disabled_at_the_edge() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    install_bars(&mut chart, 10);
    chart.set_shift_visible_range_on_new_bar(false);
    chart.update_series_bar(0, 11.0, [109.0, 110.0, 108.0, 109.0]);
    assert_eq!(chart.right_offset(), -1.0);
    // After the compensation the last bar is outside the visible range, so the next append
    // keeps compensating even with the option back on (reference parity: the view stays put).
    chart.set_shift_visible_range_on_new_bar(true);
    chart.update_series_bar(0, 12.0, [110.0, 111.0, 109.0, 110.0]);
    assert_eq!(chart.right_offset(), -2.0);
}

#[test]
fn whitespace_replacement_shift_is_gated_by_the_option() {
    let nan = f64::NAN;
    // 10 real bars plus an explicit whitespace time point at 11.
    let build = |chart: &mut ChartEngine| {
        chart.time_scale.set_width(800.0);
        let times: Vec<f64> = (1..=11).map(|i| i as f64).collect();
        let values: Vec<f64> = (0..10)
            .map(|i| 100.0 + i as f64)
            .chain(std::iter::once(nan))
            .collect();
        chart
            .set_series_data(0, &times, &values, &values, &values, &values)
            .unwrap();
        assert_eq!(chart.time_scale.base_index(), 9, "base skips trailing ws");
    };

    // Default (allow=false): replacing the whitespace at the right edge compensates.
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    build(&mut chart);
    chart.update_series_bar(0, 11.0, [110.0, 111.0, 109.0, 110.0]);
    assert_eq!(chart.right_offset(), -1.0);

    // allow=true: the view follows the replacement like a real new bar.
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    build(&mut chart);
    chart.set_allow_shift_visible_range_on_whitespace_replacement(true);
    chart.update_series_bar(0, 11.0, [110.0, 111.0, 109.0, 110.0]);
    assert_eq!(chart.right_offset(), 0.0);
}

#[test]
fn time_scale_shift_options_route_via_json_and_round_trip() {
    let mut chart = ChartEngine::new(300.0, 200.0, 1.0);
    let options: serde_json::Value =
        serde_json::from_str(&chart.time_scale_options_json()).unwrap();
    // reference defaults (time-scale-options-defaults.ts:17-18)
    assert_eq!(options["shift_visible_range_on_new_bar"], true);
    assert_eq!(
        options["allow_shift_visible_range_on_whitespace_replacement"],
        false
    );
    chart
        .apply_options(
            r#"{"timeScale":{"shiftVisibleRangeOnNewBar":false,"allowShiftVisibleRangeOnWhitespaceReplacement":true}}"#,
        )
        .unwrap();
    let options: serde_json::Value =
        serde_json::from_str(&chart.time_scale_options_json()).unwrap();
    assert_eq!(options["shift_visible_range_on_new_bar"], false);
    assert_eq!(
        options["allow_shift_visible_range_on_whitespace_replacement"],
        true
    );
}

// ---- whitespace data items (reference {time}-only rows) ----

#[test]
fn whitespace_rows_draw_nothing_but_keep_their_slots() {
    use charts_render::draw_list::Prim;
    let nan = f64::NAN;
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    chart.series[0].kind = SeriesKind::Line;
    chart
        .set_series_data(
            0,
            &[1.0, 2.0, 3.0, 4.0, 5.0],
            &[10.0, 11.0, nan, 12.0, 13.0],
            &[10.0, 11.0, nan, 12.0, 13.0],
            &[10.0, 11.0, nan, 12.0, 13.0],
            &[10.0, 11.0, nan, 12.0, 13.0],
        )
        .unwrap();
    // the whitespace time keeps its merged slot (reference keeps the time-scale point)
    assert_eq!(chart.data.merged_times(), &[1, 2, 3, 4, 5]);
    chart.time_scale.set_width(800.0);
    chart.fit_content();
    let frame = chart.build_frame();
    let points: u32 = frame.panes[0]
        .main
        .iter()
        .map(|p| match p {
            Prim::Polyline { point_count, .. } => *point_count,
            _ => 0,
        })
        .sum();
    // the line skips the whitespace row and connects the four real bars across the gap
    assert_eq!(points, 4);
    // and the autoscale ignores it
    let range = chart.panes[0].price_scale.price_range().unwrap();
    assert_eq!(range.min_value(), 10.0);
    assert_eq!(range.max_value(), 13.0);
}

#[test]
fn whitespace_update_replaces_the_bar_and_skips_last_value() {
    let nan = f64::NAN;
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    install_bars(&mut chart, 3);
    chart.fit_content();
    // reference `series.update` with a {time}-only item replaces the last bar with whitespace.
    assert!(chart.update_series_bar(0, 3.0, [nan, nan, nan, nan]));
    let data = chart.series_data(0);
    assert_eq!(data.len(), 3);
    assert!(data[2].close.is_nan());
    // last-value label tracks the last real bar (close of bar 2 = 101)
    let axis = chart.build_axis_frame(
        80.0,
        |t, _bold| t.len() as f64 * 7.0,
        |t, _bold| t.len() as f64 * 6.0,
    );
    let texts: Vec<String> = axis.labels.iter().map(|l| l.text.clone()).collect();
    assert!(
        texts.iter().any(|t| t == "101.00"),
        "last-value label skips whitespace: {texts:?}"
    );
    assert!(!texts.iter().any(|t| t == "102.00"));
}

#[test]
fn magnet_treats_whitespace_as_no_bar() {
    use charts_render::draw_list::Prim;
    let nan = f64::NAN;
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    chart
        .set_series_data(
            0,
            &[1.0, 2.0, 3.0],
            &[10.0, nan, 12.0],
            &[10.0, nan, 12.0],
            &[10.0, nan, 12.0],
            &[10.0, nan, 12.0],
        )
        .unwrap();
    chart.time_scale.set_width(800.0);
    chart.fit_content();
    chart.crosshair_mode = CrosshairMode::Magnet;
    // Cursor over the whitespace bar (time 2): no candidate, the horizontal line stays at
    // the raw cursor y instead of snapping to a bar price. (The crosshair's HLine is told
    // apart from the built-in last-price line by the crosshair grey — both are Dashed now.)
    let crosshair_hline_y = |frame: &ChartFrame| {
        frame.panes[0].main.iter().find_map(|p| match p {
            Prim::HLine { y, color, .. }
                if *color
                    == Color::rgba(
                        charts_core::style::DEFAULT_CROSSHAIR_LINE_RGB.0,
                        charts_core::style::DEFAULT_CROSSHAIR_LINE_RGB.1,
                        charts_core::style::DEFAULT_CROSSHAIR_LINE_RGB.2,
                        0xff,
                    ) =>
            {
                Some(*y)
            }
            _ => None,
        })
    };
    let x_ws = chart.time_to_coordinate(2.0).unwrap();
    chart.crosshair = Some((x_ws, 10.0));
    let frame = chart.build_frame();
    assert_eq!(
        crosshair_hline_y(&frame),
        Some(10),
        "whitespace: no magnet snap"
    );
    // Over the real bar at time 3 the magnet snaps to its close coordinate.
    let x_bar = chart.time_to_coordinate(3.0).unwrap();
    chart.crosshair = Some((x_bar, 10.0));
    let snapped = chart.series_price_to_coordinate(0, 12.0).unwrap();
    let frame = chart.build_frame();
    assert_eq!(crosshair_hline_y(&frame), Some(snapped.round() as i32));
}

// ---- series pop / lastValueData / priceFormatter ----

#[test]
fn series_pop_removes_tail_and_shifts_point_colors() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    install_bars(&mut chart, 5);
    assert!(chart.set_series_point_colors(0, Some(vec![11, 22, 33, 44, 55]), None, None));
    assert_eq!(chart.series_pop(0, 0), Some(5), "count 0 is a no-op");
    assert_eq!(chart.series_pop(0, 2), Some(3));
    assert_eq!(
        chart.data.point_color(
            0,
            charts_core::model::data_layer::PointColorChannel::Body,
            0
        ),
        Some(11)
    );
    assert_eq!(
        chart.data.point_color(
            0,
            charts_core::model::data_layer::PointColorChannel::Body,
            2
        ),
        Some(33)
    );
    assert_eq!(
        chart.data.point_color(
            0,
            charts_core::model::data_layer::PointColorChannel::Body,
            3
        ),
        None
    );
    assert_eq!(chart.data.merged_times(), &[1, 2, 3]);
    // clamp to the data length; unknown/removed ids report None
    assert_eq!(chart.series_pop(0, 99), Some(0));
    assert_eq!(chart.series_pop(42, 1), None);
}

#[test]
fn series_last_value_data_global_visible_and_whitespace() {
    let nan = f64::NAN;
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    chart
        .set_series_data(
            0,
            &[1.0, 2.0, 3.0, 4.0],
            &[10.0, 20.0, 30.0, nan],
            &[10.0, 20.0, 30.0, nan],
            &[10.0, 20.0, 30.0, nan],
            &[10.0, 20.0, 30.0, nan],
        )
        .unwrap();
    chart.time_scale.set_width(800.0);
    chart.fit_content();

    // global last: skips the trailing whitespace bar
    let global: serde_json::Value =
        serde_json::from_str(&chart.series_last_value_data(0, true).unwrap()).unwrap();
    assert_eq!(global["value"], 30.0);
    assert_eq!(global["formatted"], "30.00");
    assert_eq!(global["time"], 3);
    // visible last with the right edge at index 1: the bar at time 2
    chart.set_right_offset(-1.0);
    let visible: serde_json::Value =
        serde_json::from_str(&chart.series_last_value_data(0, false).unwrap()).unwrap();
    assert_eq!(visible["value"], 20.0);
    assert_eq!(visible["time"], 2);
    // unknown id -> None ("" at the wasm boundary)
    assert!(chart.series_last_value_data(42, true).is_none());
}

#[test]
fn series_format_price_uses_the_resolved_price_format() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    install_bars(&mut chart, 2);
    // built-in default (price, 2 decimals)
    assert_eq!(
        chart.series_format_price(0, 12.345).as_deref(),
        Some("12.35")
    );
    // per-series precision
    assert!(
        chart.series_apply_price_format_json(
            0,
            r#"{"type":"price","precision":4,"min_move":0.0001}"#
        )
    );
    assert_eq!(
        chart.series_format_price(0, 12.345).as_deref(),
        Some("12.3450")
    );
    // volume / percent built-ins
    assert!(chart.series_apply_price_format_json(0, r#"{"type":"volume"}"#));
    assert_eq!(
        chart.series_format_price(0, 1500.0).as_deref(),
        Some("1.5K")
    );
    assert!(chart.series_apply_price_format_json(0, r#"{"type":"percent","precision":1}"#));
    assert_eq!(
        chart.series_format_price(0, 12.345).as_deref(),
        Some("12.3%")
    );
    // custom fn first, declining fn -> chart formatter fallback -> built-in
    chart.set_series_price_formatter(0, Box::new(|v| Some(format!("px:{v}"))));
    assert_eq!(chart.series_format_price(0, 1.5).as_deref(), Some("px:1.5"));
    chart.set_series_price_formatter(0, Box::new(|_| None));
    assert_eq!(chart.series_format_price(0, 1.5).as_deref(), Some("1.50"));
    chart.set_price_formatter(Some(Box::new(|v| Some(format!("chart:{v}")))));
    assert_eq!(
        chart.series_format_price(0, 1.5).as_deref(),
        Some("chart:1.5")
    );
    assert!(chart.series_format_price(42, 1.5).is_none());
}

// ---- programmatic crosshair ----

#[test]
fn crosshair_position_set_reject_and_clear() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    install_bars(&mut chart, 5);
    chart.fit_content();
    // lay the panes/scales out (a frame build does layout + autoscale)
    chart.build_frame();
    // time resolves to a bar: x is the bar coordinate, y the price on the series' scale
    let x = chart.time_to_coordinate(3.0).unwrap();
    let y = chart.series_price_to_coordinate(0, 102.0).unwrap();
    assert!(chart.set_crosshair_position(102.0, 3.0, 0));
    let (cx, cy) = chart.crosshair.unwrap();
    assert_eq!(cx, x);
    assert_eq!(cy, y);
    // a non-bar time is rejected and leaves the previous position untouched
    assert!(!chart.set_crosshair_position(102.0, 3.5, 0));
    assert_eq!(chart.crosshair, Some((x, y)));
    // unknown series / non-finite price rejected
    assert!(!chart.set_crosshair_position(102.0, 3.0, 42));
    assert!(!chart.set_crosshair_position(f64::NAN, 3.0, 0));
    // clear drops the stored position
    chart.clear_crosshair_position();
    assert_eq!(chart.crosshair, None);
    // a following frame draws it: set again and check the crosshair prims exist
    assert!(chart.set_crosshair_position(102.0, 3.0, 0));
    let frame = chart.build_frame();
    assert!(
        frame.panes[0]
            .main
            .iter()
            .any(|p| matches!(p, charts_render::draw_list::Prim::VLine { .. }))
    );
}

// ---- locale / dateFormat ----

/// Crosshair time-label text of the bar at `time`, with the crosshair parked on it.
fn crosshair_time_label(chart: &mut ChartEngine, time: f64) -> Option<String> {
    let x = chart.time_to_coordinate(time)?;
    chart.crosshair = Some((x, 10.0));
    chart
        .build_axis_frame(
            80.0,
            |t, _bold| t.len() as f64 * 7.0,
            |t, _bold| t.len() as f64 * 6.0,
        )
        .labels
        .into_iter()
        .find(|l| l.background.is_some() && l.midpoint == AxisTextMidpoint::StableTime)
        .map(|l| l.text)
}

#[test]
fn shared_time_formatter_matches_the_zoned_axis_label() {
    let ts = 1_767_229_200.0; // 2026-01-01 01:00 UTC, previous day in New York.
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    chart
        .set_series_data(0, &[ts], &[10.0], &[10.0], &[10.0], &[10.0])
        .unwrap();
    chart.time_scale.set_width(800.0);
    chart.fit_content();
    chart.set_date_format("yyyy-MM-dd");
    chart.set_time_zone("America/New_York").unwrap();
    let formatted = chart.format_crosshair_ts(ts as i64);
    assert_eq!(formatted, "2025-12-31   20:00");
    assert_eq!(
        crosshair_time_label(&mut chart, ts).as_deref(),
        Some(formatted.as_str())
    );
}

#[test]
fn date_format_drives_the_crosshair_time_label() {
    // 2018-06-25T14:30:45Z
    let ts = 1_529_937_045.0;
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    chart.set_time_visible(false); // date-only labels for these assertions
    chart
        .set_series_data(0, &[ts], &[10.0], &[10.0], &[10.0], &[10.0])
        .unwrap();
    chart.time_scale.set_width(800.0);
    chart.fit_content();
    // Engine default `dd MMM 'yy`
    assert_eq!(
        crosshair_time_label(&mut chart, ts).as_deref(),
        Some("25 Jun '18")
    );
    chart.set_date_format("yyyy-MM-dd");
    assert_eq!(
        crosshair_time_label(&mut chart, ts).as_deref(),
        Some("2018-06-25")
    );
    chart.set_date_format("MMMM d, yyyy");
    assert_eq!(
        crosshair_time_label(&mut chart, ts).as_deref(),
        Some("June 25, 2018")
    );
    // options JSON routing (reference `applyOptions({ localization })`)
    chart
        .apply_options(r#"{"localization":{"dateFormat":"d/M/yy"}}"#)
        .unwrap();
    assert_eq!(
        crosshair_time_label(&mut chart, ts).as_deref(),
        Some("25/6/18")
    );
}

#[test]
fn injected_locale_month_names_drive_labels() {
    let ts = 1_529_937_045.0; // 2018-06-25T14:30:45Z
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    chart.set_time_visible(false);
    chart
        .set_series_data(0, &[ts], &[10.0], &[10.0], &[10.0], &[10.0])
        .unwrap();
    chart.time_scale.set_width(800.0);
    chart.fit_content();
    let mut short: [String; 12] = Default::default();
    let mut long: [String; 12] = Default::default();
    for (i, name) in [
        "Jan", "Feb", "Mär", "Apr", "Mai", "Jun", "Jul", "Aug", "Sep", "Okt", "Nov", "Dez",
    ]
    .iter()
    .enumerate()
    {
        short[i] = name.to_string();
        long[i] = format!("{name}ius");
    }
    chart.set_month_names(short, long);
    chart.set_date_format("dd MMM yyyy");
    assert_eq!(
        crosshair_time_label(&mut chart, ts).as_deref(),
        Some("25 Jun 2018")
    );
    chart.set_date_format("MMMM yyyy");
    assert_eq!(
        crosshair_time_label(&mut chart, ts).as_deref(),
        Some("Junius 2018")
    );
}

#[test]
fn day_of_week_quarter_and_twelve_hour_formats_drive_axis_crosshair_and_clock() {
    // 2026-12-21T07:30:00Z (Monday) and 2026-12-21T14:30:45Z (Monday).
    let ts_am = 1_797_838_200.0;
    let ts_pm = 1_797_863_445.0;
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    chart
        .set_series_data(
            0,
            &[ts_am, ts_am + 3600.0, ts_pm],
            &[10.0, 11.0, 12.0],
            &[10.0, 11.0, 12.0],
            &[10.0, 11.0, 12.0],
            &[10.0, 11.0, 12.0],
        )
        .unwrap();
    chart.time_scale.set_width(800.0);
    chart.fit_content();

    // Defaults remain unchanged.
    assert_eq!(chart.time_hours_format(), TimeHoursFormat::TwentyFourHours);
    assert_eq!(chart.date_format(), "dd MMM 'yy");
    assert_eq!(SUPPORTED_DATE_FORMATS.len(), 20);

    // Built-in patterns include weekday (`ddd`) directly — no separate toggle needed.
    chart.set_date_format("ddd dd/MM/yy");
    assert_eq!(
        crosshair_time_label(&mut chart, ts_am).as_deref(),
        Some("Mon 21/12/26   07:30")
    );
    chart.set_date_format("ddd MMM dd, yyyy");
    assert_eq!(
        crosshair_time_label(&mut chart, ts_am).as_deref(),
        Some("Mon Dec 21, 2026   07:30")
    );
    chart.set_date_format("ddd qq 'yy");
    assert_eq!(
        crosshair_time_label(&mut chart, ts_am).as_deref(),
        Some("Mon Q4 '26   07:30")
    );

    // Switch to 12-hours via apply_options and verify crosshair, ticks, clock, and options JSON.
    chart
        .apply_options(r#"{"timeScale":{"timeHoursFormat":"12-hours"}}"#)
        .unwrap();
    assert_eq!(chart.time_hours_format(), TimeHoursFormat::TwelveHours);
    assert_eq!(
        crosshair_time_label(&mut chart, ts_pm).as_deref(),
        Some("Mon Q4 '26   02:30 PM")
    );
    chart.set_seconds_visible(true);
    assert_eq!(
        crosshair_time_label(&mut chart, ts_pm).as_deref(),
        Some("Mon Q4 '26   02:30:45 PM")
    );
    assert_eq!(
        chart.time_zone_clock_text(ts_pm as i64, true),
        "02:30:45 PM UTC"
    );
    assert_eq!(chart.axis_label_width_cap(), 110.0);

    // Intraday bottom-axis ticks also use 12-hour formatting.
    chart.set_seconds_visible(false);
    let axis = chart.build_axis_frame(
        chart.axis_label_width_cap(),
        |t, _| t.len() as f64 * 7.0,
        |t, _| t.len() as f64 * 6.0,
    );
    let tick_texts: Vec<&str> = axis
        .labels
        .iter()
        .filter(|label| label.background.is_none() && label.y > chart.pane_h)
        .map(|label| label.text.as_str())
        .collect();
    assert!(
        tick_texts
            .iter()
            .any(|text| text.ends_with(" AM") || text.ends_with(" PM")),
        "expected 12-hour AM/PM time ticks, got {tick_texts:?}"
    );

    let options: serde_json::Value =
        serde_json::from_str(&chart.time_scale_options_json()).unwrap();
    assert_eq!(options["time_hours_format"], "12-hours");

    // Language switch updates built-in weekday names and dropdown sample previews; host override wins.
    chart.set_language(ChartLanguage::German);
    assert_eq!(chart.format_date_format_sample("ddd qq 'yy"), "Mo Q3 '97");
    chart.set_weekday_names([
        "Su".into(),
        "Mn".into(),
        "Tu".into(),
        "We".into(),
        "Th".into(),
        "Fr".into(),
        "Sa".into(),
    ]);
    assert_eq!(chart.format_date_format_sample("ddd qq yyyy"), "Mn Q3 1997");
}

// ---- last-price pulse defaults ----

#[test]
fn line_and_area_pulse_by_default_and_every_other_kind_stays_static() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    for kind in [
        SeriesKind::Line,
        SeriesKind::Area,
        SeriesKind::Candlestick,
        SeriesKind::Bar,
        SeriesKind::Histogram,
        SeriesKind::Baseline,
    ] {
        let id = chart.add_series(kind);
        assert_eq!(
            chart.series_entry_mut(id).unwrap().last_price_animation,
            matches!(kind, SeriesKind::Line | SeriesKind::Area),
            "{kind:?} pulse default"
        );
    }
}

#[test]
fn line_defaults_are_two_pixels_and_indicator_lines_never_pulse() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    install_bars(&mut chart, 30);
    let line = chart.add_series(SeriesKind::Line);
    let options: serde_json::Value =
        serde_json::from_str(&chart.series_options_json(line).unwrap()).unwrap();
    assert_eq!(options["line_width"], 2.0);
    let sma = chart.add_sma(0, 5).expect("sma output");
    let output = chart.series_entry_mut(sma).unwrap();
    assert_eq!(output.line_width, Some(2.0));
    assert!(!output.last_price_animation, "study lines do not pulse");
}

#[test]
fn pulse_follows_kind_defaults_but_an_explicit_choice_survives_type_changes() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    let id = chart.add_series(SeriesKind::Candlestick);
    let pulse = |chart: &mut ChartEngine| chart.series_entry_mut(id).unwrap().last_price_animation;
    chart.convert_series_kind(id, SeriesKind::Line);
    assert!(
        pulse(&mut chart),
        "untouched series adopts the line default"
    );
    chart.convert_series_kind(id, SeriesKind::Candlestick);
    assert!(!pulse(&mut chart), "and drops it again for candles");

    // An explicit opt-in on a static kind survives too.
    assert!(chart.set_series_last_price_animation(id, true));
    chart.convert_series_kind(id, SeriesKind::Bar);
    assert!(pulse(&mut chart), "opt-in survives conversion");

    chart.convert_series_kind(id, SeriesKind::Area);
    assert!(chart.set_series_last_price_animation(id, false));
    for kind in [SeriesKind::Line, SeriesKind::Candlestick, SeriesKind::Area] {
        chart.convert_series_kind(id, kind);
        assert!(
            !pulse(&mut chart),
            "opt-out survives conversion to {kind:?}"
        );
    }
}

#[test]
fn restating_the_line_pulse_default_does_not_carry_the_pulse_onto_candles() {
    use charts_render::draw_list::Prim;
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    install_bars(&mut chart, 20);
    chart.fit_content();
    chart.convert_series_kind(0, SeriesKind::Line);
    // Hosts re-send their whole style on every apply, including the default-on line pulse.
    assert!(chart.set_series_last_price_animation(0, true));
    assert!(chart.last_price_pulse_active());
    chart.convert_series_kind(0, SeriesKind::Candlestick);
    assert!(
        !chart.last_price_pulse_active(),
        "candles stop the animation clock"
    );
    let frame = chart.build_frame();
    assert!(
        !frame.panes[0]
            .main
            .iter()
            .any(|prim| matches!(prim, Prim::Circle { .. })),
        "candles paint no live-price pulse"
    );
    chart.convert_series_kind(0, SeriesKind::Area);
    assert!(chart.last_price_pulse_active(), "area restores its default");
}

#[test]
fn pulse_clock_runs_only_while_the_primary_series_draws_a_pulse() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    // The engine starts with one candlestick main series; the primary series owns the pulse.
    let id = 0;
    chart.convert_series_kind(id, SeriesKind::Line);
    assert!(
        !chart.last_price_pulse_active(),
        "no data, no animation loop"
    );
    chart
        .set_series_data(
            id,
            &[1.0, 2.0],
            &[5.0, 6.0],
            &[5.0, 6.0],
            &[5.0, 6.0],
            &[5.0, 6.0],
        )
        .unwrap();
    assert!(chart.last_price_pulse_active());
    assert!(chart.set_series_last_price_animation(id, false));
    assert!(
        !chart.last_price_pulse_active(),
        "host opt-out stops the loop"
    );
}

#[test]
fn pulse_advances_on_every_clock_tick_without_rebuilding_series_or_chrome() {
    use charts_render::draw_list::Prim;
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    chart.convert_series_kind(0, SeriesKind::Line);
    install_bars(&mut chart, 20);
    chart.fit_content();
    let ring = |chart: &mut ChartEngine| {
        chart.build_frame().panes[0]
            .main
            .iter()
            .filter_map(|prim| match prim {
                Prim::Circle {
                    radius,
                    stroke_width,
                    ..
                } if *stroke_width > 0.0 => Some(*radius),
                _ => None,
            })
            .next()
    };
    chart.animation_time = 100.0;
    let first = ring(&mut chart).expect("ring visible early in the cycle");
    chart.animation_time = 500.0;
    let second = ring(&mut chart).expect("ring still visible");
    assert!(
        second > first,
        "the ring must grow between ticks ({first} -> {second})"
    );
    // A clock tick rebuilds only the overlay layer, never series geometry.
    let stats = chart.frame_build_stats();
    assert_eq!(stats.series_rebuilds, 0);
    assert_eq!(stats.overlay_rebuilds, 1);
    // Rest phase: only the center point remains.
    chart.animation_time = 2000.0;
    assert_eq!(ring(&mut chart), None);
}

// ---- primary-series removal + series ordering ----

#[test]
fn removing_series_zero_falls_back_to_the_first_live_series() {
    use charts_render::draw_list::Prim;
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    install_bars(&mut chart, 3);
    chart.series[0].last_price_animation = true;
    let second = chart.add_series(SeriesKind::Line);
    chart
        .set_series_data(
            second,
            &[1.0, 2.0, 3.0],
            &[5.0, 6.0, 7.0],
            &[5.0, 6.0, 7.0],
            &[5.0, 6.0, 7.0],
            &[5.0, 6.0, 7.0],
        )
        .unwrap();
    chart.series_entry_mut(second).unwrap().last_price_animation = true;
    chart.time_scale.set_width(800.0);
    chart.fit_content();

    assert!(chart.remove_series(0));
    assert_eq!(chart.primary_series().map(|s| s.id), Some(second));

    // Crosshair labels still resolve against the remaining series...
    let ts = 2.0;
    assert!(crosshair_time_label(&mut chart, ts).is_some());
    // ...the last-price pulse follows the new primary...
    let frame = chart.build_frame();
    assert!(
        frame.panes[0]
            .main
            .iter()
            .any(|p| matches!(p, Prim::Circle { .. })),
        "pulse falls back to the first visible non-removed series"
    );
    // ...and last-value labels come from the remaining series (close 7).
    let axis = chart.build_axis_frame(
        80.0,
        |t, _bold| t.len() as f64 * 7.0,
        |t, _bold| t.len() as f64 * 6.0,
    );
    assert!(
        axis.labels
            .iter()
            .any(|l| l.background.is_some() && l.text == "7.00")
    );
}

#[test]
fn series_order_round_trips_and_rejects_bad_permutations() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    let s1 = chart.add_series(SeriesKind::Line);
    let s2 = chart.add_series(SeriesKind::Line);
    assert_eq!(chart.series_order_json(), "[0,1,2]");
    assert!(chart.set_series_order(vec![s2, 0, s1]));
    assert_eq!(chart.series_order_json(), "[2,0,1]");
    // wrong length, duplicate, unknown id: all rejected without state change
    assert!(!chart.set_series_order(vec![0, 1]));
    assert!(!chart.set_series_order(vec![0, 1, 2, 3]));
    assert!(!chart.set_series_order(vec![0, 1, 1]));
    assert!(!chart.set_series_order(vec![0, 1, 42]));
    assert_eq!(chart.series_order_json(), "[2,0,1]");
    // removed series leave the order
    assert!(chart.remove_series(s1));
    assert_eq!(chart.series_order_json(), "[2,0]");
    assert!(chart.set_series_order(vec![0, 2]));
    assert_eq!(chart.series_order_json(), "[0,2]");
}

#[test]
fn series_order_controls_paint_order() {
    use charts_render::draw_list::Prim;
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    install_bars(&mut chart, 3);
    chart.series[0].kind = SeriesKind::Line;
    chart.series[0].line_color = Some("#ff0000".to_string());
    let second = chart.add_series(SeriesKind::Line);
    chart
        .set_series_data(
            second,
            &[1.0, 2.0, 3.0],
            &[5.0, 6.0, 7.0],
            &[5.0, 6.0, 7.0],
            &[5.0, 6.0, 7.0],
            &[5.0, 6.0, 7.0],
        )
        .unwrap();
    chart.series_entry_mut(second).unwrap().line_color = Some("#0000ff".to_string());
    chart.time_scale.set_width(800.0);
    chart.fit_content();
    let poly_colors = |chart: &mut ChartEngine| {
        chart.build_frame().panes[0]
            .main
            .iter()
            .filter_map(|p| match p {
                Prim::Polyline { color, .. } => Some(color.to_hex()),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    // added order: the second series paints last (on top)
    assert_eq!(poly_colors(&mut chart), ["#ff0000", "#0000ff"]);
    assert!(chart.set_series_order(vec![second, 0]));
    assert_eq!(poly_colors(&mut chart), ["#0000ff", "#ff0000"]);
}

// ---- verbatim CSS color storage (item 2.13b) ----

#[test]
fn color_options_round_trip_verbatim() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    let fields: Vec<(&str, &str)> = vec![
        ("color", "#AaBbCc"),
        ("up_color", "#FF0000"),
        ("down_color", "rgb(1, 2, 3)"),
        ("wick_up_color", "rgba(4,5,6,0.5)"),
        ("wick_down_color", "#111"),
        ("border_up_color", "#222233"),
        ("border_down_color", "rebeccapurple"),
        ("area_top_color", "#12345678"),
        ("area_bottom_color", "rgba(9, 8, 7, 0.25)"),
    ];
    {
        let s = &mut chart.series[0];
        s.line_color = Some("#AaBbCc".to_string());
        s.up_color = Some("#FF0000".to_string());
        s.down_color = Some("rgb(1, 2, 3)".to_string());
        s.wick_up_color = Some("rgba(4,5,6,0.5)".to_string());
        s.wick_down_color = Some("#111".to_string());
        s.border_up_color = Some("#222233".to_string());
        s.border_down_color = Some("rebeccapurple".to_string());
        s.area_top_color = Some("#12345678".to_string());
        s.area_bottom_color = Some("rgba(9, 8, 7, 0.25)".to_string());
    }
    let options: serde_json::Value =
        serde_json::from_str(&chart.series_options_json(0).unwrap()).unwrap();
    for (key, applied) in &fields {
        assert_eq!(&options[key], applied, "verbatim round-trip for {key}");
    }
    // "" clears back to the follow/default state
    chart.series[0].up_color = None;
    let options: serde_json::Value =
        serde_json::from_str(&chart.series_options_json(0).unwrap()).unwrap();
    assert_eq!(options["up_color"], "");
}

#[test]
fn series_apply_options_accepts_the_style_fields_returned_by_options() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    assert!(chart.series_apply_options_json(
        0,
        r##"{
            "color":"#3B82F6",
            "up_color":"#10B981",
            "down_color":"#EF4444",
            "wick_up_color":"#34D399",
            "wick_down_color":"#F87171",
            "border_up_color":"#059669",
            "border_down_color":"#DC2626",
            "wick_visible":false,
            "border_visible":false,
            "line_width":4,
            "area_top_color":"#2563EB",
            "area_bottom_color":"#172554"
        }"##,
    ));

    let options: serde_json::Value =
        serde_json::from_str(&chart.series_options_json(0).unwrap()).unwrap();
    assert_eq!(options["color"], "#3B82F6");
    assert_eq!(options["up_color"], "#10B981");
    assert_eq!(options["down_color"], "#EF4444");
    assert_eq!(options["wick_up_color"], "#34D399");
    assert_eq!(options["wick_down_color"], "#F87171");
    assert_eq!(options["border_up_color"], "#059669");
    assert_eq!(options["border_down_color"], "#DC2626");
    assert_eq!(options["wick_visible"], false);
    assert_eq!(options["border_visible"], false);
    assert_eq!(options["line_width"], 4.0);
    assert_eq!(options["area_top_color"], "#2563EB");
    assert_eq!(options["area_bottom_color"], "#172554");
}

#[test]
fn unparseable_verbatim_colors_fall_back_at_render_time() {
    use charts_render::draw_list::Prim;
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    // Rising bars with a real body, so the up color paints (a flat doji paints no body).
    let times = [1.0, 2.0, 3.0];
    let open = [100.0, 101.0, 102.0];
    let close = open.map(|v| v + 4.0);
    let high = open.map(|v| v + 6.0);
    let low = open.map(|v| v - 2.0);
    chart
        .set_series_data(0, &times, &open, &high, &low, &close)
        .unwrap();
    chart.series[0].up_color = Some("rebeccapurple".to_string()); // stored, unparseable
    chart.time_scale.set_width(800.0);
    chart.fit_content();
    // The up bars render with the engine's canonical default, not the stored string.
    let up = Color::rgb(
        charts_core::style::DEFAULT_POSITIVE_RGB.0,
        charts_core::style::DEFAULT_POSITIVE_RGB.1,
        charts_core::style::DEFAULT_POSITIVE_RGB.2,
    );
    let frame = chart.build_frame();
    assert!(
        frame.panes[0]
            .main
            .iter()
            .any(|p| matches!(p, Prim::Rect { color, .. } if *color == up))
    );
    // but options() still returns the applied string verbatim
    let options: serde_json::Value =
        serde_json::from_str(&chart.series_options_json(0).unwrap()).unwrap();
    assert_eq!(options["up_color"], "rebeccapurple");
}

// ---- wave: reference v5 panes API + scale/time cosmetics + background gradient + separator ----
// ---- hover (chart-api.ts/pane-api.ts, price/time-scale options, pane-separator.ts)    ----

#[test]
fn panes_add_remove_swap_move_and_series_movement() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    install_bars(&mut chart, 5);
    let second = chart.add_series(SeriesKind::Line);
    let third = chart.add_series(SeriesKind::Histogram);

    // addPane appends and reports the new index (reference chart-api.ts addPane).
    let pane1 = chart.add_pane(false).unwrap();
    assert_eq!(pane1, 1);
    let pane2 = chart.add_pane(true).unwrap();
    assert_eq!(pane2, 2);
    assert!(chart.pane_preserve_empty(pane2));
    assert!(!chart.pane_preserve_empty(pane1));

    chart.set_series_pane(second, 1, Some(1.0));
    chart.set_series_pane(third, 2, Some(1.0));
    assert_eq!(chart.pane_series_ids(0), vec![0]);
    assert_eq!(chart.pane_series_ids(1), vec![second]);
    assert_eq!(chart.pane_series_ids(2), vec![third]);
    // Render order within a pane: bottom first (reference pane.ts orderedSources).
    let fourth = chart.add_series(SeriesKind::Area);
    chart.set_series_pane(fourth, 1, Some(1.0));
    assert_eq!(chart.pane_series_ids(1), vec![second, fourth]);

    // swapPanes: the panes trade places with their series assignments and stretch factors.
    chart.panes[1].stretch_factor = 2.0;
    assert!(chart.swap_panes(1, 2));
    assert_eq!(chart.pane_series_ids(1), vec![third]);
    assert_eq!(chart.pane_series_ids(2), vec![second, fourth]);
    assert_eq!(chart.panes[2].stretch_factor, 2.0);
    assert!(chart.pane_preserve_empty(1), "preserve flag rides along");
    assert!(!chart.swap_panes(1, 7), "stale index rejected");

    // movePane (pane-api.ts moveTo): the pane rides to its new index with its series.
    assert!(chart.move_pane(2, 0));
    assert_eq!(chart.pane_series_ids(0), vec![second, fourth]);
    assert_eq!(chart.pane_series_ids(1), vec![0]);
    assert_eq!(chart.pane_series_ids(2), vec![third]);
    assert!(chart.move_pane(0, 0), "same-index move is a no-op success");
    assert!(!chart.move_pane(0, 9), "stale target rejected");

    // removePane orphans the pane's series (reference paneForSource -> null): they keep their
    // data but render/scale nowhere; panes below shift one index up.
    assert!(chart.remove_pane(0));
    assert_eq!(chart.panes.len(), 2);
    assert_eq!(chart.series_entry(second).unwrap().pane_index, PANELESS);
    assert_eq!(chart.series_entry(fourth).unwrap().pane_index, PANELESS);
    assert_eq!(chart.pane_series_ids(0), vec![0]);
    assert_eq!(chart.pane_series_ids(1), vec![third]);
    // A pane-less series re-assigned to a live pane renders again (ids in z-order, not
    // assignment order — reference pane.ts orderedSources).
    chart.set_series_pane(second, 1, Some(1.0));
    assert_eq!(chart.pane_series_ids(1), vec![second, third]);
    assert!(!chart.remove_pane(9), "stale index rejected");
    chart.remove_pane(0);
    assert!(
        !chart.remove_pane(0),
        "the last remaining pane cannot be removed"
    );
    assert_eq!(chart.panes.len(), 1);
}

#[test]
fn pane_identity_survives_moves_and_never_retargets_after_removal() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    let original = chart.pane_stable_id(0).unwrap();
    let added_index = chart.add_pane(true).unwrap();
    let added = chart.pane_stable_id(added_index).unwrap();

    assert!(chart.move_pane(added_index, 0));
    assert_eq!(chart.pane_index_for_id(added), Some(0));
    assert_eq!(chart.pane_index_for_id(original), Some(1));

    assert!(chart.remove_pane(0));
    assert_eq!(chart.pane_index_for_id(added), None);
    let reused_index = chart.add_pane(true).unwrap();
    assert_eq!(reused_index, 1);
    assert_ne!(chart.pane_stable_id(reused_index), Some(added));
    assert_eq!(chart.pane_index_for_id(added), None);
}

#[test]
fn empty_preserved_last_pane_retires_into_a_fresh_default_pane() {
    let mut chart = ChartEngine::new_with_initial_domain(
        800.0,
        500.0,
        1.0,
        HorizontalDomain::Category {
            scale: CategoryScaleType::Band,
        },
    )
    .unwrap();
    let retired = chart.pane_stable_id(0).unwrap();
    chart
        .add_general_axis(GeneralAxisOptions::new(
            "retired-x",
            0,
            AxisDimension::X,
            GeneralScaleType::Band,
        ))
        .unwrap();

    assert!(chart.remove_pane(0));
    assert_eq!(chart.panes.len(), 1);
    assert_eq!(chart.pane_index_for_id(retired), None);
    assert_ne!(chart.pane_stable_id(0), Some(retired));
    assert_eq!(
        chart.pane_horizontal_domain(0),
        Some(HorizontalDomain::FinancialTime)
    );
    assert!(chart.general_axis("retired-x").is_none());
    assert_eq!(chart.general_horizontal_domains.len(), 0);
    assert!(!chart.pane_preserve_empty(0));
    assert!(!chart.remove_pane(0), "the replacement is not caller-owned");

    let first = chart.add_series(SeriesKind::Line);
    assert_eq!(
        first, 0,
        "the first post-retirement financial series is live"
    );
    chart
        .set_series_data(
            first,
            &[1.0, 2.0],
            &[10.0, 12.0],
            &[10.0, 12.0],
            &[10.0, 12.0],
            &[10.0, 12.0],
        )
        .unwrap();
    let second = chart.add_series(SeriesKind::Area);
    assert_eq!(second, 1);
    chart
        .set_series_data(
            second,
            &[1.0, 2.0],
            &[9.0, 11.0],
            &[9.0, 11.0],
            &[9.0, 11.0],
            &[9.0, 11.0],
        )
        .unwrap();
    assert_eq!(chart.pane_series_ids(0), vec![first, second]);
    chart.time_scale.set_width(800.0);
    chart.fit_content();
    assert!(!chart.build_frame().panes[0].main.is_empty());
}

#[test]
fn pane_domains_default_to_financial_time_and_follow_pane_identity() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    assert_eq!(
        chart.pane_horizontal_domain(0),
        Some(HorizontalDomain::FinancialTime)
    );
    assert_eq!(chart.memory_usage().general_domain_capacity_bytes, 0);

    let legacy = chart.add_pane(true).unwrap();
    assert_eq!(
        chart.pane_horizontal_domain(legacy),
        Some(HorizontalDomain::FinancialTime)
    );
    assert_eq!(chart.memory_usage().general_domain_capacity_bytes, 0);

    let category = chart
        .add_pane_with_domain(
            true,
            HorizontalDomain::Category {
                scale: CategoryScaleType::Band,
            },
        )
        .unwrap();
    let category_id = chart.pane_stable_id(category).unwrap();
    assert_eq!(
        chart.pane_horizontal_domain(category),
        Some(HorizontalDomain::Category {
            scale: CategoryScaleType::Band
        })
    );
    assert_eq!(chart.general_horizontal_domains.len(), 1);
    assert!(chart.memory_usage().general_domain_capacity_bytes > 0);

    assert!(chart.move_pane(category, 0));
    assert_eq!(chart.pane_index_for_id(category_id), Some(0));
    assert_eq!(
        chart.pane_horizontal_domain(0),
        Some(HorizontalDomain::Category {
            scale: CategoryScaleType::Band
        })
    );
    assert!(chart.swap_panes(0, 1));
    assert_eq!(chart.pane_index_for_id(category_id), Some(1));
    assert_eq!(
        chart.pane_horizontal_domain(1),
        Some(HorizontalDomain::Category {
            scale: CategoryScaleType::Band
        })
    );

    assert!(chart.remove_pane(1));
    assert_eq!(chart.pane_index_for_id(category_id), None);
    assert_eq!(chart.general_horizontal_domains.len(), 0);
    assert_eq!(chart.pane_horizontal_domain(99), None);
}

#[test]
fn initial_general_domain_has_one_preserved_pane_and_no_financial_series() {
    let chart = ChartEngine::new_with_initial_domain(
        800.0,
        500.0,
        1.0,
        HorizontalDomain::Category {
            scale: CategoryScaleType::Point,
        },
    )
    .unwrap();

    assert_eq!(chart.panes.len(), 1);
    assert!(chart.panes[0].preserve_empty);
    assert_eq!(
        chart.pane_horizontal_domain(0),
        Some(HorizontalDomain::Category {
            scale: CategoryScaleType::Point
        })
    );
    assert!(chart.series_entries().is_empty());
    assert!(chart.series_order.is_empty());
    assert_eq!(chart.data_layer().series_count(), 0);
    assert_eq!(chart.general_horizontal_domains.len(), 1);
}

#[test]
fn occupied_general_first_only_pane_rejects_removal_without_staling_or_changing_frame() {
    let mut chart = ChartEngine::new_with_initial_domain(
        800.0,
        500.0,
        1.0,
        HorizontalDomain::Category {
            scale: CategoryScaleType::Band,
        },
    )
    .unwrap();
    chart
        .add_general_axis(GeneralAxisOptions::new(
            "category-x",
            0,
            AxisDimension::X,
            GeneralScaleType::Band,
        ))
        .unwrap();
    chart
        .add_general_axis(GeneralAxisOptions::new(
            "value-y",
            0,
            AxisDimension::Y,
            GeneralScaleType::Linear,
        ))
        .unwrap();
    let data = chart
        .create_general_xy_dataset(GeneralXyInput::Category {
            ids: Some(vec![GeneralRowId::Text("jan".into())]),
            categories: vec!["Jan".into()],
            category_indices: vec![0],
            y: vec![12.0],
            y_valid: None,
        })
        .unwrap();
    let series = chart
        .add_general_series(GeneralSeriesOptions::column(
            0,
            data,
            "category-x",
            "value-y",
        ))
        .unwrap();
    let pane = chart.pane_stable_id(0).unwrap();
    let before = chart.export_state_json().unwrap();
    let frame_before = chart.build_frame();

    assert!(!chart.remove_pane(0));
    assert_eq!(chart.pane_index_for_id(pane), Some(0));
    assert!(chart.general_series(series).is_some());
    assert_eq!(chart.export_state_json().unwrap(), before);
    assert_eq!(chart.build_frame(), frame_before);
}

#[test]
fn general_data_is_lazy_atomic_and_releases_capacity_when_empty() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    assert_eq!(chart.general_dataset_count(), 0);
    assert_eq!(chart.memory_usage().general_data_capacity_bytes, 0);

    let err = chart
        .create_general_xy_dataset(GeneralXyInput::Numeric {
            ids: None,
            x: vec![f64::NAN],
            y: vec![1.0],
            y_valid: None,
        })
        .unwrap_err();
    assert_eq!(err.code(), ErrorCode::InvalidData);
    assert_eq!(chart.general_dataset_count(), 0);
    assert_eq!(chart.memory_usage().general_data_capacity_bytes, 0);

    let id = chart
        .create_general_xy_dataset(GeneralXyInput::Category {
            ids: None,
            categories: vec!["Jan".into(), "Feb".into()],
            category_indices: vec![0, 1],
            y: vec![42.0, 57.0],
            y_valid: None,
        })
        .unwrap();
    assert_eq!(chart.general_dataset_count(), 1);
    assert!(chart.memory_usage().general_data_capacity_bytes > 0);
    assert_eq!(
        chart.general_dataset(id).unwrap().categories().unwrap(),
        &["Jan", "Feb"]
    );

    assert!(chart.remove_general_dataset(id));
    assert_eq!(chart.general_dataset_count(), 0);
    assert_eq!(chart.memory_usage().general_data_capacity_bytes, 0);
    assert!(chart.general_dataset(id).is_none());
}

#[test]
fn every_general_domain_variant_is_explicit_and_financial_series_cannot_enter() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    let main_series = chart.series_entries()[0].id;
    let domains = [
        HorizontalDomain::Continuous {
            scale: ContinuousScaleType::Linear,
        },
        HorizontalDomain::Continuous {
            scale: ContinuousScaleType::Logarithmic,
        },
        HorizontalDomain::Continuous {
            scale: ContinuousScaleType::SymmetricLog,
        },
        HorizontalDomain::Temporal,
        HorizontalDomain::Category {
            scale: CategoryScaleType::Band,
        },
        HorizontalDomain::Category {
            scale: CategoryScaleType::Point,
        },
        HorizontalDomain::Polar,
        HorizontalDomain::Layout,
    ];

    for domain in domains {
        let pane = chart.add_pane_with_domain(true, domain).unwrap();
        assert_eq!(chart.pane_horizontal_domain(pane), Some(domain));
        assert!(!chart.try_set_series_pane(main_series, pane, Some(1.0)));
        assert_eq!(chart.series_entry(main_series).unwrap().pane_index, 0);
        assert!(chart.pane_series_ids(pane).is_empty());
        assert_eq!(
            chart.add_drawing(
                DrawingKind::Text,
                pane,
                vec![DrawingPoint {
                    logical: 1.0,
                    price: 2.0,
                }],
                None,
            ),
            None
        );
    }
}

#[test]
fn a_full_chart_of_general_panes_refuses_another_atomically_and_removal_releases_a_slot() {
    // The 64-pane limit and the general-domain registry limit are equal, so the pane limit
    // refuses first here. The registry limit itself is covered in `domains.rs`.
    let mut chart =
        ChartEngine::new_with_initial_domain(800.0, 500.0, 1.0, HorizontalDomain::Temporal)
            .unwrap();
    for _ in 1..MAX_GENERAL_HORIZONTAL_DOMAINS {
        chart
            .add_pane_with_domain(true, HorizontalDomain::Temporal)
            .unwrap();
    }
    let pane_count = chart.panes.len();
    let next_pane_id = chart.next_pane_id;
    let next_persistent_pane_id = chart.next_persistent_pane_id;
    let error = chart
        .add_pane_with_domain(true, HorizontalDomain::Polar)
        .unwrap_err();
    assert_eq!(error.code(), ErrorCode::ResourceLimit);
    assert_eq!(chart.panes.len(), pane_count);
    assert_eq!(chart.next_pane_id, next_pane_id);
    assert_eq!(chart.next_persistent_pane_id, next_persistent_pane_id);

    assert!(chart.remove_pane(1));
    let replacement = chart
        .add_pane_with_domain(true, HorizontalDomain::Polar)
        .unwrap();
    assert_eq!(
        chart.pane_horizontal_domain(replacement),
        Some(HorizontalDomain::Polar)
    );
}

#[test]
fn persistence_upgrades_general_panes_to_v2_without_reinterpreting_them() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    chart
        .add_pane_with_domain(true, HorizontalDomain::Temporal)
        .unwrap();
    chart
        .add_pane_with_domain(true, HorizontalDomain::Layout)
        .unwrap();
    let document = chart.export_state_json().unwrap();
    let value: serde_json::Value = serde_json::from_str(&document).unwrap();
    assert_eq!(value["schema_version"], 2);
    assert_eq!(value["panes"][0]["horizontal_domain"], "FinancialTime");
    assert_eq!(value["panes"][1]["horizontal_domain"], "Temporal");
    assert_eq!(value["panes"][2]["horizontal_domain"], "Layout");
}

#[test]
fn general_axes_are_validated_owned_and_follow_their_pane() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    assert_eq!(chart.memory_usage().general_axis_bytes, 0);
    let financial_error = chart
        .add_general_axis(GeneralAxisOptions::new(
            "financial-y",
            0,
            AxisDimension::Y,
            GeneralScaleType::Linear,
        ))
        .unwrap_err();
    assert_eq!(financial_error.code(), ErrorCode::InvalidOptions);
    assert_eq!(chart.memory_usage().general_axis_bytes, 0);

    let pane = chart
        .add_pane_with_domain(
            true,
            HorizontalDomain::Category {
                scale: CategoryScaleType::Band,
            },
        )
        .unwrap();
    let mut x =
        GeneralAxisOptions::new("category-x", pane, AxisDimension::X, GeneralScaleType::Band);
    x.domain = GeneralAxisDomain::Category(vec!["Jan".into(), "Feb".into()]);
    x.title = Some("Month".into());
    chart.add_general_axis(x).unwrap();
    chart
        .add_general_axis(GeneralAxisOptions::new(
            "value-y",
            pane,
            AxisDimension::Y,
            GeneralScaleType::Linear,
        ))
        .unwrap();

    let x_handle = chart.general_axis("category-x").unwrap().handle();
    let x_axis = chart.general_axis("category-x").unwrap();
    assert_eq!(x_axis.position(), Some(AxisPosition::Bottom));
    assert_eq!(x_axis.title(), Some("Month"));
    assert_eq!(chart.general_axis_pane_index("category-x"), Some(pane));
    assert_eq!(chart.general_axes(Some(pane)).len(), 2);
    assert_eq!(chart.general_axes(None).len(), 2);
    assert!(chart.memory_usage().general_axis_bytes > 0);

    assert!(chart.move_pane(pane, 0));
    assert_eq!(chart.general_axis_pane_index("category-x"), Some(0));
    assert_eq!(chart.general_axes(Some(0)).len(), 2);

    assert!(chart.remove_general_axis("category-x"));
    assert!(chart.general_axis("category-x").is_none());
    let mut replacement =
        GeneralAxisOptions::new("category-x", 0, AxisDimension::X, GeneralScaleType::Band);
    replacement.domain = GeneralAxisDomain::Category(vec!["Mar".into()]);
    chart.add_general_axis(replacement).unwrap();
    assert_ne!(chart.general_axis("category-x").unwrap().handle(), x_handle);
}

#[test]
fn general_axis_failures_are_atomic_and_pane_removal_releases_axes() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    let pane = chart
        .add_pane_with_domain(true, HorizontalDomain::Temporal)
        .unwrap();
    chart
        .add_general_axis(GeneralAxisOptions::new(
            "time-x",
            pane,
            AxisDimension::X,
            GeneralScaleType::Temporal,
        ))
        .unwrap();

    let mut duplicate =
        GeneralAxisOptions::new("time-x", pane, AxisDimension::Y, GeneralScaleType::Linear);
    duplicate.domain = GeneralAxisDomain::Numeric([10.0, 0.0]);
    assert_eq!(
        chart.add_general_axis(duplicate).unwrap_err().code(),
        ErrorCode::InvalidOptions
    );
    assert_eq!(chart.general_axes(None).len(), 1);

    let mismatch =
        GeneralAxisOptions::new("bad-x", pane, AxisDimension::X, GeneralScaleType::Linear);
    assert_eq!(
        chart.add_general_axis(mismatch).unwrap_err().code(),
        ErrorCode::InvalidOptions
    );
    assert_eq!(chart.general_axes(None).len(), 1);

    let handle = chart.general_axis("time-x").unwrap().handle();
    let mut update =
        GeneralAxisOptions::new("time-x", pane, AxisDimension::X, GeneralScaleType::Temporal);
    update.title = Some("Updated time".into());
    update.reverse = true;
    chart.update_general_axis_options(update).unwrap();
    let updated = chart.general_axis("time-x").unwrap();
    assert_eq!(updated.handle(), handle);
    assert_eq!(updated.title(), Some("Updated time"));
    assert!(updated.reverse());

    let mut rejected =
        GeneralAxisOptions::new("time-x", pane, AxisDimension::X, GeneralScaleType::Temporal);
    rejected.tick_count = Some(0);
    assert_eq!(
        chart
            .update_general_axis_options(rejected)
            .unwrap_err()
            .code(),
        ErrorCode::InvalidOptions
    );
    let unchanged = chart.general_axis("time-x").unwrap();
    assert_eq!(unchanged.handle(), handle);
    assert_eq!(unchanged.title(), Some("Updated time"));
    assert!(unchanged.reverse());

    assert!(chart.remove_pane(pane));
    assert_eq!(chart.general_axes.len(), 0);
    assert!(chart.general_axis("time-x").is_none());
}

#[test]
fn general_axis_count_is_bounded_without_mutating_on_overflow() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    let pane = chart
        .add_pane_with_domain(
            true,
            HorizontalDomain::Continuous {
                scale: ContinuousScaleType::Linear,
            },
        )
        .unwrap();
    for index in 0..MAX_GENERAL_AXES {
        chart
            .add_general_axis(GeneralAxisOptions::new(
                format!("y-{index}"),
                pane,
                AxisDimension::Y,
                GeneralScaleType::Linear,
            ))
            .unwrap();
    }
    let error = chart
        .add_general_axis(GeneralAxisOptions::new(
            "overflow",
            pane,
            AxisDimension::Y,
            GeneralScaleType::Linear,
        ))
        .unwrap_err();
    assert_eq!(error.code(), ErrorCode::ResourceLimit);
    assert_eq!(chart.general_axes(None).len(), MAX_GENERAL_AXES);
}

#[test]
fn pane_identity_exhaustion_is_recoverable_and_does_not_mutate_topology() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    chart.next_pane_id = u32::MAX;
    let before = chart.panes.len();
    assert_eq!(chart.add_pane(true), None);
    assert_eq!(chart.panes.len(), before);
}

#[test]
fn named_price_scales_enforce_identity_order_limits_and_removal_contracts() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    install_bars(&mut chart, 5);

    let inner = chart
        .add_price_scale(0, "inner", PriceScaleSide::Right, Some(0), true)
        .unwrap();
    let outer = chart
        .add_price_scale(0, "Outer", PriceScaleSide::Right, None, true)
        .unwrap();
    let left = chart
        .add_price_scale(0, "left-comparison", PriceScaleSide::Left, Some(0), true)
        .unwrap();
    let scales = chart.price_scales(0).unwrap();
    let info = |id: &str| scales.iter().find(|info| info.id == id).unwrap();
    assert_eq!(
        (info("inner").side, info("inner").order),
        (Some(PriceScaleSide::Right), Some(0))
    );
    assert_eq!(
        (info("right").side, info("right").order),
        (Some(PriceScaleSide::Right), Some(1))
    );
    assert_eq!(
        (info("Outer").side, info("Outer").order),
        (Some(PriceScaleSide::Right), Some(2))
    );
    assert_eq!(
        (info("left-comparison").side, info("left-comparison").order),
        (Some(PriceScaleSide::Left), Some(0))
    );
    assert_eq!(
        (info("left").side, info("left").order),
        (Some(PriceScaleSide::Left), Some(1))
    );
    assert_ne!(inner, outer);
    assert_ne!(outer, left);

    assert!(chart.move_price_scale(0, outer, PriceScaleSide::Left, 0));
    assert!(chart.move_price_scale(0, outer, PriceScaleSide::Left, 0));
    let scales = chart.price_scales(0).unwrap();
    let left_ids: Vec<_> = scales
        .iter()
        .filter(|info| info.side == Some(PriceScaleSide::Left))
        .map(|info| (info.id.as_str(), info.order.unwrap()))
        .collect();
    assert_eq!(
        left_ids,
        vec![("Outer", 0), ("left-comparison", 1), ("left", 2)]
    );

    for invalid in ["", "left", "right", "inner"] {
        let before = chart.price_scales(0).unwrap().len();
        let error = chart
            .add_price_scale(0, invalid, PriceScaleSide::Right, None, true)
            .unwrap_err();
        assert_eq!(error.code(), ErrorCode::InvalidOptions);
        assert_eq!(chart.price_scales(0).unwrap().len(), before);
    }
    let overlong = "é".repeat(65);
    assert_eq!(
        chart
            .add_price_scale(0, &overlong, PriceScaleSide::Right, None, true)
            .unwrap_err()
            .code(),
        ErrorCode::InvalidOptions
    );
    assert_eq!(
        chart
            .add_price_scale(99, "missing-pane", PriceScaleSide::Right, None, true)
            .unwrap_err()
            .code(),
        ErrorCode::InvalidHandle
    );

    chart.set_series_price_scale(0, inner);
    assert_eq!(
        chart.remove_price_scale(0, inner).unwrap_err().code(),
        ErrorCode::UnsupportedOperation
    );
    assert_eq!(
        chart
            .remove_price_scale(0, PriceScaleTarget::Right)
            .unwrap_err()
            .code(),
        ErrorCode::UnsupportedOperation
    );
    chart.set_series_price_scale(0, PriceScaleTarget::Right);
    chart.remove_price_scale(0, inner).unwrap();
    assert!(chart.price_scale_target_for_id(0, "inner").is_none());
    assert!(chart.price_scale_for(0, inner).is_none());
    let replacement = chart
        .add_price_scale(0, "inner", PriceScaleSide::Right, None, false)
        .unwrap();
    assert_ne!(
        replacement, inner,
        "removed scale identities are never reused"
    );
    assert!(!chart.price_scale_visible_for(0, replacement));

    let mut capped = ChartEngine::new(800.0, 500.0, 1.0);
    for index in 0..MAX_NAMED_PRICE_SCALES_PER_PANE {
        capped
            .add_price_scale(
                0,
                &format!("scale-{index}"),
                PriceScaleSide::Right,
                None,
                true,
            )
            .unwrap();
    }
    assert_eq!(
        capped
            .add_price_scale(0, "overflow", PriceScaleSide::Right, None, true)
            .unwrap_err()
            .code(),
        ErrorCode::ResourceLimit
    );
}

#[test]
fn empty_named_scales_survive_automatic_pane_cleanup() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    install_bars(&mut chart, 5);
    let named = chart
        .add_price_scale(0, "host-owned", PriceScaleSide::Right, None, true)
        .unwrap();
    let destination = chart.add_pane(true).unwrap();

    assert!(chart.try_set_series_pane(0, destination, Some(1.0)));
    assert_eq!(chart.panes.len(), 2);
    assert_eq!(
        chart.price_scale_target_for_id(0, "host-owned"),
        Some(named)
    );
    assert!(
        chart
            .price_scales(0)
            .unwrap()
            .iter()
            .any(|info| { info.id == "host-owned" && info.series_ids.is_empty() })
    );
}

#[test]
fn named_scale_series_rebinding_and_pane_moves_are_atomic() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    install_bars(&mut chart, 5);
    let comparison = chart.add_series(SeriesKind::Area);
    chart
        .set_series_data(
            comparison,
            &[1.0, 2.0, 3.0],
            &[1_000.0, 1_010.0, 1_020.0],
            &[1_000.0, 1_010.0, 1_020.0],
            &[1_000.0, 1_010.0, 1_020.0],
            &[1_000.0, 1_010.0, 1_020.0],
        )
        .unwrap();
    let source = chart
        .add_price_scale(0, "comparison", PriceScaleSide::Right, Some(0), true)
        .unwrap();
    chart.set_series_price_scale(comparison, source);
    let before = chart.series_data(comparison);

    let destination_pane = chart.add_pane(true).unwrap();
    assert!(!chart.try_set_series_pane(comparison, destination_pane, Some(1.0)));
    assert_eq!(chart.series_price_scale(comparison), Some((0, source)));
    assert!(!chart.try_set_series_pane_and_scale(comparison, 0, Some(1.0), "missing"));
    assert_eq!(chart.series_price_scale(comparison), Some((0, source)));
    assert_eq!(chart.series_data(comparison), before);
    assert_eq!(chart.series_kind(comparison), Some(SeriesKind::Area));

    let destination = chart
        .add_price_scale(
            destination_pane,
            "comparison",
            PriceScaleSide::Left,
            Some(0),
            true,
        )
        .unwrap();
    assert!(chart.try_set_series_pane(comparison, destination_pane, Some(2.0)));
    assert_eq!(
        chart.series_price_scale(comparison),
        Some((destination_pane, destination))
    );
    assert_eq!(chart.series_data(comparison), before);
    assert_eq!(chart.series_kind(comparison), Some(SeriesKind::Area));

    assert!(chart.try_set_series_pane_and_scale(comparison, 0, Some(1.0), "right"));
    assert_eq!(
        chart.series_price_scale(comparison),
        Some((0, PriceScaleTarget::Right))
    );
}

#[test]
fn named_scales_autoscale_independently_and_shared_percentage_series_use_own_bases() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    chart
        .set_series_data(
            0,
            &[1.0, 2.0],
            &[100.0, 110.0],
            &[100.0, 110.0],
            &[100.0, 110.0],
            &[100.0, 110.0],
        )
        .unwrap();
    let first = chart.add_series(SeriesKind::Line);
    let second = chart.add_series(SeriesKind::Line);
    chart
        .set_series_data(
            first,
            &[1.0, 2.0],
            &[1_000.0, 1_100.0],
            &[1_000.0, 1_100.0],
            &[1_000.0, 1_100.0],
            &[1_000.0, 1_100.0],
        )
        .unwrap();
    chart
        .set_series_data(
            second,
            &[1.0, 2.0],
            &[2_000.0, 2_200.0],
            &[2_000.0, 2_200.0],
            &[2_000.0, 2_200.0],
            &[2_000.0, 2_200.0],
        )
        .unwrap();
    let comparison = chart
        .add_price_scale(0, "percentage", PriceScaleSide::Right, Some(0), true)
        .unwrap();
    chart.set_series_price_scale(first, comparison);
    chart.set_series_price_scale(second, comparison);
    chart.set_price_scale_mode_for(0, comparison, PriceScaleMode::Percentage);
    chart.time_scale.set_width(800.0);
    chart.fit_content();
    chart.build_frame();

    let right_range = chart
        .price_scale_visible_range_for(0, PriceScaleTarget::Right)
        .unwrap();
    let comparison_range = chart.price_scale_visible_range_for(0, comparison).unwrap();
    assert!(right_range.1 < 200.0);
    assert!(comparison_range.0 <= 0.0 && comparison_range.1 >= 10.0);
    let first_y = chart.series_price_to_coordinate(first, 1_100.0).unwrap();
    let second_y = chart.series_price_to_coordinate(second, 2_200.0).unwrap();
    assert!((first_y - second_y).abs() < 1e-9);

    chart.set_price_scale_visible_range_for(0, comparison, -5.0, 25.0);
    let right_before = chart
        .price_scale_visible_range_for(0, PriceScaleTarget::Right)
        .unwrap();
    chart.price_axis_start_scroll(0, comparison, 100.0);
    chart.price_axis_scroll_to(0, comparison, 120.0);
    chart.price_axis_end_scroll(0, comparison);
    assert_ne!(
        chart.price_scale_visible_range_for(0, comparison),
        Some((-5.0, 25.0))
    );
    assert_eq!(
        chart.price_scale_visible_range_for(0, PriceScaleTarget::Right),
        Some(right_before)
    );
}

#[test]
fn ordinary_public_handle_misuse_is_recoverable_not_a_panic() {
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
        assert!(PaneId::try_from(0).is_err());
        assert!(!chart.remove_series(u32::MAX));
        assert!(!chart.remove_drawing(u32::MAX));
        assert!(!chart.remove_pane(usize::MAX));
        assert!(!chart.move_pane(usize::MAX, 0));
        assert!(!chart.swap_panes(0, usize::MAX));
        assert!(chart.series_data(u32::MAX).is_empty());
        assert!(chart.series_options_json(u32::MAX).is_none());
        assert!(chart.drawing_options_json(u32::MAX).is_none());
    }));
    assert!(outcome.is_ok());
}

#[test]
fn invalid_series_cannot_create_panes() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    chart.set_series_pane(u32::MAX, 10_000, Some(1.0));
    assert_eq!(chart.panes.len(), 1);
}

#[test]
fn preserve_empty_pruning_on_series_removal_and_move_out() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    install_bars(&mut chart, 5);
    let second = chart.add_series(SeriesKind::Line);
    chart.set_series_pane(second, 1, Some(1.0));
    assert_eq!(chart.panes.len(), 2);

    // Moving the series back collapses the emptied, non-preserved pane (reference
    // chart-model.ts `_cleanupIfPaneIsEmpty` on moveSeriesToPane).
    chart.set_series_pane(second, 0, Some(1.0));
    assert_eq!(chart.panes.len(), 1, "empty non-preserved pane collapses");

    // A preserved pane survives both the move-out and a series removal.
    chart.set_series_pane(second, 1, Some(1.0));
    chart.pane_set_preserve_empty(1, true);
    chart.set_series_pane(second, 0, Some(1.0));
    assert_eq!(chart.panes.len(), 2, "preserved empty pane stays");
    chart.set_series_pane(second, 1, Some(1.0));
    chart.pane_set_preserve_empty(1, false);
    assert!(chart.remove_series(second));
    assert_eq!(
        chart.panes.len(),
        1,
        "removal prunes the unpreserved empty pane"
    );
}

#[test]
fn price_scale_apply_options_json_round_trip_and_chart_group_routing() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    install_bars(&mut chart, 5);

    // Per-scale JSON patch (snake_case): the five cosmetics plus the scale-math keys.
    assert!(chart.price_scale_apply_options_json(
        0,
        PriceScaleTarget::Right,
        r##"{"mode":1,"auto_scale":false,"invert_scale":true,"scale_margins":{"top":0.3,"bottom":0.2},"align_labels":false,"ticks_visible":true,"entire_text_only":true,"minimum_width":80,"text_color":"#ff0000"}"##,
    ));
    let options: serde_json::Value = serde_json::from_str(
        &chart
            .price_scale_options_json(0, PriceScaleTarget::Right)
            .unwrap(),
    )
    .unwrap();
    assert_eq!(options["mode"], 1);
    assert_eq!(options["auto_scale"], false);
    assert_eq!(options["invert_scale"], true);
    assert_eq!(options["scale_margins"]["top"], 0.3);
    assert_eq!(options["scale_margins"]["bottom"], 0.2);
    assert_eq!(options["align_labels"], false);
    assert_eq!(options["ticks_visible"], true);
    assert_eq!(options["entire_text_only"], true);
    assert_eq!(options["minimum_width"], 80.0);
    assert_eq!(options["text_color"], "#ff0000");

    // reference defaults on an untouched scale; a stale pane answers None/false.
    let defaults: serde_json::Value = serde_json::from_str(
        &chart
            .price_scale_options_json(0, PriceScaleTarget::Left)
            .unwrap(),
    )
    .unwrap();
    assert_eq!(defaults["align_labels"], true);
    assert_eq!(defaults["ticks_visible"], false);
    assert_eq!(defaults["entire_text_only"], false);
    assert_eq!(defaults["minimum_width"], 0.0);
    assert_eq!(defaults["text_color"], serde_json::Value::Null);
    assert!(
        chart
            .price_scale_options_json(9, PriceScaleTarget::Right)
            .is_none()
    );
    assert!(!chart.price_scale_apply_options_json(
        9,
        PriceScaleTarget::Right,
        r#"{"ticks_visible":true}"#
    ));
    assert!(!chart.price_scale_apply_options_json(0, PriceScaleTarget::Right, "{ nope"));

    // `text_color: null` / `""` clears back to following `layout.textColor`.
    assert!(chart.price_scale_apply_options_json(
        0,
        PriceScaleTarget::Right,
        r#"{"text_color":null}"#
    ));
    let cleared: serde_json::Value = serde_json::from_str(
        &chart
            .price_scale_options_json(0, PriceScaleTarget::Right)
            .unwrap(),
    )
    .unwrap();
    assert_eq!(cleared["text_color"], serde_json::Value::Null);

    // Chart-group routing (reference pane.ts applyScaleOptions): a `rightPriceScale` patch
    // applies the five camelCase keys to every pane's right scale, present keys only.
    let extra = chart.add_series(SeriesKind::Line);
    chart.set_series_pane(extra, 1, Some(1.0));
    chart
        .apply_options(
            r##"{"rightPriceScale":{"ticksVisible":true,"minimumWidth":64,"textColor":"#00ff00"},"leftPriceScale":{"alignLabels":false}}"##,
        )
        .unwrap();
    for pane in &chart.panes {
        assert!(pane.price_scale.options().ticks_visible);
        assert_eq!(pane.price_scale.options().minimum_width, 64.0);
        assert_eq!(
            pane.price_scale.options().text_color.as_deref(),
            Some("#00ff00")
        );
        assert!(!pane.left_scale.options().align_labels);
    }
    // A pane added afterwards inherits the merged chart-level cosmetics (reference Pane
    // constructor `_createPriceScale` from the chart options).
    let pane_index = chart.add_pane(false).unwrap();
    assert!(chart.panes[pane_index].price_scale.options().ticks_visible);
    assert!(!chart.panes[pane_index].left_scale.options().align_labels);
}

#[test]
fn time_axis_options_height_floor_visibility_collapse_and_char_length() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    install_bars(&mut chart, 200);

    // reference chart-widget.ts `Math.max(optimalHeight(), minimumHeight)`: the auto 28px
    // strip (axis 12 + 8 + 8, even-snapped) is floored at `minimumHeight`; `visible:false`
    // collapses it to zero.
    assert_eq!(chart.time_axis_height(), 28.0);
    chart.set_time_axis_minimum_height(40.0);
    assert_eq!(chart.time_axis_height(), 40.0);
    chart.set_time_axis_minimum_height(10.0);
    assert_eq!(
        chart.time_axis_height(),
        28.0,
        "floor never shrinks the auto height"
    );
    chart.set_time_axis_visible(false);
    assert_eq!(
        chart.time_axis_height(),
        0.0,
        "hidden strip reserves nothing"
    );
    chart.set_time_axis_visible(true);
    assert_eq!(chart.time_axis_height(), 28.0);
    // Invalid heights are ignored (NaN / negative keep the current value).
    chart.set_time_axis_minimum_height(f64::NAN);
    chart.set_time_axis_minimum_height(-5.0);
    assert_eq!(chart.time_axis_height(), 28.0);

    // `timeVisible` stays label semantics only: it never reserves the strip.
    chart.set_time_visible(false);
    assert_eq!(chart.time_axis_height(), 28.0);
    chart.set_time_visible(true);

    // tickMarkMaxCharacterLength widens/narrows the mark spacing; 0 restores the
    // default 8 (reference time-scale.ts `|| defaultTickMarkMaxCharacterLength`).
    let marks = |chart: &mut ChartEngine| {
        let width = (chart.axis_font_size() + 4.0) * 5.0 / 8.0
            * f64::from(chart.tick_mark_max_character_length);
        chart.time_marks(width).len()
    };
    let default_count = marks(&mut chart);
    chart.set_tick_mark_max_character_length(2);
    let narrow_count = marks(&mut chart);
    assert!(
        narrow_count > default_count,
        "shorter cap packs marks denser ({narrow_count} vs {default_count})"
    );
    chart.set_tick_mark_max_character_length(16);
    assert!(
        marks(&mut chart) < default_count,
        "wider cap thins marks out"
    );
    chart.set_tick_mark_max_character_length(0);
    assert_eq!(chart.tick_mark_max_character_length, 8);
    assert_eq!(marks(&mut chart), default_count);

    // All four route through the chart-options `timeScale` group and round-trip.
    chart
        .apply_options(
            r#"{"timeScale":{"visible":false,"ticksVisible":true,"minimumHeight":32,"tickMarkMaxCharacterLength":5}}"#,
        )
        .unwrap();
    assert!(!chart.time_axis_visible);
    assert!(chart.time_ticks_visible);
    assert_eq!(chart.time_axis_minimum_height, 32.0);
    assert_eq!(chart.tick_mark_max_character_length, 5);
    let options: serde_json::Value =
        serde_json::from_str(&chart.time_scale_options_json()).unwrap();
    assert_eq!(options["visible"], false);
    assert_eq!(options["ticks_visible"], true);
    assert_eq!(options["minimum_height"], 32.0);
    assert_eq!(options["tick_mark_max_character_length"], 5);
    assert_eq!(chart.time_axis_height(), 0.0, "hidden wins over the floor");

    // Tick stubs reach the axis frame only while the strip is visible and ticks on.
    chart.layout_panes(chart.css_height - chart.time_axis_height());
    chart.time_scale.set_width(800.0);
    let frame = chart.build_axis_frame(
        80.0,
        |text, _bold| text.len() as f64 * 6.0,
        |text, _bold| text.len() as f64 * 5.0,
    );
    assert!(
        frame.time_ticks.is_empty(),
        "hidden strip paints no tick stubs"
    );
    chart.set_time_axis_visible(true);
    let frame = chart.build_axis_frame(
        80.0,
        |text, _bold| text.len() as f64 * 6.0,
        |text, _bold| text.len() as f64 * 5.0,
    );
    assert!(!frame.time_ticks.is_empty(), "ticksVisible paints stubs");
}

#[test]
fn background_vertical_gradient_emits_a_per_pane_prim_solid_emits_none() {
    use charts_render::draw_list::Prim;
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    install_bars(&mut chart, 5);
    chart.time_scale.set_width(800.0);
    chart.fit_content();

    // Solid background (the default): no Background prim — the backends' clear color
    // covers it.
    let frame = chart.build_frame();
    assert!(
        !frame.panes[0]
            .under
            .iter()
            .any(|p| matches!(p, Prim::Background { .. }))
    );

    // reference VerticalGradient: one prim per pane spanning that pane's full bitmap rect,
    // first in the under layer (behind the grid).
    chart
        .apply_options(
            r##"{"layout":{"background":{"type":"vertical_gradient","topColor":"#ff0000","bottomColor":"#0000ff"}}}"##,
        )
        .unwrap();
    let extra = chart.add_series(SeriesKind::Line);
    chart.set_series_pane(extra, 1, Some(1.0));
    let frame = chart.build_frame();
    assert_eq!(frame.panes.len(), 2);
    for pane in &frame.panes {
        let Some(Prim::Background { rect, gradient }) = pane.under.first() else {
            panic!("gradient background must lead the under layer");
        };
        assert_eq!(gradient.top, Color::rgb(0xff, 0x00, 0x00));
        assert_eq!(gradient.bottom, Color::rgb(0x00, 0x00, 0xff));
        assert_eq!(
            *rect,
            [
                pane.scissor[0] as f32,
                pane.scissor[1] as f32,
                pane.scissor[2] as f32,
                pane.scissor[3] as f32,
            ]
        );
    }

    // Back to solid: the prim disappears again.
    chart
        .apply_options(r##"{"layout":{"background":{"type":"solid","color":"#ffffff"}}}"##)
        .unwrap();
    let frame = chart.build_frame();
    assert!(!frame.panes.iter().any(|pane| {
        pane.under
            .iter()
            .any(|p| matches!(p, Prim::Background { .. }))
    }));
}

#[test]
fn separator_hover_mirrors_into_the_axis_frame() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    install_bars(&mut chart, 5);
    let extra = chart.add_series(SeriesKind::Line);
    chart.set_series_pane(extra, 1, Some(1.0));
    chart.layout_panes(472.0);
    chart.time_scale.set_width(800.0);

    // No hover by default; the hovered separator indexes into the frame's separators.
    let frame = chart.build_axis_frame(
        80.0,
        |text, _bold| text.len() as f64 * 6.0,
        |text, _bold| text.len() as f64 * 5.0,
    );
    assert_eq!(frame.separator_hover, None);
    assert_eq!(frame.separators.len(), 1);
    chart.set_separator_hover(Some(0));
    let frame = chart.build_axis_frame(
        80.0,
        |text, _bold| text.len() as f64 * 6.0,
        |text, _bold| text.len() as f64 * 5.0,
    );
    assert_eq!(frame.separator_hover, Some(0));
    chart.set_separator_hover(None);
    let frame = chart.build_axis_frame(
        80.0,
        |text, _bold| text.len() as f64 * 6.0,
        |text, _bold| text.len() as f64 * 5.0,
    );
    assert_eq!(frame.separator_hover, None);
}

// --- retention (`max_points`) ------------------------------------------------------------------

/// A series' current row count, straight from the data layer.
fn row_count(chart: &ChartEngine, id: SeriesId) -> usize {
    chart
        .data
        .series_data(id)
        .map_or(0, |(times, _)| times.len())
}

#[test]
fn series_are_unbounded_by_default() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    install_bars(&mut chart, 10);
    assert_eq!(chart.series_max_points(0), None);
    for i in 11..=2_000 {
        chart.update_series_bar(0, i as f64, [1.0, 1.0, 1.0, 1.0]);
    }
    assert_eq!(row_count(&chart, 0), 2_000, "no cap = no eviction");
}

#[test]
fn supertrend_directions_stay_aligned_after_source_eviction() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    let times = (1..=200).map(f64::from).collect::<Vec<_>>();
    let values = (0..200)
        .map(|row| 100.0 + f64::from((row % 17) * (row % 5)))
        .collect::<Vec<_>>();
    chart
        .set_series_data(0, &times, &values, &values, &values, &values)
        .unwrap();
    add_test_indicator(
        &mut chart,
        &IndicatorKind::Supertrend {
            period: 3,
            multiplier: 1.0,
        },
        None,
    );

    assert!(chart.set_series_max_points(0, Some(64)));
    assert_indicator_binding_matches_full(&chart, 0);
    for row in 201..=260 {
        let value = 100.0 + f64::from((row % 13) * 3);
        assert!(chart.update_series_bar(0, f64::from(row), [value; 4]));
        assert_indicator_binding_matches_full(&chart, 0);
    }
}

#[test]
fn max_points_is_a_hard_ceiling_and_evicts_oldest_first() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    install_bars(&mut chart, 500);
    // Applying a cap trims the existing rows immediately.
    assert!(chart.set_series_max_points(0, Some(128)));
    assert_eq!(chart.series_max_points(0), Some(128));
    let after_apply = row_count(&chart, 0);
    assert!(
        after_apply <= 128,
        "over the ceiling after apply: {after_apply}"
    );

    // The newest rows are the survivors: the last installed time was 500.
    let (times, _) = chart.data.series_data(0).unwrap();
    assert_eq!(*times.last().unwrap(), 500);
    assert_eq!(times.len(), after_apply);
    assert_eq!(*times.first().unwrap(), 500 - after_apply as i64 + 1);

    // Streaming past the ceiling never exceeds it, and the floor stays within the documented
    // hysteresis margin.
    let floor = 128 - 128 / CAP_TRIM_MARGIN_DIVISOR;
    for i in 501..=3_000 {
        chart.update_series_bar(0, i as f64, [1.0, 1.0, 1.0, 1.0]);
        let rows = row_count(&chart, 0);
        assert!(rows <= 128, "exceeded the ceiling at t={i}: {rows}");
        assert!(rows >= floor, "trimmed below the margin at t={i}: {rows}");
    }
    // The window tracks the tip.
    let (times, _) = chart.data.series_data(0).unwrap();
    assert_eq!(*times.last().unwrap(), 3_000);
}

#[test]
fn max_points_trims_a_full_install_before_the_scale_sees_it() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    assert!(chart.set_series_max_points(0, Some(50)));
    install_bars(&mut chart, 1_000);
    let rows = row_count(&chart, 0);
    assert!(rows <= 50, "install ignored the ceiling: {rows}");
    // The time scale's point count matches the retained rows, not the installed ones — an evicted
    // row must never remain addressable through the shared axis.
    assert_eq!(chart.data.merged_times().len(), rows);
    assert_eq!(chart.time_scale.base_index(), rows as i64 - 1);
}

#[test]
fn clearing_max_points_restores_unbounded_growth() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    install_bars(&mut chart, 100);
    assert!(chart.set_series_max_points(0, Some(32)));
    assert!(row_count(&chart, 0) <= 32);
    assert!(chart.set_series_max_points(0, None));
    for i in 101..=400 {
        chart.update_series_bar(0, i as f64, [1.0, 1.0, 1.0, 1.0]);
    }
    // The already-evicted rows do not come back; growth simply resumes.
    assert_eq!(chart.series_max_points(0), None);
    assert!(row_count(&chart, 0) > 32);
}

#[test]
fn a_cap_on_one_series_leaves_the_others_alone() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    install_bars(&mut chart, 200);
    let other = chart.add_series(SeriesKind::Line);
    let times: Vec<f64> = (1..=200).map(|i| i as f64).collect();
    let values: Vec<f64> = (0..200).map(|i| 50.0 + i as f64).collect();
    chart
        .set_series_data(other, &times, &values, &values, &values, &values)
        .unwrap();

    assert!(chart.set_series_max_points(0, Some(20)));
    assert!(row_count(&chart, 0) <= 20);
    assert_eq!(row_count(&chart, other), 200, "uncapped series untouched");
    // The shared axis keeps every time the uncapped series still occupies.
    assert_eq!(chart.data.merged_times().len(), 200);
}

#[test]
fn theme_switch_uses_style_tokens_without_replacing_market_data() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    install_bars(&mut chart, 20);

    chart.set_theme(ChartTheme::Light);
    let light = chart.options.get();
    assert_eq!(
        light.layout.background.color,
        charts_core::style::LIGHT_SURFACE_PRIMARY_CSS
    );
    assert_eq!(
        light.layout.text_color,
        charts_core::style::LIGHT_TEXT_PRIMARY_CSS
    );
    assert_eq!(
        light.layout.muted_text_color,
        charts_core::style::LIGHT_TEXT_SECONDARY_CSS
    );
    assert_eq!(
        light.right_price_scale.border_color,
        charts_core::style::LIGHT_AXIS_BORDER_CSS
    );
    assert_eq!(
        light.crosshair.vert_line.color,
        charts_core::style::LIGHT_CROSSHAIR_LINE_CSS
    );
    assert_eq!(
        light.crosshair.horz_line.color,
        charts_core::style::LIGHT_CROSSHAIR_LINE_CSS
    );
    assert_eq!(
        light.crosshair.horz_line.label_background_color,
        charts_core::style::LIGHT_BUTTON_INVERSE_BG_CSS
    );
    assert_eq!(row_count(&chart, 0), 20);

    chart.set_theme(ChartTheme::Dark);
    let dark = chart.options.get();
    assert_eq!(
        dark.layout.background.color,
        charts_core::style::DARK_SURFACE_PRIMARY_CSS
    );
    assert_eq!(
        dark.layout.text_color,
        charts_core::style::DARK_TEXT_PRIMARY_CSS
    );
    assert_eq!(
        dark.layout.muted_text_color,
        charts_core::style::DARK_TEXT_SECONDARY_CSS
    );
    assert_eq!(
        dark.right_price_scale.border_color,
        charts_core::style::DARK_AXIS_BORDER_CSS
    );
    assert_eq!(
        dark.crosshair.vert_line.color,
        charts_core::style::DARK_CROSSHAIR_LINE_CSS
    );
    assert_eq!(
        dark.crosshair.horz_line.color,
        charts_core::style::DARK_CROSSHAIR_LINE_CSS
    );
    assert_eq!(
        dark.crosshair.horz_line.label_background_color,
        charts_core::style::DARK_ACTIVE_BG_CSS
    );
    assert_eq!(row_count(&chart, 0), 20);
}

#[test]
fn unpinned_candles_follow_engine_theme_while_explicit_colors_stay_pinned() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    chart
        .set_series_data(
            0,
            &[1.0, 2.0],
            &[10.0, 11.0],
            &[12.0, 12.0],
            &[9.0, 8.0],
            &[11.0, 9.0],
        )
        .unwrap();

    chart.set_theme(ChartTheme::Light);
    assert_eq!(
        chart.series_bar_color(&chart.series[0], 0, None),
        Color::parse_css(charts_core::style::LIGHT_POSITIVE_CSS).unwrap()
    );
    assert_eq!(
        chart.series_bar_color(&chart.series[0], 1, None),
        Color::parse_css(charts_core::style::LIGHT_NEGATIVE_CSS).unwrap()
    );

    chart.set_theme(ChartTheme::Dark);
    assert_eq!(
        chart.series_bar_color(&chart.series[0], 0, None),
        Color::parse_css(charts_core::style::DARK_POSITIVE_CSS).unwrap()
    );
    assert_eq!(
        chart.series_bar_color(&chart.series[0], 1, None),
        Color::parse_css(charts_core::style::DARK_NEGATIVE_CSS).unwrap()
    );

    chart.series[0].up_color = Some("#010203".into());
    chart.series[0].down_color = Some("#040506".into());
    chart.set_theme(ChartTheme::Light);
    assert_eq!(
        chart.series_bar_color(&chart.series[0], 0, None),
        Color::rgb(1, 2, 3)
    );
    assert_eq!(
        chart.series_bar_color(&chart.series[0], 1, None),
        Color::rgb(4, 5, 6)
    );
}

// --- pane-local price scale geometry (issue #25) ------------------------------------------------

/// Every scale a pane owns is laid out against that pane's own slot and carries the pane offset
/// as its only chart-space transform — no full-content-height internal-margin simulation.
fn assert_scales_are_pane_local(chart: &ChartEngine) {
    for (pi, pane) in chart.panes.iter().enumerate() {
        for target in [
            PriceScaleTarget::Right,
            PriceScaleTarget::Left,
            PriceScaleTarget::Overlay,
        ] {
            let scale = pane.scale(target).unwrap();
            assert_eq!(scale.height(), pane.height, "pane {pi} {target:?} height");
            assert_eq!(scale.pane_offset(), pane.top, "pane {pi} {target:?} offset");
            // Fractional margins resolve against the pane slot alone.
            let margins = scale.options().scale_margins;
            let expected = pane.height * (1.0 - margins.top - margins.bottom);
            assert!(
                (scale.internal_height() - expected).abs() < 1e-9,
                "pane {pi} {target:?} internal height {} is not the pane-local {expected}",
                scale.internal_height()
            );
        }
    }
}

/// A hollow candle's chrome follows what is painted, not the invisible body.
#[test]
fn hollow_candles_keep_their_direction_color_on_the_live_price_chip() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    // Last bar closes UP, so the cluster follows the up direction.
    chart
        .set_series_data(
            0,
            &[1.0, 2.0, 3.0],
            &[10.0, 11.0, 12.0],
            &[11.0, 12.0, 14.0],
            &[9.0, 10.0, 11.0],
            &[10.5, 11.5, 13.5],
        )
        .unwrap();
    chart.time_scale.set_width(800.0);
    chart.fit_content();

    let up = Color::rgb(0x08, 0x99, 0x81);
    let border_up = Color::rgb(0x26, 0xa6, 0x9a);
    let wick_up = Color::rgb(0xff, 0x00, 0xff);
    let chip_color = |chart: &mut ChartEngine| {
        chart
            .build_axis_frame(
                80.0,
                |t, _bold| t.len() as f64 * 7.0,
                |t, _bold| t.len() as f64 * 6.0,
            )
            .labels
            .into_iter()
            .find_map(|label| match label.background {
                Some((.., color)) if label.midpoint == AxisTextMidpoint::Label => Some(color),
                _ => None,
            })
            .expect("a last-value chip")
    };

    // Solid body: the chip is the body color, as before.
    chart.series[0].up_color = Some("#089981".into());
    assert_eq!(chip_color(&mut chart), up);

    // Hollow body with a pinned border: the border frame is what the eye sees, so the chip
    // follows it instead of turning into a fully transparent (surface-colored) chip.
    chart.series[0].up_color = Some("transparent".into());
    chart.series[0].border_up_color = Some("#26a69a".into());
    let hollow = chip_color(&mut chart);
    assert_eq!(hollow, border_up);
    assert_ne!(hollow.a(), 0, "the chip must never be painted transparent");

    // Borders switched off: the wick is the only painted part left.
    chart.series[0].border_visible = Some(false);
    chart.series[0].wick_up_color = Some("#ff00ff".into());
    assert_eq!(chip_color(&mut chart), wick_up);

    // Nothing painted at all (an entirely invisible candle): there is no bar color to follow, so
    // the body still stands. The chip stays opaque either way — `Color::solid` pins the chip
    // alpha, which is what turned a transparent body into an opaque BLACK chip before this
    // resolution existed.
    chart.series[0].wick_visible = Some(false);
    assert_eq!(chip_color(&mut chart).a(), 0xFF);
}

#[test]
fn comparison_anchor_drives_shared_bases_and_bounded_legend_values() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    chart
        .set_series_data(
            0,
            &[1.0, 2.0, 3.0],
            &[100.0, 110.0, 120.0],
            &[100.0, 110.0, 120.0],
            &[100.0, 110.0, 120.0],
            &[100.0, 110.0, 120.0],
        )
        .unwrap();
    let second = chart.add_series(SeriesKind::Line);
    chart
        .set_series_data(
            second,
            &[1.0, 2.0, 3.0],
            &[200.0, 180.0, 220.0],
            &[200.0, 180.0, 220.0],
            &[200.0, 180.0, 220.0],
            &[200.0, 180.0, 220.0],
        )
        .unwrap();
    assert!(chart.set_comparison_anchor(Some(2.0)));
    assert_eq!(chart.series_base_value(0, 0), Some(110.0));
    assert_eq!(chart.series_base_value(second, 0), Some(180.0));
    let legend = chart.comparison_legend_snapshot();
    assert_eq!(legend.len(), 2);
    assert_eq!(legend[0].anchor_value, Some(110.0));
    assert_eq!(legend[0].latest_value, Some(120.0));
    assert_eq!(legend[0].percent_change, Some(100.0 / 11.0));
    assert_eq!(legend[1].anchor_value, Some(180.0));
    assert_eq!(legend[1].latest_value, Some(220.0));
    assert_eq!(legend[1].percent_change, Some(200.0 / 9.0));
    assert!(chart.set_comparison_anchor(None));
    assert_eq!(chart.comparison_anchor(), None);
}

#[test]
fn content_corner_insets_follow_the_general_plot_and_the_financial_scales() {
    let mut chart = ChartEngine::new_with_initial_domain(
        400.0,
        300.0,
        1.0,
        HorizontalDomain::Category {
            scale: CategoryScaleType::Point,
        },
    )
    .unwrap();
    chart
        .add_general_axis(GeneralAxisOptions::new(
            "x",
            0,
            AxisDimension::X,
            GeneralScaleType::Point,
        ))
        .unwrap();
    chart
        .add_general_axis(GeneralAxisOptions::new(
            "y",
            0,
            AxisDimension::Y,
            GeneralScaleType::Linear,
        ))
        .unwrap();
    let dataset = chart
        .create_general_xy_dataset(GeneralXyInput::Category {
            ids: None,
            categories: ["A", "B", "C"].map(str::to_owned).to_vec(),
            category_indices: vec![0, 1, 2],
            y: vec![1200.0, 1800.0, 2400.0],
            y_valid: None,
        })
        .unwrap();
    chart
        .add_general_series(GeneralSeriesOptions::xy_line(0, dataset, "x", "y"))
        .unwrap();
    let measure = |text: &str, _: bool| text.len() as f64 * 7.0;
    chart.recompute_layout_with_measure(true, measure, |_, _| 0.0);
    let plot = chart.general_plot_rect(0).unwrap();
    let (left, bottom) = chart.content_corner_insets();
    assert!(
        left > 0.0,
        "the corner sits right of the left Y-axis labels"
    );
    assert_eq!(left, plot.x);
    assert!(bottom > 0.0, "the corner sits above the X-axis strip");
    assert_eq!(bottom, 300.0 - plot.y - plot.height);

    chart
        .apply_options(r#"{"generalLegend":{"visible":true}}"#)
        .unwrap();
    chart.recompute_layout_with_measure(true, measure, |_, _| 0.0);
    let (_, with_legend) = chart.content_corner_insets();
    assert!(with_legend > bottom, "a bottom legend raises the corner");

    let mut financial = ChartEngine::new(800.0, 500.0, 1.0);
    financial
        .set_series_data(
            0,
            &[100.0, 200.0, 300.0],
            &[100.0, 105.0, 110.0],
            &[100.0, 105.0, 110.0],
            &[100.0, 105.0, 110.0],
            &[100.0, 105.0, 110.0],
        )
        .unwrap();
    let cmp_series = financial.add_series(SeriesKind::Line);
    financial
        .set_series_data(
            cmp_series,
            &[100.0, 200.0, 300.0],
            &[180.0, 195.0, 210.0],
            &[180.0, 195.0, 210.0],
            &[180.0, 195.0, 210.0],
            &[180.0, 195.0, 210.0],
        )
        .unwrap();
    financial.recompute_layout_with_measure(true, measure, |_, _| 0.0);
    assert_eq!(
        financial.content_corner_insets(),
        (0.0, financial.time_axis_height())
    );

    // A named left price scale (e.g. comparison moved to a new left scale) must push the content
    // corner right of the scale even while the built-in left scale remains hidden.
    let named_left = financial
        .add_price_scale(0, "cmp-left", PriceScaleSide::Left, None, true)
        .unwrap();
    financial.set_series_price_scale(cmp_series, named_left);
    financial.recompute_layout_with_measure(true, measure, |_, _| 0.0);
    let named_left_width = financial.price_scale_axis_width(0, named_left).unwrap();
    assert!(named_left_width > 0.0);
    assert_eq!(
        financial.content_corner_insets(),
        (named_left_width, financial.time_axis_height())
    );

    // Stacking the built-in left scale alongside the named left scale shifts the corner past both.
    financial
        .apply_options(r#"{"leftPriceScale":{"visible":true}}"#)
        .unwrap();
    financial.recompute_layout_with_measure(true, measure, |_, _| 0.0);
    let builtin_left_width = financial
        .price_scale_axis_width(0, PriceScaleTarget::Left)
        .unwrap();
    assert!(builtin_left_width > 0.0);
    assert_eq!(
        financial.content_corner_insets(),
        (financial.pane_left, financial.time_axis_height(),)
    );
    assert!(
        financial.pane_left >= named_left_width + builtin_left_width - 1e-6,
        "pane_left ({}) must cover both stacked left scales ({} + {})",
        financial.pane_left,
        named_left_width,
        builtin_left_width
    );

    // Moving the named scale right and hiding the built-in left scale restores a 0.0 left inset.
    assert!(financial.move_price_scale(0, named_left, PriceScaleSide::Right, 0));
    financial
        .apply_options(r#"{"leftPriceScale":{"visible":false}}"#)
        .unwrap();
    financial.recompute_layout_with_measure(true, measure, |_, _| 0.0);
    assert_eq!(
        financial.content_corner_insets(),
        (0.0, financial.time_axis_height())
    );
}
/// A hidden volume series on the source's timestamps plus a Volume moving average over it: one
/// study in its own separate pane, the shape every pane-layout regression needs.
fn add_pane_study(chart: &mut ChartEngine, period: usize) -> Option<SeriesId> {
    let volume = chart.add_series(SeriesKind::Histogram);
    let (times, columns) = chart.data.series_data(0).unwrap();
    let rows = columns[3].len();
    let times = times.iter().map(|&time| time as f64).collect::<Vec<_>>();
    // Bounded, small values: the study pane holds a range far from the price pane, as an
    // oscillator pane does.
    let bounded = (0..rows).map(|row| (row % 50) as f64).collect::<Vec<_>>();
    chart
        .set_series_data(volume, &times, &bounded, &bounded, &bounded, &bounded)
        .unwrap();
    chart.set_series_visible(volume, false);
    chart.add_volume(0, volume, period).into_iter().next()
}

/// Main price pane (100..200) plus a bounded RSI pane, laid out through the real host path.
fn chart_with_indicator_pane() -> ChartEngine {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    let n = 40usize;
    let times: Vec<f64> = (1..=n).map(|i| i as f64).collect();
    let close: Vec<f64> = (0..n)
        .map(|i| 100.0 + (i as f64 * 0.7).sin() * 45.0 + 50.0)
        .collect();
    let high: Vec<f64> = close.iter().map(|v| v + 2.0).collect();
    let low: Vec<f64> = close.iter().map(|v| v - 2.0).collect();
    chart
        .set_series_data(0, &times, &close, &high, &low, &close)
        .unwrap();
    add_pane_study(&mut chart, 14).expect("valid rsi");
    chart.time_scale.set_width(800.0);
    chart.fit_content();
    chart.recompute_layout_with_measure(
        true,
        |text, _bold| text.len() as f64 * 6.0,
        |text, _bold| text.len() as f64 * 5.0,
    );
    chart.build_frame();
    chart
}

fn add_test_indicator(
    chart: &mut ChartEngine,
    kind: &IndicatorKind,
    volume: Option<SeriesId>,
) -> Vec<SeriesId> {
    chart.add_indicator_kind(
        0,
        kind.clone(),
        kind.requires_volume().then_some(volume).flatten(),
    )
}

fn all_engine_indicator_kinds() -> Vec<IndicatorKind> {
    vec![
        IndicatorKind::Bollinger {
            period: 5,
            deviation: 1.5,
        },
        IndicatorKind::Sma { period: 5 },
        IndicatorKind::Ema { period: 5 },
        IndicatorKind::Atr { period: 5 },
        IndicatorKind::Adx { period: 5 },
        IndicatorKind::Wma { period: 5 },
        IndicatorKind::Rma { period: 5 },
        IndicatorKind::Hma { period: 5 },
        IndicatorKind::Dema { period: 5 },
        IndicatorKind::Tema { period: 5 },
        IndicatorKind::Vwma { period: 5 },
        IndicatorKind::Obv,
        IndicatorKind::Mfi { period: 5 },
        IndicatorKind::Cci { period: 5 },
        IndicatorKind::WilliamsR { period: 5 },
        IndicatorKind::Roc { period: 5 },
        IndicatorKind::Donchian { period: 5 },
        IndicatorKind::Keltner {
            period: 5,
            atr_period: 3,
            multiplier: 1.5,
        },
        IndicatorKind::Supertrend {
            period: 5,
            multiplier: 1.5,
        },
        IndicatorKind::Rsi { period: 5 },
        IndicatorKind::Stochastic {
            period: 5,
            smooth: 3,
            signal: 2,
        },
        IndicatorKind::Ichimoku {
            conversion: 3,
            base: 5,
            span: 8,
            displacement: 4,
        },
        IndicatorKind::Macd {
            fast: 3,
            slow: 5,
            signal: 2,
        },
        IndicatorKind::Volume {
            period: 5,
            exponential: false,
        },
        IndicatorKind::Volume {
            period: 5,
            exponential: true,
        },
        IndicatorKind::SessionVwap {
            deviation: 2.0,
            sessions: Vec::new(),
            session_filter: Default::default(),
        },
        IndicatorKind::SessionVwap {
            deviation: 0.0,
            sessions: vec![
                crate::ResampleBoundary::new(0, 1_800_000, 1),
                crate::ResampleBoundary::new(1_800_000, 1_000_000_000_000, 2),
            ],
            session_filter: Default::default(),
        },
    ]
}

fn aligned_test_volume(chart: &ChartEngine, source: Option<SeriesId>, times: &[i64]) -> Vec<f64> {
    source
        .and_then(|id| chart.data.series_data(id))
        .map(|(volume_times, values)| {
            let mut aligned = vec![0.0; times.len()];
            let mut volume_row = 0;
            for (source_row, &time) in times.iter().enumerate() {
                while volume_row < volume_times.len() && volume_times[volume_row] < time {
                    volume_row += 1;
                }
                if volume_times.get(volume_row) == Some(&time) {
                    aligned[source_row] = values[3][volume_row];
                }
            }
            aligned
        })
        .unwrap_or_default()
}

fn assert_indicator_binding_matches_full(chart: &ChartEngine, binding_index: usize) {
    let binding = &chart.indicators[binding_index];
    let (times, source) = chart.data.series_data(binding.source).unwrap();
    let first_source = source[3]
        .iter()
        .position(|value| value.is_finite())
        .unwrap_or(times.len());
    let times = &times[first_source..];
    let source = source.map(|column| &column[first_source..]);
    let expected = match binding.kind {
        IndicatorKind::Custom { .. } => return,
        IndicatorKind::SessionVwap {
            deviation,
            ref sessions,
            session_filter,
        } => {
            let price = (0..times.len())
                .map(|row| (source[1][row] + source[2][row] + source[3][row]) / 3.0)
                .collect::<Vec<_>>();
            let volume = aligned_test_volume(chart, binding.volume_source, times);
            let windows = crate::indicators::session_windows(sessions, session_filter);
            charts_indicators::session_vwap(times, &price, &volume, deviation, windows.as_deref())
                .into()
        }
        IndicatorKind::Bollinger { period, deviation } => {
            charts_indicators::bollinger(source[3], period, deviation).into()
        }
        IndicatorKind::Sma { period } => vec![charts_indicators::sma(source[3], period)],
        IndicatorKind::Roc { period } => vec![charts_indicators::roc(source[3], period)],
        IndicatorKind::Donchian { period } => {
            charts_indicators::donchian(source[1], source[2], period).into()
        }
        IndicatorKind::Keltner {
            period,
            atr_period,
            multiplier,
        } => charts_indicators::keltner(
            source[1], source[2], source[3], period, atr_period, multiplier,
        )
        .into(),
        IndicatorKind::Ema { period } => vec![charts_indicators::ema(source[3], period)],
        IndicatorKind::Atr { period } => vec![charts_indicators::atr(
            source[1], source[2], source[3], period,
        )],
        IndicatorKind::Rsi { period } => vec![charts_indicators::rsi(source[3], period)],
        IndicatorKind::Wma { period } => vec![charts_indicators::wma(source[3], period)],
        IndicatorKind::Rma { period } => vec![charts_indicators::rma(source[3], period)],
        IndicatorKind::Hma { period } => vec![charts_indicators::hma(source[3], period)],
        IndicatorKind::Dema { period } => vec![charts_indicators::dema(source[3], period)],
        IndicatorKind::Tema { period } => vec![charts_indicators::tema(source[3], period)],
        IndicatorKind::Cci { period } => vec![charts_indicators::cci(
            source[1], source[2], source[3], period,
        )],
        IndicatorKind::WilliamsR { period } => vec![charts_indicators::williams_r(
            source[1], source[2], source[3], period,
        )],
        IndicatorKind::Mfi { period } => vec![charts_indicators::mfi(
            source[1],
            source[2],
            source[3],
            &aligned_test_volume(chart, binding.volume_source, times),
            period,
        )],
        IndicatorKind::Obv => vec![charts_indicators::obv(
            source[3],
            &aligned_test_volume(chart, binding.volume_source, times),
        )],
        IndicatorKind::Vwma { period } => vec![charts_indicators::vwma(
            source[3],
            &aligned_test_volume(chart, binding.volume_source, times),
            period,
        )],
        IndicatorKind::Adx { period } => {
            charts_indicators::adx(source[1], source[2], source[3], period).into()
        }
        IndicatorKind::Supertrend { period, multiplier } => {
            let full =
                charts_indicators::supertrend(source[1], source[2], source[3], period, multiplier);
            let directions = full
                .iter()
                .skip_while(|value| value.is_none())
                .map(|value| value.is_some_and(|(_, up)| up))
                .collect::<Vec<_>>();
            assert_eq!(binding.trend_up, directions, "supertrend directions");
            vec![
                full.into_iter()
                    .map(|value| value.map(|value| value.0))
                    .collect(),
            ]
        }
        IndicatorKind::Stochastic {
            period,
            smooth,
            signal,
        } => charts_indicators::stochastic(source[1], source[2], source[3], period, smooth, signal)
            .into(),
        IndicatorKind::Ichimoku {
            conversion,
            base,
            span,
            ..
        } => charts_indicators::ichimoku(source[1], source[2], source[3], [conversion, base, span])
            .into(),
        IndicatorKind::Macd { fast, slow, signal } => {
            charts_indicators::macd(source[3], fast, slow, signal).into()
        }
        IndicatorKind::Volume {
            period,
            exponential,
        } => {
            let volume = aligned_test_volume(chart, binding.volume_source, times);
            let masked = volume
                .iter()
                .zip(source[3])
                .map(|(&v, &c)| if c.is_finite() { v } else { f64::NAN })
                .collect::<Vec<_>>();
            vec![
                masked.iter().copied().map(Some).collect(),
                if exponential {
                    charts_indicators::ema(&masked, period)
                } else {
                    charts_indicators::sma(&masked, period)
                },
            ]
        }
    };

    for (&output, expected) in binding.outputs.iter().zip(expected) {
        let from = expected
            .iter()
            .position(|value| value.is_some_and(|value| !value.is_nan()))
            .unwrap_or(times.len());
        let expected = times
            .iter()
            .copied()
            .zip(expected)
            .skip(from)
            .map(|(time, value)| (time, value.unwrap_or(f64::NAN)))
            .collect::<Vec<_>>();
        let (actual_times, actual) = chart.data.series_data(output).unwrap();
        assert_eq!(
            actual_times.len(),
            expected.len(),
            "{:?} output {output:?} times count, source {}, from {from}",
            binding.kind,
            times.len()
        );
        assert_eq!(
            actual_times,
            expected.iter().map(|(time, _)| *time).collect::<Vec<_>>(),
            "{kind:?} output {output:?}",
            kind = binding.kind,
            output = output,
        );
        assert_eq!(actual[3].len(), expected.len());
        for (index, (&actual, (_, expected))) in actual[3].iter().zip(expected).enumerate() {
            if expected.is_nan() {
                assert!(
                    actual.is_nan(),
                    "{:?} row {index}: expected NaN, actual {actual}",
                    binding.kind,
                );
            } else {
                assert!(
                    (actual - expected).abs() < 1e-10,
                    "{:?} row {index}: {actual} != {expected}",
                    binding.kind,
                );
            }
        }
    }
}

#[test]
fn a_dragged_short_pane_contracts_its_scale_instead_of_flipping_it() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    let values = [1.0, 2.0, 3.0, 4.0, 5.0, 4.0, 3.0, 2.0];
    chart
        .set_series_data(
            0,
            &[1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0],
            &values,
            &values,
            &values,
            &values,
        )
        .unwrap();
    add_pane_study(&mut chart, 2).expect("valid rsi");
    chart.time_scale.set_width(800.0);
    chart.fit_content();

    let upright = |chart: &ChartEngine, pi: usize| {
        let scale = &chart.panes[pi].price_scale;
        let range = *scale.price_range().expect("a price range");
        scale.internal_height() > 0.0
            && scale.price_to_coordinate(range.max_value(), 0.0)
                < scale.price_to_coordinate(range.min_value(), 0.0)
    };

    // Default oscillator stretch: the small pane keeps an upright, positive-height mapping.
    chart.layout_panes(400.0);
    chart.autoscale_visible();
    assert!(upright(&chart, 0), "main pane upright");
    assert!(upright(&chart, 1), "indicator pane upright");

    // Squeeze the main pane to a strip and grow the indicator pane (the separator-drag
    // extremes): both scales contract but never flip.
    chart.panes[0].stretch_factor = 0.2;
    chart.panes[1].stretch_factor = 2.0;
    chart.layout_panes(400.0);
    chart.autoscale_visible();
    assert!(upright(&chart, 0), "squeezed main pane stays upright");
    assert!(upright(&chart, 1), "grown indicator pane stays upright");
    // Each pane resolves its fractional margins against its own slot: main uses default (0.2 + 0.1
    // -> 70%), while a dedicated volume pane pins its floor to 0.0 (0.2 + 0.0 -> 80%).
    let main_slot = chart.panes[0].height;
    assert!((chart.panes[0].price_scale.internal_height() - 0.7 * main_slot).abs() < 1e-9);
    let volume_slot = chart.panes[1].height;
    assert!((chart.panes[1].price_scale.internal_height() - 0.8 * volume_slot).abs() < 1e-9);
}

#[test]
fn a_recreated_indicator_pane_keeps_its_share_after_a_separator_drag() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    let times = [1.0, 2.0, 3.0, 4.0, 5.0];
    let price = [1.0, 2.0, 3.0, 4.0, 5.0];
    chart
        .set_series_data(0, &times, &price, &price, &price, &price)
        .unwrap();
    let rsi = add_pane_study(&mut chart, 2).expect("valid rsi");
    chart.layout_panes(400.0);
    chart.drag_pane_separator(0, 40.0);
    chart.layout_panes(400.0);
    let main_stretch = chart.panes[0].stretch_factor;
    assert!(
        main_stretch > 100.0,
        "a separator drag stores pane heights as pixel-sized stretch factors"
    );

    // Replacing an indicator, as a volume settings change does, drops and recreates its pane.
    assert!(chart.remove_indicator_binding(rsi));
    assert_eq!(chart.panes.len(), 1);
    let rsi = add_pane_study(&mut chart, 2).expect("valid rsi");
    assert_eq!(chart.panes.len(), 2);
    assert!(
        (chart.panes[1].stretch_factor - crate::SEPARATE_INDICATOR_PANE_STRETCH * main_stretch)
            .abs()
            < 1e-9
    );
    chart.layout_panes(400.0);
    // 0.5 / 1.5 of the layout, less the separator.
    assert!(
        chart.panes[1].height > 400.0 * 0.3,
        "the recreated pane keeps its share of the layout: {}",
        chart.panes[1].height
    );
    let entry = chart.series.iter().find(|s| s.id == rsi).unwrap();
    assert_eq!(entry.pane_index, 1);
}

#[test]
fn a_volume_binding_moves_between_the_price_pane_and_its_own_pane_as_one_unit() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    let values = [10.0, 20.0, 30.0, 20.0, 10.0, 30.0];
    let times = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0];
    chart
        .set_series_data(0, &times, &values, &values, &values, &values)
        .unwrap();
    let weights = chart.add_series(SeriesKind::Histogram);
    chart
        .set_series_data(weights, &times, &values, &values, &values, &values)
        .unwrap();
    let volume = chart.add_indicator_kind(
        0,
        IndicatorKind::Volume {
            period: 3,
            exponential: true,
        },
        Some(weights),
    );
    let rsi = add_pane_study(&mut chart, 2).expect("study pane");
    let binding = volume[0];
    assert_eq!(
        chart.indicator_binding_pane(binding),
        Some(IndicatorPane::Separate)
    );
    assert_eq!(chart.panes.len(), 3);

    assert!(chart.set_indicator_binding_pane(binding, IndicatorPane::Source));
    assert_eq!(
        chart.indicator_binding_pane(binding),
        Some(IndicatorPane::Source)
    );
    for &output in &volume {
        assert_eq!(
            chart.series_price_scale(output),
            Some((0, PriceScaleTarget::Overlay))
        );
    }
    assert_eq!(chart.panes.len(), 2, "the emptied volume pane collapses");
    assert_eq!(chart.series_price_scale(rsi).map(|(pane, _)| pane), Some(1));
    assert!(
        !chart.set_indicator_binding_pane(binding, IndicatorPane::Source),
        "an unchanged placement reports no change"
    );

    assert!(chart.set_indicator_binding_pane(binding, IndicatorPane::Separate));
    let (pane, scale) = chart.series_price_scale(volume[0]).unwrap();
    assert_ne!(pane, 0);
    assert_eq!(scale, PriceScaleTarget::Right);
    assert_eq!(chart.series_price_scale(volume[1]), Some((pane, scale)));
    assert_eq!(
        chart.price_scale_margins_for(pane, PriceScaleTarget::Right),
        Some((0.2, 0.0))
    );
    assert_eq!(chart.panes.len(), 3);
    assert_indicator_binding_matches_full(&chart, 0);
}

#[test]
fn separate_volume_pane_anchors_zero_to_floor_and_keeps_axis_ticks_across_replay_steps() {
    use charts_render::draw_list::Prim;

    let mut chart = ChartEngine::new(900.0, 520.0, 1.0);
    let count = 30usize;
    let times: Vec<f64> = (0..count)
        .map(|i| 1_700_000_000.0 + i as f64 * 3600.0)
        .collect();
    let open: Vec<f64> = (0..count).map(|i| 60_000.0 + (i as f64) * 20.0).collect();
    let high: Vec<f64> = open.iter().map(|v| v + 80.0).collect();
    let low: Vec<f64> = open.iter().map(|v| v - 80.0).collect();
    let close: Vec<f64> = open
        .iter()
        .enumerate()
        .map(|(i, v)| if i % 2 == 0 { v + 30.0 } else { v - 30.0 })
        .collect();
    // Alternate between high baseline volume (min_vol >> 0) and near-zero bars + spikes so replay
    // steps sweep across the old 14.3% bottom-margin threshold that caused bars to float and snap.
    let volumes: Vec<f64> = (0..count)
        .map(|i| match i {
            15 => 10.0,
            18 => 36_000.0,
            22 => 0.0,
            25 => 85_000.0,
            _ => 4_000.0 + ((i * 733) % 6_000) as f64,
        })
        .collect();

    chart
        .set_series_data(0, &times, &open, &high, &low, &close)
        .unwrap();
    let volume_source = chart.add_series(SeriesKind::Histogram);
    chart
        .set_series_data(
            volume_source,
            &times,
            &volumes,
            &volumes,
            &volumes,
            &volumes,
        )
        .unwrap();
    chart.set_series_visible(volume_source, false);
    let outputs = chart.add_volume(0, volume_source, 5);
    assert_eq!(outputs.len(), 2);
    // Hide the EMA line to mirror a volume-only separate pane (and test single-chip edge clamping).
    chart.set_series_visible(outputs[1], false);
    assert_eq!(
        chart.price_scale_margins_for(1, PriceScaleTarget::Right),
        Some((0.2, 0.0))
    );

    // Exercise both the default separate-pane height and an ultra-compact ~40 px pane.
    for share in [None, Some(0.09)] {
        if let Some(share) = share {
            assert!(chart.set_pane_height_share(1, share));
        }
        chart.recompute_layout_with_measure(
            true,
            |text, _bold| text.len() as f64 * 6.5,
            |text, _bold| text.len() as f64 * 5.5,
        );
        chart.fit_content();

        let start_micros = (times[10] as i64) * 1_000_000;
        chart.replay_select_time(start_micros).unwrap();

        for step in 0..18 {
            let frame = chart.build_frame();
            let axis = chart.build_axis_frame(
                80.0,
                |text, _bold| text.len() as f64 * 6.5,
                |text, _bold| text.len() as f64 * 5.5,
            );
            let expected_floor = (chart.panes[1].top + chart.panes[1].height).round() as i32;
            let range = chart.panes[1]
                .price_scale
                .price_range()
                .expect("volume range");
            assert_eq!(
                range.min_value(),
                0.0,
                "volume autoscale must stay anchored at 0.0 on replay step {step} (share={share:?})"
            );

            let column_bottoms: Vec<i32> = frame.panes[1]
                .main
                .iter()
                .filter_map(|prim| match prim {
                    Prim::Rect { rect, .. } if rect.h > 0 => Some(rect.y + rect.h),
                    _ => None,
                })
                .collect();
            assert!(!column_bottoms.is_empty(), "volume columns must render");
            for &bottom in &column_bottoms {
                assert!(
                    (bottom - expected_floor).abs() <= 1,
                    "volume bar bottom {bottom} drifted from pane floor {expected_floor} on replay step {step} (share={share:?})"
                );
            }

            let pane_top = chart.panes[1].top;
            let pane_bottom = pane_top + chart.panes[1].height;
            let volume_axis_labels: Vec<_> = axis
                .labels
                .iter()
                .filter(|label| {
                    !label.text.is_empty()
                        && label.x >= chart.pane_left + chart.pane_w
                        && label.y >= pane_top
                        && label.y <= pane_bottom
                })
                .collect();
            assert!(
                !volume_axis_labels.is_empty(),
                "volume pane axis (height={}) must never be empty on replay step {step}",
                chart.panes[1].height
            );

            // Single aligned last-value chip stays clamped inside the volume pane.
            for label in axis.labels.iter().filter(|label| {
                label.background.is_some()
                    && label.y >= pane_top - 10.0
                    && label.y <= pane_bottom + 10.0
            }) {
                let (_, bg_y, _, bg_h, _) = label.background.unwrap();
                assert!(
                    bg_y >= pane_top - 1.0 && bg_y + bg_h <= pane_bottom + 1.0,
                    "volume chip ({bg_y}..{}) overflowed pane ({pane_top}..{pane_bottom}) on step {step}",
                    bg_y + bg_h
                );
            }

            let _ = chart.replay_step_forward().unwrap();
        }

        // With indicator axis chips hidden (as in clean-axis host configurations), plain volume
        // tick labels must remain present on every replay step even on a ~40 px pane.
        let saved_chrome = chart.indicator_chrome_options();
        chart.set_indicator_chrome_options(crate::IndicatorChromeOptions {
            name_labels_visible: false,
            value_labels_visible: false,
            price_lines_visible: false,
        });
        chart.replay_select_time(start_micros).unwrap();
        for step in 0..18 {
            let _ = chart.build_frame();
            let axis = chart.build_axis_frame(
                80.0,
                |text, _bold| text.len() as f64 * 6.5,
                |text, _bold| text.len() as f64 * 5.5,
            );
            let pane_top = chart.panes[1].top;
            let pane_bottom = pane_top + chart.panes[1].height;
            let volume_axis_ticks: Vec<_> = axis
                .labels
                .iter()
                .filter(|label| {
                    label.background.is_none()
                        && !label.text.is_empty()
                        && label.x >= chart.pane_left + chart.pane_w
                        && label.y >= pane_top
                        && label.y <= pane_bottom
                })
                .collect();
            assert!(
                !volume_axis_ticks.is_empty(),
                "volume pane axis without chips (height={}) must keep at least one tick label on replay step {step}",
                chart.panes[1].height
            );
            let _ = chart.replay_step_forward().unwrap();
        }
        chart.set_indicator_chrome_options(saved_chrome);
        chart.replay_exit().unwrap();
    }
}

#[test]
fn persisted_separate_volume_pane_preserves_resized_stretch_factor() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    let times = [1.0, 2.0, 3.0, 4.0, 5.0];
    let price = [10.0, 11.0, 12.0, 11.5, 13.0];
    let vols = [100.0, 200.0, 150.0, 300.0, 250.0];
    chart
        .set_series_data(0, &times, &price, &price, &price, &price)
        .unwrap();
    let volume = chart.add_series(SeriesKind::Histogram);
    chart
        .set_series_data(volume, &times, &vols, &vols, &vols, &vols)
        .unwrap();
    chart.set_series_visible(volume, false);
    let _ = chart.add_volume(0, volume, 2);
    assert!(chart.set_pane_height_share(1, 0.35));

    let exported = chart.export_state_json().expect("export state");

    let mut restored = ChartEngine::new(800.0, 500.0, 1.0);
    restored
        .set_series_data(0, &times, &price, &price, &price, &price)
        .unwrap();
    let restored_volume = restored.add_series(SeriesKind::Histogram);
    restored
        .set_series_data(restored_volume, &times, &vols, &vols, &vols, &vols)
        .unwrap();
    restored.set_series_visible(restored_volume, false);
    restored
        .import_state_json(&exported)
        .expect("import state with resized volume pane");

    let share = restored
        .pane_height_share(1)
        .expect("restored volume pane share");
    assert!(
        (share - 0.35).abs() < 1e-6,
        "restored volume pane must keep its persisted height share 0.35, got {share}"
    );
    assert_eq!(
        restored.price_scale_margins_for(1, PriceScaleTarget::Right),
        Some((0.2, 0.0))
    );
}

#[test]
fn axis_borders_and_pane_separators_are_one_css_px() {
    use charts_render::draw_list::Prim;

    for dpr in [0.75_f64, 1.0, 1.25, 1.5, 1.75, 2.0, 2.625, 3.0] {
        let mut chart = chart_with_indicator_pane();
        chart.set_theme(ChartTheme::Light);
        chart.apply_options(r##"{"rightPriceScale":{"borderColor":"#123456"},"timeScale":{"borderColor":"#123456"}}"##).unwrap();
        let border = Color::rgb(0x12, 0x34, 0x56);
        chart.dpr = dpr;
        chart.recompute_layout_with_measure(
            true,
            |text, _bold| text.len() as f64 * 6.0,
            |text, _bold| text.len() as f64 * 5.0,
        );
        chart.build_frame();

        let axis = chart.build_axis_frame(
            80.0,
            |text, _bold| text.len() as f64 * 6.0,
            |text, _bold| text.len() as f64 * 5.0,
        );
        let mut prims = Vec::new();
        chart.build_axis_primitives_into(&axis, &mut prims);

        let expected = charts_core::style::border_width_device_px(dpr) as i32;
        let right_x = ((chart.pane_left + chart.pane_w) * dpr).round() as i32;
        let pane_bottom = (chart.pane_h * dpr).round() as i32;
        let bitmap_w = (chart.css_width * dpr).round().max(1.0) as i32;
        let separator_y = (axis.separators[0] * dpr).round() as i32;
        assert_eq!(
            expected,
            dpr.floor().max(1.0) as i32,
            "1 CSS px border at dpr {dpr}"
        );

        assert!(
            prims.iter().any(|p| matches!(
                p,
                Prim::Rect { rect, color }
                    if *color == border && rect.x == right_x
                        && rect.y == 0
                        && rect.w == expected
                        && rect.h == pane_bottom
            )),
            "right price-axis border must use {expected} device px at dpr {dpr}"
        );
        assert!(
            prims.iter().any(|p| matches!(
                p,
                Prim::Rect { rect, color }
                    if *color == border && rect.x == 0
                        && rect.y == pane_bottom
                        && rect.w == bitmap_w
                        && rect.h == expected
            )),
            "time-axis border must use {expected} device px at dpr {dpr}"
        );
        assert!(
            prims.iter().any(|p| matches!(
                p,
                Prim::Rect { rect, color }
                    if *color == border && rect.x == 0
                        && rect.y == separator_y
                        && rect.w == bitmap_w
                        && rect.h == expected
            )),
            "pane separator must use {expected} device px at dpr {dpr}"
        );
    }
}

#[test]
fn indicator_parameter_edits_rebuild_dependents_and_refresh_generated_titles() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    let price = [10.0, 12.0, 14.0, 18.0, 16.0];
    chart
        .set_series_data(
            0,
            &[60.0, 120.0, 180.0, 240.0, 300.0],
            &price,
            &price,
            &price,
            &price,
        )
        .unwrap();
    let ema = chart.add_ema(0, 2).unwrap();
    let dependent = chart.add_sma(ema, 2).unwrap();
    let initial = chart.data.series_generation(dependent);
    assert!(!chart.update_indicator(ema, 0, None));
    assert!(!chart.update_indicator(ema, 3, Some(false)));
    assert!(chart.update_indicator(ema, 2, None));
    assert_eq!(chart.data.series_generation(dependent), initial);

    assert!(chart.update_indicator(ema, 3, None));
    assert_eq!(chart.series_entry(ema).unwrap().title, "EMA 3");
    assert_ne!(chart.data.series_generation(dependent), initial);
    for index in 0..2 {
        assert_indicator_binding_matches_full(&chart, index);
    }
    chart.update_series_bar(0, 360.0, [28.0; 4]);
    for index in 0..2 {
        assert_indicator_binding_matches_full(&chart, index);
    }

    let mtf = chart.add_mtf_indicator(0, 60, IndicatorKind::Sma { period: 2 }, None)[0];
    chart.series_entry_mut(ema).unwrap().title = "Mine".into();
    chart.set_language(ChartLanguage::German);
    assert!(chart.update_indicator(mtf, 4, None));
    assert!(chart.series_entry(mtf).unwrap().title.ends_with("4 (1m)"));
    assert_eq!(chart.series_entry(ema).unwrap().title, "Mine");
}

#[test]
fn chained_indicators_propagate_every_source_change_and_remove_together() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    let times = (0..20).map(|index| index as f64 * 60.0).collect::<Vec<_>>();
    let close = (0..20)
        .map(|index| 100.0 + index as f64)
        .collect::<Vec<_>>();
    chart
        .set_series_data(0, &times, &close, &close, &close, &close)
        .unwrap();
    let sma = chart.add_sma(0, 3).unwrap();
    let ema = chart.add_ema(sma, 2).unwrap();
    let chained = chart.add_sma(ema, 2).unwrap();
    for binding in 0..chart.indicators.len() {
        assert_indicator_binding_matches_full(&chart, binding);
    }

    let generation = chart.data.series_generation(chained).unwrap();
    chart.update_series_bar(0, 19.0 * 60.0, [125.0; 4]);
    assert!(chart.data.series_generation(chained).unwrap() > generation);
    for binding in 0..chart.indicators.len() {
        assert_indicator_binding_matches_full(&chart, binding);
    }

    chart.update_series_bar(0, 20.0 * 60.0, [126.0; 4]);
    chart.update_series_bar(0, 7.0 * 60.0, [111.0; 4]);
    for binding in 0..chart.indicators.len() {
        assert_indicator_binding_matches_full(&chart, binding);
    }

    let replacement_times = (0..12)
        .map(|index| 86_400.0 + index as f64 * 60.0)
        .collect::<Vec<_>>();
    let replacement = (0..12)
        .map(|index| 75.0 + index as f64 * 0.5)
        .collect::<Vec<_>>();
    chart
        .set_series_data(
            0,
            &replacement_times,
            &replacement,
            &replacement,
            &replacement,
            &replacement,
        )
        .unwrap();
    for binding in 0..chart.indicators.len() {
        assert_indicator_binding_matches_full(&chart, binding);
    }

    let mut removed = chart.remove_series_tracked(sma);
    removed.sort_unstable();
    let mut expected = vec![sma, ema, chained];
    expected.sort_unstable();
    assert_eq!(removed, expected);
    assert!(chart.indicators.is_empty());
}

#[test]
fn every_new_financial_pane_opens_at_the_indicator_pane_height() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    let times = [1.0, 2.0, 3.0, 4.0, 5.0];
    let price = [1.0, 2.0, 3.0, 4.0, 5.0];
    chart
        .set_series_data(0, &times, &price, &price, &price, &price)
        .unwrap();
    add_pane_study(&mut chart, 2).expect("valid rsi");
    let indicator_share = chart.pane_height_share(1).unwrap();
    assert!((indicator_share - 0.5).abs() < 1e-9, "half the main pane");

    // Host series placed into a new pane, moved into one, and an empty financial pane all open at
    // the same share as the engine's own indicator pane.
    let calls = chart.add_series(SeriesKind::Histogram);
    assert!(chart.try_set_series_pane_and_scale(calls, 2, None, "right"));
    let moved = chart.add_series(SeriesKind::Line);
    assert!(chart.try_set_series_pane(moved, 3, None));
    let empty = chart.add_pane(true).unwrap();
    for pane in [2, 3, empty] {
        let share = chart.pane_height_share(pane).unwrap();
        assert!(
            (share - indicator_share).abs() < 1e-9,
            "pane {pane} opened at {share}"
        );
    }

    // An explicit host stretch still wins, and general-domain panes keep their full share.
    let sized = chart.add_series(SeriesKind::Line);
    assert!(chart.try_set_series_pane(sized, 5, Some(0.5)));
    assert!((chart.panes[5].stretch_factor - 0.5).abs() < 1e-9);
    let general = chart
        .add_pane_with_domain(
            true,
            HorizontalDomain::Continuous {
                scale: ContinuousScaleType::Linear,
            },
        )
        .unwrap();
    assert!((chart.panes[general].stretch_factor - 1.0).abs() < 1e-9);
}

#[test]
fn pane_scales_own_local_geometry_and_round_trip_inside_their_pane() {
    let mut chart = chart_with_indicator_pane();
    assert_eq!(chart.panes.len(), 2);
    assert_scales_are_pane_local(&chart);

    let round_trip = |chart: &ChartEngine, pi: usize| {
        let pane = &chart.panes[pi];
        let scale = &pane.price_scale;
        let range = *scale.price_range().expect("an autoscaled range");
        for price in [
            range.min_value(),
            (range.min_value() + range.max_value()) / 2.0,
            range.max_value(),
        ] {
            let y = scale.price_to_coordinate(price, 0.0);
            assert!(
                y >= pane.top - 1.0 && y <= pane.top + pane.height + 1.0,
                "pane {pi}: price {price} maps to {y}, outside its slot \
                 [{}, {}]",
                pane.top,
                pane.top + pane.height
            );
            let back = scale.coordinate_to_price(y, 0.0);
            assert!(
                (back - price).abs() < 1e-6,
                "pane {pi}: {price} -> {y} -> {back} is not a round trip"
            );
        }
    };

    // The two panes hold materially different ranges.
    let main = *chart.panes[0].price_scale.price_range().unwrap();
    let rsi = *chart.panes[1].price_scale.price_range().unwrap();
    assert!(
        main.min_value() > rsi.max_value() || rsi.min_value() > main.max_value(),
        "the fixture panes must hold disjoint ranges (main {main:?}, rsi {rsi:?})"
    );
    round_trip(&chart, 0);
    round_trip(&chart, 1);

    // ...and still round-trip inside the owning pane after a divider resize.
    chart.drag_pane_separator(0, 90.0);
    chart.build_frame();
    assert_scales_are_pane_local(&chart);
    round_trip(&chart, 0);
    round_trip(&chart, 1);
}

#[test]
fn pane_separators_have_identical_device_thickness_at_fractional_dpr() {
    use charts_render::draw_list::Prim;

    let mut chart = chart_with_indicator_pane();
    let extra = chart.add_series(SeriesKind::Line);
    chart.set_series_pane(extra, 2, Some(1.0));
    chart.dpr = 1.25;
    chart.recompute_layout_with_measure(
        true,
        |text, _bold| text.len() as f64 * 6.0,
        |text, _bold| text.len() as f64 * 5.0,
    );
    chart.build_frame();

    let axis = chart.build_axis_frame(
        80.0,
        |text, _bold| text.len() as f64 * 6.0,
        |text, _bold| text.len() as f64 * 5.0,
    );
    assert_eq!(axis.separators.len(), 2);
    let mut prims = Vec::new();
    chart.build_axis_primitives_into(&axis, &mut prims);
    let expected_height = charts_core::style::border_width_device_px(chart.dpr) as i32;
    let heights = axis
        .separators
        .iter()
        .map(|separator| {
            let y = (separator * chart.dpr).round() as i32;
            prims
                .iter()
                .find_map(|primitive| match primitive {
                    Prim::Rect { rect, .. } if rect.x == 0 && rect.y == y => Some(rect.h),
                    _ => None,
                })
                .expect("full-width separator primitive")
        })
        .collect::<Vec<_>>();
    assert_eq!(heights, vec![expected_height; 2]);
}

#[test]
fn pane_separators_span_the_full_chart_width_at_rest_and_on_hover() {
    use charts_render::draw_list::Prim;

    let mut chart = chart_with_indicator_pane();
    chart
        .apply_options(r##"{"leftPriceScale":{"visible":true}}"##)
        .unwrap();
    chart.recompute_layout_with_measure(
        true,
        |text, _bold| text.len() as f64 * 6.0,
        |text, _bold| text.len() as f64 * 5.0,
    );
    chart.build_frame();
    assert!(chart.left_axis_w > 0.0, "the left axis strip is visible");
    assert!(chart.axis_w > 0.0, "the right axis strip is visible");

    let bitmap_w = (chart.css_width * chart.dpr).round().max(1.0) as i32;
    let axis = chart.build_axis_frame(
        80.0,
        |text, _bold| text.len() as f64 * 6.0,
        |text, _bold| text.len() as f64 * 5.0,
    );
    assert_eq!(axis.separators.len(), 1);
    let separator_y = (axis.separators[0] * chart.dpr).round() as i32;

    let mut prims = Vec::new();
    chart.build_axis_primitives_into(&axis, &mut prims);
    let resting = prims
        .iter()
        .filter_map(|p| match p {
            Prim::Rect { rect, .. } if rect.y == separator_y && rect.h == 1 => Some(*rect),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(resting.len(), 1, "one resting separator line");
    assert_eq!(
        resting[0].x, 0,
        "the divider starts at the chart's left edge"
    );
    assert_eq!(
        resting[0].w, bitmap_w,
        "the divider covers the complete bitmap width, price-scale strips included"
    );

    chart.set_separator_hover(Some(0));
    let axis = chart.build_axis_frame(
        80.0,
        |text, _bold| text.len() as f64 * 6.0,
        |text, _bold| text.len() as f64 * 5.0,
    );
    chart.build_axis_primitives_into(&axis, &mut prims);
    let hover = prims
        .iter()
        .find_map(|p| match p {
            Prim::Rect { rect, .. } if rect.h == 9 => Some(*rect),
            _ => None,
        })
        .expect("the hover band");
    assert_eq!(hover.x, 0);
    assert_eq!(hover.w, bitmap_w, "the hover band matches the resting line");
    assert_eq!(hover.y, separator_y - 4);
}

#[test]
fn panning_or_zooming_one_pane_scale_leaves_the_other_panes_untouched() {
    let mut chart = chart_with_indicator_pane();
    let target = PriceScaleTarget::Right;
    chart.set_price_scale_auto_scale_for(0, target, false);
    chart.set_price_scale_auto_scale_for(1, target, false);
    chart.build_frame();

    let main_before = *chart.panes[0].price_scale.price_range().unwrap();
    let main_revision = chart.panes[0].price_scale.revision();
    let main_probe = chart.panes[0].price_scale.price_to_coordinate(150.0, 0.0);
    let lower_before = *chart.panes[1].price_scale.price_range().unwrap();

    // Pan the lower pane's axis with chart-space coordinates inside that pane.
    let inside = chart.panes[1].top + chart.panes[1].height / 2.0;
    chart.price_axis_start_scroll(1, target, inside);
    chart.price_axis_scroll_to(1, target, inside + 25.0);
    chart.price_axis_end_scroll(1, target);
    // ...then zoom it.
    chart.price_axis_wheel_zoom(1, target, inside, 1.0);

    assert_ne!(
        *chart.panes[1].price_scale.price_range().unwrap(),
        lower_before,
        "the dragged pane's own range moved"
    );
    assert_eq!(
        *chart.panes[0].price_scale.price_range().unwrap(),
        main_before,
        "the main pane's range is untouched"
    );
    assert_eq!(
        chart.panes[0].price_scale.revision(),
        main_revision,
        "the main pane's scale state did not change"
    );
    assert_eq!(
        chart.panes[0].price_scale.price_to_coordinate(150.0, 0.0),
        main_probe,
        "the main pane's coordinates do not depend on the other pane's scale"
    );
}

#[test]
fn price_tick_labels_keep_their_full_height_clear_of_pane_dividers() {
    for dpr in [1.0, 1.25, 1.5, 2.0] {
        let mut chart = chart_with_indicator_pane();
        chart.dpr = dpr;
        for offset in 0..50 {
            chart.set_price_scale_visible_range(
                0,
                false,
                80.0 + offset as f64,
                220.0 + offset as f64,
            );
            chart.set_price_scale_visible_range(
                1,
                false,
                -50.0 + offset as f64,
                200.0 + offset as f64,
            );
            let axis = chart.build_axis_frame(
                100.0,
                |text, _| text.len() as f64 * 6.0,
                |text, _| text.len() as f64 * 5.0,
            );
            let half = chart.axis_metrics().axis / 2.0;
            for label in axis.labels.iter().filter(|label| {
                label.background.is_none() && label.midpoint == AxisTextMidpoint::Label
            }) {
                let pane = &chart.panes[chart.pane_index_at_y(label.y)];
                if pane.top > 0.0 {
                    assert!(
                        label.y - half >= pane.top,
                        "{} crosses pane top at {}",
                        label.text,
                        label.y
                    );
                }
                if pane.top + pane.height < chart.pane_h {
                    assert!(
                        label.y + half <= pane.top + pane.height,
                        "{} crosses pane bottom at {}",
                        label.text,
                        label.y
                    );
                }
            }
        }
    }
}

#[test]
fn repeated_divider_resizes_keep_every_pane_scale_local() {
    let mut chart = chart_with_indicator_pane();
    let content_h = chart.pane_h;

    for delta in [60.0, -35.0, 120.0, -200.0, 15.0] {
        chart.drag_pane_separator(0, delta);
        chart.build_frame();
        let axis = chart.build_axis_frame(
            80.0,
            |text, _bold| text.len() as f64 * 6.0,
            |text, _bold| text.len() as f64 * 5.0,
        );
        assert_scales_are_pane_local(&chart);

        let total: f64 = chart.panes.iter().map(|p| p.height).sum();
        assert!(
            (total + PANE_SEPARATOR - content_h).abs() < 1e-6,
            "panes still tile the content area"
        );
        for pane in &chart.panes {
            assert!(pane.height >= 24.0, "the reference 24px minimum holds");
            let range = pane.price_scale.price_range().expect("a live range");
            assert!(
                range.length() > 0.0 && range.min_value().is_finite(),
                "pane keeps a valid independent range across resizes"
            );
            assert!(
                pane.price_scale.internal_height() > 0.0,
                "pane keeps a positive internal height"
            );
        }
        // Ticks and labels resolve inside the pane that owns their scale.
        for tick in &axis.price_ticks {
            let pane = &chart.panes[chart.pane_index_at_y(tick.y)];
            assert!(
                tick.y >= pane.top - 0.5 && tick.y <= pane.top + pane.height + 0.5,
                "tick {} escapes its pane [{}, {}]",
                tick.y,
                pane.top,
                pane.top + pane.height
            );
        }
    }
}

#[test]
fn reset_style_to_defaults_preserves_runtime_view_and_semantic_state() {
    let mut chart = ChartEngine::new(640.0, 400.0, 1.0);
    chart
        .set_series_data(
            0,
            &[1.0, 2.0, 3.0, 4.0, 5.0],
            &[100.0, 101.0, 102.0, 103.0, 104.0],
            &[101.0, 102.0, 103.0, 104.0, 105.0],
            &[99.0, 100.0, 101.0, 102.0, 103.0],
            &[100.5, 101.5, 102.5, 103.5, 104.5],
        )
        .unwrap();
    chart.set_theme(ChartTheme::Light);
    chart
        .apply_options(
            r##"{
                "layout":{"background":{"color":"#123456"},"fontSize":20},
                "grid":{"vertLines":{"visible":false,"color":"#abcdef"}},
                "crosshair":{"vertLine":{"color":"#abcdef","width":4}},
                "rightPriceScale":{"borderColor":"#abcdef","textColor":"#abcdef"},
                "timeScale":{"borderColor":"#abcdef"},
                "watermark":{"visible":true,"text":"KEEP","color":"#abcdef","fontSize":70}
            }"##,
        )
        .unwrap();

    chart.set_series_visible(0, false);
    assert!(chart.series_apply_options_json(
        0,
        r##"{
            "color":"#ff00ff",
            "up_color":"#00ff00",
            "line_width":7,
            "line_style":2,
            "price_line_color":"#ff00ff",
            "title":"Primary",
            "title_visible":false,
            "countdown_visible":false
        }"##,
    ));
    assert!(
        chart.series_apply_price_format_json(
            0,
            r#"{"type":"price","precision":4,"min_move":0.0001}"#,
        )
    );

    add_pane_study(&mut chart, 2).expect("valid study");
    let rsi = chart.indicators.last().unwrap().outputs[1];
    assert!(chart.set_series_threshold_region(
        rsi,
        Some(SeriesThresholdRegion {
            lower: 30.0,
            upper: 70.0
        })
    ));
    assert!(chart.series_apply_options_json(
        rsi,
        r##"{
            "color":"#ff0000",
            "line_width":9,
            "countdown_visible":true,
            "title":"Custom RSI",
            "title_visible":false
        }"##,
    ));

    let feature = chart.add_feature_series(
        FeatureSeriesKind::PrettyHistogram,
        FeatureSeriesOptionsPatch {
            color: Some(Color::rgb(1, 2, 3)),
            line_width: Some(8.0),
            base_price: Some(42.0),
            width_percent: Some(37.0),
            low_value: Some(-10.0),
            high_value: Some(250.0),
            ..FeatureSeriesOptionsPatch::default()
        },
    );

    let mut footprint_options = FootprintSeriesOptions::default();
    footprint_options.aggregation.tick_size = 0.5;
    footprint_options.visual.cell_mode = FootprintCellMode::DeltaProfile;
    footprint_options.visual.font_size = 19.0;
    footprint_options.visual.text_color = Some(Color::rgb(1, 2, 3));
    footprint_options.visual.show_bar_summary = false;
    let footprint = chart
        .add_footprint_series(footprint_options)
        .expect("valid footprint options");

    let drawing = chart
        .add_drawing(
            DrawingKind::TrendLine,
            0,
            vec![
                DrawingPoint {
                    logical: 0.0,
                    price: 100.0,
                },
                DrawingPoint {
                    logical: 3.0,
                    price: 103.0,
                },
            ],
            Some(r##"{"color":"#ff0000","width":4}"##),
        )
        .expect("valid drawing");
    let drawing_before = chart.drawing_options_json(drawing).unwrap();

    let named = chart
        .add_price_scale(0, "custom", PriceScaleSide::Left, Some(0), true)
        .unwrap();
    assert!(chart.price_scale_apply_options_json(
        0,
        named,
        r##"{
            "mode":1,
            "auto_scale":false,
            "invert_scale":true,
            "scale_margins":{"top":0.3,"bottom":0.2},
            "align_labels":false,
            "ticks_visible":true,
            "entire_text_only":true,
            "minimum_width":91,
            "text_color":"#ff0000",
            "bold_round_labels":false
        }"##,
    ));
    chart.set_price_scale_visible_range_for(0, named, 90.0, 110.0);
    let named_range = chart
        .price_scale_visible_range_for(0, named)
        .expect("named range");

    chart.time_scale.set_width(640.0);
    chart.set_bar_spacing(17.0);
    chart.set_right_offset(4.25);

    let panes_before = chart.panes.len();
    let indicators_before = chart.indicators.len();
    let data_before = chart.series_data(0);

    chart.reset_style_to_defaults();

    assert_eq!(chart.bar_spacing(), 17.0);
    assert_eq!(chart.right_offset(), 4.25);
    assert_eq!(chart.panes.len(), panes_before);
    assert_eq!(chart.indicators.len(), indicators_before);
    assert_eq!(chart.drawings().len(), 1);
    assert_eq!(
        chart.drawing_options_json(drawing).as_deref(),
        Some(drawing_before.as_str())
    );
    assert_eq!(chart.series_data(0), data_before);

    let options = chart.options.get();
    assert_eq!(
        options.layout.background.color,
        charts_core::style::LIGHT_SURFACE_PRIMARY_CSS
    );
    assert_eq!(options.layout.font_size, 12.0);
    assert!(!options.grid.vert_lines.visible);
    assert_eq!(
        options.grid.vert_lines.color,
        charts_core::style::LIGHT_GRID_LINE_CSS
    );
    assert!(options.watermark.visible);
    assert_eq!(options.watermark.text, "KEEP");
    assert_eq!(options.watermark.color, "rgba(0, 0, 0, 0)");
    assert_eq!(options.watermark.font_size, 48.0);
    assert_eq!(options.right_price_scale.text_color, None);

    let primary: serde_json::Value =
        serde_json::from_str(&chart.series_options_json(0).unwrap()).unwrap();
    assert_eq!(primary["up_color"], "");
    assert_eq!(primary["line_width"], crate::frame::LINE_WIDTH);
    assert_eq!(primary["line_style"], 0);
    assert_eq!(primary["price_line_color"], "");
    assert_eq!(primary["title"], "Primary");
    assert_eq!(primary["visible"], false);
    assert_eq!(primary["price_format"]["precision"], 4);
    assert_eq!(primary["price_format"]["min_move"], 0.0001);
    assert_eq!(primary["countdown_visible"], false);

    let rsi_entry = chart.series_entry(rsi).unwrap();
    assert_eq!(rsi_entry.line_color, None);
    assert_eq!(rsi_entry.line_width, Some(1.0));
    assert!(!rsi_entry.countdown_visible);
    assert_eq!(rsi_entry.title, "Custom RSI");
    assert!(rsi_entry.title_visible);
    assert_eq!(
        rsi_entry.threshold_region,
        Some(SeriesThresholdRegion {
            lower: 30.0,
            upper: 70.0
        })
    );

    let feature_options: serde_json::Value =
        serde_json::from_str(&chart.feature_series_options_json(feature).unwrap()).unwrap();
    assert_eq!(feature_options["line_width"], 2.0);
    assert_ne!(feature_options["color"], "rgb(1, 2, 3)");
    assert_eq!(feature_options["base_price"], 42.0);
    assert_eq!(feature_options["width_percent"], 37.0);
    assert_eq!(feature_options["low_value"], -10.0);
    assert_eq!(feature_options["high_value"], 250.0);

    let footprint_options = chart.footprint_series_options(footprint).unwrap();
    assert_eq!(footprint_options.aggregation.tick_size, 0.5);
    assert_eq!(
        footprint_options.visual.cell_mode,
        FootprintCellMode::DeltaProfile
    );
    assert!(!footprint_options.visual.show_bar_summary);
    assert_eq!(
        footprint_options.visual.font_size,
        FootprintVisualOptions::default().font_size
    );
    assert_eq!(footprint_options.visual.text_color, None);
    assert_eq!(
        footprint_options.visual.bid_color,
        FootprintVisualOptions::default().bid_color
    );
    assert_eq!(
        chart.series_entry(footprint).unwrap().price_format.min_move,
        0.5
    );

    let named_options: serde_json::Value = serde_json::from_str(
        &chart
            .price_scale_options_json(0, named)
            .expect("named scale options"),
    )
    .unwrap();
    assert_eq!(named_options["mode"], 1);
    assert_eq!(named_options["auto_scale"], false);
    assert_eq!(named_options["invert_scale"], true);
    assert_eq!(named_options["scale_margins"]["top"], 0.3);
    assert_eq!(named_options["scale_margins"]["bottom"], 0.2);
    assert_eq!(named_options["align_labels"], false);
    assert_eq!(named_options["entire_text_only"], true);
    assert_eq!(named_options["minimum_width"], 91.0);
    assert_eq!(named_options["ticks_visible"], false);
    assert_eq!(named_options["text_color"], serde_json::Value::Null);
    assert_eq!(named_options["bold_round_labels"], true);
    assert_eq!(
        chart.price_scale_visible_range_for(0, named),
        Some(named_range)
    );
}

#[test]
fn two_indicator_panes_and_a_named_pane_scale_stay_independent() {
    let mut chart = chart_with_indicator_pane();
    let extra = chart.add_series(SeriesKind::Line);
    chart.set_series_pane(extra, 2, Some(1.0));
    let times: Vec<f64> = (1..=40).map(|i| i as f64).collect();
    let values: Vec<f64> = (0..40).map(|i| -50.0 - i as f64).collect();
    chart
        .set_series_data(extra, &times, &values, &values, &values, &values)
        .unwrap();
    let named = chart
        .add_price_scale(1, "indicator-left", PriceScaleSide::Left, None, true)
        .expect("a named pane scale");
    let named_series = chart.add_series(SeriesKind::Line);
    chart.set_series_pane(named_series, 1, Some(1.0));
    let named_values: Vec<f64> = (0..40).map(|i| 1000.0 + i as f64 * 3.0).collect();
    chart
        .set_series_data(
            named_series,
            &times,
            &named_values,
            &named_values,
            &named_values,
            &named_values,
        )
        .unwrap();
    chart.set_series_price_scale(named_series, named);
    chart.recompute_layout_with_measure(
        true,
        |text, _bold| text.len() as f64 * 6.0,
        |text, _bold| text.len() as f64 * 5.0,
    );
    chart.build_frame();

    assert_eq!(chart.panes.len(), 3);
    assert_scales_are_pane_local(&chart);
    for (pi, pane) in chart.panes.iter().enumerate() {
        for entry in &pane.named_scales {
            assert_eq!(entry.scale.height(), pane.height, "pane {pi} named height");
            assert_eq!(
                entry.scale.pane_offset(),
                pane.top,
                "pane {pi} named offset"
            );
        }
    }

    // The named scale inside the indicator pane round-trips against its own pane, not the chart.
    let pane = &chart.panes[1];
    let scale = pane.scale(named).expect("the named scale");
    let range = *scale.price_range().expect("an autoscaled range");
    let y = scale.price_to_coordinate(range.max_value(), 0.0);
    assert!(
        y >= pane.top - 1.0 && y <= pane.top + pane.height + 1.0,
        "named scale coordinate {y} escapes its pane"
    );
    assert!((scale.coordinate_to_price(y, 0.0) - range.max_value()).abs() < 1e-6);

    // Each pane's main scale keeps its own disjoint range.
    let ranges: Vec<_> = chart
        .panes
        .iter()
        .map(|p| *p.price_scale.price_range().unwrap())
        .collect();
    assert!(ranges[0].min_value() > ranges[1].max_value());
    assert!(ranges[1].min_value() > ranges[2].max_value());
}

#[test]
fn batch_and_single_updates_are_semantically_identical_for_every_indicator() {
    let kinds = all_engine_indicator_kinds();
    for kind in kinds {
        let setup = || {
            let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
            let volume = chart.add_series(SeriesKind::Histogram);
            let times = (0..40)
                .map(|index| index as f64 * 3_600.0)
                .collect::<Vec<_>>();
            let mut close = (0..40)
                .map(|index| 90.0 + index as f64 * 0.4)
                .collect::<Vec<_>>();
            let mut high = close.iter().map(|value| value + 2.0).collect::<Vec<_>>();
            let mut low = close.iter().map(|value| value - 1.0).collect::<Vec<_>>();
            close[20] = f64::NAN;
            high[20] = f64::NAN;
            low[20] = f64::NAN;
            let volumes = (0..40).map(|index| (index % 7) as f64).collect::<Vec<_>>();
            chart
                .set_series_data(0, &times, &close, &high, &low, &close)
                .unwrap();
            chart
                .set_series_data(volume, &times, &volumes, &volumes, &volumes, &volumes)
                .unwrap();
            add_test_indicator(&mut chart, &kind, Some(volume));
            chart
        };
        let mut singles = setup();
        let mut batch = setup();
        let rows = [
            (41.0 * 3_600.0, [106.0, 108.0, 105.0, 107.0]),
            (10.0 * 3_600.0, [95.0, 99.0, 94.0, 98.0]),
            (f64::NAN, [1.0; 4]),
            (10.0 * 3_600.0, [96.0, 100.0, 95.0, 99.0]),
            (42.0 * 3_600.0, [f64::NAN; 4]),
            (43.0 * 3_600.0, [107.0, 109.0, 106.0, 108.0]),
        ];
        for (time, values) in rows {
            singles.update_series_bar(0, time, values);
        }
        assert_eq!(batch.update_series_bars(0, rows), 5);

        assert_eq!(
            singles.data.time_points_generation(),
            batch.data.time_points_generation()
        );
        assert_eq!(singles.data.merged_times(), batch.data.merged_times());
        assert_eq!(singles.series_order(), batch.series_order());
        for &series in singles.series_order() {
            let single = singles.data.series_data(series).unwrap();
            let batched = batch.data.series_data(series).unwrap();
            assert_eq!(single.0, batched.0);
            for (single_column, batched_column) in single.1.iter().zip(batched.1.iter()) {
                assert_eq!(single_column.len(), batched_column.len());
                for (&single_value, &batched_value) in
                    single_column.iter().zip(batched_column.iter())
                {
                    assert!(
                        single_value == batched_value
                            || (single_value.is_nan() && batched_value.is_nan()),
                        "{kind:?} output {series}: {single_value} != {batched_value}"
                    );
                }
            }
        }

        singles.time_scale.set_width(800.0);
        batch.time_scale.set_width(800.0);
        singles.fit_content();
        batch.fit_content();
        assert_eq!(
            singles.tick_marks.build(6.0, 50.0),
            batch.tick_marks.build(6.0, 50.0)
        );
        assert_eq!(singles.build_frame(), batch.build_frame());
        for (single, batched) in singles.panes.iter().zip(&batch.panes) {
            assert_eq!(
                single.price_scale.price_range(),
                batched.price_scale.price_range()
            );
        }
    }
}

#[test]
fn every_indicator_binding_matches_fresh_engine_on_flat_runs_after_large_moves() {
    // Large $1M and $100 moves followed by exact flat runs (one straddling the 1,024-row
    // checkpoint), $1M prices with 1e-7 moves, near-flat and alternating runs, single- and
    // multi-row gaps. Half-ranges are dyadic so flat closes keep exactly flat midpoints while
    // the range and volume change on every row; a running window sum leaves residue here.
    const N: usize = 1_100;
    let mut seed = 0x9e37_79b9_u64;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    let mut close = 1e6;
    let mut bars = Vec::with_capacity(N + 3);
    let mut volumes = Vec::with_capacity(N + 3);
    for row in 0..N + 3 {
        let unit = (next() >> 11) as f64 / (1_u64 << 53) as f64 * 2.0 - 1.0;
        let tick = (next() % 11) as f64 - 5.0;
        close = match row {
            0..150 => close + unit * 5_000.0,
            300..450 => 1e6 + tick * 1e-7,
            450..600 => (if row == 450 { 100.0 } else { close } + unit * 5.0).max(25.0),
            600..750 => 100.0 + tick * 1e-8,
            750..900 => 100.0 + if row % 2 == 0 { 1.0 } else { -1.0 },
            900..960 => (if row == 900 { 1e6 } else { close }) + unit * 5_000.0,
            _ => close,
        };
        let half = 0.25
            * (1 + next()
                % match row {
                    0..150 | 900..960 => 3_600,
                    450..600 => 40,
                    _ => 8,
                }) as f64;
        bars.push([close, close + half, close - half, close]);
        volumes.push(if row % 29 == 0 {
            0.0
        } else if next() % 50 == 0 {
            1e6
        } else {
            (1 + next() % 1_000) as f64
        });
    }
    for row in [200, 640, 641, 1_019, 1_020, 1_021, 1_022, 1_023, 1_060] {
        bars[row] = [f64::NAN; 4];
    }
    let times = (0..N + 3)
        .map(|row| row as f64 * 3_600.0)
        .collect::<Vec<_>>();
    let column = |rows: usize, index: usize| bars[..rows].iter().map(|bar| bar[index]).collect();
    let install = |rows: usize, kind: &IndicatorKind| {
        let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
        let volume = chart.add_series(SeriesKind::Histogram);
        let [open, high, low, close]: [Vec<f64>; 4] =
            std::array::from_fn(|index| column(rows, index));
        chart
            .set_series_data(0, &times[..rows], &open, &high, &low, &close)
            .unwrap();
        let v = &volumes[..rows];
        chart
            .set_series_data(volume, &times[..rows], v, v, v, v)
            .unwrap();
        let outputs = add_test_indicator(&mut chart, kind, Some(volume));
        (chart, volume, outputs)
    };
    for kind in all_engine_indicator_kinds() {
        let (mut chart, volume, outputs) = install(N, &kind);
        for rows in N + 1..=N + 3 {
            let row = rows - 1;
            assert!(
                chart.update_series_bar(0, times[row], bars[row]),
                "{kind:?}"
            );
            assert!(
                chart.update_series_bar(volume, times[row], [volumes[row]; 4]),
                "{kind:?}"
            );
            let (fresh, _, expected) = install(rows, &kind);
            for (&id, &reference) in outputs.iter().zip(&expected) {
                let (_, actual) = chart.data.series_data(id).unwrap();
                let (_, wanted) = fresh.data.series_data(reference).unwrap();
                assert_eq!(actual[3].len(), wanted[3].len(), "{kind:?} rows {rows}");
                for (index, (&a, &b)) in actual[3].iter().zip(wanted[3]).enumerate() {
                    assert!(
                        (a.is_nan() && b.is_nan())
                            || (a - b).abs() <= 1e-12_f64.max(1e-9 * b.abs()),
                        "{kind:?} rows {rows} output {id} point {index}: binding {a:e} != fresh {b:e}"
                    );
                }
            }
        }
    }
}

#[test]
fn every_indicator_engine_path_matches_fresh_engine_on_gap_mutations() {
    let kinds = all_engine_indicator_kinds();
    assert_eq!(
        kinds.len(),
        IndicatorKind::BUILT_INS.len() + 2,
        "every catalog study plus the second Volume mode and a session calendar"
    );
    // Rebuild each kind in a *different* engine, not merely via the dense
    // formula used by assert_indicator_binding_matches_full.
    for kind in kinds {
        let mut times = (0..1050)
            .map(|row| row as f64 * 3_600.0)
            .collect::<Vec<_>>();
        let mut close = (0..1050)
            .map(|row| 90.0 + row as f64 * 0.05 + (row as f64 * 0.37).sin() * 2.0)
            .collect::<Vec<_>>();
        for row in [30, 75, 76, 1023, 1024, 1025] {
            close[row] = f64::NAN;
        }
        let ohlc = |value: f64| {
            if value.is_finite() {
                [value - 0.35, value + 1.4, value - 1.2, value]
            } else {
                [f64::NAN; 4]
            }
        };
        let open = close.iter().map(|&v| ohlc(v)[0]).collect::<Vec<_>>();
        let high = close.iter().map(|&v| ohlc(v)[1]).collect::<Vec<_>>();
        let low = close.iter().map(|&v| ohlc(v)[2]).collect::<Vec<_>>();
        let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
        let volume = chart.add_series(SeriesKind::Histogram);
        let volumes = (0..1053)
            .map(|row| (row % 7 + 1) as f64)
            .collect::<Vec<_>>();
        chart
            .set_series_data(0, &times, &open, &high, &low, &close)
            .unwrap();
        chart
            .set_series_data(
                volume,
                &times,
                &volumes[..times.len()],
                &volumes[..times.len()],
                &volumes[..times.len()],
                &volumes[..times.len()],
            )
            .unwrap();
        let outputs = add_test_indicator(&mut chart, &kind, Some(volume));
        assert!(!outputs.is_empty(), "{kind:?}");
        let verify = |chart: &ChartEngine, times: &[f64], close: &[f64], stage: &str| {
            let open = close.iter().map(|&v| ohlc(v)[0]).collect::<Vec<_>>();
            let high = close.iter().map(|&v| ohlc(v)[1]).collect::<Vec<_>>();
            let low = close.iter().map(|&v| ohlc(v)[2]).collect::<Vec<_>>();
            let mut fresh = ChartEngine::new(800.0, 500.0, 1.0);
            let fresh_volume = fresh.add_series(SeriesKind::Histogram);
            fresh
                .set_series_data(0, times, &open, &high, &low, close)
                .unwrap();
            fresh
                .set_series_data(
                    fresh_volume,
                    times,
                    &volumes[..times.len()],
                    &volumes[..times.len()],
                    &volumes[..times.len()],
                    &volumes[..times.len()],
                )
                .unwrap();
            let expected = add_test_indicator(&mut fresh, &kind, Some(fresh_volume));
            assert_eq!(outputs.len(), expected.len(), "{kind:?} {stage}");
            for (&id, &reference) in outputs.iter().zip(&expected) {
                let (actual_times, actual) = chart.data.series_data(id).unwrap();
                let (expected_times, expected_values) = fresh.data.series_data(reference).unwrap();
                assert_eq!(actual_times, expected_times, "{kind:?} {stage}");
                assert_eq!(
                    actual[3].len(),
                    expected_values[3].len(),
                    "{kind:?} {stage}"
                );
                for (row, (&a, &b)) in actual[3].iter().zip(expected_values[3]).enumerate() {
                    assert!(
                        (a.is_nan() && b.is_nan()) || (a - b).abs() <= 1e-9 * b.abs().max(1.0),
                        "{kind:?} {stage} output {id} row {row}: {a:?} != {b:?}"
                    );
                }
            }
        };
        verify(&chart, &times, &close, "initial");
        for (row, value) in [
            (1050, 139.0),    // one-row append
            (1051, f64::NAN), // append a gap
            (1052, 140.0),    // cross the gap one row at a time
        ] {
            times.push(row as f64 * 3_600.0);
            close.push(value);
            assert!(
                chart.update_series_bar(0, times[row], ohlc(value)),
                "{kind:?} append row {row}"
            );
            assert!(
                chart.update_series_bar(volume, times[row], [volumes[row]; 4]),
                "{kind:?} volume append row {row}"
            );
            verify(&chart, &times, &close, "single append");
        }
        for (row, value, stage) in [
            (1052, f64::NAN, "tip becomes whitespace"),
            (1052, 140.0, "tip filled"),
            (1030, f64::NAN, "historical gap created"),
            (1030, 145.0, "historical gap filled"),
            (1024, 143.0, "checkpoint gap filled"),
            (1024, f64::NAN, "checkpoint gap restored"),
        ] {
            close[row] = value;
            assert!(
                chart.update_series_bar(0, times[row], ohlc(value)),
                "{kind:?} {stage}"
            );
            verify(&chart, &times, &close, stage);
        }
    }
}

#[test]
fn every_indicator_engine_path_matches_full_recomputation() {
    let kinds = all_engine_indicator_kinds();
    for kind in kinds {
        let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
        let volume = chart.add_series(SeriesKind::Histogram);
        let times = (0..40)
            .map(|index| index as f64 * 3_600.0)
            .collect::<Vec<_>>();
        let close = (0..40)
            .map(|index| 90.0 + index as f64 * 0.4)
            .collect::<Vec<_>>();
        let high = close.iter().map(|value| value + 2.0).collect::<Vec<_>>();
        let low = close.iter().map(|value| value - 1.0).collect::<Vec<_>>();
        let volumes = (0..40).map(|index| (index % 7) as f64).collect::<Vec<_>>();
        chart
            .set_series_data(0, &times, &close, &high, &low, &close)
            .unwrap();
        chart
            .set_series_data(volume, &times, &volumes, &volumes, &volumes, &volumes)
            .unwrap();
        let outputs = add_test_indicator(&mut chart, &kind, Some(volume));
        let binding = chart.indicators.len() - 1;
        assert_indicator_binding_matches_full(&chart, binding);

        chart.update_series_bar(0, 40.0 * 3_600.0, [106.0, 108.0, 105.0, 107.0]);
        assert_indicator_binding_matches_full(&chart, binding);

        let batch_times = (41..46).map(|index| index * 3_600).collect::<Vec<_>>();
        let batch_close = (41..46)
            .map(|index| 90.0 + index as f64 * 0.4)
            .collect::<Vec<_>>();
        let batch_high = batch_close
            .iter()
            .map(|value| value + 2.0)
            .collect::<Vec<_>>();
        let batch_low = batch_close
            .iter()
            .map(|value| value - 1.0)
            .collect::<Vec<_>>();
        chart.update_series_bars_sanitized(
            0,
            batch_times,
            batch_close.clone(),
            batch_high,
            batch_low,
            batch_close,
        );
        assert_indicator_binding_matches_full(&chart, binding);

        for replacement in 0..1_000 {
            let close = 111.0 + replacement as f64 * 0.001;
            chart.update_series_bar(0, 45.0 * 3_600.0, [close, close + 1.0, close - 1.0, close]);
        }
        assert_indicator_binding_matches_full(&chart, binding);

        chart.update_series_bar(0, 17.0 * 3_600.0, [99.0, 102.0, 97.0, 100.0]);
        assert_indicator_binding_matches_full(&chart, binding);
        chart.update_series_bar(0, 17.5 * 3_600.0, [98.0, 101.0, 96.0, 99.0]);
        assert_indicator_binding_matches_full(&chart, binding);

        chart.series_pop(0, 7).unwrap();
        assert_indicator_binding_matches_full(&chart, binding);

        let replacement_times = (0..31)
            .map(|index| 86_400.0 + index as f64 * 1_800.0)
            .collect::<Vec<_>>();
        let replacement = (0..31)
            .map(|index| 70.0 + index as f64 * 0.75)
            .collect::<Vec<_>>();
        let replacement_high = replacement
            .iter()
            .map(|value| value + 3.0)
            .collect::<Vec<_>>();
        let replacement_low = replacement
            .iter()
            .map(|value| value - 2.0)
            .collect::<Vec<_>>();
        chart
            .set_series_data(
                0,
                &replacement_times,
                &replacement,
                &replacement_high,
                &replacement_low,
                &replacement,
            )
            .unwrap();
        assert_indicator_binding_matches_full(&chart, binding);

        assert!(chart.remove_series(0));
        assert!(
            outputs
                .iter()
                .all(|&output| chart.series_kind(output).is_none())
        );
        assert!(chart.indicators.is_empty());
    }
}

#[test]
fn every_scalar_engine_binding_keeps_gap_rows_blank_after_repair() {
    for kind in all_engine_indicator_kinds() {
        let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
        let volume_id = chart.add_series(SeriesKind::Histogram);
        let n = 1100;
        let times = (0..n).map(|row| row as f64 * 3_600.0).collect::<Vec<_>>();
        let mut close = (0..n)
            .map(|row| 100.0 + row as f64 * 0.04 + (row as f64 * 0.43).sin() * 2.0)
            .collect::<Vec<_>>();
        let mut high = close.iter().map(|v| v + 1.0).collect::<Vec<_>>();
        let mut low = close.iter().map(|v| v - 1.0).collect::<Vec<_>>();
        let volumes = (0..n).map(|row| (row % 11 + 1) as f64).collect::<Vec<_>>();
        for row in (70..72).chain(1023..1026) {
            close[row] = f64::NAN;
            high[row] = f64::NAN;
            low[row] = f64::NAN;
        }
        chart
            .set_series_data(0, &times, &close, &high, &low, &close)
            .unwrap();
        chart
            .set_series_data(volume_id, &times, &volumes, &volumes, &volumes, &volumes)
            .unwrap();
        let outputs = add_test_indicator(&mut chart, &kind, Some(volume_id));
        assert!(!outputs.is_empty(), "{kind:?}");
        let binding = chart.indicators.len() - 1;
        let check = |chart: &ChartEngine, gaps: &[usize]| {
            assert_indicator_binding_matches_full(chart, binding);
            for &output in &outputs {
                let (output_times, values) = chart.data.series_data(output).unwrap();
                // A zero VWAP multiplier leaves both band outputs empty.
                if output_times.is_empty() {
                    continue;
                }
                for &row in gaps {
                    let pos = output_times
                        .iter()
                        .position(|&time| time == times[row] as i64)
                        .expect("interior gap time remains aligned");
                    assert!(values[3][pos].is_nan(), "{kind:?} gap row {row}");
                }
            }
        };
        check(&chart, &[70, 71, 1023, 1024, 1025]);
        chart.update_series_bar(0, times[1024], [149.0, 150.0, 148.0, 149.0]);
        check(&chart, &[70, 71, 1023, 1025]);
        chart.update_series_bar(0, times[1010], [f64::NAN; 4]);
        check(&chart, &[70, 71, 1010, 1023, 1025]);
        chart.update_series_bar(0, times[1010], [148.0, 149.0, 147.0, 148.0]);
        check(&chart, &[70, 71, 1023, 1025]);
    }
}

#[test]
fn every_scalar_indicator_trims_leading_whitespace_and_repairs_before_its_start() {
    for kind in all_engine_indicator_kinds() {
        let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
        let volume = chart.add_series(SeriesKind::Histogram);
        let times = (0..80).map(|i| i as f64 * 60.0).collect::<Vec<_>>();
        let mut values = (0..80).map(|i| 100.0 + i as f64).collect::<Vec<_>>();
        let volumes = (0..80).map(|i| 10.0 + i as f64).collect::<Vec<_>>();
        values[..3].fill(f64::NAN);
        values[35] = f64::NAN;
        chart
            .set_series_data(0, &times, &values, &values, &values, &values)
            .unwrap();
        chart
            .set_series_data(volume, &times, &volumes, &volumes, &volumes, &volumes)
            .unwrap();
        let outputs = add_test_indicator(&mut chart, &kind, Some(volume));
        let binding = chart.indicators.len() - 1;
        let mut without_leading = ChartEngine::new(800.0, 500.0, 1.0);
        let volume_without_leading = without_leading.add_series(SeriesKind::Histogram);
        without_leading
            .set_series_data(
                0,
                &times[3..],
                &values[3..],
                &values[3..],
                &values[3..],
                &values[3..],
            )
            .unwrap();
        without_leading
            .set_series_data(
                volume_without_leading,
                &times[3..],
                &volumes[3..],
                &volumes[3..],
                &volumes[3..],
                &volumes[3..],
            )
            .unwrap();
        let oracle = add_test_indicator(&mut without_leading, &kind, Some(volume_without_leading));
        for (&actual, &expected) in outputs.iter().zip(&oracle) {
            let (actual_times, actual_values) = chart.data.series_data(actual).unwrap();
            let (expected_times, expected_values) =
                without_leading.data.series_data(expected).unwrap();
            assert_eq!(actual_times, expected_times, "{kind:?}");
            for (&a, &b) in actual_values[3].iter().zip(expected_values[3]) {
                assert!(
                    (a.is_nan() && b.is_nan()) || (a - b).abs() < 1e-9,
                    "{kind:?}: {a} != {b}"
                );
            }
        }
        let check = |chart: &ChartEngine| {
            assert_indicator_binding_matches_full(chart, binding);
            for &id in &outputs {
                let (_, columns) = chart.data.series_data(id).unwrap();
                assert!(columns[3].first().is_none_or(|v| !v.is_nan()), "{kind:?}");
            }
        };
        check(&chart);
        for (row, value) in [(0, 101.0), (1, 102.0), (3, f64::NAN), (4, 105.0)] {
            assert!(
                chart.update_series_bar(0, times[row], [value; 4]),
                "{kind:?}"
            );
            check(&chart);
        }
    }
}

#[test]
fn engine_live_updates_with_every_kind_attached_do_bounded_work_and_match_a_fresh_engine() {
    let mut work = Vec::new();
    for rows in [4_096, 65_536] {
        let mut fixture = LiveIndicatorFixture::new(rows);
        let row = rows;
        fixture.write(row, LiveIndicatorFixture::bar(row), 333.0);
        let append = fixture.work();
        let [open, high, low, close] = LiveIndicatorFixture::bar(row);
        fixture.write(row, [open, high + 0.75, low - 0.5, close + 0.25], 444.0);
        let replace = fixture.work();
        work.push((rows, append, replace));
        if rows == 4_096 {
            fixture.assert_matches_fresh_engine("live tip");
            // A historical volume sample at a timestamp the sparse series did not have shifts
            // every later sparse volume row; the aligned rows before it must stay unchanged.
            fixture.write(rows - 7, LiveIndicatorFixture::bar(rows - 7), 555.0);
            fixture.assert_matches_fresh_engine("historical sparse volume insert");
        }
    }
    let (_, small_append, small_replace) = work[0];
    let (_, large_append, large_replace) = work[1];
    assert_eq!(
        (small_append.0, small_replace.0),
        (large_append.0, large_replace.0),
        "indicator source rows read per live update grow with history: {work:?}"
    );
    assert!(
        large_append.1 <= 16 && large_replace.1 <= 16,
        "an output series was rewritten beyond its tail: {work:?}"
    );
}

#[test]
fn e01_bulk_history_prepend_upsert_whitespace_deletion_and_validation() {
    let mut engine = ChartEngine::new(800.0, 400.0, 1.0);
    let series = engine.add_series(SeriesKind::Candlestick);

    // Seed 5 bars at t = 100, 160, 220, 280, 340.
    let seed_t = [100.0, 160.0, 220.0, 280.0, 340.0];
    let seed_o = [10.0, 11.0, 12.0, 13.0, 14.0];
    let seed_h = [12.0, 13.0, 14.0, 15.0, 16.0];
    let seed_l = [9.0, 10.0, 11.0, 12.0, 13.0];
    let seed_c = [11.0, 12.0, 13.0, 14.0, 15.0];
    engine
        .set_series_data(series, &seed_t, &seed_o, &seed_h, &seed_l, &seed_c)
        .unwrap();

    // 1. Tail append + replace-last keeps the O(1) fast path (reindex_count == 0).
    let tail = engine
        .merge_series_history(
            series,
            &[340.0, 400.0],
            &[14.5, 15.0],
            &[16.5, 17.0],
            &[13.5, 14.0],
            &[15.5, 16.0],
            None,
        )
        .unwrap();
    assert!(tail.changed);
    assert_eq!(tail.reindex_count, 0);
    assert_eq!(tail.inserted, 1);
    assert_eq!(tail.updated, 1);
    assert_eq!(tail.deleted, 0);
    assert_eq!(tail.changed_start_time, Some(340));
    assert_eq!(tail.changed_end_time, Some(400));
    assert_eq!(tail.total_rows, 6);
    assert!(tail.diagnostics.is_none());

    // 2. Half-open interval replacement [160, 340):
    //    - 160 omitted inside [160, 340) -> DELETED
    //    - 220 explicit all-NaN -> WHITESPACE kept
    //    - 280 duplicated twice in batch -> last-wins UPDATED
    //    - 340 is at the exclusive upper bound -> OMITTED outside [160, 340) -> PRESERVED
    //    - 40 prepended before 100 -> INSERTED
    let merge = engine
        .merge_series_history(
            series,
            &[280.0, 40.0, 220.0, 280.0],
            &[99.0, 8.0, f64::NAN, 13.25],
            &[100.0, 9.0, f64::NAN, 15.75],
            &[98.0, 7.0, f64::NAN, 12.75],
            &[99.5, 8.5, f64::NAN, 14.25],
            Some((160.0, 340.0)),
        )
        .unwrap();
    assert!(merge.changed);
    assert_eq!(merge.reindex_count, 1);
    assert_eq!(merge.inserted, 1);
    assert_eq!(merge.updated, 2);
    assert_eq!(merge.deleted, 1);
    assert_eq!(merge.whitespace, 1);
    assert_eq!(merge.changed_start_time, Some(40));
    assert_eq!(merge.changed_end_time, Some(280));
    assert_eq!(merge.total_rows, 6);
    let diag = merge
        .diagnostics
        .expect("reordered + duplicate diagnostics");
    assert_eq!(diag.status, "accepted_with_diagnostics");
    assert!(diag.reordered);
    assert_eq!(diag.deduplicated, 1);

    let (times, cols) = engine.data.series_data(series).unwrap();
    assert_eq!(times, &[40, 100, 220, 280, 340, 400]);
    assert!(cols[3][2].is_nan(), "220 must remain explicit whitespace");
    assert_eq!(cols[3][3], 14.25, "last-wins duplicate at 280");
    assert_eq!(cols[3][4], 15.5, "340 at exclusive end must stay intact");

    // 3. In-place value correction (no inserts or deletes) skips reindex (reindex_count == 0)
    //    and invalidates autoscale min/max caches.
    let before_frame = engine.build_frame();
    let _ = before_frame;
    let fix = engine
        .merge_series_history(series, &[100.0], &[10.0], &[500.0], &[1.0], &[250.0], None)
        .unwrap();
    assert!(fix.changed);
    assert_eq!(fix.reindex_count, 0);
    assert_eq!(fix.inserted, 0);
    assert_eq!(fix.updated, 1);
    assert_eq!(fix.deleted, 0);
    let mm = engine
        .data
        .min_max_on_range_cached(series, 0, 5, &[PlotValueIndex::High, PlotValueIndex::Low])
        .unwrap();
    assert_eq!(mm.max, 500.0);
    assert_eq!(mm.min, 1.0);

    // 4. Atomic rejections leave series state completely intact.
    let snapshot_times = engine.data.series_data(series).unwrap().0.to_vec();
    let snapshot_close = engine.data.series_data(series).unwrap().1[3].to_vec();

    // Length mismatch
    assert!(matches!(
        engine.merge_series_history(
            series,
            &[100.0, 200.0],
            &[1.0],
            &[1.0],
            &[1.0],
            &[1.0],
            None
        ),
        Err(charts_core::model::data_validation::ValidationError::LengthMismatch { .. })
    ));
    // Reversed replace_range
    assert!(matches!(
        engine.merge_series_history(series, &[], &[], &[], &[], &[], Some((300.0, 200.0))),
        Err(charts_core::model::data_validation::ValidationError::ReversedRange { .. })
    ));
    // Millisecond timestamp in replace_range
    assert!(matches!(
        engine.merge_series_history(
            series,
            &[],
            &[],
            &[],
            &[],
            &[],
            Some((1_700_000_000_000.0, 1_700_000_060_000.0)),
        ),
        Err(charts_core::model::data_validation::ValidationError::InvalidRangeBound { .. })
    ));
    // All-invalid values batch must not even execute replace_range deletion
    let rejected = engine
        .merge_series_history(
            series,
            &[280.0],
            &[f64::INFINITY],
            &[10.0],
            &[9.0],
            &[10.0],
            Some((40.0, 500.0)),
        )
        .unwrap();
    assert!(!rejected.changed);
    assert_eq!(rejected.deleted, 0);
    assert_eq!(rejected.diagnostics.unwrap().status, "rejected");

    let (after_times, after_cols) = engine.data.series_data(series).unwrap();
    assert_eq!(after_times, snapshot_times.as_slice());
    for (&a, &b) in after_cols[3].iter().zip(&snapshot_close) {
        assert!((a.is_nan() && b.is_nan()) || a == b);
    }
}

#[test]
fn e01_bulk_history_50k_prepend_5k_correction_deletion_matches_clean_reload() {
    const INITIAL: usize = 50_000;
    const PREPEND: usize = 5_000;
    const BASE_TIME: i64 = 1_700_000_000;
    const STEP: i64 = 60;

    let make_bar = |idx: i64| {
        let base = 100.0 + (idx as f64 * 0.013).sin() * 15.0 + idx as f64 * 0.001;
        (base, base + 1.5, base - 1.5, base + 0.4)
    };

    let mut incremental = ChartEngine::new(1000.0, 500.0, 1.0);
    let series = incremental.add_series(SeriesKind::Candlestick);
    let ema = incremental.add_indicator_kind(series, IndicatorKind::Ema { period: 20 }, None)[0];

    // Load initial 50,000 rows: indices 5_000..55_000.
    let mut t0 = Vec::with_capacity(INITIAL);
    let mut o0 = Vec::with_capacity(INITIAL);
    let mut h0 = Vec::with_capacity(INITIAL);
    let mut l0 = Vec::with_capacity(INITIAL);
    let mut c0 = Vec::with_capacity(INITIAL);
    for i in PREPEND..(PREPEND + INITIAL) {
        let (o, h, l, c) = make_bar(i as i64);
        t0.push((BASE_TIME + i as i64 * STEP) as f64);
        o0.push(o);
        h0.push(h);
        l0.push(l);
        c0.push(c);
    }
    incremental
        .set_series_data(series, &t0, &o0, &h0, &l0, &c0)
        .unwrap();

    // Prepend 5,000 older rows (0..5_000) plus 100 overlapping rows (5_000..5_100) with duplicates.
    let mut pt = Vec::with_capacity(PREPEND + 120);
    let mut po = Vec::with_capacity(PREPEND + 120);
    let mut ph = Vec::with_capacity(PREPEND + 120);
    let mut pl = Vec::with_capacity(PREPEND + 120);
    let mut pc = Vec::with_capacity(PREPEND + 120);
    for i in 0..(PREPEND + 100) {
        let (o, h, l, c) = make_bar(i as i64);
        let boost = if i >= PREPEND { 0.25 } else { 0.0 };
        pt.push((BASE_TIME + i as i64 * STEP) as f64);
        po.push(o + boost);
        ph.push(h + boost);
        pl.push(l + boost);
        pc.push(c + boost);
    }
    // Add 20 overlapping duplicates that win last-wins.
    for i in PREPEND..(PREPEND + 20) {
        let (o, h, l, c) = make_bar(i as i64);
        pt.push((BASE_TIME + i as i64 * STEP) as f64);
        po.push(o + 1.0);
        ph.push(h + 1.0);
        pl.push(l + 1.0);
        pc.push(c + 1.0);
    }

    let prepend_res = incremental
        .merge_series_history(series, &pt, &po, &ph, &pl, &pc, None)
        .unwrap();
    assert_eq!(prepend_res.reindex_count, 1);
    assert_eq!(prepend_res.inserted, PREPEND);
    assert_eq!(prepend_res.updated, 100);
    assert_eq!(prepend_res.deleted, 0);
    assert_eq!(prepend_res.total_rows, INITIAL + PREPEND);
    assert_eq!(prepend_res.diagnostics.as_ref().unwrap().deduplicated, 20);

    // Interior correction (in-place value update -> 0 reindexes).
    let corr_time = (BASE_TIME + 25_000 * STEP) as f64;
    let corr_res = incremental
        .merge_series_history(
            series,
            &[corr_time],
            &[250.0],
            &[260.0],
            &[240.0],
            &[255.0],
            None,
        )
        .unwrap();
    assert_eq!(corr_res.reindex_count, 0);
    assert_eq!(corr_res.inserted, 0);
    assert_eq!(corr_res.updated, 1);

    // Half-open interval removal of 250 bars [30_000..30_250) -> 1 reindex.
    let del_start = (BASE_TIME + 30_000 * STEP) as f64;
    let del_end = (BASE_TIME + 30_250 * STEP) as f64;
    let del_res = incremental
        .merge_series_history(series, &[], &[], &[], &[], &[], Some((del_start, del_end)))
        .unwrap();
    assert_eq!(del_res.reindex_count, 1);
    assert_eq!(del_res.deleted, 250);
    assert_eq!(del_res.total_rows, INITIAL + PREPEND - 250);

    // Invalid batch must fail atomically and not mutate rows.
    assert!(
        incremental
            .merge_series_history(
                series,
                &[1_700_000_000_000.0],
                &[1.0],
                &[1.0],
                &[1.0],
                &[1.0],
                None
            )
            .is_err()
    );

    // Compare final series + EMA(20) + memory against a clean sorted reload.
    let (actual_times, actual_cols) = incremental.data.series_data(series).unwrap();
    let expected_times_f64: Vec<f64> = actual_times.iter().map(|&t| t as f64).collect();
    let mut clean = ChartEngine::new(1000.0, 500.0, 1.0);
    let clean_series = clean.add_series(SeriesKind::Candlestick);
    let clean_ema =
        clean.add_indicator_kind(clean_series, IndicatorKind::Ema { period: 20 }, None)[0];
    clean
        .set_series_data(
            clean_series,
            &expected_times_f64,
            actual_cols[0],
            actual_cols[1],
            actual_cols[2],
            actual_cols[3],
        )
        .unwrap();

    // Verify exact data parity + indicator parity + bounded memory parity.
    assert_eq!(
        incremental.data.series_data(series).unwrap().0,
        clean.data.series_data(clean_series).unwrap().0
    );
    for col in 0..4 {
        assert_eq!(
            incremental.data.series_data(series).unwrap().1[col],
            clean.data.series_data(clean_series).unwrap().1[col]
        );
    }
    let (inc_ema_t, inc_ema_v) = incremental.data.series_data(ema).unwrap();
    let (cln_ema_t, cln_ema_v) = clean.data.series_data(clean_ema).unwrap();
    assert_eq!(inc_ema_t, cln_ema_t);
    for (&a, &b) in inc_ema_v[3].iter().zip(cln_ema_v[3]) {
        assert!((a - b).abs() < 1e-11, "EMA mismatch: {a} vs {b}");
    }
    assert_eq!(
        incremental.memory_usage().data.logical_payload_bytes(),
        clean.memory_usage().data.logical_payload_bytes()
    );
}

#[test]
fn e01_bulk_history_split_timeline_with_missing_bars_reindexes_once_and_matches_clean() {
    let mut engine = ChartEngine::new(800.0, 400.0, 1.0);
    let s1 = engine.add_series(SeriesKind::Candlestick);
    let s2 = engine.add_series(SeriesKind::Line);

    // Split timeline: s1 has even timestamps with gaps; s2 has odd + some shared timestamps.
    let s1_t: Vec<f64> = (100..500)
        .filter(|i| i % 2 == 0 && i % 10 != 0)
        .map(|i| i as f64 * 60.0)
        .collect();
    let s1_v: Vec<f64> = s1_t.iter().map(|t| 100.0 + t * 0.001).collect();
    engine
        .set_series_data(s1, &s1_t, &s1_v, &s1_v, &s1_v, &s1_v)
        .unwrap();

    let s2_t: Vec<f64> = (120..600)
        .filter(|i| i % 3 == 0)
        .map(|i| i as f64 * 60.0)
        .collect();
    let s2_v: Vec<f64> = s2_t.iter().map(|t| 50.0 + t * 0.0005).collect();
    engine
        .set_series_data(s2, &s2_t, &s2_v, &s2_v, &s2_v, &s2_v)
        .unwrap();

    // Bulk historical merge on s1: prepend older bars, fill missing gaps, delete [200..260),
    // and insert bars before s2's tail -> must still reindex only ONCE.
    let batch_t: Vec<f64> = (0..100)
        .chain((200..260).filter(|i| i % 4 == 0))
        .chain(500..560)
        .map(|i| i as f64 * 60.0)
        .collect();
    let batch_v: Vec<f64> = batch_t.iter().map(|t| 110.0 + t * 0.001).collect();
    let res = engine
        .merge_series_history(
            s1,
            &batch_t,
            &batch_v,
            &batch_v,
            &batch_v,
            &batch_v,
            Some((200.0 * 60.0, 260.0 * 60.0)),
        )
        .unwrap();
    assert_eq!(res.reindex_count, 1);
    assert!(res.inserted > 0 && res.deleted > 0);

    // Also verify update_series_bars_sanitized into s1 strictly before merged max reindexes ONCE.
    let reindex_before = engine.data_reindex_count();
    let mid_times: Vec<i64> = (561..590).map(|i| i * 60).collect();
    let mid_vals = vec![120.0; mid_times.len()];
    engine.update_series_bars_sanitized(
        s1,
        mid_times,
        mid_vals.clone(),
        mid_vals.clone(),
        mid_vals.clone(),
        mid_vals,
    );
    assert_eq!(
        engine.data_reindex_count() - reindex_before,
        1,
        "split-timeline update_typed batch before merged max must reindex once, not per row"
    );

    // Verify exact parity against clean reload of both series.
    let (s1_final_t, s1_final_c) = engine.data.series_data(s1).unwrap();
    let (s2_final_t, s2_final_c) = engine.data.series_data(s2).unwrap();
    let mut clean = ChartEngine::new(800.0, 400.0, 1.0);
    let cs1 = clean.add_series(SeriesKind::Candlestick);
    let cs2 = clean.add_series(SeriesKind::Line);
    let s1_tf: Vec<f64> = s1_final_t.iter().map(|&t| t as f64).collect();
    let s2_tf: Vec<f64> = s2_final_t.iter().map(|&t| t as f64).collect();
    clean
        .set_series_data(
            cs1,
            &s1_tf,
            s1_final_c[0],
            s1_final_c[1],
            s1_final_c[2],
            s1_final_c[3],
        )
        .unwrap();
    clean
        .set_series_data(
            cs2,
            &s2_tf,
            s2_final_c[0],
            s2_final_c[1],
            s2_final_c[2],
            s2_final_c[3],
        )
        .unwrap();
    assert_eq!(engine.data.merged_times(), clean.data.merged_times());
    assert_eq!(
        engine.data.plot(s1).indices().collect::<Vec<_>>(),
        clean.data.plot(cs1).indices().collect::<Vec<_>>()
    );
    assert_eq!(
        engine.data.plot(s2).indices().collect::<Vec<_>>(),
        clean.data.plot(cs2).indices().collect::<Vec<_>>()
    );
}

#[test]
fn e01_bulk_history_preserves_viewport_pixel_offset_follow_latest_drawings_selection_and_crosshair()
{
    for dpr in [1.0, 1.25] {
        let mut engine = ChartEngine::new(800.0, 400.0, dpr);
        engine.time_scale.set_width(800.0);
        let series = 0;
        let base = 1_700_000_000i64;
        let step = 60i64;
        let count = 400usize;
        let times: Vec<f64> = (100..(100 + count))
            .map(|i| (base + i as i64 * step) as f64)
            .collect();
        let closes: Vec<f64> = (0..count).map(|i| 100.0 + i as f64 * 0.25).collect();
        engine
            .set_series_data(series, &times, &closes, &closes, &closes, &closes)
            .unwrap();
        let _ = engine.build_frame();
        engine.set_bar_spacing(10.0);

        // Scroll back to read older data (bar at time index 150, fractional offset).
        engine.time_scale.set_right_offset(-310.35);
        let _ = engine.build_frame();

        let anchor_time = base + 150 * step;
        let anchor_idx_before = engine.time_to_index(anchor_time as f64, false).unwrap();
        let anchor_x_before = engine.time_scale.index_to_coordinate(anchor_idx_before);

        // Anchor a trendline drawing, series selection, and crosshair to known timestamps.
        let draw_t1 = base + 145 * step;
        let draw_t2 = base + 165 * step;
        let d_id = engine
            .add_drawing(
                DrawingKind::TrendLine,
                0,
                vec![
                    DrawingPoint {
                        logical: engine.time_to_index(draw_t1 as f64, false).unwrap() as f64,
                        price: 112.0,
                    },
                    DrawingPoint {
                        logical: engine.time_to_index(draw_t2 as f64, false).unwrap() as f64,
                        price: 118.0,
                    },
                ],
                None,
            )
            .unwrap();
        assert!(engine.set_selected_series_group(series, &[series]));
        let selected_before = engine.selection_anchor_identities().to_vec();
        assert!(!selected_before.is_empty());

        let crosshair_time = base + 155 * step;
        assert!(engine.set_crosshair_position(115.0, crosshair_time as f64, series));

        // Combined bulk merge: prepend 100 older bars (0..100), delete 20 bars AFTER visible
        // window [350..370), and append 5 new bars (500..505).
        let batch_t: Vec<f64> = (0..100)
            .chain(500..505)
            .map(|i| (base + i as i64 * step) as f64)
            .collect();
        let batch_v = vec![95.0; batch_t.len()];
        let res = engine
            .merge_series_history(
                series,
                &batch_t,
                &batch_v,
                &batch_v,
                &batch_v,
                &batch_v,
                Some(((base + 350 * step) as f64, (base + 370 * step) as f64)),
            )
            .unwrap();
        assert_eq!(res.reindex_count, 1);

        // 1. Visible timestamp AND exact sub-pixel coordinate preserved.
        let anchor_idx_after = engine.time_to_index(anchor_time as f64, false).unwrap();
        assert_eq!(anchor_idx_after, anchor_idx_before + 100);
        let anchor_x_after = engine.time_scale.index_to_coordinate(anchor_idx_after);
        assert!(
            (anchor_x_after - anchor_x_before).abs() < 1e-6,
            "dpr={dpr}: visible timestamp moved from {anchor_x_before} to {anchor_x_after}"
        );

        // 2. Drawing anchors rebased to the exact underlying timestamps.
        let drawing = engine.drawing(d_id).unwrap();
        assert_eq!(
            engine.data.merged_times()[drawing.points[0].logical.round() as usize],
            draw_t1
        );
        assert_eq!(
            engine.data.merged_times()[drawing.points[1].logical.round() as usize],
            draw_t2
        );

        // 3. Selection anchors retain surviving timestamps and prune deleted ones.
        let selected_after = engine.selection_anchor_identities();
        assert!(
            selected_after
                .iter()
                .all(|&t| !(base + 350 * step..base + 370 * step).contains(&t))
        );
        assert!(
            selected_before
                .iter()
                .filter(|&&t| !(base + 350 * step..base + 370 * step).contains(&t))
                .all(|t| selected_after.contains(t))
        );

        // 4. Crosshair stays anchored to the exact underlying bar.
        let (cx, _) = engine.crosshair.expect("crosshair remains active");
        let crosshair_idx_after = engine.time_scale.coordinate_to_index(cx);
        assert_eq!(
            engine.data.merged_times()[crosshair_idx_after as usize],
            crosshair_time
        );

        // 5. Follow-latest mode: scroll to live edge and append new bars -> latest stays visible.
        engine.time_scale.set_right_offset(0.0);
        let live_tail_t = [(base + 505 * step) as f64, (base + 506 * step) as f64];
        let live_tail_v = [130.0, 131.0];
        let tail_res = engine
            .merge_series_history(
                series,
                &live_tail_t,
                &live_tail_v,
                &live_tail_v,
                &live_tail_v,
                &live_tail_v,
                None,
            )
            .unwrap();
        assert_eq!(tail_res.reindex_count, 0);
        let visible_after_live = engine.time_scale.visible_strict_range().unwrap();
        assert!(
            visible_after_live.contains(engine.time_scale.base_index()),
            "follow-latest mode must keep the newest bar visible"
        );
    }
}

#[test]
fn e01_bulk_history_tail_fast_path_keeps_o1_indicators_styled_empty_colors_and_scalar_whitespace() {
    // 1. Tail fast path via merge_series_history keeps O(1) incremental indicator work.
    let mut engine = ChartEngine::new(800.0, 400.0, 1.0);
    let series = 0;
    let ema = engine.add_indicator_kind(series, IndicatorKind::Ema { period: 20 }, None)[0];
    let n = 10_000usize;
    let t: Vec<f64> = (0..n).map(|i| 1_700_000_000.0 + i as f64 * 60.0).collect();
    let v: Vec<f64> = (0..n).map(|i| 100.0 + (i as f64 * 0.05).sin()).collect();
    engine.set_series_data(series, &t, &v, &v, &v, &v).unwrap();
    let res = engine
        .merge_series_history(
            series,
            &[1_700_000_000.0 + n as f64 * 60.0],
            &[101.0],
            &[102.0],
            &[100.0],
            &[101.5],
            None,
        )
        .unwrap();
    assert_eq!(res.reindex_count, 0);
    let binding_work = engine.last_indicator_work_rows();
    assert!(
        binding_work <= 4,
        "pure tail append via merge_series_history must stay O(1) for EMA, read {binding_work} rows"
    );
    assert!(
        engine.data.last_lod_update_nodes(ema).unwrap() <= 16,
        "EMA output LOD must stay tail-local on pure tail append"
    );

    // 2. Styled merge into an empty series preserves per-point colors in the tail fast path.
    let mut styled_engine = ChartEngine::new(800.0, 400.0, 1.0);
    let styled_s = 0;
    let red = 0xFF00_00FFu32;
    let green = 0x00FF_00FFu32;
    let styled_res = styled_engine
        .merge_series_history_styled(
            styled_s,
            &[100.0, 160.0],
            &[10.0, 11.0],
            &[12.0, 13.0],
            &[9.0, 10.0],
            &[11.0, 12.0],
            [Some(vec![red, green]), None, None],
            None,
        )
        .unwrap();
    assert_eq!(styled_res.total_rows, 2);
    assert_eq!(
        styled_engine.data.point_color(
            styled_s,
            charts_core::model::data_layer::PointColorChannel::Body,
            0
        ),
        Some(red)
    );
    assert_eq!(
        styled_engine.data.point_color(
            styled_s,
            charts_core::model::data_layer::PointColorChannel::Body,
            1
        ),
        Some(green)
    );

    // 3. Scalar series with explicit NaN whitespace stays single-column (1x value bytes, not 4x).
    let mut scalar_engine = ChartEngine::new(800.0, 400.0, 1.0);
    let line = scalar_engine.add_series(SeriesKind::Line);
    scalar_engine
        .set_series_data(
            line,
            &[100.0, 160.0, 220.0],
            &[1.0, 2.0, 3.0],
            &[1.0, 2.0, 3.0],
            &[1.0, 2.0, 3.0],
            &[1.0, 2.0, 3.0],
        )
        .unwrap();
    let ws_res = scalar_engine
        .merge_series_history(
            line,
            &[40.0, 160.0],
            &[0.5, f64::NAN],
            &[0.5, f64::NAN],
            &[0.5, f64::NAN],
            &[0.5, f64::NAN],
            None,
        )
        .unwrap();
    assert_eq!(ws_res.whitespace, 1);
    let usage = scalar_engine.data.series_memory_usage(line).unwrap();
    assert_eq!(
        usage.canonical_value_bytes,
        4 * std::mem::size_of::<f64>(),
        "scalar series with whitespace must remain 1-column Single storage, not expand to 4x Ohlc"
    );
}

#[test]
fn e02_atomic_multi_series_commit_rejects_malformed_patches_without_partial_writes() {
    let mut engine = ChartEngine::new(800.0, 400.0, 1.0);
    let price = 0;
    let volume = engine.add_series(SeriesKind::Histogram);
    assert!(engine.set_series_volume_source(price, Some(volume)));
    let vol_outputs = engine.add_volume(price, volume, 3);
    let ema = engine.add_ema(price, 3).unwrap();
    let mtf_ema = engine.add_mtf_indicator(price, 180, IndicatorKind::Ema { period: 2 }, None)[0];
    let resampled_price = engine.add_series(SeriesKind::Candlestick);
    let resampled_vol = engine.add_series(SeriesKind::Histogram);

    let base = 1_700_000_000i64;
    let times: Vec<f64> = (0..12).map(|i| (base + i * 60) as f64).collect();
    let open: Vec<f64> = (0..12).map(|i| 100.0 + i as f64).collect();
    let high: Vec<f64> = open.iter().map(|v| v + 2.0).collect();
    let low: Vec<f64> = open.iter().map(|v| v - 2.0).collect();
    let close: Vec<f64> = open.iter().map(|v| v + 1.0).collect();
    let vols: Vec<f64> = (0..12).map(|i| 10.0 + i as f64 * 5.0).collect();

    let init = engine
        .commit_series_patches(&[
            SeriesDataPatch {
                series_id: price,
                mode: SeriesPatchMode::Replace,
                times: &times,
                open: &open,
                high: &high,
                low: &low,
                close: &close,
                colors: None,
                replace_range: None,
            },
            SeriesDataPatch {
                series_id: volume,
                mode: SeriesPatchMode::Replace,
                times: &times,
                open: &vols,
                high: &vols,
                low: &vols,
                close: &vols,
                colors: None,
                replace_range: None,
            },
        ])
        .unwrap();
    assert!(init.changed);
    assert_eq!(init.reindex_count, 1);
    assert_eq!(init.revision, engine.data_revision());
    let rev_before = engine.data_revision();

    engine
        .configure_resampled_series(
            price,
            Some(volume),
            resampled_price,
            Some(resampled_vol),
            ResampleOptions::intraday(180, vec![ResampleBoundary::new(base, base + 3_600, 1)]),
        )
        .unwrap();

    let snapshot_price = engine.data.series_data(price).unwrap().1[3].to_vec();
    let snapshot_vol = engine.data.series_data(volume).unwrap().1[3].to_vec();
    let snapshot_ema = engine.data.series_data(ema).unwrap().1[3].to_vec();
    let snapshot_vol_ma = engine.data.series_data(vol_outputs[1]).unwrap().1[3].to_vec();
    let snapshot_mtf = engine.data.series_data(mtf_ema).unwrap().1[3].to_vec();
    let snapshot_resampled = engine.resampled_bars(resampled_price).unwrap().to_vec();

    let valid_t = [(base + 12 * 60) as f64];
    let valid_p = [200.0];

    // 1. Length mismatch on second patch rejects atomically.
    let err = engine
        .commit_series_patches(&[
            SeriesDataPatch {
                series_id: price,
                mode: SeriesPatchMode::Merge,
                times: &valid_t,
                open: &valid_p,
                high: &valid_p,
                low: &valid_p,
                close: &valid_p,
                colors: None,
                replace_range: None,
            },
            SeriesDataPatch {
                series_id: volume,
                mode: SeriesPatchMode::Merge,
                times: &valid_t,
                open: &[],
                high: &valid_p,
                low: &valid_p,
                close: &valid_p,
                colors: None,
                replace_range: None,
            },
        ])
        .unwrap_err();
    assert!(matches!(err, ValidationError::LengthMismatch { .. }));

    // 2. Millisecond timestamp on second patch rejects atomically.
    let bad_ms = [((base + 12 * 60) * 1000) as f64];
    let err = engine
        .commit_series_patches(&[
            SeriesDataPatch {
                series_id: price,
                mode: SeriesPatchMode::Merge,
                times: &valid_t,
                open: &valid_p,
                high: &valid_p,
                low: &valid_p,
                close: &valid_p,
                colors: None,
                replace_range: None,
            },
            SeriesDataPatch {
                series_id: volume,
                mode: SeriesPatchMode::Merge,
                times: &bad_ms,
                open: &valid_p,
                high: &valid_p,
                low: &valid_p,
                close: &valid_p,
                colors: None,
                replace_range: None,
            },
        ])
        .unwrap_err();
    assert!(matches!(err, ValidationError::InvalidTimestamp { .. }));

    // 3. Mixed valid + invalid row with replace_range on second patch must reject atomically
    // without committing price or deleting the existing volume row inside replace_range!
    let mixed_t = [(base + 12 * 60) as f64, (base + 13 * 60) as f64];
    let mixed_v = [55.0, f64::INFINITY];
    let err = engine
        .commit_series_patches(&[
            SeriesDataPatch {
                series_id: price,
                mode: SeriesPatchMode::Merge,
                times: &valid_t,
                open: &valid_p,
                high: &valid_p,
                low: &valid_p,
                close: &valid_p,
                colors: None,
                replace_range: None,
            },
            SeriesDataPatch {
                series_id: volume,
                mode: SeriesPatchMode::Merge,
                times: &mixed_t,
                open: &mixed_v,
                high: &mixed_v,
                low: &mixed_v,
                close: &mixed_v,
                colors: None,
                replace_range: Some(((base + 5 * 60) as f64, (base + 7 * 60) as f64)),
            },
        ])
        .unwrap_err();
    assert_eq!(
        err,
        ValidationError::InvalidRows {
            series: volume,
            dropped: 1,
        }
    );

    // 3b. Partial NaN OHLC row also rejects atomically.
    let err = engine
        .commit_series_patches(&[SeriesDataPatch {
            series_id: price,
            mode: SeriesPatchMode::Merge,
            times: &mixed_t,
            open: &[100.0, 101.0],
            high: &[102.0, f64::NAN],
            low: &[99.0, 100.0],
            close: &[101.0, 100.5],
            colors: None,
            replace_range: None,
        }])
        .unwrap_err();
    assert_eq!(
        err,
        ValidationError::InvalidRows {
            series: price,
            dropped: 1,
        }
    );

    // 4. Duplicate series id, resampled target, and engine-owned indicator output rejection.
    let err = engine
        .commit_series_patches(&[
            SeriesDataPatch {
                series_id: price,
                mode: SeriesPatchMode::Merge,
                times: &valid_t,
                open: &valid_p,
                high: &valid_p,
                low: &valid_p,
                close: &valid_p,
                colors: None,
                replace_range: None,
            },
            SeriesDataPatch {
                series_id: price,
                mode: SeriesPatchMode::Merge,
                times: &valid_t,
                open: &valid_p,
                high: &valid_p,
                low: &valid_p,
                close: &valid_p,
                colors: None,
                replace_range: None,
            },
        ])
        .unwrap_err();
    assert_eq!(err, ValidationError::DuplicateSeries(price));

    let err = engine
        .commit_series_patches(&[
            SeriesDataPatch {
                series_id: price,
                mode: SeriesPatchMode::Merge,
                times: &valid_t,
                open: &valid_p,
                high: &valid_p,
                low: &valid_p,
                close: &valid_p,
                colors: None,
                replace_range: None,
            },
            SeriesDataPatch {
                series_id: resampled_price,
                mode: SeriesPatchMode::Merge,
                times: &valid_t,
                open: &valid_p,
                high: &valid_p,
                low: &valid_p,
                close: &valid_p,
                colors: None,
                replace_range: None,
            },
        ])
        .unwrap_err();
    assert_eq!(err, ValidationError::UnsupportedSeriesData(resampled_price));

    // Engine-owned indicator outputs (EMA, Volume study output) must reject direct patches.
    let err = engine
        .commit_series_patches(&[SeriesDataPatch {
            series_id: ema,
            mode: SeriesPatchMode::Replace,
            times: &valid_t,
            open: &valid_p,
            high: &valid_p,
            low: &valid_p,
            close: &valid_p,
            colors: None,
            replace_range: None,
        }])
        .unwrap_err();
    assert_eq!(err, ValidationError::UnsupportedSeriesData(ema));
    let err = engine
        .merge_series_history(ema, &valid_t, &valid_p, &valid_p, &valid_p, &valid_p, None)
        .unwrap_err();
    assert_eq!(err, ValidationError::UnsupportedSeriesData(ema));
    let err = engine
        .set_series_data(ema, &valid_t, &valid_p, &valid_p, &valid_p, &valid_p)
        .unwrap_err();
    assert_eq!(err, ValidationError::UnsupportedSeriesData(ema));

    // Verify ZERO partial writes across every series, dependent, and revision.
    assert_eq!(engine.data_revision(), rev_before);
    assert_eq!(engine.data.series_data(price).unwrap().1[3], snapshot_price);
    assert_eq!(engine.data.series_data(volume).unwrap().1[3], snapshot_vol);
    assert_eq!(engine.data.series_data(ema).unwrap().1[3], snapshot_ema);
    assert_eq!(
        engine.data.series_data(vol_outputs[1]).unwrap().1[3],
        snapshot_vol_ma
    );
    assert_eq!(engine.data.series_data(mtf_ema).unwrap().1[3], snapshot_mtf);
    assert_eq!(
        engine.resampled_bars(resampled_price).unwrap(),
        snapshot_resampled.as_slice()
    );

    // 5. Valid joint tail commit advances revision once and reindexes at most once for the
    // attached resampled price+volume targets (and 0 reindexes when no resampled target exists).
    let tail_v = [99.0];
    let committed = engine
        .commit_series_patches(&[
            SeriesDataPatch {
                series_id: price,
                mode: SeriesPatchMode::Merge,
                times: &valid_t,
                open: &valid_p,
                high: &valid_p,
                low: &valid_p,
                close: &valid_p,
                colors: None,
                replace_range: None,
            },
            SeriesDataPatch {
                series_id: volume,
                mode: SeriesPatchMode::Merge,
                times: &valid_t,
                open: &tail_v,
                high: &tail_v,
                low: &tail_v,
                close: &tail_v,
                colors: None,
                replace_range: None,
            },
        ])
        .unwrap();
    assert!(committed.changed);
    assert_eq!(committed.reindex_count, 1);
    assert_eq!(committed.revision, rev_before + 1);
    assert_eq!(engine.data_revision(), committed.revision);
    assert_eq!(engine.data.series_data(price).unwrap().0.len(), 13);
    assert_eq!(engine.data.series_data(volume).unwrap().0.len(), 13);

    // Intentional all-NaN whitespace rows remain accepted inside commit_series_patches.
    let ws_t = [(base + 14 * 60) as f64];
    let ws_nan = [f64::NAN];
    let ws_commit = engine
        .commit_series_patches(&[SeriesDataPatch {
            series_id: price,
            mode: SeriesPatchMode::Merge,
            times: &ws_t,
            open: &ws_nan,
            high: &ws_nan,
            low: &ws_nan,
            close: &ws_nan,
            colors: None,
            replace_range: None,
        }])
        .unwrap();
    assert!(ws_commit.changed);
    assert_eq!(ws_commit.series[0].whitespace, 1);

    // Pure tail commit without resampled targets keeps zero-reindex fast path.
    let mut fast = ChartEngine::new(800.0, 400.0, 1.0);
    let f_vol = fast.add_series(SeriesKind::Histogram);
    fast.commit_series_patches(&[
        SeriesDataPatch {
            series_id: 0,
            mode: SeriesPatchMode::Replace,
            times: &times,
            open: &open,
            high: &high,
            low: &low,
            close: &close,
            colors: None,
            replace_range: None,
        },
        SeriesDataPatch {
            series_id: f_vol,
            mode: SeriesPatchMode::Replace,
            times: &times,
            open: &vols,
            high: &vols,
            low: &vols,
            close: &vols,
            colors: None,
            replace_range: None,
        },
    ])
    .unwrap();
    let fast_tail = fast
        .commit_series_patches(&[
            SeriesDataPatch {
                series_id: 0,
                mode: SeriesPatchMode::Merge,
                times: &valid_t,
                open: &valid_p,
                high: &valid_p,
                low: &valid_p,
                close: &valid_p,
                colors: None,
                replace_range: None,
            },
            SeriesDataPatch {
                series_id: f_vol,
                mode: SeriesPatchMode::Merge,
                times: &valid_t,
                open: &tail_v,
                high: &tail_v,
                low: &tail_v,
                close: &tail_v,
                colors: None,
                replace_range: None,
            },
        ])
        .unwrap();
    assert_eq!(fast_tail.reindex_count, 0);
}

#[test]
fn e02_price_only_volume_only_and_joint_corrections_match_clean_rebuild() {
    let base = 1_700_000_000i64;
    let total = 1_200usize; // > 1024 so recursive EMA checkpoints are exercised!
    let make_row = |i: usize| -> (f64, f64, f64, f64, f64, f64) {
        let t = (base + i as i64 * 60) as f64;
        let o = 100.0 + (i as f64 * 0.03).sin() * 8.0 + i as f64 * 0.02;
        let h = o + 1.8;
        let l = o - 1.6;
        let c = o + 0.5;
        let v = 50.0 + ((i * 17) % 80) as f64;
        (t, o, h, l, c, v)
    };

    let build_chart =
        |times: &[f64], open: &[f64], high: &[f64], low: &[f64], close: &[f64], vol: &[f64]| {
            let mut engine = ChartEngine::new(900.0, 500.0, 1.0);
            let price = 0;
            let volume = engine.add_series(SeriesKind::Histogram);
            assert!(engine.series_apply_options_json(price, r#"{"heikin_ashi":true}"#));
            assert!(engine.set_series_volume_source(price, Some(volume)));
            let sma = engine.add_sma(price, 5).unwrap();
            let ema = engine.add_ema(price, 10).unwrap();
            let chained_ema = engine.add_ema(sma, 4).unwrap();
            let vol_study = engine.add_volume(price, volume, 6);
            let mtf_ema =
                engine.add_mtf_indicator(price, 300, IndicatorKind::Ema { period: 4 }, None)[0];
            let mtf_vol = engine.add_mtf_indicator(
                price,
                300,
                IndicatorKind::Volume {
                    period: 4,
                    exponential: true,
                },
                Some(volume),
            );
            let resampled_p = engine.add_series(SeriesKind::Candlestick);
            let resampled_v = engine.add_series(SeriesKind::Histogram);
            let resampled_p2 = engine.add_series(SeriesKind::Candlestick);
            let resampled_ema = engine.add_ema(resampled_p, 4).unwrap();
            let resampled_vol_study = engine.add_volume(resampled_p, resampled_v, 4);
            let vp_id = engine
                .add_volume_profile_indicator(
                    price,
                    volume,
                    VolumeProfileIndicatorOptions {
                        rows: 16,
                        ..Default::default()
                    },
                )
                .unwrap();
            engine
                .commit_series_patches(&[
                    SeriesDataPatch {
                        series_id: price,
                        mode: SeriesPatchMode::Replace,
                        times,
                        open,
                        high,
                        low,
                        close,
                        colors: None,
                        replace_range: None,
                    },
                    SeriesDataPatch {
                        series_id: volume,
                        mode: SeriesPatchMode::Replace,
                        times,
                        open: vol,
                        high: vol,
                        low: vol,
                        close: vol,
                        colors: None,
                        replace_range: None,
                    },
                ])
                .unwrap();
            engine
                .configure_resampled_series(
                    price,
                    Some(volume),
                    resampled_p,
                    Some(resampled_v),
                    ResampleOptions::intraday(
                        300,
                        vec![ResampleBoundary::new(base - 10_000, base + 200_000, 1)],
                    ),
                )
                .unwrap();
            engine
                .configure_resampled_series(
                    price,
                    None,
                    resampled_p2,
                    None,
                    ResampleOptions::intraday(
                        600,
                        vec![ResampleBoundary::new(base - 10_000, base + 200_000, 1)],
                    ),
                )
                .unwrap();
            engine.time_scale.set_width(900.0);
            engine.fit_content();
            let _ = engine.build_frame();
            (
                engine,
                price,
                volume,
                sma,
                ema,
                chained_ema,
                vol_study,
                mtf_ema,
                mtf_vol,
                resampled_p,
                resampled_v,
                resampled_ema,
                resampled_vol_study,
                vp_id,
            )
        };

    let mut times = Vec::with_capacity(total);
    let mut open = Vec::with_capacity(total);
    let mut high = Vec::with_capacity(total);
    let mut low = Vec::with_capacity(total);
    let mut close = Vec::with_capacity(total);
    let mut vol = Vec::with_capacity(total);
    for i in 100..total {
        let (t, o, h, l, c, v) = make_row(i);
        times.push(t);
        open.push(o);
        high.push(h);
        low.push(l);
        close.push(c);
        vol.push(v);
    }

    let (
        mut live,
        price,
        volume,
        sma,
        ema,
        chained_ema,
        vol_study,
        mtf_ema,
        mtf_vol,
        resampled_p,
        resampled_v,
        resampled_ema,
        resampled_vol_study,
        vp_id,
    ) = build_chart(&times, &open, &high, &low, &close, &vol);

    // Warm HA cache on live chart before mutations.
    for row in 0..times.len() {
        assert!(live.heikin_ashi_row(price, row).is_some());
    }

    // Helper to inspect one series' retained-frame segment revision on pane 0.
    let series_frame_rev = |engine: &ChartEngine, sid: SeriesId| -> u64 {
        engine
            .frame_series_segments(0)
            .iter()
            .find(|seg| seg.series_id == Some(sid))
            .expect("series frame segment exists on pane 0")
            .revision
    };

    // 1. Price-only historical correction past the 1024 recursive EMA checkpoint:
    // preserves zero-reindex optimization AND advances retained frame revisions for both
    // the source series and its derived resampled candle target.
    let _ = live.build_frame();
    let price_rev_before = series_frame_rev(&live, price);
    let resampled_p_rev_before = series_frame_rev(&live, resampled_p);
    let fix_idx = 950;
    open[fix_idx] = 145.0;
    high[fix_idx] = 152.0;
    low[fix_idx] = 140.0;
    close[fix_idx] = 149.5;
    let res_p = live
        .commit_series_patches(&[SeriesDataPatch {
            series_id: price,
            mode: SeriesPatchMode::Merge,
            times: &[times[fix_idx]],
            open: &[open[fix_idx]],
            high: &[high[fix_idx]],
            low: &[low[fix_idx]],
            close: &[close[fix_idx]],
            colors: None,
            replace_range: None,
        }])
        .unwrap();
    assert!(res_p.changed);
    assert_eq!(res_p.reindex_count, 0);
    let _ = live.build_frame();
    assert!(
        series_frame_rev(&live, price) > price_rev_before,
        "source series retained frame revision must advance after in-place correction"
    );
    assert!(
        series_frame_rev(&live, resampled_p) > resampled_p_rev_before,
        "resampled target retained frame revision must advance after in-place zero-reindex correction"
    );

    // 2. Volume-only historical correction: preserves zero-reindex AND advances resampled volume
    // target retained frame revision.
    let resampled_v_rev_before = series_frame_rev(&live, resampled_v);
    let vol_fix_idx = 500;
    vol[vol_fix_idx] = 2_500.0;
    let res_v = live
        .commit_series_patches(&[SeriesDataPatch {
            series_id: volume,
            mode: SeriesPatchMode::Merge,
            times: &[times[vol_fix_idx]],
            open: &[vol[vol_fix_idx]],
            high: &[vol[vol_fix_idx]],
            low: &[vol[vol_fix_idx]],
            close: &[vol[vol_fix_idx]],
            colors: None,
            replace_range: None,
        }])
        .unwrap();
    assert!(res_v.changed);
    assert_eq!(res_v.reindex_count, 0);
    let _ = live.build_frame();
    assert!(
        series_frame_rev(&live, resampled_v) > resampled_v_rev_before,
        "resampled volume target retained frame revision must advance after in-place volume correction"
    );

    // 3. Joint prepend (100 older bars) + interior correction + interval deletion (5 bars).
    let mut prepend_t = Vec::new();
    let mut prepend_o = Vec::new();
    let mut prepend_h = Vec::new();
    let mut prepend_l = Vec::new();
    let mut prepend_c = Vec::new();
    let mut prepend_v = Vec::new();
    for i in 0..100 {
        let (t, o, h, l, c, v) = make_row(i);
        prepend_t.push(t);
        prepend_o.push(o);
        prepend_h.push(h);
        prepend_l.push(l);
        prepend_c.push(c);
        prepend_v.push(v);
    }
    let del_start = (base + 300 * 60) as f64;
    let del_end = (base + 305 * 60) as f64;
    let res_joint = live
        .commit_series_patches(&[
            SeriesDataPatch {
                series_id: price,
                mode: SeriesPatchMode::Merge,
                times: &prepend_t,
                open: &prepend_o,
                high: &prepend_h,
                low: &prepend_l,
                close: &prepend_c,
                colors: None,
                replace_range: Some((del_start, del_end)),
            },
            SeriesDataPatch {
                series_id: volume,
                mode: SeriesPatchMode::Merge,
                times: &prepend_t,
                open: &prepend_v,
                high: &prepend_v,
                low: &prepend_v,
                close: &prepend_v,
                colors: None,
                replace_range: Some((del_start, del_end)),
            },
        ])
        .unwrap();
    assert!(res_joint.changed);
    // Strict single-reindex guarantee even with two structurally changed resampled targets!
    assert_eq!(res_joint.reindex_count, 1);

    // Build expected ground truth arrays matching the exact same final history.
    let mut clean_t = Vec::new();
    let mut clean_o = Vec::new();
    let mut clean_h = Vec::new();
    let mut clean_l = Vec::new();
    let mut clean_c = Vec::new();
    let mut clean_v = Vec::new();
    for i in 0..100 {
        clean_t.push(prepend_t[i]);
        clean_o.push(prepend_o[i]);
        clean_h.push(prepend_h[i]);
        clean_l.push(prepend_l[i]);
        clean_c.push(prepend_c[i]);
        clean_v.push(prepend_v[i]);
    }
    for j in 0..times.len() {
        if times[j] >= del_start && times[j] < del_end {
            continue;
        }
        clean_t.push(times[j]);
        clean_o.push(open[j]);
        clean_h.push(high[j]);
        clean_l.push(low[j]);
        clean_c.push(close[j]);
        clean_v.push(vol[j]);
    }

    let (
        mut clean,
        c_price,
        c_volume,
        c_sma,
        c_ema,
        c_chained_ema,
        c_vol_study,
        c_mtf_ema,
        c_mtf_vol,
        c_resampled_p,
        c_resampled_v,
        c_resampled_ema,
        c_resampled_vol_study,
        c_vp_id,
    ) = build_chart(&clean_t, &clean_o, &clean_h, &clean_l, &clean_c, &clean_v);

    live.fit_content();
    clean.fit_content();
    let _ = live.build_frame();
    let _ = clean.build_frame();

    let assert_series_eq = |label: &str, a: SeriesId, b: SeriesId| {
        let (ta, va) = live.data.series_data(a).unwrap();
        let (tb, vb) = clean.data.series_data(b).unwrap();
        assert_eq!(ta, tb, "{label} timestamps mismatch");
        for col in 0..4 {
            assert_eq!(va[col].len(), vb[col].len(), "{label} col {col} len");
            for (idx, (&x, &y)) in va[col].iter().zip(vb[col]).enumerate() {
                if x.is_nan() && y.is_nan() {
                    continue;
                }
                assert!(
                    (x - y).abs() < 1e-9,
                    "{label} col {col} row {idx}: live={x} vs clean={y}"
                );
            }
        }
    };

    assert_series_eq("price", price, c_price);
    assert_series_eq("volume", volume, c_volume);
    assert_series_eq("sma", sma, c_sma);
    assert_series_eq("ema", ema, c_ema);
    assert_series_eq("chained_ema", chained_ema, c_chained_ema);
    assert_series_eq("vol_hist", vol_study[0], c_vol_study[0]);
    assert_series_eq("vol_ma", vol_study[1], c_vol_study[1]);
    assert_series_eq("mtf_ema", mtf_ema, c_mtf_ema);
    assert_series_eq("mtf_vol_hist", mtf_vol[0], c_mtf_vol[0]);
    assert_series_eq("mtf_vol_ma", mtf_vol[1], c_mtf_vol[1]);
    assert_series_eq("resampled_p", resampled_p, c_resampled_p);
    assert_series_eq("resampled_v", resampled_v, c_resampled_v);
    assert_series_eq("resampled_ema", resampled_ema, c_resampled_ema);
    assert_series_eq(
        "resampled_vol_ma",
        resampled_vol_study[1],
        c_resampled_vol_study[1],
    );

    // Heikin Ashi exact parity across all rows.
    for row in 0..clean_t.len() {
        let ha_live = live.heikin_ashi_row(price, row).unwrap();
        let ha_clean = clean.heikin_ashi_row(c_price, row).unwrap();
        for col in 0..4 {
            assert!(
                (ha_live[col] - ha_clean[col]).abs() < 1e-9,
                "heikin ashi row {row} col {col}: live={} vs clean={}",
                ha_live[col],
                ha_clean[col]
            );
        }
    }

    // Volume Profile indicator exact parity.
    let vp_live = &live
        .volume_profile_indicator_snapshot(vp_id)
        .unwrap()
        .profile;
    let vp_clean = &clean
        .volume_profile_indicator_snapshot(c_vp_id)
        .unwrap()
        .profile;
    assert_eq!(vp_live.bar_count, vp_clean.bar_count);
    assert!((vp_live.total_volume - vp_clean.total_volume).abs() < 1e-9);
    assert_eq!(vp_live.poc_index, vp_clean.poc_index);
    assert_eq!(vp_live.rows.len(), vp_clean.rows.len());

    // Direct candle volume profile & anchored VWAP parity.
    let prof_req = |p, v| ProfileRequest {
        source: ProfileSource::Candles {
            price_series: p,
            volume_series: v,
        },
        start_timestamp_micros: base * 1_000_000,
        end_timestamp_micros: (base + total as i64 * 60) * 1_000_000,
        tick_size: 0.5,
        row_count: 32,
        value_area_percent: 70.0,
    };
    let live_prof = live
        .volume_profile_snapshot(&prof_req(price, volume))
        .unwrap();
    let clean_prof = clean
        .volume_profile_snapshot(&prof_req(c_price, c_volume))
        .unwrap();
    assert!((live_prof.total_volume - clean_prof.total_volume).abs() < 1e-9);
    assert_eq!(live_prof.poc, clean_prof.poc);

    let live_vwap = live
        .anchored_vwap(
            ProfileSource::Candles {
                price_series: price,
                volume_series: volume,
            },
            base * 1_000_000,
            (base + total as i64 * 60) * 1_000_000,
            1.0,
        )
        .unwrap();
    let clean_vwap = clean
        .anchored_vwap(
            ProfileSource::Candles {
                price_series: c_price,
                volume_series: c_volume,
            },
            base * 1_000_000,
            (base + total as i64 * 60) * 1_000_000,
            1.0,
        )
        .unwrap();
    assert_eq!(live_vwap, clean_vwap);
}

#[test]
fn e02_synthetic_projections_historical_correction_prepend_and_deletion_match_clean_rebuild() {
    let base = 1_700_000_000i64;
    let make_bar = |idx: i64| -> SyntheticSourceBar {
        let wave = (idx as f64 * 0.45).sin() * 5.0 + (idx as f64 * 0.13).cos() * 3.0;
        let open = 100.0 + wave;
        let close = open + ((idx % 5) as f64 - 2.0) * 1.4;
        let high = open.max(close) + 1.2;
        let low = open.min(close) - 1.1;
        SyntheticSourceBar {
            timestamp_micros: (base + idx * 60) * 1_000_000,
            open,
            high,
            low,
            close,
        }
    };

    let configs = [
        SyntheticBarOptions::RenkoFixed {
            box_size: 1.5,
            source: SyntheticPriceSource::Close,
            wicks: true,
        },
        SyntheticBarOptions::RenkoAtr {
            period: 5,
            source: SyntheticPriceSource::Close,
            wicks: true,
        },
        SyntheticBarOptions::LineBreak { lines: 3 },
        SyntheticBarOptions::Kagi {
            reversal_size: 2.0,
            reversal_mode: KagiReversalMode::Absolute,
        },
        SyntheticBarOptions::PointAndFigure {
            box_size: 1.0,
            reversal_boxes: 3,
            source: SyntheticPriceSource::HighLow,
        },
    ];

    for options in configs {
        let mut live = ChartEngine::new(800.0, 400.0, 1.0);
        live.configure_synthetic_bar_series(0, options).unwrap();
        let ema = live.add_ema(0, 3).unwrap();

        let initial: Vec<SyntheticSourceBar> = (10..50).map(make_bar).collect();
        live.set_synthetic_bar_source(0, initial).unwrap();

        // 1. Pure tail append via merge_synthetic_bar_source keeps incremental path.
        let tail_bars: Vec<SyntheticSourceBar> = (50..55).map(make_bar).collect();
        let tail_res = live
            .merge_synthetic_bar_source(0, &tail_bars, None)
            .unwrap();
        assert!(tail_res.changed);
        assert!(!tail_res.full_rebuild);
        assert_eq!(tail_res.inserted, 5);

        // 2. Historical prepend (0..10) + interior correction at idx 25 + deletion of 35..38.
        let mut patch_bars: Vec<SyntheticSourceBar> = (0..10).map(make_bar).collect();
        let mut corrected = make_bar(25);
        corrected.close += 6.0;
        corrected.high = corrected.high.max(corrected.close) + 0.5;
        patch_bars.push(corrected);
        let del_start_us = (base + 35 * 60) * 1_000_000;
        let del_end_us = (base + 38 * 60) * 1_000_000;
        let merge_res = live
            .merge_synthetic_bar_source(0, &patch_bars, Some((del_start_us, del_end_us)))
            .unwrap();
        assert!(merge_res.changed);
        assert!(merge_res.full_rebuild);
        assert_eq!(merge_res.inserted, 10);
        assert_eq!(merge_res.updated, 1);
        assert_eq!(merge_res.deleted, 3);

        // 3. Reject malformed synthetic patch via commit_series_patches without mutating state.
        let rev_before = live.data_revision();
        let bars_before = live.synthetic_bars(0).unwrap().to_vec();
        let bad_err = live
            .commit_series_patches(&[SeriesDataPatch {
                series_id: 0,
                mode: SeriesPatchMode::Merge,
                times: &[(base + 56 * 60) as f64],
                open: &[100.0],
                high: &[90.0], // invalid OHLC: high < open
                low: &[95.0],
                close: &[98.0],
                colors: None,
                replace_range: None,
            }])
            .unwrap_err();
        assert!(matches!(bad_err, ValidationError::InvalidRows { .. }));
        assert_eq!(live.data_revision(), rev_before);
        assert_eq!(live.synthetic_bars(0).unwrap(), bars_before.as_slice());

        // 4. Compare against a clean rebuild with identical final source bars.
        let mut expected_source: Vec<SyntheticSourceBar> = (0..55)
            .filter(|&idx| !(35..38).contains(&idx))
            .map(|idx| if idx == 25 { corrected } else { make_bar(idx) })
            .collect();
        expected_source.sort_by_key(|b| b.timestamp_micros);

        let mut clean = ChartEngine::new(800.0, 400.0, 1.0);
        clean.configure_synthetic_bar_series(0, options).unwrap();
        let clean_ema = clean.add_ema(0, 3).unwrap();
        clean.set_synthetic_bar_source(0, expected_source).unwrap();

        assert_eq!(
            live.synthetic_bars(0).unwrap(),
            clean.synthetic_bars(0).unwrap(),
            "synthetic bars mismatch for {options:?}"
        );
        let (_, live_ema_cols) = live.data.series_data(ema).unwrap();
        let (_, clean_ema_cols) = clean.data.series_data(clean_ema).unwrap();
        assert_eq!(live_ema_cols[3].len(), clean_ema_cols[3].len());
        for (i, (&a, &b)) in live_ema_cols[3].iter().zip(clean_ema_cols[3]).enumerate() {
            if a.is_nan() && b.is_nan() {
                continue;
            }
            assert!(
                (a - b).abs() < 1e-9,
                "synthetic EMA row {i} mismatch for {options:?}: {a} vs {b}"
            );
        }
    }
}

#[test]
fn e02_max_points_prepend_at_capacity_correction_replay_coupled_ohlcv_and_repeated_eviction() {
    let base = 1_700_000_000i64;
    let ts = |i: i64| (base + i * 60) as f64;
    let ts_i = |i: i64| base + i * 60;

    // 1. Prepend below capacity, prepend AT capacity, and prepend AT capacity + surviving correction.
    let mut engine = ChartEngine::new(800.0, 400.0, 1.0);
    let price = 0;
    let volume = engine.add_series(SeriesKind::Histogram);
    assert!(engine.set_series_volume_source(price, Some(volume)));
    assert!(engine.set_series_max_points(price, Some(100)));

    // Load 80 bars (120..200) into both coupled series.
    let t_init: Vec<f64> = (120..200).map(ts).collect();
    let p_init: Vec<f64> = (120..200).map(|i| 100.0 + i as f64 * 0.1).collect();
    let v_init: Vec<f64> = (120..200).map(|i| 10.0 + i as f64).collect();
    engine
        .commit_series_patches(&[
            SeriesDataPatch {
                series_id: price,
                mode: SeriesPatchMode::Replace,
                times: &t_init,
                open: &p_init,
                high: &p_init,
                low: &p_init,
                close: &p_init,
                colors: None,
                replace_range: None,
            },
            SeriesDataPatch {
                series_id: volume,
                mode: SeriesPatchMode::Replace,
                times: &t_init,
                open: &v_init,
                high: &v_init,
                low: &v_init,
                close: &v_init,
                colors: None,
                replace_range: None,
            },
        ])
        .unwrap();

    // Prepend 40 older bars (80..120) -> 120 total > cap 100 -> keeps 100..200, evicts 80..100 (20 bars)
    // and keeps coupled volume aligned to 100..200!
    let t_pre1: Vec<f64> = (80..120).map(ts).collect();
    let p_pre1: Vec<f64> = (80..120).map(|i| 100.0 + i as f64 * 0.1).collect();
    let v_pre1: Vec<f64> = (80..120).map(|i| 10.0 + i as f64).collect();
    let pre1 = engine
        .commit_series_patches(&[
            SeriesDataPatch {
                series_id: price,
                mode: SeriesPatchMode::Merge,
                times: &t_pre1,
                open: &p_pre1,
                high: &p_pre1,
                low: &p_pre1,
                close: &p_pre1,
                colors: None,
                replace_range: None,
            },
            SeriesDataPatch {
                series_id: volume,
                mode: SeriesPatchMode::Merge,
                times: &t_pre1,
                open: &v_pre1,
                high: &v_pre1,
                low: &v_pre1,
                close: &v_pre1,
                colors: None,
                replace_range: None,
            },
        ])
        .unwrap();
    assert_eq!(pre1.reindex_count, 1);
    assert_eq!(pre1.series[0].evicted, 20);
    assert_eq!(pre1.series[0].evicted_start_time, Some(ts_i(80)));
    assert_eq!(pre1.series[0].evicted_end_time, Some(ts_i(99)));
    assert_eq!(pre1.series[0].retained_start_time, Some(ts_i(100)));
    assert_eq!(pre1.series[0].retained_end_time, Some(ts_i(199)));
    assert_eq!(pre1.series[0].total_rows, 100);
    // Coupled volume was also trimmed to 100..200 with exact eviction bounds!
    assert_eq!(pre1.series[1].evicted, 20);
    assert_eq!(pre1.series[1].evicted_start_time, Some(ts_i(80)));
    assert_eq!(pre1.series[1].evicted_end_time, Some(ts_i(99)));
    assert_eq!(pre1.series[1].retained_start_time, Some(ts_i(100)));
    assert_eq!(pre1.series[1].total_rows, 100);
    assert_eq!(
        engine.data.series_data(price).unwrap().0,
        engine.data.series_data(volume).unwrap().0
    );

    // Prepend 30 strictly older bars (50..80) while ALREADY AT CAPACITY (100 rows):
    // must NOT lose any retained newer bar (100..200 stay intact!), 0 reindex, exact eviction bounds!
    let t_pre2: Vec<f64> = (50..80).map(ts).collect();
    let p_pre2 = vec![95.0; 30];
    let rev_before_cap_prepend = engine.data_revision();
    let pre2 = engine
        .merge_series_history(price, &t_pre2, &p_pre2, &p_pre2, &p_pre2, &p_pre2, None)
        .unwrap();
    assert!(!pre2.changed);
    assert_eq!(pre2.reindex_count, 0);
    assert_eq!(pre2.evicted, 30);
    assert_eq!(pre2.evicted_start_time, Some(ts_i(50)));
    assert_eq!(pre2.evicted_end_time, Some(ts_i(79)));
    assert_eq!(pre2.retained_start_time, Some(ts_i(100)));
    assert_eq!(pre2.retained_end_time, Some(ts_i(199)));
    assert_eq!(pre2.total_rows, 100);
    assert_eq!(engine.data_revision(), rev_before_cap_prepend);
    assert_eq!(
        engine
            .series_last_eviction(price)
            .unwrap()
            .evicted_start_time,
        Some(ts_i(50))
    );

    // Prepend at capacity + interior correction on surviving bar 150:
    // updates 150 in place with 0 reindex, evicts 50..80, retains 100..200!
    let mut t_pre3 = t_pre2.clone();
    t_pre3.push(ts(150));
    let mut p_pre3 = vec![95.0; 30];
    p_pre3.push(555.0);
    let pre3 = engine
        .merge_series_history(price, &t_pre3, &p_pre3, &p_pre3, &p_pre3, &p_pre3, None)
        .unwrap();
    assert!(pre3.changed);
    assert_eq!(pre3.reindex_count, 0);
    assert_eq!(pre3.evicted, 30);
    assert_eq!(pre3.total_rows, 100);
    assert_eq!(engine.data.series_data(price).unwrap().1[3][50], 555.0);

    // 2. Replay + max_points: canonical storage stays strictly <= max_points even while
    // replay hides future appends, and visible outputs match a clean chart at the same cutoff!
    let ema = engine.add_ema(price, 5).unwrap();
    assert!(engine.series_apply_options_json(price, r#"{"heikin_ashi":true}"#));
    let vp_id = engine
        .add_volume_profile_indicator(
            price,
            volume,
            VolumeProfileIndicatorOptions {
                rows: 8,
                ..Default::default()
            },
        )
        .unwrap();
    let cutoff_sec = ts_i(170);
    engine
        .set_replay_clock_micros(Some(cutoff_sec * 1_000_000))
        .unwrap();
    assert_eq!(
        *engine.data.series_data(price).unwrap().0.last().unwrap(),
        cutoff_sec
    );

    // Stream 25 future bars (200..225) past the replay cutoff; canonical cap (100) must trigger
    // eviction without leaking future bars into the replay view!
    for idx in 200..225 {
        let t = [ts(idx)];
        let p = [200.0 + idx as f64];
        let v = [30.0 + idx as f64];
        engine
            .commit_series_patches(&[
                SeriesDataPatch {
                    series_id: price,
                    mode: SeriesPatchMode::Merge,
                    times: &t,
                    open: &p,
                    high: &p,
                    low: &p,
                    close: &p,
                    colors: None,
                    replace_range: None,
                },
                SeriesDataPatch {
                    series_id: volume,
                    mode: SeriesPatchMode::Merge,
                    times: &t,
                    open: &v,
                    high: &v,
                    low: &v,
                    close: &v,
                    colors: None,
                    replace_range: None,
                },
            ])
            .unwrap();
        assert!(engine.data.series_canonical_len(price).unwrap() <= 100);
        assert!(engine.data.series_canonical_len(volume).unwrap() <= 100);
        assert_eq!(
            engine.data.series_all_times(price).unwrap(),
            engine.data.series_all_times(volume).unwrap(),
            "coupled OHLCV canonical timestamps drifted at idx={idx}"
        );
        // Zero future leakage: newest visible bar stays <= cutoff_sec!
        assert!(
            engine
                .data
                .series_data(price)
                .unwrap()
                .0
                .last()
                .is_none_or(|&t| t <= cutoff_sec)
        );
    }

    // Compare replay projection (EMA, HA, VolumeProfile) against clean chart with identical
    // retained canonical window at the same replay cutoff!
    let retained_times_i = engine.data.series_all_times(price).unwrap().to_vec();
    let retained_times_f: Vec<f64> = retained_times_i.iter().map(|&t| t as f64).collect();
    engine.set_replay_clock_micros(None).unwrap();
    let full_p = engine.data.series_data(price).unwrap().1[3].to_vec();
    let full_v = engine.data.series_data(volume).unwrap().1[3].to_vec();
    engine
        .set_replay_clock_micros(Some(cutoff_sec * 1_000_000))
        .unwrap();

    let mut fresh = ChartEngine::new(800.0, 400.0, 1.0);
    let f_vol = fresh.add_series(SeriesKind::Histogram);
    assert!(fresh.set_series_volume_source(0, Some(f_vol)));
    assert!(fresh.series_apply_options_json(0, r#"{"heikin_ashi":true}"#));
    let f_ema = fresh.add_ema(0, 5).unwrap();
    let f_vp = fresh
        .add_volume_profile_indicator(
            0,
            f_vol,
            VolumeProfileIndicatorOptions {
                rows: 8,
                ..Default::default()
            },
        )
        .unwrap();
    fresh
        .commit_series_patches(&[
            SeriesDataPatch {
                series_id: 0,
                mode: SeriesPatchMode::Replace,
                times: &retained_times_f,
                open: &full_p,
                high: &full_p,
                low: &full_p,
                close: &full_p,
                colors: None,
                replace_range: None,
            },
            SeriesDataPatch {
                series_id: f_vol,
                mode: SeriesPatchMode::Replace,
                times: &retained_times_f,
                open: &full_v,
                high: &full_v,
                low: &full_v,
                close: &full_v,
                colors: None,
                replace_range: None,
            },
        ])
        .unwrap();
    fresh
        .set_replay_clock_micros(Some(cutoff_sec * 1_000_000))
        .unwrap();
    engine.fit_content();
    fresh.fit_content();
    assert_eq!(
        engine.data.series_data(ema).unwrap().1[3],
        fresh.data.series_data(f_ema).unwrap().1[3]
    );
    assert_eq!(
        engine.heikin_ashi_row(price, 0),
        fresh.heikin_ashi_row(0, 0)
    );
    assert!(
        (engine
            .volume_profile_indicator_snapshot(vp_id)
            .unwrap()
            .profile
            .total_volume
            - fresh
                .volume_profile_indicator_snapshot(f_vp)
                .unwrap()
                .profile
                .total_volume)
            .abs()
            < 1e-9
    );

    // 3. Repeated load & eviction stress: 50 cycles must bound retained elements and memory.
    engine.set_replay_clock_micros(None).unwrap();
    let mut tip = 225i64;
    for cycle in 0..50 {
        let batch_t: Vec<f64> = (tip..tip + 15).map(ts).collect();
        let batch_p: Vec<f64> = (tip..tip + 15).map(|i| 150.0 + (i % 40) as f64).collect();
        let batch_v: Vec<f64> = (tip..tip + 15).map(|i| 100.0 + (i % 25) as f64).collect();
        tip += 15;
        let commit = engine
            .commit_series_patches(&[
                SeriesDataPatch {
                    series_id: price,
                    mode: SeriesPatchMode::Merge,
                    times: &batch_t,
                    open: &batch_p,
                    high: &batch_p,
                    low: &batch_p,
                    close: &batch_p,
                    colors: None,
                    replace_range: None,
                },
                SeriesDataPatch {
                    series_id: volume,
                    mode: SeriesPatchMode::Merge,
                    times: &batch_t,
                    open: &batch_v,
                    high: &batch_v,
                    low: &batch_v,
                    close: &batch_v,
                    colors: None,
                    replace_range: None,
                },
            ])
            .unwrap();
        let p_len = engine.data.series_canonical_len(price).unwrap();
        let v_len = engine.data.series_canonical_len(volume).unwrap();
        assert!(p_len <= 100, "cycle {cycle}: price exceeded cap ({p_len})");
        assert!(v_len <= 100, "cycle {cycle}: volume exceeded cap ({v_len})");
        assert_eq!(
            engine.data.series_all_times(price).unwrap(),
            engine.data.series_all_times(volume).unwrap(),
            "cycle {cycle}: coupled timestamps misaligned"
        );
        if commit.series[0].evicted > 0 {
            assert!(commit.series[0].evicted_start_time.is_some());
            assert!(commit.series[0].evicted_end_time.is_some());
            assert!(
                commit.series[0].evicted_end_time.unwrap()
                    < commit.series[0].retained_start_time.unwrap()
            );
        }
    }
    assert!(engine.data.merged_times().len() <= 100);

    // 4. Coupled OHLCV retention floor persists across hysteresis gaps (Finding 2 regression):
    // max_points = 64 -> eviction trims price to 62 rows and volume to 61 rows -> subsequent
    // volume-only historical patch attempting to restore 3 evicted timestamps must be trimmed
    // so volume never extends earlier than retained price history.
    let mut coupled = ChartEngine::new(800.0, 400.0, 1.0);
    let c_price = 0;
    let c_vol = coupled.add_series(SeriesKind::Histogram);
    assert!(coupled.set_series_volume_source(c_price, Some(c_vol)));
    assert!(coupled.set_series_max_points(c_price, Some(64)));

    let p_times: Vec<f64> = (0..64).map(ts).collect();
    let p_vals = vec![100.0; 64];
    // Volume omits timestamp 3 (so after evicting 0..3, price has 62 rows 3..=64 and volume 61).
    let v_times: Vec<f64> = (0..64).filter(|&i| i != 3).map(ts).collect();
    let v_vals = vec![50.0; v_times.len()];
    coupled
        .commit_series_patches(&[
            SeriesDataPatch {
                series_id: c_price,
                mode: SeriesPatchMode::Replace,
                times: &p_times,
                open: &p_vals,
                high: &p_vals,
                low: &p_vals,
                close: &p_vals,
                colors: None,
                replace_range: None,
            },
            SeriesDataPatch {
                series_id: c_vol,
                mode: SeriesPatchMode::Replace,
                times: &v_times,
                open: &v_vals,
                high: &v_vals,
                low: &v_vals,
                close: &v_vals,
                colors: None,
                replace_range: None,
            },
        ])
        .unwrap();

    // Price append triggers hysteresis eviction (65 > 64 -> keep = 64 - 2 = 62 -> rows 3..=64).
    let append_res = coupled
        .commit_series_patches(&[
            SeriesDataPatch {
                series_id: c_price,
                mode: SeriesPatchMode::Merge,
                times: &[ts(64)],
                open: &[101.0],
                high: &[101.0],
                low: &[101.0],
                close: &[101.0],
                colors: None,
                replace_range: None,
            },
            SeriesDataPatch {
                series_id: c_vol,
                mode: SeriesPatchMode::Merge,
                times: &[ts(64)],
                open: &[60.0],
                high: &[60.0],
                low: &[60.0],
                close: &[60.0],
                colors: None,
                replace_range: None,
            },
        ])
        .unwrap();
    assert_eq!(append_res.series[0].total_rows, 62);
    assert_eq!(append_res.series[0].retained_start_time, Some(ts_i(3)));
    assert_eq!(append_res.series[1].total_rows, 61);
    assert_eq!(append_res.series[1].retained_start_time, Some(ts_i(4)));

    // Now price is at 62 (< 64, inside hysteresis gap). A volume-only historical patch attempts
    // to restore evicted timestamps 0, 1, 2 (and also fills missing bar 3 inside retained range).
    let restore_t = [ts(0), ts(1), ts(2), ts(3)];
    let restore_v = [99.0; 4];
    let vol_restore = coupled
        .commit_series_patches(&[SeriesDataPatch {
            series_id: c_vol,
            mode: SeriesPatchMode::Merge,
            times: &restore_t,
            open: &restore_v,
            high: &restore_v,
            low: &restore_v,
            close: &restore_v,
            colors: None,
            replace_range: None,
        }])
        .unwrap();
    assert_eq!(vol_restore.series[0].evicted, 3);
    assert_eq!(vol_restore.series[0].evicted_start_time, Some(ts_i(0)));
    assert_eq!(vol_restore.series[0].evicted_end_time, Some(ts_i(2)));
    assert_eq!(vol_restore.series[0].retained_start_time, Some(ts_i(3)));
    assert_eq!(
        coupled.data.series_all_times(c_vol).unwrap(),
        coupled.data.series_all_times(c_price).unwrap(),
        "volume must never extend earlier than retained price history across hysteresis gaps"
    );
}

// =================================================================================================
// E03 · Exchange sessions and calendar aggregation
// =================================================================================================

fn e03_utc(year: i32, month: u32, day: u32, hour: i64, minute: i64) -> i64 {
    TradingDate::from_ymd(year, month, day)
        .expect("valid civil date")
        .days_since_epoch()
        * 86_400
        + hour * 3_600
        + minute * 60
}

fn e03_date(s: &str) -> TradingDate {
    TradingDate::parse(s).expect("valid trading date")
}

#[test]
fn e03_24_7_market_aggregates_weekends_intraday_daily_weekly_vwap_and_mtf() {
    let mut engine = ChartEngine::new(900.0, 500.0, 1.0);
    let source = engine.add_series(SeriesKind::Candlestick);
    let volume = engine.add_series(SeriesKind::Histogram);
    let intraday_target = engine.add_series(SeriesKind::Candlestick);
    let daily_target = engine.add_series(SeriesKind::Candlestick);
    let weekly_target = engine.add_series(SeriesKind::Candlestick);
    let daily_vol = engine.add_series(SeriesKind::Histogram);

    // 4 contiguous 24h UTC days: Fri 2026-03-06, Sat 2026-03-07, Sun 2026-03-08, Mon 2026-03-09.
    let days = ["2026-03-06", "2026-03-07", "2026-03-08", "2026-03-09"];
    let boundaries: Vec<ResampleBoundary> = days
        .iter()
        .enumerate()
        .map(|(idx, d)| {
            let td = e03_date(d);
            let start = td.days_since_epoch() * 86_400;
            ResampleBoundary::new(start, start + 86_400, (idx + 1) as u64).with_trading_date(td)
        })
        .collect();

    // Hourly bars across all 4 days (96 bars total, including Saturday and Sunday).
    let start_ts = boundaries[0].start_time;
    let mut times = Vec::with_capacity(96);
    let mut opens = Vec::with_capacity(96);
    let mut highs = Vec::with_capacity(96);
    let mut lows = Vec::with_capacity(96);
    let mut closes = Vec::with_capacity(96);
    let mut vols = Vec::with_capacity(96);
    for h in 0..96_i64 {
        let px = 50_000.0 + (h as f64) * 10.0;
        times.push((start_ts + h * 3_600) as f64);
        opens.push(px);
        highs.push(px + 5.0);
        lows.push(px - 5.0);
        closes.push(px + 2.0);
        vols.push(10.0 + (h % 6) as f64);
    }
    engine
        .set_series_data(source, &times, &opens, &highs, &lows, &closes)
        .unwrap();
    engine
        .set_series_data(volume, &times, &vols, &vols, &vols, &vols)
        .unwrap();

    // 4H intraday, Daily, Weekly resampled targets.
    engine
        .configure_resampled_series(
            source,
            Some(volume),
            intraday_target,
            None,
            ResampleOptions::intraday(4 * 3_600, boundaries.clone()),
        )
        .unwrap();
    engine
        .configure_resampled_series(
            source,
            Some(volume),
            daily_target,
            Some(daily_vol),
            ResampleOptions::daily(boundaries.clone()),
        )
        .unwrap();
    engine
        .configure_resampled_series(
            source,
            Some(volume),
            weekly_target,
            None,
            ResampleOptions::weekly(boundaries.clone()),
        )
        .unwrap();

    let h4 = engine.resampled_bars(intraday_target).unwrap();
    assert_eq!(h4.len(), 24, "4 days x 6 four-hour bars");
    assert_eq!(h4[0].start_time, start_ts);
    assert_eq!(h4[0].end_time, start_ts + 4 * 3_600);
    assert!(!h4[0].is_partial);
    assert!(
        h4.last().unwrap().is_partial,
        "last 4H bar closes 1h after final 23:00 bar"
    );

    let daily = engine.resampled_bars(daily_target).unwrap();
    assert_eq!(
        daily.len(),
        4,
        "Fri, Sat, Sun, Mon all present in 24/7 market"
    );
    assert_eq!(
        daily.iter().map(|b| b.trading_date).collect::<Vec<_>>(),
        days.iter().map(|d| Some(e03_date(d))).collect::<Vec<_>>()
    );
    for (idx, bar) in daily.iter().enumerate() {
        assert_eq!(bar.start_time, boundaries[idx].start_time);
        assert_eq!(bar.end_time, boundaries[idx].end_time);
        assert_eq!(bar.source_rows, 24);
    }

    // Weekly: Fri+Sat+Sun belong to week of Mon 2026-03-02; Mon 2026-03-09 starts a new week.
    let weekly = engine.resampled_bars(weekly_target).unwrap();
    assert_eq!(weekly.len(), 2);
    assert_eq!(weekly[0].source_rows, 72);
    assert_eq!(weekly[0].start_time, boundaries[0].start_time);
    assert_eq!(weekly[0].end_time, boundaries[2].end_time);
    assert_eq!(weekly[1].source_rows, 24);
    assert_eq!(weekly[1].start_time, boundaries[3].start_time);
    assert_eq!(weekly[1].end_time, boundaries[3].end_time);

    // Session VWAP resets daily at 00:00Z across the weekend.
    let vwap = engine
        .periodic_vwap(&PeriodicVwapRequest {
            source: ProfileSource::Candles {
                price_series: source,
                volume_series: volume,
            },
            boundaries: boundaries.clone(),
            reset_period: VwapResetPeriod::Day,
            session_filter: SessionFilter::regular(),
            band_multiplier: 1.0,
        })
        .unwrap();
    assert_eq!(vwap.len(), 4);
    for (idx, bucket) in vwap.iter().enumerate() {
        assert_eq!(bucket.start_time, boundaries[idx].start_time);
        assert_eq!(bucket.end_time, boundaries[idx].end_time);
        assert_eq!(bucket.points.len(), 24);
        // First bar of each day resets VWAP exactly to that bar's typical price (H+L+C)/3.
        let row = idx * 24;
        let expected_first = (highs[row] + lows[row] + closes[row]) / 3.0;
        assert!((bucket.points[0].vwap - expected_first).abs() < 1e-9);
    }

    // Calendar 4H MTF matches fixed UTC 4H MTF on a 24/7 UTC market.
    let utc_mtf =
        engine.add_mtf_indicator(source, 4 * 3_600, IndicatorKind::Sma { period: 2 }, None);
    let cal_mtf = engine.add_mtf_indicator_with_config(
        source,
        MtfConfig::calendar_intraday(4 * 3_600, boundaries),
        IndicatorKind::Sma { period: 2 },
        None,
    );
    assert_eq!(
        engine.data.series_data(utc_mtf[0]).unwrap().1[3],
        engine.data.series_data(cal_mtf[0]).unwrap().1[3]
    );
}

#[test]
fn e03_new_york_both_dst_transitions_rth_eth_and_auctions() {
    let mut engine = ChartEngine::new(900.0, 500.0, 1.0);
    let source = engine.add_series(SeriesKind::Candlestick);
    let volume = engine.add_series(SeriesKind::Histogram);
    let rth_1h = engine.add_series(SeriesKind::Candlestick);
    let eth_1h = engine.add_series(SeriesKind::Candlestick);
    let rth_daily = engine.add_series(SeriesKind::Candlestick);
    let rth_auctions_daily = engine.add_series(SeriesKind::Candlestick);
    let monthly_target = engine.add_series(SeriesKind::Candlestick);

    // Spring Forward (2026-03-08): Fri 2026-03-06 (EST UTC-5) -> Mon 2026-03-09 (EDT UTC-4)
    // Fall Back (2026-11-01):      Fri 2026-10-30 (EDT UTC-4) -> Mon 2026-11-02 (EST UTC-5)
    let d_spring_fri = e03_date("2026-03-06");
    let d_spring_mon = e03_date("2026-03-09");
    let d_fall_fri = e03_date("2026-10-30");
    let d_fall_mon = e03_date("2026-11-02");

    let boundaries = vec![
        // Fri 2026-03-06 (EST = UTC-5): Pre 09:00-14:28, OpenAuc 14:28-14:30, RTH 14:30-21:00, CloseAuc 21:00-21:05, Post 21:05-01:00+1
        ResampleBoundary::new(e03_utc(2026, 3, 6, 9, 0), e03_utc(2026, 3, 6, 14, 28), 1)
            .with_trading_date(d_spring_fri)
            .with_segment(SessionSegment::PreMarket),
        ResampleBoundary::new(e03_utc(2026, 3, 6, 14, 28), e03_utc(2026, 3, 6, 14, 30), 1)
            .with_trading_date(d_spring_fri)
            .with_segment(SessionSegment::Auction),
        ResampleBoundary::new(e03_utc(2026, 3, 6, 14, 30), e03_utc(2026, 3, 6, 21, 0), 1)
            .with_trading_date(d_spring_fri)
            .with_segment(SessionSegment::Regular),
        ResampleBoundary::new(e03_utc(2026, 3, 6, 21, 0), e03_utc(2026, 3, 6, 21, 5), 1)
            .with_trading_date(d_spring_fri)
            .with_segment(SessionSegment::Auction),
        ResampleBoundary::new(e03_utc(2026, 3, 6, 21, 5), e03_utc(2026, 3, 7, 1, 0), 1)
            .with_trading_date(d_spring_fri)
            .with_segment(SessionSegment::PostMarket),
        // Mon 2026-03-09 (EDT = UTC-4): Pre 08:00-13:30, RTH 13:30-20:00, Post 20:00-00:00+1
        ResampleBoundary::new(e03_utc(2026, 3, 9, 8, 0), e03_utc(2026, 3, 9, 13, 30), 2)
            .with_trading_date(d_spring_mon)
            .with_segment(SessionSegment::PreMarket),
        ResampleBoundary::new(e03_utc(2026, 3, 9, 13, 30), e03_utc(2026, 3, 9, 20, 0), 2)
            .with_trading_date(d_spring_mon)
            .with_segment(SessionSegment::Regular),
        ResampleBoundary::new(e03_utc(2026, 3, 9, 20, 0), e03_utc(2026, 3, 10, 0, 0), 2)
            .with_trading_date(d_spring_mon)
            .with_segment(SessionSegment::PostMarket),
        // Fri 2026-10-30 (EDT = UTC-4): RTH 13:30-20:00
        ResampleBoundary::new(
            e03_utc(2026, 10, 30, 13, 30),
            e03_utc(2026, 10, 30, 20, 0),
            3,
        )
        .with_trading_date(d_fall_fri)
        .with_segment(SessionSegment::Regular),
        // Mon 2026-11-02 (EST = UTC-5): RTH 14:30-21:00
        ResampleBoundary::new(e03_utc(2026, 11, 2, 14, 30), e03_utc(2026, 11, 2, 21, 0), 4)
            .with_trading_date(d_fall_mon)
            .with_segment(SessionSegment::Regular),
    ];

    let rows: &[(i64, f64, f64)] = &[
        // Fri 2026-03-06
        (e03_utc(2026, 3, 6, 13, 0), 99.0, 5.0), // PreMarket
        (e03_utc(2026, 3, 6, 14, 29), 99.5, 10.0), // Opening Auction
        (e03_utc(2026, 3, 6, 14, 30), 100.0, 20.0), // RTH bar 1
        (e03_utc(2026, 3, 6, 20, 45), 105.0, 30.0), // RTH last 30m bucket [20:30, 21:00)
        (e03_utc(2026, 3, 6, 21, 2), 106.0, 15.0), // Closing Auction
        (e03_utc(2026, 3, 6, 21, 30), 107.0, 7.0), // PostMarket
        // Weekend stray row (closed exchange)
        (e03_utc(2026, 3, 8, 12, 0), 999.0, 999.0),
        // Mon 2026-03-09 (EDT: 09:30 NY = 13:30 UTC!)
        (e03_utc(2026, 3, 9, 12, 0), 108.0, 8.0), // PreMarket
        (e03_utc(2026, 3, 9, 13, 30), 110.0, 25.0), // RTH open
        (e03_utc(2026, 3, 9, 19, 45), 115.0, 35.0), // RTH last 30m bucket [19:30, 20:00)
        // Fri 2026-10-30 (EDT: 09:30 NY = 13:30 UTC)
        (e03_utc(2026, 10, 30, 13, 30), 200.0, 40.0),
        (e03_utc(2026, 10, 30, 19, 35), 205.0, 45.0),
        // Mon 2026-11-02 (EST: 09:30 NY = 14:30 UTC)
        (e03_utc(2026, 11, 2, 14, 30), 210.0, 50.0),
        (e03_utc(2026, 11, 2, 20, 35), 215.0, 55.0),
    ];
    let ts: Vec<f64> = rows.iter().map(|&(t, _, _)| t as f64).collect();
    let px: Vec<f64> = rows.iter().map(|&(_, p, _)| p).collect();
    let vol: Vec<f64> = rows.iter().map(|&(_, _, v)| v).collect();
    engine
        .set_series_data(source, &ts, &px, &px, &px, &px)
        .unwrap();
    engine
        .set_series_data(volume, &ts, &vol, &vol, &vol, &vol)
        .unwrap();

    engine
        .configure_resampled_series(
            source,
            Some(volume),
            rth_1h,
            None,
            ResampleOptions::intraday(3_600, boundaries.clone()),
        )
        .unwrap();
    engine
        .configure_resampled_series(
            source,
            Some(volume),
            eth_1h,
            None,
            ResampleOptions {
                session_filter: SessionFilter::extended(),
                ..ResampleOptions::intraday(3_600, boundaries.clone())
            },
        )
        .unwrap();
    engine
        .configure_resampled_series(
            source,
            Some(volume),
            rth_daily,
            None,
            ResampleOptions::daily(boundaries.clone()),
        )
        .unwrap();
    engine
        .configure_resampled_series(
            source,
            Some(volume),
            rth_auctions_daily,
            None,
            ResampleOptions {
                session_filter: SessionFilter::regular().with_auctions(true),
                ..ResampleOptions::daily(boundaries.clone())
            },
        )
        .unwrap();
    engine
        .configure_resampled_series(
            source,
            Some(volume),
            monthly_target,
            None,
            ResampleOptions::monthly(boundaries.clone()),
        )
        .unwrap();

    // RTH 1H alignment across BOTH DST transitions:
    let rth_bars = engine.resampled_bars(rth_1h).unwrap();
    assert_eq!(rth_bars.len(), 8);
    // Spring Fri EST: [14:30, 15:30) and clamped [20:30, 21:00)
    assert_eq!(
        (rth_bars[0].start_time, rth_bars[0].end_time),
        (e03_utc(2026, 3, 6, 14, 30), e03_utc(2026, 3, 6, 15, 30))
    );
    assert_eq!(
        (rth_bars[1].start_time, rth_bars[1].end_time),
        (e03_utc(2026, 3, 6, 20, 30), e03_utc(2026, 3, 6, 21, 0))
    );
    // Spring Mon EDT: shifted 1h earlier in UTC -> [13:30, 14:30) and [19:30, 20:00)
    assert_eq!(
        (rth_bars[2].start_time, rth_bars[2].end_time),
        (e03_utc(2026, 3, 9, 13, 30), e03_utc(2026, 3, 9, 14, 30))
    );
    assert_eq!(
        (rth_bars[3].start_time, rth_bars[3].end_time),
        (e03_utc(2026, 3, 9, 19, 30), e03_utc(2026, 3, 9, 20, 0))
    );
    // Fall Fri EDT: [13:30, 14:30) and [19:30, 20:00)
    assert_eq!(
        (rth_bars[4].start_time, rth_bars[4].end_time),
        (e03_utc(2026, 10, 30, 13, 30), e03_utc(2026, 10, 30, 14, 30))
    );
    assert_eq!(
        (rth_bars[5].start_time, rth_bars[5].end_time),
        (e03_utc(2026, 10, 30, 19, 30), e03_utc(2026, 10, 30, 20, 0))
    );
    // Fall Mon EST: shifted 1h later in UTC -> [14:30, 15:30) and [20:30, 21:00)
    assert_eq!(
        (rth_bars[6].start_time, rth_bars[6].end_time),
        (e03_utc(2026, 11, 2, 14, 30), e03_utc(2026, 11, 2, 15, 30))
    );
    assert_eq!(
        (rth_bars[7].start_time, rth_bars[7].end_time),
        (e03_utc(2026, 11, 2, 20, 30), e03_utc(2026, 11, 2, 21, 0))
    );
    // Weekend stray row 999.0 is excluded.
    assert!(rth_bars.iter().all(|b| b.high < 500.0));

    // ETH includes PreMarket + Regular + PostMarket, excludes Auctions and Weekend!
    let eth_bars = engine.resampled_bars(eth_1h).unwrap();
    assert_eq!(eth_bars.len(), 11, "8 RTH + 2 PreMarket + 1 PostMarket");
    assert_eq!(eth_bars[0].segment, SessionSegment::PreMarket);
    assert_eq!(eth_bars[0].open, 99.0);
    assert!(
        eth_bars
            .iter()
            .all(|b| b.segment != SessionSegment::Auction)
    );

    // Daily RTH vs Daily RTH+Auctions:
    let d_rth = engine.resampled_bars(rth_daily).unwrap();
    let d_auc = engine.resampled_bars(rth_auctions_daily).unwrap();
    assert_eq!(
        (d_rth[0].open, d_rth[0].close, d_rth[0].volume),
        (100.0, 105.0, 50.0)
    );
    assert_eq!(
        (
            d_auc[0].open,
            d_auc[0].close,
            d_auc[0].volume,
            d_auc[0].start_time,
            d_auc[0].end_time
        ),
        (
            99.5,
            106.0,
            75.0,
            e03_utc(2026, 3, 6, 14, 28),
            e03_utc(2026, 3, 6, 21, 5)
        )
    );

    // Monthly: Mar (2026-03-06 + 2026-03-09), Oct (2026-10-30), Nov (2026-11-02).
    let monthly = engine.resampled_bars(monthly_target).unwrap();
    assert_eq!(monthly.len(), 3);
    assert_eq!((monthly[0].open, monthly[0].close), (100.0, 115.0));
    assert_eq!((monthly[1].open, monthly[1].close), (200.0, 205.0));
    assert_eq!((monthly[2].open, monthly[2].close), (210.0, 215.0));

    // Profiles & VWAP honor SessionFilter identically (RTH vs RTH+Auctions vs Extended).
    let src = ProfileSource::Candles {
        price_series: source,
        volume_series: volume,
    };
    let prof_rth = engine
        .periodic_volume_profiles_filtered(
            src,
            &boundaries,
            SessionFilter::regular(),
            0.5,
            16,
            70.0,
        )
        .unwrap();
    let prof_auc = engine
        .periodic_volume_profiles_filtered(
            src,
            &boundaries,
            SessionFilter::regular().with_auctions(true),
            0.5,
            16,
            70.0,
        )
        .unwrap();
    let prof_eth = engine
        .periodic_volume_profiles_filtered(
            src,
            &boundaries,
            SessionFilter::extended(),
            0.5,
            16,
            70.0,
        )
        .unwrap();
    assert_eq!(prof_rth[0].total_volume, 50.0);
    assert_eq!(prof_rth[0].trading_date, Some(d_spring_fri));
    assert_eq!(prof_auc[0].total_volume, 75.0);
    assert_eq!(prof_eth[0].total_volume, 62.0); // 5 + 20 + 30 + 7 (excludes auctions 10 + 15)
}

#[test]
fn e03_holiday_early_close_and_open_session_gap_vs_closed_exchange() {
    let mut engine = ChartEngine::new(900.0, 500.0, 1.0);
    let source = engine.add_series(SeriesKind::Candlestick);
    let ws_target = engine.add_series(SeriesKind::Candlestick);
    let cf_target = engine.add_series(SeriesKind::Candlestick);
    let confirmed_target = engine.add_series(SeriesKind::Candlestick);

    // Thanksgiving week 2026 (EST = UTC-5):
    // Wed 2026-11-25: full RTH 14:30-21:00 UTC
    // Thu 2026-11-26: HOLIDAY (closed — no boundary!)
    // Fri 2026-11-27: EARLY CLOSE 14:30-18:00 UTC (09:30-13:00 EST)
    // Mon 2026-11-30: full RTH 14:30-21:00 UTC
    let boundaries = vec![
        ResampleBoundary::new(
            e03_utc(2026, 11, 25, 14, 30),
            e03_utc(2026, 11, 25, 21, 0),
            1,
        )
        .with_trading_date(e03_date("2026-11-25")),
        ResampleBoundary::new(
            e03_utc(2026, 11, 27, 14, 30),
            e03_utc(2026, 11, 27, 18, 0),
            2,
        )
        .with_trading_date(e03_date("2026-11-27")),
        ResampleBoundary::new(
            e03_utc(2026, 11, 30, 14, 30),
            e03_utc(2026, 11, 30, 21, 0),
            3,
        )
        .with_trading_date(e03_date("2026-11-30")),
    ];

    // On Wed: bars at 14:30 and 16:30 (MISSING open-session hour 15:30-16:30!).
    // On Thu (holiday): stray row at 15:00 (must be excluded as closed exchange).
    // On Fri (early close): bars at 14:30 and 17:45 (inside clamped [17:30, 18:00)), plus stray row at 18:05 after close.
    // On Mon: bar at 14:30 (closes Friday's [17:30, 18:00) bucket!).
    let rows: &[(i64, f64)] = &[
        (e03_utc(2026, 11, 25, 14, 30), 100.0),
        (e03_utc(2026, 11, 25, 16, 30), 102.0),
        (e03_utc(2026, 11, 26, 15, 0), 999.0), // Holiday (closed)
        (e03_utc(2026, 11, 27, 14, 30), 104.0),
        (e03_utc(2026, 11, 27, 17, 45), 106.0), // Early-close final bucket [17:30, 18:00)
        (e03_utc(2026, 11, 27, 18, 5), 888.0),  // Post early-close (closed)
        (e03_utc(2026, 11, 30, 14, 30), 108.0),
    ];
    let ts: Vec<f64> = rows.iter().map(|&(t, _)| t as f64).collect();
    let px: Vec<f64> = rows.iter().map(|&(_, p)| p).collect();
    engine
        .set_series_data(source, &ts, &px, &px, &px, &px)
        .unwrap();

    engine
        .configure_resampled_series(
            source,
            None,
            ws_target,
            None,
            ResampleOptions {
                gap_policy: SessionGapPolicy::Whitespace,
                ..ResampleOptions::intraday(3_600, boundaries.clone())
            },
        )
        .unwrap();
    engine
        .configure_resampled_series(
            source,
            None,
            cf_target,
            None,
            ResampleOptions {
                gap_policy: SessionGapPolicy::CarryForward,
                ..ResampleOptions::intraday(3_600, boundaries.clone())
            },
        )
        .unwrap();
    engine
        .configure_resampled_series(
            source,
            None,
            confirmed_target,
            None,
            ResampleOptions {
                partial_bar_policy: PartialBarPolicy::ConfirmedOnly,
                ..ResampleOptions::intraday(3_600, boundaries.clone())
            },
        )
        .unwrap();

    let ws_bars = engine.resampled_bars(ws_target).unwrap();
    // Wed: 7 open 1h buckets (14:30..21:00, last is 20:30-21:00), Fri: 4 open buckets (14:30..18:00, last is 17:30-18:00), Mon: 1 bucket (14:30-15:30).
    // ZERO buckets on Thursday holiday!
    assert_eq!(ws_bars.len(), 7 + 4 + 1);
    assert!(
        ws_bars
            .iter()
            .all(|b| b.trading_date != Some(e03_date("2026-11-26"))),
        "holiday must NEVER produce a bar even under Whitespace gap policy"
    );
    // Wed [15:30, 16:30) is an open-session gap (NaN whitespace).
    assert_eq!(ws_bars[1].start_time, e03_utc(2026, 11, 25, 15, 30));
    assert_eq!(ws_bars[1].end_time, e03_utc(2026, 11, 25, 16, 30));
    assert!(ws_bars[1].is_gap);
    assert_eq!(ws_bars[1].source_rows, 0);
    assert!(ws_bars[1].close.is_nan());

    // Friday early-close final bucket is clamped to 18:00 UTC (NOT 18:30!).
    let fri_last = ws_bars
        .iter()
        .find(|b| b.start_time == e03_utc(2026, 11, 27, 17, 30))
        .unwrap();
    assert_eq!(fri_last.end_time, e03_utc(2026, 11, 27, 18, 0));
    assert_eq!(fri_last.close, 106.0);
    assert!(!fri_last.is_partial);

    // CarryForward fills open-session gap [15:30, 16:30) with prior close 100.0, never holiday.
    let cf_bars = engine.resampled_bars(cf_target).unwrap();
    assert_eq!(cf_bars.len(), ws_bars.len());
    assert!(cf_bars[1].is_gap);
    assert_eq!(cf_bars[1].open, 100.0);
    assert_eq!(cf_bars[1].close, 100.0);
    assert_eq!(cf_bars[1].volume, 0.0);

    // ConfirmedOnly withholds Monday's forming [14:30, 15:30) bucket (latest bar is Mon 14:30 < 15:30),
    // while exposing Friday's early-close [17:30, 18:00) bucket!
    let conf_bars = engine.resampled_bars(confirmed_target).unwrap();
    assert_eq!(conf_bars.len(), 4); // Wed 14:30, Wed 16:30, Fri 14:30, Fri 17:30
    assert_eq!(
        conf_bars.last().unwrap().end_time,
        e03_utc(2026, 11, 27, 18, 0)
    );

    // Direct timestamp classification distinguishes closed exchange vs open-no-data vs open-with-data.
    assert_eq!(
        engine
            .classify_session_timestamp(
                source,
                &boundaries,
                SessionFilter::regular(),
                e03_utc(2026, 11, 26, 15, 0)
            )
            .unwrap(),
        SessionTimestampStatus::Closed
    );
    assert_eq!(
        engine
            .classify_session_timestamp(
                source,
                &boundaries,
                SessionFilter::regular(),
                e03_utc(2026, 11, 27, 18, 5)
            )
            .unwrap(),
        SessionTimestampStatus::Closed
    );
    assert!(matches!(
        engine
            .classify_session_timestamp(
                source,
                &boundaries,
                SessionFilter::regular(),
                e03_utc(2026, 11, 25, 15, 30)
            )
            .unwrap(),
        SessionTimestampStatus::OpenNoData { session_id: 1, .. }
    ));
    assert!(matches!(
        engine
            .classify_session_timestamp(
                source,
                &boundaries,
                SessionFilter::regular(),
                e03_utc(2026, 11, 25, 14, 30)
            )
            .unwrap(),
        SessionTimestampStatus::OpenWithData { session_id: 1, .. }
    ));
}

#[test]
fn e03_split_session_lunch_break_and_confirmed_mtf() {
    let mut engine = ChartEngine::new(900.0, 500.0, 1.0);
    let source = engine.add_series(SeriesKind::Candlestick);
    let volume = engine.add_series(SeriesKind::Histogram);
    let h1_target = engine.add_series(SeriesKind::Candlestick);
    let daily_target = engine.add_series(SeriesKind::Candlestick);

    // Tokyo Stock Exchange (JST = UTC+9):
    // Day 1 (2026-01-15): Morning 00:00-02:30 UTC, Lunch 02:30-03:30 (CLOSED), Afternoon 03:30-06:00 UTC.
    // Day 2 (2026-01-16): Morning 00:00-02:30 UTC.
    let d1 = e03_date("2026-01-15");
    let d2 = e03_date("2026-01-16");
    let boundaries = vec![
        ResampleBoundary::new(e03_utc(2026, 1, 15, 0, 0), e03_utc(2026, 1, 15, 2, 30), 501)
            .with_trading_date(d1),
        ResampleBoundary::new(e03_utc(2026, 1, 15, 3, 30), e03_utc(2026, 1, 15, 6, 0), 501)
            .with_trading_date(d1),
        ResampleBoundary::new(e03_utc(2026, 1, 16, 0, 0), e03_utc(2026, 1, 16, 2, 30), 502)
            .with_trading_date(d2),
    ];

    let rows: &[(i64, f64, f64)] = &[
        (e03_utc(2026, 1, 15, 0, 0), 100.0, 10.0), // Morning bucket 0 [00:00, 01:00)
        (e03_utc(2026, 1, 15, 1, 0), 110.0, 10.0), // Morning bucket 1 [01:00, 02:00)
        (e03_utc(2026, 1, 15, 2, 15), 120.0, 10.0), // Morning clamped bucket 2 [02:00, 02:30)
        (e03_utc(2026, 1, 15, 2, 45), 999.0, 500.0), // LUNCH BREAK stray row (CLOSED)
        (e03_utc(2026, 1, 15, 3, 30), 130.0, 10.0), // Afternoon bucket 3 [03:30, 04:30)
        (e03_utc(2026, 1, 15, 5, 45), 140.0, 10.0), // Afternoon clamped bucket 4 [05:30, 06:00)
        (e03_utc(2026, 1, 16, 0, 0), 200.0, 20.0), // Next trading day
    ];
    let ts: Vec<f64> = rows.iter().map(|&(t, _, _)| t as f64).collect();
    let px: Vec<f64> = rows.iter().map(|&(_, p, _)| p).collect();
    let vol: Vec<f64> = rows.iter().map(|&(_, _, v)| v).collect();
    engine
        .set_series_data(source, &ts, &px, &px, &px, &px)
        .unwrap();
    engine
        .set_series_data(volume, &ts, &vol, &vol, &vol, &vol)
        .unwrap();

    engine
        .configure_resampled_series(
            source,
            Some(volume),
            h1_target,
            None,
            ResampleOptions {
                gap_policy: SessionGapPolicy::Whitespace,
                ..ResampleOptions::intraday(3_600, boundaries.clone())
            },
        )
        .unwrap();
    engine
        .configure_resampled_series(
            source,
            Some(volume),
            daily_target,
            None,
            ResampleOptions::daily(boundaries.clone()),
        )
        .unwrap();

    // Intraday 1H: morning [00:00..01:00, 01:00..02:00, 02:00..02:30], NO lunch bar,
    // afternoon [03:30..04:30, 04:30..05:30 (gap), 05:30..06:00], next day [00:00..01:00].
    let h1 = engine.resampled_bars(h1_target).unwrap();
    assert_eq!(h1.len(), 7);
    assert_eq!(
        (h1[2].start_time, h1[2].end_time),
        (e03_utc(2026, 1, 15, 2, 0), e03_utc(2026, 1, 15, 2, 30))
    );
    assert_eq!(
        (h1[3].start_time, h1[3].end_time),
        (e03_utc(2026, 1, 15, 3, 30), e03_utc(2026, 1, 15, 4, 30))
    );
    assert!(h1[4].is_gap, "04:30-05:30 afternoon open-session gap");
    assert_eq!(
        (h1[5].start_time, h1[5].end_time),
        (e03_utc(2026, 1, 15, 5, 30), e03_utc(2026, 1, 15, 6, 0))
    );
    assert!(h1.iter().all(|b| !b.high.is_finite() || b.high < 500.0));

    // Daily merges morning + afternoon into ONE bar excluding lunch row.
    let daily = engine.resampled_bars(daily_target).unwrap();
    assert_eq!(daily.len(), 2);
    assert_eq!(
        (
            daily[0].start_time,
            daily[0].end_time,
            daily[0].open,
            daily[0].close,
            daily[0].volume
        ),
        (
            e03_utc(2026, 1, 15, 0, 0),
            e03_utc(2026, 1, 15, 6, 0),
            100.0,
            140.0,
            50.0
        )
    );

    // Session VWAP stays continuous across lunch break (does NOT reset at 03:30) and resets on Day 2.
    let vwap = engine
        .periodic_vwap(&PeriodicVwapRequest {
            source: ProfileSource::Candles {
                price_series: source,
                volume_series: volume,
            },
            boundaries: boundaries.clone(),
            reset_period: VwapResetPeriod::Session,
            session_filter: SessionFilter::regular(),
            band_multiplier: 1.0,
        })
        .unwrap();
    assert_eq!(vwap.len(), 2);
    assert_eq!(
        vwap[0].points.len(),
        5,
        "lunch row excluded, 5 valid day-1 bars"
    );
    // Equal volume 10 on prices 100,110,120,130,140 -> cumulative VWAP at 03:30 (4th point) = (100+110+120+130)/4 = 115.0.
    assert!((vwap[0].points[3].vwap - 115.0).abs() < 1e-9);
    assert!((vwap[0].points[4].vwap - 120.0).abs() < 1e-9);
    assert!(
        (vwap[1].points[0].vwap - 200.0).abs() < 1e-9,
        "resets cleanly on day 2"
    );

    // Confirmed 1H calendar MTF SMA(2):
    // Morning bucket 0 (100, end 01:00), bucket 1 (110, end 02:00) -> SMA(2)=105 confirmed at 02:00.
    // Morning bucket 2 (120, end 02:30) -> SMA(2)=115 confirmed at 02:30, immediately visible at afternoon open 03:30!
    let mtf = engine.add_mtf_indicator_with_config(
        source,
        MtfConfig::calendar_intraday(3_600, boundaries),
        IndicatorKind::Sma { period: 2 },
        None,
    );
    let (mtf_times, mtf_vals) = engine.data.series_data(mtf[0]).unwrap();
    let value_at = |target_t: i64| -> Option<f64> {
        mtf_times
            .binary_search(&target_t)
            .ok()
            .map(|i| mtf_vals[3][i])
    };
    assert_eq!(
        value_at(e03_utc(2026, 1, 15, 1, 0)),
        None,
        "bucket 1 not yet closed"
    );
    assert_eq!(value_at(e03_utc(2026, 1, 15, 2, 15)), Some(105.0));
    assert_eq!(
        value_at(e03_utc(2026, 1, 15, 3, 30)),
        Some(115.0),
        "clamped 02:00-02:30 confirmed by 03:30"
    );
    assert_eq!(
        value_at(e03_utc(2026, 1, 16, 0, 0)),
        Some(135.0),
        "05:30-06:00 confirmed by next morning"
    );
}

#[test]
fn e03_overnight_future_assigned_to_following_trading_day_and_month_roll() {
    let mut engine = ChartEngine::new(900.0, 500.0, 1.0);
    let source = engine.add_series(SeriesKind::Candlestick);
    let volume = engine.add_series(SeriesKind::Histogram);
    let eth_daily = engine.add_series(SeriesKind::Candlestick);
    let rth_daily = engine.add_series(SeriesKind::Candlestick);
    let eth_weekly = engine.add_series(SeriesKind::Candlestick);
    let eth_monthly = engine.add_series(SeriesKind::Candlestick);

    // CME ES future:
    // - Fri 2026-03-06 RTH (week of 2026-03-02)
    // - Sun 2026-03-08 22:00 UTC (17:00 CDT) Overnight + Mon 2026-03-09 RTH -> BOTH assigned to trading_date 2026-03-09 (Monday, new week!)
    // - Tue 2026-03-31 22:00 UTC Overnight + Wed 2026-04-01 RTH -> BOTH assigned to trading_date 2026-04-01 (April, new month!)
    let d_fri = e03_date("2026-03-06");
    let d_mon = e03_date("2026-03-09");
    let d_apr1 = e03_date("2026-04-01");
    let boundaries = vec![
        ResampleBoundary::new(
            e03_utc(2026, 3, 6, 14, 30),
            e03_utc(2026, 3, 6, 21, 15),
            9000,
        )
        .with_trading_date(d_fri)
        .with_segment(SessionSegment::Regular),
        ResampleBoundary::new(
            e03_utc(2026, 3, 8, 22, 0),
            e03_utc(2026, 3, 9, 13, 30),
            9001,
        )
        .with_trading_date(d_mon)
        .with_segment(SessionSegment::Overnight),
        ResampleBoundary::new(
            e03_utc(2026, 3, 9, 13, 30),
            e03_utc(2026, 3, 9, 20, 15),
            9001,
        )
        .with_trading_date(d_mon)
        .with_segment(SessionSegment::Regular),
        ResampleBoundary::new(
            e03_utc(2026, 3, 31, 22, 0),
            e03_utc(2026, 4, 1, 13, 30),
            9002,
        )
        .with_trading_date(d_apr1)
        .with_segment(SessionSegment::Overnight),
        ResampleBoundary::new(
            e03_utc(2026, 4, 1, 13, 30),
            e03_utc(2026, 4, 1, 20, 15),
            9002,
        )
        .with_trading_date(d_apr1)
        .with_segment(SessionSegment::Regular),
    ];

    let rows: &[(i64, f64, f64)] = &[
        (e03_utc(2026, 3, 6, 15, 0), 5_000.0, 100.0),  // Fri RTH
        (e03_utc(2026, 3, 8, 22, 30), 5_020.0, 40.0),  // Sun evening Globex -> Mon 2026-03-09!
        (e03_utc(2026, 3, 9, 14, 0), 5_060.0, 60.0),   // Mon RTH
        (e03_utc(2026, 3, 31, 22, 30), 5_100.0, 50.0), // Mar 31 evening Globex -> Apr 1 2026-04-01!
        (e03_utc(2026, 4, 1, 14, 0), 5_140.0, 50.0),   // Apr 1 RTH
    ];
    let ts: Vec<f64> = rows.iter().map(|&(t, _, _)| t as f64).collect();
    let px: Vec<f64> = rows.iter().map(|&(_, p, _)| p).collect();
    let vol: Vec<f64> = rows.iter().map(|&(_, _, v)| v).collect();
    engine
        .set_series_data(source, &ts, &px, &px, &px, &px)
        .unwrap();
    engine
        .set_series_data(volume, &ts, &vol, &vol, &vol, &vol)
        .unwrap();

    engine
        .configure_resampled_series(
            source,
            Some(volume),
            eth_daily,
            None,
            ResampleOptions {
                session_filter: SessionFilter::extended(),
                ..ResampleOptions::daily(boundaries.clone())
            },
        )
        .unwrap();
    engine
        .configure_resampled_series(
            source,
            Some(volume),
            rth_daily,
            None,
            ResampleOptions::daily(boundaries.clone()),
        )
        .unwrap();
    engine
        .configure_resampled_series(
            source,
            Some(volume),
            eth_weekly,
            None,
            ResampleOptions {
                session_filter: SessionFilter::extended(),
                ..ResampleOptions::weekly(boundaries.clone())
            },
        )
        .unwrap();
    engine
        .configure_resampled_series(
            source,
            Some(volume),
            eth_monthly,
            None,
            ResampleOptions {
                session_filter: SessionFilter::extended(),
                ..ResampleOptions::monthly(boundaries.clone())
            },
        )
        .unwrap();

    // ETH Daily: Sun 22:30 + Mon 14:00 combine into Mon 2026-03-09 daily bar!
    let ed = engine.resampled_bars(eth_daily).unwrap();
    assert_eq!(ed.len(), 3);
    assert_eq!(ed[1].trading_date, Some(d_mon));
    assert_eq!(
        (ed[1].start_time, ed[1].end_time),
        (e03_utc(2026, 3, 8, 22, 0), e03_utc(2026, 3, 9, 20, 15))
    );
    assert_eq!(
        (ed[1].open, ed[1].close, ed[1].volume),
        (5_020.0, 5_060.0, 100.0)
    );

    // RTH Daily excludes overnight rows!
    let rd = engine.resampled_bars(rth_daily).unwrap();
    assert_eq!(
        (rd[1].open, rd[1].close, rd[1].volume),
        (5_060.0, 5_060.0, 60.0)
    );

    // ETH Weekly: Sun evening (assigned to Mon 2026-03-09) starts week 2, NOT week 1!
    let ew = engine.resampled_bars(eth_weekly).unwrap();
    assert_eq!(ew.len(), 3);
    assert_eq!(
        (ew[0].open, ew[0].close, ew[0].volume),
        (5_000.0, 5_000.0, 100.0)
    );
    assert_eq!(
        (ew[1].open, ew[1].close, ew[1].volume),
        (5_020.0, 5_060.0, 100.0)
    );

    // ETH Monthly: Mar 31 evening (assigned to Apr 1) joins April's monthly bar, NOT March!
    let em = engine.resampled_bars(eth_monthly).unwrap();
    assert_eq!(em.len(), 2);
    assert_eq!(
        (em[0].open, em[0].close, em[0].volume),
        (5_000.0, 5_060.0, 200.0)
    );
    assert_eq!(
        (em[1].open, em[1].close, em[1].volume),
        (5_100.0, 5_140.0, 100.0)
    );

    // Session VWAP (Extended, Day reset) resets at Globex open, not 00:00 UTC!
    let vwap = engine
        .periodic_vwap(&PeriodicVwapRequest {
            source: ProfileSource::Candles {
                price_series: source,
                volume_series: volume,
            },
            boundaries: boundaries.clone(),
            reset_period: VwapResetPeriod::Day,
            session_filter: SessionFilter::extended(),
            band_multiplier: 1.0,
        })
        .unwrap();
    assert_eq!(vwap.len(), 3);
    assert_eq!(vwap[1].trading_date, Some(d_mon));
    assert_eq!(vwap[1].points.len(), 2);
    // (5020*40 + 5060*60) / 100 = 5044.0
    assert!((vwap[1].points[1].vwap - 5_044.0).abs() < 1e-9);
}

#[test]
fn e03_mtf_confirmed_vs_partial_policy_replay_and_persistence() {
    let mut engine = ChartEngine::new(900.0, 500.0, 1.0);
    let source = 0;
    let d1 = e03_date("2026-03-09");
    let d2 = e03_date("2026-03-10");
    let boundaries = vec![
        ResampleBoundary::new(e03_utc(2026, 3, 9, 13, 30), e03_utc(2026, 3, 9, 20, 0), 1)
            .with_trading_date(d1),
        ResampleBoundary::new(e03_utc(2026, 3, 10, 13, 30), e03_utc(2026, 3, 10, 20, 0), 2)
            .with_trading_date(d2),
    ];
    let rows: &[(i64, f64)] = &[
        (e03_utc(2026, 3, 9, 13, 30), 100.0),
        (e03_utc(2026, 3, 9, 15, 0), 110.0),
        (e03_utc(2026, 3, 10, 13, 30), 120.0),
        (e03_utc(2026, 3, 10, 15, 0), 140.0),
    ];
    let ts: Vec<f64> = rows.iter().map(|&(t, _)| t as f64).collect();
    let px: Vec<f64> = rows.iter().map(|&(_, p)| p).collect();
    engine
        .set_series_data(source, &ts, &px, &px, &px, &px)
        .unwrap();

    // Daily calendar MTF SMA(1) in ConfirmedOnly vs Include (developing partial) modes.
    let confirmed = engine.add_mtf_indicator_with_config(
        source,
        MtfConfig::calendar_period(ResamplePeriod::Day, boundaries.clone())
            .with_partial_bar_policy(PartialBarPolicy::ConfirmedOnly),
        IndicatorKind::Sma { period: 1 },
        None,
    );
    let partial = engine.add_mtf_indicator_with_config(
        source,
        MtfConfig::calendar_period(ResamplePeriod::Day, boundaries.clone())
            .with_partial_bar_policy(PartialBarPolicy::Include),
        IndicatorKind::Sma { period: 1 },
        None,
    );
    assert_eq!(confirmed.len(), 1);
    assert_eq!(partial.len(), 1);

    // ConfirmedOnly: Day 1 (end 20:00) is NOT exposed during Day 1; it appears on Day 2 (110.0).
    // Day 2 (end 20:00, latest bar 15:00) is partial -> NOT exposed anywhere!
    let (conf_t, conf_v) = engine.data.series_data(confirmed[0]).unwrap();
    assert_eq!(
        conf_t,
        &[e03_utc(2026, 3, 10, 13, 30), e03_utc(2026, 3, 10, 15, 0)]
    );
    assert_eq!(conf_v[3], &[110.0, 110.0]);
    assert_eq!(engine.mtf_indicator_bars(confirmed[0]).unwrap().len(), 1);

    // Include (developing): causal value at each LTF bar — zero lookahead!
    let (part_t, part_v) = engine.data.series_data(partial[0]).unwrap();
    assert_eq!(
        part_t,
        &[
            e03_utc(2026, 3, 9, 13, 30),
            e03_utc(2026, 3, 9, 15, 0),
            e03_utc(2026, 3, 10, 13, 30),
            e03_utc(2026, 3, 10, 15, 0),
        ]
    );
    assert_eq!(part_v[3], &[100.0, 110.0, 120.0, 140.0]);
    let part_bars = engine.mtf_indicator_bars(partial[0]).unwrap();
    assert_eq!(part_bars.len(), 2);
    assert!(!part_bars[0].is_partial);
    assert!(part_bars[1].is_partial);

    // Replay rewind proves developing partial MTF has strictly zero lookahead: rewinding to
    // 2026-03-09 13:30 reproduces the exact value (100.0) seen at that bar before 15:00 arrived.
    let _ = engine.set_replay_clock_micros(Some(e03_utc(2026, 3, 9, 13, 30) * 1_000_000));
    assert!(engine.data.series_data(confirmed[0]).unwrap().1[3].is_empty());
    assert_eq!(engine.data.series_data(partial[0]).unwrap().1[3], &[100.0]);
    let _ = engine.set_replay_clock_micros(None);

    // V2 persistence preserves calendar MTF schedule & partial-bar policy bit-for-bit!
    let exported = engine.export_state_json().unwrap();
    let mut restored = ChartEngine::new(900.0, 500.0, 1.0);
    let _ = restored.import_state_json(&exported).unwrap();
    let bindings = restored.indicator_bindings();
    assert_eq!(bindings.len(), 2);
    assert_eq!(
        bindings[0].mtf_config.as_ref().unwrap().partial_bar_policy,
        PartialBarPolicy::ConfirmedOnly
    );
    assert_eq!(
        bindings[1].mtf_config.as_ref().unwrap().partial_bar_policy,
        PartialBarPolicy::Include
    );
    // Feed same bars to restored source and verify identical outputs.
    restored
        .set_series_data(bindings[0].source, &ts, &px, &px, &px, &px)
        .unwrap();
    assert_eq!(
        restored.data.series_data(bindings[0].outputs[0]).unwrap().1[3],
        &[110.0, 110.0]
    );
    assert_eq!(
        restored.data.series_data(bindings[1].outputs[0]).unwrap().1[3],
        &[100.0, 110.0, 120.0, 140.0]
    );
}

#[test]
fn a_rejected_time_zone_is_not_reported_by_the_options_store() {
    let mut engine = ChartEngine::new(900.0, 500.0, 1.0);
    let zone = |engine: &ChartEngine| engine.options.value().get("timezone").cloned();
    engine.apply_options(r#"{"timezone":"Mars/Base"}"#).unwrap();
    assert_eq!(zone(&engine), None);
    engine
        .apply_options(r#"{"timezone":"America/New_York"}"#)
        .unwrap();
    for rejected in [r#"{"timezone":"Mars/Base"}"#, r#"{"timezone":5}"#] {
        engine.apply_options(rejected).unwrap();
        assert_eq!(zone(&engine), Some("America/New_York".into()), "{rejected}");
    }
}

#[test]
fn e03_display_timezone_and_session_zones_never_change_aggregation() {
    let mut engine = ChartEngine::new(900.0, 500.0, 1.0);
    let source = engine.add_series(SeriesKind::Candlestick);
    let volume = engine.add_series(SeriesKind::Histogram);
    let target = engine.add_series(SeriesKind::Candlestick);
    let d1 = e03_date("2026-03-06");
    let d2 = e03_date("2026-03-09");
    let boundaries = vec![
        ResampleBoundary::new(e03_utc(2026, 3, 6, 14, 30), e03_utc(2026, 3, 6, 21, 0), 1)
            .with_trading_date(d1),
        ResampleBoundary::new(e03_utc(2026, 3, 9, 13, 30), e03_utc(2026, 3, 9, 20, 0), 2)
            .with_trading_date(d2),
    ];
    let rows: &[(i64, f64, f64)] = &[
        (e03_utc(2026, 3, 6, 14, 30), 100.0, 10.0),
        (e03_utc(2026, 3, 6, 15, 30), 104.0, 20.0),
        (e03_utc(2026, 3, 9, 13, 30), 108.0, 30.0),
        (e03_utc(2026, 3, 9, 14, 30), 112.0, 40.0),
    ];
    let ts: Vec<f64> = rows.iter().map(|&(t, _, _)| t as f64).collect();
    let px: Vec<f64> = rows.iter().map(|&(_, p, _)| p).collect();
    let vol: Vec<f64> = rows.iter().map(|&(_, _, v)| v).collect();
    engine
        .set_series_data(source, &ts, &px, &px, &px, &px)
        .unwrap();
    engine
        .set_series_data(volume, &ts, &vol, &vol, &vol, &vol)
        .unwrap();
    engine
        .configure_resampled_series(
            source,
            Some(volume),
            target,
            None,
            ResampleOptions::intraday(3_600, boundaries.clone()),
        )
        .unwrap();
    let mtf = engine.add_mtf_indicator_with_config(
        source,
        MtfConfig::calendar_intraday(3_600, boundaries.clone()),
        IndicatorKind::Ema { period: 2 },
        None,
    );
    let profile_src = ProfileSource::Candles {
        price_series: source,
        volume_series: volume,
    };
    let vwap_req = PeriodicVwapRequest {
        source: profile_src,
        boundaries: boundaries.clone(),
        reset_period: VwapResetPeriod::Session,
        session_filter: SessionFilter::regular(),
        band_multiplier: 1.0,
    };

    let base_bars = engine.resampled_bars(target).unwrap().to_vec();
    let base_mtf = engine.data.series_data(mtf[0]).unwrap().1[3].to_vec();
    let base_prof = engine
        .periodic_volume_profiles(profile_src, &boundaries, 0.5, 16, 70.0)
        .unwrap();
    let base_vwap = engine.periodic_vwap(&vwap_req).unwrap();

    // Install visual session zones shading and cycle through multiple display time zones.
    engine
        .set_session_zones(SessionZonesConfig::default_killzones())
        .unwrap();
    for tz in [
        "America/New_York",
        "Asia/Tokyo",
        "Europe/London",
        "Pacific/Auckland",
        "Etc/UTC",
    ] {
        engine
            .apply_options(&format!(r#"{{"time_zone":"{tz}"}}"#))
            .unwrap();
        assert_eq!(engine.resampled_bars(target).unwrap(), base_bars.as_slice());
        assert_eq!(
            engine.data.series_data(mtf[0]).unwrap().1[3],
            base_mtf.as_slice()
        );
        assert_eq!(
            engine
                .periodic_volume_profiles(profile_src, &boundaries, 0.5, 16, 70.0)
                .unwrap(),
            base_prof
        );
        assert_eq!(engine.periodic_vwap(&vwap_req).unwrap(), base_vwap);
    }
}

#[test]
fn e03_rejects_non_monotonic_trading_dates_and_invalid_mtf_configs_atomically() {
    let mut engine = ChartEngine::new(900.0, 500.0, 1.0);
    let source = engine.add_series(SeriesKind::Candlestick);
    let target = engine.add_series(SeriesKind::Candlestick);
    let bad_boundaries = vec![
        ResampleBoundary::new(100, 200, 1).with_trading_date(e03_date("2026-03-10")),
        ResampleBoundary::new(200, 300, 2).with_trading_date(e03_date("2026-03-09")),
    ];
    assert_eq!(
        engine.configure_resampled_series(
            source,
            None,
            target,
            None,
            ResampleOptions::daily(bad_boundaries.clone()),
        ),
        Err(ResampleError::InvalidBoundaries)
    );
    assert!(engine.resampled_bars(target).is_none());
    assert!(
        engine
            .add_mtf_indicator_with_config(
                source,
                MtfConfig::calendar_period(ResamplePeriod::Day, bad_boundaries),
                IndicatorKind::Sma { period: 2 },
                None,
            )
            .is_empty()
    );
    assert!(
        engine
            .add_mtf_indicator_with_config(
                source,
                MtfConfig::calendar_intraday(0, vec![ResampleBoundary::new(0, 60, 1)]),
                IndicatorKind::Sma { period: 2 },
                None,
            )
            .is_empty()
    );
    assert!(serde_json::from_str::<TradingDate>("\"2026-02-30\"").is_err());
}

#[test]
fn e03_resampling_ceiling_preserves_newest_buckets_and_live_appends() {
    // 1. Exact repro: two real candles separated by MAX_RESAMPLED_BARS (200,000) seconds at 1s
    //    interval with Whitespace and CarryForward gap filling, followed by a live append.
    let mut engine = ChartEngine::new(900.0, 500.0, 1.0);
    let source = engine.add_series(SeriesKind::Candlestick);
    let ws_target = engine.add_series(SeriesKind::Candlestick);
    let cf_target = engine.add_series(SeriesKind::Candlestick);
    let cap = MAX_RESAMPLED_BARS as i64;
    let boundaries = vec![ResampleBoundary::new(0, cap + 1_000, 1)];

    engine
        .set_series_data(
            source,
            &[0.0, cap as f64],
            &[100.0, 200.0],
            &[100.0, 200.0],
            &[100.0, 200.0],
            &[100.0, 200.0],
        )
        .unwrap();
    engine
        .configure_resampled_series(
            source,
            None,
            ws_target,
            None,
            ResampleOptions {
                gap_policy: SessionGapPolicy::Whitespace,
                ..ResampleOptions::intraday(1, boundaries.clone())
            },
        )
        .unwrap();
    engine
        .configure_resampled_series(
            source,
            None,
            cf_target,
            None,
            ResampleOptions {
                gap_policy: SessionGapPolicy::CarryForward,
                ..ResampleOptions::intraday(1, boundaries.clone())
            },
        )
        .unwrap();

    let ws_bars = engine.resampled_bars(ws_target).unwrap();
    assert_eq!(ws_bars.len(), MAX_RESAMPLED_BARS);
    assert_eq!(ws_bars.first().unwrap().start_time, 1);
    assert!(ws_bars.first().unwrap().is_gap);
    assert!(ws_bars.first().unwrap().close.is_nan());
    let ws_last = ws_bars.last().unwrap();
    assert_eq!(ws_last.start_time, cap);
    assert!(!ws_last.is_gap);
    assert_eq!(ws_last.close, 200.0);

    // CarryForward must seed prior close (100.0 from skipped bar t=0) across leading gap buckets.
    let cf_bars = engine.resampled_bars(cf_target).unwrap();
    assert_eq!(cf_bars.len(), MAX_RESAMPLED_BARS);
    assert_eq!(cf_bars.first().unwrap().start_time, 1);
    assert!(cf_bars.first().unwrap().is_gap);
    assert_eq!(cf_bars.first().unwrap().close, 100.0);
    assert_eq!(cf_bars.last().unwrap().start_time, cap);
    assert_eq!(cf_bars.last().unwrap().close, 200.0);

    // Subsequent live append must remain visible at the tail while keeping total bars bounded.
    assert!(engine.update_series_bar(source, (cap + 5) as f64, [205.0; 4]));
    let ws_after = engine.resampled_bars(ws_target).unwrap();
    assert_eq!(ws_after.len(), MAX_RESAMPLED_BARS);
    assert_eq!(ws_after.first().unwrap().start_time, 6);
    assert_eq!(ws_after[ws_after.len() - 6].start_time, cap);
    assert_eq!(ws_after[ws_after.len() - 6].close, 200.0);
    assert_eq!(ws_after.last().unwrap().start_time, cap + 5);
    assert_eq!(ws_after.last().unwrap().close, 205.0);

    // 2. Omit policy with > MAX_RESAMPLED_BARS real bars also preserves the newest buckets.
    let mut omit_engine = ChartEngine::new(900.0, 500.0, 1.0);
    let omit_src = omit_engine.add_series(SeriesKind::Candlestick);
    let omit_tgt = omit_engine.add_series(SeriesKind::Candlestick);
    let n = MAX_RESAMPLED_BARS + 5;
    let times: Vec<f64> = (0..n).map(|i| i as f64).collect();
    let vals: Vec<f64> = (0..n).map(|i| 10.0 + i as f64).collect();
    omit_engine
        .set_series_data(omit_src, &times, &vals, &vals, &vals, &vals)
        .unwrap();
    omit_engine
        .configure_resampled_series(
            omit_src,
            None,
            omit_tgt,
            None,
            ResampleOptions::intraday(1, vec![ResampleBoundary::new(0, (n + 10) as i64, 1)]),
        )
        .unwrap();
    let omit_bars = omit_engine.resampled_bars(omit_tgt).unwrap();
    assert_eq!(omit_bars.len(), MAX_RESAMPLED_BARS);
    assert_eq!(omit_bars.first().unwrap().start_time, 5);
    assert_eq!(omit_bars.last().unwrap().start_time, (n - 1) as i64);
    assert_eq!(omit_bars.last().unwrap().close, 10.0 + (n - 1) as f64);
}

#[test]
fn e04_1_trace_existing_formatters_across_ticks_crosshair_markers_drawings_and_exports() {
    let mut chart = ChartEngine::new(900.0, 600.0, 1.0);
    chart
        .apply_options(r#"{"leftPriceScale":{"visible":true}}"#)
        .unwrap();

    let raw_times = [1_700_000_000.0, 1_700_000_060.0, 1_700_000_120.0];
    let raw_open = [99.123456, 100.375, 101.0];
    let raw_high = [101.875, 102.625, 103.125];
    let raw_low = [98.25, 99.5, 100.125];
    let raw_close = [100.123456, 101.25789, 102.375];
    chart
        .set_series_data(0, &raw_times, &raw_open, &raw_high, &raw_low, &raw_close)
        .unwrap();

    // Left-scale series with explicit 4-decimal price format.
    let left_series = chart.add_series(SeriesKind::Line);
    chart.set_series_price_scale(left_series, PriceScaleTarget::Left);
    chart
        .set_series_data(
            left_series,
            &raw_times,
            &[1.11111, 1.23456, 1.34567],
            &[1.11111, 1.23456, 1.34567],
            &[1.11111, 1.23456, 1.34567],
            &[1.11111, 1.23456, 1.34567],
        )
        .unwrap();
    assert!(chart.series_apply_price_format_json(
        left_series,
        r#"{"type":"price","precision":4,"min_move":0.0001}"#
    ));

    // Separate pane with Volume format.
    let vol_series = chart.add_series(SeriesKind::Histogram);
    chart.set_series_pane(vol_series, 1, Some(0.3));
    chart
        .set_series_data(
            vol_series,
            &raw_times,
            &[1500.0, 2500.0, 2_500_000.0],
            &[1500.0, 2500.0, 2_500_000.0],
            &[1500.0, 2500.0, 2_500_000.0],
            &[1500.0, 2500.0, 2_500_000.0],
        )
        .unwrap();
    assert!(chart.series_apply_price_format_json(vol_series, r#"{"type":"volume","precision":1}"#));

    // Price line on series 0 with empty title (formats price).
    let line_id = chart.create_price_line(
        0,
        101.25789,
        Color::rgb(20, 120, 200),
        1,
        charts_render::draw_list::LineStyle::Solid,
        "",
    );
    assert!(line_id > 0);

    // Exact-price and bar-anchored series markers.
    chart.set_series_markers(
        0,
        vec![
            Marker {
                time: 1_700_000_060,
                position: marker_pos::AT_PRICE_TOP,
                shape: marker_shape::CIRCLE,
                color: Color::rgb(255, 160, 0),
                text: "M1".to_string(),
                size: 1.0,
                id: "m-exact".to_string(),
                price: Some(101.25789),
            },
            Marker {
                time: 1_700_000_120,
                position: marker_pos::ABOVE,
                shape: marker_shape::ARROW_DOWN,
                color: Color::rgb(220, 60, 60),
                text: "M2".to_string(),
                size: 1.0,
                id: "m-above".to_string(),
                price: None,
            },
        ],
    );

    // Drawings on both Right and Left scales.
    let hline_right = chart
        .add_drawing(
            DrawingKind::HorizontalLine,
            0,
            vec![DrawingPoint {
                logical: 1.0,
                price: 101.25789,
            }],
            None,
        )
        .unwrap();
    let hline_left = chart
        .add_drawing(
            DrawingKind::HorizontalLine,
            0,
            vec![DrawingPoint {
                logical: 1.0,
                price: 1.23456,
            }],
            Some(r#"{"price_scale_id":"left"}"#),
        )
        .unwrap();
    let price_label = chart
        .add_drawing(
            DrawingKind::PriceLabel,
            0,
            vec![DrawingPoint {
                logical: 1.0,
                price: 101.25789,
            }],
            None,
        )
        .unwrap();
    let price_note = chart
        .add_drawing(
            DrawingKind::PriceNote,
            0,
            vec![
                DrawingPoint {
                    logical: 1.0,
                    price: 101.25789,
                },
                DrawingPoint {
                    logical: 2.0,
                    price: 102.375,
                },
            ],
            None,
        )
        .unwrap();
    assert!(hline_right > 0 && hline_left > 0 && price_label > 0 && price_note > 0);

    // Trading execution marker at 101.25789 on bar 1.
    chart
        .set_trading_snapshot(TradingSnapshot {
            executions: vec![TradingExecution {
                id: ExecutionId::new("exec-1").unwrap(),
                account_id: None,
                pane_index: 0,
                price_scale: TradingPriceScale::Right,
                side: OrderSide::Buy,
                kind: ExecutionKind::Entry,
                time: 1_700_000_060,
                price: 101.25789,
                quantity: 2.0,
                order_id: None,
                position_id: None,
                marker_shape: ExecutionMarkerShape::Arrow,
                size_by_quantity: false,
            }],
            ..TradingSnapshot::default()
        })
        .unwrap();

    chart.time_scale.set_width(760.0);
    chart.fit_content();
    chart.build_frame();

    // Hover execution marker for tooltip check, and separately place magnet crosshair on bar 0
    // (close = 100.123456, distinct from the 101.25789 drawing/price-line price) without trading
    // hover so crosshair_suppressed_by_interaction() does not hide the crosshair price tag.
    let exec_layout = chart.trading_execution_layout(0);
    assert_eq!(exec_layout.marks.len(), 1);
    let exec_xy = (exec_layout.marks[0].x, exec_layout.marks[0].y);
    chart.crosshair_mode = CrosshairMode::Magnet;
    let x0 = chart.time_to_coordinate(1_700_000_000.0).unwrap();
    let y0 = chart.series_price_to_coordinate(0, 100.123456).unwrap();

    let measure = |t: &str, _bold: bool| t.len() as f64 * 7.0;
    let countdown_measure = |t: &str, _bold: bool| t.len() as f64 * 6.0;

    let collect_surfaces = |chart: &mut ChartEngine| {
        // Pass 1: trading hover active -> captures execution marker tooltip + drawing body texts.
        chart.crosshair = None;
        assert!(chart.set_trading_hover(exec_xy.0, exec_xy.1));
        let frame = chart.build_frame();
        let pane0_texts: Vec<String> = frame.panes[0]
            .main
            .iter()
            .chain(frame.panes[0].top_prims.iter())
            .filter_map(|p| match p {
                charts_render::draw_list::Prim::Text { text, .. }
                | charts_render::draw_list::Prim::RotatedText { text, .. } => Some(text.clone()),
                _ => None,
            })
            .collect();
        // Pass 2: clear trading hover and place magnet crosshair on bar 0 -> captures ticks,
        // crosshair price tag (bar 0 close = 100.123456), last-value, price-line, and hline tags.
        chart.clear_trading_hover();
        chart.crosshair = Some((x0, y0));
        let axis = chart.build_axis_frame(100.0, measure, countdown_measure);
        let axis_labels: Vec<(String, AxisTextAlign, bool)> = axis
            .labels
            .iter()
            .map(|l| (l.text.clone(), l.align, l.background.is_some()))
            .collect();
        (pane0_texts, axis_labels)
    };

    // 1. Default format on right scale (2 dec, 0.01), 4-dec on left scale, volume on pane 1.
    let (pane_texts, axis_labels) = collect_surfaces(&mut chart);
    assert!(
        axis_labels
            .iter()
            .any(|(t, align, boxed)| t == "100.12" && *align == AxisTextAlign::Left && *boxed),
        "right scale crosshair label for bar 0 close: {axis_labels:?}"
    );
    assert!(
        axis_labels
            .iter()
            .any(|(t, align, boxed)| t == "101.26" && *align == AxisTextAlign::Left && *boxed),
        "right scale price-line/hline labels: {axis_labels:?}"
    );
    assert!(
        axis_labels
            .iter()
            .any(|(t, align, boxed)| t == "1.2346" && *align == AxisTextAlign::Right && *boxed),
        "left scale hline label must sit on left strip with 4-dec format: {axis_labels:?}"
    );
    assert!(
        axis_labels.iter().any(|(t, _, _)| t == "2.5M"),
        "volume pane label: {axis_labels:?}"
    );
    assert!(
        pane_texts.iter().any(|t| t == "101.26"),
        "drawing PriceLabel/PriceNote body: {pane_texts:?}"
    );
    assert!(
        pane_texts.iter().any(|t| t.contains("@ 101.26")),
        "execution marker tooltip: {pane_texts:?}"
    );
    assert!(
        pane_texts.iter().any(|t| t == "M1"),
        "series marker text preserved: {pane_texts:?}"
    );
    assert_eq!(
        chart.series_format_price(0, 101.25789).as_deref(),
        Some("101.26")
    );
    let snap = chart.value_snapshot(Some(1));
    assert_eq!(snap[0].formatted_close.as_deref(), Some("101.26"));
    assert_eq!(snap[1].formatted_value.as_deref(), Some("1.2346"));
    assert_eq!(snap[2].formatted_value.as_deref(), Some("2.5K"));

    // 2. Chart-level localization.priceFormatter applies to default series 0 across ALL surfaces,
    //    WITHOUT clobbering left_series (4-dec) or vol_series (volume)!
    chart.set_price_formatter(Some(Box::new(|p| Some(format!("${p:.1}")))));
    let (pane_texts, axis_labels) = collect_surfaces(&mut chart);
    // Series 0 ticks, crosshair, price-line/hline, drawing body, execution marker, and query agree.
    assert!(
        axis_labels
            .iter()
            .any(|(t, align, boxed)| t.starts_with('$')
                && *align == AxisTextAlign::Left
                && !*boxed),
        "right scale ticks must use chart formatter: {axis_labels:?}"
    );
    assert!(
        axis_labels
            .iter()
            .any(|(t, align, boxed)| t == "$100.1" && *align == AxisTextAlign::Left && *boxed),
        "right scale crosshair label must use chart formatter: {axis_labels:?}"
    );
    assert!(
        axis_labels
            .iter()
            .any(|(t, align, boxed)| t == "$101.3" && *align == AxisTextAlign::Left && *boxed),
        "right scale price-line/hline labels must use chart formatter: {axis_labels:?}"
    );
    assert!(
        pane_texts.iter().any(|t| t == "$101.3"),
        "drawing body must use chart formatter: {pane_texts:?}"
    );
    assert!(
        pane_texts.iter().any(|t| t.contains("@ $101.3")),
        "execution marker tooltip must use chart formatter: {pane_texts:?}"
    );
    assert_eq!(
        chart.series_format_price(0, 101.25789).as_deref(),
        Some("$101.3")
    );
    let snap = chart.value_snapshot(Some(1));
    assert_eq!(snap[0].formatted_close.as_deref(), Some("$101.3"));
    // Coexisting non-default series keep their own formats across ticks, boxed labels, and snapshots.
    assert!(
        axis_labels
            .iter()
            .any(|(t, align, boxed)| t == "1.2346" && *align == AxisTextAlign::Right && *boxed),
        "left 4-dec series must not be clobbered by chart formatter: {axis_labels:?}"
    );
    assert!(
        axis_labels.iter().any(|(t, _, _)| t == "2.5M"),
        "volume series must not be clobbered by chart formatter: {axis_labels:?}"
    );
    assert_eq!(snap[1].formatted_value.as_deref(), Some("1.2346"));
    assert_eq!(snap[2].formatted_value.as_deref(), Some("2.5K"));

    // 3. Per-series custom formatter on series 0 beats chart-level formatter everywhere.
    assert!(chart.set_series_price_formatter(0, Box::new(|p| Some(format!("C:{p:.3}")))));
    let (pane_texts, axis_labels) = collect_surfaces(&mut chart);
    assert!(
        axis_labels
            .iter()
            .any(|(t, align, boxed)| t.starts_with("C:")
                && *align == AxisTextAlign::Left
                && !*boxed),
        "right ticks must use series custom formatter: {axis_labels:?}"
    );
    assert!(
        axis_labels
            .iter()
            .any(|(t, align, boxed)| t == "C:100.123" && *align == AxisTextAlign::Left && *boxed),
        "right crosshair must use series custom formatter: {axis_labels:?}"
    );
    assert!(
        axis_labels
            .iter()
            .any(|(t, align, boxed)| t == "C:101.258" && *align == AxisTextAlign::Left && *boxed),
        "right hline/price-line must use series custom formatter: {axis_labels:?}"
    );
    assert!(
        pane_texts.iter().any(|t| t == "C:101.258"),
        "drawing body must use series custom formatter: {pane_texts:?}"
    );
    assert!(
        pane_texts.iter().any(|t| t.contains("@ C:101.258")),
        "execution marker tooltip must use series custom formatter: {pane_texts:?}"
    );
    assert_eq!(
        chart.series_format_price(0, 101.25789).as_deref(),
        Some("C:101.258")
    );
    assert_eq!(
        chart.value_snapshot(Some(1))[0].formatted_close.as_deref(),
        Some("C:101.258")
    );

    // Declining per-series custom formatter falls back cleanly to chart-level formatter everywhere.
    assert!(chart.set_series_price_formatter(0, Box::new(|_| None)));
    let (pane_texts, axis_labels) = collect_surfaces(&mut chart);
    assert!(axis_labels.iter().any(|(t, _, _)| t == "$100.1"));
    assert!(axis_labels.iter().any(|(t, _, _)| t == "$101.3"));
    assert!(pane_texts.iter().any(|t| t == "$101.3"));
    assert!(pane_texts.iter().any(|t| t.contains("@ $101.3")));
    assert_eq!(
        chart.series_format_price(0, 101.25789).as_deref(),
        Some("$101.3")
    );

    // Clearing chart-level formatter restores default 2-decimal formatting everywhere.
    chart.set_price_formatter(None);
    assert!(
        chart
            .series_apply_price_format_json(0, r#"{"type":"price","precision":2,"min_move":0.25}"#)
    );
    let (pane_texts, axis_labels) = collect_surfaces(&mut chart);
    assert!(axis_labels.iter().any(|(t, _, _)| t == "100.00"));
    assert!(axis_labels.iter().any(|(t, _, _)| t == "101.25"));
    assert!(pane_texts.iter().any(|t| t == "101.25"));
    assert!(pane_texts.iter().any(|t| t.contains("@ 101.25")));
    assert_eq!(
        chart.position_price_tick(0, DrawingPriceScale::Right),
        Some(0.25)
    );

    // Verify 0.05 increment, 8-decimal increment (0.00000001), and negative price formatting.
    assert!(
        chart
            .series_apply_price_format_json(0, r#"{"type":"price","precision":2,"min_move":0.05}"#)
    );
    assert_eq!(
        chart.series_format_price(0, 101.23).as_deref(),
        Some("101.25")
    );
    assert_eq!(
        chart.series_format_price(0, -12.34).as_deref(),
        Some("\u{2212}12.35")
    );
    assert!(chart.series_apply_price_format_json(
        0,
        r#"{"type":"price","precision":8,"min_move":0.00000001}"#
    ));
    assert_eq!(
        chart.series_format_price(0, 0.00000001).as_deref(),
        Some("0.00000001")
    );
    assert_eq!(
        chart.series_format_price(0, -0.00012345).as_deref(),
        Some("\u{2212}0.00012345")
    );
}

#[test]
fn e04_1_raw_feed_values_survive_display_format_and_scale_mode_changes() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    let times = [1_700_000_000.0, 1_700_000_060.0, 1_700_000_120.0];
    let opens = [100.123456789012, 0.000000012345, -42.987654321];
    let highs = [105.987654321098, 10.123456789, -40.111111111];
    let lows = [99.000000012345, -0.000000012345, -45.555555555];
    let closes = [101.257891234567, 0.000000012345, -41.234567891];
    chart
        .set_series_data(0, &times, &opens, &highs, &lows, &closes)
        .unwrap();

    let marker_price = 101.257891234567_f64;
    chart.set_series_markers(
        0,
        vec![Marker {
            time: 1_700_000_000,
            position: marker_pos::AT_PRICE_MIDDLE,
            shape: marker_shape::CIRCLE,
            color: Color::rgb(0, 180, 120),
            text: "RAW".to_string(),
            size: 1.0,
            id: "raw-marker".to_string(),
            price: Some(marker_price),
        }],
    );

    let anchor_a = 101.257891234567_f64;
    let anchor_b = -41.234567891_f64;
    let drawing_id = chart
        .add_drawing(
            DrawingKind::TrendLine,
            0,
            vec![
                DrawingPoint {
                    logical: 0.0,
                    price: anchor_a,
                },
                DrawingPoint {
                    logical: 2.0,
                    price: anchor_b,
                },
            ],
            None,
        )
        .unwrap();

    chart.time_scale.set_width(700.0);
    chart.fit_content();
    chart.build_frame();

    let assert_raw_intact = |chart: &mut ChartEngine, step: &str| {
        chart.build_frame();
        let _ = chart.build_axis_frame(
            100.0,
            |t, _| t.len() as f64 * 7.0,
            |t, _| t.len() as f64 * 6.0,
        );
        // 1. Canonical series_data bit-exact match.
        let rows = chart.series_data(0);
        assert_eq!(rows.len(), 3, "{step}: row count");
        for i in 0..3 {
            assert_eq!(
                rows[i].open.to_bits(),
                opens[i].to_bits(),
                "{step}: open[{i}]"
            );
            assert_eq!(
                rows[i].high.to_bits(),
                highs[i].to_bits(),
                "{step}: high[{i}]"
            );
            assert_eq!(rows[i].low.to_bits(), lows[i].to_bits(), "{step}: low[{i}]");
            assert_eq!(
                rows[i].close.to_bits(),
                closes[i].to_bits(),
                "{step}: close[{i}]"
            );

            let by_idx = chart
                .series_data_by_index(0, i as i64, MismatchDirection::None)
                .unwrap();
            assert_eq!(
                by_idx.close.to_bits(),
                closes[i].to_bits(),
                "{step}: data_by_index[{i}]"
            );

            let snap = chart.value_snapshot(Some(i as i64));
            assert_eq!(
                snap[0].open.unwrap().to_bits(),
                opens[i].to_bits(),
                "{step}: snapshot open[{i}]"
            );
            assert_eq!(
                snap[0].close.unwrap().to_bits(),
                closes[i].to_bits(),
                "{step}: snapshot close[{i}]"
            );
        }
        // 2. last_value_data numeric value bit-exact match.
        let lvd: serde_json::Value =
            serde_json::from_str(&chart.series_last_value_data(0, true).unwrap()).unwrap();
        assert_eq!(
            lvd["value"].as_f64().unwrap().to_bits(),
            closes[2].to_bits(),
            "{step}: last_value_data"
        );
        // 3. Exported drawings JSON & V1/V2/V3 state JSON preserve exact anchor prices.
        let drawings_doc: serde_json::Value =
            serde_json::from_str(&chart.export_drawings_json().unwrap()).unwrap();
        let pts = drawings_doc["drawings"][0]["points"].as_array().unwrap();
        assert_eq!(
            pts[0]["price"].as_f64().unwrap().to_bits(),
            anchor_a.to_bits(),
            "{step}: export_drawings anchor 0"
        );
        assert_eq!(
            pts[1]["price"].as_f64().unwrap().to_bits(),
            anchor_b.to_bits(),
            "{step}: export_drawings anchor 1"
        );
        let state_doc: serde_json::Value =
            serde_json::from_str(&chart.export_state_json().unwrap()).unwrap();
        let state_pts = state_doc["drawings"][0]["anchors"].as_array().unwrap();
        assert_eq!(
            state_pts[0]["price"].as_f64().unwrap().to_bits(),
            anchor_a.to_bits(),
            "{step}: export_state anchor 0"
        );
        assert_eq!(
            state_pts[1]["price"].as_f64().unwrap().to_bits(),
            anchor_b.to_bits(),
            "{step}: export_state anchor 1"
        );
        // 4. Live drawing & marker raw prices unchanged.
        let d = chart.drawing(drawing_id).unwrap();
        assert_eq!(
            d.points[0].price.to_bits(),
            anchor_a.to_bits(),
            "{step}: drawing[0]"
        );
        assert_eq!(
            d.points[1].price.to_bits(),
            anchor_b.to_bits(),
            "{step}: drawing[1]"
        );
        assert_eq!(
            chart.series_entry(0).unwrap().markers[0]
                .price
                .unwrap()
                .to_bits(),
            marker_price.to_bits(),
            "{step}: marker price"
        );
    };

    assert_raw_intact(&mut chart, "initial default");

    // Cycle through coarse, fractional, volume, percent, custom, scale-level, and mode changes.
    assert!(
        chart.series_apply_price_format_json(0, r#"{"type":"price","precision":0,"min_move":1}"#)
    );
    assert_raw_intact(&mut chart, "price(0, 1)");

    assert!(
        chart
            .series_apply_price_format_json(0, r#"{"type":"price","precision":2,"min_move":0.25}"#)
    );
    assert_raw_intact(&mut chart, "price(2, 0.25)");

    assert!(
        chart
            .series_apply_price_format_json(0, r#"{"type":"price","precision":2,"min_move":0.05}"#)
    );
    assert_raw_intact(&mut chart, "price(2, 0.05)");

    assert!(chart.series_apply_price_format_json(0, r#"{"type":"volume","precision":0}"#));
    assert_raw_intact(&mut chart, "volume");

    assert!(chart.series_apply_price_format_json(0, r#"{"type":"percent","precision":0}"#));
    assert_raw_intact(&mut chart, "percent");

    assert!(chart.set_series_price_formatter(0, Box::new(|_| Some("MASKED".to_string()))));
    assert_raw_intact(&mut chart, "series custom MASKED");

    chart.set_price_formatter(Some(Box::new(|_| Some("CHART_MASK".to_string()))));
    assert_raw_intact(&mut chart, "chart custom CHART_MASK");

    assert!(chart.set_price_format_for_scale(0, PriceScaleTarget::Right, 0, 1.0));
    assert_raw_intact(&mut chart, "set_price_format_for_scale(0, 1.0)");

    for mode in [
        PriceScaleMode::Percentage,
        PriceScaleMode::IndexedTo100,
        PriceScaleMode::Logarithmic,
        PriceScaleMode::Normal,
    ] {
        chart.set_price_scale_mode(0, false, mode);
        assert_raw_intact(&mut chart, &format!("mode {mode:?}"));
    }

    // Restore high precision and confirm formatted display reflects surviving unrounded raw feed.
    chart.set_price_formatter(None);
    assert!(chart.series_apply_price_format_json(
        0,
        r#"{"type":"price","precision":8,"min_move":0.00000001}"#
    ));
    assert_raw_intact(&mut chart, "restored price(8, 1e-8)");
    assert_eq!(
        chart.value_snapshot(Some(0))[0].formatted_close.as_deref(),
        Some("101.25789123")
    );
    assert_eq!(
        chart.value_snapshot(Some(1))[0].formatted_close.as_deref(),
        Some("0.00000001")
    );
    assert_eq!(
        chart.value_snapshot(Some(2))[0].formatted_close.as_deref(),
        Some("\u{2212}41.23456789")
    );
}

#[test]
fn e04_2_shared_rational_quantization_half_tick_rounding_and_high_precision() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    chart
        .set_series_data(
            0,
            &[1_700_000_000.0, 1_700_000_060.0, 1_700_000_120.0],
            &[100.0, 100.025, -1.005],
            &[101.0, 100.5, 0.0],
            &[99.0, 99.5, -2.0],
            &[100.025, -1.005, -0.001],
        )
        .unwrap();

    // 1. Signed decimal increments + all 7 rounding modes on exact half-ticks (0.01).
    assert!(
        chart
            .series_apply_price_format_checked(
                0,
                r#"{"type":"price","precision":2,"min_move":0.01,"rounding":"half_away_from_zero"}"#,
            )
            .is_ok()
    );
    assert_eq!(chart.series_quantize_price(0, 1.005), Some(1.01));
    assert_eq!(chart.series_quantize_price(0, -1.005), Some(-1.01));
    assert_eq!(chart.series_format_price(0, 1.005).as_deref(), Some("1.01"));
    assert_eq!(
        chart.series_format_price(0, -1.005).as_deref(),
        Some("\u{2212}1.01")
    );
    assert_eq!(
        chart.series_quantize_price(0, -0.001).unwrap().to_bits(),
        0.0_f64.to_bits()
    );
    assert_eq!(
        chart.series_format_price(0, -0.001).as_deref(),
        Some("0.00")
    );
    assert_eq!(
        chart.value_snapshot(Some(2))[0].formatted_close.as_deref(),
        Some("0.00")
    );

    assert_eq!(
        chart.series_quantize_price_with_rounding(0, 1.005, TickRounding::HalfUp),
        Some(1.01)
    );
    assert_eq!(
        chart.series_quantize_price_with_rounding(0, -1.005, TickRounding::HalfUp),
        Some(-1.0)
    );
    assert_eq!(
        chart.series_quantize_price_with_rounding(0, 1.005, TickRounding::HalfDown),
        Some(1.0)
    );
    assert_eq!(
        chart.series_quantize_price_with_rounding(0, -1.005, TickRounding::HalfDown),
        Some(-1.01)
    );
    assert_eq!(
        chart.series_quantize_price_with_rounding(0, 1.005, TickRounding::HalfToEven),
        Some(1.0)
    );
    assert_eq!(
        chart.series_quantize_price_with_rounding(0, 1.015, TickRounding::HalfToEven),
        Some(1.02)
    );
    assert_eq!(
        chart.series_quantize_price_with_rounding(0, -1.005, TickRounding::HalfToEven),
        Some(-1.0)
    );
    assert_eq!(
        chart.series_quantize_price_with_rounding(0, 0.29, TickRounding::Floor),
        Some(0.29)
    );
    assert_eq!(
        chart.series_quantize_price_with_rounding(0, 0.07, TickRounding::Ceil),
        Some(0.07)
    );
    assert_eq!(
        chart.series_quantize_price_with_rounding(0, -1.005, TickRounding::Trunc),
        Some(-1.0)
    );

    // 2. Nickel (0.05) and quarter (0.25) with configured HalfToEven rounding.
    assert!(
        chart
            .series_apply_price_format_checked(
                0,
                r#"{"type":"price","precision":2,"min_move":0.05,"rounding":"half_to_even"}"#,
            )
            .is_ok()
    );
    assert_eq!(chart.series_quantize_price(0, 0.15), Some(0.15));
    assert_eq!(chart.series_quantize_price(0, 100.025), Some(100.0));
    assert_eq!(chart.series_quantize_price(0, 100.075), Some(100.1));
    assert_eq!(
        chart.series_format_price(0, 100.025).as_deref(),
        Some("100.00")
    );
    assert_eq!(
        chart.series_format_price(0, 100.075).as_deref(),
        Some("100.10")
    );
    let opts: serde_json::Value =
        serde_json::from_str(&chart.series_options_json(0).unwrap()).unwrap();
    assert_eq!(opts["price_format"]["rounding"], "half_to_even");

    // 3. Rational increments 1/32 and 1/64 round-trip cleanly and propagate to derived indicators
    //    and drawing snap increments.
    assert!(
        chart
            .series_apply_price_format_checked(
                0,
                r#"{"type":"price","precision":5,"increment":{"numerator":1,"denominator":32},"rounding":"half_away_from_zero"}"#,
            )
            .is_ok()
    );
    assert_eq!(
        chart.series_quantize_price(0, 100.0 + 1.0 / 64.0),
        Some(100.0 + 1.0 / 32.0)
    );
    assert_eq!(
        chart.series_quantize_price_with_rounding(0, 100.0 + 1.0 / 64.0, TickRounding::HalfToEven),
        Some(100.0)
    );
    assert_eq!(
        chart.series_format_price(0, 100.0 + 1.0 / 64.0).as_deref(),
        Some("100.03125")
    );
    assert_eq!(
        chart.position_price_increment(0, DrawingPriceScale::Right),
        Some((
            PriceIncrement::rational(1, 32).unwrap(),
            TickRounding::HalfAwayFromZero
        ))
    );
    let opts: serde_json::Value =
        serde_json::from_str(&chart.series_options_json(0).unwrap()).unwrap();
    assert_eq!(
        opts["price_format"]["increment"],
        serde_json::json!({"numerator": 1, "denominator": 32})
    );
    assert_eq!(opts["price_format"]["min_move"], 1.0 / 32.0);

    let sma = chart.add_sma(0, 2).unwrap();
    assert_eq!(
        chart.series_quantize_price(sma, 100.0 + 1.0 / 64.0),
        Some(100.0 + 1.0 / 32.0)
    );

    assert!(
        chart
            .series_apply_price_format_checked(
                0,
                r#"{"type":"price","precision":6,"increment":{"numerator":1,"denominator":64},"rounding":"half_down"}"#,
            )
            .is_ok()
    );
    assert_eq!(
        chart.series_quantize_price(0, 100.0 + 1.0 / 128.0),
        Some(100.0)
    );
    assert_eq!(
        chart.series_quantize_price(0, -(100.0 + 1.0 / 128.0)),
        Some(-(100.0 + 1.0 / 64.0))
    );
    assert_eq!(
        chart
            .series_format_price(0, -(100.0 + 1.0 / 128.0))
            .as_deref(),
        Some("\u{2212}100.015625")
    );

    // 4. High precision (8 and 12 decimals) without floating-point overflow or step drift.
    assert!(
        chart
            .series_apply_price_format_checked(
                0,
                r#"{"type":"price","precision":8,"min_move":0.00000001,"rounding":"half_away_from_zero"}"#,
            )
            .is_ok()
    );
    assert_eq!(chart.series_quantize_price(0, 0.00000003), Some(0.00000003));
    assert_eq!(
        chart.series_quantize_price(0, 0.000000015),
        Some(0.00000002)
    );
    assert_eq!(
        chart.series_quantize_price(0, -0.000000015),
        Some(-0.00000002)
    );
    assert_eq!(
        chart.series_format_price(0, 999_999.12345678).as_deref(),
        Some("999,999.12345678")
    );

    assert!(
        chart
            .series_apply_price_format_checked(
                0,
                r#"{"type":"price","precision":12,"min_move":1e-12}"#,
            )
            .is_ok()
    );
    assert_eq!(
        chart.series_format_price(0, 0.123456789012).as_deref(),
        Some("0.123456789012")
    );
    assert_eq!(
        chart.series_format_price(0, -0.123456789012).as_deref(),
        Some("\u{2212}0.123456789012")
    );

    // 5. Atomic validation rejects malformed patches without mutating state.
    let before = chart.series_options_json(0).unwrap();
    for bad in [
        r#"{"type":"price","min_move":0}"#,
        r#"{"type":"price","min_move":-0.01}"#,
        r#"{"type":"price","precision":16}"#,
        r#"{"type":"price","increment":{"numerator":0,"denominator":32}}"#,
        r#"{"type":"price","increment":{"numerator":1,"denominator":0}}"#,
        r#"{"type":"price","increment":{"numerator":1,"denominator":10000000000000000}}"#,
        r#"{"type":"price","rounding":"nearest_magic"}"#,
    ] {
        let err = chart
            .series_apply_price_format_checked(0, bad)
            .expect_err(bad);
        assert_eq!(err.code, ErrorCode::InvalidOptions, "{bad}");
    }
    assert_eq!(chart.series_options_json(0).unwrap(), before);
    assert_eq!(chart.series_quantize_price(0, f64::NAN), None);
    assert_eq!(chart.series_quantize_price(0, f64::INFINITY), None);
    assert_eq!(chart.series_quantize_price(999, 1.0), None);
}

#[test]
fn e04_3_fractional_display_consumer_labels_and_round_trips() {
    let mut chart = ChartEngine::new(900.0, 500.0, 1.0);
    let p0 = 118.0 + 1.0 / 32.0;
    let p1 = 118.0 + 16.0 / 32.0;
    let p2 = 118.0 + 31.0 / 32.0;
    chart
        .set_series_data(
            0,
            &[1_700_000_000.0, 1_700_000_060.0, 1_700_000_120.0],
            &[p0, p1, p2],
            &[p2, p2, p2],
            &[p0, p0, p0],
            &[p0, p1, p2],
        )
        .unwrap();
    let hline = chart
        .add_drawing(
            DrawingKind::HorizontalLine,
            0,
            vec![DrawingPoint {
                logical: 1.0,
                price: p1,
            }],
            None,
        )
        .unwrap();
    let price_label = chart
        .add_drawing(
            DrawingKind::PriceLabel,
            0,
            vec![DrawingPoint {
                logical: 0.0,
                price: p0,
            }],
            None,
        )
        .unwrap();
    assert!(hline > 0 && price_label > 0);

    chart.time_scale.set_width(760.0);
    chart.fit_content();

    // 1. 1/32 slash style across ticks, last-value, hline, drawing body, value_snapshot,
    //    consumer label helper, and bit-exact round-trip parse.
    assert!(
        chart
            .series_apply_price_format_checked(
                0,
                r#"{"type":"fractional","denominator":32,"style":"slash"}"#,
            )
            .is_ok()
    );
    let opts: serde_json::Value =
        serde_json::from_str(&chart.series_options_json(0).unwrap()).unwrap();
    assert_eq!(opts["price_format"]["type"], "fractional");
    assert_eq!(opts["price_format"]["denominator"], 32);
    assert_eq!(opts["price_format"]["style"], "slash");
    assert_eq!(opts["price_format"]["min_move"], 1.0 / 32.0);

    let frame = chart.build_frame();
    let axis = chart.build_axis_frame(
        100.0,
        |t, _| t.len() as f64 * 7.0,
        |t, _| t.len() as f64 * 6.0,
    );
    let axis_texts: Vec<String> = axis.labels.iter().map(|l| l.text.clone()).collect();
    let pane_texts: Vec<String> = frame.panes[0]
        .main
        .iter()
        .filter_map(|p| match p {
            charts_render::draw_list::Prim::Text { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect();
    assert!(
        axis_texts.iter().any(|t| t == "118 31/32"),
        "last-value label in 1/32 slash: {axis_texts:?}"
    );
    assert!(
        axis_texts.iter().any(|t| t == "118 16/32"),
        "hline label in 1/32 slash: {axis_texts:?}"
    );
    assert!(
        axis_texts.iter().any(|t| t.contains("/32")),
        "axis ticks must format in 32nds: {axis_texts:?}"
    );
    assert!(
        pane_texts.iter().any(|t| t == "118 1/32"),
        "drawing PriceLabel body in 1/32 slash: {pane_texts:?}"
    );
    assert_eq!(
        chart.value_snapshot(Some(0))[0].formatted_close.as_deref(),
        Some("118 1/32")
    );

    // Consumer shared label + round-trip parse for 1/32 slash (including half-tick override & negatives).
    let lbl = chart
        .series_format_price_label(0, 118.0 + 1.0 / 64.0, Some(TickRounding::HalfAwayFromZero))
        .unwrap();
    assert_eq!(lbl.price, 118.0 + 1.0 / 32.0);
    assert_eq!(lbl.text, "118 1/32");
    assert_eq!(chart.series_parse_price(0, &lbl.text), Some(lbl.price));

    let lbl_even = chart
        .series_format_price_label(0, 118.0 + 1.0 / 64.0, Some(TickRounding::HalfToEven))
        .unwrap();
    assert_eq!(lbl_even.price, 118.0);
    assert_eq!(lbl_even.text, "118");
    assert_eq!(chart.series_parse_price(0, &lbl_even.text), Some(118.0));

    let neg_lbl = chart
        .series_format_price_label(0, -(118.0 + 1.0 / 32.0), None)
        .unwrap();
    assert_eq!(neg_lbl.text, "\u{2212}118 1/32");
    assert_eq!(
        chart.series_parse_price(0, &neg_lbl.text),
        Some(-(118.0 + 1.0 / 32.0))
    );

    // 2. 1/32 quote style & 1/64 quote + slash round-trips (including CME ZN half-32nds).
    assert!(
        chart
            .series_apply_price_format_checked(
                0,
                r#"{"type":"fractional","denominator":32,"style":"quote"}"#,
            )
            .is_ok()
    );
    let q32 = chart.series_format_price_label(0, p0, None).unwrap();
    assert_eq!(q32.text, "118'01");
    assert_eq!(chart.series_parse_price(0, &q32.text), Some(p0));

    assert!(
        chart
            .series_apply_price_format_checked(
                0,
                r#"{"type":"fractional","denominator":64,"style":"quote"}"#,
            )
            .is_ok()
    );
    for num in [0_i32, 1, 2, 32, 33, 63] {
        let pos = 110.0 + num as f64 / 64.0;
        let lbl = chart.series_format_price_label(0, pos, None).unwrap();
        assert_eq!(
            chart.series_parse_price(0, &lbl.text).unwrap().to_bits(),
            pos.to_bits()
        );
        let neg = -(110.0 + num as f64 / 64.0);
        let nlbl = chart.series_format_price_label(0, neg, None).unwrap();
        assert_eq!(
            chart.series_parse_price(0, &nlbl.text).unwrap().to_bits(),
            neg.to_bits()
        );
    }
    assert_eq!(
        chart
            .series_format_price_label(0, 110.0 + 33.0 / 64.0, None)
            .unwrap()
            .text,
        "110'165"
    );

    // 3. Atomic validation rejects invalid denominator / style without mutating state.
    let before = chart.series_options_json(0).unwrap();
    for bad in [
        r#"{"type":"fractional","denominator":1}"#,
        r#"{"type":"fractional","denominator":2048}"#,
        r#"{"type":"fractional","style":"decimal"}"#,
    ] {
        let err = chart
            .series_apply_price_format_checked(0, bad)
            .expect_err(bad);
        assert_eq!(err.code, ErrorCode::InvalidOptions, "{bad}");
    }
    assert_eq!(chart.series_options_json(0).unwrap(), before);
    // Raw feed values remain completely untouched.
    assert_eq!(chart.series_data(0)[0].close.to_bits(), p0.to_bits());
}

#[test]
fn e04_4_price_dependent_tick_tables_both_directions_and_boundary_ties() {
    let mut chart = ChartEngine::new(900.0, 420.0, 1.0);
    chart
        .set_series_data(
            0,
            &[1_700_000_000.0, 1_700_000_060.0, 1_700_000_120.0],
            &[2.90, 2.95, 3.10],
            &[2.98, 3.05, 3.25],
            &[2.85, 2.90, 3.00],
            &[2.95, 3.00, 3.15],
        )
        .unwrap();

    // 1. US Options: $0.05 below $3.00, $0.10 at/above $3.00.
    assert!(
        chart
            .series_apply_price_format_checked(
                0,
                r#"{"type":"price","precision":2,"tick_table":[
                    {"min_price":0.0,"min_move":0.05,"precision":2},
                    {"min_price":3.0,"min_move":0.10,"precision":2}
                ]}"#,
            )
            .is_ok()
    );

    // Bidirectional stepping across the $3.00 tier boundary (single-step and multi-step).
    let mut up = vec![2.90];
    for _ in 0..4 {
        up.push(
            chart
                .series_step_price(0, *up.last().unwrap(), 1, None)
                .unwrap(),
        );
    }
    assert_eq!(up, vec![2.90, 2.95, 3.00, 3.10, 3.20]);
    assert_eq!(chart.series_step_price(0, 2.90, 4, None), Some(3.20));

    let mut down = vec![3.20];
    for _ in 0..4 {
        down.push(
            chart
                .series_step_price(0, *down.last().unwrap(), -1, None)
                .unwrap(),
        );
    }
    assert_eq!(down, vec![3.20, 3.10, 3.00, 2.95, 2.90]);
    assert_eq!(chart.series_step_price(0, 3.20, -4, None), Some(2.90));

    // Exact half-tick ties approaching $3.00 from below (2.975) and above (3.05).
    for (mode, exp_below, exp_above) in [
        (TickRounding::HalfAwayFromZero, 3.00, 3.10),
        (TickRounding::HalfUp, 3.00, 3.10),
        (TickRounding::HalfDown, 2.95, 3.00),
        (TickRounding::HalfToEven, 3.00, 3.00),
        (TickRounding::Floor, 2.95, 3.00),
        (TickRounding::Ceil, 3.00, 3.10),
        (TickRounding::Trunc, 2.95, 3.00),
    ] {
        assert_eq!(
            chart.series_quantize_price_with_rounding(0, 2.975, mode),
            Some(exp_below),
            "below tie {mode:?}"
        );
        assert_eq!(
            chart.series_quantize_price_with_rounding(0, 3.05, mode),
            Some(exp_above),
            "above tie {mode:?}"
        );
    }

    // Drawing snapping honors the active tick table on both sides of $3.00.
    assert_eq!(
        chart.snap_position_price(0, DrawingPriceScale::Right, 2.92),
        2.90
    );
    assert_eq!(
        chart.snap_position_price(0, DrawingPriceScale::Right, 2.975),
        3.00
    );
    assert_eq!(
        chart.snap_position_price(0, DrawingPriceScale::Right, 3.05),
        3.10
    );

    // Options JSON exposes the tick table tiers.
    let opts: serde_json::Value =
        serde_json::from_str(&chart.series_options_json(0).unwrap()).unwrap();
    let tiers = opts["price_format"]["tick_table"].as_array().unwrap();
    assert_eq!(tiers.len(), 2);
    assert_eq!(tiers[0]["min_price"], 0.0);
    assert_eq!(tiers[1]["min_price"], 3.0);

    // 2. SEC Rule 612: $0.0001 (precision 4) below $1.00, $0.01 (precision 2) at/above $1.00.
    chart
        .set_series_data(
            0,
            &[1_700_000_000.0, 1_700_000_060.0],
            &[0.9999, 1.00],
            &[0.99995, 1.05],
            &[0.9995, 0.9999],
            &[0.9999, 1.005],
        )
        .unwrap();
    assert!(
        chart
            .series_apply_price_format_checked(
                0,
                r#"{"type":"price","precision":2,"tick_table":[
                    {"min_price":0.0,"min_move":0.0001,"precision":4},
                    {"min_price":1.0,"min_move":0.01,"precision":2}
                ]}"#,
            )
            .is_ok()
    );
    let sub = chart.series_format_price_label(0, 0.9999, None).unwrap();
    assert_eq!(sub.price, 0.9999);
    assert_eq!(sub.text, "0.9999");
    let cross = chart.series_format_price_label(0, 0.99996, None).unwrap();
    assert_eq!(cross.price, 1.0);
    assert_eq!(cross.text, "1.00");
    let above = chart.series_format_price_label(0, 1.005, None).unwrap();
    assert_eq!(above.price, 1.01);
    assert_eq!(above.text, "1.01");
    assert_eq!(chart.series_step_price(0, 0.9999, 2, None), Some(1.01));
    assert_eq!(chart.series_step_price(0, 1.01, -2, None), Some(0.9999));
    assert_eq!(
        chart.value_snapshot(Some(0))[0].formatted_close.as_deref(),
        Some("0.9999")
    );
    assert_eq!(
        chart.value_snapshot(Some(1))[0].formatted_close.as_deref(),
        Some("1.01")
    );
    // Raw feed value stays untouched.
    assert_eq!(chart.series_data(0)[1].close, 1.005);

    // 3. Atomic rejection of malformed tick tables without mutating state.
    let before = chart.series_options_json(0).unwrap();
    for bad in [
        r#"{"type":"price","tick_table":[]}"#,
        r#"{"type":"price","tick_table":[{"min_price":3.0,"min_move":0.1},{"min_price":3.0,"min_move":0.2}]}"#,
        r#"{"type":"price","tick_table":[{"min_price":5.0,"min_move":0.1},{"min_price":1.0,"min_move":0.05}]}"#,
        r#"{"type":"price","tick_table":[{"min_price":0.0,"min_move":0.0}]}"#,
        r#"{"type":"price","tick_table":[{"min_price":0.0,"min_move":0.05,"precision":16}]}"#,
    ] {
        let err = chart
            .series_apply_price_format_checked(0, bad)
            .expect_err(bad);
        assert_eq!(err.code, ErrorCode::InvalidOptions, "{bad}");
    }
    assert_eq!(chart.series_options_json(0).unwrap(), before);

    // 4. Passing tick_table: null clears the table and reverts to uniform min_move.
    assert!(
        chart
            .series_apply_price_format_checked(
                0,
                r#"{"type":"price","precision":2,"min_move":0.05,"tick_table":null}"#,
            )
            .is_ok()
    );
    let cleared: serde_json::Value =
        serde_json::from_str(&chart.series_options_json(0).unwrap()).unwrap();
    assert!(cleared["price_format"].get("tick_table").is_none());
    assert_eq!(chart.series_step_price(0, 3.00, 1, None), Some(3.05));
}

#[test]
fn e04_5_snapping_repeated_dragging_and_label_export_drift() {
    // 1. Repeated drawing dragging + keyboard nudging across all E04 tick regimes:
    //    0.01, 0.05, 0.25, 1/32, 1/64, 0.00000001, negative prices, and US Options tick table.
    struct Regime<'a> {
        name: &'a str,
        pf_json: &'a str,
        low: f64,
        high: f64,
        start: f64,
        steps: usize,
        expected_peak: f64,
    }
    let regimes = [
        Regime {
            name: "cent_0_01",
            pf_json: r#"{"type":"price","precision":2,"min_move":0.01}"#,
            low: 99.85,
            high: 100.25,
            start: 100.00,
            steps: 10,
            expected_peak: 100.10,
        },
        Regime {
            name: "nickel_0_05",
            pf_json: r#"{"type":"price","precision":2,"min_move":0.05}"#,
            low: 99.50,
            high: 101.00,
            start: 100.05,
            steps: 10,
            expected_peak: 100.55,
        },
        Regime {
            name: "quarter_0_25",
            pf_json: r#"{"type":"price","precision":2,"min_move":0.25}"#,
            low: 4998.0,
            high: 5005.0,
            start: 5000.25,
            steps: 8,
            expected_peak: 5002.25,
        },
        Regime {
            name: "treasury_1_32_quote",
            pf_json: r#"{"type":"fractional","denominator":32,"style":"quote"}"#,
            low: 117.75,
            high: 118.75,
            start: 118.0 + 1.0 / 32.0,
            steps: 8,
            expected_peak: 118.0 + 9.0 / 32.0,
        },
        Regime {
            name: "treasury_1_64_slash",
            pf_json: r#"{"type":"fractional","denominator":64,"style":"slash"}"#,
            low: 110.25,
            high: 110.875,
            start: 110.0 + 33.0 / 64.0,
            steps: 8,
            expected_peak: 110.0 + 41.0 / 64.0,
        },
        Regime {
            name: "satoshi_1e_8",
            pf_json: r#"{"type":"price","precision":8,"min_move":0.00000001}"#,
            low: 0.00000010,
            high: 0.00000045,
            start: 0.00000020,
            steps: 10,
            expected_peak: 0.00000030,
        },
        Regime {
            name: "negative_prices",
            pf_json: r#"{"type":"price","precision":2,"min_move":0.05}"#,
            low: -10.50,
            high: -9.00,
            start: -10.05,
            steps: 10,
            expected_peak: -9.55,
        },
        Regime {
            name: "us_options_tick_table",
            pf_json: r#"{"type":"price","precision":2,"tick_table":[
                {"min_price":0.0,"min_move":0.05,"precision":2},
                {"min_price":3.0,"min_move":0.10,"precision":2}
            ]}"#,
            low: 2.70,
            high: 3.50,
            start: 2.90,
            steps: 4,
            expected_peak: 3.20,
        },
    ];

    for regime in &regimes {
        let mut chart = ChartEngine::new(900.0, 420.0, 1.0);
        let raw_close0 = regime.low + (regime.high - regime.low) * 0.371234567;
        let raw_close1 = regime.low + (regime.high - regime.low) * 0.628765433;
        chart
            .set_series_data(
                0,
                &[1_700_000_000.0, 1_700_000_060.0, 1_700_000_120.0],
                &[regime.low, raw_close0, raw_close1],
                &[regime.high, regime.high, regime.high],
                &[regime.low, regime.low, regime.low],
                &[raw_close0, raw_close1, regime.start],
            )
            .unwrap();
        chart
            .series_apply_price_format_checked(0, regime.pf_json)
            .expect(regime.name);

        let id = chart
            .add_drawing(
                DrawingKind::HorizontalLine,
                0,
                vec![DrawingPoint {
                    logical: 1.0,
                    price: regime.start,
                }],
                None,
            )
            .expect(regime.name);
        chart.set_selected_drawing(Some(id));

        chart.time_scale.set_width(780.0);
        chart.fit_content();
        chart.build_frame();
        let _ = chart.build_axis_frame(
            100.0,
            |s, _| s.len() as f64 * 7.0,
            |s, _| s.len() as f64 * 6.0,
        );

        // Repeat 10 full up-and-back nudge cycles (covering tier transitions in both directions).
        for _ in 0..10 {
            for _ in 0..regime.steps {
                assert!(
                    chart.nudge_selected_drawing(0.0, -1.0, None),
                    "{} nudge up",
                    regime.name
                );
            }
            assert_eq!(
                chart.drawing(id).unwrap().points[0].price.to_bits(),
                regime.expected_peak.to_bits(),
                "{} peak drift",
                regime.name
            );
            for _ in 0..regime.steps {
                assert!(
                    chart.nudge_selected_drawing(0.0, 1.0, None),
                    "{} nudge down",
                    regime.name
                );
            }
            assert_eq!(
                chart.drawing(id).unwrap().points[0].price.to_bits(),
                regime.start.to_bits(),
                "{} return drift",
                regime.name
            );
        }

        // Real pointer drag to peak and back to start 15 times — verify zero drift.
        let y_start = chart.series_price_to_coordinate(0, regime.start).unwrap();
        let y_peak = chart
            .series_price_to_coordinate(0, regime.expected_peak)
            .unwrap();
        let drag_x = chart.pane_left + 140.0;
        for _ in 0..15 {
            assert!(
                chart.drawing_drag_start_at(drag_x, y_start),
                "{} drag start",
                regime.name
            );
            chart.drawing_drag_to(drag_x, y_peak, DrawingModifiers::default());
            chart.drawing_drag_end();
            assert_eq!(
                chart.drawing(id).unwrap().points[0].price.to_bits(),
                regime.expected_peak.to_bits(),
                "{} pointer drag peak",
                regime.name
            );
            assert!(
                chart.drawing_drag_start_at(drag_x, y_peak),
                "{} drag back start",
                regime.name
            );
            chart.drawing_drag_to(drag_x, y_start, DrawingModifiers::default());
            chart.drawing_drag_end();
            assert_eq!(
                chart.drawing(id).unwrap().points[0].price.to_bits(),
                regime.start.to_bits(),
                "{} pointer drag return",
                regime.name
            );
        }

        // Compare rendered horizontal-line axis label vs consumer label vs parsed label vs export JSON.
        chart.build_frame();
        let axis = chart.build_axis_frame(
            100.0,
            |s, _| s.len() as f64 * 7.0,
            |s, _| s.len() as f64 * 6.0,
        );
        let exported: serde_json::Value =
            serde_json::from_str(&chart.export_state_json().unwrap()).unwrap();
        let exported_price = exported["drawings"][0]["anchors"][0]["price"]
            .as_f64()
            .unwrap();
        assert_eq!(
            exported_price.to_bits(),
            regime.start.to_bits(),
            "{} exported drawing price",
            regime.name
        );
        let shared = chart
            .series_format_price_label(0, exported_price, None)
            .unwrap();
        assert_eq!(shared.price.to_bits(), exported_price.to_bits());
        assert_eq!(
            chart.series_parse_price(0, &shared.text).unwrap().to_bits(),
            exported_price.to_bits(),
            "{} round-trip parse",
            regime.name
        );
        assert!(
            axis.labels.iter().any(|l| l.text == shared.text),
            "{}: rendered axis labels {:?} missing {}",
            regime.name,
            axis.labels
                .iter()
                .map(|l| l.text.as_str())
                .collect::<Vec<_>>(),
            shared.text
        );
        // Raw feed values survived untouched.
        assert_eq!(
            chart.series_data(0)[0].close.to_bits(),
            raw_close0.to_bits()
        );
        assert_eq!(
            chart.series_data(0)[1].close.to_bits(),
            raw_close1.to_bits()
        );
    }

    // 2. Trading keyboard stepping & pointer dragging: zero float drift on 0.05 tick_size and
    //    exact cross-tier stepping/snapping on US Options tick table ($0.05 below $3, $0.10 >= $3).
    let mut chart = ChartEngine::new(900.0, 420.0, 1.0);
    chart
        .set_series_data(
            0,
            &[1_700_000_000.0, 1_700_000_060.0],
            &[2.70, 3.00],
            &[3.50, 3.50],
            &[2.60, 2.60],
            &[2.95, 3.10],
        )
        .unwrap();
    chart
        .series_apply_price_format_checked(
            0,
            r#"{"type":"price","precision":2,"tick_table":[
                {"min_price":0.0,"min_move":0.05,"precision":2},
                {"min_price":3.0,"min_move":0.10,"precision":2}
            ]}"#,
        )
        .unwrap();
    let order_id = OrderId::new("opt-ord-1").unwrap();
    let make_order = |price: f64| WorkingOrder {
        id: order_id.clone(),
        account_id: None,
        pane_index: 0,
        price_scale: TradingPriceScale::Right,
        side: OrderSide::Buy,
        kind: OrderKind::Limit,
        role: OrderRole::TakeProfit,
        status: OrderStatus::Working,
        price,
        stop_price: None,
        quantity: 10.0,
        filled_quantity: 0.0,
        position_id: None,
        parent_order_id: None,
        bracket_id: None,
        oco_group_id: None,
        revision: 1,
        annotations: vec![],
        trailing_trigger_price: None,
        break_even_trigger_price: None,
    };
    chart
        .set_trading_snapshot(TradingSnapshot {
            instrument: InstrumentMetadata::default(),
            positions: vec![],
            orders: vec![make_order(2.90)],
            executions: vec![],
            round_trips: vec![],
        })
        .unwrap();
    chart.time_scale.set_width(780.0);
    chart.fit_content();
    chart.build_frame();

    // Keyboard stepping across the $3.00 tier boundary 10 times: 2.90 -> 2.95 -> 3.00 -> 3.10 -> 3.20 -> back.
    assert!(chart.trading_keyboard_start_order(&order_id));
    for _ in 0..10 {
        for expected in [2.95_f64, 3.00, 3.10, 3.20] {
            assert!(chart.trading_keyboard_adjust(1));
            assert_eq!(
                chart.trading_preview().unwrap().price.to_bits(),
                expected.to_bits()
            );
        }
        for expected in [3.10_f64, 3.00, 2.95, 2.90] {
            assert!(chart.trading_keyboard_adjust(-1));
            assert_eq!(
                chart.trading_preview().unwrap().price.to_bits(),
                expected.to_bits()
            );
        }
    }
    // Step up to 3.10, commit, and verify rendered axis label matches exported intent price.
    assert!(chart.trading_keyboard_adjust(3));
    let intent = chart.trading_keyboard_commit().unwrap();
    assert_eq!(intent.price, Some(3.10));
    assert!(chart.resolve_trading_intent(intent.sequence, true));

    chart.build_frame();
    let axis = chart.build_axis_frame(
        100.0,
        |s, _| s.len() as f64 * 7.0,
        |s, _| s.len() as f64 * 6.0,
    );
    let label = chart.series_format_price_label(0, 3.10, None).unwrap();
    assert_eq!(label.text, "3.10");
    assert!(axis.labels.iter().any(|l| l.text == "3.10"));
    assert_eq!(chart.series_parse_price(0, "3.10"), Some(3.10));

    // Fixed instrument.tick_size = 0.05: 60 ticks up and 60 ticks down has zero IEEE-754 drift.
    chart
        .set_trading_snapshot(TradingSnapshot {
            instrument: InstrumentMetadata {
                tick_size: Some(0.05),
                ..InstrumentMetadata::default()
            },
            positions: vec![],
            orders: vec![make_order(2.90)],
            executions: vec![],
            round_trips: vec![],
        })
        .unwrap();
    assert!(chart.trading_keyboard_start_order(&order_id));
    for _ in 0..60 {
        assert!(chart.trading_keyboard_adjust(1));
    }
    assert_eq!(
        chart.trading_preview().unwrap().price.to_bits(),
        5.90_f64.to_bits()
    );
    for _ in 0..60 {
        assert!(chart.trading_keyboard_adjust(-1));
    }
    assert_eq!(
        chart.trading_preview().unwrap().price.to_bits(),
        2.90_f64.to_bits()
    );
    chart.cancel_trading_drag();

    // 3. Alert create chip snaps onto the active tick table without label/value drift.
    chart.set_alert_create_button_visible(true);
    let y_above = chart.series_price_to_coordinate(0, 3.06).unwrap();
    chart.set_crosshair_at(chart.pane_left + 120.0, y_above);
    let chip = chart.alert_create_chip().unwrap();
    assert_eq!(chip.price.to_bits(), 3.10_f64.to_bits());
    let alert_lbl = chart
        .series_format_price_label(0, chip.price, None)
        .unwrap();
    assert_eq!(alert_lbl.text, "3.10");
    assert_eq!(chart.series_parse_price(0, &alert_lbl.text), Some(3.10));
}

#[test]
fn removing_an_emptied_overlay_scale_leaves_a_drawable_chart() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    install_bars(&mut chart, 3);
    let overlay = chart.add_series(SeriesKind::Line);
    let scale = chart
        .add_price_scale(0, "overlay-scale", PriceScaleSide::Right, None, true)
        .unwrap();
    chart.set_series_price_scale(overlay, scale);
    let values = [60_000.0, 61_000.0, 62_000.0];
    chart
        .set_series_data(
            overlay,
            &[1.0, 2.0, 3.0],
            &values,
            &values,
            &values,
            &values,
        )
        .unwrap();
    chart.build_frame();
    // A host primitive records its contribution before the scale goes away.
    chart.add_autoscale_contribution(PrimitiveAutoscaleContribution {
        series: 0,
        pane: 0,
        target: scale,
        min: 90.0,
        max: 110.0,
    });
    assert!(chart.remove_series(overlay));
    chart.remove_price_scale(0, scale).unwrap();
    chart.recompute_layout_with_measure(true, |_, _| 40.0, |_, _| 40.0);
    chart.build_frame();

    // A contribution recorded while a live series sat on a scale must not outlive the scale.
    let second = chart
        .add_price_scale(0, "second", PriceScaleSide::Right, None, true)
        .unwrap();
    chart.set_series_price_scale(0, second);
    chart.add_autoscale_contribution(PrimitiveAutoscaleContribution {
        series: 0,
        pane: 0,
        target: second,
        min: 1.0,
        max: 2.0,
    });
    chart.set_series_price_scale(0, PriceScaleTarget::Right);
    chart.remove_price_scale(0, second).unwrap();
    chart.build_frame();
}

#[test]
fn nearest_lookups_and_the_comparison_anchor_carry_over_declared_gaps() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    install_bars(&mut chart, 5);
    let sparse = chart.add_series(SeriesKind::Line);
    let values = [f64::NAN, 50.0, f64::NAN, 51.0, f64::NAN];
    chart
        .set_series_data(
            sparse,
            &[1.0, 2.0, 3.0, 4.0, 5.0],
            &values,
            &values,
            &values,
            &values,
        )
        .unwrap();
    let close = |index, direction| {
        chart
            .series_data_by_index(sparse, index, direction)
            .map(|point| point.close)
    };
    assert_eq!(close(2, MismatchDirection::NearestLeft), Some(50.0));
    assert_eq!(close(2, MismatchDirection::NearestRight), Some(51.0));
    assert_eq!(close(0, MismatchDirection::NearestLeft), None);
    assert_eq!(close(4, MismatchDirection::NearestRight), None);
    assert!(close(2, MismatchDirection::None).is_some_and(f64::is_nan));

    assert!(chart.set_comparison_anchor(Some(3.0)));
    let entry = chart
        .comparison_legend_snapshot()
        .into_iter()
        .find(|entry| entry.series_id == sparse)
        .unwrap();
    assert_eq!(entry.anchor_value, Some(50.0));
    assert_eq!(entry.percent_change, Some(2.0));
}

#[test]
fn comparison_bases_ignore_scrolling_and_skip_zero_values() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    chart.time_scale.set_width(800.0);
    let times = [1.0, 2.0, 3.0, 4.0];
    let set = |chart: &mut ChartEngine, id, values: [f64; 4]| {
        chart
            .set_series_data(id, &times, &values, &values, &values, &values)
            .unwrap();
    };
    set(&mut chart, 0, [0.0, 10.0, 5.0, 20.0]);
    let normal = chart.add_series(SeriesKind::Line);
    set(&mut chart, normal, [100.0, 110.0, 120.0, 130.0]);
    let later = chart.add_series(SeriesKind::Line);
    set(&mut chart, later, [f64::NAN, f64::NAN, 200.0, 210.0]);
    chart.set_price_scale_mode(0, false, PriceScaleMode::Percentage);
    assert!(chart.set_comparison_anchor(Some(1.0)));
    chart.layout_panes(500.0);
    chart.fit_content();
    chart.autoscale_visible();

    // No value at the anchor: the first one stays the base wherever the view starts.
    assert_eq!(chart.series_base_value(later, 0), Some(200.0));
    assert_eq!(chart.series_base_value(later, 3), Some(200.0));
    // Zero has no percentage, and the scale converts through the next series.
    assert_eq!(chart.series_base_value(0, 0), None);
    assert_eq!(chart.series_coordinate_to_price(0, 100.0), None);
    let context = chart.chart_context_at(5.0, 5.0).unwrap();
    assert!(context.price > 130.0, "{}", context.price);

    chart.set_price_scale_mode(0, false, PriceScaleMode::Normal);
    assert_eq!(chart.series_base_value(0, 0), Some(0.0));

    // A rise from a negative base reads as a gain, as it does on the chart.
    set(&mut chart, normal, [-10.0, -8.0, -7.0, -5.0]);
    let legend = chart.comparison_legend_snapshot();
    let by_id = |id| legend.iter().find(|entry| entry.series_id == id).unwrap();
    assert_eq!(by_id(normal).percent_change, Some(50.0));
    assert_eq!(by_id(0).percent_change, None);
    assert_eq!(by_id(0).change, Some(20.0));
    assert_eq!(by_id(later).anchor_value, None);
}

#[test]
fn log_scale_value_tags_show_prices_not_log_coordinates() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    chart.time_scale.set_width(800.0);
    let values = [5.0, 9.0, 12.0, 47.0];
    chart
        .set_series_data(0, &[1.0, 2.0, 3.0, 4.0], &values, &values, &values, &values)
        .unwrap();
    chart.create_price_line(0, 12.0, Color::rgb(1, 2, 3), 1, LineStyle::Solid, "");
    chart.set_price_scale_mode(0, false, PriceScaleMode::Logarithmic);
    chart.layout_panes(500.0);
    chart.fit_content();
    chart.autoscale_visible();
    let axis = chart.build_axis_frame(80.0, |t, _| t.len() as f64, |t, _| t.len() as f64);
    let texts: Vec<_> = axis
        .labels
        .iter()
        .map(|label| label.text.as_str())
        .collect();
    assert!(texts.contains(&"47.00"), "last value: {texts:?}");
    assert!(texts.contains(&"12.00"), "price line: {texts:?}");
}

#[test]
fn last_value_tags_stack_in_value_order_under_a_countdown() {
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    chart.time_scale.set_width(800.0);
    let times = [60.0, 120.0, 180.0];
    // The main series is slightly higher, but its countdown row hangs below the price.
    let main = [10.0, 30.0, 12.0];
    let other = [10.0, 30.0, 11.8];
    chart
        .set_series_data(0, &times, &main, &main, &main, &main)
        .unwrap();
    let overlay = chart.add_series(SeriesKind::Line);
    chart
        .set_series_data(overlay, &times, &other, &other, &other, &other)
        .unwrap();
    chart.set_now_seconds(200.0);
    chart.layout_panes(500.0);
    chart.fit_content();
    chart.autoscale_visible();
    let axis = chart.build_axis_frame(80.0, |t, _| t.len() as f64, |t, _| t.len() as f64);
    let y = |text: &str| {
        axis.labels
            .iter()
            .find(|label| label.text == text)
            .unwrap_or_else(|| panic!("no {text} tag"))
            .y
    };
    assert!(y("12.00") < y("11.80"), "{} {}", y("12.00"), y("11.80"));
}

#[test]
fn date_only_bars_keep_their_date_in_zones_behind_utc() {
    // 2024-01-02, -03 and -04 at 00:00 UTC: what a date-only daily bar becomes.
    let days = [1_704_153_600.0, 1_704_240_000.0, 1_704_326_400.0];
    let values = [1.0, 2.0, 3.0];
    let mut chart = ChartEngine::new(800.0, 400.0, 1.0);
    chart.set_time_zone("America/New_York").unwrap();
    chart
        .set_series_data(0, &days, &values, &values, &values, &values)
        .unwrap();
    assert!(chart.format_crosshair_ts(1_704_153_600).contains("02 Jan"));

    // An intraday bar makes the axis instants again, shown in the chart's zone.
    assert!(chart.update_series_bar(0, 1_704_330_000.0, [3.0; 4]));
    assert!(chart.format_crosshair_ts(1_704_153_600).contains("01 Jan"));
}

#[test]
fn time_axis_matches_the_reference_geometry() {
    let day = 1_782_345_600.0; // 2026-06-25T00:00:00Z
    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    let times = [day, day + 86_400.0, day + 172_800.0];
    let values = [10.0; 3];
    chart
        .set_series_data(0, &times, &values, &values, &values, &values)
        .unwrap();
    chart.time_scale.set_width(800.0);
    chart.fit_content();
    assert_eq!(chart.time_axis_height(), 28.0);

    let x = chart.time_to_coordinate(day).unwrap();
    chart.crosshair = Some((x, 10.0));
    let axis = chart.build_axis_frame(
        80.0,
        |text, _| text.len() as f64 * 7.0,
        |text, _| text.len() as f64 * 6.0,
    );
    let tag = axis
        .labels
        .iter()
        .find(|label| label.midpoint == AxisTextMidpoint::StableTime)
        .expect("crosshair time tag");
    // Daily bars carry no time of day, and the date reads `25 Jun '26`.
    assert_eq!(tag.text, "25 Jun '26");
    assert_eq!(tag.background_corners, AxisLabelCorners::ALL);
    let (_, top, width, height, _) = tag.background.expect("boxed time tag");
    assert_eq!(
        (top, height, width),
        (chart.pane_h + 3.0, 22.0, 10.0 * 7.0 + 16.0)
    );
    assert_eq!(tag.y, chart.pane_h + 14.0);
}

#[test]
fn time_of_day_follows_the_bar_times_until_the_host_chooses() {
    let day = 1_782_345_600.0; // 2026-06-25T00:00:00Z
    let load = |offsets: [f64; 2]| {
        let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
        let times = offsets.map(|offset| day + offset);
        let values = [10.0; 2];
        chart
            .set_series_data(0, &times, &values, &values, &values, &values)
            .unwrap();
        chart
    };
    let second_bar =
        |chart: &ChartEngine, offset: f64| chart.format_crosshair_ts((day + offset) as i64);
    assert_eq!(second_bar(&load([0.0, 86_400.0]), 86_400.0), "26 Jun '26");
    assert_eq!(
        second_bar(&load([0.0, 3_600.0]), 3_600.0),
        "25 Jun '26   01:00"
    );
    let mut seconds = load([0.0, 5.0]);
    assert_eq!(second_bar(&seconds, 5.0), "25 Jun '26   00:00:05");
    seconds.set_seconds_visible(false);
    assert_eq!(second_bar(&seconds, 5.0), "25 Jun '26   00:00");
}

#[test]
fn time_labels_are_clipped_to_the_pane_width() {
    use charts_render::draw_list::Prim;

    let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
    install_bars(&mut chart, 200);
    let axis = chart.build_axis_frame(
        80.0,
        |text, _| text.len() as f64 * 7.0,
        |text, _| text.len() as f64 * 6.0,
    );
    let mut prims = Vec::new();
    chart.build_axis_primitives_into(&axis, &mut prims);
    let push = prims
        .iter()
        .position(|prim| matches!(prim, Prim::PushClip { .. }))
        .expect("clip before the time labels");
    let pop = prims
        .iter()
        .position(|prim| matches!(prim, Prim::PopClip))
        .expect("balanced clip");
    let Prim::PushClip { rect } = &prims[push] else {
        unreachable!()
    };
    assert_eq!(f64::from(rect.x), chart.pane_left);
    assert_eq!(f64::from(rect.w), chart.pane_w.round());
    assert_eq!(f64::from(rect.y), chart.pane_h.round());
    let clipped: Vec<_> = prims[push + 1..pop]
        .iter()
        .filter_map(|prim| match prim {
            Prim::Text { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    let expected: Vec<_> = axis.labels[axis.time_labels.clone()]
        .iter()
        .map(|label| label.text.as_str())
        .collect();
    assert!(!expected.is_empty());
    assert_eq!(clipped, expected);
}

/// Everything a refused pane operation must leave alone, including the ids it would have issued.
fn pane_topology(chart: &ChartEngine) -> (usize, usize, usize, Vec<SeriesId>, u32, u32, bool) {
    (
        chart.panes.len(),
        chart.series.len(),
        chart.indicators.len(),
        chart.series_order().to_vec(),
        chart.next_pane_id,
        chart.next_persistent_pane_id,
        chart.can_undo(),
    )
}

fn fill_panes(chart: &mut ChartEngine) {
    while chart.panes.len() < PERSISTENCE_MAX_PANES {
        chart.add_pane(true).expect("room for another pane");
    }
}

#[test]
fn the_pane_limit_refuses_every_way_to_a_65th_pane() {
    let mut chart = ChartEngine::new(800.0, 4000.0, 1.0);
    install_bars(&mut chart, 20);
    let line = chart.add_series(SeriesKind::Line);
    // The last index creates every pane up to it.
    assert!(chart.try_set_series_pane(line, 63, None));
    assert_eq!(chart.panes.len(), 64);

    let before = pane_topology(&chart);
    assert_eq!(chart.add_pane(true), None);
    assert_eq!(
        chart
            .add_pane_with_domain(true, HorizontalDomain::Temporal)
            .unwrap_err()
            .code(),
        ErrorCode::ResourceLimit
    );
    for index in [64, 1000, u32::MAX as usize, usize::MAX] {
        assert!(!chart.try_set_series_pane(line, index, None), "{index}");
        assert!(
            !chart.try_set_series_pane_and_scale(line, index, None, "right"),
            "{index}"
        );
        chart.set_series_pane(line, index, None);
    }
    assert_eq!(pane_topology(&chart), before);
    assert_eq!(chart.series_entry(line).unwrap().pane_index, 63);
}

#[test]
fn a_full_chart_refuses_studies_that_need_a_pane() {
    let mut chart = ChartEngine::new(800.0, 4000.0, 1.0);
    install_bars(&mut chart, 20);
    let volume = chart.add_series(SeriesKind::Histogram);
    let sma = chart.add_sma(0, 2).unwrap();
    fill_panes(&mut chart);

    let before = pane_topology(&chart);
    assert!(
        chart
            .add_indicator_kind(0, IndicatorKind::Rsi { period: 2 }, None)
            .is_empty()
    );
    assert!(chart.add_volume(0, volume, 2).is_empty());
    assert!(
        chart
            .add_mtf_indicator(0, 60, IndicatorKind::Rsi { period: 2 }, None)
            .is_empty()
    );
    assert!(!chart.set_indicator_binding_pane(sma, IndicatorPane::Separate));
    assert_eq!(pane_topology(&chart), before);
    assert_eq!(chart.series_entry(sma).unwrap().pane_index, 0);
    // A study drawn over its source needs no pane.
    assert!(chart.add_ema(0, 2).is_some());
}

#[test]
fn a_full_chart_round_trips_through_saved_state() {
    let mut chart = ChartEngine::new(800.0, 4000.0, 1.0);
    install_bars(&mut chart, 20);
    let rsi = chart.add_indicator_kind(0, IndicatorKind::Rsi { period: 2 }, None)[0];
    fill_panes(&mut chart);
    assert_eq!(chart.series_entry(rsi).unwrap().pane_index, 1);

    let document = chart.export_state_json().unwrap();
    let mut restored = ChartEngine::new(800.0, 4000.0, 1.0);
    install_bars(&mut restored, 20);
    assert_eq!(restored.import_state_json(&document).unwrap().panes, 64);
    assert_eq!(restored.panes.len(), 64);
    assert_eq!(restored.indicators.len(), 1);
    assert_eq!(restored.add_pane(true), None);
}

#[test]
fn undo_on_a_full_chart_brings_a_study_back_without_a_new_pane() {
    let mut chart = ChartEngine::new(800.0, 4000.0, 1.0);
    install_bars(&mut chart, 20);
    let rsi = chart.add_indicator_kind(0, IndicatorKind::Rsi { period: 2 }, None)[0];
    assert!(chart.remove_indicator_binding(rsi));
    fill_panes(&mut chart);

    assert!(chart.undo());
    assert_eq!(chart.panes.len(), 64);
    assert_eq!(chart.indicators.len(), 1);
    // It shares the bottom pane on the overlay scale, leaving that pane's own scales alone.
    let restored = chart.series_entry(chart.indicators[0].outputs[0]).unwrap();
    assert_eq!(restored.pane_index, 63);
    assert_eq!(restored.price_scale_target, PriceScaleTarget::Overlay);
}

fn fill_with_empty_panes(chart: &mut ChartEngine) {
    while chart.panes.len() < PERSISTENCE_MAX_PANES {
        chart.add_pane(false).expect("room for another pane");
    }
}

fn pane_ids(chart: &ChartEngine) -> Vec<Option<PaneId>> {
    (0..chart.panes.len())
        .map(|index| chart.pane_stable_id(index))
        .collect()
}

#[test]
fn undo_on_a_full_chart_never_takes_over_an_empty_pane_the_user_made() {
    let mut chart = ChartEngine::new(800.0, 4000.0, 1.0);
    install_bars(&mut chart, 20);
    let rsi = chart.add_indicator_kind(0, IndicatorKind::Rsi { period: 2 }, None)[0];
    assert!(chart.set_indicator_binding_pane(rsi, IndicatorPane::Source));
    assert!(chart.remove_indicator_binding(rsi));
    fill_with_empty_panes(&mut chart);
    let ids = pane_ids(&chart);

    assert!(chart.undo());
    assert_eq!(pane_ids(&chart), ids);
    let binding = chart.indicators[0].outputs[0];
    assert_eq!(
        chart.indicator_binding_pane(binding),
        Some(IndicatorPane::Source)
    );
    assert!(chart.redo());
    assert!(chart.undo());
    assert_eq!(pane_ids(&chart), ids);
    assert_eq!(chart.indicators.len(), 1);
}

#[test]
fn a_separate_study_restored_on_a_full_chart_leaves_no_pane_behind() {
    let mut chart = ChartEngine::new(800.0, 4000.0, 1.0);
    install_bars(&mut chart, 20);
    let rsi = chart.add_indicator_kind(0, IndicatorKind::Rsi { period: 2 }, None)[0];
    assert!(chart.remove_indicator_binding(rsi));
    fill_with_empty_panes(&mut chart);

    assert!(chart.undo());
    let binding = chart.indicators[0].outputs[0];
    // No pane of its own fits, so it draws over its source rather than in an empty user pane.
    assert_eq!(chart.series_entry(binding).unwrap().pane_index, 0);
    assert!(chart.remove_indicator_binding(binding));
    assert_eq!(chart.panes.len(), PERSISTENCE_MAX_PANES);
}

#[test]
fn volume_restored_over_its_source_on_a_full_chart_keeps_the_overlay_margins() {
    let mut chart = ChartEngine::new(800.0, 4000.0, 1.0);
    install_bars(&mut chart, 20);
    let volume = chart.add_series(SeriesKind::Histogram);
    let study = chart.add_volume(0, volume, 2)[0];
    assert!(chart.set_indicator_binding_pane(study, IndicatorPane::Source));
    let margins = chart.price_scale_margins_for(0, PriceScaleTarget::Overlay);
    assert!(chart.remove_indicator_binding(study));
    chart.set_price_scale_margins_for(0, PriceScaleTarget::Overlay, 0.1, 0.1);
    fill_with_empty_panes(&mut chart);

    assert!(chart.undo());
    assert_eq!(chart.panes.len(), PERSISTENCE_MAX_PANES);
    let binding = chart.indicators[0].outputs[0];
    assert_eq!(
        chart.indicator_binding_pane(binding),
        Some(IndicatorPane::Source)
    );
    assert_eq!(
        chart.price_scale_margins_for(0, PriceScaleTarget::Overlay),
        margins
    );
}

#[test]
fn a_failed_study_import_never_leaves_the_restore_pane_cursor_set() {
    let mut source = ChartEngine::new(800.0, 4000.0, 1.0);
    install_bars(&mut source, 20);
    source.add_indicator_kind(0, IndicatorKind::Rsi { period: 2 }, None);
    let mut document: serde_json::Value =
        serde_json::from_str(&source.export_state_json().unwrap()).unwrap();
    document["general_transition_duration_ms"] = serde_json::json!(99_999.0);

    let mut chart = ChartEngine::new(800.0, 4000.0, 1.0);
    install_bars(&mut chart, 20);
    fill_panes(&mut chart);
    // Every error inside the study loop is validated first, so stand in for one that ran.
    chart.study_restore_pane_cursor = Some(1);
    assert!(chart.import_state_json(&document.to_string()).is_err());
    assert_eq!(chart.study_restore_pane_cursor, None);
    let before = pane_topology(&chart);
    assert!(
        chart
            .add_indicator_kind(0, IndicatorKind::Rsi { period: 2 }, None)
            .is_empty()
    );
    assert_eq!(pane_topology(&chart), before);
}

#[test]
fn the_watermark_paints_beneath_the_series_and_not_in_the_top_layer() {
    let mut chart = ChartEngine::new(640.0, 360.0, 1.0);
    chart
        .options
        .apply_str(r##"{"watermark":{"visible":true,"text":"KEEP","color":"#abcdef"}}"##)
        .unwrap();
    let is_mark = |prim: &charts_render::draw_list::Prim| matches!(prim, charts_render::draw_list::Prim::Text { text, .. } if text == "KEEP");
    let frame = chart.build_frame();
    assert_eq!(
        frame.panes[0].under.iter().filter(|p| is_mark(p)).count(),
        1
    );
    assert!(!frame.panes[0].main.iter().any(is_mark));
    let axis = chart.build_axis_frame(100.0, |_, _| 48.0, |_, _| 48.0);
    let mut top = Vec::new();
    chart.build_axis_primitives_into(&axis, &mut top);
    assert!(!top.iter().any(is_mark));
}
