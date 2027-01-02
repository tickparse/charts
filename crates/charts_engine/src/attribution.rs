// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Devraj Mahar (Tickparse). Additional terms apply; see NOTICE.

//! The Tickparse attribution logo required by NOTICE section 7(b): a round button in the
//! bottom-left corner of the bottom pane that reveals its label on hover and links to
//! tickparse.com. It is drawn by default while the chart has a financial pane, so every Rust host
//! carries it without wiring. Only the live axis frame holds it; image exports do not.

use std::sync::{Arc, LazyLock};

use charts_core::style::*;
use charts_render::color::Color;
use charts_render::draw_list::{IRect, ImageSampling, Prim, RasterImage, TextAlign};

use crate::{ChartEngine, ChartTheme};

const URL: &str = "https://tickparse.com/";
const LABEL: &str = "Charts by Tickparse";
const FONT_FAMILY: &str = "system-ui";
const FONT_SIZE: f64 = 12.0;
const FONT_WEIGHT: u16 = 500;
const INSET: f64 = 8.0;
/// Button height, and its width while the label is hidden.
const SIZE: f64 = 28.0;
const ICON: f64 = 18.0;
const LABEL_PADDING: f64 = 6.0;
/// The web button's transition: the width eases over 220 ms and the label fades over 180 ms.
const REVEAL_MS: f64 = 220.0;
const FADE_MS: f64 = 180.0;

/// The brand artwork as straight-alpha RGBA, 40 px square, one file per surface theme.
const ICON_PIXELS: u32 = 40;
static LIGHT_ICON: LazyLock<Arc<[u8]>> =
    LazyLock::new(|| Arc::from(&include_bytes!("attribution/logo_light.rgba")[..]));
static DARK_ICON: LazyLock<Arc<[u8]>> =
    LazyLock::new(|| Arc::from(&include_bytes!("attribution/logo_dark.rgba")[..]));

#[derive(Debug, Default)]
pub(crate) struct AttributionState {
    licensed: bool,
    drawn_by_host: bool,
    hovered: bool,
    open_requested: bool,
    /// Present while the button is opening or closing.
    motion: Option<Motion>,
}

/// One eased transition from the values on screen when the hover changed.
#[derive(Clone, Copy, Debug)]
struct Motion {
    from_reveal: f64,
    from_opacity: f64,
    /// Taken from the first tick, because leave events carry no timestamp.
    start: Option<f64>,
    elapsed: f64,
}

/// The CSS `cubic-bezier(x1, y1, x2, y2)` timing function at time fraction `t`.
fn ease(t: f64, x1: f64, y1: f64, x2: f64, y2: f64) -> f64 {
    // Bisection is only approximate; a transition must start and end exactly.
    if t <= 0.0 || t >= 1.0 {
        return t.clamp(0.0, 1.0);
    }
    let curve = |p: f64, a: f64, b: f64| {
        let q = 1.0 - p;
        3.0 * q * q * p * a + 3.0 * q * p * p * b + p * p * p
    };
    // The x curve rises monotonically, so bisection finds the parameter for `t`.
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..24 {
        let middle = (low + high) / 2.0;
        if curve(middle, x1, x2) < t {
            low = middle;
        } else {
            high = middle;
        }
    }
    curve((low + high) / 2.0, y1, y2)
}

/// The logo button of one axis frame, in chart-space CSS px.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AxisAttribution {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub hovered: bool,
    /// Label opacity: 0 closed, 1 open.
    pub label_opacity: f64,
}

impl ChartEngine {
    /// Supply the commercial license key. A non-blank key hides the attribution logo; NOTICE
    /// allows this only for holders of a Tickparse Charts Commercial License.
    pub fn set_license_key(&mut self, key: Option<&str>) {
        self.attribution.licensed = key.is_some_and(|key| !key.trim().is_empty());
        self.attribution.hovered = false;
        self.attribution.motion = None;
        self.invalidate_frame_axis();
    }

    /// Declare that the host draws the required logo itself (the browser package uses a DOM
    /// link), so the engine must not draw a second one.
    pub fn set_attribution_drawn_by_host(&mut self) {
        self.attribution.drawn_by_host = true;
        self.attribution.hovered = false;
        self.attribution.motion = None;
        self.invalidate_frame_axis();
    }

