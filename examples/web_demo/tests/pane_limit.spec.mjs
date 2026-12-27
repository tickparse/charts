import { expect } from "@playwright/test";
import { test, wait_for_chart } from "./page_ready.mjs";

// A chart holds at most 64 panes. Every way to a 65th must throw and leave the chart unchanged.

async function open_demo(page) {
  await page.goto("/?backend=canvas2d");
  await wait_for_chart(page, { grid: true });
  await page.evaluate(() => {
    window.__open = async () => {
      const { create_chart } = await import("/dist/charts_financial.js");
      const host = document.createElement("div");
      host.style.cssText = "width:480px;height:2000px";
      document.body.appendChild(host);
      const chart = await create_chart(host, { backend: "canvas2d" });
      const main = chart.add_series("candlestick");
      main.set_data(Array.from({ length: 20 }, (_, i) => (
        { time: i + 1, open: 10, high: 12, low: 9, close: 11 }
      )));
      return { chart, main };
    };
    window.__code = (run) => {
      try { run(); return "accepted"; } catch (error) { return error.code ?? error.message; }
    };
  });
}

test("a full chart refuses every way to a 65th pane and changes nothing", async ({ page }) => {
  await open_demo(page);
  const result = await page.evaluate(async () => {
    const { chart, main } = await window.__open();
    chart.register_custom_study({
      type: "limit.dedicated",
      version: 1,
      title: "Dedicated",
      parameters: [],
      outputs: [{ name: "Value", plot: "line", pane: "dedicated" }],
      uses_volume: false,
      init: () => ({}),
      rebuild: () => {},
    });
    const line = chart.add_series("line");
    const volume = chart.add_series("histogram");
    // The last index creates every pane up to it.
    line.move_to_pane(63);
    const snapshot = () => JSON.stringify({
      state: chart.export_state(),
      order: chart.series_order().map((series) => [series.id, series.pane_index()]),
    });
    let added = 0;
    chart.subscribe_series_added(() => { added += 1; });
    const before = snapshot();
    const attempts = {
      add_pane: () => chart.add_pane(),
      general_pane: () => chart.add_pane({ horizontal_domain: { type: "temporal" } }),
      indicator: () => chart.add_indicator(main, "rsi"),
      volume: () => chart.add_volume(main, 5, volume),
      mtf: () => chart.add_mtf_indicator(main, 60, "rsi"),
      custom_study: () => chart.add_custom_study("limit.dedicated", main),
    };
    const full = Object.fromEntries(
      Object.entries(attempts).map(([name, run]) => [name, window.__code(run)]),
    );
    const panes = [1.5, "1", NaN, -1, 64, 1000, 4294967295];
    const invalid = panes.flatMap((pane) => [
      window.__code(() => line.move_to_pane(pane)),
      window.__code(() => line.apply_options({ pane, color: "#ff0000" })),
      window.__code(() => chart.add_series("line", { pane })),
      window.__code(() => chart.add_sma(main, 5, { pane })),
    ]);
    const unchanged = snapshot() === before && added === 0;
    return { panes: chart.panes().length, full, invalid, unchanged };
  });

  expect(result).toEqual({
    panes: 64,
    full: {
      add_pane: "resource_limit",
      general_pane: "resource_limit",
      indicator: "resource_limit",
      volume: "resource_limit",
      mtf: "resource_limit",
      custom_study: "resource_limit",
    },
    invalid: Array(28).fill("invalid_options"),
    unchanged: true,
  });
});

test("a chart with 64 panes is saved and restored", async ({ page }) => {
  await open_demo(page);
  const result = await page.evaluate(async () => {
    const { chart, main } = await window.__open();
    chart.add_indicator(main, "rsi");
    while (chart.panes().length < 64) chart.add_pane(true);
    const state = chart.export_state();
    const restored = await window.__open();
    const summary = restored.chart.import_state(state);
    return {
      imported: summary.panes,
      panes: restored.chart.panes().length,
      next: window.__code(() => restored.chart.add_pane()),
    };
  });

  expect(result).toEqual({ imported: 64, panes: 64, next: "resource_limit" });
});
