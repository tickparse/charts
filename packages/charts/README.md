# @tickparse/charts

High-performance financial and general charting SDK powered by Rust and WebAssembly, with deterministic WebGPU and Canvas2D rendering and zero runtime dependencies.

- **Website:** [tickparse.com](https://tickparse.com)
- **Repository:** [github.com/tickparse/charts](https://github.com/tickparse/charts)
- **License:** `AGPL-3.0-only` (dual-licensed; commercial license via [sales@tickparse.com](mailto:sales@tickparse.com))

## Install

```sh
npm install @tickparse/charts
```

With optional React bindings (`react >= 18.2.0`):

```sh
npm install @tickparse/charts react
```

## Quick Start

```ts
import "@tickparse/charts/design.css";
import { create_chart } from "@tickparse/charts";

const container = document.querySelector<HTMLElement>("#chart");
if (!container) throw new Error("missing chart container");

const chart = await create_chart(container, { autoSize: true });
const candles = chart.add_series("candlestick");

candles.set_data([
  { time: 1735689600, open: 100, high: 108, low: 98, close: 105 },
  { time: 1735776000, open: 105, high: 112, low: 103, close: 110 },
]);

chart.time_scale().fit_content();
```

Give the chart container an explicit CSS width and height; the chart canvases fill it.

## Drawing identity

A drawing's `id` is a stable reference for its chart. Edits, undo and redo keep it,
`export_state` / `import_state` restore it, and `apply_drawing_sync_payload` carries it
to the receiving chart. A chart does not hand out a removed id again. A chart restored
from state continues after the highest restored id, so drop references to removed
drawings when you save.
State and sync payloads also record each anchor's UTC time, so a restore or a synced chart
keeps drawings at the same times when it shows another history window or interval. Applying
a sync payload is not reported as a change, so forwarding changes to peers does not echo.
`paste_drawings` and `clone_drawing` create new drawings with new ids, returned in the
order of the copied drawings.

`subscribe_drawing_changes` reports each committed edit once, so a host can save or
forward it:

```ts
chart.subscribe_drawing_changes(({ kind, source, cause, revision, ids }) => {
  // kind: "created" | "moved" | "edited" | "deleted" | "selected"; source: "user" | "api"
  // cause: "edit" | "undo" | "redo" | "import"
  if (kind !== "selected") save(chart.export_state(), revision);
});
```

A drag or a settings preview reports nothing until it commits. `source` is `user` for
pointer, keyboard and text-editor input the chart handled. Group, visibility and lock
changes arrive as `edited`. `selected` lists the whole selection (empty when cleared) and
leaves `revision` unchanged. Delete and the arrow keys skip selected drawings that are
hidden.

`cause` says how the change came about. Undo, redo and `import_state` report the net
difference they made, so a step over several edits reports each drawing once, and a
selection they change carries their cause too. A restore that keeps drawing ids into a
fresh chart reports them as `created`. A selection you made before the step keeps `edit`.

`export_drawings()` saves every drawing apart from chart state, and `import_drawings(doc)`
replaces every drawing with a saved document and clears drawing undo. Restore panes and
indicators first. See
[Drawings documents](https://github.com/tickparse/charts/blob/main/docs/public_api.md#drawings-documents).

## Date label and keyboard shortcuts

`chart.show_date_label(time)` points a date and time label at the bar containing `time`; see
[Date label on a bar](https://github.com/tickparse/charts/blob/main/docs/public_api.md#date-label-on-a-bar).
Chart keys come from one shortcut table: `shortcuts()` lists the actions, and
`set_shortcut`, `disable_shortcut`, `reset_shortcut` and `reset_shortcuts` change them; see
[Keyboard shortcuts](https://github.com/tickparse/charts/blob/main/docs/public_api.md#keyboard-shortcuts).

## Host events

Mark earnings, releases or other dated events with data you supply. Event times use UTC
seconds. Markers draw as lines across the panes; the lane moves them to badges under the
time labels.

```ts
const trading = chart.trading();
trading.set_host_overlay({
  events: [{ id: "q4", time: 1735776000, importance: 2, label: "Earnings" }],
});
trading.set_host_event_lane(true);
chart.subscribe_click(({ hovered_object_id }) => {
  if (hovered_object_id === "q4") showEarnings(); // your tooltip or panel
});
```

Events too close to draw apart share one marker, named by the most important one.
`host_event_clusters()` lists the markers in view with every id and label. In the lane, a
pointer, a tap or the chart's accessibility buttons reach each badge;
`activate_host_event(id)` does the same from your own controls. Both builds support the lane.

## Replay and retained history

With the Quick Start candles, try this in either build. Candle times use UTC seconds and the
replay clock uses microseconds. Each supplied candle appears in full at its timestamp. A gap
or market closure leaves the last visible row unchanged until the next supplied row.

```ts
chart.set_replay_clock_micros(1735776000 * 1_000_000 - 1);
console.log(candles.data());        // First candle only
console.log(candles.raw_history()); // Both retained candles, including the future one
chart.set_replay_clock_micros(null);
```

Use `data()` for replay readouts. Reserve `raw_history()` for managing ordinary numeric
source data. It copies the retained rows and throws `unsupported_operation` for derived
or specialized series.

## Entry Points & Build Variants

The package ships two builds with the same TypeScript API:

| Subpath | Description |
|---|---|
| `@tickparse/charts` | Standard build: financial charts (candlestick, bar, line, area, baseline, histogram, footprint, volume profile, heatmap, drawings, trading) plus core Cartesian, polar, and layout families. |
| `@tickparse/charts/react` | Optional React adapter for the standard build (SSR-safe). |
| `@tickparse/charts/complete` | Complete build: adds advanced statistics (violin, hexbin, contour), relationship/hierarchy families (gauge, chord, network, tree, dendrogram, circle packing, icicle, Venn, word cloud), GeoJSON/TopoJSON maps (choropleth, bubble, flow), and 3D charts (bar, scatter, line, surface). |
| `@tickparse/charts/complete/react` | Optional React adapter for the complete build (SSR-safe). |
| `@tickparse/charts/wasm` | Direct `.wasm` asset export for bundlers requiring an explicit asset URL (`init_wasm(url)`). |
| `@tickparse/charts/complete/wasm` | Direct `.wasm` asset export for the complete build. |
| `@tickparse/charts/design.css` | Portable light/dark theme tokens and optional chrome styles. |

Use one build variant per page so only one WebAssembly module is loaded:

```ts
import { create_chart, build_variant, financial_capabilities } from "@tickparse/charts/complete";

const chart = await create_chart(container, { autoSize: true });
console.log(build_variant()); // "complete"
const { studies, transforms } = financial_capabilities();
console.log(studies.map(kind => chart.indicator_schema(kind)), transforms);
```

Both builds expose the same native study metadata. For example, to list the plots and
warm-up for a 20-bar configuration on an initialized chart, use the output index to
pair each name with its plot. The warm-up count includes the first valid bar.

```ts
for (const kind of financial_capabilities().studies) {
  const { catalog, parameters, outputs } = chart.indicator_schema(kind, 20);
  console.log(kind, catalog.recommended_pane, catalog.requires_volume, parameters);
  for (const { index, name } of outputs) {
    console.log(name, catalog.plots[index]);
  }
}
```

Binding IDs are local to the chart. For example, use the fast EMA’s ID to remove
only that study while the slow EMA continues following the same price series.

```ts
const price = chart.add_series("line");
price.set_data([10, 12, 14].map((value, i) => ({ time: 1_700_000_000 + i * 60, value })));
const [fast] = chart.add_indicator(price, "ema", { period: 2 });
const [slow] = chart.add_indicator(price, "ema", { period: 3 });
const binding = fast!.indicator_info()!.binding_id;
console.log(chart.indicator_binding(binding)?.parameters);
chart.remove_indicator_binding(binding);
price.update({ time: 1_700_000_180, value: 18 });
console.log(slow!.data().at(-1)); // EMA = 15
chart.update_indicator(slow!.indicator_info()!.binding_id, { period: 4 });
console.log(slow!.data().at(-1)); // Same handle, new EMA seed = 13.5
```

A study output can feed a later study. For example, on the same chart, smooth the
slow EMA and remove both by deleting the upstream binding. The price series stays live.

```ts
const [smoothed] = chart.add_indicator(slow!, "sma", { period: 2 });
console.log(smoothed!.indicator_info()!.source === slow);
chart.remove_indicator_binding(slow!.indicator_info()!.binding_id);
```

### Comparing instruments

Give each instrument its own series. `price_format` sets its precision, and
`add_price_scale` gives it a scale that autoscales to it alone. To drop an
overlay, remove its series before its scale; `remove_price_scale` rejects a
scale that still has a series.

```ts
chart.add_price_scale({ id: "fx", side: "left" })
const fx = chart.add_series("line", {
  price_scale_id: "fx",
  price_format: { type: "price", precision: 5, min_move: 0.00001 },
})

chart.remove_series(fx)
chart.remove_price_scale("fx")
```

All series share one time axis holding every timestamp of every series. Rows
align by exact timestamp: nothing is filled, so a series has no value where it
has no row, such as an equity over a weekend next to a 24/7 instrument. A
`{ time }` row records a known missing value. Lines and areas connect across
both kinds of slot.
`value_snapshot` and `data_by_index` read exact matches. Carry-forward is opt-in:
`data_by_index(index, -1)` returns the last value at or before the slot, and
`data_by_index(index, 1)` the first at or after it, both skipping gaps.
An `hlc_area` snapshot holds `high`, `low` and `close`, with the close also in `value`.

Candlesticks take two options. `candle_body` leaves rising, falling or all bodies hollow, judged
by the bar's own open and close. `candle_color_basis: "previous_close"` picks the up or down color
from the previous close instead; the first bar still compares with its open.

The comparison anchor resolves to the last axis time at or before the requested
time. Each series takes its last value at or before that slot, and reports no
anchor value if it has none yet.

Set a scale's `mode` to 2 (percentage) or 3 (indexed to 100) to compare moves
from the anchor. Without an anchor, each series is based on its first visible
value. With one, a series that has no value yet uses its first value as base,
whatever part of the chart is in view. A zero base has no percentage, so that
series is not drawn on a relative scale until the anchor or mode changes.
`value_snapshot` and `comparison_legend_snapshot` keep raw values in every mode;
the legend's `percent_change` is `null` for a zero or missing anchor value.

A logarithmic scale (`mode` 1) accepts zero and negative values: negative values
sit below zero with mirrored logarithmic spacing, and axis tags and readouts keep
the original prices. On an indexed-to-100 scale with a negative base, a rise reads
above 100 (Lightweight Charts shows the negated value).

```ts
chart.price_scale("right").apply_options({ mode: 2 })
chart.set_comparison_anchor(start_time)
```

### Simple and exponential moving averages

`sma` and `ema` draw on the source price scale and default to 14 bars of the
selected source (close by default).

`sma` is the arithmetic mean of `period` rows, so its first value is at row
`period - 1`. A window with a missing price is blank. `ema` starts at the mean of
its first `period` valid values, then adds `2 / (period + 1)` times the difference
from each new value. A missing price is blank and leaves the average unchanged.
Reference vectors use a tolerance of 1e-10 price units.

### Volume and its average

`volume` draws the volume series as a histogram in its own pane with a moving
average, exponential by default. The average is seeded like `ema`, or with
`exponential: false` is the mean of `period` rows. Missing or negative volume
counts as zero. A bar whose price is missing is blank: the exponential average
skips it, and a simple window holding it is blank.

```ts
const [columns, average] = chart.add_indicator(price, "volume", { period: 20, volume_source: volume })
```

### Relative strength index

Both builds include Wilder RSI. On an initialized chart with a price series, use
`const [rsi] = chart.add_indicator(price, "rsi", { period: 14 })`. The line opens in a
separate pane with guides at 30 and 70. The default input is close.

For period *n*, seed average gain and loss with the arithmetic means of the first
*n* changes between valid prices. Each change contributes its positive part to gain
and the magnitude of its negative part to loss. Update each mean with
`mean += (sample - mean) / n`. RSI is `100 × gain / (gain + loss)`. A flat seed
returns 50. Gains alone return 100 and losses alone return 0. Whitespace emits no
value and keeps the previous valid price. Volume and session changes do not reset
the calculation. Tests compare against independent values within 1e-10 RSI points.

Both builds also provide MACD in a separate pane with a zero guide.

```ts
const [macd, signal, histogram] = chart.add_indicator(price, "macd", {
  fast: 12, slow: 26, signal: 9,
})
```

These are the default periods. Each EMA starts at the arithmetic mean of its first
*n* valid inputs and applies a weight of `2 / (n + 1)` thereafter. The fast period
must be shorter than the slow period. MACD subtracts the slow EMA from the fast
EMA of the selected input (close by default). The signal is an EMA of MACD.
The histogram subtracts signal from MACD. With the defaults the line starts on
sample 26 and the other outputs on sample 34. Whitespace leaves all three states
unchanged and emits no values. Volume and session changes have no effect.
Independent reference vectors use an absolute tolerance of 1e-10 per output.

Bollinger Bands are available in both builds on the source price scale.

```ts
const [upper, middle, lower] = chart.add_indicator(price, "bollinger", {
  period: 20, deviation: 2,
})
```

The defaults use 20 consecutive closes. The middle line is the arithmetic mean.
Population variance divides the sum of squared differences from that mean by
the full period. The upper and lower lines add and subtract the standard deviation
times the nonnegative multiplier (default 2). All three lines coincide for a
constant window or zero multiplier. Windows containing whitespace remain blank.
Volume and session boundaries do not reset the window. Reference tests use an
absolute tolerance of 1e-10 price units.

Both builds provide Wilder Average True Range in a separate pane.
Use `const [atr] = chart.add_indicator(price, "atr", { period: 14 })`.

The first valid bar contributes high minus low. Each later true range is the
largest of that span and the absolute distances from high and low to the
previous valid close. Choosing another `input_source` replaces the previous
close reference only. The initial ATR averages *n* true ranges (default 14).
Then `ATR = (previous ATR × (n − 1) + true range) / n`. Flat prices can
produce zero. Whitespace emits no value and preserves the previous reference.
Volume and session changes do not reset the average, so overnight gaps count.
Independent vectors use a tolerance of 1e-10 price units.

Both builds provide session VWAP on the source price scale. It needs a volume series.

```ts
const [vwap, upper, lower] = chart.add_indicator(price, "session_vwap", {
  volume_source: volume,
  deviation: 2,
  sessions: [{ startTime: open, endTime: close, sessionId: 1 }],
})
```

The default input is `hlc3`. `VWAP = Σ(price × volume) / Σvolume` within one
session. The bands add and subtract `deviation` volume-weighted population
standard deviations; `deviation: 0` leaves them empty. `sessions` are UTC-second
windows, start inclusive, filtered by `session_filter` (regular hours without
auctions by default). Windows sharing a `sessionId` accumulate together, so a
lunch break does not reset the average. Rows outside every window show no value.
Without `sessions` the average restarts at 00:00 UTC. Rows with whitespace,
missing volume or zero volume show no value and add no weight. Replace the
calendar with `chart.update_indicator(binding_id, { sessions })`; an empty list
returns to UTC days. `indicator_info()` reports `deviation` but not the calendar, so
keep the copy you supplied. A calendar cannot be combined with `add_mtf_indicator`.
Reference vectors use a tolerance of 1e-10 price units.

Both builds provide the slow stochastic oscillator in a separate pane with 20 and 80 guides.

```ts
const [k, d] = chart.add_indicator(price, "stochastic", {
  period: 14, smooth: 3, signal: 3,
})
```

The raw value is `100 x (close - lowest low) / (highest high - lowest low)` over
`period` rows. `%K` averages the raw value over `smooth` rows and `%D` averages
`%K` over `signal` rows; `smooth: 1` gives the fast stochastic. `input_source`
replaces the close only. A flat range reads 50. Whitespace in any window leaves
that row blank. Sessions and volume do not reset the windows. Reference vectors
use a tolerance of 1e-10.

Both builds provide ADX with its directional lines in a separate pane.

```ts
const [adx, plus_di, minus_di] = chart.add_indicator(price, "adx", { period: 14 })
```

Each bar's true range and directional movements use Wilder smoothing seeded with
the mean of the first `period` movements. `+DI` and `-DI` are the smoothed
movements as a percentage of the smoothed true range and start after `period + 1`
bars. `ADX` smooths `100 x |+DI - -DI| / (+DI + -DI)` the same way and starts
after `2 x period` bars. A zero denominator reads 0. `input_source` replaces the
close only. Whitespace bars are skipped. Reference vectors use a tolerance of
1e-10.

Both builds provide the linearly weighted moving average on the price pane.

```ts
const [wma] = chart.add_indicator(price, "wma", { period: 14 })
```

The newest of `period` rows has weight `period` and the oldest has weight 1.
Whitespace in the window leaves that row blank. Reference vectors use a
tolerance of 1e-10 price units.

Both builds provide Wilder's moving average, also called RMA or SMMA, on the
price pane.

```ts
const [rma] = chart.add_indicator(price, "rma", { period: 14 })
```

The mean of the first `period` values seeds the line, then each value moves it
by `1 / period` of the difference. Whitespace emits no value and leaves the
average untouched. Reference vectors use a tolerance of 1e-10 price units.

Both builds provide the Hull moving average on the price pane.

```ts
const [hma] = chart.add_indicator(price, "hma", { period: 14 })
```

It is `WMA(2 x WMA(period / 2) - WMA(period), round(sqrt(period)))`, with the
half period rounded down and at least 1. The first value needs
`period + round(sqrt(period)) - 1` rows. Whitespace in any window leaves the row
blank. Reference vectors use a tolerance of 1e-10 price units.

Both builds provide the double exponential moving average on the price pane.

```ts
const [dema] = chart.add_indicator(price, "dema", { period: 14 })
```

It is `2 x EMA - EMA(EMA)`, each EMA seeded with the mean of its first `period`
inputs, so the first value needs `2 x period - 1` rows. Whitespace emits no value
and leaves both averages untouched. Reference vectors use a tolerance of 1e-10
price units.

The triple exponential moving average uses the same seeding with a third layer.

```ts
const [tema] = chart.add_indicator(price, "tema", { period: 14 })
```

It is `3 x EMA - 3 x EMA(EMA) + EMA(EMA(EMA))`, so the first value needs
`3 x period - 2` rows. Whitespace and tolerance follow the double average.

Both builds provide the volume-weighted moving average on the price pane. It
needs a live volume series.

```ts
const [vwma] = chart.add_indicator(price, "vwma", { period: 14, volume_source: volume })
```

It is the sum of `price x volume` over `period` rows divided by their volume.
Missing or negative volume weighs nothing. A window with no traded volume or with
a price gap is blank. Reference vectors use a tolerance of 1e-10 price units.

Both builds provide Supertrend on the price pane.

```ts
const [trend] = chart.add_indicator(price, "supertrend", { period: 10, multiplier: 3 })
```

The bands are `(high + low) / 2` plus and minus `multiplier` times Wilder's ATR.
Each band only tightens until the previous close breaks it. The line follows the
lower band in an uptrend and the upper band in a downtrend. The first value, at
row `period`, starts in a downtrend, and only a close strictly beyond the band
flips it. The line takes the market up and down colors and breaks at each flip;
`up_color` and `down_color` override them, and `line_color` paints both
directions. A bar with a missing price is blank and leaves the state untouched.
Reference vectors use a tolerance of 1e-10 price units.

Both builds provide Ichimoku on the price pane.

```ts
const [spanA, spanB, conversion, base, lagging] = chart.add_indicator(price, "ichimoku",
  { conversion: 9, base: 26, span: 52, displacement: 26 })
```

The conversion and base lines are the midpoint of the highest high and lowest low
over their windows. Span A is the mean of those two, span B is the same midpoint
over `span` rows, and the lagging line is the close. Span A and span B are drawn
`displacement` bars ahead and the lagging line the same distance behind. The
cloud between the spans takes the market up color where span A leads and the down
color where span B does. Output data keeps the time of the bar that produced it,
while the legend and crosshair read the value drawn under the cursor. A window
with a missing price is blank. Multi-timeframe Ichimoku is not supported.
Reference vectors use a tolerance of 1e-10 price units.

Both builds provide on-balance volume in its own pane.

```ts
const [obv] = chart.add_indicator(price, "obv", { volume_source: volume })
```

It starts at zero on the first close, adds the bar's volume on a higher close and
subtracts it on a lower one. Missing or negative volume counts as none. A missing
close is blank, and the next bar compares against the last close before it. The
total depends on where the loaded history starts. It has no parameters.
Reference vectors use a tolerance of 1e-10 volume units.

Both builds provide the Money Flow Index in its own pane with 20/80 guides.

```ts
const [mfi] = chart.add_indicator(price, "mfi", { period: 14, volume_source: volume })
```

Each bar's typical price is `(high + low + close) / 3`. Its money flow, typical
price times volume, counts as rising or falling against the previous bar's typical
price, and an unchanged price counts as neither. The value is `100 x rising /
(rising + falling)` over `period` moves, so the first one is at row `period`.
Missing or negative volume counts as none. A window with a price gap or no money
flow is blank. Reference vectors use a tolerance of 1e-10.

Both builds provide the Commodity Channel Index in its own pane with ±100 guides.

```ts
const [cci] = chart.add_indicator(price, "cci", { period: 20 })
```

The value is `(typical - mean) / (0.015 x mean deviation)` over `period` typical
prices, `(high + low + close) / 3`. The mean deviation is the average absolute
distance from that window's mean. A flat window reads 0, and a window with a
price gap is blank. The first value is at row `period - 1`. Reference vectors use
a tolerance of 1e-10.

Both builds provide Williams %R in its own pane with -80 and -20 guides.

```ts
const [percent_r] = chart.add_indicator(price, "williams_r", { period: 14 })
```

The value is `-100 x (highest high - close) / (highest high - lowest low)` over
`period` rows, so 0 is a close at the top of the range and -100 at the bottom. A
flat window reads -50, and a window with a price gap is blank. The first value is
at row `period - 1`. Reference vectors use a tolerance of 1e-10.

Both builds provide the rate of change in its own pane with a zero line.

```ts
const [roc] = chart.add_indicator(price, "roc", { period: 14 })
```

The value is `100 x (value - earlier) / earlier`, where `earlier` is the selected
source `period` rows back. It is blank when either row is missing or `earlier` is
zero. The first value is at row `period`. Reference vectors use a tolerance of
1e-10.

Both builds provide Donchian channels on the price pane.

```ts
const [upper, middle, lower] = chart.add_indicator(price, "donchian", { period: 20 })
```

`upper` is the highest high and `lower` the lowest low of `period` rows, the
current one included, and `middle` is halfway between them. A window with a
missing high or low is blank. The first values are at row `period - 1`. Reference
vectors use a tolerance of 1e-10.

Both builds provide Keltner channels on the price pane.

```ts
const [upper, middle, lower] = chart.add_indicator(price, "keltner", { period: 20, atr_period: 10, multiplier: 2 })
```

`middle` is the SMA-seeded EMA of the selected source over `period` rows. The
bands sit `multiplier` times Wilder's `atr_period` ATR above and below it. A bar
missing any price is blank and leaves both averages unchanged. `middle` starts at
row `period - 1`, and the bands once both averages have started. Reference vectors
use a tolerance of 1e-10.

## React Example

```tsx
import "@tickparse/charts/design.css";
import { Chart, FinancialSeries, GeneralPane } from "@tickparse/charts/react";

const axes = [
  { id: "month", dimension: "x", scale: "band" },
  { id: "revenue", dimension: "y", scale: "linear" },
] as const;

export function Dashboard({ candles, revenue }) {
  return (
    <Chart options={{ autoSize: true }} style={{ width: "100%", height: 560 }}>
      <FinancialSeries kind="candlestick" data={candles} />
      <GeneralPane
        options={{ horizontal_domain: { type: "category", scale: "band" } }}
        axes={axes}
        series={[{
          key: "revenue",
          kind: "column",
          options: { x_axis_id: "month", y_axis_id: "revenue", title: "Revenue" },
          data: revenue,
        }]}
      />
    </Chart>
  );
}
```

## Themes

Import `@tickparse/charts/design.css` once. Dark is the default for the stylesheet and the chart. For light mode, set `data-theme="light"` on the `<html>` element and create the chart with `theme: "light"` (or call `chart.apply_options({ theme: "light" })`). The stylesheet no longer reads `class="dark"` or `data-theme="dark"`.

## Documentation

- [Architecture](https://github.com/tickparse/charts/blob/main/docs/architecture.md)
- [Public API & Compatibility](https://github.com/tickparse/charts/blob/main/docs/public_api.md)
- [Upgrading from 0.1.1 to 0.2.0](https://github.com/tickparse/charts/blob/main/docs/upgrading.md)
- [General Charts Authoring](https://github.com/tickparse/charts/blob/main/docs/general_authoring.md)
- [Footprint Charts](https://github.com/tickparse/charts/blob/main/docs/footprint.md)

## License

Tickparse Charts is dual-licensed:

- **Open source:** [GNU Affero General Public License v3.0](https://github.com/tickparse/charts/blob/main/LICENSE) (`AGPL-3.0-only`) with the additional Section 7 terms in `NOTICE`.
- **Commercial:** Closed-source, proprietary, white-label, OEM, and embedded products require a Tickparse Charts Commercial License. Contact [sales@tickparse.com](mailto:sales@tickparse.com) or visit [tickparse.com](https://tickparse.com). Commercial licensees suppress the console notice and attribution pill via the `licenseKey` chart option.
