import { expect } from "@playwright/test";
import { test, wait_for_chart } from "./page_ready.mjs";

// A rejected `add_series` must leave the chart exactly as it was, including the first series,
// which adopts the chart's built-in one.

const KINDS = ["candlestick", "line", "heatmap", "footprint", "tpo"];

// Saved state holds no series and no named price scales, so those are read from the chart too.
async function open_demo(page) {
  await page.goto("/?backend=canvas2d");
  await wait_for_chart(page, { grid: true });
  await page.evaluate(() => {
    window.__open = async (options = {}) => {
      const { create_chart } = await import("/dist/charts_financial.js");
      const host = document.createElement("div");
      host.style.cssText = "width:480px;height:320px";
      document.body.appendChild(host);
      return create_chart(host, { backend: "canvas2d", ...options });
    };
    window.__code = (run) => {
      try { run(); return "accepted"; } catch (error) { return error.code ?? error.message; }
    };
    window.__snapshot = (chart) => JSON.stringify({
      state: chart.export_state(),
      // A series handle remembers the type it was created with, so read the engine's.
      primary: chart.wasm.series_kind(0) ?? null,
      panes: chart.panes().map((pane) => ({
        scales: chart.price_scales(pane.pane_index()),
        series: pane.get_series().map((series) => [series.series_type(), series.options()]),
      })),
    });
  });
}

test("a rejected add_series leaves a new chart unchanged", async ({ page }) => {
  await open_demo(page);
  const results = await page.evaluate(async (kinds) => {
    const { create_chart } = await import("/dist/charts_financial.js");
    const bad = {
      scale: { price_scale_id: "missing" },
      format: { price_format: { type: "price", precision: 99 } },
      formatter: { price_format: { type: "custom" } },
    };
    const out = [];
    for (const kind of kinds) {
      const host = document.createElement("div");
      host.style.cssText = "width:480px;height:320px";
      document.body.appendChild(host);
      const chart = await create_chart(host, { backend: "canvas2d" });
      let added = 0;
      chart.subscribe_series_added(() => { added += 1; });
      const before = window.__snapshot(chart);
      const codes = Object.values(bad).map((options) => {
        try { chart.add_series(kind, options); return "accepted"; } catch (error) { return error.code; }
      });
      const unchanged = window.__snapshot(chart) === before && added === 0;
      const series = chart.add_series(kind);
      out.push({
        kind, codes, unchanged,
        then: { type: series.series_type(), count: chart.series_order().length, added },
      });
      chart.remove();
      host.remove();
    }
    return out;
  }, KINDS);

  expect(results).toEqual(KINDS.map((kind) => ({
    kind,
    codes: Array(3).fill("invalid_options"),
    unchanged: true,
    then: { type: kind, count: 1, added: 1 },
  })));
});

test("a rejected custom series or cell shader leaves a new chart unchanged", async ({ page }) => {
  await open_demo(page);
  const result = await page.evaluate(async () => {
    const chart = await window.__open();
    const view = { price_value_builder: () => [1], render() {} };
    const before = window.__snapshot(chart);
    const failures = [
      () => chart.add_custom_series(view, { price_scale_id: "missing" }),
      () => chart.add_custom_series(view, { price_format: { type: "price", precision: 99 } }),
      () => chart.add_custom_series(view, { price_format: { type: "custom" } }),
      () => chart.add_custom_series(view, { pane: 1.5 }),
      () => chart.add_custom_series(view, { up_color: 5 }),
      () => chart.add_series("heatmap", { cell_shader: "red" }),
    ].map((attempt) => [window.__code(attempt), window.__snapshot(chart) === before]);
    // Keys a custom series does not read are ignored, whatever they hold.
    const series = chart.add_custom_series(view, { marker_color: ["red", "blue"] });
    return { failures, then: [series.series_type(), series.id, chart.series_order().length] };
  });
  expect(result).toEqual({
    failures: Array(6).fill(["invalid_options", true]),
    then: ["custom", 0, 1],
  });
});

