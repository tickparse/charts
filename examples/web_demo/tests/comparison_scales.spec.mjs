import { writeFile } from "node:fs/promises";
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

test("E08.3 comparisons share one anchor and leave zero baselines off relative scales", async ({ page }, testInfo) => {
  await page.goto("/?runtimeTest=presentedFrame&backend=canvas2d");
  await wait_for_chart(page);
  const result = await page.evaluate(async () => {
    const { create_chart } = await import("/dist/charts_financial.js");
    const host = document.createElement("div");
    host.id = "comparison-host";
    host.style.cssText = "position:fixed;left:0;top:0;z-index:9999;width:720px;height:420px";
    document.body.append(host);
    const chart = await create_chart(host, { backend: "canvas2d" });
    const frames = () => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
    const at = i => 1_700_000_000 + i * 60;
    const rows = values => values.map((value, i) => value === null ? { time: at(i) } : { time: at(i), value });
    const add = values => {
      const series = chart.add_series("line");
      series.set_data(rows(values));
      return series;
    };
    // The zero series comes first, so scale-wide readouts have to look past it.
    const zero = add([0, 10, 5, 20]);
    const first = add([100, 110, 120, 130]);
    const second = add([50, 60, 45, 90]);
    const later = add([null, null, 200, 210]);
    chart.time_scale().fit_content();
    const series = [zero, first, second, later];
    // The y of each series after a 10% move from its expected base.
    const heights = async (mode, anchor, bases) => {
      chart.price_scale("right").apply_options({ mode });
      chart.set_comparison_anchor(anchor);
      await frames();
      return series.map((entry, i) => entry.price_to_coordinate(bases[i] * 1.1));
    };
    const legend = () => chart.comparison_legend_snapshot()
      .map(entry => [entry.anchor_value, entry.change, entry.percent_change]);
    const latest = () => chart.value_snapshot().map(entry => entry.value);
    const out = {};
    for (const [name, mode] of [["percentage", 2], ["indexed", 3]]) {
      out[name] = {
        start: await heights(mode, at(0), [1, 100, 50, 200]),
        start_legend: legend(),
        start_values: latest(),
        moved: await heights(mode, at(1), [10, 110, 60, 200]),
        moved_legend: legend(),
      };
    }
    out.raw = { heights: await heights(0, at(0), [1, 100, 50, 200]), values: latest() };
    await heights(2, at(0), [1, 100, 50, 200]);
    // Scrolling past a later series' first row must not give it a new base.
    const gap = () => later.price_to_coordinate(200) - first.price_to_coordinate(100);
    chart.time_scale().set_visible_logical_range({ from: 2.5, to: 3.5 });
    await frames();
    out.scrolled_gap = gap();
    chart.time_scale().fit_content();
    await frames();
    window.comparison_chart = chart;
    return out;
  });

  await page.mouse.move(300, 150);
  await page.screenshot({ path: testInfo.outputPath("zero-baseline.png"), clip: { x: 0, y: 0, width: 720, height: 420 } });
  await page.evaluate(() => {
    window.comparison_chart.remove();
    document.getElementById("comparison-host").remove();
  });

  for (const { start, start_legend, start_values, moved, moved_legend } of [result.percentage, result.indexed]) {
    // Zero has no percentage, so that series is not placed; the others meet at one height.
    expect(start[0]).toBeNull();
    for (const y of start.slice(2)) expect(y).toBeCloseTo(start[1], 6);
    expect(start_legend).toEqual([[0, 20, null], [100, 30, 30], [50, 40, 80], [null, null, null]]);
    expect(start_values).toEqual([20, 130, 90, 210]);
    // A nonzero anchor brings it back, and a later series keeps its first value as base.
    for (const y of [moved[0], ...moved.slice(2)]) expect(y).toBeCloseTo(moved[1], 6);
    expect(moved_legend[0]).toEqual([10, 10, 100]);
    expect(moved_legend[3]).toEqual([null, null, null]);
  }
  expect(result.scrolled_gap).toBeCloseTo(0, 6);
  expect(result.raw.values).toEqual([20, 130, 90, 210]);
  expect(result.raw.heights[0]).not.toBeNull();
  expect(Math.abs(result.raw.heights[1] - result.raw.heights[2])).toBeGreaterThan(1);
});

