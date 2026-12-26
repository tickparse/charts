import { expect } from "@playwright/test";
import { test, wait_for_chart } from "./page_ready.mjs";

// A finger tap on a series marker reports the same id a mouse click reports.

test.use({ hasTouch: true });

test("a finger tap on a series marker reports the id a mouse click reports", async ({ page }) => {
  await page.goto("/?runtimeTest=presentedFrame&backend=canvas2d");
  await wait_for_chart(page);
  const x = await page.evaluate(async () => {
    const { create_chart } = await import("/dist/charts_financial.js");
    const time = (i) => 1_700_000_100 + i * 60;
    const host = document.createElement("div");
    host.style.cssText = "position:fixed;left:0;top:0;width:360px;height:320px;z-index:2147483647";
    document.body.append(host);
    const chart = await create_chart(host, { backend: "canvas2d", autoSize: false });
    const series = chart.add_series("candlestick");
    series.set_data(Array.from({ length: 20 }, (_, i) => (
      { time: time(i), open: 10, high: 14, low: 8, close: 11 })));
    chart.time_scale().fit_content();
    series.set_markers([{ time: time(10), position: "aboveBar", id: "news" }]);
    await new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)));
    window.marker_clicks = [];
    window.marker_hover = null;
    chart.subscribe_crosshair_move((params) => { window.marker_hover = params.hovered_object_id; });
    chart.subscribe_click((params) => {
      window.marker_clicks.push([params.hovered_object_id, params.hovered_series === series]);
    });
    return chart.time_scale().time_to_coordinate(time(10));
  });
  const frames = () => page.evaluate(() => new Promise((resolve) =>
    requestAnimationFrame(() => requestAnimationFrame(resolve))));
  let y = null;
  for (let probe = 4; probe < 280 && y === null; probe += 4) {
    await page.mouse.move(x, probe);
    await frames();
    if (await page.evaluate(() => window.marker_hover === "news")) y = probe + 2;
  }
  expect(y).not.toBeNull();
  await page.mouse.click(x, y);
  await page.mouse.move(x + 120, y);
  await frames();
  // Outside the double-click window, so the tap is a click of its own.
  await page.waitForTimeout(600);
  await page.touchscreen.tap(x, y);
  await expect.poll(() => page.evaluate(() => window.marker_clicks))
    .toEqual([["news", true], ["news", true]]);
  // A tap away from the marker reports none.
  await page.waitForTimeout(600);
  await page.touchscreen.tap(x + 120, y);
  await expect.poll(() => page.evaluate(() => window.marker_clicks.at(-1))).toEqual([null, false]);
});
