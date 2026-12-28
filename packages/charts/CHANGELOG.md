# Changelog

Changes to `@tickparse/charts`. Versions follow the rules in
[`docs/versioning.md`](../../docs/versioning.md).

## Unreleased

### Breaking changes since 0.1.1

[`docs/upgrading.md`](../../docs/upgrading.md) shows what to change for each item, with code.

Stylesheet (`@tickparse/charts/design.css`).

- Dark is the default. `:root` holds the dark tokens and `data-theme="light"` on the root element
  selects light. The `.dark` class and `data-theme="dark"` are no longer read, and
  `data-theme="light"` on an inner container no longer applies. The chart's own default theme was
  already dark in 0.1.1 and is unchanged.
- These custom properties were removed: `--active-bg`, `--active-bg-secondary`,
  `--border-primary`, `--border-primary-hover`, `--border-secondary`, `--border-secondary-hover`,
  `--border-width`, `--button-inverse-bg`, `--button-inverse-hover`, `--button-inverse-text`,
  `--danger`, `--danger-disabled`, `--danger-disabled-foreground`, `--danger-foreground`,
  `--danger-hover`, `--danger-ring`, `--disabled-bg`, `--font-mono`, `--font-numeric`,
  `--font-sans`, `--highlight-border`, `--hover-bg`, `--hover-bg-secondary`, `--page-background`,
  `--primary-disabled`, `--primary-disabled-foreground`, `--primary-subtle`, `--radius-df`,
  `--radius-sm`, `--radius-xs`, `--ring-primary`, `--status-fill`, `--surface-primary`,
  `--surface-secondary`, `--text-danger`, `--text-dim`, `--text-tertiary`, `--text-warning`,
  `--tone-blue`, `--tone-gold`, `--tone-stone`, `--tone-violet`, `--warning`,
  `--warning-foreground`, `--warning-hover` and `--warning-subtle`.
- These classes were removed: `bg-surface-secondary`, `book-price`, `book-ratio-ask`,
  `book-ratio-bid`, `book-size`, `book-total`, `button` and its `button-*` variants, `dark`,
  `footprint`, `order-book`, `status-tint`, `text-text-danger`, `ui-link`, `ui-link-label`,
  `ui-menu` and its `ui-menu-*` parts, `ui-popover`, `ui-tab`, `ui-tab-normal`, `ui-tabs`,
  `ui-tabs-normal` and `ui-tooltip`. The new component classes include `btn`, `btn-*`, `menu`,
  `tip`, `card`, `segmented`, `book` and `oline`.

Keyboard.

- In a split grid (`create_chart_grid`), Ctrl+V and Ctrl+H no longer split. Alt+Shift+V splits
  side by side and Alt+Shift+H stacks. Ctrl+V now pastes copied drawings. Grid keys act only while
  focus is inside a grid cell. The action ids are now `grid.split_side_by_side` and
  `grid.split_stacked`, and the `shortcuts` option takes a record of action id to chord list
  (`{ "grid.split_stacked": ["Alt+Shift+X"] }`) or `false`.
- The `DEFAULT_SHORTCUTS`, `install_shortcuts`, `shortcut_action`, `shortcut_binding` and
  `resolved_shortcut` exports were removed. Chart keys are configured on each chart with the
  shortcut API below.
- On Windows and Linux the Win/Super key no longer acts as Ctrl for chart keys. These chords were
  removed: Win/Super+Z (undo), Win/Super+Shift+Z (redo), Win/Super+Escape and
  Win/Super+Shift+Escape (cancel). `Mod` in a shortcut means Cmd only on Mac; on Mac the literal
  Ctrl+Z, Ctrl+Shift+Z, Ctrl+Escape and Ctrl+Shift+Escape keep working as before.
- A tapped Left/Right arrow moves exactly one bar (Ctrl: ten) instead of starting a short glide.
  Holding the key still pans.

Removed.

- The `brushable_area` series kind and `brushable_area_data`. Add an `"area"` series and call
  `enable_brushable_area_interaction()`. An unknown series kind now throws `invalid_options`
  instead of drawing candlesticks.
