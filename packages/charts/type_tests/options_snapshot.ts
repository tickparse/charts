/** Compile-time contract of the `options()` results; checked by `bun run typecheck`, never emitted. */
import type {
  any_series_options_snapshot, chart_api, chart_options_snapshot, series_api,
} from "../src/types.js";

declare const chart: chart_api;
declare const series: series_api;
const series_options: any_series_options_snapshot = series.options();

export const series_reported: [string, boolean, number | null, number | null] = [
  series_options.price_scale_id,
  series_options.last_value_visible,
  series_options.baseline_value,
  series_options.bid,
];

export const series_not_reported = [
  // @ts-expect-error retention setting
  series_options.max_points,
  // @ts-expect-error creation-only
  series_options.overlay,
  // @ts-expect-error creation-only
  series_options.pane_stretch,
  // @ts-expect-error a custom format comes back without its formatter
  (): void => series.apply_options(series_options),
];

const options: chart_options_snapshot = chart.options();

export const reported: {
  font: string;
  crosshair_width: number;
  scale_text: string | null;
  timezone: string | undefined;
} = {
  font: options.layout.fontFamily,
  crosshair_width: options.crosshair.vertLine.width,
  scale_text: options.rightPriceScale.textColor,
  timezone: options.timezone,
};

export const not_reported = [
  // @ts-expect-error package-level setting
  options.theme,
  // @ts-expect-error package-level setting
  options.handle_scroll,
  // @ts-expect-error package-level setting
  options.handle_scale,
  // @ts-expect-error package-level setting
  options.kinetic_scroll,
  // @ts-expect-error package-level setting
  options.wheel_behavior,
  // @ts-expect-error package-level setting
  options.price_axis_wheel_zoom,
  // @ts-expect-error package-level setting
  options.tracking_mode,
  // @ts-expect-error package-level setting
  options.localization,
  // @ts-expect-error package-level setting
  options.accessibility,
  // @ts-expect-error package-level setting
  options.branding,
  // @ts-expect-error package-level setting
  options.licenseKey,
  // @ts-expect-error creation-only
  options.initialPane,
  // @ts-expect-error creation-only
  options.backend,
  // @ts-expect-error package-level setting
  options.layout.panes.enableResize,
];

// @ts-expect-error the time zone is absent until one is applied
export const zone: string = options.timezone;
