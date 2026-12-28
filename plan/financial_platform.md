# Tickparse Charts Financial Platform Program (E01–E10 & P2)

Active delivery plan for live market data, replay, SDK lifecycle contracts, professional studies,
comparison scales, drawing synchronization, and financial presentation modes in Tickparse Charts.

This plan complements the closed general-chart program ([plan.md](plan.md)) and shares one
`ChartEngine`, one ordered frame contract, and the architectural rules in
[architecture.md](../docs/architecture.md) and [AGENTS.md](../AGENTS.md).

## Status at a glance

Updated 2026-12-26. E01–E10 are complete. Only the optional P2 work remains, and none is
selected.

### Maintainer decisions recorded

- Wave 1 and Wave 2 native studies in E07 ship in the **standard** build,
  implemented compactly in `charts_indicators` / `charts_engine` so `@tickparse/charts` stays
  within the policy-v7 WASM package-size ceilings.
- 2026-12-25: from E07.20 on, the standard WASM Brotli ceiling is the policy-v8 value in
  [`benchmarks/budgets.json`](../benchmarks/budgets.json), 1,370,000 bytes, replacing v7's
  1,317,000. Earlier rows keep their v7 figures. All IANA time zones stay.

| Milestone | Priority | Scope | Status | Notes |
| --- | --- | --- | --- | --- |
| E01 | P0 | Efficient historical merge and correction | **Complete** | Bulk `merge_history` / `merge_history_typed` (and camelCase aliases), half-open `[start, end)` replacement/deletion, single-reindex `DataLayer::merge_history` + split-timeline fix, sub-pixel-preserving `TimeScaleCore::update_timeline`, drawing/selection/crosshair rebasing, Target U perf gate, SDK example & Playwright E2E |
| E02 | P0 | Consistent related series and study invalidation | **Complete** | Atomic multi-series `commit_series_patches` / `chart.commit_data` & monotonic `data_revision()`, unified single-pass invalidation across studies/MTF/resampled/profiles/TPO/HA/synthetics (`merge_synthetic_bar_source`), prepend-at-capacity + replay `max_points` + coupled OHLCV retention floor alignment & eviction bounds (`last_eviction`), SDK recipe & Playwright E2E |
| E03 | P0 | Exchange sessions and calendar aggregation | **Complete** | Extended `ResampleBoundary` (`trading_date`, `SessionSegment`: regular/pre/post/overnight/auction) + `SessionFilter` across intraday/day/week/month `configure_resampled_series`, `SessionGapPolicy` (`omit`/`whitespace`/`carry_forward`) + `classify_session_timestamp`, effective `start_time`/`end_time` + `is_gap`/`is_partial` on `ResampledBar`, calendar-aligned & UTC `add_mtf_indicator` (`MtfConfig`, `ConfirmedOnly` vs. causal developing `Include`, `mtf_indicator_bars`, V3 persistence), filtered volume profiles/TPO & session/calendar-reset `periodic_vwap`, DST/holiday/lunch/overnight/24-7/display-TZ tests, SDK recipe & Playwright E2E |
| E04 | P0 | Price increments and formatting | **Complete** | Unified formatter precedence & raw feed survival across ticks/crosshair/markers/drawings/trading/alerts/exports, shared rational `PriceIncrement`/`TickRounding`, exact `u128` decimal & `FractionalFormatter` slash/quote display (1/32, 1/64, 1/128, 1/8), bounded price-dependent `TickTable` with cross-tier stepping & boundary tie handling, `quantize_price`/`step_price`/`format_price_label`/`parse_price`, drift-free drawing/trading snapping & repeated dragging parity, SDK recipe, Rust & Playwright E2E |
| E05 | P0 | Replay correctness | **Complete** | Cutoff isolation across readouts/autoscale/studies/profiles/drawings/synthetics/screenshots, cutoff-aware read path, dual-calendar & spike-leakage verification |
| E06 | P0 | SDK contract and lifecycle | **Complete** | Discoverable study/transform catalogs, structured errors, disposal/leak tracking, separate Canvas2D/WebGPU verification & telemetry |
| E07 | P1 | Native study catalog and binding lifecycle | **Complete** | Standard build; rich catalog metadata, parameter updates/remapping, Wave 1 (7) + Wave 2 (15) studies, study-on-study & cycle rejection, formula/tolerance docs |
| E08 | P1 | Comparison and scale semantics | **Complete** | Multi-instrument alignment (exact/gap/carry-forward), raw/percentage/indexed-to-100 anchors, baselines, log nonpositive handling, 24/7 vs. equity |
| E09 | P1 | Drawing identity, edits and synchronization | **Complete** | Persistent IDs/restore mapping, unified committed change events separate from drag previews, prepend/interval/sync/migration tests |
| E10 | P1 | Additional financial presentation modes | **Complete** | HLC, high-low and column modes need no new type; hollow candles with previous-close color; marker ids; optional host event lane |
| P2 | P2 | Optional specialist work | **Optional** | Trade-driven financial range bars, volume-width candles, non-time transform gap fixtures, measured footprint/TPO bottlenecks |

## Delivery rules

E01–E10 are milestones. Each row in the delivery tables below is a separate batch. E01–E03
retain their completed history. Resume the **first unfinished row** in the earliest open milestone.
Work in table order, finish P0 before P1, and keep P2 optional. The original requirements below
each delivery table remain the acceptance criteria for the whole milestone.