test("only colors that would fail part way are rejected", async ({ page }) => {
  await open_demo(page);
  const result = await page.evaluate(async () => {
    const chart = await window.__open();
    const before = window.__snapshot(chart);
    const rejected = [
      "color", "up_color", "down_color", "wick_up_color", "wick_down_color",
      "border_up_color", "border_down_color", "area_top_color", "area_bottom_color",
    ].map((key) => window.__code(() => chart.add_series("line", { [key]: 5 })));
    return {
      rejected,
      unchanged: window.__snapshot(chart) === before,
      ignored: window.__code(() => chart.add_series("line", { price_line_color: 5 })),
    };
  });
  expect(result).toEqual({
    rejected: Array(9).fill("invalid_options"), unchanged: true, ignored: "accepted",
  });
});

test("a series 0 whose pane was removed is not adopted", async ({ page }) => {
  await open_demo(page);
  const results = await page.evaluate(async () => {
    const view = { price_value_builder: () => [1], render() {} };
    const out = [];
    const adds = [
      (chart) => chart.add_series("line"),
      (chart) => chart.add_series("line", { price_scale_id: "right" }),
      (chart) => chart.add_series("line", { pane: null }),
      (chart) => chart.add_series("line", { price_scale_id: null }),
      (chart) => chart.add_series("footprint", { price_scale_id: "left" }),
      (chart) => chart.add_series("tpo", { pane: 0 }),
      (chart) => chart.add_custom_series(view, { price_scale_id: "right" }),
    ];
    for (const add of adds) {
      const chart = await window.__open();
      chart.add_pane();
      chart.remove_pane(0);
      const series = add(chart);
      out.push([series.pane_index(), chart.panes().length, series.id !== 0]);
      chart.remove();
    }
    // A series left without a pane needs one named before its price scale can change.
    const chart = await window.__open();
    const series = chart.add_series("line");
    chart.add_pane();
    chart.remove_pane(0);
    out.push(window.__code(() => series.apply_options({ price_scale_id: "left" })));
    out.push(window.__code(() => series.apply_options({ pane: 0, price_scale_id: "left" })));
    return out;
  });
  expect(results).toEqual([...Array(7).fill([0, 1, true]), "invalid_options", "accepted"]);
});

test("a general-first chart treats a null pane or scale as omitted", async ({ page }) => {
  await open_demo(page);
  const results = await page.evaluate(async () => {
    const initial = { horizontal_domain: { type: "category", scale: "band" } };
    const out = [];
    for (const options of [{ price_scale_id: null }, { pane: null }]) {
      const chart = await window.__open({ initialPane: initial });
      out.push([window.__code(() => chart.add_series("line", options)), chart.series_order().length]);
      chart.remove();
    }
    return out;
  });
  expect(results).toEqual(Array(2).fill(["accepted", 1]));
});

test("a TPO series can take id 0 on a chart with no financial series", async ({ page }) => {
  await open_demo(page);
  const results = await page.evaluate(async () => {
    const general = { horizontal_domain: { type: "category", scale: "band" } };
    const out = [];
    for (const [options, retire] of [
      [{ initialPane: general }, false], [{ initialPane: general }, true], [{}, false],
    ]) {
      const chart = await window.__open(options);
      if (retire) chart.remove_pane(0);
      // A financial chart already has series 0, so this TPO series is appended after it.
      if (!options.initialPane) chart.add_series("line");
      let added = 0;
      chart.subscribe_series_added(() => { added += 1; });
      const before = window.__snapshot(chart);
      const rejected = window.__code(() => chart.add_series("tpo", { tickSize: -1 }));
      const unchanged = window.__snapshot(chart) === before && added === 0;
      let then;
      const code = window.__code(() => {
        const series = chart.add_series("tpo");
        then = [series.series_type(), series.id, added];
      });
      out.push({ rejected, unchanged, code, then });
      chart.remove();
    }
    return out;
  });
  expect(results).toEqual([0, 0, 1].map((id) => ({
    rejected: "invalid_options", unchanged: true, code: "accepted", then: ["tpo", id, 1],
  })));
});

