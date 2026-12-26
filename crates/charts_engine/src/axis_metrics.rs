//! Shared engine-owned axis metrics: one definition for strip sizes, label boxes, and text
//! sizes across layout, label construction, host text measurement, and hit geometry.
//!
//! Renderers stay executors — they consume the prepared [`AxisLabel`](crate::AxisLabel)
//! geometry (including [`AxisLabel::font_scale`](crate::AxisLabel)) without recomputing it.
//! Hosts measure text at the resolved sizes below (never at `layout.fontSize` with the painted
//! result shrunk), passing weight through so bold labels measure bold.
//!
//! Resolved sizes: axis-attached text runs at `layout.fontSize` (12 CSS px at the
//! 12 px default) with the configured family and proportional scaling for larger user fonts;
//! countdown text runs at the same size. Opacity is never
//! reduced to imitate a thinner font.

/// Axis-attached text scale relative to `layout.fontSize`.
pub(crate) const AXIS_FONT_SCALE: f64 = 1.0;
/// Countdown text scale relative to `layout.fontSize`: the timer reads as large as the price.
pub(crate) const COUNTDOWN_FONT_SCALE: f64 = 1.0;

/// Fallback `layout.fontSize` when the configured value is non-finite or non-positive.
const DEFAULT_LAYOUT_FONT_SIZE: f64 = 12.0;

/// Resolved axis metrics for one `layout.fontSize`. All axis geometry derives from these —
/// price-strip chrome, tag boxes, cluster rows, the time strip, tick stubs, and the text sizes
/// hosts must measure at.
#[derive(Clone, Copy, Debug)]
pub(crate) struct AxisMetrics {
    /// Resolved axis text size: layout size (12 CSS px by default).
    pub axis: f64,
    /// Resolved countdown text size: layout size (12 CSS px by default).
    pub countdown: f64,
}

impl AxisMetrics {
    /// Resolve metrics from the configured `layout.fontSize`, falling back to the default
    /// for non-finite or non-positive input.
    pub fn new(layout_font_size: f64) -> Self {
        let layout = if layout_font_size.is_finite() && layout_font_size > 0.0 {
            layout_font_size
        } else {
            DEFAULT_LAYOUT_FONT_SIZE
        };
        Self {
            axis: layout * AXIS_FONT_SCALE,
            countdown: layout * COUNTDOWN_FONT_SCALE,
        }
    }

    /// Price-strip layout reservation at the pane edge. The visible rule itself uses the
    /// canonical design-system border width when the axis frame is lowered to device pixels.
    pub const PRICE_BORDER: f64 = 1.0;
    /// Tick allowance plus inner padding between the border and tag text.
    pub const PRICE_TEXT_GAP: f64 = 3.0 + 4.0;
    /// Outer padding between tag text and the strip edge.
    pub const PRICE_PAD_OUTER: f64 = 8.0;
    /// Price-strip chrome around the widest required text: border + gap + outer padding.
    pub const PRICE_CHROME: f64 = Self::PRICE_BORDER + Self::PRICE_TEXT_GAP + Self::PRICE_PAD_OUTER;

    /// Text inset from the strip border for tick labels and tag text: border + gap.
    pub const PRICE_TEXT_INSET: f64 = Self::PRICE_BORDER + Self::PRICE_TEXT_GAP;

    /// Price tag height: axis text plus 2.5 px default padding above and below (17 CSS px by default).
    pub fn price_tag_height(&self) -> f64 {
        self.axis * 17.0 / 12.0
    }

    /// Crosshair price-tag height: the ordinary price tag plus 2 px of additional padding on
    /// both sides (21 CSS px by default), matching its distinct reference treatment without
    /// changing any other price-attached chip.
    pub fn crosshair_price_tag_height(&self) -> f64 {
        self.axis * 21.0 / 12.0
    }

    /// Keep the tag and alert button together without changing the price under the pointer.
    pub fn crosshair_price_tag_center(&self, y: f64, top: f64, height: f64) -> f64 {
        let inset = self.crosshair_price_tag_height().min(height) / 2.0;
        top + (y - top).clamp(inset, height - inset)
    }

    /// Countdown row height: countdown text plus 1 px padding above and below (14 CSS px by
    /// default).
    pub fn countdown_row_height(&self) -> f64 {
        self.countdown + 2.0
    }

