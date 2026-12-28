# Upgrading from 0.1.1 to 0.2.0

This guide lists what a host must change to move `@tickparse/charts` from 0.1.1 to 0.2.0. The
[changelog](../packages/charts/CHANGELOG.md) lists every change; this guide covers the ones that
need action. [versioning.md](versioning.md) explains why these changes need a minor version.

## Renamed and removed names

### camelCase aliases

0.2.0 removes every camelCase alias. Each one has a snake_case name that does the same thing, so
replacing the name is enough:

```ts
// 0.1.1
import { createChart, initWasm, buildVariant } from "@tickparse/charts";
await initWasm();
const chart = await createChart(container, { autoSize: true });
const series = chart.addSeries("candlestick");
series.setData(bars);
chart.timeScale().fitContent();

// 0.2.0
import { create_chart, init_wasm, build_variant } from "@tickparse/charts";
await init_wasm();
const chart = await create_chart(container, { autoSize: true });
const series = chart.add_series("candlestick");
series.set_data(bars);
chart.time_scale().fit_content();
```

Option keys and data fields keep their names, so `{ autoSize: true }` and `initialPane` do not change.

| Owner | 0.1.1 | 0.2.0 |
| --- | --- | --- |
| package (`.` and `./complete`) | `createChart` | `create_chart` |
| package | `initWasm` | `init_wasm` |
| package | `buildVariant` | `build_variant` |
| `chart_api` | `addAxis` | `add_axis` |
| `chart_api` | `addPane` | `add_pane` |
| `chart_api` | `addSeries` | `add_series` |
| `chart_api` | `applyOptions` | `apply_options` |
| `chart_api` | `exportState` | `export_state` |
| `chart_api` | `importState` | `import_state` |
| `chart_api` | `priceScale` | `price_scale` |
| `chart_api` | `removeAxis` | `remove_axis` |
| `chart_api` | `removeSeries` | `remove_series` |
| `chart_api` | `setBranding` | `set_branding` |
| `chart_api` | `takeScreenshot` | `take_screenshot` |
| `chart_api` | `timeScale` | `time_scale` |
| `series_api` | `applyOptions` | `apply_options` |
| `series_api` | `moveToPane` | `move_to_pane` |
| `series_api` | `priceScale` | `price_scale` |
| `series_api` | `setData` | `set_data` |
| `series_api` | `setDataTyped` | `set_data_typed` |
| `series_api` | `updateTyped` | `update_typed` |
| `general_series_api` | `accessibilitySnapshot` | `accessibility_snapshot` |
| `general_series_api` | `applyOptions` | `apply_options` |
| `general_series_api` | `dataAt` | `data_at` |
| `general_series_api` | `selectedHit` | `selected_hit` |
| `general_series_api` | `setData` | `set_data` |
| `general_series_api` | `setDataTyped` | `set_data_typed` |
| `general_series_api` | `setVisible` | `set_visible` |
| `general_series_api` | `updateData` | `update_data` |
| `general_series_api` | `updateDataTyped` | `update_data_typed` |
| `general_axis_api` | `applyOptions` | `apply_options` |
| `general_axis_api` | `resetView` | `reset_view` |
| `general_axis_api` | `setVisible` | `set_visible` |
| `pane_api` | `paneIndex` | `pane_index` |
| `price_scale_api` | `applyOptions` | `apply_options` |
| `price_scale_api` | `getVisibleRange` | `get_visible_range` |
| `price_scale_api` | `setVisibleRange` | `set_visible_range` |
| `time_scale_api` | `fitContent` | `fit_content` |
| `time_scale_api` | `getVisibleLogicalRange` | `get_visible_logical_range` |
| `time_scale_api` | `getVisibleRange` | `get_visible_range` |
| `time_scale_api` | `scrollToRealTime` | `scroll_to_real_time` |
| `time_scale_api` | `setVisibleLogicalRange` | `set_visible_logical_range` |
| `time_scale_api` | `setVisibleRange` | `set_visible_range` |

