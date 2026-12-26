import { writeFile } from "node:fs/promises";
import { expect } from "@playwright/test";
import { test, wait_for_chart } from "./page_ready.mjs";

test("E10.1 HLC and high-low bars keep scale, values and replay through restoration", async ({ page }, test_info) => {
  await page.goto("/?runtimeTest=presentedFrame&backend=canvas2d");
  await wait_for_chart(page);
  const result = await page.evaluate(async () => {
    const { create_chart } = await import("/dist/charts_financial.js");
    const host = document.createElement("div");
    host.style.cssText = "width:360px;height:320px";
    document.body.append(host);
    const chart = await create_chart(host, { backend: "canvas2d", autoSize: false });
    const frames = () => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
    // Rising, falling and doji bars, one whitespace gap.
    const bars = Array.from({ length: 12 }, (_, i) => {
      const time = 1_700_000_100 + i * 60;
      if (i === 5) return { time };
      const open = 100 + (i % 4) * 2;
      const close = i % 3 === 0 ? open : open + (i % 2 ? 3 : -3);
      return { time, open, high: Math.max(open, close) + 2, low: Math.min(open, close) - 2, close };
    });
    let reported = null;
    const capture = {};
    try {
      // The countdown repaints every second, which would make captures differ.
      const bar = chart.add_series("bar", { countdown_visible: false });
      bar.set_data(bars);
      chart.time_scale().fit_content();
      await frames();
      chart.subscribe_crosshair_move(params => { reported = params; });
      // What a user reads: scale range, crosshair values and the rows the series holds.
      const read = async series => {
        reported = null;
        chart.clear_crosshair_position();
        chart.set_crosshair_position(100, bars[7].time, series);
        await frames();
        const values = reported?.series_data.get(series);
        return {
          range: series.price_scale().get_visible_range(),
          crosshair: values && [values.open, values.high, values.low, values.close],
          rows: series.data().length,
        };
      };
      const full = await read(bar);
      const shot = () => chart.take_screenshot().toDataURL("image/png");
      capture.ohlc = shot();
      bar.apply_options({ open_visible: false });
      await frames();
      const hlc = await read(bar);
      capture.hlc = shot();
      bar.apply_options({ close_visible: false });
      await frames();
      const high_low = await read(bar);
      capture.high_low = shot();

      chart.set_replay_clock_micros(bars[7].time * 1_000_000);
      await frames();
      const replay = { rows: bar.data().length, options: bar.options() };
      chart.set_replay_clock_micros(null);

      bar.set_type("candlestick");
      bar.set_type("bar");
      const retyped = bar.options();

      // A host restores style by passing the saved options back to a new series.
      const saved = bar.options();
      chart.remove_series(bar);
      const restored = chart.add_series("bar", saved);
      restored.set_data(bars);
      chart.time_scale().fit_content();
      await frames();
      const after_restore = await read(restored);
      capture.restored = shot();
      const ticks = options => [options.open_visible, options.close_visible];
      return {
        full, hlc, high_low, after_restore, replay_rows: replay.rows,
        ticks: [replay.options, retyped, restored.options()].map(ticks),
        capture,
      };
    } finally {
      chart.remove();
      host.remove();
    }
  });
  for (const [name, url] of Object.entries(result.capture)) {
    await writeFile(test_info.outputPath(`${name}.png`), Buffer.from(url.split(",")[1], "base64"));
  }

  expect(result.full.crosshair).toEqual([106, 111, 104, 109]);
  expect(result.full.rows).toBe(12);
  for (const view of [result.hlc, result.high_low, result.after_restore]) {
    expect(view).toEqual(result.full);
  }
  expect(result.replay_rows).toBe(8);
  expect(result.ticks).toEqual([[false, false], [false, false], [false, false]]);
  expect(result.capture.hlc).not.toBe(result.capture.ohlc);
  expect(result.capture.high_low).not.toBe(result.capture.hlc);
  expect(result.capture.restored).toBe(result.capture.high_low);
});

