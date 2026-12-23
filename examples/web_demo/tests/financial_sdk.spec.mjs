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

test("E06.2 rejected financial commands preserve state and emit no changes", async ({ page }) => {
  await page.goto("/?runtimeTest=presentedFrame&backend=canvas2d");
  await wait_for_chart(page);
  const results = await page.evaluate(async () => {
    const { ChartError } = await import("/dist/charts_financial.js");
    const chart = window.__chart;
    const source = window.__main;
    const start = 1_700_000_000;
    const rows = [10, 12, 1e9].map((price, i) => ({
      time: start + 60 * i, open: price, high: price, low: price, close: price,
    }));
    source.set_data(rows);
    const stream = chart.add_trade_stream("SDK:REJECT", { tick_size: 1 });
    chart.set_replay_step({ kind: "interval", micros: 1000 });
    chart.set_replay_clock_micros(start * 1e6);
    chart.set_trade_stream_replay_clock_micros(stream, start * 1e6);
    let events = 0;
    chart.subscribe_data_committed(() => events++);
    chart.subscribe_replay_change(() => events++);
    const snapshot = () => JSON.stringify({
      state: chart.export_state(), revision: chart.data_revision(), replay: chart.replay_state(),
      clock: chart.replay_clock_micros(), tape: chart.trade_stream_replay_clock_micros(stream),
      data: source.data(), raw: source.raw_history(), events,
    });
    const cases = [
      ["clock", "invalid_data", () => chart.set_replay_clock_micros(NaN)],
      ["tape", "invalid_data", () => chart.set_trade_stream_replay_clock_micros(stream, NaN)],
      ["wrapped stream", "invalid_handle", () => chart.set_trade_stream_replay_clock_micros(stream + 2 ** 32, null)],
      ["speed", "invalid_options", () => chart.set_replay_speed(-1)],
      ["interval", "invalid_options", () => chart.set_replay_step({ kind: "interval", micros: NaN })],
      ["unknown step", "invalid_options", () => chart.set_replay_step({ kind: "tick", micros: 1 })],
      ["study", "invalid_options", () => chart.indicator_schema("missing")],
      ["transform", "invalid_options", () => chart.configure_synthetic_bar_series(source, { kind: "renko_fixed", box_size: 0 })],
      ["wrapped id", "invalid_handle", () => chart.commit_data([{
        series: 2 ** 32 + source.id, mode: "merge", data: [{ ...rows[0], high: 777 }],
      }])],
    ];
    return cases.map(([name, expected, command]) => {
      const before = snapshot();
      let code = null;
      try {
        command();
      } catch (error) {
        if (!(error instanceof ChartError)) throw error;
        code = error.code;
      }
      return { name, expected, code, unchanged: snapshot() === before };
    });
  });
  expect(results.filter(r => !r.unchanged || r.expected !== r.code)).toEqual([]);
});
