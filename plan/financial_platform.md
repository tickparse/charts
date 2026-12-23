# Tickparse Charts Financial Platform Program (E01–E10 & P2)

Active delivery plan for live market data, replay, SDK lifecycle contracts, professional studies,
comparison scales, drawing synchronization, and financial presentation modes in Tickparse Charts.

This plan complements the closed general-chart program ([plan.md](plan.md)) and shares one
`ChartEngine`, one ordered frame contract, and the architectural rules in
[architecture.md](../docs/architecture.md) and [AGENTS.md](../AGENTS.md).

## Status at a glance

Updated 2026-12-23.

### Maintainer decisions recorded

- **E07 build placement:** Wave 1 and Wave 2 native studies ship in the **standard** build,
  implemented compactly in `charts_indicators` / `charts_engine` so `@tickparse/charts` stays
  within the policy-v7 WASM package-size ceilings.

| Batch | Priority | Scope | Status | Notes |
| --- | --- | --- | --- | --- |
| E01 | P0 | Efficient historical merge and correction | **Complete** | Bulk `merge_history` / `merge_history_typed` (and camelCase aliases), half-open `[start, end)` replacement/deletion, single-reindex `DataLayer::merge_history` + split-timeline fix, sub-pixel-preserving `TimeScaleCore::update_timeline`, drawing/selection/crosshair rebasing, Target U perf gate, SDK example & Playwright E2E |
| E02 | P0 | Consistent related series and study invalidation | **Complete** | Atomic multi-series `commit_series_patches` / `chart.commit_data` & monotonic `data_revision()`, unified single-pass invalidation across studies/MTF/resampled/profiles/TPO/HA/synthetics (`merge_synthetic_bar_source`), prepend-at-capacity + replay `max_points` + coupled OHLCV retention floor alignment & eviction bounds (`last_eviction`), SDK recipe & Playwright E2E |
| E03 | P0 | Exchange sessions and calendar aggregation | **Complete** | Extended `ResampleBoundary` (`trading_date`, `SessionSegment`: regular/pre/post/overnight/auction) + `SessionFilter` across intraday/day/week/month `configure_resampled_series`, `SessionGapPolicy` (`omit`/`whitespace`/`carry_forward`) + `classify_session_timestamp`, effective `start_time`/`end_time` + `is_gap`/`is_partial` on `ResampledBar`, calendar-aligned & UTC `add_mtf_indicator` (`MtfConfig`, `ConfirmedOnly` vs. causal developing `Include`, `mtf_indicator_bars`, V3 persistence), filtered volume profiles/TPO & session/calendar-reset `periodic_vwap`, DST/holiday/lunch/overnight/24-7/display-TZ tests, SDK recipe & Playwright E2E |
| E04 | P0 | Price increments and formatting | **Next** | Fractional display, rational increments, price-dependent tick tables, half-tick/tier rounding, shared quantization |
| E05 | P0 | Replay correctness | **Pending** | Cutoff isolation across readouts/autoscale/studies/profiles/drawings/synthetics/screenshots, cutoff-aware read path, dual-calendar & spike-leakage verification |
| E06 | P0 | SDK contract and lifecycle | **Pending** | Discoverable study/transform catalogs, structured errors, disposal/leak tracking, separate Canvas2D/WebGPU verification & telemetry |
| E07 | P1 | Native study catalog and binding lifecycle | **Pending** | Standard build; rich catalog metadata, parameter updates/remapping, Wave 1 (7) + Wave 2 (15) studies, study-on-study & cycle rejection, formula/tolerance docs |
| E08 | P1 | Comparison and scale semantics | **Pending** | Multi-instrument alignment (exact/gap/carry-forward), raw/percentage/indexed-to-100 anchors, baselines, log nonpositive handling, 24/7 vs. equity |
| E09 | P1 | Drawing identity, edits and synchronization | **Pending** | Persistent IDs/restore mapping, unified committed change events separate from drag previews, prepend/interval/sync/migration tests |
| E10 | P1 | Additional financial presentation modes | **Pending** | Verify HLC/high-low/columns, fill hollow-candle previous-close color + open/close fill semantics, markers/host-overlay event lanes |
| P2 | P2 | Optional specialist work | **Optional** | Trade-driven financial range bars, volume-width candles, non-time transform gap fixtures, measured footprint/TPO bottlenecks |

## Delivery rules

Work follows **Work cadence** and **Verification and delivery** in [AGENTS.md](../AGENTS.md):
- Implement one complete batch (`E01`–`E10`) with focused checks while iterating.
- Run the complete Rust, WASM, package, performance, and applicable Playwright/GPUI gates once at
  batch end with zero warnings.
- Update this plan and [architecture.md](../docs/architecture.md) in the same commit, then push
  `main`.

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

- [ ] Exercise existing `price_format`, `min_move`, precision and custom formatters through axis ticks, crosshair, markers, drawings, snapping and exported numeric values. Preserve raw feed prices.
- [ ] Where missing, support fractional display, rational increments and price-dependent tick tables. Define rounding at half ticks and tier boundaries. Expose a shared quantization and formatting path for consumer labels.
- [ ] Test 0.01, 0.05, 0.25, 1/32, 1/64, 0.00000001, negative prices and a tick-table transition. Verify round trips and no accumulating drag drift.

### E05 · Replay correctness — verify first