test("E10.2 HLC area and histogram columns report their values and survive restoration", async ({ page }, test_info) => {
  await page.goto("/?runtimeTest=presentedFrame&backend=canvas2d");
  await wait_for_chart(page);
  const result = await page.evaluate(async () => {
    const { create_chart } = await import("/dist/charts_financial.js");
    const frames = () => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
    const time = i => 1_700_000_100 + i * 60;
    const rows = make => Array.from({ length: 12 }, (_, i) => i === 5 ? { time: time(i) } : { time: time(i), ...make(100 + (i % 4) * 2) });
    const modes = {
      hlc_area: { data: rows(v => ({ high: v + 4, low: v - 4, close: v })), style: { high_line_color: "#ff0000", high_line_width: 3 } },
      histogram: { data: rows(v => ({ value: v })), style: { color: "#ff0000" } },
    };
    const out = {};
    for (const [kind, mode] of Object.entries(modes)) {
      const host = document.createElement("div");
      host.style.cssText = "width:360px;height:320px";
      document.body.append(host);
      const chart = await create_chart(host, { backend: "canvas2d", autoSize: false });
      try {
        // A ticking countdown would make captures differ.
        let series = chart.add_series(kind, { countdown_visible: false });
        series.set_data(mode.data);
        chart.time_scale().fit_content();
        await frames();
        const values = index => {
          const { open, high, low, close, value } = chart.value_snapshot(index).find(entry => entry.series === series);
          return [open, high, low, close, value];
        };
        const read = () => ({ range: series.price_scale().get_visible_range(), values: values(8) });
        const full = read();
        series.apply_options(mode.style);
        await frames();
        const styled = series.options();
        const shot = () => chart.take_screenshot().toDataURL("image/png");
        const capture = shot();
        chart.set_replay_clock_micros(time(7) * 1_000_000);
        await frames();
        // Latest values follow the replay clock back from the newest bar.
        const replay_latest = values();
        chart.set_replay_clock_micros(null);
        chart.remove_series(series);
        series = chart.add_series(kind, styled);
        series.set_data(mode.data);
        chart.time_scale().fit_content();
        await frames();
        out[kind] = {
          full, replay_latest, capture, restored: read(), restored_capture: shot(),
          options: [styled, series.options()],
        };
      } finally {
        chart.remove();
        host.remove();
      }
    }
    return out;
  });
  for (const [kind, view] of Object.entries(result)) {
    await writeFile(test_info.outputPath(`${kind}.png`), Buffer.from(view.capture.split(",")[1], "base64"));
    expect(view.restored).toEqual(view.full);
    expect(view.options[1]).toEqual(view.options[0]);
    expect(view.options[1].baseline_value).toBeNull();
    expect(view.restored_capture).toBe(view.capture);
  }
  // Bar 8 reads close 100; replayed back to bar 7, the latest readout is that bar's close 106.
  expect(result.hlc_area.full.values).toEqual([null, 104, 96, 100, 100]);
  expect(result.hlc_area.replay_latest).toEqual([null, 110, 102, 106, 106]);
  expect(result.histogram.full.values).toEqual([null, null, null, null, 100]);
  expect(result.histogram.replay_latest).toEqual([null, null, null, null, 106]);
});

