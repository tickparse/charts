import { create_offscreen_chart } from "./dist/charts_financial.js";

let chart = null;
let gpu_canvas = null;
let fallback_canvas = null;
let timer = null;
let frame = 0;

// `end` places the last bar there (a live tail); the default is a fixed 2020 history.
function columns(count, end = 1_577_836_800 + (count - 1) * 60) {
  const times = new Float64Array(count);
  const open = new Float64Array(count);
  const high = new Float64Array(count);
  const low = new Float64Array(count);
  const close = new Float64Array(count);
  let price = 100;
  for (let i = 0; i < count; i += 1) {
    const next = price + Math.sin(i * 0.037) * 0.45;
    times[i] = end - (count - 1 - i) * 60;
    open[i] = price;
    high[i] = Math.max(price, next) + 0.2;
    low[i] = Math.min(price, next) - 0.2;
    close[i] = next;
    price = next;
  }
  return { times, open, high, low, close };
}

// Test fixture: a deterministic tape whose cells print many distinct numbers per frame.
function dense_footprint_trades(bars, levels) {
  const length = bars * levels * 2;
  const trades = {
    timestamps_micros: new Float64Array(length),
    prices: new Float64Array(length),
    volumes: new Float64Array(length),
    aggressors: new Uint8Array(length),
    bids: new Float64Array(length).fill(Number.NaN),
    asks: new Float64Array(length).fill(Number.NaN),
    sequences: new Float64Array(length).fill(Number.NaN),
    trade_ids: new Float64Array(length).fill(Number.NaN),
    conditions: new Uint32Array(length),
    session_ids: new Float64Array(length).fill(1),
  };
  let index = 0;
  for (let bar = 0; bar < bars; bar += 1) {
    for (let level = 0; level < levels; level += 1) {
      for (const side of [1, 2]) {
        trades.timestamps_micros[index] = (1_577_836_800 + bar * 60) * 1_000_000 + index % 1_000_000 + 1;
        trades.prices[index] = Math.round((100 + (bar % 7) * 0.3 + level * 0.1) * 10) / 10;
        trades.volumes[index] = 10 + ((bar * 31 + level * 17 + side * 7) % 990);
        trades.aggressors[index] = side;
        index += 1;
      }
    }
  }
  return trades;
}

function state(type = "state") {
  const crosshair = new Float64Array(2);
  chart.wasm.controller_crosshair_into(crosshair);
  postMessage({
    type,
    backend: chart.backend(),
    stats: chart.frame_stats(),
    range: chart.visible_logical_range(),
    logical_320: chart.wasm.coordinate_to_logical(320 - chart.wasm.pane_left()),
    price_range: chart.wasm.price_scale_visible_range(0, 0),
    bar_spacing: chart.wasm.bar_spacing(),
    crosshair: Number.isFinite(crosshair[0]) && Number.isFinite(crosshair[1])
      ? [crosshair[0], crosshair[1]] : null,
    axis_x: chart.wasm.pane_left() + chart.wasm.time_scale_width() + 12,
    axis_y: chart.wasm.pane_height(0) / 2,
    time_axis_y: chart.wasm.pane_height(0) + chart.wasm.time_scale_height() / 2,
    series_ids: JSON.parse(chart.wasm.series_order_json()),
    price_scale_mode: JSON.parse(chart.wasm.price_scale_options_json(0, 0) || "{}").mode ?? null,
    drawings_hidden: chart.wasm.drawings_hidden(),
    size: [gpu_canvas.width, gpu_canvas.height],
    frame,
  });
}