test("a failure after a footprint series exists does not free series 0", async ({ page }) => {
  await open_demo(page);
  const result = await page.evaluate(async () => {
    const chart = await window.__open();
    // Serializes for the engine, then throws in a later numeric conversion.
    const line_width = { toJSON: () => 2, valueOf() { throw new Error("late"); } };
    const code = window.__code(() => chart.add_series("footprint", { line_width }));
    const next = chart.add_series("line");
    return { code, next: next.id !== 0, primary: chart.wasm.series_kind(0) };
  });
  // 8 is the footprint kind: the line series must not have converted it.
  expect(result).toEqual({ code: "late", next: true, primary: 8 });
});

test("a rejected general series leaves the chart unchanged", async ({ page }) => {
  await open_demo(page);
  const result = await page.evaluate(async () => {
    const chart = await window.__open({
      initialPane: { horizontal_domain: { type: "category", scale: "band" } },
    });
    chart.add_axis({ id: "x", pane: 0, dimension: "x", scale: "band" });
    chart.add_axis({ id: "y", pane: 0, dimension: "y", scale: "linear" });
    const axes = { pane: 0, x_axis_id: "x", y_axis_id: "y" };
    const before = window.__snapshot(chart);
    const codes = [
      ...[1.5, "1", Number.NaN, -1, 1, 64, 4294967295, null].map((pane) => ({ pane })),
      { x_axis_id: "missing" }, { line_width: -1 },
    ].flatMap((bad) => ["column", "xy_line"].map(
      (kind) => window.__code(() => chart.add_series(kind, { ...axes, ...bad })),
    ));
    const unchanged = window.__snapshot(chart) === before;
    chart.add_series("column", axes);
    return { codes: [...new Set(codes)].sort(), unchanged, count: chart.general_series_order().length };
  });
  expect(result).toEqual({ codes: ["invalid_options"], unchanged: true, count: 1 });
});

test("null restores the default of a TPO or footprint color", async ({ page }) => {
  await open_demo(page);
  const result = await page.evaluate(async () => {
    const { create_offscreen_chart } = await import("/dist/charts_financial.js");
    const keys = {
      tpo: ["valueAreaColor", "singlePrintColor", "pocColor", "initialBalanceColor"],
      footprint: [
        "bid_color", "ask_color", "positive_delta_color", "negative_delta_color",
        "poc_color", "stacked_bid_color", "stacked_ask_color",
      ],
    };
    const out = {};
    for (const [kind, names] of Object.entries(keys)) {
      const nulls = Object.fromEntries(names.map((name) => [name, null]));
      const pick = (options) => names.map((name) => options[name]);
      const chart = await window.__open();
      const series = chart.add_series(kind, nulls);
      const defaults = pick(series.options());
      series.apply_options(Object.fromEntries(names.map((name) => [name, "#123456"])));
      const pinned = pick(series.options());
      series.apply_options(nulls);
      const fresh = (await window.__open()).add_series(kind);
      const worker = await create_offscreen_chart(
        new OffscreenCanvas(480, 320), new OffscreenCanvas(480, 320),
        { width: 480, height: 320, dpr: 1, options: { backend: "canvas2d" } },
      );
      worker.add_series(kind, nulls);
      const json = kind === "tpo"
        ? worker.wasm.tpo_series_options_json(0) : worker.wasm.footprint_options_json(0);
      out[kind] = {
        added: JSON.stringify(defaults) === JSON.stringify(pick(fresh.options())),
        pinned: pinned.every((color) => !defaults.includes(color)),
        reset: JSON.stringify(pick(series.options())) === JSON.stringify(defaults),
        worker: JSON.stringify(pick(JSON.parse(json))) === JSON.stringify(defaults),
      };
    }
    return out;
  });
  const all = { added: true, pinned: true, reset: true, worker: true };
  expect(result).toEqual({ tpo: all, footprint: all });
});

