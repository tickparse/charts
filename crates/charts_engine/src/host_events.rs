//! Host event markers: placement, collision clusters, the optional time-axis lane and hit testing.
//!
//! Painting, pointer hit testing and the accessibility targets all read the same clusters, so an
//! event is always found where it is drawn.

use charts_render::color::Color;

use crate::axis_metrics::{AXIS_FONT_SCALE, AxisMetrics};
use crate::{
    AxisFrame, AxisLabel, AxisLabelCorners, AxisTextAlign, AxisTextMidpoint, ChartEngine,
    ChartInputEvent, HostEventHit,
};

/// Events closer than this many CSS px share one line when the lane is off.
const LINE_CLUSTER_PX: f64 = 8.0;
/// Width of one lane badge; events whose badges would overlap share a badge.
pub(crate) const BADGE_WIDTH: f64 = 18.0;

/// Events that share one painted marker.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct HostEventCluster {
    /// The most important event, the earliest of them when several tie.
    pub id: String,
    /// Every event in the marker, in time order.
    pub ids: Vec<String>,
    /// Every label in the marker, in time order.
    pub labels: Vec<String>,
    /// Label of the event named by `id`.
    pub label: String,
    pub importance: u8,
    /// Pane-relative CSS px of the earliest event.
    pub x: f64,
}

impl ChartEngine {
    /// Show host event markers as badges in a lane under the time-axis labels instead of as lines
    /// across the panes. Off by default.
    pub fn set_host_event_lane(&mut self, enabled: bool) {
        if self.host_event_lane != enabled {
            self.host_event_lane = enabled;
            self.set_hovered_host_event(None, 0.0, 0.0);
            self.invalidate_frame_all();
        }
    }

    #[must_use]
    pub fn host_event_lane(&self) -> bool {
        self.host_event_lane
    }

    /// Height of the lane, zero while it is off or the time axis is hidden.
    pub(crate) fn host_event_lane_height(&self) -> f64 {
        if self.host_event_lane && self.time_axis_shown() {
            crate::axis_metrics::even_css_px(self.axis_metrics().axis + 6.0)
        } else {
            0.0
        }
    }

    /// The bar an event belongs to. Times outside the data keep their distance from it, so a
    /// future event never sits on the last bar.
    fn host_event_logical(&self, time: i64) -> Option<i64> {
        if self.sequence_points().is_none()
            && let Some(logical) = self.drawing_logical_at_time(time as f64)
        {
            return Some(logical.floor() as i64);
        }
        self.axis_index_for_time(time).map(|index| index as i64)
    }

    /// Markers inside the pane, left to right. The host's list order has no effect.
    #[must_use]
    pub fn host_event_clusters(&self) -> Vec<HostEventCluster> {
        if self.data.merged_times().is_empty() {
            return Vec::new();
        }
        let mut placed: Vec<_> = self
            .trading_state
            .host_overlay
            .events
            .iter()
            .filter(|event| self.replay_time_is_visible(event.time))
            .filter_map(|event| {
                let logical = self.host_event_logical(event.time)?;
                let x = self.time_scale.index_to_coordinate(logical);
                (0.0..=self.pane_w).contains(&x).then_some((x, event))
            })
            .collect();
        placed.sort_by(|a, b| {
            a.0.total_cmp(&b.0)
                .then_with(|| a.1.time.cmp(&b.1.time))
                .then_with(|| a.1.id.cmp(&b.1.id))
        });
        let spread = if self.host_event_lane {
            BADGE_WIDTH
        } else {
            LINE_CLUSTER_PX
        };
        let mut clusters: Vec<HostEventCluster> = Vec::new();
        for (x, event) in placed {
            match clusters.last_mut() {
                Some(cluster) if x - cluster.x < spread => {
                    if event.importance > cluster.importance {
                        cluster.id.clone_from(&event.id);
                        cluster.label.clone_from(&event.label);
                        cluster.importance = event.importance;
                    }
                    cluster.ids.push(event.id.clone());
                    cluster.labels.push(event.label.clone());
                }
                _ => clusters.push(HostEventCluster {
                    id: event.id.clone(),
                    ids: vec![event.id.clone()],
                    labels: vec![event.label.clone()],
                    label: event.label.clone(),
                    importance: event.importance,
                    x,
                }),
            }
        }
        clusters
    }