- Follow [AGENTS.md](../AGENTS.md#work-cadence) for every change. Budget **at most 1,500 added
  plus deleted lines** across the entire batch, including tests, bindings, examples, docs, and
  review fixes. Size each row before coding. If needed, replace it with smaller ordered rows
  such as `E04.2a` and `E04.2b`, preserving scope, dependencies, and acceptance evidence.
- Deliver one working outcome through all affected layers. Verify existing behavior before adding
  code. Ship each new capability with Rust tests, WASM bindings, TypeScript declarations, structured
  errors, a runnable SDK example, and a statement of which builds support it.
- Use focused checks during development. Review the entire staged change separately, then run the
  required [verification gates](../AGENTS.md#verification-and-delivery), including applicable
  Playwright and GPUI checks. Fix, review again, and reverify any changed candidate before commit.
- Update the row and milestone status in the same commit as the work. Keep
  [architecture.md](../docs/architecture.md) synchronized with any changed claims. Record review
  and verification evidence in that commit. A **Complete** row takes effect only after the reviewed
  commit is pushed and its SHA is verified on the remote. Stop on any unresolved finding, failed
  or missing required check, or unverified push. Never advance early.
- Use **Pending**, **In progress**, **Blocked**, or **Complete** for active batches. Mark the
  milestone **In progress** with its first batch and update the next-batch pointer above.
  Mark it **Complete** only after all rows, acceptance criteria, and required manual evidence pass.
  For conditional work, record the evidence supporting a decision to keep existing behavior.

---

## P0 · Live data and replay

### E01 · Efficient historical merge and correction — extend

- [x] Expose a bulk history operation for object rows and typed columns. Support prepend, timestamp upsert, and replacement of a half-open interval including deletion. Use UTC seconds for OHLCV. Keep the existing append and replace-last fast path.
- [x] Validate column lengths and range bounds before mutation. Define duplicate handling consistently with existing last-wins ingestion. Distinguish omitted rows, explicit whitespace and deletion. Return changed bounds, counts and diagnostics.
- [x] Merge sorted batches and reindex the shared timeline once per transaction. Preserve the visible timestamp and pixel offset when the user is reading older data. Respect follow-latest mode. Anchor drawings, selection and crosshair to the correct underlying bars.
- [x] Verify with 50,000 loaded rows, 5,000 older rows, overlapping duplicates, an interior correction, removal and an invalid batch. Compare final data to a clean sorted reload. Measure reindex count, elapsed time and memory against full replacement. Repeat on a split timeline with missing bars.

Why this matters — `update_typed` already supports historical insertion. Its documentation describes a shared-axis reindex per older row. A page of history needs a bulk path. Full replacement remains a valid fallback.

### E02 · Consistent related series and study invalidation — verify and extend

- [x] Provide a single coherent commit for price, volume and any dependent calculations. Validate all source patches first. Publish one consistent revision before notifying observers or rendering. Reject malformed patches without partial writes.
- [x] Recompute affected studies, higher-timeframe buckets, volume profiles, Heikin Ashi and synthetic projections. Include recursive state such as EMA and ATR. Rebuild from a safe checkpoint or full history when required.
- [x] Verify `max_points` under prepend, historical correction, live appends, replay and repeated eviction. Define what happens when the user loads history at capacity. Keep coupled OHLCV timestamps aligned. Report eviction bounds so the adapter can reconcile its cache.
- [x] Test price-only, volume-only and joint corrections. Compare all outputs with a clean rebuild under the same retention and warm-up policy. No callback should observe new price with stale volume. Repeated load and eviction must bound retained elements.

### E03 · Exchange sessions and calendar aggregation — extend existing boundaries

- [x] Reuse `resample_boundary` and `configure_resampled_series`. Accept host-resolved trading windows with session identity, trading date and segment type. Cover split sessions, auctions if enabled, weekends, overnight activity, early closes and regular versus extended hours.
- [x] Use the same boundaries for intraday alignment, daily/weekly/monthly bars, session resets, gap handling, volume profiles, VWAP and higher-timeframe studies. Distinguish a closed exchange from absent data during an open session. Expose the effective bucket start and close time.
- [x] Retain UTC-aligned fixed intervals. Add calendar-aligned MTF calculations where `add_mtf_indicator` currently accepts seconds. Define partial-bar policy. In confirmed mode, expose higher-timeframe results only after the bucket closes.
- [x] Test a 24/7 market, New York across both DST transitions, a holiday and early close, a lunch break, and an overnight future assigned to the following trading day. Changing the display zone must leave aggregation unchanged.

The host supplies exchange calendars and corrections. The engine consumes deterministic boundaries. Session shading via `set_session_zones` alone does not define a trading calendar.

### E04 · Price increments and formatting — verify first

| Batch | Status | Deliverable and verification |
| --- | --- | --- |
| E04.1 | Complete | Trace existing formatters across ticks, crosshair, markers, drawings and exports. Prove raw feed values survive display changes. |
| E04.2a | Complete | Implement shared rational `PriceIncrement`, `TickRounding`, exact `u128` `PriceFormatter`, and internal drawing/trading/alert/log-scale quantization in `charts_core` and `charts_engine`. |
| E04.2b | Complete | Expose rational `increment`, `rounding`, and `quantize_price` across `charts_engine`, `charts_wasm`, and `@tickparse/charts` with atomic validation, SDK recipe, and Rust/Playwright E2E tests. |
| E04.3 | Complete | Support fractional display and consumer labels using the shared path. Round-trip 1/32 and 1/64. |
| E04.4 | Complete | Apply price-dependent tick tables. Test both directions and ties at tier boundaries. |
| E04.5 | Complete | Verify snapping and repeated dragging against the same rules. Compare labels and numeric exports for drift. |

**Acceptance criteria**

- Exercise existing `price_format`, `min_move`, precision and custom formatters through axis ticks, crosshair, markers, drawings, snapping and exported numeric values. Preserve raw feed prices.
- Where missing, support fractional display, rational increments and price-dependent tick tables. Define rounding at half ticks and tier boundaries. Expose a shared quantization and formatting path for consumer labels.
- Test 0.01, 0.05, 0.25, 1/32, 1/64, 0.00000001, negative prices and a tick-table transition. Verify round trips and no accumulating drag drift.

### E05 · Replay correctness — verify first

For each affected projection, use the same forward, rewind, repeat and live-exit sequence. Compare with a fresh chart limited to the same data and include a large future spike.

| Batch | Status | Deliverable and verification |
| --- | --- | --- |
| E05.1 | Complete | Verified cutoff-aware ordinary `data()` and indexed reads alongside explicit `raw_history()` in both builds. Rust and Chromium fixtures cover seconds vs microseconds, sparse stepping, partial trade bars, weekend closure, missing bars and live exit. |
| E05.2 | Complete | Chromium compares latest, exact and future snapshots, visible and global readouts and autoscale coordinates with fresh charts through seeks, a future spike correction, an append, reveal and live exit. |
| E05.3 | Complete | Chromium compares EMA, calendar resampling, confirmed calendar SMA and developing UTC SMA including bucket metadata against fresh prefixes through seeks, hidden and visible corrections and live exit. |
| E05.4 | Complete | Verified TPO, periodic volume, fixed and anchored profile drawings and anchored VWAP against fresh charts, including a future anchor revealed on live exit. |
| E05.5 | Complete | Compared displayed OHLC and source-time metadata with fresh prefixes for fixed and ATR Renko, Line Break, Kagi and Point and Figure across seeks, repeated steps and live exit. |
| E05.6 | Complete | Fixed retained future axis widths on replay entry and rewind. Compared 20 PNGs with fresh prefixes across 24/7 and US equity calendars, light and narrow dark layouts, and checked keyboard End against Lightweight Charts 5.2.1 prefix times. |

**Acceptance criteria**

- Reuse the existing replay clock and stepping APIs. Document seconds for OHLC rows and microseconds for replay clocks. Ensure the visible projection consistently obeys the cutoff across chart readouts, autoscaling, indicators, profiles, drawings derived from data, synthetic bars and screenshots.
- Define partial bars, closed sessions and missing bars. Provide a cutoff-aware read path distinct from raw history access. Ensure late live updates cannot change the replay view until applicable.
- Seek forward, rewind, repeat, then exit to live. Compare each projection against a fresh chart limited to the same data. Add a huge future spike to expose leakage. Exercise two instruments with different calendars using one host timestamp.

### E06 · SDK contract and lifecycle — verify first

| Batch | Status | Deliverable and verification |
| --- | --- | --- |
| E06.1 | Complete | `financial_capabilities()` reports `build_variant()`, native study names and synthetic transform tags from the loaded engine. Verified both installed entries, pre-init errors, schemas and transform creation. |
| E06.2 | Complete | Reject malformed replay clocks and steps and prevent oversized series and replay stream IDs from wrapping. Verified nine SDK errors against exported state, raw and visible rows, clocks, revision and events. |
| E06.3 | Complete | Retire the source and dependent handles before callbacks, reject stale reads and new subscriptions, and ignore foreign removals. Verified selection cancellation, playback exit and unsubscribe. |
| E06.4a | Complete | Unmounted React while GPU adapter acquisition was pending. Late startup removed all four canvases and host children without a ready callback or page error. |
| E06.4b | Complete | Released retained crosshair and study callbacks. Eight cycles per backend track live SDK and WASM handles, listeners, GPU buffers and textures separately from reserved WASM bytes. |
| E06.5 | Complete | Verified explicit Canvas2D and simulated adapter failure on the actual Canvas2D executor. Recorded median and p95 update plus render time after DPR 1 to 2 resize and touch pan in the financial SDK fixture. |
| E06.6 | Complete | Verified WebGPU rendering and simulated device loss, continued Canvas2D operation and WebGPU reacquisition by a new chart. Fixed keyboard focus after the visible range shifts. |

**E06 measurements · 2026-12-24**

[Chromium SDK fixtures](../examples/web_demo/tests/financial_sdk.spec.mjs) on Windows,
i7-13700K, Chromium 156.0.8078.4, standard build. Each chart held 2,048 candles and EMA(20).
After resize from 320×200 at DPR 1 to 640×360 at DPR 2 and a touch pan, the test reset the
visible range to indices 1800–2047. Times cover the synchronous tip update and render call
for 50 frames after five warm-ups. GPU completion and display latency are outside this timer.

| Requested path | Actual renderer | Median ms | p95 ms | Dropped frames | Reserved WASM bytes |
| --- | --- | ---: | ---: | ---: | ---: |
| Explicit Canvas2D | Canvas2D | 0.545 | 0.730 | 0 | 3,473,408 |
| Forced adapter failure | Canvas2D | 0.520 | 0.660 | 0 | 3,473,408 |
| Automatic with software adapter | WebGPU (SwiftShader) | 0.943 | 1.285 | 0 | 4,259,840 |

After one warm-up and eight disposal cycles per backend with 512 candles and EMA(10),
collection left zero of eight tracked WASM wrappers, eight source handles and 32 listeners
reachable even while retaining the removed chart objects. All eight charts became collectible
after release. WebGPU retained zero of 96 buffer and eight texture wrappers. Reserved WASM
memory stayed at 3,342,336 bytes on both paths. These counts measure reachable objects,
excluding warmed shared resources and physical device memory.

The narrow dark and light captures cover the transition to Canvas2D and a billion-price
label. Keyboard End and Left reached the final and preceding bars. The updated last candle
matched Lightweight Charts 5.2.1.

`bun benchmarks/benchmark.mjs size` with Bun 1.5 and `CARGO_PROFILE_RELEASE_STRIP=debuginfo`
compared the E06 closing build with E05 (`cd89f5de`). The packed archive grew by 1,042 bytes.
The current two-build [policy v8](../benchmarks/budgets.json) passed. The standard WASM
also meets the earlier v7 Brotli ceiling of 1,317,000 bytes.

| Brotli bytes | E05 | E06 | Change |
| --- | ---: | ---: | ---: |
| Standard JavaScript | 80,316 | 80,569 | +253 |
| Standard WASM | 1,315,443 | 1,316,494 | +1,051 |
| Complete JavaScript | 80,344 | 80,638 | +294 |
| Complete WASM | 1,481,393 | 1,481,993 | +600 |

**Acceptance criteria**

- For every new capability ship Rust tests, WASM bindings, TypeScript declarations, a runnable SDK example and structured errors. Identify standard versus complete availability. Reuse `build_variant()` and expose discoverable supported studies and transforms where missing.
- Verify rejected operations leave chart state intact. Remove a source, cancel replay, destroy during startup and repeat chart creation/disposal. Track handles, listeners, GPU resources and live allocations separately from reserved WASM memory.
- Verify Canvas2D and WebGPU separately, reporting the actual backend. Include fallback, resize, high DPI, touch, device loss and recovery. Publish workload, device, median and tail latency, retained counts and compressed build-size deltas.

---

## P1 · Professional analysis

### E07 · Native study catalog and binding lifecycle — extend

Each study row delivers one working standard-build study, including its catalog entry, binding lifecycle, formula conventions, numerical tolerances, independent reference vectors and every update mode listed below. Check policy-v7 package ceilings on each delivery. Finish Wave 1 before Wave 2.

| Batch | Status | Deliverable and verification |
| --- | --- | --- |
| E07.1 | Complete | Versioned native metadata on the existing schema. Verify SMA, EMA and Volume plot order, placement and first valid bars against callable SDK outputs. Standard WASM 5,309,611 raw and 1,316,170 Brotli bytes fit v7. |
| E07.2 | Complete | SDK creation by kind, inspection and tracked removal by binding. Two EMAs on one source remain independent. Shared WASM creation path fits v7 at 5,308,730 raw and 1,316,651 Brotli bytes. |
| E07.3 | Complete | In-place period and Volume averaging edits preserve handles, styles, visibility and host titles. Verify dependent recalculation, MTF titles, V3 restore and v7 standard WASM (5,309,234 raw and 1,316,473 Brotli bytes). |
| E07.4 | Complete | Verify chained corrections, cycle rejection before installation and cascading removal. Restore Volume with a shared scalar input. Standard WASM 5,309,064 raw and 1,316,248 Brotli bytes fit v7. |
| E07.5 | Complete | Two bindings of one custom study verify independent visibility, one fault after a partial write, cleared dependent values, and removal by secondary output. Existing API and runtime pass unchanged. Standard WASM remains within v7 at 5,309,064 raw and 1,316,248 Brotli bytes. |
| E07.6a | Complete | Shared typed V1–V3 pane and drawing export preserves the multi-pane fixture and SDK drawing document. Standard WASM fell from 5,309,064 to 5,267,301 raw and 1,316,248 to 1,306,723 Brotli bytes. |
| E07.6b | Complete | Wave 1 · Wilder RSI with 30/70 guides, independent vectors, gap and repair coverage, SDK lifecycle, replay, restore and Target Q. Standard WASM 5,272,476 raw and 1,307,651 Brotli bytes fit v7. |
| E07.7 | Complete | Wave 1 · MACD with signal and momentum histogram, independent vectors, three-period edits, gap and repair coverage, replay, restore and Target Q. Standard WASM 5,280,523 raw and 1,309,575 Brotli bytes fit v7. |
| E07.8 | Complete | Wave 1 · Bollinger Bands with centered population variance, independent vectors, fractional deviation edits, gap and repair tests, MTF defaults, replay, restore and Target Q. Standard WASM 5,284,964 raw and 1,310,646 Brotli bytes fit v7. |
| E07.9 | Complete | Wave 1 · Wilder ATR shared with Renko. Verified gap vectors, prior-price selection, correction, replay, restore and Target Q. Standard WASM 5,289,789 raw and 1,310,893 Brotli bytes fit v7. |
| E07.10a | Complete | Wave 1 · Anchored and periodic profiles share weighted VWAP and preserve small spreads on large price levels. Standard WASM 5,289,697 raw and 1,310,739 Brotli bytes fit v7. |
| E07.10b | Complete | Wave 1 · `session_vwap` with optional bands, host session windows or 00:00 UTC reset, shared `VwapState`, in-place calendar and multiplier edits, correction, replay, restore and Target Q. Multi-timeframe is rejected with a calendar. Standard WASM 5,301,899 raw and 1,314,559 Brotli bytes fit v7 with 2,441 Brotli bytes to spare. |
| E07.11a | Complete | Drawing paste, import and multi-drawing edits share the text option parser. Standard WASM fell 26,658 raw and 4,454 Brotli bytes to 5,275,241 and 1,310,105, leaving 6,895 Brotli bytes under v7. Repeat a measured reduction when a study needs more. |
| E07.11 | Complete | Stochastic has %K and %D lines in one pane with 20 and 80 guides. A flat window reads 50 and a gapped window stays blank. Hand vectors, append, correction, replay, edit and restore pass at 1e-10. Standard WASM is 5,281,757 raw and 1,310,212 Brotli bytes, leaving 6,788 Brotli bytes under v7. |
| E07.12 | Complete | Wave 1 · `adx` outputs Wilder ADX, +DI and -DI in one pane. Movement starts on the second valid bar, a zero range reads 0 and missing bars leave the state untouched. Hand vectors, append, correction, replay, edit and restore pass at 1e-10. Standard WASM is 5,286,675 raw and 1,310,808 Brotli bytes, leaving 6,192 Brotli bytes under v7. |
| E07.13 | Complete | Wave 2 · `wma` weights the oldest row 1 and the newest `period`, draws on the price pane and keeps no recursive state. A gapped window stays blank. Hand vectors, append, correction, replay, edit and restore pass at 1e-10. Standard WASM is 5,289,727 raw and 1,312,548 Brotli bytes, leaving 4,452 Brotli bytes under v7. |
| E07.14 | Complete | Wave 2 · `rma` is Wilder's SMA-seeded average on the EMA runtime, on the price pane. Missing closes are skipped. Hand vectors, append, correction, replay, edit and restore pass at 1e-10. Standard WASM is 5,292,506 raw and 1,312,064 Brotli bytes, leaving 4,936 Brotli bytes under v7. |
| E07.15 | Complete | Wave 2 · `hma` nests two bounded WMA passes on the price pane, with catalog warm-up `period + round(sqrt(period)) - 1`. Hand vectors, append, correction, replay, edit and restore pass at 1e-10. Standard WASM is 5,296,449 raw and 1,312,959 Brotli bytes, leaving 4,041 Brotli bytes under v7. |
| E07.16 | Complete | Wave 2 · `dema` is `2 x EMA - EMA(EMA)` with both layers in one checkpoint history, on the price pane. Missing closes are skipped. Hand vectors, append, correction, replay, edit and restore pass at 1e-10. Standard WASM is 5,300,150 raw and 1,313,821 Brotli bytes, leaving 3,179 Brotli bytes under v7. |
| E07.17 | Complete | Wave 2 · `tema` is `3 x EMA - 3 x EMA(EMA) + EMA(EMA(EMA))`, sharing one layered runtime with DEMA. Missing closes are skipped. Hand vectors, append, correction, replay, edit and restore pass at 1e-10. Standard WASM is 5,302,697 raw and 1,313,693 Brotli bytes, leaving 3,307 Brotli bytes under v7. |
| E07.18a | Complete | A second `wasm-opt -Oz` pass lowers standard WASM Brotli from 1,313,693 to 1,310,394 bytes (raw 5,300,945), leaving 6,606 under v7. 1M-bar load and pan benchmarks showed no regression against a single pass. |
| E07.18 | Complete | Wave 2 · `vwma` weights each window by a live volume series on the price pane. Missing or negative volume weighs nothing; a window without traded volume or with a price gap is blank. Price and volume corrections, append, replay, edit and restore pass at 1e-10. Standard WASM is 5,304,022 raw and 1,309,502 Brotli bytes, leaving 7,498 Brotli bytes under v7. |
| E07.19 | Complete | Wave 2 · `supertrend` (10, 3) draws one Wilder-ATR band line on the price pane, colored up or down and broken at each flip, including its hit area. Append, correction, replay, edit, restore, eviction-safe full replacement and MTF projection pass; reference vectors use 1e-10. Standard WASM is 5,304,631 raw and 1,313,588 Brotli bytes, leaving 3,412 Brotli bytes under v7. |
| E07.20a | Complete | Size recovery is no longer required after the ceiling moved to v8. `--low-memory-unused` was rejected: it saved 4,411 Brotli bytes but raised pan CPU time in all 8 alternating benchmark pairs. |
| E07.20b | Complete | Readouts of a displaced series (value snapshot, legend, crosshair marker and snapping, magnet, last-value chrome, comparison base) name the bar drawn at the logical slot, as `bar_offset` geometry already did. Required by Ichimoku. |
| E07.20 | Complete | Wave 2 · `ichimoku` (9, 26, 52, 26) draws Span A, Span B, Conversion, Base and Lagging on the price pane, with the spans ahead, the lagging line behind and a market-colored cloud that extends past the last bar. Append, correction, replay, parameter edit and restore pass; it is rejected as a multi-timeframe binding. Standard WASM is 5,322,951 raw and 1,314,888 Brotli bytes, leaving 55,112 under v8. |
| E07.21 | Complete | Wave 2 · `obv` totals a live volume series in its own pane: up closes add, down closes subtract, a missing close is blank and missing or negative volume counts as none. Append, price and volume corrections, replay and restore pass. Standard WASM Brotli is 1,315,232 bytes under the v8 ceiling. |
| E07.22 | Complete | Wave 2 · `mfi` (14) reads typical price and a live volume series in its own pane with 20/80 guides. Missing or negative volume counts as none; a window with a price gap or no money flow is blank. Hand vectors, append, price and volume corrections, replay, period edit and restore pass at 1e-10. Standard WASM Brotli is 1,315,472 bytes under the v8 ceiling. |
| E07.22a | Complete | `indicator_schema("mfi")` reports the 20 and 80 guides that MFI draws. |
| E07.23 | Complete | Wave 2 · `cci` (20) scales the typical price's distance from its window mean by 0.015 mean absolute deviations, in its own pane with ±100 guides. A flat window reads 0 and a gapped window is blank. Hand vectors, append, correction, replay, period edit and restore pass at 1e-10. Standard WASM is 5,332,053 raw and 1,316,109 Brotli bytes under the v8 ceiling. |
| E07.24 | Complete | Wave 2 · `williams_r` (14) places the close in the window's high-low range, from -100 to 0, in its own pane with -80 and -20 guides. A flat window reads -50 and a gapped window is blank. Hand vectors, append, correction, replay, period edit and restore pass at 1e-10. Standard WASM Brotli is 1,316,204 bytes under the v8 ceiling. |
| E07.25 | Complete | Wave 2 · `roc` (14) is the percent change of the selected source from the row `period` back, in its own pane with a zero line. A missing value or a zero base is blank. Hand vectors, append, correction, replay, period edit and restore pass at 1e-10. Standard WASM Brotli is 1,316,043 bytes under the v8 ceiling. |
| E07.26 | Complete | Wave 2 · `donchian` (20) draws the window's highest high, lowest low and their midpoint on the price pane, with the current row included. A missing high or low blanks all three lines. Hand vectors, append, correction, replay, period edit and restore pass. Standard WASM Brotli is 1,316,788 bytes under the v8 ceiling. |
| E07.27 | Complete | Wave 2 · `keltner` (20, 10, 2) draws an SMA-seeded EMA of the close with bands at a multiple of Wilder's ATR on the price pane; `atr_period` is a new parameter. A bar missing any price is skipped by both averages. Hand vectors, append, correction, replay, edits and restore pass at 1e-10. Standard WASM Brotli is 1,317,402 bytes under the v8 ceiling. |
| E07.28 | Complete | Every built-in study plus one study-on-study shares one source. Append and correction match a fresh attach; replay, hiding, V3 restore and cascading removal pass. Published the missing SMA, EMA and volume conventions. |

**Acceptance criteria**

- Extend the existing `indicator_schema`, `indicator_info`, `binding_id` and per-output styles. The published built-in `indicator_kind` union lists SMA, EMA and volume. Volume profile has its own API. Comments mentioning MACD or Bollinger do not establish callable support.
- Expose a catalog with version, category, inputs, allowed sources, constraints, defaults, output names, plot types, recommended pane, levels, warm-up and volume requirements. Support creation by kind, inspection, parameter updates and removal by binding. Preserve output handles where compatible or return explicit remapping.
- First wave — RSI, MACD with signal and histogram, Bollinger Bands, ATR, session VWAP with optional bands, stochastic and ADX with directional lines. Reuse anchored VWAP calculations where applicable.
- Second wave — WMA, RMA, HMA, DEMA, TEMA, VWMA, Supertrend, Ichimoku, OBV, MFI, CCI, Williams %R, ROC, Donchian and Keltner channels.
- Validate two EMAs on one source, study-on-study inputs, cycle rejection, multi-output ownership, source removal, independent visibility and persistence. Keep the existing custom-study API and isolate faults by binding.
- Publish formula conventions for seeding, smoothing, variance, zero denominators, whitespace, zero volume and session resets. Test independent reference vectors, append versus batch, last-bar updates, correction, replay and restore. Document numerical tolerances per study.

**E07 closure · 2026-12-25**

[Chromium SDK fixtures](../examples/web_demo/tests/financial_sdk.spec.mjs) on Windows,
i7-13700K, standard build.

- Themes and narrow layout: dark and light Canvas2D captures at 360×640 with SMA, Bollinger,
  RSI and MACD. Name labels stay legible and cover part of the plot at this width.
- Accessibility: in each pane, End announces a point, and arrow keys reach every series where
  a pane holds more than one.
- Competitor: Lightweight Charts 5.2.1 has no built-in studies. Its line series drawing the
  Tickparse SMA(14) values shows the same shape and last value. This was a visual check.
- Live updates (release perf gate, 26 study variants, 1,000,000 rows): slowest single-study
  tip append p99 0.050 ms; all attached together 0.287 ms append and 0.200 ms replace.

`bun benchmarks/benchmark.mjs size` with `CARGO_PROFILE_RELEASE_STRIP=debuginfo`, against the
E06 closing build. Standard WASM is within [policy v8](../benchmarks/budgets.json) and 402
bytes over the earlier v7 ceiling.

| Brotli bytes | E06 | E07 | Change |
| --- | ---: | ---: | ---: |
| Standard JavaScript | 80,569 | 81,159 | +590 |
| Standard WASM | 1,316,494 | 1,317,402 | +908 |
| Complete JavaScript | 80,638 | 81,153 | +515 |
| Complete WASM | 1,481,993 | 1,482,823 | +830 |

Checked on hardware WebGPU (Edge, NVIDIA Lovelace) against Canvas2D in dark and light themes
(`examples/web_demo/tests_edge/visual_parity_edge.spec.mjs`): flat fills match, and frame timing is
about 2.4 ms median and 2.7-3.6 ms p95. Line geometry agrees within one device pixel for every
study color. The dense 11-study scene is still open: its mean channel residual (0.506) exceeds the
0.5 gate, so that test fails on purpose. GPUI draw-stream parity for Bollinger, Ichimoku, Supertrend,
RSI and MACD is covered in `crates/charts_render_gpui/tests/parity.rs`. Not checked: a real screen
reader.

### E08 · Comparison and scale semantics — verify and fill gaps

| Batch | Status | Deliverable and verification |
| --- | --- | --- |
| E08.1 | Complete | Three instruments keep their own precision and autoscale. Removing an overlay's series and scale leaves the others unchanged, and a moved series keeps its precision. Fixed a crash: a removed series still named its scale, so removing that scale trapped. |
| E08.2 | Complete | Rows align by exact timestamp with no implicit fill. Carry-forward is opt-in through nearest `data_by_index`. Verified a 24/7 instrument against an equity across a weekend, a missing session, different first bars and disjoint sessions. Fixed nearest lookups and the comparison anchor stopping on a declared gap. |
| E08.3 | Complete | Verified raw, percentage and indexed-to-100 values from a shared anchor, anchor changes, and missing and zero baselines. A zero base now leaves only its own series off a relative scale, a series listed after the anchor keeps its first value as base when scrolled, and the legend's percentage keeps its sign for negative bases. |
| E08.4 | Complete | Zero and negative values stay ordered and convert back on log scales, and readouts stay raw across mode changes. Fixed log-scale tags printing transformed coordinates, indexed-to-100 with a negative base, and last-value tags stacking out of value order under a countdown. |

**Acceptance criteria**

- Test multiple instruments using `add_series` and `add_price_scale`. Support independent precision, scale assignment and synchronized timestamps. Define exact-match, gap and optional carry-forward behavior.
- Verify raw, percentage and indexed-to-100 comparison from a shared anchor. Document unavailable or zero baselines, disjoint calendars and nonpositive values on log scales. Keep original values available for readouts.
- Test a 24/7 instrument against an equity across a weekend, different first bars, a missing session, anchor changes and removing one overlay.

**E08 closure · 2026-12-25**

[Chromium SDK fixtures](../examples/web_demo/tests/comparison_scales.spec.mjs) on Windows,
i7-13700K, standard build.

- Themes and narrow layout: three instruments at 360×640 on Canvas2D, percentage in dark and
  light, and signed values on a log scale. Name and value tags cover part of the plot at this
  width.
- Accessibility: keyboard End and arrow keys reach all three instruments.
- Competitor: Lightweight Charts 5.2.1 with the same rows showed the same percentage values,
  log-scale shapes and last values. This was a visual check.
- Performance: the release perf gate passes every target. E08 added no benchmark of its own.

`bun benchmarks/benchmark.mjs size` with `CARGO_PROFILE_RELEASE_STRIP=debuginfo`, against the
E07 closing build. All four pass [policy v8](../benchmarks/budgets.json).

| Brotli bytes | E07 | E08 | Change |
| --- | ---: | ---: | ---: |
| Standard JavaScript | 81,159 | 81,159 | 0 |
| Standard WASM | 1,317,402 | 1,318,095 | +693 |
| Complete JavaScript | 81,153 | 81,153 | 0 |
| Complete WASM | 1,482,823 | 1,484,588 | +1,765 |

Checked on hardware WebGPU (Edge, NVIDIA Lovelace) against Canvas2D in dark and light themes
(`tests_edge/visual_parity_edge.spec.mjs`). The scenes were three instruments in percentage mode and
three signed series on a log scale. Flat fills match, line geometry agrees within one device pixel,
and frame timing is 0.405-0.45 ms median and 0.63-0.82 ms p95. GPUI draw-stream parity for
percentage, indexed-to-100 and log modes is covered in `crates/charts_render_gpui/tests/parity.rs`.
Not checked: a real screen reader.

### E09 · Drawing identity, edits and synchronization — verify and fill gaps

| Batch | Status | Deliverable and verification |
| --- | --- | --- |
| E09.1 | Complete | Ids are chart-local, allocated upward and kept by edits, undo, redo, state restore and drawing sync; paste and clone assign new ids in source order, and a drawings-document import returns the old-to-new mapping. Fixed two sync defects: a payload could rewind the id counter so a new drawing took a removed id, and anchors still pending from a restore overwrote synced positions. |
| E09.2 | Complete | `subscribe_drawing_changes` reports committed created, moved, edited and deleted drawings with their ids, revision and `user` or `api` source. Engine tests cover settings previews, batches and a drag; the browser fixture covers API calls, a real mouse drag and a handler that edits. GPUI and native hosts drain `take_drawing_changes`. |
| E09.3 | Complete | Group visibility, lock and order edits report as `edited` with every affected id, group moves as `moved`, and selection as `selected` with the whole selection. Selecting does not advance the revision. The group visibility check found that Delete and the arrow keys acted on selected drawings hidden with their group; both now leave them alone. |
| E09.4 | Complete | Drawing changes carry a `cause` of `edit`, `undo`, `redo` or `import`, including selection changes. Undo, redo, `import_state` and drawings-document import report their net difference once; a state restore now advances the drawing revision. Engine tests cover all four and legacy option names in a drawings document; the browser fixture covers undo, redo and `import_state`. The SDK exposes drawings-document import as `chart.import_drawings`, and `drawings_document.spec.mjs` covers its round trip and errors in the browser, but only engine tests check its `import` cause. Existing V1 and V2 fixtures and legacy tests cover older saved state. |
| E09.5 | Complete | Chart state and sync payloads saved drawing anchors as bar indices only, so a restore or a peer with other history moved drawings. Both now carry UTC anchor times and share the drawings-document placement path; saved payloads without times load by index. A save during bar replay reads the full history. Applying sync reports no change, ids survive, and Rust and Chromium fixtures cover older history, coarser intervals and restore before data. |

**Acceptance criteria**

- Reuse existing drawing IDs, CRUD, groups, selection, undo/redo, state import/export and drawing sync. Establish which IDs survive restore and synchronization. If needed, expose persistent IDs or a restore mapping so consumers can maintain references.
- Provide committed change events covering create, move, edit, group, visibility, lock, delete, selection, undo, redo and import. Include affected IDs, revision and source. Separate transient drag previews from final edits.
- Test restored anchors after prepend and interval changes, repeated sync without echo, clipboard clone identity, group visibility and old payload migration. Preserve legacy pre-rename inputs.

**E09 closure · 2026-12-26**

[Chromium SDK fixtures](../examples/web_demo/tests/drawing_identity.spec.mjs) on Windows,
i7-13700K, standard build.

- Themes and narrow layout: a trend line, rectangle and horizontal line at 360×640 on Canvas2D,
  in dark and light.
- Accessibility: keyboard Enter, ArrowUp and Enter moves each of the three drawings and reports
  `moved` with source `user`.
- Competitor: Lightweight Charts 5.2.1 declares no drawing-tool API, so there was no behavior to
  compare.
- Performance: the release perf gate passes every target. E09 added no benchmark of its own.

`bun benchmarks/benchmark.mjs size` with `CARGO_PROFILE_RELEASE_STRIP=debuginfo`, against the
E08 closing build. All four pass [policy v8](../benchmarks/budgets.json).

| Brotli bytes | E08 | E09 | Change |
| --- | ---: | ---: | ---: |
| Standard JavaScript | 81,159 | 81,303 | +144 |
| Standard WASM | 1,318,095 | 1,322,920 | +4,825 |
| Complete JavaScript | 81,153 | 81,299 | +146 |
| Complete WASM | 1,484,588 | 1,487,306 | +2,718 |

Checked on hardware WebGPU (Edge, NVIDIA Lovelace) against Canvas2D in dark and light themes
(`tests_edge/visual_parity_edge.spec.mjs`). The scene had a styled trend line, a locked rectangle,
dashed and hidden horizontal lines, and a selected drawing with anchors. Line geometry agrees within
one device pixel, flat fills match in both themes, and frame timing is 0.41-0.59 ms median and
0.49-0.76 ms p95. The scenes turn off the last-price pulse: it animates with wall time, so the two
captures could catch it at different phases. GPUI draw-stream parity for the
same drawings is covered in `crates/charts_render_gpui/tests/parity.rs`. Not checked: a real screen reader.

### E10 · Additional financial presentation modes — prototype first

| Batch | Status | Deliverable and verification |
| --- | --- | --- |
| E10.1 | Complete | HLC and high-low bars need no new type: `open_visible` and `close_visible` cover both. Engine and Chromium fixtures show that only the ticks change: price scale, crosshair values, legend and replay stay on the OHLC data, and type changes and re-adding from `options()` keep the choice. Fixed one gap: the saved Rust `FinancialAppearance` dropped `close_visible`, so reapplying it restored close ticks. |
| E10.2 | Complete | `hlc_area` and histogram columns need no new type. Chromium fixtures show scale, replay, style changes and re-adding from `options()` work. Fixed two gaps: an HLC area reported only its close to snapshots and legends, and re-adding any series from `options()` pinned an unset `baseline_value` at 0. An HLC area is a separate series schema, so `set_type()` cannot convert to or from it. |
| E10.3 | Complete | Added two candlestick options, both off by default: `candle_body` (hollow styles were Rust-only) and `candle_color_basis` (`open_close` or `previous_close`). Fill follows open versus close; color, price chrome and legend tone follow the basis. Per-point colors could not stand in: they ignore theme changes and appended bars and leave the legend tone unchanged. Engine and Chromium fixtures cover first bars, dojis, gaps, zoomed-out buckets, Heikin Ashi, replay and restoration. Volume colors still follow open versus close. |
| E10.4 | Complete | Bar markers suit price annotations. Fixed two marker gaps: an `id` was never reported on hover or click, and replay drew a future marker on the last revealed bar. A touch tap still reports no marker id, because the controller clears hover for finger presses; that predates E10.4 and is unchanged. Host event markers need a time-axis lane: the Chromium probe showed that events listed after a later-dated one are dropped, events under 8 px apart collapse with no way to reach the hidden ones, events outside the data draw on the first or last bar, labels clip at the pane edges, a full-height column takes the hit, and no accessible text names them. |
| E10.5 | Complete | Host event markers no longer depend on list order, keep their distance outside the data, and report every clustered id. `set_host_event_lane` (off by default) draws them as badges under the time labels, with engine-owned hover, click, tap and keyboard or accessibility activation. Cluster labels stay inside the pane. Engine and Chromium fixtures cover mouse, touch, keyboard and accessible names. |

**Acceptance criteria**

- Verify HLC bars through `open_visible: false`, HLC area through `hlc_area`, and columns through a histogram. Verify price scale, crosshair, legends, replay, style changes and restoration before adding dedicated types.
- Verify high-low bars with both `open_visible` and `close_visible` false. Fill missing hollow-candle semantics. Define fill from open versus close and direction color from previous close where applicable. Test dojis, gaps and first bars.
- Verify bar markers and `set_host_overlay` event markers. Add time-axis event lanes only if needed, with collision handling, hit testing, stable event IDs and accessible labels. The host supplies event data and tooltip content.

**E10 closure · 2026-12-26**

[Chromium SDK fixtures](../examples/web_demo/tests/presentation_modes.spec.mjs) on Windows,
i7-13700K, standard build.

- Themes and narrow layout: HLC bars, hollow candles, high-low bars, an HLC area, columns and an
  event badge at 360×640 on Canvas2D, in dark and light.
- Accessibility: keyboard End and arrow keys announce bar values. Each event badge is a labelled
  button that Enter activates.
- Competitor: the Lightweight Charts 5.2.1 type declarations have `openVisible` and report a
  hovered marker's id, and declare no close-tick, hollow-body or previous-close option, no HLC
  area series and no event lane. This was a declaration check.
- Performance: the release perf gate passes every target. E10 added no benchmark of its own.

`bun benchmarks/benchmark.mjs size` with `CARGO_PROFILE_RELEASE_STRIP=debuginfo`, against the
E09 closing build. All four pass [policy v8](../benchmarks/budgets.json).

| Brotli bytes | E09 | E10 | Change |
| --- | ---: | ---: | ---: |
| Standard JavaScript | 81,303 | 81,545 | +242 |
| Standard WASM | 1,322,920 | 1,326,179 | +3,259 |
| Complete JavaScript | 81,299 | 81,523 | +224 |
| Complete WASM | 1,487,306 | 1,491,480 | +4,174 |

Checked on hardware WebGPU (Edge, NVIDIA Lovelace) against Canvas2D in dark and light themes
(`tests_edge/visual_parity_edge.spec.mjs`). The scene had hollow previous-close candles, a marker,
high-low bars, HLC area, histogram columns and the host event lane with a cluster. Flat fills match,
and frame timing is 0.46-0.50 ms median and 0.60-0.82 ms p95. GPUI draw-stream parity for the same
modes and the event lane is covered in `crates/charts_render_gpui/tests/parity.rs`. Not checked: a
real screen reader.

---

## P2 · Optional specialist work

Start only selected optional work. Apply the same batch limit, review and verification rules to each selected row and any follow-up.

| Batch | Status | Deliverable and verification |
| --- | --- | --- |
| P2.1 | Optional | Validate ordered-trade range bars against gaps and out-of-order input. |
| P2.2 | Optional | Establish nonuniform spacing, hit testing and drawing-anchor behavior before variable-width presentations. |
| P2.3 | Optional | Verify volume-width candles against P2.2. |
| P2.4 | Optional | Verify richer profile presentations against P2.2. |
| P2.5 | Optional | Exercise synthetic mapping, live correction and replay fixtures. Schedule each demonstrated transform gap separately. |
| P2.6 | Optional | Benchmark footprint, TPO and trade streams in both builds. Schedule each justified packaging or acceleration change separately. |

**Acceptance criteria**

- Financial range bars from ordered trades, with explicit gap and source-order rules. A general chart's `range_bar` is a different visualization.
- Volume-width candles and richer profile presentations. Establish nonuniform spacing, hit testing and drawing-anchor behavior first.
- Expand non-time transforms only when a fixture demonstrates a gap. Existing synthetic options include fixed/ATR Renko, line break, Kagi and point-and-figure. Test source timestamp mapping, multiple derived bars at one timestamp, live corrections, replay and projection changes.
- Measure footprint, TPO and trade streams in both builds before altering packaging. Add optional accelerations only against recorded bottlenecks.
