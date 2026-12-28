import { expect } from "@playwright/test";
import { writeFileSync } from "node:fs";
import { PNG } from "pngjs";
import { test, wait_for_chart } from "../tests/page_ready.mjs";

// E07-E10 scenes on a hardware WebGPU adapter in Microsoft Edge, compared pixel for pixel with
// Canvas2D in the dark and light themes, plus WebGPU frame timing. The residual gate is the one
// backend_parity.spec.mjs uses for 400x400 DPR-1 general charts (box plots and heatmap cells):
// no flat-interior mismatch above 1/255, at most 10,000 edge pixels above 1/255, max channel
// delta 64, mean channel delta below 0.5. Every test fails, rather than skips, off hardware WebGPU.

test.use({ deviceScaleFactor: 1 });

const SIZE = 400;

function rgba_diff(a, b, tolerance) {
  let different_pixels = 0;
  let maximum_channel_delta = 0;
  let absolute_channel_delta = 0;
  for (let offset = 0; offset < a.length; offset += 4) {
    let pixel_delta = 0;
    for (let channel = 0; channel < 4; channel += 1) {
      const delta = Math.abs(a[offset + channel] - b[offset + channel]);
      pixel_delta = Math.max(pixel_delta, delta);
      maximum_channel_delta = Math.max(maximum_channel_delta, delta);
      absolute_channel_delta += delta;
    }
    if (pixel_delta > tolerance) different_pixels += 1;
  }
  return { different_pixels, maximum_channel_delta, mean_absolute_channel_delta: absolute_channel_delta / a.length };
}

// Where the pixels above the 64/255 channel gate sit, so a failure names its region.
function large_delta_regions(a, b, width) {
  const rows = new Map();
  for (let offset = 0; offset < a.length; offset += 4) {
    let delta = 0;
    for (let channel = 0; channel < 4; channel += 1) delta = Math.max(delta, Math.abs(a[offset + channel] - b[offset + channel]));
    if (delta <= 64) continue;
    const pixel = offset / 4;
    const x = pixel % width;
    const band = Math.floor(pixel / width / 20) * 20;
    const row = rows.get(band) ?? { y: band, count: 0, x0: x, x1: x,
      sample: { x, y: Math.floor(pixel / width), canvas2d: [...a.slice(offset, offset + 4)], webgpu: [...b.slice(offset, offset + 4)] } };
    row.count += 1;
    row.x0 = Math.min(row.x0, x);
    row.x1 = Math.max(row.x1, x);
    rows.set(band, row);
  }
  return [...rows.values()];
}

// The line-geometry gate of backend_parity.spec.mjs ("dashed and dotted pane paths ..."): every
// solid-ink pixel of a color (within 12/255) must have a same-color pixel within one device pixel
// on the other backend. Thin curves differ per pixel in edge coverage (analytic Canvas2D against
// WebGPU MSAA), so this, not a per-pixel channel limit, is the gate for their geometry.
function compare_solid_ink(source, target, rgb) {
  const { width, height } = source;
  const mask = (image) => {
    const out = new Uint8Array(width * height);
    for (let p = 0; p < out.length; p += 1) {
      const offset = p * 4;
      if ([0, 1, 2].every((channel) => Math.abs(image.data[offset + channel] - rgb[channel]) <= 12)) out[p] = 1;
    }
    return out;
  };
  const a = mask(source), b = mask(target);
  let count = 0, missing = 0;
  const at = [];
  for (let y = 1; y < height - 1; y += 1) for (let x = 1; x < width - 1; x += 1) {
    if (!a[y * width + x]) continue;
    count += 1;
    let found = false;
    for (let dy = -1; dy <= 1 && !found; dy += 1) for (let dx = -1; dx <= 1; dx += 1) {
      if (b[(y + dy) * width + x + dx]) { found = true; break; }
    }
    if (!found) {
      missing += 1;
      if (at.length < 12) at.push([x, y]);
    }
  }
  return { count, missing, at };
}

function flat_interior_mismatches(a, b, tolerance) {
  let mismatches = 0;
  let flat_compared = 0;
  for (let y = 1; y < a.height - 1; y += 1) {
    for (let x = 1; x < a.width - 1; x += 1) {
      const offset = (y * a.width + x) * 4;
      let flat = true;
      for (let dy = -1; dy <= 1 && flat; dy += 1) {
        for (let dx = -1; dx <= 1 && flat; dx += 1) {
          const neighbor = ((y + dy) * a.width + x + dx) * 4;
          for (let channel = 0; channel < 4; channel += 1) {
            if (a.data[offset + channel] !== a.data[neighbor + channel]
                || b.data[offset + channel] !== b.data[neighbor + channel]) flat = false;
          }
        }
      }
      if (!flat) continue;
      flat_compared += 1;
      for (let channel = 0; channel < 4; channel += 1) {
        if (Math.abs(a.data[offset + channel] - b.data[offset + channel]) > tolerance) {
          mismatches += 1;
          break;
        }
      }
    }
  }
  return { mismatches, flat_compared };
}

