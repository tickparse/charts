import { expect } from "@playwright/test";
import { test, wait_for_chart } from "./page_ready.mjs";

// The runtime side of `chart_options_snapshot` and `series_options_snapshot`: every field the types
// require exists, and package-level settings never reach the engine store.

const line = ["color", "width", "style", "visible", "labelVisible", "labelBackgroundColor"];
const scale = [
  "visible", "borderVisible", "borderColor", "alignLabels", "ticksVisible", "entireTextOnly",
  "minimumWidth", "textColor",
];
const watermark = [
  "visible", "text", "color", "fontSize", "fontFamily", "fontStyle", "horzAlign", "vertAlign",
];
const required = [
  ...["textColor", "mutedTextColor", "bullishColor", "bearishColor", "fontSize", "fontFamily",
    "fontWeight"].map((key) => `layout.${key}`),
  ...["type", "color", "topColor", "bottomColor"].map((key) => `layout.background.${key}`),
  "layout.panes.separatorColor", "layout.panes.separatorHoverColor",
  ...["vertLines", "horzLines"].flatMap((family) =>
    ["color", "style", "visible"].map((key) => `grid.${family}.${key}`)),
  ...["vertLine", "horzLine"].flatMap((family) => line.map((key) => `crosshair.${family}.${key}`)),
  ...["mode", "doNotSnapToHiddenSeriesIndices", "snapToIndicators", "cursorStyle"]
    .map((key) => `crosshair.${key}`),
  ...["leftPriceScale", "rightPriceScale"].flatMap((side) => scale.map((key) => `${side}.${key}`)),
  "timeScale.borderVisible", "timeScale.borderColor",
  ...watermark.map((key) => `watermark.${key}`),
  "autoSize", "hoveredSeriesOnTop", "generalTooltip.visible",
  "generalLegend.visible", "generalLegend.position", "generalLegend.offset",
];
const top_level = [...new Set(required.map((path) => path.split(".")[0]))].sort();

const series_required = [
  "color", "up_color", "down_color", "heikin_ashi", "candle_body", "candle_color_basis",
  "wick_up_color", "wick_down_color", "border_up_color", "border_down_color", "wick_visible",
  "border_visible", "line_width", "area_top_color", "area_bottom_color", "histogram_updown",
  "price_scale_id", "pane", "line_type", "point_markers", "baseline_value", "last_price_animation",
  "visible", "last_value_visible", "title", "title_visible", "countdown_visible",
  "price_line_visible", "price_line_source", "price_line_extent", "price_line_width",
  "price_line_color", "price_line_style", "bid_ask_visible", "bid_color", "ask_color",
  "bid_ask_line_width", "bid_ask_line_style", "line_style", "line_visible",
  "point_markers_radius", "crosshair_marker_visible", "crosshair_marker_radius",
  "crosshair_marker_border_color", "crosshair_marker_background_color",
  "crosshair_marker_border_width", "top_fill_color1", "top_fill_color2", "top_line_color",
  "top_line_width", "top_line_style", "bottom_fill_color1", "bottom_fill_color2",
  "bottom_line_color", "bottom_line_width", "bottom_line_style", "base", "invert_filled_area",
  "open_visible", "close_visible", "thin_bars", "price_format", "bid", "ask",
];

test("chart.options() returns the engine store and no package settings", async ({ page }) => {
  await page.goto("/?backend=canvas2d");
  await wait_for_chart(page, { grid: true });
  const result = await page.evaluate(async (paths) => {
    const mod = await import("/dist/charts_financial.js");
    const host = document.createElement("div");
    host.style.cssText = "width:480px;height:320px";
    document.body.appendChild(host);
    // Licensed, so the `branding` setting can be applied too.
    const chart = await mod.create_chart(host, { licenseKey: "test" });
    const missing = () => {
      const options = chart.options();
      return paths.filter((path) =>
        path.split(".").reduce((value, key) => value?.[key], options) === undefined);
    };
    const fresh = { keys: Object.keys(chart.options()).sort(), missing: missing() };
    chart.apply_options({
      theme: "dark",
      handle_scroll: false,
      handle_scale: false,
      kinetic_scroll: false,
      wheel_behavior: "pan",
      price_axis_wheel_zoom: false,
      tracking_mode: { exit_mode: "on_touch_end" },
      localization: { locale: "de-DE" },
      accessibility: false,
      branding: false,
      licenseKey: "test",
      initialPane: { horizontal_domain: { type: "financial_time" } },
      backend: "canvas2d",
      layout: { panes: { enableResize: false } },
    });
    const applied = {
      keys: Object.keys(chart.options()).sort(),
      panes: Object.keys(chart.options().layout.panes).sort(),
      missing: missing(),
    };
    chart.apply_options({ timezone: "America/New_York" });
    const timezone = chart.options().timezone;
    chart.reset_style_to_defaults();
    const reset = { missing: missing(), text: chart.options().rightPriceScale.textColor };
    chart.remove();
    host.remove();
    return { fresh, applied, timezone, reset };
  }, required);

  expect(result.fresh).toEqual({ keys: top_level, missing: [] });
  expect(result.applied).toEqual({
    keys: top_level,
    panes: ["separatorColor", "separatorHoverColor"],
    missing: [],
  });
  expect(result.timezone).toBe("America/New_York");
  expect(result.reset).toEqual({ missing: [], text: null });
});

test("series.options() reports every required field for each kind of series", async ({ page }) => {
  await page.goto("/?backend=canvas2d");
  await wait_for_chart(page, { grid: true });
  const missing = await page.evaluate((keys) => {
    const chart = window.__chart;
    const kinds = ["candlestick", "bar", "line", "area", "histogram", "baseline", "footprint",
      "tpo", "heatmap"];
    return kinds.flatMap((kind) => {
      const options = chart.add_series(kind).options();
      return keys.filter((key) => options[key] === undefined).map((key) => `${kind}.${key}`);
    });
  }, series_required);
  expect(missing).toEqual([]);
});
