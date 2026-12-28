import { expect } from "@playwright/test";
import { PNG } from "pngjs";
import { test, wait_for_chart } from "./page_ready.mjs";

// The date label is engine-drawn view state: the browser API only asks for it, announces its
// text and lets the engine's input controller close it.

// 2026-02-01 00:00 UTC, a Sunday.
const START = 1_769_904_000;
const HOUR = 3_600;
const DAY = 86_400;

async function open_chart(page, backend, { unit = "hours", step = HOUR } = {}) {
  await page.goto(`/?runtimeTest=presentedFrame&backend=${backend}&forceFallbackAdapter=1`);
  await wait_for_chart(page);
  return page.evaluate(async ({ backend, unit, step, start }) => {
    const { create_chart } = await import("/dist/charts_financial.js");
    const host = document.createElement("div");
    host.id = "date-label-host";
    host.style.cssText = "position:fixed;left:0;top:0;width:480px;height:320px;z-index:2147483647";
    document.body.append(host);
    const chart = await create_chart(host, { backend, autoSize: false, __force_webgpu_fallback_adapter: true });
    chart.resize(480, 320);
    const series = chart.add_series("candlestick");
    series.set_data(Array.from({ length: 24 }, (_, i) => {
      const open = 100 + (i % 6);
      return { time: start + i * step, open, high: open + 3, low: open - 3, close: open + 1 };
    }));
    chart.set_drawing_interval({ unit, value: 1 });
    chart.time_scale().fit_content();
    window.__dl = chart;
    window.__dl_clicks = 0;
    chart.subscribe_click(() => { window.__dl_clicks += 1; });
    await new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)));
    return chart.backend();
  }, { backend, unit, step, start: START });
}

const settle = (page) => page.evaluate(() => new Promise((resolve) => {
  requestAnimationFrame(() => requestAnimationFrame(resolve));
}));

const announced = (page) => page.evaluate(() =>
  window.__dl.chart_element().querySelector(".charts-a11y-shared-status-region")?.textContent ?? null);

const label_text = (page) => page.evaluate(() => window.__dl.wasm.date_label_text() ?? null);

// Plot area only: the price axis carries a live bar countdown that changes between captures.
async function capture(page) {
  const width = await page.evaluate(() => window.__dl.time_scale().width());
  const box = await page.locator("#date-label-host").boundingBox();
  return PNG.sync.read(await page.screenshot({ clip: { x: box.x, y: box.y, width, height: box.height } }));
}

function changed_pixels(a, b) {
  let count = 0;
  for (let i = 0; i < a.data.length; i += 4) {
    if (Math.abs(a.data[i] - b.data[i]) + Math.abs(a.data[i + 1] - b.data[i + 1])
      + Math.abs(a.data[i + 2] - b.data[i + 2]) > 30) count += 1;
  }
  return count;
}

async function shows_and_draws(page, backend) {
  expect(await open_chart(page, backend)).toBe(backend);
  const baseline = await capture(page);
  // 17:40 on an hourly chart falls inside the 17:00 bar's period.
  const result = await page.evaluate((time) => {
    const before = JSON.stringify(window.__dl.export_state());
    const bar_time = window.__dl.show_date_label(time);
    return { bar_time, unchanged_state: JSON.stringify(window.__dl.export_state()) === before };
  }, START + 17 * HOUR + 40 * 60);
  expect(result).toEqual({ bar_time: START + 17 * HOUR, unchanged_state: true });
  await settle(page);
  expect(await label_text(page)).toBe("Sun 01 Feb '26 17:00");
  await expect.poll(() => announced(page)).toBe("Sun 01 Feb '26 17:00");
  expect(changed_pixels(baseline, await capture(page)), `${backend} must paint the label`).toBeGreaterThan(150);

  await page.evaluate(() => window.__dl.clear_date_label());
  await settle(page);
  expect(await label_text(page)).toBe(null);
  expect(await announced(page)).toBe("");
  expect(changed_pixels(baseline, await capture(page)), `${backend} must remove the label`).toBeLessThan(20);
}

for (const backend of ["canvas2d", "webgpu"]) {
  test(`date label returns the bar time, draws, announces and stays out of state (${backend})`, async ({ page }) => {
    await shows_and_draws(page, backend);
  });
}

test.describe("at DPR 2", () => {
  test.use({ deviceScaleFactor: 2 });
  test("date label draws on a high-DPI Canvas2D chart", async ({ page }) => {
    await shows_and_draws(page, "canvas2d");
  });
});

test("date label resolves periods and rejects times outside the data", async ({ page }) => {
  await open_chart(page, "canvas2d");
  const result = await page.evaluate(({ start, hour }) => {
    const chart = window.__dl;
    const out = {
      before_first: chart.show_date_label(start - 1),
      first: chart.show_date_label(start),
      inside_newest: chart.show_date_label(start + 23 * hour + hour - 1),
      after_newest: chart.show_date_label(start + 24 * hour),
      // The null call above also removed the previous label.
      text_after_null: chart.wasm.date_label_text() ?? null,
      business_day: chart.show_date_label("2026-02-01"),
    };
    try {
      chart.show_date_label("2026-02-31");
      out.invalid = "accepted";
    } catch (error) {
      out.invalid = error.code;
    }
    return out;
  }, { start: START, hour: HOUR });
  expect(result).toEqual({
    before_first: null,
    first: START,
    inside_newest: START + 23 * HOUR,
    after_newest: null,
    text_after_null: null,
    business_day: START,
    invalid: "invalid_options",
  });
});

test("daily bars show only the date", async ({ page }) => {
  await open_chart(page, "canvas2d", { unit: "days", step: DAY });
  expect(await page.evaluate((time) => window.__dl.show_date_label(time), START + 17 * HOUR)).toBe(START);
  await settle(page);
  expect(await label_text(page)).toBe("Sun 01 Feb '26");
  await expect.poll(() => announced(page)).toBe("Sun 01 Feb '26");
});

test("a click closes the label and still reaches click subscribers", async ({ page }) => {
  await open_chart(page, "canvas2d");
  await page.evaluate((time) => window.__dl.show_date_label(time), START + 12 * HOUR);
  await settle(page);
  await expect.poll(() => announced(page)).toBe("Sun 01 Feb '26 12:00");
  await page.mouse.click(60, 40);
  await settle(page);
  expect(await label_text(page)).toBe(null);
  // The click announces its own point; the closed label's text must not linger.
  expect(await announced(page)).not.toContain("Sun 01 Feb '26");
  expect(await page.evaluate(() => window.__dl_clicks)).toBe(1);
});

test("Escape closes the label", async ({ page }) => {
  await open_chart(page, "canvas2d");
  await page.evaluate((time) => window.__dl.show_date_label(time), START + 12 * HOUR);
  await settle(page);
  expect(await label_text(page)).not.toBe(null);
  await page.evaluate(() => window.__dl.overlay_el().dispatchEvent(
    new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true })));
  await settle(page);
  expect(await label_text(page)).toBe(null);
  // Escape announces the view; the closed label's text must not linger.
  expect(await announced(page)).not.toContain("Sun 01 Feb '26");
});