test("E10.3 hollow candles and previous-close color are series options that survive restoration", async ({ page }, test_info) => {
  await page.goto("/?runtimeTest=presentedFrame&backend=canvas2d");
  await wait_for_chart(page);
  const result = await page.evaluate(async () => {
    const { create_chart } = await import("/dist/charts_financial.js");
    const frames = () => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
    const time = i => 1_700_000_100 + i * 60;
    // First bar, rising below the previous close, gap, falling above it, and two dojis.
    const data = [[10, 12], [8, 9], null, [14, 12], [12, 12], [11, 11]].map((bar, i) => bar
      ? { time: time(i), open: bar[0], high: Math.max(...bar) + 1, low: Math.min(...bar) - 1, close: bar[1] }
      : { time: time(i) });
    const host = document.createElement("div");
    host.style.cssText = "width:360px;height:320px";
    document.body.append(host);
    const chart = await create_chart(host, { backend: "canvas2d", autoSize: false });
    try {
      // A ticking countdown would make captures differ.
      let series = chart.add_series("candlestick", { countdown_visible: false });
      series.set_data(data);
      chart.time_scale().apply_options({ bar_spacing: 40 });
      // The price axis only shrinks on a full layout, so settle it the same way for every capture.
      const shot = async () => {
        chart.resize(361, 320);
        chart.resize(360, 320);
        await frames();
        return chart.take_screenshot().toDataURL("image/png");
      };
      const style = options => [options.candle_body, options.candle_color_basis];
      const defaults = style(series.options());
      const solid = await shot();
      series.apply_options({ candle_body: "hollow_bullish" });
      const hollow = await shot();
      series.apply_options({ candle_color_basis: "previous_close" });
      const previous = await shot();
      series.set_type("bar");
      series.set_type("candlestick");
      const saved = series.options();
      chart.remove_series(series);
      series = chart.add_series("candlestick", saved);
      series.set_data(data);
      chart.time_scale().apply_options({ bar_spacing: 40 });
      const restored = await shot();
      return { defaults, saved: style(series.options()), solid, hollow, previous, restored };
    } finally {
      chart.remove();
      host.remove();
    }
  });
  for (const name of ["solid", "hollow", "previous", "restored"]) {
    await writeFile(test_info.outputPath(`${name}.png`), Buffer.from(result[name].split(",")[1], "base64"));
  }
  expect(result.defaults).toEqual(["solid", "open_close"]);
  expect(result.saved).toEqual(["hollow_bullish", "previous_close"]);
  expect(result.hollow).not.toBe(result.solid);
  expect(result.previous).not.toBe(result.hollow);
  expect(result.restored).toBe(result.previous);
});

test("E10.4 series marker ids are reported on real pointer hover and click", async ({ page }) => {
  await page.goto("/?runtimeTest=presentedFrame&backend=canvas2d");
  await wait_for_chart(page);
  const x = await page.evaluate(async () => {
    const { create_chart } = await import("/dist/charts_financial.js");
    const time = i => 1_700_000_100 + i * 60;
    const host = document.createElement("div");
    host.style.cssText = "position:fixed;left:0;top:0;width:360px;height:320px;z-index:2147483647";
    document.body.append(host);
    const chart = await create_chart(host, { backend: "canvas2d", autoSize: false });
    const series = chart.add_series("candlestick");
    series.set_data(Array.from({ length: 20 }, (_, i) => ({ time: time(i), open: 10, high: 14, low: 8, close: 11 })));
    chart.time_scale().fit_content();
    series.set_markers([{ time: time(10), position: "aboveBar", id: "news", text: "Earnings" }]);
    await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
    window.marker_reports = { hover: null, clicks: [] };
    chart.subscribe_crosshair_move(params => { window.marker_reports.hover = params.hovered_object_id; });
    chart.subscribe_click(params => { window.marker_reports.clicks.push(params.hovered_object_id); });
    return chart.time_scale().time_to_coordinate(time(10));
  });
  const report = () => page.evaluate(() => new Promise(resolve =>
    requestAnimationFrame(() => requestAnimationFrame(() => resolve(window.marker_reports)))));
  const hits = [];
  for (let y = 4; y < 280; y += 4) {
    await page.mouse.move(x, y);
    if ((await report()).hover === "news") hits.push(y);
  }
  // The shape and the text above it report the id; the bar and empty plot do not.
  expect(hits.length).toBeGreaterThan(2);
  expect(hits.length).toBeLessThan(12);
  await page.mouse.click(x, hits.at(-1));
  await page.mouse.move(x + 80, hits.at(-1));
  expect(await report()).toEqual({ hover: null, clicks: ["news"] });
});