- `chart.set_drawing_tool_listener`. Use `subscribe_drawing_tool_change` and
  `unsubscribe_drawing_tool_change`. A subscription adds a listener; it does not replace the last
  one. The grid's `set_drawing_tool_listener` is unchanged.
- `create_partial_price_line()`. The partial line is the default; set
  `price_line_extent: "partial"` to restore it. `create_user_price_line()`: call
  `series.create_price_line()`.
- The `priceScaleId` series option. Use `price_scale_id`.
- `feature_series_options.brush_ranges` and `feature_brush_range`, which had no effect.
- The `"unsupported"` error code. Those calls throw `unsupported_operation`.
- The camelCase method and function aliases, such as `createChart`, `initWasm`, `addSeries`,
  `setData` and `applyOptions`. The snake_case names are the only names. Option keys keep their names.

Stricter input.

- `add_series` and `add_custom_series` throw `invalid_options` unless `pane` is omitted, `null`, or
  a whole number from 0 to 63. Before, `1.5`, `"1"` and `NaN` were accepted, a large index created
  that many panes, and `4294967295` left the chart unusable.
- A chart holds at most 64 panes, the limit saved state already had. Before, a chart could grow past
  it and then could not be restored. `add_pane` and studies that need their own pane throw
  `resource_limit` on a full chart, and change nothing. Undo and state import on a full chart bring
  a study back over its source or a pane that stays, never into an empty pane you made.
- `series.move_to_pane`, and the `pane` option of `series.apply_options` and of study options, throw
  `invalid_options` for anything but a whole number from 0 to 63.
- A worker chart's `add_series` throws `invalid_options` for a heatmap `cell_shader` that is not a
  function, as a DOM chart already did.

Return types that now describe what is returned.

- `chart.options()` was `unknown` and is now `chart_options_snapshot`. Package settings such as
  `theme`, gestures and `localization` are not part of it.
- `series.options()` is now `any_series_options_snapshot`. `max_points`, `render_before_time`,
  `overlay`, `scale_margins` and `pane_stretch` were never returned.
- Passing that result back to `apply_options` or `add_series` no longer type-checks, because a
  custom `price_format` is returned without its `formatter`. Set `price_format` yourself, with the
  formatter.
- `baseline_value`, `point_markers_radius`, `top_line_width` and `bottom_line_width` can be `null`.
- `chart_options` has a typed `timezone`.
- `apply_options` no longer stores the creation-only `initialPane` and `backend`.

TypeScript types.

- `resampled_bar.open`, `high`, `low` and `close` are now `number | null`. They are `null` on gap
  bars, which `gapPolicy: "whitespace"` produces. The default, `"omit"`, produces none.
- `resample_options.intervalSeconds` is now optional.
- `indicator_kind` grew from 3 members to 25. An exhaustive `switch` over it no longer compiles.
- `series_options.price_format` accepts a new `"fractional"` type. Code that treats every type other
  than `"price"`, `"volume"` and `"percent"` as `"custom"` no longer compiles.
- Code that builds or implements these types must add the new required members: `series_options`
  (`candle_body`, `candle_color_basis`), `resampled_bar` (`startTime`, `endTime`, `segment`,
  `isGap`, `isPartial`), `indicator_schema` (`catalog`), `host_event_hit` (`ids`), and the new
  methods on `chart_api`, `chart_grid`, `series_api` and `trading_api`.

Calls that now throw.

- An invalid `price_format` throws `ChartError` `invalid_options`. 0.1.1 ignored bad values and
  clamped `precision` above 15.
- `set_replay_clock_micros` throws on `NaN` and non-integers. Pass `null` to clear the clock.
  `set_replay_step` throws on a malformed step, and series or trade stream ids above 2^32 - 1 are
  rejected.
- `add_mtf_indicator` throws `invalid_handle` for a series that belongs to another chart.

Behavior.

- During bar replay, `data()` on advanced (feature) and custom series returns only rows through the
  replay clock. The later rows return when replay moves forward or exits. `raw_history()` does not
  cover these series types.
