import { expect } from "@playwright/test";
import { test, wait_for_chart } from "./page_ready.mjs";

test("E06.1 initialized build advertises callable schemas and transform identifiers", async ({ page }) => {
  await page.goto("/?runtimeTest=presentedFrame&backend=canvas2d");
  await wait_for_chart(page);
  const result = await page.evaluate(async () => {
    const api = await import("/dist/charts_financial.js");
    const chart = window.__chart;
    const capabilities = api.financial_capabilities();
    const schemas = capabilities.studies.map(kind => chart.indicator_schema(kind).kind);
    const options = {
      renko_fixed: { box_size: 2 }, renko_atr: { period: 2 }, line_break: { lines: 2 },
      kagi: { reversal_size: 2 }, point_and_figure: { box_size: 2 },
    };
    const transforms = capabilities.transforms.map(kind => {
      chart.configure_synthetic_bar_series(window.__main, { kind, ...options[kind] });
      chart.set_synthetic_bar_source(window.__main, [100, 101, 110, 125].map((price, i) => ({
        time: 1_700_000_000 + 60 * i, open: price, high: price, low: price, close: price,
      })));
      return chart.synthetic_bar_at(window.__main, 0) ? kind : null;
    });
    return { capabilities, alias: api.financialCapabilities(), variant: api.build_variant(), schemas, transforms };
  });
  expect(result.variant).toBe(process.env.CHARTS_BUILD === "complete" ? "complete" : "standard");
  expect(result.capabilities).toEqual({
    variant: result.variant, studies: result.schemas, transforms: result.transforms,
  });
  expect(result.alias).toEqual(result.capabilities);
});
