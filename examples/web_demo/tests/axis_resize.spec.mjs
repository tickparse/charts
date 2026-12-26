import { expect } from "@playwright/test";
import { test, wait_for_chart } from "./page_ready.mjs";

// Removing a series takes its price labels with it, so the axis narrows on the next frame.

test("removing a series narrows its price axis on the next frame", async ({ page }) => {
  await page.goto("/?runtimeTest=presentedFrame&backend=canvas2d");
  await wait_for_chart(page);
  const widths = await page.evaluate(async () => {
    const { create_chart } = await import("/dist/charts_financial.js");
    const frame = () => new Promise((resolve) => requestAnimationFrame(resolve));
    const data = (value) => Array.from({ length: 20 }, (_, i) => (
      { time: 1_700_000_100 + i * 60, value: value + i }));
    const host = document.createElement("div");
    host.style.cssText = "position:fixed;left:0;top:0;width:360px;height:320px;z-index:2147483647";
    document.body.append(host);
    const chart = await create_chart(host, { backend: "canvas2d", autoSize: false });
    chart.add_series("line").set_data(data(10));
    const result = {};
    for (const side of ["right", "left"]) {
      chart.price_scale(side).apply_options({ visible: true });
      const width = () => chart.price_scale(side).width();
      await frame();
      await frame();
      const before = width();
      const series = chart.add_series("line", { price_scale_id: side });
      series.set_data(data(123_456_789));
      await frame();
      await frame();
      const wide = width();
      chart.remove_series(series);
      await frame();
      result[side] = { before, wide, after: width() };
    }
    return result;
  });
  for (const [side, { before, wide, after }] of Object.entries(widths)) {
    expect(wide, side).toBeGreaterThan(before);
    expect(after, side).toBe(before);
  }
});