- An explicit series or price scale `price_format` now takes precedence over
  `localization.price_formatter`.
- `export_state` and `drawing_sync_payload` now also write the UTC time of each drawing anchor, and
  `import_state` and `apply_drawing_sync_payload` give that time priority over the saved bar index:
  an anchor whose index already falls on its time keeps it, and any other anchor moves to that
  time on the receiving chart's bars (between bars by interpolation, past either end by the bar
  step). With fewer than two bars the times wait and apply once bars arrive. Charts on a
  synthetic-bar (sequence) axis, and payloads or states without times, still place anchors by
  index. Crosshair sync (`crosshair_sync_position`) is unchanged.
- `apply_options({ localization: { price_formatter: undefined } })` now clears the chart price
  formatter, and the same holds for `time_formatter`, at creation and later. 0.1.1 ignored an
  `undefined` value and kept the old formatter. Leave the key out to keep it.
  `time_scale().apply_options({ tick_mark_formatter: undefined })` still keeps the old formatter.
- Paste and clone return new drawing ids in source order. Delete and the arrow keys skip hidden
  selected drawings.
- Series markers with an `id` are reported in `hovered_object_id`. Markers dated after the replay
  clock are hidden.
- Nearest `data_by_index` lookups and the comparison anchor skip declared gap rows. A series whose
  first value is zero is left off percentage and indexed scales, and a series with no value at the
  anchor keeps its first value as its base.
- Removing a series narrows its price axis on the next frame. A price scale that loses its last
  series drops its autoscaled range.

Rust hosts that pin a repository revision: public structs gained fields (including
`SeriesPriceFormat`, `ResampleOptions`, `ResampleBoundary`, `ResampledBar`, `IndicatorInfo` and
`FinancialAppearance`) and public enums gained variants (`IndicatorKind`, `PriceFormatKind`,
`ValidationError`), so struct literals and exhaustive matches need updating. Series with a bar offset
are now read at the slot where they are drawn.

### Changed

- A new Fibonacci retracement comes out colored: more levels, filled bands, a trend line and
  `ratio (price)` labels outside the left end. Saved drawings keep their stored appearance.
- The bar countdown uses the axis text size and sits closer to the price. Daily and longer bars show
  hours and minutes instead of seconds.
- Price-axis numbers stay visible under value tags, which paint over them, instead of disappearing.
- New indicator panes open at half the main pane height instead of 0.15 of it.
- Indicator axes show their own numbers: volume and OBV as K/M/B, RSI and other oscillators with two
  decimals, MACD and ATR with at least two, instead of copying the price format.
- Selection anchors are smaller and sparser: 9 px across, about 120 px apart.
- The time axis is 28 px high. The crosshair date tag is a rounded chip inside it, reads `29 Sep '97` by
  default, and keeps its width while the crosshair moves.
- Daily and longer bars no longer show a time of day, and sub-minute bars show seconds, unless
  `time_visible` or `seconds_visible` is set.

### Added

- Chart keys: Ctrl+Up/Down zoom, Alt+Shift+Left jumps to the first loaded bar, Alt+Shift+Right to
  the latest, Alt+R resets the view and Ctrl+Y redoes. In the browser, chart keys now match
  non-Latin and AZERTY layouts and ignore IME composition, and Cmd is the command key on Mac.
- Chart keys: Alt+L, Alt+P and Alt+I toggle log, percent and inverted price scale; Ctrl+Alt+H
  (Control+Option+H on Mac) hides or shows all drawings; Alt+T, Alt+H, Alt+J, Alt+V, Alt+C, Alt+F and
  Alt+Shift+R pick the trend line, horizontal line, horizontal ray, vertical line, cross line,
  Fibonacci retracement and rectangle tools; Alt+Shift+C duplicates the selected drawings as one undo
  step. Holding these keys runs them once.
- Ctrl+C and Ctrl+V (Cmd on Mac) copy and paste the selected drawings in a browser chart, through
  the system clipboard with an in-memory fallback. Pasted drawings keep their pane. Chart keys now
  also work when focus is on the accessibility layer.