test("late option errors are caught before anything is created", async ({ page }) => {
  await open_demo(page);
  const result = await page.evaluate(async () => {
    const { create_chart } = await import("/dist/charts_financial.js");
    const open = async () => {
      const host = document.createElement("div");
      host.style.cssText = "width:480px;height:320px";
      document.body.appendChild(host);
      return create_chart(host, { backend: "canvas2d" });
    };
    const attempt = (chart, kind, options) => {
      try { chart.add_series(kind, options); return "accepted"; } catch (error) { return error.code; }
    };
    // Rejected by the engine or by the string marshalling, on a new chart.
    const chart = await open();
    const before = window.__snapshot(chart);
    const codes = [
      attempt(chart, "line", { color: null }),
      attempt(chart, "footprint", { up_color: 5 }),
      attempt(chart, "footprint", { tick_size: 0 }),
      attempt(chart, "tpo", { tickSize: -1 }),
    ];
    const unchanged = window.__snapshot(chart) === before;
    // A null price scale means "leave it", as omitting it does.
    const null_scale = attempt(chart, "line", { price_scale_id: null });
    return { codes, unchanged, null_scale };
  });
  expect(result).toEqual({
    codes: Array(4).fill("invalid_options"),
    unchanged: true,
    null_scale: "accepted",
  });
});

test("a named scale on the built-in series survives a rejected add_series", async ({ page }) => {
  await open_demo(page);
  const results = await page.evaluate(async (kinds) => {
    const source = await window.__open();
    source.add_series("candlestick").set_data([
      { time: 1_700_000_000, open: 10, high: 11, low: 9, close: 10 },
    ]);
    source.add_drawing("horizontal_line", [{ logical: 0, price: 10 }]);
    const view = { price_value_builder: () => [1], render() {} };
    const out = [];
    for (const kind of [...kinds, "custom"]) {
      const restored = await window.__open();
      restored.import_state(source.export_state());
      for (const chart of [await window.__open(), restored]) {
        const add = (options) => (kind === "custom"
          ? chart.add_custom_series(view, options) : chart.add_series(kind, options));
        // Named scales are host-owned: a restoring host recreates them, as a new chart creates them.
        chart.add_price_scale({ id: "custom", side: "left" });
        chart.panes()[0].get_series()[0].apply_options({ price_scale_id: "custom" });
        const before = window.__snapshot(chart);
        // A new pane has no "custom" scale for the adopted series; the others fail on their own.
        const codes = [
          { pane: 1 },
          { price_scale_id: "missing" },
          { price_format: { type: "price", precision: 99 } },
        ].map((options) => window.__code(() => add(options)));
        const unchanged = window.__snapshot(chart) === before;
        const series = add();
        out.push({
          codes,
          unchanged,
          then: [series.series_type(), series.options().price_scale_id, chart.series_order().length],
        });
        chart.remove();
      }
    }
    return out;
  }, KINDS);
  expect(results).toEqual([...KINDS, "custom"].flatMap((kind) => Array(2).fill({
    codes: Array(3).fill("invalid_options"),
    unchanged: true,
    then: [kind, "custom", 1],
  })));
});

test("a rejected add_series leaves a worker chart unchanged", async ({ page }) => {
  await open_demo(page);
  const results = await page.evaluate(async (kinds) => {
    const { create_offscreen_chart } = await import("/dist/charts_financial.js");
    const out = [];
    for (const kind of kinds) {
      const canvases = [new OffscreenCanvas(480, 320), new OffscreenCanvas(480, 320)];
      const chart = await create_offscreen_chart(
        ...canvases, { width: 480, height: 320, dpr: 1, options: { backend: "canvas2d" } },
      );
      // A worker chart has no state export or series list, so compare what it draws.
      const pixels = () => {
        chart.render();
        return canvases
          .map((canvas) => canvas.getContext("2d").getImageData(0, 0, 480, 320).data.join())
          .join();
      };
      // Data on the built-in series, so that a new pane or a changed type shows in the pixels.
      const times = Float64Array.from({ length: 30 }, (_, i) => 1_700_000_000 + i * 60);
      const close = times.map((_, i) => 10 + (i % 5));
      chart.set_data_typed({
        times, open: close, close, high: close.map((v) => v + 1), low: close.map((v) => v - 1),
      });
      const before = pixels();
      const codes = [
        { pane: 1, price_scale_id: "missing" },
        { pane: 1, price_format: { type: "price", precision: 99 } },
        { pane: 1, price_format: { type: "custom" } },
      ].map((options) => {
        try { chart.add_series(kind, options); return "accepted"; } catch (error) { return error.code; }
      });
      const unchanged = pixels() === before;
      // The first successful series still adopts the built-in one, and the next is the second.
      out.push({ kind, codes, unchanged, ids: [chart.add_series(kind), chart.add_series("line")] });
      chart.remove();
    }
    return out;
  }, KINDS);

  expect(results).toEqual(KINDS.map((kind) => ({
    kind, codes: Array(3).fill("invalid_options"), unchanged: true, ids: [0, 1],
  })));
});

