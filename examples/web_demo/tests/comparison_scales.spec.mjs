import { expect } from "@playwright/test";
import { test, wait_for_chart } from "./page_ready.mjs";

test("E08.1 instruments keep their own precision and price scale until an overlay is removed", async ({ page }) => {
  await page.goto("/?runtimeTest=presentedFrame&backend=canvas2d");
  await wait_for_chart(page);
  const result = await page.evaluate(async () => {
    const { create_chart } = await import("/dist/charts_financial.js");
    const host = document.createElement("div");
    host.style.cssText = "width:720px;height:420px";
    document.body.append(host);
    const chart = await create_chart(host, { backend: "canvas2d" });
    const frames = () => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
    const rows = values => values.map((value, i) => ({ time: 1_700_000_000 + i * 60, value }));
    const format = (precision, min_move) => ({ price_format: { type: "price", precision, min_move } });
    try {
      const equity = chart.add_series("line", format(2, 0.01));
      chart.add_price_scale({ id: "fx", side: "left", order: 0 });
      chart.add_price_scale({ id: "crypto", side: "right" });
      const fx = chart.add_series("line", { ...format(5, 0.00001), price_scale_id: "fx" });
      const crypto = chart.add_series("line", { ...format(0, 1), price_scale_id: "crypto" });
      equity.set_data(rows([100, 101, 102]));
      fx.set_data(rows([1.08123, 1.08234, 1.08345]));
      crypto.set_data(rows([60000, 61000, 62000]));
      chart.time_scale().fit_content();
      await frames();
      const state = () => ({
        scales: [equity, fx, crypto].filter(series => series !== null).map(series => series.price_scale_id()),
        text: [equity, fx, crypto].filter(series => series !== null)
          .map(series => series.last_value_data(true).formatted),
        ranges: Object.fromEntries(chart.price_scales()
          .filter(scale => scale.visible)
          .map(scale => [scale.id, chart.price_scale(scale.id).get_visible_range()])),
      });
      const before = state();

      let refused = null;
      try { chart.remove_price_scale("crypto"); } catch (error) { refused = error.code; }
      const after_refusal = state();

      chart.remove_series(crypto);
      chart.remove_price_scale("crypto");
      await frames();
      const remaining = [equity, fx].map(series => ({
        scale: series.price_scale_id(),
        text: series.last_value_data(true).formatted,
      }));
      const ids = chart.price_scales().map(scale => scale.id);
      const ranges = Object.fromEntries(["fx", "right"]
        .map(id => [id, chart.price_scale(id).get_visible_range()]));

      // A series keeps its precision when it moves to another scale.
      chart.add_price_scale({ id: "rates", side: "right" });
      fx.move_to_price_scale("rates");
      chart.remove_price_scale("fx");
      await frames();
      const moved = {
        scale: fx.price_scale_id(),
        text: fx.last_value_data(true).formatted,
        range: chart.price_scale("rates").get_visible_range(),
      };
      return { before, refused, after_refusal, remaining, ids, ranges, moved };
    } finally {
      chart.remove();
      host.remove();
    }
  });

  expect(result.before.scales).toEqual(["right", "fx", "crypto"]);
  expect(result.before.text).toEqual(["102.00", "1.08345", "62,000"]);
  // Each scale autoscales to its own instrument.
  expect(result.before.ranges.fx.to).toBeLessThan(2);
  expect(result.before.ranges.right.to).toBeLessThan(200);
  expect(result.before.ranges.crypto.from).toBeGreaterThan(50000);
  expect(result.refused).toBe("unsupported_operation");
  expect(result.after_refusal).toEqual(result.before);
  expect(result.remaining).toEqual([{ scale: "right", text: "102.00" }, { scale: "fx", text: "1.08345" }]);
  expect(result.ids).not.toContain("crypto");
  expect(result.ranges.fx).toEqual(result.before.ranges.fx);
  expect(result.ranges.right).toEqual(result.before.ranges.right);
  expect(result.moved).toEqual({ scale: "rates", text: "1.08345", range: result.before.ranges.fx });
});

test("E08.2 instruments align by timestamp with explicit gaps and opt-in carry-forward", async ({ page }) => {
  await page.goto("/?runtimeTest=presentedFrame&backend=canvas2d");
  await wait_for_chart(page);
  const result = await page.evaluate(async () => {
    const { create_chart } = await import("/dist/charts_financial.js");
    const host = document.createElement("div");
    host.style.cssText = "width:720px;height:420px";
    document.body.append(host);
    const chart = await create_chart(host, { backend: "canvas2d" });
    const disjoint = await create_chart(host, { backend: "canvas2d" });
    // 2 January 2026 is a Friday.
    const day = d => Date.UTC(2026, 0, d) / 1000;
    const rows = entries => entries.map(([d, value]) => value === null ? { time: day(d) } : { time: day(d), value });
    const read = (target, series, slots) => {
      const range = [...Array(slots).keys()];
      const value = point => point?.value ?? null;
      return {
        exact: range.map(i => target.value_snapshot(i).find(entry => entry.series === series).value),
        carried: range.map(i => value(series.data_by_index(i, -1))),
        next: range.map(i => value(series.data_by_index(i, 1))),
      };
    };
    const anchors = (target, time) => {
      target.set_comparison_anchor(time);
      return target.comparison_legend_snapshot().map(entry => entry.anchor_value);
    };
    try {
      const crypto = chart.add_series("line");
      crypto.set_data(rows([2, 3, 4, 5, 6, 7, 8].map(d => [d, 100 + d])));
      // No weekend rows, and a declared gap for the missing Tuesday session.
      const equity = chart.add_series("line");
      equity.set_data(rows([[2, 50], [5, 51], [6, null], [7, 53], [8, 54]]));
      const listed_later = chart.add_series("line");
      listed_later.set_data(rows([[5, 200], [6, 201], [7, 202], [8, 203]]));

      const morning = disjoint.add_series("line");
      const afternoon = disjoint.add_series("line");
      const at = hour => day(2) + hour * 3600;
      morning.set_data([{ time: at(9), value: 1 }, { time: at(10), value: 2 }]);
      afternoon.set_data([{ time: at(14), value: 3 }, { time: at(15), value: 4 }]);

      return {
        equity: read(chart, equity, 7),
        listed_later: read(chart, listed_later, 7),
        weekend_anchor: anchors(chart, day(3)),
        gap_anchor: anchors(chart, day(6)),
        morning: read(disjoint, morning, 4),
        afternoon: read(disjoint, afternoon, 4),
        disjoint_anchor: anchors(disjoint, at(9)),
      };
    } finally {
      chart.remove();
      disjoint.remove();
      host.remove();
    }
  });

  expect(result.equity).toEqual({
    exact: [50, null, null, 51, null, 53, 54],
    carried: [50, 50, 50, 51, 51, 53, 54],
    next: [50, 51, 51, 51, 53, 53, 54],
  });
  expect(result.listed_later).toEqual({
    exact: [null, null, null, 200, 201, 202, 203],
    carried: [null, null, null, 200, 201, 202, 203],
    next: [200, 200, 200, 200, 201, 202, 203],
  });
  expect(result.weekend_anchor).toEqual([103, 50, null]);
  expect(result.gap_anchor).toEqual([106, 51, 201]);
  expect(result.morning.exact).toEqual([1, 2, null, null]);
  expect(result.morning.carried).toEqual([1, 2, 2, 2]);
  expect(result.afternoon.exact).toEqual([null, null, 3, 4]);
  expect(result.afternoon.carried).toEqual([null, null, 3, 4]);
  expect(result.disjoint_anchor).toEqual([1, null]);
});
