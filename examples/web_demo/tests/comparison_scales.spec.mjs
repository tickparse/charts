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