test("a pane that is not a whole number from 0 to 63 is rejected", async ({ page }) => {
  await open_demo(page);
  const result = await page.evaluate(async () => {
    const { create_chart, create_offscreen_chart } = await import("/dist/charts_financial.js");
    const host = document.createElement("div");
    host.style.cssText = "width:480px;height:320px";
    document.body.appendChild(host);
    const chart = await create_chart(host, { backend: "canvas2d" });
    const worker = await create_offscreen_chart(
      new OffscreenCanvas(480, 320), new OffscreenCanvas(480, 320),
      { width: 480, height: 320, dpr: 1, options: { backend: "canvas2d" } },
    );
    const bad = [1.5, "1", Number.NaN, -1, 64, 1000, 4294967295];
    const attempt = (target) => bad.map((pane) => {
      try { target.add_series("line", { pane }); return "accepted"; } catch (error) { return error.code; }
    });
    const before = window.__snapshot(chart);
    const dom = attempt(chart);
    const unchanged = window.__snapshot(chart) === before;
    const offscreen = attempt(worker);
    // `null` means the default pane, and 63 is the last one.
    chart.add_series("line", { pane: null });
    chart.add_series("line", { pane: 63 });
    return {
      dom, offscreen, unchanged, panes: chart.panes().length,
      ids: [worker.add_series("line"), worker.add_series("line", { pane: 63 })],
    };
  });
  expect(result).toEqual({
    dom: Array(7).fill("invalid_options"),
    offscreen: Array(7).fill("invalid_options"),
    unchanged: true,
    panes: 64,
    ids: [0, 1],
  });
});

test("null theme colors are accepted and only `color` requires a string", async ({ page }) => {
  await open_demo(page);
  const result = await page.evaluate(() => {
    const chart = window.__chart;
    return [
      ["footprint", { cell_color: null, text_color: null }],
      ["candlestick", { up_color: null, wick_down_color: null, price_line_color: null }],
      ["line", { color: null }],
    ].map(([kind, options]) => {
      try { chart.add_series(kind, options); return "accepted"; } catch (error) { return error.code; }
    });
  });
  expect(result).toEqual(["accepted", "accepted", "invalid_options"]);
});

test("a worker chart adopts its first series only when an add succeeds", async ({ page }) => {
  await open_demo(page);
  const result = await page.evaluate(async () => {
    const { create_offscreen_chart } = await import("/dist/charts_financial.js");
    const open = (series_kind) => create_offscreen_chart(
      new OffscreenCanvas(480, 320), new OffscreenCanvas(480, 320),
      { width: 480, height: 320, dpr: 1, series_kind, options: { backend: "canvas2d" } },
    );
    // Rejected by the engine after the shared option check, then retried.
    const retried = [];
    for (const [kind, options] of [["footprint", { tick_size: 0 }], ["tpo", { tickSize: -1 }]]) {
      const chart = await open("candlestick");
      let code = "accepted";
      try { chart.add_series(kind, options); } catch (error) { code = error.code; }
      retried.push([code, chart.add_series(kind)]);
    }
    // A line series cannot become a TPO series, so one is appended, also after a rejected try.
    const line = await open("line");
    let rejected = "accepted";
    try { line.add_series("tpo", { tickSize: -1 }); } catch (error) { rejected = error.code; }
    // The worker chart reads the same options as the DOM chart, so it rejects a bad shader too.
    let shader = "accepted";
    try { line.add_series("heatmap", { cell_shader: "red" }); } catch (error) { shader = error.code; }
    return { retried, rejected, shader, appended: line.add_series("tpo") };
  });
  expect(result).toEqual({
    retried: [["invalid_options", 0], ["invalid_options", 0]],
    rejected: "invalid_options",
    shader: "invalid_options",
    appended: 1,
  });
});