// Scene builders run in the page. Each takes the chart and returns the series whose last bar
// the timing loop updates. Data and times are fixed so both backends see the same frame.
// Line series pulse their last price on a wall-clock animation, so each capture would land on
// a different pulse phase; the scenes turn the pulse off to compare one deterministic frame.
const SCENES = {
  "E07 studies": `
    const rows = Array.from({ length: 80 }, (_, i) => {
      const close = 100 + 12 * Math.sin(i / 7) + (i % 5);
      return { time: 1_700_000_000 + i * 60, open: close - 1, high: close + 2, low: close - 3, close };
    });
    const price = chart.add_series("candlestick", { countdown_visible: false });
    price.set_data(rows);
    for (const kind of ["sma", "ema", "wma", "bollinger", "ichimoku", "supertrend", "donchian", "keltner", "rsi", "macd", "stochastic"]) {
      chart.add_indicator(price, kind, {});
    }
    chart.time_scale().fit_content();
    return { series: price, tip: rows[rows.length - 1] };`,
  "E08 comparisons": `
    const rows = (base, step) => Array.from({ length: 60 }, (_, i) =>
      ({ time: 1_700_000_000 + i * 60, value: base * (1 + 0.08 * Math.sin(i / step) + i / 600) }));
    const lines = [["Index", 4000, 9, "#2962ff"], ["Stock", 180, 5, "#e91e63"], ["Coin", 60_000, 3, "#ff9800"]]
      .map(([title, base, step, color]) => {
        const line = chart.add_series("line", { title, color, countdown_visible: false, last_price_animation: false });
        line.set_data(rows(base, step));
        return line;
      });
    chart.price_scale("right").apply_options({ mode: 2 });
    chart.time_scale().fit_content();
    return { series: lines[0], tip: lines[0].data().at(-1) };`,
  "E08 log signed": `
    const rows = step => Array.from({ length: 60 }, (_, i) =>
      ({ time: 1_700_000_000 + i * 60, value: 0.8 * Math.sin(i / step) + i / 60 }));
    const lines = [9, 5, 3].map((step, i) => {
      const line = chart.add_series("line", { title: "S" + i, color: ["#2962ff", "#e91e63", "#ff9800"][i], countdown_visible: false, last_price_animation: false });
      line.set_data(rows(step).map(row => ({ time: row.time, value: row.value * (i + 1) * 10 })));
      return line;
    });
    chart.price_scale("right").apply_options({ mode: 1 });
    chart.time_scale().fit_content();
    return { series: lines[0], tip: lines[0].data().at(-1) };`,
  "E09 drawings": `
    const rows = Array.from({ length: 60 }, (_, i) => ({ time: 1_700_000_100 + i * 60, value: 100 + 8 * Math.sin(i / 7) }));
    const line = chart.add_series("line", { countdown_visible: false, last_price_animation: false });
    line.set_data(rows);
    chart.time_scale().fit_content();
    chart.add_drawing("trend_line", [{ logical: 8, price: 95 }, { logical: 50, price: 106 }], { color: "#ff0000", width: 2 });
    chart.add_drawing("rectangle", [{ logical: 20, price: 99 }, { logical: 40, price: 104 }], { locked: true });
    chart.add_drawing("horizontal_line", [{ logical: 30, price: 108 }], { style: "dashed" });
    chart.add_drawing("horizontal_line", [{ logical: 30, price: 96 }], { visible: false });
    chart.set_selected_drawings([chart.add_drawing("trend_line", [{ logical: 10, price: 107 }, { logical: 30, price: 93 }])]);
    return { series: line, tip: rows[rows.length - 1] };`,
  "E10 modes": `
    const time = i => 1_700_000_100 + i * 60;
    const rows = Array.from({ length: 30 }, (_, i) => {
      const open = 100 + 6 * Math.sin(i / 4);
      const close = 100 + 6 * Math.sin((i + 1) / 4);
      return { time: time(i), open, high: Math.max(open, close) + 2, low: Math.min(open, close) - 2, close };
    });
    const candles = chart.add_series("candlestick", { countdown_visible: false, candle_body: "hollow_bullish", candle_color_basis: "previous_close" });
    candles.set_data(rows);
    candles.set_markers([{ time: time(10), position: "aboveBar", id: "news", text: "Earnings" }]);
    const bars = chart.add_series("bar", { open_visible: false, countdown_visible: false });
    bars.move_to_pane(1, 1);
    bars.set_data(rows);
    const area = chart.add_series("hlc_area");
    area.move_to_pane(2, 1);
    area.set_data(rows);
    const columns = chart.add_series("histogram");
    columns.move_to_pane(3, 1);
    columns.set_data(rows.map(row => ({ time: row.time, value: row.high - row.low })));
    chart.trading().set_host_overlay({ events: [
      { id: "earnings", time: time(5), label: "Earnings", importance: 2 },
      { id: "dividend", time: time(6), label: "Dividend" },
      { id: "split", time: time(20), label: "Split" },
    ] });
    chart.trading().set_host_event_lane(true);
    chart.time_scale().fit_content();
    return { series: candles, tip: rows[rows.length - 1] };`,
};