    /// The URL to open after a click on the logo, once. The GPUI adapter drains this itself.
    pub fn take_attribution_open_request(&mut self) -> Option<&'static str> {
        std::mem::take(&mut self.attribution.open_requested).then_some(URL)
    }

    pub(crate) fn attribution_mark(&self) -> Option<AxisAttribution> {
        let state = &self.attribution;
        if state.licensed || state.drawn_by_host || !self.has_financial_time_pane() {
            return None;
        }
        let (left, bottom) = self.content_corner_insets();
        let (reveal, label_opacity) = self.attribution_progress();
        let width = if reveal > 0.0 {
            let label = 2.0 * LABEL_PADDING
                + self.measure_text_run(LABEL, FONT_SIZE, FONT_FAMILY, FONT_WEIGHT, false);
            SIZE + label * reveal
        } else {
            SIZE
        };
        Some(AxisAttribution {
            x: left + INSET,
            y: self.css_height - bottom - INSET - SIZE,
            width,
            height: SIZE,
            hovered: state.hovered,
            label_opacity,
        })
    }

    /// How far the button is open and how opaque its label is, each from 0 to 1.
    fn attribution_progress(&self) -> (f64, f64) {
        let state = &self.attribution;
        let target = f64::from(u8::from(state.hovered));
        let Some(motion) = state.motion else {
            return (target, target);
        };
        let at = |from: f64, duration: f64, x1, y1, x2, y2| {
            let t = (motion.elapsed / duration).clamp(0.0, 1.0);
            from + (target - from) * ease(t, x1, y1, x2, y2)
        };
        (
            at(motion.from_reveal, REVEAL_MS, 0.2, 0.0, 0.0, 1.0),
            at(motion.from_opacity, FADE_MS, 0.25, 0.1, 0.25, 1.0),
        )
    }

    pub(crate) fn attribution_animating(&self) -> bool {
        self.attribution.motion.is_some()
    }

    pub(crate) fn tick_attribution(&mut self, now_ms: f64) -> bool {
        let Some(motion) = self.attribution.motion.as_mut() else {
            return false;
        };
        if !now_ms.is_finite() {
            return false;
        }
        let start = *motion.start.get_or_insert(now_ms);
        motion.elapsed = (now_ms - start).max(0.0);
        if motion.elapsed >= REVEAL_MS {
            self.attribution.motion = None;
        }
        self.invalidate_frame_axis();
        true
    }

    /// Whether the pane-space point `(x, y)` is on the logo button.
    pub(crate) fn attribution_hit(&self, x: f64, y: f64) -> bool {
        self.attribution_mark().is_some_and(|mark| {
            let x = x + self.pane_left;
            (mark.x..=mark.x + mark.width).contains(&x)
                && (mark.y..=mark.y + mark.height).contains(&y)
        })
    }

    pub(crate) fn attribution_hovered(&self) -> bool {
        self.attribution.hovered
    }

    pub(crate) fn set_attribution_hovered(&mut self, hovered: bool) {
        if self.attribution.hovered != hovered {
            let (from_reveal, from_opacity) = self.attribution_progress();
            self.attribution.hovered = hovered;
            self.attribution.motion =
                (!self.interaction_options().reduced_motion).then_some(Motion {
                    from_reveal,
                    from_opacity,
                    start: None,
                    elapsed: 0.0,
                });
            self.invalidate_frame_axis();
        }
    }

    pub(crate) fn request_attribution_open(&mut self) {
        self.attribution.open_requested = true;
    }

    pub(crate) fn build_attribution_primitives(
        &self,
        mark: AxisAttribution,
        output: &mut Vec<Prim>,
    ) {
        let dpr = self.dpr;
        let theme = self.surface_theme();
        let pick = |light, dark| match theme {
            ChartTheme::Light => light,
            ChartTheme::Dark => dark,
        };
        let color = |css: &str| Color::parse_css(css).unwrap_or(Color::rgb(0x80, 0x80, 0x80));
        let (fill, border) = if mark.hovered {
            (
                pick(LIGHT_HOVER_BG_SECONDARY_CSS, DARK_HOVER_BG_SECONDARY_CSS),
                pick(
                    LIGHT_BORDER_SECONDARY_HOVER_CSS,
                    DARK_BORDER_SECONDARY_HOVER_CSS,
                ),
            )
        } else {
            (
                pick(LIGHT_SURFACE_SECONDARY_CSS, DARK_SURFACE_SECONDARY_CSS),
                pick(LIGHT_BORDER_SECONDARY_CSS, DARK_BORDER_SECONDARY_CSS),
            )
        };
        let device = |css: f64| (css * dpr).round() as f32;
        output.push(Prim::RoundRect {
            x: device(mark.x),
            y: device(mark.y),
            w: device(mark.width),
            h: device(mark.height),
            radii: [device(mark.height / 2.0); 4],
            fill: color(fill),
            border_width: f32::from(border_width_device_px(dpr) as u8),
            border_color: color(border),
        });
        let image = RasterImage {
            // High-bit keys are reserved for built-in assets; bit 32 keeps these apart from the
            // crosshair icon's size keys.
            key: (1 << 63) | (1 << 32) | u64::from(theme == ChartTheme::Dark),
            width: ICON_PIXELS,
            height: ICON_PIXELS,
            pixels: match theme {
                ChartTheme::Light => Arc::clone(&LIGHT_ICON),
                ChartTheme::Dark => Arc::clone(&DARK_ICON),
            },
        };
        let inset = (SIZE - ICON) / 2.0;
        output.push(Prim::Image {
            source: image.full_source(),
            image,
            rect: [
                device(mark.x + inset),
                device(mark.y + inset),
                device(ICON),
                device(ICON),
            ],
            opacity: 1.0,
            sampling: ImageSampling::Linear,
        });
        if mark.label_opacity > 0.0 {
            let center = mark.y
                + mark.height / 2.0
                + self.text_cap_center(FONT_SIZE, FONT_FAMILY, FONT_WEIGHT, false);
            let text = color(pick(LIGHT_TEXT_PRIMARY_CSS, DARK_TEXT_PRIMARY_CSS));
            let alpha = (f64::from(text.a()) * mark.label_opacity).round() as u8;
            output.push(Prim::PushClip {
                rect: IRect {
                    x: device(mark.x) as i32,
                    y: device(mark.y) as i32,
                    w: device(mark.width) as i32,
                    h: device(mark.height) as i32,
                },
            });
            output.push(Prim::Text {
                x: device(mark.x + inset + ICON + LABEL_PADDING),
                y: (center * dpr) as f32,
                text: LABEL.to_string(),
                color: Color::rgba(text.r(), text.g(), text.b(), alpha),
                size: (FONT_SIZE * dpr) as f32,
                family: FONT_FAMILY.to_string(),
                align: TextAlign::Left,
                weight: FONT_WEIGHT,
                italic: false,
            });
            output.push(Prim::PopClip);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ChartCursor, ExportFrameRequest, InputDevice, InputModifiers, PointerInput};

    fn chart() -> ChartEngine {
        let mut chart = ChartEngine::new(640.0, 360.0, 1.0);
        chart.recompute_layout_with_measure(true, |_, _| 48.0, |_, _| 48.0);
        chart
    }

    fn axis_prims(chart: &mut ChartEngine) -> (Option<AxisAttribution>, Vec<Prim>) {
        let axis = chart.build_axis_frame(100.0, |_, _| 48.0, |_, _| 48.0);
        let mut prims = Vec::new();
        chart.build_axis_primitives_into(&axis, &mut prims);
        (axis.attribution, prims)
    }

    fn is_logo(prim: &Prim) -> bool {
        matches!(prim, Prim::Image { image, .. } if image.width == ICON_PIXELS)
    }

    fn pointer(chart: &ChartEngine, device: InputDevice, x: f64, y: f64) -> PointerInput {
        PointerInput {
            id: 1,
            device,
            x: x - chart.pane_left,
            y,
            modifiers: InputModifiers::default(),
            timestamp_ms: 1_000.0,
        }
    }

    fn center(chart: &ChartEngine) -> (f64, f64) {
        let mark = chart.attribution_mark().expect("the logo is drawn");
        (mark.x + SIZE / 2.0, mark.y + SIZE / 2.0)
    }

    #[test]
    fn a_financial_chart_draws_the_logo_above_the_time_axis_by_default() {
        let mut chart = chart();
        let (mark, prims) = axis_prims(&mut chart);
        let mark = mark.expect("on by default");
        let (left, bottom) = chart.content_corner_insets();
        assert_eq!(mark.x, left + INSET);
        assert_eq!(mark.y + mark.height, 360.0 - bottom - INSET);
        assert_eq!((mark.width, mark.hovered), (SIZE, false));
        assert_eq!(prims.iter().filter(|prim| is_logo(prim)).count(), 1);
    }

    #[test]
    fn the_icon_artwork_is_clipped_to_a_circle_like_the_web_button() {
        let side = ICON_PIXELS as usize;
        for pixels in [&LIGHT_ICON, &DARK_ICON] {
            assert_eq!(pixels.len(), side * side * 4);
            let alpha = |x: usize, y: usize| pixels[(y * side + x) * 4 + 3];
            // Inside a rounded square's corner, but outside the circle.
            for (x, y) in [(4, 4), (35, 4), (4, 35), (35, 35)] {
                assert_eq!(alpha(x, y), 0, "({x}, {y})");
            }
            assert!(alpha(side / 2, 1) > 0, "the circle reaches the edge");
        }
    }

    #[test]
    fn only_a_license_key_or_a_host_drawn_logo_removes_it() {
        let mut licensed = chart();
        for key in [None, Some(""), Some("  ")] {
            licensed.set_license_key(key);
            assert!(licensed.attribution_mark().is_some(), "{key:?}");
        }
        licensed.set_license_key(Some("key"));
        let (mark, prims) = axis_prims(&mut licensed);
        assert!(mark.is_none() && !prims.iter().any(is_logo));

        let mut hosted = chart();
        hosted.set_attribution_drawn_by_host();
        assert!(hosted.attribution_mark().is_none());
    }

    #[test]
    fn a_general_only_chart_has_no_logo() {
        let domain = crate::HorizontalDomain::Layout;
        let chart = ChartEngine::new_with_initial_domain(640.0, 360.0, 1.0, domain).unwrap();
        assert!(chart.attribution_mark().is_none());
    }

    #[test]
    fn hovering_reveals_the_label_and_a_click_asks_to_open_the_link_once() {
        let mut chart = chart();
        let (x, y) = center(&chart);
        axis_prims(&mut chart);
        let mouse = pointer(&chart, InputDevice::Mouse, x, y);
        chart.input_pointer_move(mouse, false);
        assert_eq!(chart.input_cursor(), ChartCursor::Pointer);
        assert!(chart.frame_pending(), "the label needs a repaint");
        assert!(chart.crosshair.is_none());
        chart.input_tick(1_000.0);
        chart.input_tick(1_220.0);
        let (mark, prims) = axis_prims(&mut chart);
        assert!(mark.expect("hovered").width > SIZE);
        assert!(
            prims
                .iter()
                .any(|prim| matches!(prim, Prim::Text { text, .. } if text == LABEL))
        );

        // The revealed label is part of the button.
        let open = chart.attribution_mark().expect("hovered");
        let mouse = pointer(&chart, InputDevice::Mouse, open.x + open.width - 2.0, y);
        chart.input_pointer_down(mouse, 1);
        chart.input_pointer_up(mouse);
        assert_eq!(chart.take_attribution_open_request(), Some(URL));
        assert_eq!(chart.take_attribution_open_request(), None);

        chart.input_pointer_leave();
        assert!(!chart.attribution_hovered());
    }

    #[test]
    fn a_drag_from_the_logo_neither_opens_the_link_nor_pans() {
        let mut chart = chart();
        let (x, y) = center(&chart);
        let before = chart.scroll_position();
        chart.input_pointer_down(pointer(&chart, InputDevice::Mouse, x, y), 1);
        let away = pointer(&chart, InputDevice::Mouse, x + 200.0, y);
        chart.input_pointer_move(away, true);
        chart.input_pointer_up(away);
        assert_eq!(chart.take_attribution_open_request(), None);
        assert_eq!(chart.scroll_position(), before);
    }

    #[test]
    fn a_tap_opens_the_link_without_leaving_the_label_open() {
        let mut chart = chart();
        let (x, y) = center(&chart);
        let finger = pointer(&chart, InputDevice::Touch, x, y);
        chart.input_pointer_down(finger, 1);
        chart.input_pointer_up(finger);
        assert_eq!(chart.take_attribution_open_request(), Some(URL));
        assert!(!chart.attribution_hovered());
    }

    #[test]
    fn image_exports_omit_the_logo() {
        let mut chart = chart();
        let export = chart.capture_export_frame(
            ExportFrameRequest {
                width: 640.0,
                height: 360.0,
                dpr: 2.0,
                include_crosshair: true,
            },
            |_, _| 48.0,
            |_, _| 48.0,
        );
        assert!(!export.axis_primitives.iter().any(is_logo));
        assert!(axis_prims(&mut chart).1.iter().any(is_logo));
    }

    #[test]
    fn the_label_opens_and_closes_over_the_web_timing() {
        let mut chart = chart();
        let closed = chart.attribution_mark().expect("logo").width;
        chart.set_attribution_hovered(true);
        assert!(chart.input_animating());
        assert_eq!(chart.attribution_mark().expect("logo").width, closed);
        chart.input_tick(1_000.0);
        chart.input_tick(1_060.0);
        let opening = chart.attribution_mark().expect("logo");
        assert!(opening.width > closed);
        assert!(opening.label_opacity > 0.0 && opening.label_opacity < 1.0);
        chart.input_tick(1_220.0);
        let open = chart.attribution_mark().expect("logo");
        assert!(!chart.input_animating() && opening.width < open.width);
        assert_eq!(open.label_opacity, 1.0);

        // Leaving part way eases back from what is on screen.
        chart.set_attribution_hovered(false);
        assert_eq!(chart.attribution_mark().expect("logo").width, open.width);
        chart.input_tick(2_000.0);
        chart.input_tick(2_220.0);
        assert_eq!(chart.attribution_mark().expect("logo").width, closed);
        assert!(!chart.input_animating());
    }

    #[test]
    fn reduced_motion_switches_the_label_at_once() {
        let mut chart = chart();
        let mut options = chart.interaction_options();
        options.reduced_motion = true;
        chart.set_interaction_options(options);
        chart.set_attribution_hovered(true);
        assert!(!chart.input_animating());
        assert_eq!(chart.attribution_mark().expect("logo").label_opacity, 1.0);
    }
}