self.onmessage = async (event) => {
  try {
    const message = event.data;
    if (message.type === "init") {
      gpu_canvas = message.gpu_canvas;
      fallback_canvas = message.fallback_canvas;
      chart = await create_offscreen_chart(gpu_canvas, fallback_canvas, {
        width: message.width,
        height: message.height,
        dpr: message.dpr,
        options: { backend: message.backend },
        force_fallback_adapter: message.force_fallback_adapter,
      });
      const bars = message.bars ?? 5_000;
      // `live_bars`: 1-minute bars ending at the current minute, so the countdown is live.
      chart.set_data_typed(message.live_bars
        ? columns(bars, Math.floor(Date.now() / 60_000) * 60) : columns(bars));
      chart.fit_content();
      chart.subscribe_backend_change(() => state("backend_change"));
      state("ready");
      return;
    }
    if (chart === null) throw new Error("offscreen chart is not initialized");
    if (message.type === "pointer") chart.inject_pointer_event(message.event);
    else if (message.type === "wheel") chart.inject_wheel_event(message.event);
    else if (message.type === "key") chart.inject_key_event(message.event);
    else if (message.type === "options") chart.apply_options(message.options);
    else if (message.type === "select_series") chart.wasm.set_selected_series(message.id);
    else if (message.type === "add_series") {
      const id = chart.add_series(message.kind, message.options);
      if (message.options) {
        postMessage({
          type: "series_options",
          id,
          options: JSON.parse(chart.wasm.series_options_json(id)),
          pane: chart.wasm.series_pane_index(id),
        });
        return;
      }
    }
    else if (message.type === "set_data") chart.set_data_typed(columns(message.bars), message.series_id);
    else if (message.type === "bar_spacing") chart.wasm.set_bar_spacing(message.value);
    else if (message.type === "price_range") chart.wasm.set_price_scale_visible_range(0, 0, message.from, message.to);
    else if (message.type === "resize") chart.resize(message.width, message.height, message.dpr);
    else if (message.type === "shortcut") {
      // Run one shortcut configuration call and report its typed error code, if any.
      let error = null;
      try {
        chart[message.method](...message.args);
      } catch (caught) {
        error = caught.code ?? String(caught);
      }
      postMessage({ type: "shortcut", error, shortcuts: chart.shortcuts() });
      return;
    }
    else if (message.type === "start") {
      if (timer !== null) clearInterval(timer);
      timer = setInterval(() => {
        frame += 1;
        const x = 30 + (frame * 11) % Math.max(40, message.width - 120);
        chart.inject_pointer_event({ type: "move", x, y: message.height * 0.45 });
      }, 16);
    } else if (message.type === "stop") {
      if (timer !== null) clearInterval(timer);
      timer = null;
    } else if (message.type === "simulate_loss") {
      // Test fixture only: TypeScript `private` is erased in the bundle; this invokes the wasm
      // hook and lets subscribe_backend_change publish the post-render backend.
      chart.wasm.simulate_device_loss_for_test();
      return;
    } else if (message.type === "invalid_timestamp") {
      chart.update_typed({
        times: new Float64Array([1_725_000_000_000]),
        open: new Float64Array([100]),
        high: new Float64Array([101]),
        low: new Float64Array([99]),
        close: new Float64Array([100]),
      });
      postMessage({
        type: "timestamp_diagnostics",
        diagnostics: chart.last_ingestion_diagnostics(),
      });
      return;
    } else if (message.type === "late_fonts") {
      // Test fixture: a dense footprint pan fills the label atlas with rasters; each worker font
      // load must free that space (one atlas epoch step) before the visible text re-rasterizes.
      chart.resize(1280, 720, 1.5);
      chart.add_series("footprint", {
        tick_size: 0.1, interval_seconds: 60, cell_mode: "bid_ask_profile", show_bar_summary: true,
        price_line_visible: false, last_value_visible: false,
      });
      chart.set_footprint_trades_typed(dense_footprint_trades(200, 12));
      chart.fit_footprint_viewport();
      const cache = () => JSON.parse(chart.wasm.text_cache_debug());
      const pan = (positions) => {
        for (const position of positions) {
          chart.wasm.scroll_to_position(position);
          chart.render();
        }
      };
      const outbound = Array.from({ length: 12 }, (_, index) => -index * 2);
      const loads = [];
      for (let index = 0; index < message.count; index += 1) {
        pan(outbound);
        const warmed = cache();
        pan([...outbound].reverse());
        pan(outbound);
        const before = cache();
        const face = new FontFace(`WorkerLateFont${index}`, "local('Arial'), local('Liberation Sans')");
        self.fonts.add(face);
        await face.load();
        await self.fonts.ready;
        await new Promise((resolve) => setTimeout(resolve, 0));
        const after = cache();
        loads.push({
          entries: warmed.entries,
          revisit: before.rasterizations - warmed.rasterizations,
          redrawn: after.rasterizations - before.rasterizations,
          epoch_steps: after.atlas_epoch - before.atlas_epoch,
          rows_before: before.atlas_rows,
          rows_after: after.atlas_rows,
        });
        pan([0]);
      }
      postMessage({
        type: "late_fonts", loads, steps: outbound.length, backend: chart.backend(), stats: chart.frame_stats(),
      });
      return;
    } else if (message.type === "axis_pixels") {
      // Test fixture: a hash of the Canvas2D price-axis strip, so a spec can see the countdown
      // text change without a main-thread screenshot of a transferred canvas.
      const left = Math.ceil(chart.wasm.pane_left() + chart.wasm.time_scale_width());
      const height = Math.floor(chart.wasm.pane_height(0));
      const pixels = fallback_canvas.getContext("2d")
        .getImageData(left, 0, fallback_canvas.width - left, height).data;
      let hash = 2_166_136_261;
      for (const byte of pixels) hash = Math.imul(hash ^ byte, 16_777_619) >>> 0;
      postMessage({ type: "axis_pixels", hash, stats: chart.frame_stats() });
      return;
    } else if (message.type === "custom_study_unsupported") {
      const errors = [];
      for (const method of ["register_custom_study", "add_custom_study"]) {
        try { chart[method](); } catch (error) { errors.push({ name: error.name, code: error.code }); }
      }
      postMessage({ type: "custom_study_unsupported", errors, series_ids: JSON.parse(chart.wasm.series_order_json()) });
      return;
    } else if (message.type === "remove") {
      if (timer !== null) clearInterval(timer);
      timer = null;
      chart.remove();
      chart = null;
      postMessage({ type: "removed" });
      return;
    }
    state();
  } catch (error) {
    postMessage({ type: "error", message: error instanceof Error ? error.stack ?? error.message : String(error) });
  }
};