- [ ] Reuse the existing replay clock and stepping APIs. Document seconds for OHLC rows and microseconds for replay clocks. Ensure the visible projection consistently obeys the cutoff across chart readouts, autoscaling, indicators, profiles, drawings derived from data, synthetic bars and screenshots.
- [ ] Define partial bars, closed sessions and missing bars. Provide a cutoff-aware read path distinct from raw history access. Ensure late live updates cannot change the replay view until applicable.
- [ ] Seek forward, rewind, repeat, then exit to live. Compare each projection against a fresh chart limited to the same data. Add a huge future spike to expose leakage. Exercise two instruments with different calendars using one host timestamp.

### E06 · SDK contract and lifecycle — verify first

- [ ] For every new capability ship Rust tests, WASM bindings, TypeScript declarations, a runnable SDK example and structured errors. Identify standard versus complete availability. Reuse `build_variant()` and expose discoverable supported studies and transforms where missing.
- [ ] Verify rejected operations leave chart state intact. Remove a source, cancel replay, destroy during startup and repeat chart creation/disposal. Track handles, listeners, GPU resources and live allocations separately from reserved WASM memory.
- [ ] Verify Canvas2D and WebGPU separately, reporting the actual backend. Include fallback, resize, high DPI, touch, device loss and recovery. Publish workload, device, median and tail latency, retained counts and compressed build-size deltas.

---

## P1 · Professional analysis

### E07 · Native study catalog and binding lifecycle — extend

- [ ] Extend the existing `indicator_schema`, `indicator_info`, `binding_id` and per-output styles. The published built-in `indicator_kind` union lists SMA, EMA and volume. Volume profile has its own API. Comments mentioning MACD or Bollinger do not establish callable support.
- [ ] Expose a catalog with version, category, inputs, allowed sources, constraints, defaults, output names, plot types, recommended pane, levels, warm-up and volume requirements. Support creation by kind, inspection, parameter updates and removal by binding. Preserve output handles where compatible or return explicit remapping.
- [ ] First wave — RSI, MACD with signal and histogram, Bollinger Bands, ATR, session VWAP with optional bands, stochastic and ADX with directional lines. Reuse anchored VWAP calculations where applicable.
- [ ] Second wave — WMA, RMA, HMA, DEMA, TEMA, VWMA, Supertrend, Ichimoku, OBV, MFI, CCI, Williams %R, ROC, Donchian and Keltner channels.
- [ ] Validate two EMAs on one source, study-on-study inputs, cycle rejection, multi-output ownership, source removal, independent visibility and persistence. Keep the existing custom-study API and isolate faults by binding.
- [ ] Publish formula conventions for seeding, smoothing, variance, zero denominators, whitespace, zero volume and session resets. Test independent reference vectors, append versus batch, last-bar updates, correction, replay and restore. Document numerical tolerances per study.

### E08 · Comparison and scale semantics — verify and fill gaps

- [ ] Test multiple instruments using `add_series` and `add_price_scale`. Support independent precision, scale assignment and synchronized timestamps. Define exact-match, gap and optional carry-forward behavior.
- [ ] Verify raw, percentage and indexed-to-100 comparison from a shared anchor. Document unavailable or zero baselines, disjoint calendars and nonpositive values on log scales. Keep original values available for readouts.
- [ ] Test a 24/7 instrument against an equity across a weekend, different first bars, a missing session, anchor changes and removing one overlay.

### E09 · Drawing identity, edits and synchronization — verify and fill gaps

- [ ] Reuse existing drawing IDs, CRUD, groups, selection, undo/redo, state import/export and drawing sync. Establish which IDs survive restore and synchronization. If needed, expose persistent IDs or a restore mapping so consumers can maintain references.
- [ ] Provide committed change events covering create, move, edit, group, visibility, lock, delete, selection, undo, redo and import. Include affected IDs, revision and source. Separate transient drag previews from final edits.
- [ ] Test restored anchors after prepend and interval changes, repeated sync without echo, clipboard clone identity, group visibility and old payload migration. Preserve legacy pre-rename inputs.

### E10 · Additional financial presentation modes — prototype first

- [ ] Verify HLC bars through `open_visible: false`, HLC area through `hlc_area`, and columns through a histogram. Verify price scale, crosshair, legends, replay, style changes and restoration before adding dedicated types.
- [ ] Verify high-low bars with both `open_visible` and `close_visible` false. Fill missing hollow-candle semantics. Define fill from open versus close and direction color from previous close where applicable. Test dojis, gaps and first bars.
- [ ] Verify bar markers and `set_host_overlay` event markers. Add time-axis event lanes only if needed, with collision handling, hit testing, stable event IDs and accessible labels. The host supplies event data and tooltip content.

---

## P2 · Optional specialist work

- [ ] Financial range bars from ordered trades, with explicit gap and source-order rules. A general chart's `range_bar` is a different visualization.
- [ ] Volume-width candles and richer profile presentations. Establish nonuniform spacing, hit testing and drawing-anchor behavior first.
- [ ] Expand non-time transforms only when a fixture demonstrates a gap. Existing synthetic options include fixed/ATR Renko, line break, Kagi and point-and-figure. Test source timestamp mapping, multiple derived bars at one timestamp, live corrections, replay and projection changes.
- [ ] Measure footprint, TPO and trade streams in both builds before altering packaging. Add optional accelerations only against recorded bottlenecks.