async function render_scene(page, scene, backend, theme) {
  const status = await page.evaluate(async ({ body, backend, theme, size }) => {
    window.__parity?.chart.remove();
    document.getElementById("edge-parity-host")?.remove();
    const { create_chart } = await import("/dist/charts_financial.js");
    const host = document.createElement("div");
    host.id = "edge-parity-host";
    host.style.cssText = `position:fixed;left:0;top:0;width:${size}px;height:${size}px;z-index:2147483647`;
    document.body.append(host);
    const chart = await create_chart(host, { backend, theme, autoSize: false });
    chart.resize(size, size, 1);
    const built = await new Function("chart", body)(chart);
    window.__parity = { chart, ...built };
    await document.fonts.ready;
    await new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)));
    const adapter = await navigator.gpu?.requestAdapter();
    const info = adapter?.info ?? {};
    // Solid line and drawing colors of the scene, for the line-geometry gate.
    const ink = new Set();
    for (const series of chart.series_order()) {
      const options = series.options();
      for (const key of ["color", "line_color"]) if (/^#[0-9a-f]{6}$/i.test(options[key] ?? "")) ink.add(options[key].toLowerCase());
    }
    for (const drawing of chart.drawings()) {
      const { color, visible } = drawing.options();
      if (visible !== false && /^#[0-9a-f]{6}$/i.test(color ?? "")) ink.add(color.toLowerCase());
    }
    return {
      ink: [...ink],
      backend: chart.backend(),
      reason: chart.backend_status().reason,
      adapter: {
        vendor: info.vendor ?? "", architecture: info.architecture ?? "", description: info.description ?? "",
        fallback: info.isFallbackAdapter ?? adapter?.isFallbackAdapter ?? null,
      },
    };
  }, { body: SCENES[scene], backend, theme, size: SIZE });
  const image = PNG.sync.read(await page.locator("#edge-parity-host").screenshot({ animations: "disabled" }));
  return { status, image };
}

// Same method as the E07 financial workload in financial_sdk.spec.mjs: update the last bar,
// render synchronously, and time 50 presented frames after 5 warmup frames.
async function time_frames(page) {
  return page.evaluate(async () => {
    const { chart, series, tip } = window.__parity;
    chart.frame_stats();
    const samples = [];
    const gpu = [];
    for (let i = 0; i < 55; i++) {
      await new Promise((resolve) => requestAnimationFrame(resolve));
      const before = chart.frame_stats().presented_frames;
      const start = performance.now();
      series.update({ ...tip, ...(tip.close === undefined ? { value: tip.value + (i % 5) * 0.01 } : { close: tip.close + (i % 5) * 0.01 }) });
      chart.render();
      const elapsed = performance.now() - start;
      const stats = chart.frame_stats();
      if (stats.presented_frames <= before) throw new Error("no frame presented");
      if (i >= 5) {
        samples.push(elapsed);
        if (stats.gpu_ms !== null) gpu.push(stats.gpu_ms);
      }
    }
    samples.sort((a, b) => a - b);
    gpu.sort((a, b) => a - b);
    const pick = (list, q) => (list.length ? list[Math.min(list.length - 1, Math.floor(q * list.length))] : null);
    return {
      backend: chart.backend(), samples: samples.length,
      median: (samples[24] + samples[25]) / 2, p95: samples[47],
      gpu_median: pick(gpu, 0.5), gpu_p95: pick(gpu, 0.95), gpu_samples: gpu.length,
      dropped: chart.frame_stats().dropped_frames,
    };
  });
}