test("E10.5 event lane badges take mouse, keyboard and touch and name their events", async ({ page }, test_info) => {
  await page.goto("/?runtimeTest=presentedFrame&backend=canvas2d");
  await wait_for_chart(page);
  const setup = await page.evaluate(async () => {
    const { create_chart } = await import("/dist/charts_financial.js");
    const time = i => 1_700_000_100 + i * 60;
    const host = document.createElement("div");
    host.style.cssText = "position:fixed;left:0;top:0;width:360px;height:320px;z-index:2147483647";
    document.body.append(host);
    const chart = await create_chart(host, { backend: "canvas2d", autoSize: false });
    const series = chart.add_series("candlestick", { countdown_visible: false });
    series.set_data(Array.from({ length: 40 }, (_, i) => ({ time: time(i), open: 10, high: 14, low: 8, close: 11 })));
    chart.time_scale().fit_content();
    const frames = () => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
    await frames();
    const strip = chart.time_scale().height();
    chart.trading().set_host_overlay({ events: [
      { id: "split", time: time(30), label: "Split" },
      { id: "dividend", time: time(6), label: "Dividend" },
      { id: "earnings", time: time(5), label: "Earnings", importance: 2 },
    ] });
    chart.trading().set_host_event_lane(true);
    await frames();
    window.event_chart = chart;
    window.event_reports = { hover: null, clicks: [] };
    chart.subscribe_crosshair_move(params => { window.event_reports.hover = params.hovered_object_id; });
    chart.subscribe_click(params => { window.event_reports.clicks.push(params.hovered_object_id); });
    return {
      grew: chart.time_scale().height() - strip,
      clusters: chart.trading().host_event_clusters().map(({ id, ids, x }) => ({ id, ids, x })),
      y: 320 - 9,
      left: chart.pane_size?.().left ?? 0,
    };
  });
  expect(setup.grew).toBe(18);
  expect(setup.clusters.map(({ id, ids }) => [id, ids])).toEqual([
    ["earnings", ["earnings", "dividend"]],
    ["split", ["split"]],
  ]);
  const report = () => page.evaluate(() => new Promise(resolve =>
    requestAnimationFrame(() => requestAnimationFrame(() => resolve(window.event_reports)))));
  const [first, second] = setup.clusters;

  await page.mouse.move(first.x, setup.y);
  expect((await report()).hover).toBe("earnings");
  await page.screenshot({ path: test_info.outputPath("hover.png"), clip: { x: 0, y: 0, width: 360, height: 320 } });
  await page.mouse.move(first.x, 100);
  expect((await report()).hover).toBeNull();
  await page.mouse.move(second.x, setup.y);
  await page.mouse.click(second.x, setup.y);
  expect((await report()).clicks).toEqual(["split"]);

  // Keyboard and assistive technology reach each badge through a labelled button.
  const button = page.getByRole("button", { name: "2 events: Earnings, Dividend" });
  await button.focus();
  await page.keyboard.press("Enter");
  expect((await report()).clicks).toEqual(["split", "earnings"]);
  await expect(page.getByRole("button", { name: "Event: Split" })).toHaveCount(1);

  // Replay removes the button of an event that has not happened yet.
  const replay = micros => page.evaluate(clock => window.event_chart.set_replay_clock_micros(clock), micros);
  await replay((1_700_000_100 + 10 * 60) * 1_000_000);
  await expect(page.getByRole("button", { name: "Event: Split" })).toHaveCount(0);
  await replay(null);
  await expect(page.getByRole("button", { name: "Event: Split" })).toHaveCount(1);

  await page.evaluate(() => window.event_chart.trading().set_host_event_lane(false));
  await expect(page.getByRole("button", { name: /events?:/i })).toHaveCount(0);
  expect(await page.evaluate(() => window.event_chart.time_scale().height())).toBeLessThan(40);
});