test("E08.4 log scales place nonpositive values and readouts stay raw across scale changes", async ({ page }) => {
  await page.goto("/?runtimeTest=presentedFrame&backend=canvas2d");
  await wait_for_chart(page);
  const result = await page.evaluate(async () => {
    const { create_chart } = await import("/dist/charts_financial.js");
    const host = document.createElement("div");
    host.style.cssText = "width:720px;height:420px";
    document.body.append(host);
    const announced = [];
    const chart = await create_chart(host, {
      backend: "canvas2d",
      // Count every point, so a wider axis in one mode cannot change the announced totals.
      accessibility: { data_scope: "all", messages: { series_position(label, position, total, point) { announced.push(point); return point; } } },
    });
    const frames = () => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
    const values = [-100, -10, -0.5, 0, 0.5, 10, 100];
    const rows = values.map((value, i) => ({ time: 1_700_000_000 + i * 60, value }));
    try {
      const series = chart.add_series("line");
      series.set_data(rows);
      const other = chart.add_series("line");
      other.set_data(rows.map(row => ({ time: row.time, value: row.value / 2 })));
      chart.time_scale().fit_content();
      const state = async mode => {
        chart.price_scale("right").apply_options({ mode });
        await frames();
        const y = values.map(value => series.price_to_coordinate(value));
        // Convert back before the keys below move the view.
        const back = y.map(coordinate => series.coordinate_to_price(coordinate));
        chart.accessibility().focus(0);
        const press = key => document.activeElement.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true }));
        // Start from the same point each time so every mode announces the same moves.
        press("End");
        press("Home");
        announced.length = 0;
        press("End");
        press("ArrowDown");
        press("ArrowUp");
        return {
          y,
          back,
          readouts: {
            data: series.data().map(row => row.value),
            last: series.last_value_data(true),
            snapshot: chart.value_snapshot(1).map(entry => [entry.value, entry.formatted_value]),
            announced: [...announced],
          },
        };
      };
      const states = [];
      // Every mode, then back to the start.
      for (const mode of [0, 1, 2, 3, 0]) states.push(await state(mode));
      return { values, states };
    } finally {
      chart.remove();
      host.remove();
    }
  });

  const [raw, ...changed] = result.states;
  expect(raw.readouts.data).toEqual(result.values);
  expect(raw.readouts.last.formatted).toBe("100.00");
  expect(raw.readouts.snapshot[0]).toEqual([-10, "\u221210.00"]);
  expect(raw.readouts.announced.length).toBeGreaterThan(0);
  for (const state of changed) expect(state.readouts).toEqual(raw.readouts);
  // Each mode keeps higher values higher and converts back to the same price, including
  // zero and negative prices on the log scale and the negative base on the relative ones.
  for (const state of result.states) {
    state.back.forEach((price, i) => expect(price).toBeCloseTo(result.values[i], 6));
    for (let i = 1; i < state.y.length; i++) expect(state.y[i]).toBeLessThanOrEqual(state.y[i - 1]);
    expect(state.y[0]).toBeGreaterThan(state.y.at(-1));
  }
});

test("E08.4 narrow themed comparisons stay keyboard readable beside Lightweight Charts", async ({ page }, info) => {
  await page.goto("/?runtimeTest=presentedFrame&backend=canvas2d");
  await wait_for_chart(page);
  const result = await page.evaluate(async () => {
    const { create_chart } = await import("/dist/charts_financial.js");
    const reference = await import("/node_modules/lightweight-charts/dist/lightweight-charts.standalone.production.mjs");
    const make_host = () => {
      const host = document.createElement("div");
      host.style.cssText = "width:360px;height:640px";
      document.body.append(host);
      return host;
    };
    const host = make_host();
    const ref_host = make_host();
    const labels = [];
    const chart = await create_chart(host, {
      width: 360, height: 640, autoSize: false, backend: "canvas2d", theme: "dark",
      accessibility: { messages: { series_position(label) { labels.push(label); return label; } } },
    });
    const baseline = reference.createChart(ref_host, { width: 360, height: 640 });
    const frames = () => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
    const rows = (base, step) => Array.from({ length: 60 }, (_, i) =>
      ({ time: 1_700_000_000 + i * 60, value: base * (1 + 0.08 * Math.sin(i / step) + i / 600) }));
    const instruments = [["Index", 4000, 9, "#2962ff"], ["Stock", 180, 5, "#e91e63"], ["Coin", 60_000, 3, "#ff9800"]];
    try {
      for (const [title, base, step, color] of instruments) {
        const options = { title, color };
        chart.add_series("line", options).set_data(rows(base, step));
        baseline.addSeries(reference.LineSeries, options).setData(rows(base, step));
      }
      const shots = {};
      const show = async mode => {
        chart.price_scale("right").apply_options({ mode });
        baseline.priceScale("right").applyOptions({ mode });
        chart.time_scale().fit_content();
        baseline.timeScale().fitContent();
        await frames();
      };
      await show(2);
      shots.dark = chart.take_screenshot().toDataURL();
      chart.apply_options({ theme: "light" });
      await frames();
      shots.light = chart.take_screenshot().toDataURL();
      shots.lightweight = baseline.takeScreenshot().toDataURL();

      chart.accessibility().focus(0);
      const press = key => document.activeElement.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true }));
      press("End");
      for (let i = 1; i < 3; i++) press("ArrowDown");
      for (let i = 1; i < 3; i++) press("ArrowUp");
      const reached = [...new Set(labels)];

      chart.series_order().forEach((series, i) => series.set_data(rows(10, instruments[i][2]).map(row =>
        ({ time: row.time, value: (row.value - 10) * (i + 1) * 10 }))));
      baseline.panes()[0].getSeries().forEach((series, i) => series.setData(chart.series_order()[i].data()));
      await show(1);
      shots.log_signed = chart.take_screenshot().toDataURL();
      shots.log_signed_lightweight = baseline.takeScreenshot().toDataURL();
      return { shots, reached };
    } finally {
      baseline.remove();
      chart.remove();
      host.remove();
      ref_host.remove();
    }
  });
  for (const [name, url] of Object.entries(result.shots)) {
    const body = Buffer.from(url.split(",")[1], "base64");
    await info.attach(`${name}.png`, { body, contentType: "image/png" });
    await writeFile(info.outputPath(`${name}.png`), body);
  }
  expect(result.reached).toHaveLength(3);
});
