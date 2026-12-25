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