test.describe("touch", () => {
  test.use({ hasTouch: true });

  test("E10.5 a finger tap on an event badge reports its id", async ({ page }) => {
    await page.goto("/?runtimeTest=presentedFrame&backend=canvas2d");
    await wait_for_chart(page);
    const badge = await page.evaluate(async () => {
      const { create_chart } = await import("/dist/charts_financial.js");
      const time = i => 1_700_000_100 + i * 60;
      const host = document.createElement("div");
      host.style.cssText = "position:fixed;left:0;top:0;width:360px;height:320px;z-index:2147483647";
      document.body.append(host);
      const chart = await create_chart(host, { backend: "canvas2d", autoSize: false });
      chart.add_series("candlestick").set_data(Array.from({ length: 40 }, (_, i) => ({ time: time(i), open: 10, high: 14, low: 8, close: 11 })));
      chart.time_scale().fit_content();
      chart.trading().set_host_overlay({ events: [{ id: "split", time: time(30), label: "Split" }] });
      chart.trading().set_host_event_lane(true);
      await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
      window.taps = [];
      chart.subscribe_click(params => { window.taps.push(params.hovered_object_id); });
      return chart.trading().host_event_clusters()[0].x;
    });
    await page.touchscreen.tap(badge, 320 - 9);
    await expect.poll(() => page.evaluate(() => window.taps)).toEqual(["split"]);
  });
});

test("E10 closure: narrow themed presentation modes keep values keyboard reachable", async ({ page }, info) => {
  await page.goto("/?runtimeTest=presentedFrame&backend=canvas2d");
  await wait_for_chart(page);
  const shots = await page.evaluate(async () => {
    const { create_chart } = await import("/dist/charts_financial.js");
    const time = i => 1_700_000_100 + i * 60;
    const rows = Array.from({ length: 30 }, (_, i) => {
      const open = 100 + 6 * Math.sin(i / 4);
      const close = 100 + 6 * Math.sin((i + 1) / 4);
      return { time: time(i), open, high: Math.max(open, close) + 2, low: Math.min(open, close) - 2, close };
    });
    const host = document.createElement("div");
    host.style.cssText = "position:fixed;left:0;top:0;width:360px;height:640px;z-index:2147483647";
    document.body.append(host);
    const chart = await create_chart(host, { autoSize: false, width: 360, height: 640, backend: "canvas2d" });
    const frames = () => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
    const bars = chart.add_series("bar", { open_visible: false, countdown_visible: false });
    bars.set_data(rows);
    const area = chart.add_series("hlc_area");
    area.move_to_pane(1, 1);
    area.set_data(rows);
    const columns = chart.add_series("histogram");
    columns.move_to_pane(2, 1);
    columns.set_data(rows.map(row => ({ time: row.time, value: row.high - row.low })));
    chart.trading().set_host_overlay({ events: [{ id: "earnings", time: time(20), label: "Earnings", importance: 2 }] });
    chart.trading().set_host_event_lane(true);
    chart.time_scale().fit_content();
    const shots = {};
    for (const theme of ["dark", "light"]) {
      chart.apply_options({ theme });
      await frames();
      shots[`hlc-${theme}`] = chart.take_screenshot().toDataURL();
      bars.set_type("candlestick");
      bars.apply_options({ candle_body: "hollow_bullish", candle_color_basis: "previous_close" });
      await frames();
      shots[`hollow-${theme}`] = chart.take_screenshot().toDataURL();
      bars.set_type("bar");
      bars.apply_options({ open_visible: false, close_visible: false });
      await frames();
      shots[`high-low-${theme}`] = chart.take_screenshot().toDataURL();
      bars.apply_options({ close_visible: true });
    }
    window.closure_chart = chart;
    return shots;
  });
  for (const [name, url] of Object.entries(shots)) {
    await writeFile(info.outputPath(`${name}.png`), Buffer.from(url.split(",")[1], "base64"));
  }
  await page.evaluate(() => window.closure_chart.accessibility().focus());
  await page.keyboard.press("End");
  await page.keyboard.press("ArrowLeft");
  await expect(page.locator("[aria-live]").filter({ hasText: /close/i }).first()).toBeAttached();
  await expect(page.getByRole("button", { name: "Event: Earnings" })).toHaveCount(1);
});