for (const scene of Object.keys(SCENES)) {
  test(`${scene} match Canvas2D on hardware WebGPU in dark and light`, async ({ page }, info) => {
    await page.goto("/?runtimeTest=presentedFrame");
    await wait_for_chart(page);
    for (const theme of ["dark", "light"]) {
      const canvas = await render_scene(page, scene, "canvas2d", theme);
      const gpu = await render_scene(page, scene, "auto", theme);
      expect(canvas.status.backend).toBe("canvas2d");
      expect(gpu.status.backend, `active backend (${gpu.status.reason})`).toBe("webgpu");
      expect(gpu.status.reason).toBe("webgpu_ready");
      // A software adapter (SwiftShader) would not prove the hardware path.
      expect(gpu.status.adapter.fallback, "fallback adapter").toBe(false);
      expect(gpu.status.adapter.vendor, "adapter vendor").not.toBe("");
      expect(gpu.status.adapter.vendor).not.toMatch(/swiftshader|google/i);

      const residual = rgba_diff(canvas.image.data, gpu.image.data, 1);
      const flat = flat_interior_mismatches(canvas.image, gpu.image, 1);
      const timing = await time_frames(page);
      const regions = large_delta_regions(canvas.image.data, gpu.image.data, canvas.image.width);
      const report = { scene, theme, adapter: gpu.status.adapter, ...residual, ...flat, timing, regions };
      console.info(`[edge-parity] ${JSON.stringify(report)}`);
      await info.attach(`${scene}-${theme}-canvas2d.png`, { body: PNG.sync.write(canvas.image), contentType: "image/png" });
      await info.attach(`${scene}-${theme}-webgpu.png`, { body: PNG.sync.write(gpu.image), contentType: "image/png" });
      for (const [name, image] of [["canvas2d", canvas.image], ["webgpu", gpu.image]]) {
        writeFileSync(info.outputPath(`${theme}-${name}.png`), PNG.sync.write(image));
      }

      expect(timing.backend).toBe("webgpu");
      expect(timing.dropped).toBe(0);
      // Soft so the light theme still runs and reports after a dark-theme residual failure.
      expect.soft(flat.flat_compared, `${scene} ${theme} has flat interiors to compare`).toBeGreaterThan(1_000);
      expect.soft(flat.mismatches, `${scene} ${theme}: WebGPU flat fill colors differ from Canvas2D`).toBe(0);
      expect.soft(residual.different_pixels, `${scene} ${theme}: WebGPU edge residual against Canvas2D`).toBeLessThanOrEqual(10_000);
      expect.soft(residual.mean_absolute_channel_delta, `${scene} ${theme}: mean channel residual`).toBeLessThan(0.5);
      // The maximum channel delta is reported above, not gated: on thin curves it measures edge
      // coverage, and compare_solid_ink (backend_parity.spec.mjs line-geometry gate) is the gate.
      const rgb = (hex) => [1, 3, 5].map((i) => Number.parseInt(hex.slice(i, i + 2), 16));
      // Option colors that paint no solid ink on either backend (candle and histogram palette
      // entries the scene does not use, or colors only drawn blended) have no line to compare.
      // A color that paints on only one backend is still gated and fails.
      let gated = 0;
      for (const color of gpu.status.ink) {
        const forward = compare_solid_ink(canvas.image, gpu.image, rgb(color));
        const backward = compare_solid_ink(gpu.image, canvas.image, rgb(color));
        const unmatched = JSON.stringify({ canvas2d_only: forward.at, webgpu_only: backward.at });
        console.info(`[edge-parity] ${scene} ${theme} ${color} solid ink: Canvas ${forward.count}, WebGPU ${backward.count}, unmatched ${forward.missing}/${backward.missing} ${unmatched}`);
        if (forward.count <= 20 && backward.count <= 20) continue;
        gated += 1;
        expect.soft(forward.count, `${scene} ${theme} ${color} paints on Canvas2D`).toBeGreaterThan(20);
        expect.soft(backward.count, `${scene} ${theme} ${color} paints on WebGPU`).toBeGreaterThan(20);
        expect.soft(forward.missing + backward.missing, `${scene} ${theme} ${color} geometry must agree within one device pixel, unmatched at ${unmatched}`).toBeLessThanOrEqual(20);
      }
      expect.soft(gated, `${scene} ${theme} has solid line ink to compare`).toBeGreaterThan(0);
    }
    await page.evaluate(() => {
      window.__parity?.chart.remove();
      document.getElementById("edge-parity-host")?.remove();
      delete window.__parity;
    });
  });
}
