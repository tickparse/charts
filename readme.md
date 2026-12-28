# Tickparse Charts

[![npm version](https://img.shields.io/npm/v/@tickparse/charts?logo=npm&label=npm&color=cb3837)](https://www.npmjs.com/package/@tickparse/charts)
[![CI](https://img.shields.io/github/actions/workflow/status/tickparse/charts/ci.yml?branch=main&logo=github&label=CI)](https://github.com/tickparse/charts/actions/workflows/ci.yml)
[![TypeScript types](https://img.shields.io/npm/types/@tickparse/charts?logo=typescript&logoColor=white)](https://www.npmjs.com/package/@tickparse/charts)
[![License: AGPL-3.0-only](https://img.shields.io/npm/l/@tickparse/charts?color=blue)](LICENSE)
[![Engine: Rust + WebAssembly](https://img.shields.io/badge/engine-Rust%20%2B%20WebAssembly-dea584?logo=rust)](docs/architecture.md)
[![Renderers: WebGPU, Canvas2D, GPUI](https://img.shields.io/badge/renderers-WebGPU%20%7C%20Canvas2D%20%7C%20GPUI-5b5bd6)](docs/architecture.md)

Tickparse Charts is the Rust chart engine for [Tickparse](https://tickparse.com) and browser
hosts. One deterministic chart model powers WebGPU, Canvas2D, GPUI, and native rendering.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/engine_showcase_dark.png">
  <source media="(prefers-color-scheme: light)" srcset="docs/assets/engine_showcase_light.png">
  <img alt="Tickparse Charts showing a footprint chart with volume, a volume profile, a candlestick chart, and an area chart in one workspace" src="docs/assets/engine_showcase_dark.png">
</picture>

The project includes professional chart interactions, drawings, technical indicators, multiple panes and scales, custom series, primitives, shared-memory market-data input, and backend parity tooling.

## Rust crates

Rust hosts depend on the `charts_*` crates from this repository through Git or path
dependencies; they are not published to crates.io. `charts_engine` owns chart state,
interactions, drawings, indicators, and frame construction, and hosts pair it with a renderer such
as `charts_render_wgpu` or `charts_native` (see [Repository layout](#repository-layout)).

## Studies and order flow

The engine ships 25 built-in studies: SMA, EMA, Volume (defaulting to a dedicated separate pane),
RSI, MACD, Bollinger Bands, ATR, session VWAP, Stochastic, ADX, WMA, RMA, HMA, DEMA, TEMA, VWMA,
Supertrend, Ichimoku, OBV, MFI, CCI, Williams %R, ROC, Donchian channels and Keltner channels, plus
the Volume Profile family. They share an engine-owned binding, typed schema, incremental
calculation, rendering, and layout persistence path; `financial_capabilities().studies` lists the
kinds. Other studies (session and structure levels, cumulative delta, big trades, depth and so on)
are written as a platform script or a custom study on the platform side. Saved layouts that
reference a kind the engine does not know still import: those studies are skipped and reported in
`skipped_indicators`. See the indicator sections of [architecture.md](docs/architecture.md).

Rust hosts can register typed custom studies with `ChartEngine::register_custom_study` and bind
them with `add_custom_study`. The browser chart exposes `register_custom_study`,
`add_custom_study` and `subscribe_custom_study_fault` in TypeScript (main-thread charts only).
The engine owns scheduling, output validation, styles and persistence; callbacks supply the
calculation. A separate external-study path accepts values calculated by the host.

The shared trade stream supports footprint series. Rules, options and snapshot semantics are in
[footprint.md](docs/footprint.md).

## Browser package

The browser SDK is published to the public npm registry as
[`@tickparse/charts`](https://www.npmjs.com/package/@tickparse/charts). No
registry configuration or token is needed:

```sh
npm install @tickparse/charts
```

The package contains two builds with the same API. The standard build is the root entry and
`/react`. The complete build adds chart families whose size does not fit the standard build's
budget (statistics such as violin, hexbin and contour; gauge, chord, network, tree, dendrogram,
circle packing, icicle, Venn and word cloud; choropleth, bubble and flow maps from host-supplied
GeoJSON or TopoJSON; 3D bar, scatter, line and surface charts); import it from `/complete` or `/complete/react`
instead:

```ts
import { create_chart, build_variant } from "@tickparse/charts/complete";
// React: import { Chart } from "@tickparse/charts/complete/react";

const chart = await create_chart(container, { autoSize: true });
console.log(build_variant()); // "complete"
```

Families that both builds contain behave identically. Creating a complete-only family through the
standard build throws an `ChartError` with code `complete_build_required` that names the
`/complete` entry. Use one build per page, because each build loads its own WebAssembly module.

Releases are published to npm with provenance from `publish.yml` via a matching `v<version>` tag or
manual `workflow_dispatch` once `CI` passes. Versions follow SemVer: before 1.0.0 a breaking change
raises the minor version (`0.1.x` -> `0.2.0`). See [docs/versioning.md](docs/versioning.md) for the
full rules.

Create a chart with the asynchronous snake_case API:

```ts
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

Every function and handle method has a snake_case name only; the camelCase aliases such as
`createChart` and `setData` were removed in 0.2.0. Options and data fields keep their documented
names. [docs/upgrading.md](docs/upgrading.md) lists every removed name and its replacement.

Financial and general series can share one chart lifecycle while occupying panes with compatible
coordinate domains:

```ts
const summary = chart.add_pane({
  preserve_empty: true,
  horizontal_domain: { type: "category", scale: "band" },
});
const pane = summary.pane_index();
chart.add_axis({ id: "month", pane, dimension: "x", scale: "band" });
chart.add_axis({ id: "revenue", pane, dimension: "y", scale: "linear" });
const revenue = chart.add_series("column", {
  pane, x_axis_id: "month", y_axis_id: "revenue", title: "Revenue",
});
revenue.set_data([{ id: "jan", x: "Jan", y: 42 }, { id: "feb", x: "Feb", y: 57 }]);

// Both panes render through the same engine and chart.render() lifecycle.
chart.render();
```

General-only charts can select their first pane at construction time. This creates no temporary
financial pane or hidden financial series:

```ts
const chart = await create_chart(container, {
  autoSize: true,
  initialPane: { horizontal_domain: { type: "category", scale: "band" } },
});
chart.add_axis({ id: "month", pane: 0, dimension: "x", scale: "band" });
chart.add_axis({ id: "revenue", pane: 0, dimension: "y", scale: "linear" });
const revenue = chart.add_series("column", {
  pane: 0, x_axis_id: "month", y_axis_id: "revenue",
});
revenue.set_data([{ id: "jan", x: "Jan", y: 42 }]);
```

The supported Cartesian API and proposed later families are separated in
[`docs/general_charts_api.md`](docs/general_charts_api.md). The versioned 17-row competitive status
matrix lives at `examples/web_demo/fixtures/g1/recharts_3_10_1/matrix.json`.

The same engine is available as an optional React authoring layer. Install React in applications that
use it, then import the adapter from the package subpath; framework-neutral applications do not load
or depend on React:

```sh
npm install @tickparse/charts react
```

```tsx
import { FinancialSeries, GeneralPane, Chart } from "@tickparse/charts/react";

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

The adapter creates the ordinary imperative chart once, reconciles data/configuration onto retained
engine handles, and calls the same `chart.remove()` lifecycle on unmount. Its module is safe to import
during SSR because chart creation and DOM access begin only after the component mounts. Complete
framework-neutral and React combined examples live in `examples/all_in_one/`.
The [general chart authoring guide](docs/general_authoring.md) covers composable declarations,
general-only first-pane setup, controlled brushing, and Recharts migration mappings.

To inspect the native GPUI rendering of the Cartesian, statistical, polar, and layout families, run from the repository root:

    cargo run -p charts_render_gpui --features gpui-backend --example gpui_general_gallery

The optimized WASM binary is shipped beside the ESM entry and resolves there automatically. Bundlers
that require an explicit asset URL may import `@tickparse/charts/wasm` (or their normal URL-loader
form of that export) and pass the resulting URL to `init_wasm()` before creating a chart; no `pkg/`,
`crates/`, demo, or repository path is part of the consumer contract.

Numeric times are finite whole UTC seconds in the exact inclusive range
`-62167219200..253402300799` (years 0000..9999). The engine never auto-converts numeric timestamps;
rejections include a likely milliseconds, microseconds, or nanoseconds hint when applicable.
Direct set/update batches reject atomically on any invalid timestamp, and invalid single updates
leave existing data unchanged. Inspect `series.last_ingestion_diagnostics()` for the reason.

## Advanced chart features

The advanced financial series are first-class Rust-engine series. Their data, autoscale projection,
geometry, lifecycle, and rendering are shared by every backend; the browser package only translates
public data and options at the WASM boundary:

```ts
import { create_volume_profile } from "@tickparse/charts";

const heatmap = chart.add_series("heatmap", {
  cell_border_width: 1,
  cell_border_color: "rgba(255,255,255,.08)",
  cell_shader: (amount) => `rgba(80,0,255,${Math.min(1, amount / 100)})`,
});
heatmap.set_data(heatmap_data);

const profile = create_volume_profile(candles, {
  time: 1735689600,
  profile: [{ price: 100, vol: 12 }, { price: 101, vol: 28 }],
  width: 10, // time-scale bar slots
});
// profile.set_data(next_time_anchored_profile); profile.detach();
```

The engine-owned feature set includes brushable area, grouped bars, heatmap, HLC area,
pretty histogram, shaded background, stacked area,
stacked bars, and box-and-whisker series. Primitive helpers include accessibility, anchored text,
official ±10% price bands, delta and ordinary tooltips, highlighted-bar
crosshair, image watermark, overlay price scale, partial price line, rectangle/trend/vertical
drawings, session highlighting, volume profile, and user-defined price lines.

Heatmap-around-line and shaded-background examples are composed beneath a normal line series.

Features that the engine already owns—drawings (including Long Position and Short Position tools, the price range, date range, and date-and-price range measuring tools, and the Shift-click quick measure), bands, price lines, overlay scales, partial-last-price
lines, session shading, highlighted bar slots, and time-anchored volume profiles—are thin helpers
over those engine APIs. Accessibility is enabled by default; `chart.accessibility()` returns its
singleton controller and `enable_accessibility(chart, options)` configures the same instance for
compatibility. Keyboard/ARIA nodes and announcements remain browser DOM chrome, while bounded data
queries, focus geometry, drawing edits, and rendering primitives use the shared engine. Streaming
market updates are silent unless `announce_data_updates` is enabled. Every returned feature handle
with `detach()` releases its engine and host state.

Browser input uses Pointer Events for mouse and pen, plus cancellable Touch Events for dynamic
page-scroll arbitration. The engine owns the bounded gesture state, 5 px drag threshold,
fixed-start-centroid cumulative pinch behavior, primary-touch continuation, cancellation, and
device-aware hit tolerances. Wheel policy is configurable with
`wheel_behavior: "auto" | "pan" | "zoom"`; informed by measured behavior from the pinned public
reference fixture, auto zooms time from
vertical deltas and pans time from horizontal deltas independently on the pane or either axis, with
no Ctrl/Shift special case. The explicit `pan` and `zoom` values retain engine extension routing.

## Trading and order management

Trading objects are a separate first-party engine domain. The application supplies authoritative
positions, working orders, bracket/OCO relationships, executions, and instrument metadata; the engine
owns their deterministic visualization, native axis labels, hit testing, risk/reward regions, and
local interaction previews. A drag never rewrites confirmed broker state. Instant mode emits one
typed, broker-neutral intent on release; manual mode holds the preview behind inline Confirm and
Discard controls. The host reconciles a confirmed preview with an accepted state update or rejects
it explicitly. Risk/reward fills belong only to active previews, never confirmed orders.

```ts
const trading = chart.trading();
trading.set_confirmation_mode("manual"); // Optional; the default is "instant".
trading.apply_snapshot({
  instrument: { tick_size: 0.25, price_precision: 2, point_value: 50, currency: "USD" },
  positions: [{ id: "position-1", side: "long", average_price: 5230, quantity: 2 }],
  orders: [{
    id: "target-1", side: "sell", kind: "limit", role: "take_profit", status: "working",
    price: 5240, quantity: 2, position_id: "position-1", oco_group_id: "bracket-1", revision: 4,
  }],
});

trading.subscribe_intents(async (intent) => {
  const accepted = await route_to_broker(intent);
  trading.resolve_intent(intent.sequence, accepted);
  // On acceptance, push the resulting authoritative order/position update through this API.
});

// Convert a completed Long/Short Position drawing into one atomic bracket request. Quantity is
// deliberately host-owned; the intent carries the drawing's tick-snapped entry, TP, and SL.
const plan = chart.selected_drawing();
if (plan && (plan.kind() === "long_position" || plan.kind() === "short_position")) {
  trading.place_bracket_order(plan.id, quantity_from_host);
}
```

Live trading objects, previews, and intent queues are chart-local runtime state and are deliberately
excluded from `chart.export_state()`.

`chart.export_drawings()` and `chart.import_drawings(doc)` save and restore every drawing apart
from chart state; import replaces all drawings and clears drawing undo, so restore panes and
indicators first ([drawings documents](docs/public_api.md#drawings-documents)).
`chart.show_date_label(time)` points a date and time label at the bar containing `time`
([date label](docs/public_api.md#date-label-on-a-bar)). Keyboard shortcuts come from an engine
table that `shortcuts()`, `set_shortcut`, `disable_shortcut` and `reset_shortcuts` configure
([keyboard shortcuts](docs/public_api.md#keyboard-shortcuts)).

Give the container an explicit size; the chart canvases fill it.

Import the portable design system once in browser hosts:

```ts
import "@tickparse/charts/design.css";
```

Dark is the default, both for the stylesheet and for the chart. For light mode, set
`data-theme="light"` on the root (`<html>`) element and create the chart with `theme: "light"` (or
call `chart.apply_options({ theme: "light" })`). The stylesheet no longer reads `class="dark"` or
`data-theme="dark"`. Host chrome and chart labels default to the system UI font stack. Chart font
remains an explicit layout option so a host webfont cannot shift financial labels until the host
sets it.
Chart defaults use the same semantic roles directly: foreground for axes and value text. Crosshair
labels sit on `#2e2d2d` in the dark theme and `#111010` in the light theme. Crosshair lines are
dashed by default and use `--border-default` flattened on the pane (`#292828` in dark, `#dbdbdb`
in light).

## Repository layout

- `crates/charts_core` — validated data, scales, options, formatting, and shared math.
- `crates/charts_indicators` — platform-free indicator calculations.
- `crates/charts_engine` — chart state, interactions, drawings, panes, and frame construction.
- `crates/charts_render` — backend-neutral primitives and the ordered draw list.
- `crates/charts_render_wgpu` — WebGPU executor.
- `crates/charts_render_gpui` — GPUI executor.
- `crates/charts_wasm` — browser and WebAssembly boundary.
- `crates/charts_native` — deterministic native rendering and performance verification.
- `packages/charts` — TypeScript browser package.
- `examples/web_demo` — browser integration and parity test host; it is not a published package.
- `docs` — architecture, public API, domain-model, and contribution documentation.
- `plan` — active and proposed product plans.

See [architecture.md](docs/architecture.md) for ownership, data flow, and backend boundaries.
See [public_api.md](docs/public_api.md) for supported/experimental surfaces, persistence, errors, and
version policy.

## Development

Prerequisites: rustup (it installs the Rust toolchain pinned in `rust-toolchain.toml`, including the `wasm32-unknown-unknown` target), `wasm-pack`, and Bun 1.5.

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy -p charts_wasm --target wasm32-unknown-unknown -- -D warnings
cargo test --workspace
cargo run -p charts_native --example perf_gate --release

cd packages/charts
bun install --frozen-lockfile
bun run lint
bun run build
bun run typecheck
bun run check:api
bun run check:release-gates
bun run test:pack

cd ../../examples/web_demo
bun install --frozen-lockfile
bun run build
bunx playwright test --project=chromium

cd ../..
cargo test -p charts_render_gpui --features gpui-backend --all-targets
cargo run -p charts_render_gpui --features gpui-backend --example pixel_parity
```

The complete verification gates are documented in [AGENTS.md](AGENTS.md) and enforced by CI.

## Performance evidence

Reproducible release-package benchmarks live in [`benchmarks/`](benchmarks/README.md). The harness records deterministic workloads, raw samples, statistical summaries, build and machine provenance, capability limits, package sizes, browser CPU/GPU timing, memory, lifecycle, scaling, and soak behavior. Shared CI results are diagnostics; only clean runs from the controlled benchmark environment may produce public claims or release baselines.

## License

Tickparse Charts is dual-licensed:

- **Open source:** the [GNU Affero General Public License v3.0](LICENSE) (`AGPL-3.0-only`) with
  the additional section 7 terms in [NOTICE](NOTICE). Open-source projects that publish their
  complete source under the AGPL may use Tickparse Charts free of charge.
- **Commercial:** closed-source, proprietary, white-label, OEM, and embedded products need an
  Tickparse Charts Commercial License. Contact
  [sales@tickparse.com](mailto:sales@tickparse.com).

Shipping the package in a web page or app conveys it to your users, so the AGPL then requires
releasing the complete source of the combined application. The NOTICE terms also require keeping
the copyright notices, the browser-console license notice, the bottom-left Tickparse logo
link on each chart that has a financial pane (general-only charts carry no logo), and the provenance notice in the shaders and WebAssembly module. Commercial
licensees hide the console notice and the logo with the `licenseKey` chart option. Contributions are accepted under the agreement in
[CONTRIBUTING.md](CONTRIBUTING.md).

## Independent development and third-party references

Tickparse Charts is independently designed and implemented. Public documentation, public examples,
and observed behavior from established charting products are used to learn common user expectations
and to build development-only compatibility comparisons. Those references do not share Tickparse Charts's
engine, rendering, or state-management implementation.

Development tests use Lightweight Charts as a pinned Apache-2.0 dependency through its public API.
That dependency is not included in the published `@tickparse/charts` package. TradingView and
Lightweight Charts are trademarks of their respective owners; Tickparse Charts is not affiliated with
or endorsed by TradingView.