    /// How far the countdown text sits above its row's center, toward the price above it
    /// (1.5 CSS px by default).
    pub fn countdown_lift(&self) -> f64 {
        self.axis / 8.0
    }

    /// Time-strip height: axis text plus 8 px above and below, snapped to an even CSS-pixel
    /// height (28 CSS px by default).
    pub fn time_strip_height(&self) -> f64 {
        even_css_px(self.axis + 16.0)
    }

    /// Vertical center of time-strip text relative to the pane bottom edge: the middle of the
    /// strip.
    pub fn time_text_dy(&self) -> f64 {
        self.time_strip_height() / 2.0
    }

    /// Gap between a time tag and the pane above it, and below it at the natural strip height.
    pub const TIME_TAG_INSET: f64 = 3.0;

    /// Time-tag horizontal padding per side.
    pub const TIME_TAG_PAD_X: f64 = 8.0;

    /// Time-tag height inside the strip (22 CSS px by default).
    pub fn time_tag_height(&self) -> f64 {
        self.time_strip_height() - Self::TIME_TAG_INSET * 2.0
    }

    /// Shared corner radius for axis-attached price, time, drawing, alert, and live-value chips.
    pub fn tag_radius_px(dpr: f64) -> f32 {
        // Snap the 1 CSS px corner to the same grid as the box edges and border.
        dpr.round().max(1.0) as f32
    }

    /// Tick stub length painted at the strip edge.
    pub const TICK_LENGTH: f64 = 3.0;

    /// Text-width floor when a strip has no measurable labels.
    pub const DEFAULT_TEXT_WIDTH: f64 = 34.0;

    /// Full price-strip width from the widest required text: chrome plus text, ceiled, floored
    /// at the scale's `minimum_width`, snapped to an even CSS-pixel width.
    pub fn price_strip_width(text_width: f64, minimum_width: f64) -> f64 {
        let width = (Self::PRICE_CHROME + text_width).ceil().max(minimum_width);
        width + (width as i64 % 2) as f64
    }

    /// Price-tag box width for a measured label advance.
    pub fn price_tag_width(text_width: f64) -> f64 {
        Self::PRICE_CHROME + text_width
    }

    /// Time-tag box width for a measured label advance.
    pub fn time_tag_width(text_width: f64) -> f64 {
        text_width + Self::TIME_TAG_PAD_X * 2.0
    }
}

/// Snap up to an even CSS-pixel value.
pub(crate) fn even_css_px(value: f64) -> f64 {
    let ceiled = value.ceil();
    ceiled + (ceiled as i64 % 2) as f64
}

impl crate::ChartEngine {
    /// Resolved metrics for the current `layout.fontSize`.
    pub(crate) fn axis_metrics(&self) -> AxisMetrics {
        AxisMetrics::new(self.options.get().layout.font_size)
    }

    /// Resolved axis-attached text size in CSS px (12 at the 12 px default). Hosts measure
    /// axis labels (ticks, tags, clusters, crosshair, price-line, drawing, trading/alert tags)
    /// at this size with matching weight.
    pub fn axis_font_size(&self) -> f64 {
        self.axis_metrics().axis
    }

    /// Reference cap for a time-axis label, measured at the font size actually painted.
    pub fn axis_label_width_cap(&self) -> f64 {
        let max_chars = if self.time_hours_format == crate::TimeHoursFormat::TwelveHours
            && self.time_visible
            && self.seconds_visible
            && self.tick_mark_max_character_length == 8
        {
            11
        } else {
            self.tick_mark_max_character_length.max(1)
        };
        (self.axis_font_size() + 4.0) * 5.0 / 8.0 * f64::from(max_chars)
    }

    /// Box `[x, y, width, height]` of a time-axis tag centered on `center_x` and kept inside
    /// the pane, plus the vertical center of its text. Digits are measured as zeros so the box
    /// does not change width while the crosshair moves between dates.
    pub fn time_axis_tag(
        &self,
        center_x: f64,
        text: &str,
        measure: impl Fn(&str) -> f64,
    ) -> ([f64; 4], f64) {
        let metrics = self.axis_metrics();
        let steady: String = text
            .chars()
            .map(|c| if c.is_ascii_digit() { '0' } else { c })
            .collect();
        let width = AxisMetrics::time_tag_width(measure(&steady));
        let x = (center_x - width / 2.0).clamp(
            self.pane_left,
            (self.pane_left + self.pane_w - width).max(self.pane_left),
        );
        (
            [
                x,
                self.pane_h + AxisMetrics::TIME_TAG_INSET,
                width,
                metrics.time_tag_height(),
            ],
            self.pane_h + metrics.time_text_dy(),
        )
    }