### Other removed names

Brushable area series. Use an ordinary area series with the interaction helper:

```ts
// 0.1.1
const brush = chart.add_series("brushable_area");
brush.set_data(rows); // brushable_area_data rows

// 0.2.0
const area = chart.add_series("area");
area.set_data(rows); // { time, value } rows
enable_brushable_area_interaction(chart, area);
```

An unknown series kind, including `"brushable_area"`, now throws `ChartError` `invalid_options`
instead of drawing candlesticks.

The drawing tool listener on the chart. A subscription adds a listener; it does not replace the
previous one, so unsubscribe the old one yourself. The grid's `set_drawing_tool_listener` is
unchanged.

```ts
// 0.1.1
chart.set_drawing_tool_listener((tool) => toolbar.select(tool));

// 0.2.0
const on_tool = (tool: drawing_kind | null) => toolbar.select(tool);
chart.subscribe_drawing_tool_change(on_tool);
// later
chart.unsubscribe_drawing_tool_change(on_tool);
```

Price line helpers:

```ts
// 0.1.1
create_partial_price_line(series);
const line = create_user_price_line(series, { price: 101 });

// 0.2.0: the partial live-price line is already the default
series.apply_options({ price_line_visible: true, price_line_extent: "partial" });
const line = series.create_price_line({ price: 101 });
```

The `priceScaleId` series option:

```ts
// 0.1.1
chart.add_series("line", { priceScaleId: "left" });

// 0.2.0
chart.add_series("line", { price_scale_id: "left" });
```

`feature_series_options.brush_ranges` and the `feature_brush_range` type had no effect. Delete them.

The `"unsupported"` error code. Those calls throw `unsupported_operation`:

```ts
// 0.1.1
if (error instanceof ChartError && error.code === "unsupported") { /* ... */ }

// 0.2.0
if (error instanceof ChartError && error.code === "unsupported_operation") { /* ... */ }
```

## Stylesheet

Dark is now the default theme of `@tickparse/charts/design.css`. `:root` holds the dark tokens,
and `data-theme="light"` on the root element selects light. The stylesheet no longer reads the
`.dark` class or `data-theme="dark"`, and `data-theme` on an inner container has no effect.

```html
<!-- 0.1.1: light by default, dark by class or attribute -->
<html class="dark">        <!-- or data-theme="dark" -->

<!-- 0.2.0: dark by default, light by attribute on <html> -->
<html data-theme="light">
```

The chart's default theme was already dark in 0.1.1 and has not changed. A light host sets both:

```ts
document.documentElement.dataset.theme = "light";
const chart = await create_chart(container, { autoSize: true, theme: "light" });
// or later: chart.apply_options({ theme: "light" });
```