    /// The lane badge under a point in chart CSS px (x from the pane's left edge).
    pub(crate) fn host_event_lane_hit(&self, x: f64, y: f64) -> Option<HostEventHit> {
        let height = self.host_event_lane_height();
        let bottom = self.pane_h + self.time_axis_height();
        if height == 0.0 || y < bottom - height || y > bottom {
            return None;
        }
        self.host_event_marker_hit(x, BADGE_WIDTH / 2.0)
    }

    pub(crate) fn host_event_line_hit(&self, x: f64) -> Option<HostEventHit> {
        self.host_event_marker_hit(x, LINE_CLUSTER_PX)
    }

    fn host_event_marker_hit(&self, x: f64, tolerance: f64) -> Option<HostEventHit> {
        self.host_event_clusters()
            .into_iter()
            .map(|cluster| ((cluster.x - x).abs(), cluster))
            .filter(|(distance, _)| *distance <= tolerance)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, cluster)| HostEventHit {
                id: cluster.id,
                ids: cluster.ids,
                window: false,
            })
    }

    pub(crate) fn host_event_color(&self, importance: u8) -> Color {
        if importance >= 2 {
            self.trading_style().risk
        } else {
            self.trading_style().control
        }
    }

    /// One badge per cluster, and the hovered badge's event name beside it. They are axis labels,
    /// so every backend and export paints them.
    pub(crate) fn append_host_event_lane(
        &self,
        out: &mut AxisFrame,
        measure: &impl Fn(&str, bool) -> f64,
        include_transient: bool,
    ) {
        let height = self.host_event_lane_height();
        if height == 0.0 {
            return;
        }
        let top = self.pane_h + self.time_axis_height() - height;
        // The hover tag is transient, so crosshair-free exports leave it out.
        let hovered = self
            .hovered_host_event()
            .filter(|_| include_transient)
            .map(|hit| hit.id.as_str());
        let mut tag = None;
        for cluster in self.host_event_clusters() {
            let color = self.host_event_color(cluster.importance);
            let x = self.pane_left + cluster.x;
            let text = if cluster.ids.len() > 1 {
                cluster.ids.len().to_string()
            } else {
                // A single event shows the first letter of its label.
                cluster.label.chars().take(1).collect()
            };
            let badge = (
                x - BADGE_WIDTH / 2.0 + 1.0,
                top + 1.0,
                BADGE_WIDTH - 2.0,
                height - 2.0,
                color,
            );
            out.labels
                .push(self.host_event_label(text, x, top + height / 2.0, badge));
            if hovered == Some(cluster.id.as_str()) && !cluster.label.is_empty() {
                let text = match cluster.ids.len() {
                    1 => cluster.label,
                    count => format!("{} +{}", cluster.label, count - 1),
                };
                tag = Some((x, text, color));
            }
        }
        // Painted last, over its neighbours.
        if let Some((x, text, color)) = tag {
            let width = AxisMetrics::time_tag_width(measure(&text, false));
            let left = (x - width / 2.0).clamp(
                self.pane_left,
                (self.pane_left + self.pane_w - width).max(self.pane_left),
            );
            let row = top - height;
            out.labels.push(self.host_event_label(
                text,
                left + width / 2.0,
                row + height / 2.0,
                (left, row, width, height, color),
            ));
        }
    }

    fn host_event_label(
        &self,
        text: String,
        x: f64,
        y: f64,
        background: (f64, f64, f64, f64, Color),
    ) -> AxisLabel {
        AxisLabel {
            text,
            x,
            y,
            color: self.axis_label_text_color(background.4),
            align: AxisTextAlign::Center,
            midpoint: AxisTextMidpoint::None,
            font_scale: AXIS_FONT_SCALE,
            bold: false,
            background: Some(background),
            background_corners: AxisLabelCorners::ALL,
            measure_extra: 0.0,
            attach_group: None,
            border: None,
            open_border_side: None,
        }
    }

    /// Activate the lane badge holding `id`, as a click on it does. Keyboard and assistive
    /// technology hosts use this. Returns whether the badge is in view.
    pub fn activate_host_event(&mut self, id: &str) -> bool {
        let height = self.host_event_lane_height();
        if height == 0.0 {
            return false;
        }
        let Some(cluster) = self
            .host_event_clusters()
            .into_iter()
            .find(|cluster| cluster.ids.iter().any(|member| member == id))
        else {
            return false;
        };
        let y = self.pane_h + self.time_axis_height() - height / 2.0;
        self.set_hovered_host_event(self.host_event_lane_hit(cluster.x, y), cluster.x, y);
        self.push_input_event(ChartInputEvent::Click { x: cluster.x, y });
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{HostEventMarker, HostOverlaySnapshot, InputDevice, PointerInput};
    use charts_render::draw_list::Prim;

    const START: i64 = 1_700_000_100;

    fn time(bar: i64) -> i64 {
        START + bar * 60
    }

    fn event(id: &str, time: i64, importance: u8) -> HostEventMarker {
        HostEventMarker {
            id: id.to_string(),
            time,
            importance,
            label: id.to_string(),
            icon: None,
        }
    }

    /// Forty bars on an 800 px wide pane, so neighbouring bars are under one badge apart.
    fn chart(events: Vec<HostEventMarker>) -> ChartEngine {
        let mut chart = ChartEngine::new(800.0, 500.0, 1.0);
        let times: Vec<f64> = (0..40).map(|i| time(i) as f64).collect();
        let values = vec![10.0; 40];
        chart
            .set_series_data(0, &times, &values, &values, &values, &values)
            .unwrap();
        chart.time_scale.set_width(800.0);
        chart.fit_content();
        chart
            .set_host_overlay(HostOverlaySnapshot {
                events,
                windows: Vec::new(),
            })
            .unwrap();
        chart.build_frame();
        chart
    }

    fn ids(chart: &ChartEngine) -> Vec<Vec<String>> {
        chart
            .host_event_clusters()
            .into_iter()
            .map(|cluster| cluster.ids)
            .collect()
    }

    #[test]
    fn list_order_never_drops_an_event_and_close_events_share_a_marker() {
        let events = vec![
            event("late", time(30), 0),
            event("early", time(5), 0),
            event("next", time(5) + 1, 2),
        ];
        let listed = chart(events.clone());
        assert_eq!(ids(&listed), [vec!["early", "next"], vec!["late"]]);
        let reversed = chart(events.into_iter().rev().collect());
        assert_eq!(listed.host_event_clusters(), reversed.host_event_clusters());
        // The most important member names the marker, and a hit reports every member.
        let cluster = &listed.host_event_clusters()[0];
        assert_eq!((cluster.id.as_str(), cluster.importance), ("next", 2));
        let hit = listed.host_event_hit_at(cluster.x, 100.0).unwrap();
        assert_eq!((hit.id.as_str(), hit.ids.len()), ("next", 2));
    }

    #[test]
    fn events_outside_the_data_are_not_drawn_on_the_first_or_last_bar() {
        let mut chart = chart(vec![
            event("before", time(-10), 0),
            event("after", time(49), 0),
        ]);
        chart.set_host_event_lane(true);
        assert!(ids(&chart).is_empty(), "both are outside the visible range");
        chart.set_visible_logical_range(-12.0, 52.0);
        chart.build_frame();
        let clusters = chart.host_event_clusters();
        assert_eq!(ids(&chart), [vec!["before"], vec!["after"]]);
        assert_eq!(clusters[0].x, chart.time_scale.index_to_coordinate(-10));
        assert_eq!(clusters[1].x, chart.time_scale.index_to_coordinate(49));
    }

    #[test]
    fn the_lane_reserves_its_own_row_and_replaces_the_pane_lines() {
        let mut chart = chart(vec![event("a", time(5), 0), event("b", time(30), 0)]);
        let lines = |chart: &mut ChartEngine| {
            chart.build_frame().panes[0]
                .main
                .iter()
                .filter(|prim| matches!(prim, Prim::VLine { .. }))
                .count()
        };
        let badges = |chart: &mut ChartEngine| {
            chart
                .build_axis_frame(80.0, |_, _| 48.0, |_, _| 48.0)
                .labels
                .iter()
                .filter(|label| label.text == "a" || label.text == "b")
                .count()
        };
        let plain_height = chart.time_axis_height();
        let plain_lines = lines(&mut chart);
        assert_eq!(badges(&mut chart), 0);

        chart.set_host_event_lane(true);
        assert_eq!(chart.time_axis_height(), plain_height + 18.0);
        assert_eq!(lines(&mut chart), plain_lines - 2);
        assert_eq!(badges(&mut chart), 2);

        // Replay hides what has not happened yet.
        chart
            .set_replay_clock_micros(Some(time(10) * 1_000_000))
            .unwrap();
        assert_eq!(ids(&chart), [vec!["a"]]);

        chart.set_replay_clock_micros(None).unwrap();
        chart.set_time_axis_visible(false);
        assert_eq!(chart.host_event_lane_height(), 0.0);
        assert!(!chart.activate_host_event("a"));
    }

    #[test]
    fn a_badge_takes_hover_click_and_activation_without_scaling_the_time_axis() {
        let mut chart = chart(vec![event("a", time(5), 0), event("b", time(30), 0)]);
        chart.set_host_event_lane(true);
        chart.build_frame();
        let x = chart.host_event_clusters()[1].x;
        let y = chart.pane_h + chart.time_axis_height() - 9.0;
        let at = |x, timestamp_ms| PointerInput {
            id: 1,
            device: InputDevice::Mouse,
            x,
            y,
            timestamp_ms,
            ..PointerInput::default()
        };

        chart.input_pointer_move(at(x, 0.0), false);
        assert_eq!(chart.hovered_host_event().unwrap().id, "b");
        assert_eq!(chart.input_cursor(), crate::ChartCursor::Pointer);

        chart.take_input_events();
        let range = chart.visible_logical_range();
        chart.input_pointer_down(at(x, 1.0), 1);
        chart.input_pointer_up(at(x, 2.0));
        assert_eq!(chart.take_input_events(), [ChartInputEvent::Click { x, y }]);
        chart.input_pointer_down(at(x, 3.0), 2);
        chart.input_pointer_up(at(x, 4.0));
        assert_eq!(chart.visible_logical_range(), range);

        chart.input_pointer_move(at(x + 100.0, 5.0), false);
        assert!(chart.hovered_host_event().is_none());

        chart.take_input_events();
        assert!(chart.activate_host_event("a"));
        assert_eq!(chart.hovered_host_event().unwrap().id, "a");
        assert_eq!(chart.take_input_events().len(), 1);
        assert!(!chart.activate_host_event("missing"));
    }

    #[test]
    fn a_finger_tap_on_a_badge_clicks_it_and_keeps_its_tag_until_the_next_touch() {
        let mut chart = chart(vec![event("a", time(5), 0)]);
        chart.set_host_event_lane(true);
        chart.build_frame();
        let x = chart.host_event_clusters()[0].x;
        let y = chart.pane_h + chart.time_axis_height() - 9.0;
        let touch = |y, timestamp_ms| PointerInput {
            id: 1,
            device: InputDevice::Touch,
            x,
            y,
            timestamp_ms,
            ..PointerInput::default()
        };

        chart.take_input_events();
        chart.input_pointer_down(touch(y, 1_000.0), 1);
        chart.input_pointer_up(touch(y, 1_050.0));
        assert_eq!(chart.take_input_events(), [ChartInputEvent::Click { x, y }]);
        assert_eq!(chart.hovered_host_event().unwrap().id, "a");

        chart.input_pointer_down(touch(100.0, 2_000.0), 1);
        chart.input_pointer_up(touch(100.0, 2_050.0));
        assert!(chart.hovered_host_event().is_none());
    }
}