    /// Resolved countdown text size in CSS px (12 at the default). Hosts measure countdown
    /// strings at this size; countdown advances are never derived by shrinking axis-size
    /// measurements.
    pub fn countdown_font_size(&self) -> f64 {
        self.axis_metrics().countdown
    }

    /// Sync every owned price scale's internal tick sizing from the resolved axis metrics.
    /// Layout font owns tick density; the core option is not host-configurable (no patch key,
    /// not serialized), so this write can never clobber host state. Scale revisions advance on
    /// a real change so coordinate-dependent layers rebuild; every caller already runs under
    /// invalidating input (options/pane/layout changes), making the extra fan-out a no-op.
    pub(crate) fn sync_axis_tick_fonts(&mut self) {
        let size = self.axis_metrics().axis;
        for pane in &mut self.panes {
            for scale in pane.scales_mut() {
                scale.set_tick_font_size(size);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_sizes_match_the_compact_spec() {
        let metrics = AxisMetrics::new(12.0);
        assert_eq!(metrics.axis, 12.0);
        assert_eq!(metrics.countdown, 12.0);
        // Price strip chrome keeps its 1 px border slot + 3 tick + 4 + 8 padding. Visible border
        // thickness is a paint token and does not perturb the chart's established layout geometry.
        assert_eq!(AxisMetrics::PRICE_CHROME, 16.0);
        assert_eq!(AxisMetrics::PRICE_TEXT_INSET, 8.0);
        // Price tags: 12 + 2.5 + 2.5. Crosshair price tags add 2 px per side.
        // Countdown rows: 12 + 1 + 1.
        assert_eq!(metrics.price_tag_height(), 17.0);
        assert_eq!(metrics.crosshair_price_tag_height(), 21.0);
        assert_eq!(metrics.countdown_row_height(), 14.0);
        // Time strip: 12 + 8 + 8, text centered, 22px tags inset 3px.
        assert_eq!(metrics.time_strip_height(), 28.0);
        assert_eq!(metrics.time_text_dy(), 14.0);
        assert_eq!(metrics.time_tag_height(), 22.0);
        // Strip widths: chrome plus text, ceiled, minimum-floored, even-snapped.
        assert_eq!(AxisMetrics::price_strip_width(35.0, 0.0), 52.0);
        assert_eq!(AxisMetrics::price_strip_width(0.0, 64.0), 64.0);
        assert_eq!(AxisMetrics::price_tag_width(35.0), 51.0);
        assert_eq!(AxisMetrics::time_tag_width(40.0), 56.0);
        assert_eq!(AxisMetrics::tag_radius_px(0.75), 1.0);
        assert_eq!(AxisMetrics::tag_radius_px(1.25), 1.0);
        assert_eq!(AxisMetrics::tag_radius_px(1.5), 2.0);
        assert_eq!(AxisMetrics::TICK_LENGTH, 3.0);
    }

    #[test]
    fn larger_fonts_scale_proportionally_and_stay_even() {
        let metrics = AxisMetrics::new(20.0);
        assert_eq!(metrics.axis, 20.0);
        assert_eq!(metrics.countdown, 20.0);
        assert_eq!(metrics.price_tag_height(), 20.0 * 17.0 / 12.0);
        assert_eq!(metrics.crosshair_price_tag_height(), 20.0 * 21.0 / 12.0);
        assert_eq!(metrics.countdown_row_height(), 22.0);
        let height = metrics.time_strip_height();
        assert_eq!(height % 2.0, 0.0, "time strip stays even-snapped");
        assert!(height >= metrics.axis + 10.0);
        assert_eq!(AxisMetrics::price_strip_width(10.0, 0.0) % 2.0, 0.0);
    }

    #[test]
    fn malformed_layout_fonts_fall_back_to_the_default() {
        for bad in [f64::NAN, f64::INFINITY, 0.0, -3.0] {
            let metrics = AxisMetrics::new(bad);
            assert_eq!(metrics.axis, 12.0);
            assert_eq!(metrics.countdown, 12.0);
            assert_eq!(metrics.time_strip_height(), 28.0);
        }
    }
}