Many custom properties were renamed or removed. The full list of removed names is in the
[changelog](../packages/charts/CHANGELOG.md#breaking-changes-since-011). For each one your own CSS
reads, pick the closest new token. These are the nearest matches:

| 0.1.1 | 0.2.0 |
| --- | --- |
| `--surface-primary`, `--page-background` | `--surface` |
| `--surface-secondary` | `--surface-subtle` |
| `--border-primary` | `--border-default` |
| `--border-primary-hover`, `--border-secondary` | `--border-strong` |
| `--border-secondary-hover` | `--border-stronger` |
| `--text-tertiary`, `--text-dim` | `--text-muted` or `--text-subtle` |
| `--button-inverse-bg`, `--button-inverse-text` | `--btn-inverse-bg`, `--btn-inverse-fg` |
| `--button-inverse-hover` | `--btn-inverse-bg-hover` |
| `--hover-bg`, `--active-bg` | `--btn-secondary-bg-hover`, `--btn-secondary-bg-press` |
| `--font-sans`, `--font-mono` | `--sans`, `--mono` |
| `--radius-sm`, `--radius-df` | `--radius-small`, `--radius-default` |
| `--danger`, `--text-danger` | `--negative`, `--text-negative` |
| `--border-width` | none; borders are `1px` |

The tokens without a match (`--warning*`, `--tone-*`, `--primary-disabled*`, `--primary-subtle`,
`--danger-*`, `--ring-primary`, `--highlight-border`, `--disabled-bg`, `--status-fill`,
`--radius-xs`, `--font-numeric`) are gone; define them in your own stylesheet if you need them.
The component classes changed as well, for example `button` and `button-*` became `btn` and
`btn-*`, and `ui-menu`, `ui-tooltip` and `ui-popover` became `menu` and `tip`.

## Keyboard

In a split grid (`create_chart_grid`), Ctrl+V and Ctrl+H no longer split. Alt+Shift+V splits side
by side and Alt+Shift+H stacks. Ctrl+V pastes copied drawings and Ctrl+H passes through. Grid keys
act only while focus is inside a grid cell. The actions are now `grid.split_side_by_side` and
`grid.split_stacked`, and `shortcuts` takes chord lists. Ctrl+V cannot be given back to a split
because it is the paste chord; a host that wants other split keys passes:

```ts
create_chart_grid(container, {
  shortcuts: { "grid.split_side_by_side": ["Alt+Shift+X"], "grid.split_stacked": ["Alt+Shift+Y"] },
});
```

`DEFAULT_SHORTCUTS`, `install_shortcuts`, `shortcut_action`, `shortcut_binding` and
`resolved_shortcut` were removed. Configure keys on each chart instead:

```ts
chart.set_shortcut("scale.toggle_log", ["Alt+Shift+L"]); // throws shortcut_conflict on a clash
chart.disable_shortcut("tool.fibonacci");
chart.reset_shortcuts();
```

Native GPUI hosts that want drawing copy/paste or split keys enable them with
`set_host_shortcuts`, then pass each drained input event to `input::apply_clipboard_event` and handle
`ShortcutAction("grid.split_side_by_side" | "grid.split_stacked")` in their workspace. It returns
the pasted drawing ids after a paste; drain input events again then to see the paste's own events.

## Stricter input

- Panes. `add_series`, `add_custom_series`, `series.move_to_pane` and every `pane` option accept only
  a whole number from 0 to 63 (or `null` or nothing, where allowed). Anything else throws
  `invalid_options`. Convert strings with `Number(...)` and round before passing them.
- A chart holds at most 64 panes. `add_pane` and a study that needs its own pane throw
  `resource_limit` on a full chart and change nothing. Catch it where users can add panes.
- An invalid `price_format` throws `invalid_options`; 0.1.1 ignored bad values and clamped
  `precision` above 15. Pass `precision` from 0 to 15.
- `set_replay_clock_micros` throws on `NaN` and non-integers; pass `null` to clear the clock.
- `add_mtf_indicator` throws `invalid_handle` for a series from another chart.
- A worker chart's `add_series` throws `invalid_options` for a heatmap `cell_shader` that is not a
  function.

## Types and return values

- `chart.options()` returns `chart_options_snapshot` and `series.options()` returns
  `any_series_options_snapshot`. Passing either back to `apply_options` no longer type-checks,
  because a custom `price_format` comes back without its `formatter`. Build the options you apply
  yourself.
- `resampled_bar.open`, `high`, `low` and `close` are `number | null`; they are `null` on gap bars.
- `baseline_value`, `point_markers_radius`, `top_line_width` and `bottom_line_width` can be `null`.
- `indicator_kind` has 25 members and `price_format.type` accepts `"fractional"`. Add a `default`
  branch to exhaustive `switch` statements over them.
- Code that implements `chart_api`, `series_api`, `chart_grid` or `trading_api`, or builds
  `series_options`, `resampled_bar`, `indicator_schema` or `host_event_hit` objects, must add the
  new required members listed in the changelog.

## Behavior to check

Formatters. Passing `undefined` now clears the chart formatter. To keep it, leave the key out:

```ts
// clears the price formatter in 0.2.0 (0.1.1 kept it)
chart.apply_options({ localization: { price_formatter: undefined } });
// keeps it
chart.apply_options({ localization: { locale: "de-DE" } });
```

This applies to `localization.price_formatter` and `localization.time_formatter`. A
`tick_mark_formatter` of `undefined` on the time scale still keeps the old one. An explicit series or
price scale `price_format` now wins over `localization.price_formatter`.

Drawing times. `export_state` and `drawing_sync_payload` now write the UTC time of each drawing
anchor, and `import_state` and `apply_drawing_sync_payload` place an anchor at that time on the
receiving chart's bars instead of at its saved bar index. A host that syncs drawings between charts
with different bars now sees them at the same times. Data saved without times still loads by index.

## Loading drawings saved by 0.1.1

Every 0.1.1 drawing format still loads. Test fixtures written by 0.1.1 are in
[crates/charts_engine/fixtures/drawings](../crates/charts_engine/fixtures/drawings). Restore the
panes and indicators first: a drawing returns to its saved `pane_index`, so an RSI pane must exist
before a drawing saved on it can load.

| What 0.1.1 saved | Load it in 0.2.0 with | Notes |
| --- | --- | --- |
| Drawings document (`charts-drawings`, `schema_version: 1`) | `chart.import_drawings(doc)` | 0.1.1 wrote it only from Rust (`ChartEngine::export_drawings_json`); the browser package adds `export_drawings()` in 0.2.0. |
| Clipboard data from `copy_drawings` | `chart.paste_drawings(payload, pane_index)` | `import_drawings` refuses it with `serialization_error`. |
| `drawing_sync_payload` | `chart.apply_drawing_sync_payload(payload)` | No times inside, so anchors load by bar index. |
| Chart state from `export_state` | `chart.import_state(state)` on a fresh chart | The drawings come with the state; do not call `import_drawings` as well. |

### Drawings document

`import_drawings` replaces every drawing and clears drawing undo and redo. It returns the mapping
from saved ids to new ids. When it fails it changes nothing.

```ts
const chart = await create_chart(container, { autoSize: true });
const price = chart.add_series("candlestick");
price.set_data(bars);
chart.add_indicator(price, "rsi", { period: 14 }); // recreate the pane the drawings use
const { drawing_ids } = chart.import_drawings(saved_document);
```

Errors are `ChartError` with `serialization_error` (bad JSON, wrong schema, clipboard data),
`persistence_version_error` (unknown `schema_version`), `invalid_data` (unknown kind, missing pane,
duplicate id, bad anchors) or `resource_limit` (size limits).

### Clipboard data

Clipboard data has the same `schema` name but no `schema_version`. Paste it into a pane:

```ts
const pasted = chart.paste_drawings(clipboard_text, 0); // drawing_api[], new ids in source order
```

`paste_drawings` throws `invalid_data` when the payload is rejected. To turn clipboard data into a
document, paste it and then call `export_drawings()`.

### Drawing sync payload

```ts
const applied = chart.apply_drawing_sync_payload(payload); // false when ignored
```

The receiver ignores a payload whose `revision` is not newer than the last one it applied, and a
payload whose drawings name a pane it lacks. A 0.1.1 payload carries no anchor times, so it places
drawings by bar index; a 0.2.0 sender adds times.

### Chart state

`import_state` accepts the V1, V2 and V3 states that 0.1.1 wrote, on a fresh chart. Create the
series and set their data first. A V3 state with a study kind the engine does not know still
imports and lists it in `skipped_indicators`. Drawings in a 0.1.1 state have no UTC anchor times, so
they load by bar index (sequence-axis anchors still resolve by their saved bar identity).
