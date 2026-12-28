import { expect } from "@playwright/test";
import { test, wait_for_chart } from "../tests/page_ready.mjs";

// Drawings, the date label and replay on a hardware WebGPU adapter in Microsoft Edge. Every test
// fails, rather than skips, when the chart did not start on WebGPU.

const START = 1_769_904_000; // 2026-02-01 00:00 UTC, a Sunday.
const HOUR = 3_600;

async function open_webgpu_chart(page) {
  await page.goto("/?runtimeTest=presentedFrame");
  await wait_for_chart(page);
  const status = await page.evaluate(async ({ start, hour }) => {
    const { create_chart } = await import("/dist/charts_financial.js");
    const host = document.createElement("div");
    host.style.cssText = "position:fixed;left:0;top:0;width:640px;height:400px;z-index:2147483647";
    document.body.append(host);
    const chart = await create_chart(host, { autoSize: false });
    chart.resize(640, 400);
    const series = chart.add_series("candlestick");
    series.set_data(Array.from({ length: 24 }, (_, i) => {
      const open = 100 + (i % 6);
      return { time: start + i * hour, open, high: open + 3, low: open - 3, close: open + 1 };
    }));
    chart.set_drawing_interval({ unit: "hours", value: 1 });
    chart.time_scale().fit_content();
    window.__edge = { chart, series };
    await new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)));
    const adapter = await navigator.gpu?.requestAdapter();
    const info = adapter?.info ?? {};
    return {
      backend: chart.backend(),
      status: chart.backend_status(),
      adapter: { vendor: info.vendor ?? "", architecture: info.architecture ?? "", fallback: info.isFallbackAdapter ?? adapter?.isFallbackAdapter ?? null },
    };
  }, { start: START, hour: HOUR });
  console.log(`[edge] backend=${status.backend} reason=${status.status.reason} adapter=${JSON.stringify(status.adapter)}`);
  expect(status.backend, `active backend (${JSON.stringify(status.status)})`).toBe("webgpu");
  expect(status.status.reason).toBe("webgpu_ready");
  // A software adapter (SwiftShader) would not prove the hardware path.
  expect(status.adapter.fallback, "fallback adapter").toBe(false);
  expect(status.adapter.vendor, "adapter vendor").not.toBe("");
  expect(status.adapter.vendor).not.toMatch(/swiftshader|google/i);
}

test("drawings export and import on hardware WebGPU", async ({ page }) => {
  await open_webgpu_chart(page);
  const result = await page.evaluate(async () => {
    const { chart } = window.__edge;
    chart.add_drawing("trend_line", [{ logical: 2, price: 101 }, { logical: 8, price: 107 }], { color: "#ff0000" });
    chart.add_drawing("rectangle", [{ logical: 4, price: 99 }, { logical: 10, price: 104 }], { locked: true });
    const document = chart.export_drawings();
    chart.clear_drawings();
    const imported = chart.import_drawings(document).drawing_ids.length;
    await new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)));
    return {
      imported,
      kinds: chart.drawings().map((drawing) => drawing.kind()),
      locked: chart.drawings()[1].options().locked,
      backend: chart.backend(),
    };
  });
  expect(result).toEqual({ imported: 2, kinds: ["trend_line", "rectangle"], locked: true, backend: "webgpu" });
});

test("the date label shows and clears on hardware WebGPU", async ({ page }) => {
  await open_webgpu_chart(page);
  const result = await page.evaluate(async (time) => {
    const { chart } = window.__edge;
    const frame = () => new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)));
    const bar_time = chart.show_date_label(time);
    await frame();
    const text = chart.wasm.date_label_text() ?? null;
    chart.clear_date_label();
    await frame();
    return { bar_time, text, cleared: chart.wasm.date_label_text() ?? null, backend: chart.backend() };
  }, START + 17 * HOUR + 40 * 60);
  expect(result).toEqual({ bar_time: START + 17 * HOUR, text: "Sun 01 Feb '26 17:00", cleared: null, backend: "webgpu" });
});

test("replay hides future bars on hardware WebGPU", async ({ page }) => {
  await open_webgpu_chart(page);
  const result = await page.evaluate(async ({ start, hour }) => {
    const { chart, series } = window.__edge;
    const counts = [];
    chart.replay_select_time((start + 5 * hour) * 1_000_000);
    counts.push(series.data().length);
    chart.replay_step_forward();
    counts.push(series.data().length);
    chart.replay_step_back();
    counts.push(series.data().length);
    await new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)));
    chart.replay_exit();
    counts.push(series.data().length);
    return { counts, backend: chart.backend() };
  }, { start: START, hour: HOUR });
  expect(result).toEqual({ counts: [6, 7, 6, 24], backend: "webgpu" });
});
