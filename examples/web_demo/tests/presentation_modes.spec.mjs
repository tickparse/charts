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
        let series = chart.add_series(kind);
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
