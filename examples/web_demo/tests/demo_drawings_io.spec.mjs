import { expect } from "@playwright/test";
import { test, wait_for_chart } from "./page_ready.mjs";

// The demo's date-label and drawings-document controls, driven through the real page buttons.

const settle = (page) => page.evaluate(() => new Promise((resolve) => {
  requestAnimationFrame(() => requestAnimationFrame(resolve));
}));

const label_text = (page) => page.evaluate(() => window.__chart.wasm.date_label_text() ?? null);

test("demo date label control shows and clears the engine label", async ({ page }) => {
  await page.goto("/?backend=canvas2d&forceFallbackAdapter=1");
  await wait_for_chart(page);
  await page.click('#tool_rail [data-panel-target="drawings"]');
  expect(await label_text(page)).toBeNull();

  await page.fill("#date_label_bars_back", "10");
  await page.click("#date_label_show");
  await settle(page);
  await expect(page.locator("#date_label_status")).toContainText("Label on bar");
  const text = await label_text(page);
  expect(text).not.toBeNull();
  expect(text.length).toBeGreaterThan(0);

  await page.click("#date_label_clear");
  await settle(page);
  expect(await label_text(page)).toBeNull();
  await expect(page.locator("#date_label_status")).toHaveText("");
});

test("demo drawings export and import round-trip and report typed errors", async ({ page }) => {
  await page.goto("/?backend=canvas2d&forceFallbackAdapter=1");
  await wait_for_chart(page);
  await page.click('#tool_rail [data-panel-target="drawings"]');
  await page.evaluate(() => {
    const chart = window.__chart;
    chart.clear_drawings();
    chart.add_drawing("trend_line", [{ logical: 980, price: 100 }, { logical: 990, price: 105 }]);
    chart.add_drawing("horizontal_line", [{ logical: 985, price: 102 }]);
  });

  await page.click("#drawings_export");
  await expect(page.locator("#drawings_io_status")).toHaveText("Exported 2 drawings");
  const exported = JSON.parse(await page.locator("#drawings_document").inputValue());
  expect(exported.drawings).toHaveLength(2);

  await page.click("#clear_drawings");
  expect(await page.evaluate(() => window.__chart.drawings().length)).toBe(0);
  await page.click("#drawings_import");
  await expect(page.locator("#drawings_io_status")).toHaveText("Imported 2 drawings");
  expect(await page.evaluate(() => window.__chart.drawings().map((drawing) => drawing.kind())))
    .toEqual(["trend_line", "horizontal_line"]);

  // A failed import is atomic and shows the typed ChartError code.
  await page.fill("#drawings_document", "{");
  await page.click("#drawings_import");
  await expect(page.locator("#drawings_io_status")).toContainText("serialization_error:");
  expect(await page.evaluate(() => window.__chart.drawings().length)).toBe(2);
});