- Shortcut configuration on `chart_api` and `offscreen_chart`: `shortcuts()`, `set_shortcut(id,
  keys)`, `disable_shortcut(id)`, `reset_shortcut(id)`, `reset_shortcuts()` and
  `shortcut_for(chord)`. A chord used by another action throws the new `ChartError` code
  `shortcut_conflict`; nothing changes on error.
- 22 built-in studies, from RSI and MACD to Ichimoku and Keltner channels, with a catalog, parameter
  editing and removal by binding.
- Bulk history merge and correction, and atomic commits across several series.
- Exchange sessions, calendar resampling, calendar multi-timeframe studies and session VWAP.
- Rational price increments, fractional price display and price-dependent tick tables.
- Retained replay history through `raw_history()`, and `financial_capabilities()`.
- Drawing change events, a host event lane, hollow and previous-close candle colors.
- A keep-drawing mode (`set_keep_drawing_mode`) that leaves the drawing tool armed after each shape.
- A `crosshair.snapToIndicators` option that lets the magnet snap to indicator lines, studies and
  overlaid volume.
- A `crosshair.cursorStyle` option: `"cross"` (default), `"dot"` or `"arrow"`.
- `export_drawings()` and `import_drawings(document)` save and restore every drawing as a
  versioned document. Import replaces all drawings, clears drawing undo, and changes nothing when
  it fails. It throws `ChartError` with `invalid_data`, `serialization_error`,
  `persistence_version_error` or `resource_limit`. Clipboard data from `copy_drawings` is refused
  with a message that points to `paste_drawings`.
- `copy_drawings` above the 64 KiB clipboard limit now throws `resource_limit` with a message
  saying the size limit was reached, instead of `invalid_data` "no drawings could be copied".
- `show_date_label(time)` points a date and time label at the bar whose period contains `time` and
  returns that bar's time, or `null`. `clear_date_label()` closes it. Screen readers announce it.
- `bun run check:api` compares public names and members with the last release and fails when one
  is removed without the version bump that [`docs/versioning.md`](../../docs/versioning.md)
  requires.

### Fixed

- Replay no longer exposes future rows through advanced and custom series reads.
- Screen-reader text follows `localization.locale` and `localization.price_formatter`.
- A rejected `add_series` or `add_custom_series` no longer leaves a series behind, or changes the
  first series' type.
- Adding a series after removing the first series' pane no longer hangs the page.
- `null` restores the default of a TPO or footprint color instead of being rejected.
- A finger tap on a series marker reports the same marker id as a mouse click.
- Log scales print raw prices, and last-value tags stay in value order.
- Removing an overlay price scale after removing its series no longer panics.
- A last-value or bid/ask tag whose price is off its pane no longer appears on another pane's axis.
- Date-only bars no longer show the previous day in time zones behind UTC.
- Time labels are clipped to the pane instead of running over the price axis.
- General-chart hit testing matches what is painted right after a layout pass, not only after the
  next frame.
- After a web font finishes loading, WebGPU text no longer keeps the old text images in the label
  atlas. Before, a dense footprint pan then filled the atlas and redrew numbers it had just drawn.
- Worker charts (`create_offscreen_chart`) now animate the last-price pulse and tick the
  candle-close countdown every second on their own. Before, both stayed frozen until the next
  input or data update.
- When a pane closes because its last series left (for example by undoing an indicator), its
  drawings, trading objects and alert lines detach as with `remove_pane`, and those on lower panes
  move up with their pane. Before, they kept stale pane numbers and could land on the wrong pane.
  Undoing the indicator's removal, or redoing a drawing made on its pane, puts them back on the
  restored pane. Every such pane move, and a `remove_pane` that moves drawings, now advances the
  drawing revision and reports an edited drawing change, so saving and sync hosts see it.

### Size

The standard WebAssembly module grew from 5.14 MB to 5.41 MB and the complete module from 5.77 MB to
6.03 MB, both uncompressed.
