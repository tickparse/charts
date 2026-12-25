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

test("E07.1 catalog matches callable native plots and first valid bars", async ({ page }) => {
  await page.goto("/?runtimeTest=presentedFrame&backend=canvas2d");
  await wait_for_chart(page);
  const entries = await page.evaluate(async () => {
    const api = await import("/dist/charts_financial.js");
    const chart = window.__chart;
    const price = chart.add_series("line");
    const volume = chart.add_series("histogram");
    const rows = [10, 12, 14, 16].map((value, i) => ({ time: 1_700_000_000 + 60 * i, value }));
    price.set_data(rows);
    volume.set_data(rows.map(({ time, value }) => ({ time, value: value * 10 })));
    const create = {
      sma: period => [chart.add_sma(price, period)],
      ema: period => [chart.add_ema(price, period)],
      volume: period => chart.add_volume(price, period, volume),
    };
    return api.financial_capabilities().studies.filter(kind => Object.hasOwn(create, kind)).map(kind => {
      const schema = chart.indicator_schema(kind, 3);
      const period = schema.parameters.find(p => p.name === "period");
      const actual = create[kind](period.default).map(output => {
        const first = output.data().find(bar => Number.isFinite(bar.value));
        return {
          kind: output.indicator_info().kind,
          pane: output.pane_index() === price.pane_index() ? "source" : "separate",
          plot_type: output.series_type(),
          warm_up_bars: rows.findIndex(row => row.time === first?.time) + 1,
        };
      });
      return { schema, period, actual };
    });
  });
  expect(entries.map(entry => entry.schema.kind)).toEqual(["sma", "ema", "volume"]);
  for (const { schema, period, actual } of entries) {
    const { catalog, kind } = schema;
    const volume = kind === "volume";
    expect(period).toMatchObject({ default: 3, min: 1, max: 1_000_000, parameter_type: "integer" });
    expect(schema.outputs.map(output => output.name)).toEqual(volume ? ["Volume", "MA"] : [kind.toUpperCase()]);
    expect(catalog).toMatchObject({
      version: 1, category: volume ? "volume" : "trend", levels: [], requires_volume: volume,
      allowed_sources: ["open", "high", "low", "close", "hl2", "hlc3", "ohlc4", "hlcc4"],
      recommended_pane: volume ? "separate" : "source",
    });
    expect(actual).toEqual(catalog.plots.map(plot => ({ ...plot, kind, pane: catalog.recommended_pane })));
  }
});

test("E07.2 binding ids distinguish two EMAs on one source", async ({ page }) => {
  await page.goto("/?runtimeTest=presentedFrame&backend=canvas2d");
  await wait_for_chart(page);
  const result = await page.evaluate(() => {
    const chart = window.__chart;
    const price = chart.add_series("line");
    const start = 1_700_000_000;
    price.set_data([10, 12, 14].map((value, i) => ({ time: start + i * 60, value })));
    const [fast] = chart.add_indicator(price, "ema", { period: 2, input_source: "hl2" });
    const [slow] = chart.add_indicator(price, "ema", { period: 3 });
    const a = fast.indicator_info().binding_id;
    const b = slow.indicator_info().binding_id;
    const inspect = id => {
      const info = chart.indicator_binding(id);
      return info && [info.kind, info.parameters.period, info.source === price, info.binding_id === id];
    };
    const before = [inspect(a), inspect(b)];
    const input = chart.indicator_binding(a).source_input;
    const removed = [];
    chart.subscribe_series_removed(({ series }) => removed.push(series.id));
    const removal = [price.id, a + 2 ** 32, a, a].map(id => chart.remove_indicator_binding(id));
    price.update({ time: start + 180, value: 18 });
    const errors = [];
    for (const operation of [
      () => chart.add_indicator(fast, "ema"),
      () => chart.add_indicator(price, "missing"),
      () => chart.add_indicator(price, "volume"),
      () => chart.add_indicator(price, "ema", { period: 2 ** 32 + 1 }),
    ]) {
      try { operation(); } catch (error) { errors.push(error.code); }
    }
    const volume = chart.add_series("histogram");
    const [histogram, average] = chart.add_indicator(price, "volume", { volume_source: volume });
    const invalidSecondary = chart.remove_indicator_binding(average.id);
    const owner = chart.indicator_binding(histogram.id);
    return {
      a, b, before, input, removed, removal, errors, after: [inspect(a), inspect(b)], tip: slow.data().at(-1).value,
      volume: [invalidSecondary, owner.volume_source === volume, owner.parameters.period, owner.output_count],
    };
  });
  expect(result.a).not.toBe(result.b);
  expect(result.input).toBe("hl2");
  expect(result.before).toEqual([["ema", 2, true, true], ["ema", 3, true, true]]);
  expect(result.removal).toEqual([false, false, true, false]);
  expect(result.removed).toEqual([result.a]);
  expect(result.after).toEqual([null, result.before[1]]);
  expect(result.tip).toBe(15);
  expect(result.volume).toEqual([false, true, 14, 2]);
  expect(result.errors).toEqual(["invalid_handle", "invalid_options", "invalid_options", "invalid_options"]);
});

test("E07.3 parameter edits preserve handles, styles and restored state", async ({ page }) => {
  await page.goto("/?runtimeTest=presentedFrame&backend=canvas2d");
  await wait_for_chart(page);
  const result = await page.evaluate(async () => {
    const { create_chart } = await import("/dist/charts_financial.js");
    const hosts = [];
    const make = async () => {
      const host = document.createElement("div");
      host.style.cssText = "width:600px;height:400px";
      document.body.append(host);
      const chart = await create_chart(host, { backend: "canvas2d" });
      hosts.push({ chart, host });
      const price = chart.add_series("line");
      const volume = chart.add_series("histogram");
      const rows = [10, 12, 14, 18].map((value, i) => ({ time: 1_700_000_000 + 60 * i, value }));
      price.set_data(rows);
      volume.set_data(rows);
      return { chart, price, volume };
    };
    try {
      const { chart, price, volume } = await make();
      const ema = chart.add_ema(price, 2, { title: "Mine" });
      const [histogram, average] = chart.add_volume(price, 2, volume);
      ema.set_indicator_output_style({ line_color: "#ff0000", line_width: 3, visible: false });
      histogram.set_indicator_output_style({ visible: false });
      const snapshot = series => series.map(output => {
        const { parameters, style } = output.indicator_info();
        return { parameters, style, tip: output.data().at(-1).value };
      });
      const outputs = [ema, histogram, average];
      const before = snapshot(outputs);
      const id = ema.indicator_info().binding_id;
      const errors = [];
      for (const [binding, patch] of [
        [id, { period: 0 }], [id, { period: 1.5 }], [id, { exponential: false }],
        [average.id, { period: 3 }], [id + 2 ** 32, { period: 3 }],
      ]) {
        try { chart.update_indicator(binding, patch); } catch (error) { errors.push(error.code); }
      }
      const rejected = snapshot(outputs);
      chart.update_indicator(id, { period: 3 });
      chart.update_indicator(histogram.id, { period: 3, exponential: false });
      const after = snapshot(outputs);
      const stable = outputs.every(output => chart.series_order().includes(output));
      const restored = (await make()).chart;
      restored.import_state(chart.export_state());
      const roundTrip = snapshot(restored.series_order().filter(output => output.indicator_info()));
      return { before, errors, rejected, after, stable, roundTrip, title: ema.options().title };
    } finally {
      for (const { chart, host } of hosts) { chart.remove(); host.remove(); }
    }
  });
  expect(result.errors).toEqual(["invalid_options", "invalid_options", "invalid_options", "invalid_handle", "invalid_handle"]);
  expect(result.rejected).toEqual(result.before);
  expect(result.stable).toBe(true);
  expect(result.title).toBe("Mine");
  expect(result.after.map(output => output.style)).toEqual(result.before.map(output => output.style));
  expect(result.after.map(output => output.style.visible)).toEqual([false, false, true]);
  expect(result.after.map(output => output.parameters.period)).toEqual([3, 3, 3]);
  expect(result.after[2].parameters.exponential).toBe(false);
  expect(result.after[0].tip).toBe(15);
  expect(result.after[2].tip).toBeCloseTo(44 / 3, 10);
  expect(result.roundTrip).toEqual(result.after);
});

test("E07.4 study chains reject cycles before restore and cascade on removal", async ({ page }) => {
  await page.goto("/?runtimeTest=presentedFrame&backend=canvas2d");
  await wait_for_chart(page);
  const result = await page.evaluate(async () => {
    const { create_chart } = await import("/dist/charts_financial.js");
    const charts = [];
    const make = async () => {
      const host = document.createElement("div");
      host.style.cssText = "width:600px;height:400px";
      document.body.append(host);
      const chart = await create_chart(host, { backend: "canvas2d" });
      charts.push({ host, chart });
      const source = chart.add_series("line");
      source.set_data([10, 12, 14, 18].map((value, i) => ({ time: 1_700_000_000 + 60 * i, value })));
      return { chart, source };
    };
    try {
      const { chart, source } = await make();
      const sma = chart.add_sma(source, 2);
      const ema = chart.add_ema(sma, 2);
      const [bars, average] = chart.add_volume(sma, 2, sma);
      const sibling = chart.add_ema(source, 2);
      const state = chart.export_state();
      const target = await make();
      const before = JSON.stringify(target.chart.export_state());
      const rejected = [];
      for (const [index, key, study] of [[0, "source", 0], [0, "source", 1], [2, "volume_source", 2]]) {
        const bad = structuredClone(state);
        bad.indicators[index][key] = { kind: "output", study, output: 0 };
        try { target.chart.import_state(bad); } catch (error) {
          rejected.push([error.code, JSON.stringify(target.chart.export_state()) === before]);
        }
      }
      target.chart.import_state(state);
      const restored = target.chart.series_order().filter(output => output.indicator_info());
      const snapshot = series => series.map(output => output.data().at(-1).value);
      const initial = snapshot([sma, ema, bars, average, sibling]);
      const roundTrip = snapshot(restored);
      source.update({ time: 1_700_000_060, value: 18 });
      const corrected = snapshot([sma, ema, bars, average, sibling]);
      const removed = [];
      chart.subscribe_series_removed(({ series }) => removed.push(series.id));
      chart.remove_indicator_binding(sma.id);
      return {
        rejected, initial, roundTrip, corrected, removed,
        expected: [sma, ema, bars, average].map(output => output.id),
        live: chart.series_order().map(output => output.id), retained: [source.id, sibling.id],
      };
    } finally {
      for (const { chart, host } of charts) { chart.remove(); host.remove(); }
    }
  });
  expect(result.rejected).toEqual(Array(3).fill(["invalid_data", true]));
  expect(result.roundTrip).toEqual(result.initial);
  expect(result.initial[1]).toBeCloseTo(44 / 3, 10);
  expect(result.corrected[1]).toBeCloseTo(47 / 3, 10);
  expect(result.corrected[3]).toBeCloseTo(47 / 3, 10);
  expect(result.removed.sort()).toEqual(result.expected.sort());
  expect(result.live).toEqual(result.retained);
});

test("E07.5 multi-output faults and removal are binding-local", async ({ page }) => {
  await page.goto("/?runtimeTest=presentedFrame&backend=canvas2d");
  await wait_for_chart(page);
  const result = await page.evaluate(() => {
    const chart = window.__chart;
    const price = chart.add_series("line");
    price.set_data([{ time: 1_700_000_000, value: 1 }]);
    const faults = [];
    chart.subscribe_custom_study_fault(event => faults.push(event));
    chart.register_custom_study({
      type: "test.pair", version: 1, title: "Pair",
      parameters: [{ name: "fail", parameter_type: "boolean", default: false }],
      outputs: ["first", "second"].map(name => ({ name, plot: "line", pane: "price" })),
      init: params => params,
      rebuild: ({ fail }, ctx) => {
        for (let i = ctx.from; i < ctx.length; i++) {
          ctx.outputs[0][i - ctx.from] = ctx.close[i];
          if (fail && i === 1) throw new Error("second plot failed");
          ctx.outputs[1][i - ctx.from] = ctx.close[i] * 2;
        }
      },
    });
    const bad = chart.add_custom_study("test.pair", price, { fail: true });
    const good = chart.add_custom_study("test.pair", price);
    const dependent = chart.add_sma(bad[0], 1);
    const survivor = chart.add_sma(good[1], 1);
    const describe = output => {
      const info = output.indicator_info();
      return [info.binding_id, info.output_index, info.output_name, info.output_count];
    };
    const ownership = [...bad, ...good].map(describe);
    const initial = [...bad, dependent].map(output => output.data().at(-1).value);
    good[0].set_indicator_output_style({ visible: false });
    price.update({ time: 1_700_000_060, value: 2 });
    price.update({ time: 1_700_000_120, value: 3 });
    const cleared = [...bad, dependent].every(output => output.data().every(row => row.value === undefined));
    const removed = [];
    chart.subscribe_series_removed(({ series }) => removed.push(series.id));
    chart.remove_series(bad[1]);
    price.update({ time: 1_700_000_180, value: 4 });
    return {
      ownership, initial, faults, cleared, removed, expected: [...bad, dependent].map(output => output.id),
      bad: bad[0].id, good: good[0].id, visible: good.map(output => output.indicator_output_style().visible),
      tips: [...good, survivor].map(output => output.data().at(-1).value),
    };
  });
  expect(result.bad).not.toBe(result.good);
  expect(result.ownership).toEqual([result.bad, result.good].flatMap(id => [
    [id, 0, "first", 2], [id, 1, "second", 2],
  ]));
  expect(result.faults).toEqual([{ binding: result.bad, message: "second plot failed" }]);
  expect(result.initial).toEqual([1, 2, 1]);
  expect(result.cleared).toBe(true);
  expect(result.removed.sort()).toEqual(result.expected.sort());
  expect(result.visible).toEqual([false, true]);
  expect(result.tips).toEqual([4, 8, 8]);
});

test("E07.6a adding a study preserves the underlying drawing document", async ({ page }) => {
  await page.goto("/?runtimeTest=presentedFrame&backend=canvas2d");
  await wait_for_chart(page);
  const { plain, studies } = await page.evaluate(() => {
    const chart = window.__chart;
    chart.add_drawing("trend_line", [{ logical: 1, price: 1.125 }, { logical: 3, price: 2.25 }], {
      color: "#ff0000", width: 3,
    });
    const plain = chart.export_state();
    chart.add_ema(window.__main, 3);
    return { plain, studies: chart.export_state() };
  });
  expect(plain.schema_version).toBe(1);
  expect(plain.drawings).toHaveLength(1);
  expect(studies.schema_version).toBe(3);
  expect(studies.indicators).toHaveLength(1);
  expect(studies.drawings).toEqual(plain.drawings);
  expect(studies.panes).toEqual(plain.panes);
});

test("E07.6b RSI matches Wilder changes through edits, replay and restore", async ({ page }) => {
  await page.goto("/?runtimeTest=presentedFrame&backend=canvas2d");
  await wait_for_chart(page);
  const result = await page.evaluate(async () => {
    const { create_chart, financial_capabilities } = await import("/dist/charts_financial.js");
    const hosts = [];
    const make = async () => {
      const host = document.createElement("div");
      host.style.cssText = "width:600px;height:400px";
      document.body.append(host);
      const chart = await create_chart(host, { backend: "canvas2d" });
      hosts.push({ chart, host });
      return { chart, price: chart.add_series("line") };
    };
    try {
      const { chart, price } = await make();
      const rows = [10, 12, 11, 14, 13, 13, 16].map((value, i) => ({ time: 1_700_000_000 + 60 * i, value }));
      price.set_data(rows.slice(0, 4));
      const [rsi] = chart.add_indicator(price, "rsi", { period: 3 });
      const id = rsi.indicator_info().binding_id;
      const values = output => output.data().map(row => row.value);
      for (const row of rows.slice(4)) price.update(row);
      const initial = values(rsi);
      price.update({ ...rows[6], value: 13 });
      const replaced = values(rsi);
      price.update(rows[6]);
      price.update({ ...rows[2], value: 12 });
      const corrected = values(rsi);
      const batch = await make();
      batch.price.set_data(rows.map((row, i) => i === 2 ? { ...row, value: 12 } : row));
      batch.chart.import_state(chart.export_state());
      const restored = batch.chart.series_order().find(output => output.indicator_info()?.kind === "rsi");
      chart.set_replay_clock_micros(rows[4].time * 1e6);
      const replay = values(rsi);
      chart.set_replay_clock_micros(null);
      const resumed = values(rsi);
      chart.update_indicator(id, { period: 2 });
      return {
        supported: financial_capabilities().studies.includes("rsi"),
        schema: chart.indicator_schema("rsi", 3), pane: rsi.pane_index(),
        initial, replaced, corrected, replay, resumed, restored: values(restored),
        edited: values(rsi), period: chart.indicator_binding(id).parameters.period,
        removed: chart.remove_indicator_binding(id),
      };
    } finally {
      for (const { chart, host } of hosts) { chart.remove(); host.remove(); }
    }
  });
  expect(result.supported).toBe(true);
  expect(result.schema.catalog).toMatchObject({
    category: "momentum", recommended_pane: "separate", requires_volume: false,
    levels: [30, 70], plots: [{ plot_type: "line", warm_up_bars: 4 }],
  });
  expect(result.pane).toBeGreaterThan(0);
  expect(result.initial).toHaveLength(4);
  [500 / 6, 200 / 3, 200 / 3, 12100 / 141].forEach((value, i) =>
    expect(result.initial[i]).toBeCloseTo(value, 10));
  expect(result.replaced.at(-1)).toBeCloseTo(200 / 3, 10);
  expect(result.corrected[0]).toBe(100);
  expect(result.restored).toEqual(result.corrected);
  expect(result.replay).toEqual(result.corrected.slice(0, 2));
  expect(result.resumed).toEqual(result.corrected);
  expect(result.period).toBe(2);
  expect(result.edited).toHaveLength(5);
  expect(result.removed).toBe(true);
});

test("E07.7 MACD keeps three outputs aligned through repair, replay and restore", async ({ page }) => {
  await page.goto("/?runtimeTest=presentedFrame&backend=canvas2d");
  await wait_for_chart(page);
  const result = await page.evaluate(async () => {
    const { create_chart } = await import("/dist/charts_financial.js");
    const hosts = [];
    const make = async () => {
      const host = document.createElement("div");
      host.style.cssText = "width:600px;height:400px";
      document.body.append(host);
      const chart = await create_chart(host, { backend: "canvas2d" });
      hosts.push({ chart, host });
      return { chart, price: chart.add_series("line") };
    };
    try {
      const { chart, price } = await make();
      const rows = [1, 2, 3, 5, 4, 7].map((value, i) => ({ time: 1_700_000_000 + 60 * i, value }));
      price.set_data(rows.slice(0, 3));
      const outputs = chart.add_indicator(price, "macd", { fast: 2, slow: 3, signal: 2 });
      const [line, signal, histogram] = outputs;
      const id = line.indicator_info().binding_id;
      const read = series => series.map(output => output.data().map(row => row.value));
      for (const row of rows.slice(3)) price.update(row);
      const initial = read(outputs);
      price.update({ ...rows[5], value: 4 });
      const replaced = read(outputs);
      price.update(rows[5]);
      price.update({ ...rows[2], value: 4 });
      const corrected = read(outputs);
      chart.set_replay_clock_micros(rows[3].time * 1e6);
      const replay = read(outputs);
      chart.set_replay_clock_micros(null);
      histogram.set_indicator_output_style({ visible: false });
      const errors = [];
      for (const patch of [{ fast: 3 }, { signal: 0 }, { slow: 2 ** 32 + 5 }]) {
        try { chart.update_indicator(id, patch); } catch (error) { errors.push(error.code); }
      }
      const unchanged = read(outputs);
      chart.update_indicator(id, { signal: 3 });
      const edited = read(outputs);
      const target = await make();
      target.price.set_data(rows.map((row, i) => i === 2 ? { ...row, value: 4 } : row));
      target.chart.import_state(chart.export_state());
      const restored = target.chart.series_order().filter(output => output.indicator_info());
      const snapshot = {
        initial, replaced, corrected, replay, unchanged, errors, edited, restored: read(restored),
        visible: restored.map(output => output.indicator_output_style().visible),
        catalog: chart.indicator_schema("macd").catalog,
        params: chart.indicator_binding(id).parameters,
        pane: line.pane_index(), shared: outputs.every(output => output.pane_index() === line.pane_index()
          && output.indicator_info().binding_id === id),
        plots: outputs.map(output => output.series_type()),
        names: outputs.map(output => output.indicator_info().output_name),
        signalIndex: signal.indicator_info().output_index,
      };
      chart.remove_indicator_binding(id);
      return { ...snapshot, remaining: chart.series_order().length };
    } finally {
      for (const { chart, host } of hosts) { chart.remove(); host.remove(); }
    }
  });
  expect(result.plots).toEqual(["line", "line", "histogram"]);
  expect(result.names).toEqual(["MACD", "Signal", "Histogram"]);
  expect(result.catalog.plots.map(plot => plot.warm_up_bars)).toEqual([26, 34, 34]);
  expect(result.signalIndex).toBe(1);
  expect(result.pane).toBeGreaterThan(0);
  expect(result.shared).toBe(true);
  expect(result.initial.map(column => column.length)).toEqual([4, 3, 3]);
  expect(result.initial[0][0]).toBeCloseTo(0.5, 10);
  expect(result.initial[0][1]).toBeCloseTo(2 / 3, 10);
  expect(result.initial[1][0]).toBeCloseTo(7 / 12, 10);
  expect(result.initial[2][0]).toBeCloseTo(1 / 12, 10);
  expect(result.replaced[2].at(-1)).not.toBe(result.initial[2].at(-1));
  expect(result.corrected[0][0]).toBeCloseTo(5 / 6, 10);
  expect(result.replay).toEqual(result.corrected.map((column, i) => column.slice(0, i === 0 ? 2 : 1)));
  expect(result.errors).toEqual(Array(3).fill("invalid_options"));
  expect(result.unchanged).toEqual(result.corrected);
  expect(result.params).toMatchObject({ fast: 2, slow: 3, signal: 3 });
  expect(result.edited.map(column => column.length)).toEqual([4, 2, 2]);
  expect(result.restored).toEqual(result.edited);
  expect(result.visible).toEqual([true, true, false]);
  expect(result.remaining).toBe(1);
});

test("E07.8 Bollinger Bands use population variance and preserve each line", async ({ page }) => {
  await page.goto("/?runtimeTest=presentedFrame&backend=canvas2d");
  await wait_for_chart(page);
  const result = await page.evaluate(async () => {
    const { create_chart } = await import("/dist/charts_financial.js");
    const host = document.createElement("div");
    host.style.cssText = "width:600px;height:400px";
    document.body.append(host);
    const chart = await create_chart(host, { backend: "canvas2d" });
    try {
      const price = chart.add_series("line");
      const rows = [1, 3, 5, 7].map((value, i) => ({ time: 1_700_000_000 + 60 * i, value }));
      price.set_data(rows.slice(0, 2));
      const [mtf] = chart.add_mtf_indicator(price, 300, "bollinger");
      const defaults = mtf.indicator_info().parameters;
      chart.remove_indicator_binding(mtf.indicator_info().binding_id);
      const lines = chart.add_indicator(price, "bollinger", { period: 2, deviation: 1.5 });
      const id = lines[0].indicator_info().binding_id;
      const read = outputs => outputs.map(line => line.data().map(row => row.value));
      rows.slice(2).forEach(row => price.update(row));
      const appended = read(lines);
      price.update({ ...rows[3], value: 5 });
      const replaced = read(lines);
      price.update({ ...rows[1], value: 1 });
      const corrected = read(lines);
      chart.set_replay_clock_micros(rows[2].time * 1e6);
      const replay = read(lines);
      chart.set_replay_clock_micros(null);
      const errors = [];
      for (const deviation of [-1, NaN, Infinity, "2"]) {
        try { chart.update_indicator(id, { deviation }); } catch (error) { errors.push(error.code); }
      }
      const unchanged = read(lines);
      chart.update_indicator(id, { deviation: 0.5 });
      lines[1].set_indicator_output_style({ visible: false });
      const edited = read(lines);
      const source = lines.every(line => line.pane_index() === price.pane_index());
      const state = chart.export_state();
      const names = lines.map(line => line.indicator_info().output_name);
      chart.remove_indicator_binding(id);
      const remaining = chart.series_order().length;
      chart.import_state(state);
      const restored = chart.series_order().filter(line => line.indicator_info());
      return {
        defaults, names, source, appended, replaced, corrected, replay, errors, unchanged, edited, remaining,
        restored: read(restored), visible: restored.map(line => line.indicator_output_style().visible),
        params: restored[0].indicator_info().parameters, catalog: chart.indicator_schema("bollinger").catalog,
      };
    } finally {
      chart.remove();
      host.remove();
    }
  });
  expect(result.defaults).toMatchObject({ period: 20, deviation: 2 });
  expect(result.names).toEqual(["Upper", "Middle", "Lower"]);
  expect(result.source).toBe(true);
  expect(result.catalog.plots).toEqual(Array(3).fill({ plot_type: "line", warm_up_bars: 20 }));
  expect(result.appended).toEqual([[3.5, 5.5, 7.5], [2, 4, 6], [0.5, 2.5, 4.5]]);
  expect(result.replaced.map(line => line.at(-1))).toEqual([5, 5, 5]);
  expect(result.corrected).toEqual([[1, 6, 5], [1, 3, 5], [1, 0, 5]]);
  expect(result.replay).toEqual(result.corrected.map(line => line.slice(0, 2)));
  expect(result.errors).toEqual(Array(4).fill("invalid_options"));
  expect(result.unchanged).toEqual(result.corrected);
  expect(result.edited).toEqual([[1, 4, 5], [1, 3, 5], [1, 2, 5]]);
  expect(result.remaining).toBe(1);
  expect(result.restored).toEqual(result.edited);
  expect(result.visible).toEqual([true, false, true]);
  expect(result.params).toMatchObject({ period: 2, deviation: 0.5 });
});

test("E07.9 ATR counts overnight gaps and repairs the following true range", async ({ page }) => {
  await page.goto("/?runtimeTest=presentedFrame&backend=canvas2d");
  await wait_for_chart(page);
  const result = await page.evaluate(async () => {
    const { create_chart } = await import("/dist/charts_financial.js");
    const host = document.createElement("div");
    host.style.cssText = "width:600px;height:400px";
    document.body.append(host);
    const chart = await create_chart(host, { backend: "canvas2d" });
    try {
      const price = chart.add_series("candlestick");
      const rows = [[12, 10, 11], [17, 15, 16], [16, 14, 15], [11, 10, 10]]
        .map(([high, low, close], i) => ({ time: 1_700_000_000 + i * 86400, open: close, high, low, close }));
      price.set_data(rows.slice(0, 2));
      const [atr] = chart.add_indicator(price, "atr", { period: 2 });
      const id = atr.indicator_info().binding_id;
      const read = line => line.data().map(row => row.value);
      rows.slice(2).forEach(row => price.update(row));
      const appended = read(atr);
      chart.set_indicator_input_source(atr, "high");
      const priorHigh = read(atr);
      chart.set_indicator_input_source(atr, "close");
      price.update({ ...rows[3], open: 14, high: 15, low: 12, close: 14 });
      const replaced = read(atr);
      price.update(rows[3]);
      price.update({ ...rows[1], open: 19, high: 20, low: 18, close: 19 });
      const corrected = read(atr);
      chart.set_replay_clock_micros(rows[2].time * 1e6);
      const replay = read(atr);
      chart.set_replay_clock_micros(null);
      chart.update_indicator(id, { period: 3 });
      const edited = read(atr);
      const state = chart.export_state();
      const pane = atr.pane_index();
      chart.remove_indicator_binding(id);
      chart.import_state(state);
      const restored = chart.series_order().find(line => line.indicator_info());
      return { appended, priorHigh, replaced, corrected, replay, edited, pane, restored: read(restored),
        name: restored.indicator_info().output_name, catalog: chart.indicator_schema("atr").catalog };
    } finally {
      chart.remove();
      host.remove();
    }
  });
  expect(result.name).toBe("ATR");
  expect(result.pane).toBeGreaterThan(0);
  expect(result.catalog.plots).toEqual([{ plot_type: "line", warm_up_bars: 14 }]);
  expect(result.appended).toEqual([4, 3, 4]);
  expect(result.priorHigh).toEqual([3.5, 3.25, 4.625]);
  expect(result.replaced).toEqual([4, 3, 3]);
  // The corrected high and close make true ranges 2, 9, 5, 5.
  expect(result.corrected).toEqual([5.5, 5.25, 5.125]);
  expect(result.replay).toEqual([5.5, 5.25]);
  expect(result.edited[0]).toBeCloseTo(16 / 3, 10);
  expect(result.edited[1]).toBeCloseTo(47 / 9, 10);
  expect(result.restored).toEqual(result.edited);
});

test("E07.11 stochastic reads high and low, repairs, edits and restores", async ({ page }) => {
  await page.goto("/?runtimeTest=presentedFrame&backend=canvas2d");
  await wait_for_chart(page);
  const result = await page.evaluate(async () => {
    const { create_chart } = await import("/dist/charts_financial.js");
    const host = document.createElement("div");
    host.style.cssText = "width:600px;height:400px";
    document.body.append(host);
    const chart = await create_chart(host, { backend: "canvas2d" });
    try {
      const price = chart.add_series("candlestick");
      const rows = [[10, 6, 8], [12, 8, 11], [11, 7, 9], [13, 9, 13], [12, 10, 10]]
        .map(([high, low, close], i) => ({ time: 1_700_000_000 + i * 60, open: close, high, low, close }));
      price.set_data(rows.slice(0, 4));
      const outputs = chart.add_indicator(price, "stochastic", { period: 3, smooth: 1, signal: 2 });
      const id = outputs[0].indicator_info().binding_id;
      const read = () => outputs.map(line => line.data().map(row => row.value));
      price.update(rows[4]);
      const appended = read();
      price.update({ ...rows[1], high: 20 });
      const corrected = read();
      chart.set_replay_clock_micros(rows[3].time * 1e6);
      const replay = read();
      chart.set_replay_clock_micros(null);
      chart.update_indicator(id, { smooth: 2 });
      const edited = read();
      const state = chart.export_state();
      const pane = outputs[0].pane_index();
      chart.remove_indicator_binding(id);
      chart.import_state(state);
      const restored = chart.series_order().filter(line => line.indicator_info())
        .map(line => line.data().map(row => row.value));
      return { appended, corrected, replay, edited, restored, pane,
        catalog: chart.indicator_schema("stochastic").catalog };
    } finally {
      chart.remove();
      host.remove();
    }
  });
  const close = (actual, expected) => {
    expect(actual.map(line => line.length)).toEqual(expected.map(line => line.length));
    actual.flat().forEach((value, i) => expect(value).toBeCloseTo(expected.flat()[i], 10));
  };
  expect(result.pane).toBeGreaterThan(0);
  expect(result.catalog.levels).toEqual([20, 80]);
  expect(result.catalog.plots.map(plot => plot.warm_up_bars)).toEqual([16, 18]);
  // Ranges are 6-12, 7-13 and 7-13 for the last three rows.
  close(result.appended, [[50, 100, 50], [75, 75]]);
  // The corrected high widens the ranges of rows two and three to 6-20 and 7-20.
  close(result.corrected, [[300 / 14, 600 / 13, 50], [(300 / 14 + 600 / 13) / 2, (600 / 13 + 50) / 2]]);
  close(result.replay, [result.corrected[0].slice(0, 2), result.corrected[1].slice(0, 1)]);
  close(result.edited, [[(300 / 14 + 600 / 13) / 2, (600 / 13 + 50) / 2],
    [(300 / 14 + 600 / 13 + 600 / 13 + 50) / 4]]);
  close(result.restored, result.edited);
});

test("E07.16 DEMA seeds both layers and repairs, replays, edits and restores", async ({ page }) => {
  await page.goto("/?runtimeTest=presentedFrame&backend=canvas2d");
  await wait_for_chart(page);
  const result = await page.evaluate(async () => {
    const { create_chart } = await import("/dist/charts_financial.js");
    const host = document.createElement("div");
    host.style.cssText = "width:600px;height:400px";
    document.body.append(host);
    const chart = await create_chart(host, { backend: "canvas2d" });
    try {
      const price = chart.add_series("line");
      const rows = [1, 2, 4, 7, 11].map((value, i) => ({ time: 1_700_000_000 + i * 60, value }));
      price.set_data(rows.slice(0, 4));
      const [line] = chart.add_indicator(price, "dema", { period: 2 });
      const id = line.indicator_info().binding_id;
      const read = () => line.data().map(row => row.value);
      price.update(rows[4]);
      const appended = read();
      price.update({ ...rows[2], value: 10 });
      const corrected = read();
      chart.set_replay_clock_micros(rows[3].time * 1e6);
      const replay = read();
      chart.set_replay_clock_micros(null);
      chart.update_indicator(id, { period: 1 });
      const edited = read();
      const state = chart.export_state();
      const pane = line.pane_index();
      chart.remove_indicator_binding(id);
      chart.import_state(state);
      const restored = chart.series_order().filter(series => series.indicator_info())[0]
        .data().map(row => row.value);
      return { appended, corrected, replay, edited, restored, pane,
        catalog: chart.indicator_schema("dema").catalog };
    } finally {
      chart.remove();
      host.remove();
    }
  });
  const close = (actual, expected) => {
    expect(actual.length).toBe(expected.length);
    actual.forEach((value, i) => expect(value).toBeCloseTo(expected[i], 10));
  };
  expect(result.pane).toBe(0);
  expect(result.catalog.plots.map(plot => plot.warm_up_bars)).toEqual([27]);
  close(result.appended, [4, 185 / 27, 874 / 81]);
  close(result.corrected, [10, 215 / 27, 880 / 81]);
  close(result.replay, [10, 215 / 27]);
  close(result.edited, [1, 2, 10, 7, 11]);
  close(result.restored, result.edited);
});

test("E07.18 VWMA follows price and volume corrections, replay, edits and restore", async ({ page }) => {
  await page.goto("/?runtimeTest=presentedFrame&backend=canvas2d");
  await wait_for_chart(page);
  const result = await page.evaluate(async () => {
    const { create_chart } = await import("/dist/charts_financial.js");
    const host = document.createElement("div");
    host.style.cssText = "width:600px;height:400px";
    document.body.append(host);
    const chart = await create_chart(host, { backend: "canvas2d" });
    try {
      const at = (value, i) => ({ time: 1_700_000_000 + i * 60, value });
      const rows = [1, 2, 4, 7, 11].map(at);
      const volumes = [1, 3, 1, 2, 2].map(at);
      const price = chart.add_series("line");
      const volume = chart.add_series("histogram");
      price.set_data(rows.slice(0, 4));
      volume.set_data(volumes.slice(0, 4));
      let missing;
      try {
        chart.add_indicator(price, "vwma", { period: 2 });
      } catch (error) {
        missing = error.code;
      }
      const [line] = chart.add_indicator(price, "vwma", { period: 2, volume_source: volume });
      const id = line.indicator_info().binding_id;
      const read = () => line.data().map(row => row.value);
      price.update(rows[4]);
      volume.update(volumes[4]);
      const appended = read();
      price.update({ ...rows[2], value: 10 });
      volume.update({ ...volumes[2], value: 3 });
      const corrected = read();
      chart.set_replay_clock_micros(rows[3].time * 1e6);
      const replay = read();
      chart.set_replay_clock_micros(null);
      chart.update_indicator(id, { period: 1 });
      const edited = read();
      const state = chart.export_state();
      const pane = line.pane_index();
      chart.remove_indicator_binding(id);
      chart.import_state(state);
      const restored = chart.series_order().filter(series => series.indicator_info())[0]
        .data().map(row => row.value);
      return { missing, appended, corrected, replay, edited, restored, pane,
        catalog: chart.indicator_schema("vwma").catalog };
    } finally {
      chart.remove();
      host.remove();
    }
  });
  const close = (actual, expected) => {
    expect(actual.length).toBe(expected.length);
    actual.forEach((value, i) => expect(value).toBeCloseTo(expected[i], 10));
  };
  expect(result.missing).toBe("invalid_options");
  expect(result.pane).toBe(0);
  expect(result.catalog.requires_volume).toBe(true);
  expect(result.catalog.plots.map(plot => plot.warm_up_bars)).toEqual([14]);
  close(result.appended, [1.75, 2.5, 6, 9]);
  close(result.corrected, [1.75, 6, 8.8, 9]);
  close(result.replay, [1.75, 6, 8.8]);
  close(result.edited, [1, 2, 10, 7, 11]);
  close(result.restored, result.edited);
});

test("E07.17 TEMA seeds all three layers and repairs, replays, edits and restores", async ({ page }) => {
  await page.goto("/?runtimeTest=presentedFrame&backend=canvas2d");
  await wait_for_chart(page);
  const result = await page.evaluate(async () => {
    const { create_chart } = await import("/dist/charts_financial.js");
    const host = document.createElement("div");
    host.style.cssText = "width:600px;height:400px";
    document.body.append(host);
    const chart = await create_chart(host, { backend: "canvas2d" });
    try {
      const price = chart.add_series("line");
      const rows = [1, 2, 4, 7, 11, 16].map((value, i) => ({ time: 1_700_000_000 + i * 60, value }));
      price.set_data(rows.slice(0, 5));
      const [line] = chart.add_indicator(price, "tema", { period: 2 });
      const id = line.indicator_info().binding_id;
      const read = () => line.data().map(row => row.value);
      price.update(rows[5]);
      const appended = read();
      price.update({ ...rows[2], value: 10 });
      const corrected = read();
      chart.set_replay_clock_micros(rows[4].time * 1e6);
      const replay = read();
      chart.set_replay_clock_micros(null);
      chart.update_indicator(id, { period: 1 });
      const edited = read();
      const state = chart.export_state();
      const pane = line.pane_index();
      chart.remove_indicator_binding(id);
      chart.import_state(state);
      const restored = chart.series_order().filter(series => series.indicator_info())[0]
        .data().map(row => row.value);
      return { appended, corrected, replay, edited, restored, pane,
        catalog: chart.indicator_schema("tema").catalog };
    } finally {
      chart.remove();
      host.remove();
    }
  });
  const close = (actual, expected) => {
    expect(actual.length).toBe(expected.length);
    actual.forEach((value, i) => expect(value).toBeCloseTo(expected[i], 10));
  };
  expect(result.pane).toBe(0);
  expect(result.catalog.plots.map(plot => plot.warm_up_bars)).toEqual([40]);
  close(result.appended, [185 / 27, 2656 / 243, 11641 / 729]);
  close(result.corrected, [215 / 27, 2662 / 243, 11611 / 729]);
  close(result.replay, [215 / 27, 2662 / 243]);
  close(result.edited, [1, 2, 10, 7, 11, 16]);
  close(result.restored, result.edited);
});

test("E07.13 WMA weights the newest row most and repairs, replays, edits and restores", async ({ page }) => {
  await page.goto("/?runtimeTest=presentedFrame&backend=canvas2d");
  await wait_for_chart(page);
  const result = await page.evaluate(async () => {
    const { create_chart } = await import("/dist/charts_financial.js");
    const host = document.createElement("div");
    host.style.cssText = "width:600px;height:400px";
    document.body.append(host);
    const chart = await create_chart(host, { backend: "canvas2d" });
    try {
      const price = chart.add_series("line");
      const rows = [1, 2, 4, 7, 11].map((value, i) => ({ time: 1_700_000_000 + i * 60, value }));
      price.set_data(rows.slice(0, 4));
      const [line] = chart.add_indicator(price, "wma", { period: 3 });
      const id = line.indicator_info().binding_id;
      const read = () => line.data().map(row => row.value);
      price.update(rows[4]);
      const appended = read();
      price.update({ ...rows[2], value: 10 });
      const corrected = read();
      chart.set_replay_clock_micros(rows[3].time * 1e6);
      const replay = read();
      chart.set_replay_clock_micros(null);
      chart.update_indicator(id, { period: 2 });
      const edited = read();
      const state = chart.export_state();
      const pane = line.pane_index();
      chart.remove_indicator_binding(id);
      chart.import_state(state);
      const restored = chart.series_order().filter(series => series.indicator_info())[0]
        .data().map(row => row.value);
      return { appended, corrected, replay, edited, restored, pane,
        catalog: chart.indicator_schema("wma").catalog };
    } finally {
      chart.remove();
      host.remove();
    }
  });
  const close = (actual, expected) => {
    expect(actual.length).toBe(expected.length);
    actual.forEach((value, i) => expect(value).toBeCloseTo(expected[i], 10));
  };
  expect(result.pane).toBe(0);
  expect(result.catalog.plots.map(plot => plot.warm_up_bars)).toEqual([14]);
  close(result.appended, [17 / 6, 31 / 6, 51 / 6]);
  close(result.corrected, [35 / 6, 43 / 6, 57 / 6]);
  close(result.replay, [35 / 6, 43 / 6]);
  close(result.edited, [5 / 3, 22 / 3, 8, 29 / 3]);
  close(result.restored, result.edited);
});

test("E07.14 RMA seeds with the mean and repairs, replays, edits and restores", async ({ page }) => {
  await page.goto("/?runtimeTest=presentedFrame&backend=canvas2d");
  await wait_for_chart(page);
  const result = await page.evaluate(async () => {
    const { create_chart } = await import("/dist/charts_financial.js");
    const host = document.createElement("div");
    host.style.cssText = "width:600px;height:400px";
    document.body.append(host);
    const chart = await create_chart(host, { backend: "canvas2d" });
    try {
      const price = chart.add_series("line");
      const rows = [1, 2, 4, 7, 11].map((value, i) => ({ time: 1_700_000_000 + i * 60, value }));
      price.set_data(rows.slice(0, 4));
      const [line] = chart.add_indicator(price, "rma", { period: 3 });
      const id = line.indicator_info().binding_id;
      const read = () => line.data().map(row => row.value);
      price.update(rows[4]);
      const appended = read();
      price.update({ ...rows[2], value: 10 });
      const corrected = read();
      chart.set_replay_clock_micros(rows[3].time * 1e6);
      const replay = read();
      chart.set_replay_clock_micros(null);
      chart.update_indicator(id, { period: 2 });
      const edited = read();
      const state = chart.export_state();
      const pane = line.pane_index();
      chart.remove_indicator_binding(id);
      chart.import_state(state);
      const restored = chart.series_order().filter(series => series.indicator_info())[0]
        .data().map(row => row.value);
      return { appended, corrected, replay, edited, restored, pane,
        catalog: chart.indicator_schema("rma").catalog };
    } finally {
      chart.remove();
      host.remove();
    }
  });
  const close = (actual, expected) => {
    expect(actual.length).toBe(expected.length);
    actual.forEach((value, i) => expect(value).toBeCloseTo(expected[i], 10));
  };
  expect(result.pane).toBe(0);
  expect(result.catalog.plots.map(plot => plot.warm_up_bars)).toEqual([14]);
  close(result.appended, [7 / 3, 35 / 9, 169 / 27]);
  close(result.corrected, [13 / 3, 47 / 9, 193 / 27]);
  close(result.replay, [13 / 3, 47 / 9]);
  close(result.edited, [1.5, 5.75, 6.375, 8.6875]);
  close(result.restored, result.edited);
});

test("E07.15 HMA warms up after its smoothing window and repairs, replays, edits and restores", async ({ page }) => {
  await page.goto("/?runtimeTest=presentedFrame&backend=canvas2d");
  await wait_for_chart(page);
  const result = await page.evaluate(async () => {
    const { create_chart } = await import("/dist/charts_financial.js");
    const host = document.createElement("div");
    host.style.cssText = "width:600px;height:400px";
    document.body.append(host);
    const chart = await create_chart(host, { backend: "canvas2d" });
    try {
      const price = chart.add_series("line");
      const rows = [1, 2, 4, 7, 11, 16].map((value, i) => ({ time: 1_700_000_000 + i * 60, value }));
      price.set_data(rows.slice(0, 5));
      const [line] = chart.add_indicator(price, "hma", { period: 4 });
      const id = line.indicator_info().binding_id;
      const read = () => line.data().map(row => row.value);
      price.update(rows[5]);
      const appended = read();
      price.update({ ...rows[2], value: 10 });
      const corrected = read();
      chart.set_replay_clock_micros(rows[4].time * 1e6);
      const replay = read();
      chart.set_replay_clock_micros(null);
      chart.update_indicator(id, { period: 2 });
      const edited = read();
      const state = chart.export_state();
      const pane = line.pane_index();
      chart.remove_indicator_binding(id);
      chart.import_state(state);
      const restored = chart.series_order().filter(series => series.indicator_info())[0]
        .data().map(row => row.value);
      return { appended, corrected, replay, edited, restored, pane,
        catalog: chart.indicator_schema("hma").catalog };
    } finally {
      chart.remove();
      host.remove();
    }
  });
  const close = (actual, expected) => {
    expect(actual.length).toBe(expected.length);
    actual.forEach((value, i) => expect(value).toBeCloseTo(expected[i], 10));
  };
  expect(result.pane).toBe(0);
  expect(result.catalog.plots.map(plot => plot.warm_up_bars)).toEqual([17]);
  close(result.appended, [187 / 18, 277 / 18]);
  close(result.corrected, [929 / 90, 1313 / 90]);
  close(result.replay, [929 / 90]);
  close(result.edited, [7 / 3, 38 / 3, 6, 37 / 3, 53 / 3]);
  close(result.restored, result.edited);
});

test("E07.12 ADX appends, repairs, replays, edits and restores its three lines", async ({ page }) => {
  await page.goto("/?runtimeTest=presentedFrame&backend=canvas2d");
  await wait_for_chart(page);
  const result = await page.evaluate(async () => {
    const { create_chart } = await import("/dist/charts_financial.js");
    const host = document.createElement("div");
    host.style.cssText = "width:600px;height:400px";
    document.body.append(host);
    const chart = await create_chart(host, { backend: "canvas2d" });
    try {
      const price = chart.add_series("candlestick");
      const rows = [[10, 8, 9], [12, 9, 11], [11, 7, 8], [13, 10, 12], [14, 11, 13]]
        .map(([high, low, close], i) => ({ time: 1_700_000_000 + i * 60, open: close, high, low, close }));
      price.set_data(rows.slice(0, 4));
      const outputs = chart.add_indicator(price, "adx", { period: 2 });
      const id = outputs[0].indicator_info().binding_id;
      const read = () => outputs.map(line => line.data().map(row => row.value));
      price.update(rows[4]);
      const appended = read();
      price.update({ ...rows[2], low: 8 });
      const corrected = read();
      chart.set_replay_clock_micros(rows[3].time * 1e6);
      const replay = read();
      chart.set_replay_clock_micros(null);
      chart.update_indicator(id, { period: 1 });
      const edited = read();
      const state = chart.export_state();
      const pane = outputs[0].pane_index();
      chart.remove_indicator_binding(id);
      chart.import_state(state);
      const restored = chart.series_order().filter(line => line.indicator_info())
        .map(line => line.data().map(row => row.value));
      return { appended, corrected, replay, edited, restored, pane,
        catalog: chart.indicator_schema("adx").catalog };
    } finally {
      chart.remove();
      host.remove();
    }
  });
  const close = (actual, expected) => {
    expect(actual.map(line => line.length)).toEqual(expected.map(line => line.length));
    actual.flat().forEach((value, i) => expect(value).toBeCloseTo(expected.flat()[i], 10));
  };
  expect(result.pane).toBeGreaterThan(0);
  expect(result.catalog.plots.map(plot => plot.warm_up_bars)).toEqual([28, 15, 15]);
  // Outputs are ADX, +DI and -DI at period 2.
  close(result.appended, [[25, 275 / 6], [200 / 7, 600 / 17, 1000 / 29], [200 / 7, 200 / 17, 200 / 29]]);
  // Raising the third low shrinks its downward movement and true range.
  close(result.corrected, [[1100 / 21, 15500 / 231], [100 / 3, 37.5, 250 / 7], [50 / 3, 6.25, 25 / 7]]);
  close(result.replay, [[1100 / 21], [100 / 3, 37.5], [50 / 3, 6.25]]);
  // Period 1 reads each bar's own movement over its true range.
  close(result.edited, [[100, 100, 100, 100], [200 / 3, 0, 40, 100 / 3], [0, 100 / 3, 0, 0]]);
  close(result.restored, result.edited);
});

test("E07.10b session VWAP follows host sessions, edits in place and restores", async ({ page }) => {
  await page.goto("/?runtimeTest=presentedFrame&backend=canvas2d");
  await wait_for_chart(page);
  const result = await page.evaluate(async () => {
    const { create_chart } = await import("/dist/charts_financial.js");
    const host = document.createElement("div");
    host.style.cssText = "width:600px;height:400px";
    document.body.append(host);
    const chart = await create_chart(host, { backend: "canvas2d" });
    try {
      const price = chart.add_series("candlestick");
      const volume = chart.add_series("histogram");
      const start = 1_700_006_400; // 00:00 UTC
      const times = [0, 60, 120, 180].map(offset => start + offset);
      const rows = [10, 14, 20, 24].map((close, i) =>
        ({ time: times[i], open: close, high: close, low: close, close }));
      price.set_data(rows.slice(0, 3));
      volume.set_data([1, 3, 2].map((value, i) => ({ time: times[i], value })));
      const sessions = [
        { startTime: times[0], endTime: times[2], sessionId: 1 },
        { startTime: times[2], endTime: start + 240, sessionId: 2 },
      ];
      const outputs = chart.add_indicator(price, "session_vwap", { volume_source: volume, sessions, deviation: 1 });
      const id = outputs[0].indicator_info().binding_id;
      const read = () => outputs.map(line => line.data().map(row => row.value));
      price.update(rows[3]);
      volume.update({ time: times[3], value: 2 });
      const appended = read();
      chart.update_indicator(id, { deviation: 0 });
      const bare = read();
      chart.update_indicator(id, { deviation: 1 });
      volume.update({ time: times[1], value: 1 });
      const corrected = read();
      chart.set_replay_clock_micros(times[2] * 1e6);
      const replay = read();
      chart.set_replay_clock_micros(null);
      let rejected = null;
      try {
        chart.update_indicator(id, { sessions: [{ startTime: 5, endTime: 5, sessionId: 1 }] });
      } catch (error) {
        rejected = error.code;
      }
      const info = outputs[0].indicator_info();
      const state = chart.export_state();
      chart.remove_indicator_binding(id);
      const removed = chart.series_order().filter(line => line.indicator_info()).length;
      chart.import_state(state);
      const restored = chart.series_order().filter(line => line.indicator_info())
        .map(line => line.data().map(row => row.value));
      chart.update_indicator(chart.series_order().find(line => line.indicator_info()).indicator_info().binding_id,
        { sessions: [] });
      const utc = chart.series_order().find(line => line.indicator_info()).data().map(row => row.value);
      return { appended, bare, corrected, replay, rejected, removed, restored, utc,
        input: info.source_input, names: outputs.length, catalog: chart.indicator_schema("session_vwap").catalog };
    } finally {
      chart.remove();
      host.remove();
    }
  });
  expect(result.input).toBe("hlc3");
  expect(result.catalog.requires_volume).toBe(true);
  expect(result.catalog.recommended_pane).toBe("source");
  // Session 1 weighs 10 and 14 by 1 and 3; session 2 weighs 20 and 24 equally.
  expect(result.appended[0]).toEqual([10, 13, 20, 22]);
  expect(result.appended[1]).toEqual([10, 13 + Math.sqrt(3), 20, 24]);
  expect(result.appended[2]).toEqual([10, 13 - Math.sqrt(3), 20, 20]);
  expect(result.bare).toEqual([[10, 13, 20, 22], [], []]);
  expect(result.corrected).toEqual([[10, 12, 20, 22], [10, 14, 20, 24], [10, 10, 20, 20]]);
  expect(result.replay).toEqual(result.corrected.map(line => line.slice(0, 3)));
  expect(result.rejected).toBe("invalid_options");
  expect(result.removed).toBe(0);
  expect(result.restored).toEqual(result.corrected);
  // One 00:00 UTC session weighs all four prices by 1, 1, 2 and 2.
  expect(result.utc.slice(0, 3)).toEqual([10, 12, 16]);
  expect(result.utc[3]).toBeCloseTo(112 / 6, 10);
});

test("E07.10a anchored and periodic VWAP retain small weighted spreads", async ({ page }) => {
  await page.goto("/?runtimeTest=presentedFrame&backend=canvas2d");
  await wait_for_chart(page);
  const result = await page.evaluate(() => {
    const chart = window.__chart;
    const price = chart.add_series("candlestick");
    const volume = chart.add_series("histogram");
    const source = { kind: "candles", price_series: price.id, volume_series: volume.id };
    const start = 1_700_000_000;
    const times = [start, start + 60, start + 120, start + 180];
    price.set_data([0, 100, 2, 7].map((offset, i) => {
      const close = 1e12 + offset;
      return { time: times[i], open: close, high: close, low: close, close };
    }));
    volume.set_data([1, 0, 3, 1].map((value, i) => ({ time: times[i], value })));
    const anchored = chart.anchored_vwap(source, start * 1e6, times[3] * 1e6, 2);
    const periodic = chart.periodic_vwap({ source, boundaries: [
      { startTime: start, endTime: times[3], sessionId: 1 },
      { startTime: times[3], endTime: start + 240, sessionId: 2 },
    ], bandMultiplier: 2 });
    return { anchored, periodic };
  });
  expect(result.anchored).toHaveLength(2);
  expect(result.periodic[0].points).toEqual(result.anchored);
  const mean = 1e12 + 1.5;
  expect(result.anchored[1]).toMatchObject({
    vwap: mean, upperBand: mean + Math.sqrt(3), lowerBand: mean - Math.sqrt(3),
  });
  expect(result.periodic[1].points[0]).toMatchObject({
    vwap: 1e12 + 7, upperBand: 1e12 + 7, lowerBand: 1e12 + 7,
  });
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

test("E06.3 cancellation and source removal retire callbacks and the whole study chain", async ({ page }) => {
  await page.goto("/?runtimeTest=presentedFrame&backend=canvas2d");
  await wait_for_chart(page);
  const result = await page.evaluate(async () => {
    const { create_chart } = await import("/dist/charts_financial.js");
    const host = document.createElement("div");
    document.body.append(host);
    const chart = await create_chart(host, { backend: "canvas2d", width: 600, height: 300 });
    try {
      const source = chart.add_series("candlestick");
      const start = 1_700_000_000;
      const rows = Array.from({ length: 10 }, (_, i) => ({
        time: start + i * 60, open: 101, high: 120, low: 100, close: 101 + i,
      }));
      source.set_data(rows);
      if (source.id !== window.__main.id) throw new Error("expected colliding chart-local ids");
      chart.remove_series(window.__main);
      const ema = chart.add_ema(source, 2);
      const chain = [source, ema, chart.add_sma(ema, 2)];
      const phases = [];
      const listener = state => phases.push(state.phase);
      chart.subscribe_replay_change(listener);
      chart.replay_select_start();
      chart.replay_cancel_selection();
      chart.replay_select_time(start * 1e6);
      const paused = chart.replay_state();
      chart.replay_select_start();
      const restored = chart.replay_cancel_selection();
      chart.replay_play();
      chart.replay_exit();
      chart.unsubscribe_replay_change(listener);
      chart.replay_select_start();
      chart.replay_cancel_selection();

      const code = fn => {
        try { fn(); return null; } catch (error) { return error.code; }
      };
      let callbacks = 0;
      const changed = () => callbacks++;
      const removed = [];
      for (const handle of chain) handle.subscribe_data_changed(changed);
      chart.subscribe_series_removed(({ series }) => {
        removed.push({ id: series.id, stale: chain.map(handle => code(() => handle.data())) });
      });
      chart.remove_series(source);
      chart.remove_series(source);
      const errors = chain.flatMap(handle => [
        code(() => handle.data_by_index(0)),
        code(() => handle.indicator_info()),
        code(() => handle.set_data([])),
        code(() => handle.price_to_coordinate(100)),
        code(() => handle.subscribe_data_changed(changed)),
      ]);
      const replacement = chart.add_series("candlestick");
      replacement.set_data(rows);
      await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
      return {
        phases, paused, restored, state: chart.replay_state(), removed, callbacks, errors,
        ids: chain.map(handle => handle.id), count: replacement.data().length,
      };
    } finally {
      chart.remove();
      host.remove();
    }
  });
  expect(result.restored).toEqual(result.paused);
  expect(result.phases).toEqual(["selecting", "off", "paused", "selecting", "paused", "playing", "off"]);
  expect(result.state).toMatchObject({ phase: "off", clock_micros: null });
  expect(result.removed.map(e => e.id).sort()).toEqual(result.ids.sort());
  expect(result.removed.flatMap(e => e.stale)).toEqual(Array(9).fill("stale_handle"));
  expect(result.errors).toEqual(Array(15).fill("stale_handle"));
  expect(result.callbacks).toBe(0);
  expect(result.count).toBe(10);
});

test("E06.4a unmount during adapter acquisition releases the late chart", async ({ page }) => {
  const errors = [];
  page.on("pageerror", error => errors.push(error.message));
  await page.goto("/?runtimeTest=presentedFrame&backend=canvas2d");
  await wait_for_chart(page);
  const result = await page.evaluate(async () => {
    const fixture = await import("/dist/react_phase3_fixture.js");
    return fixture.unmountDuringStartup();
  });
  expect(result).toEqual({ during: 4, detached: true, ready: 0, remaining: 0 });
  expect(errors).toEqual([]);
});

for (const backend of ["canvas2d", "webgpu"]) {
  test(`E06.4b ${backend} repeated disposal releases chart resources`, async ({ page }, info) => {
    await page.goto("/?runtimeTest=presentedFrame&backend=canvas2d");
    await wait_for_chart(page);
    const session = await page.context().newCDPSession(page);
    const samples = await page.evaluate(async backend => {
      const { create_chart } = await import("/dist/charts_financial.js");
      const tracked = { charts: [], wasm: [], series: [], listeners: [], buffers: [], textures: [] };
      const retained = [];
      const samples = [];
      const rows = Array.from({ length: 512 }, (_, i) => ({
        time: 1_700_000_000 + i * 60, open: 100, high: 105, low: 99, close: 100 + i % 5,
      }));
      async function cycle(track) {
        const host = document.createElement("div");
        host.style.cssText = "width:480px;height:300px";
        document.body.append(host);
        const chart = await create_chart(host, { backend, __force_webgpu_fallback_adapter: true });
        const series = chart.add_series("candlestick");
        series.set_data(rows);
        chart.add_ema(series, 10);
        const listeners = [() => {}, () => {}, () => {}, () => {}];
        chart.subscribe_crosshair_action(listeners[0]);
        chart.subscribe_custom_study_fault(listeners[1]);
        chart.subscribe_replay_change(listeners[2]);
        series.subscribe_data_changed(listeners[3]);
        await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
        if (track) {
          tracked.charts.push(new WeakRef(chart));
          tracked.wasm.push(new WeakRef(chart.wasm));
          tracked.series.push(new WeakRef(series));
          for (const fn of listeners) tracked.listeners.push(new WeakRef(fn));
          retained.push(chart);
          samples.push({ backend: chart.backend(), reserved: chart.frame_stats().memory_bytes });
        }
        chart.remove();
        chart.remove();
        for (const subscribe of ["subscribe_custom_study_fault", "subscribe_crosshair_action"]) {
          try {
            chart[subscribe](() => {});
            throw new Error("disposed chart accepted a listener");
          } catch (error) {
            if (error.code !== "disposed") throw error;
          }
        }
        if (host.childElementCount) throw new Error("chart DOM survived disposal");
        host.remove();
      }
      // Initialize shared device, atlases and renderers before tracking per-chart resources.
      await cycle(false);
      const restore = [];
      try {
        if (backend === "webgpu") {
          for (const [method, key] of [["createBuffer", "buffers"], ["createTexture", "textures"]]) {
            const original = GPUDevice.prototype[method];
            GPUDevice.prototype[method] = function (...args) {
              const resource = original.apply(this, args);
              tracked[key].push(new WeakRef(resource));
              return resource;
            };
            restore.push(() => { GPUDevice.prototype[method] = original; });
          }
        }
        for (let i = 0; i < 8; i++) await cycle(true);
      } finally {
        for (const reset of restore) reset();
      }
      window.disposalProbe = {
        release: () => { retained.length = 0; },
        live: () => Object.fromEntries(Object.entries(tracked).map(([key, refs]) =>
          [key, refs.filter(ref => ref.deref() !== undefined).length])),
      };
      return { samples, created: Object.fromEntries(Object.entries(tracked).map(([key, refs]) => [key, refs.length])) };
    }, backend);
    await session.send("HeapProfiler.collectGarbage");
    const held = await page.evaluate(() => {
      const counts = window.disposalProbe.live();
      window.disposalProbe.release();
      return counts;
    });
    await session.send("HeapProfiler.collectGarbage");
    const released = await page.evaluate(() => window.disposalProbe.live());
    await session.detach();
    const report = JSON.stringify({ ...samples, held, released });
    console.info(report);
    await info.attach("disposal", { body: report, contentType: "application/json" });
    expect(samples.samples.every(s => s.backend === backend && s.reserved > 0)).toBe(true);
    if (backend === "webgpu") {
      expect(samples.created.buffers).toBeGreaterThan(0);
      expect(samples.created.textures).toBeGreaterThan(0);
    }
    expect(held).toEqual({ charts: 8, wasm: 0, series: 0, listeners: 0, buffers: 0, textures: 0 });
    expect(released).toEqual({ ...held, charts: 0 });
  });
}

test.describe("financial backend workload", () => {
  test.use({ hasTouch: true, deviceScaleFactor: 2 });

  for (const mode of ["canvas2d", "fallback", "webgpu"]) {
    const batch = mode === "webgpu" ? "E06.6" : "E06.5";
    test(`${batch} ${mode} resize, touch pan and live frame telemetry`, async ({ page }, info) => {
      await page.goto("/?runtimeTest=presentedFrame&backend=canvas2d");
      await wait_for_chart(page);
      const initial = await page.evaluate(async mode => {
        const { create_chart } = await import("/dist/charts_financial.js");
        const host = document.createElement("div");
        host.style.cssText = "position:fixed;top:0;left:0;width:640px;height:360px;z-index:2147483647";
        document.body.append(host);
        const chart = await create_chart(host, {
          autoSize: false, kinetic_scroll: false, backend: mode === "canvas2d" ? "canvas2d" : "auto",
          __simulate_webgpu_adapter_failure: mode === "fallback",
          __force_webgpu_fallback_adapter: mode === "webgpu",
        });
        const series = chart.add_series("candlestick", { countdown_visible: false });
        const rows = Array.from({ length: 2048 }, (_, i) => ({
          time: 1_700_000_000 + 60 * i, open: 100, high: 106, low: 94, close: 100 + i % 5,
        }));
        series.set_data(rows);
        chart.add_ema(series, 20);
        chart.resize(320, 200, 1);
        const size = () => Array.from(host.querySelectorAll("canvas"), c => [c.width, c.height]);
        const small = size();
        chart.resize(640, 360, devicePixelRatio);
        chart.time_scale().set_visible_logical_range({ from: 1800, to: 2047 });
        chart.render();
        window.workload = { host, chart, series, tip: rows.at(-1) };
        return { small, large: size(), scroll: chart.time_scale().scroll_position(), status: chart.backend_status() };
      }, mode);
      expect(initial.small).toEqual(Array(4).fill([320, 200]));
      expect(initial.large).toEqual(Array(4).fill([1280, 720]));
      expect(initial.status.active_backend).toBe(mode === "webgpu" ? "webgpu" : "canvas2d");
      expect(initial.status.requested_backend).toBe(mode === "canvas2d" ? "canvas2d" : "auto");
      if (mode === "fallback") expect(initial.status.reason).toBe("adapter_unavailable");

      // One task for the whole swipe: a slow runner must not let the long-press timer fire
      // between the touch and its first move, which would track the crosshair instead.
      await page.evaluate(() => {
        const target = document.elementFromPoint(200, 160);
        const send = (type, clientX) => {
          const point = new Touch({ identifier: 1, target, clientX, clientY: 160 });
          const touches = type === "touchend" ? [] : [point];
          target.dispatchEvent(new TouchEvent(type,
            { touches, targetTouches: touches, changedTouches: [point], bubbles: true, cancelable: true }));
        };
        send("touchstart", 200);
        for (const x of [222, 254, 288, 320]) send("touchmove", x);
        send("touchend", 320);
      });
      await expect.poll(() => page.evaluate(() => window.workload.chart.time_scale().scroll_position()))
        .not.toBe(initial.scroll);

      const report = await page.evaluate(async () => {
        const { chart, series, tip, host } = window.workload;
        const samples = [];
        try {
          chart.time_scale().set_visible_logical_range({ from: 1800, to: 2047 });
          for (let i = 0; i < 55; i++) {
            await new Promise(resolve => requestAnimationFrame(resolve));
            const before = chart.frame_stats().presented_frames;
            const start = performance.now();
            series.update({ ...tip, close: 100 + i % 5 });
            chart.render();
            const elapsed = performance.now() - start;
            const stats = chart.frame_stats();
            if (stats.presented_frames <= before) throw new Error("no frame presented");
            if (i >= 5) samples.push(elapsed);
          }
          samples.sort((a, b) => a - b);
          return {
            backend: chart.backend(), samples: samples.length, median: (samples[24] + samples[25]) / 2,
            p95: samples[47], reserved: chart.frame_stats().memory_bytes, dropped: chart.frame_stats().dropped_frames,
          };
        } finally {
          chart.remove();
          host.remove();
          delete window.workload;
        }
      });
      expect(report.backend).toBe(initial.status.active_backend);
      expect(report.dropped).toBe(0);
      const body = JSON.stringify({ mode, browser: page.context().browser().version(), ...report });
      console.info(body);
      await info.attach("financial-workload", { body, contentType: "application/json" });
    });
  }
});

test("E06.6 device loss preserves Canvas2D interaction and a new chart reacquires WebGPU", async ({ page }, info) => {
  await page.goto("/?runtimeTest=presentedFrame&backend=canvas2d");
  await wait_for_chart(page);
  const result = await page.evaluate(async () => {
    const { create_chart } = await import("/dist/charts_financial.js");
    const reference = await import("/node_modules/lightweight-charts/dist/lightweight-charts.standalone.production.mjs");
    const host = document.createElement("div");
    host.style.cssText = "width:320px;height:240px";
    document.body.append(host);
    const options = { width: 320, height: 240, autoSize: false, __force_webgpu_fallback_adapter: true };
    let point;
    const chart = await create_chart(host, {
      ...options, theme: "dark",
      accessibility: { describe_point(p) { point = p; return p.time; }, time_formatter: String },
    });
    const refHost = host.cloneNode(false);
    document.body.append(refHost);
    const baseline = reference.createChart(refHost, { width: 320, height: 240 });
    const ref = baseline.addSeries(reference.CandlestickSeries);
    const rows = Array.from({ length: 20 }, (_, i) => ({
      time: 1_700_000_000 + i * 60, open: 99 + i, high: 104 + i, low: 98 + i, close: 102 + i,
    }));
    const frames = () => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
    const nextHost = host.cloneNode(false);
    document.body.append(nextHost);
    try {
      const series = chart.add_series("candlestick", { countdown_visible: false });
      series.set_data(rows);
      ref.setData(rows);
      chart.time_scale().fit_content();
      await frames();
      const gpu = chart.backend();
      const dark = chart.take_screenshot().toDataURL();
      const revision = chart.data_revision();
      chart.wasm.simulate_device_loss_for_test();
      await frames();
      const fallback = chart.backend_status();
      const preserved = revision === chart.data_revision() && JSON.stringify(series.data()) === JSON.stringify(rows);
      const before = chart.frame_stats().presented_frames;
      const tip = { ...rows.at(-1), high: 1e9, close: 1e9 };
      series.update(tip);
      ref.update(tip);
      chart.apply_options({ theme: "light" });
      await frames();
      const light = chart.take_screenshot().toDataURL();
      chart.accessibility().focus();
      document.activeElement.dispatchEvent(new KeyboardEvent("keydown", { key: "End", bubbles: true }));
      const last = point;
      document.activeElement.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowLeft", bubbles: true }));
      const next = await create_chart(nextHost, options);
      try {
        next.add_series("candlestick").set_data(rows);
        await frames();
        return {
          gpu, dark, fallback, preserved, light, last, previous: point, previousTime: rows.at(-2).time,
          expected: ref.data().at(-1), actual: series.data().at(-1),
          advanced: chart.frame_stats().presented_frames > before,
          recovered: next.backend(), presented: next.frame_stats().presented_frames,
        };
      } finally {
        next.remove();
      }
    } finally {
      baseline.remove();
      chart.remove();
      host.remove();
      refHost.remove();
      nextHost.remove();
    }
  });
  for (const theme of ["dark", "light"]) {
    const body = Buffer.from(result[theme].split(",")[1], "base64");
    await info.attach(`loss-${theme}.png`, { body, contentType: "image/png" });
  }
  expect(result.gpu).toBe("webgpu");
  expect(result.fallback).toMatchObject({ active_backend: "canvas2d", reason: "device_lost" });
  expect(result.preserved).toBe(true);
  expect(result.advanced).toBe(true);
  expect(result.actual).toEqual(result.expected);
  expect(result.last.time).toBe(String(result.expected.time));
  expect(result.previous.time).toBe(String(result.previousTime));
  expect(result.recovered).toBe("webgpu");
  expect(result.presented).toBeGreaterThan(0);
});

test("E07.19 Supertrend follows appends, corrections, replay, edits and restore", async ({ page }) => {
  await page.goto("/?runtimeTest=presentedFrame&backend=canvas2d");
  await wait_for_chart(page);
  const result = await page.evaluate(async () => {
    const { create_chart } = await import("/dist/charts_financial.js");
    const host = document.createElement("div");
    host.style.cssText = "width:600px;height:400px";
    document.body.append(host);
    const chart = await create_chart(host, { backend: "canvas2d" });
    try {
      const rows = [10, 12, 11, 15, 9].map((value, i) => ({ time: 1_700_000_000 + i * 60, value }));
      const price = chart.add_series("line");
      price.set_data(rows.slice(0, 4));
      const [line] = chart.add_indicator(price, "supertrend", { period: 2, multiplier: 1 });
      const id = line.indicator_info().binding_id;
      const read = () => line.data().map(row => row.value);
      const initial = read();
      price.update(rows[4]);
      const appended = read();
      price.update({ ...rows[2], value: 14 });
      const corrected = read();
      chart.set_replay_clock_micros(rows[3].time * 1e6);
      const replay = read();
      chart.set_replay_clock_micros(null);
      chart.update_indicator(id, { multiplier: 2 });
      const edited = read();
      const parameters = line.indicator_info().parameters;
      const state = chart.export_state();
      const pane = line.pane_index();
      chart.remove_indicator_binding(id);
      chart.import_state(state);
      const restored = chart.series_order().filter(series => series.indicator_info())[0]
        .data().map(row => row.value);
      return { initial, appended, corrected, replay, edited, restored, pane, parameters,
        catalog: chart.indicator_schema("supertrend").catalog };
    } finally {
      chart.remove();
      host.remove();
    }
  });
  const close = (actual, expected) => {
    expect(actual.length).toBe(expected.length);
    actual.forEach((value, i) => expect(value).toBeCloseTo(expected[i], 10));
  };
  expect(result.pane).toBe(0);
  expect(result.parameters).toMatchObject({ period: 2, multiplier: 2 });
  expect(result.catalog.requires_volume).toBe(false);
  expect(result.catalog.plots.map(plot => plot.warm_up_bars)).toEqual([10]);
  close(result.initial, [13, 12, 12.5]);
  close(result.appended, [13, 12, 12.5, 13.25]);
  close(result.corrected, [13, 12.5, 13.75, 12.625]);
  close(result.replay, [13, 12.5, 13.75]);
  close(result.edited, [14, 14, 12.5, 16.25]);
  close(result.restored, result.edited);
});

test("E07.19 Supertrend flips on closes and follows corrections, replay, edits and restore", async ({ page }) => {
  await page.goto("/?runtimeTest=presentedFrame&backend=canvas2d");
  await wait_for_chart(page);
  const result = await page.evaluate(async () => {
    const { create_chart } = await import("/dist/charts_financial.js");
    const host = document.createElement("div");
    host.style.cssText = "width:600px;height:400px";
    document.body.append(host);
    const chart = await create_chart(host, { backend: "canvas2d" });
    try {
      const rows = [10, 12, 11, 15, 9].map((close, i) =>
        ({ time: 1_700_000_000 + i * 60, open: close, high: close + 1, low: close - 1, close }));
      const price = chart.add_series("candlestick");
      price.set_data(rows.slice(0, 4));
      const [line] = chart.add_indicator(price, "supertrend", { period: 2, multiplier: 1 });
      const id = line.indicator_info().binding_id;
      const read = () => line.data().map(row => row.value);
      price.update(rows[4]);
      const appended = read();
      price.update({ ...rows[2], close: 14, high: 15 });
      const corrected = read();
      price.update(rows[2]);
      const reverted = read();
      chart.set_replay_clock_micros(rows[3].time * 1e6);
      const replay = read();
      chart.set_replay_clock_micros(null);
      chart.update_indicator(id, { multiplier: 0 });
      const edited = read();
      const state = chart.export_state();
      const pane = line.pane_index();
      chart.remove_indicator_binding(id);
      chart.import_state(state);
      const restored = chart.series_order().filter(series => series.indicator_info())[0]
        .data().map(row => row.value);
      return { appended, corrected, reverted, replay, edited, restored, pane,
        catalog: chart.indicator_schema("supertrend").catalog };
    } finally {
      chart.remove();
      host.remove();
    }
  });
  const close = (actual, expected) => {
    expect(actual.length).toBe(expected.length);
    actual.forEach((value, i) => expect(value).toBeCloseTo(expected[i], 10));
  };
  expect(result.pane).toBe(0);
  expect(result.catalog.plots.map(plot => plot.warm_up_bars)).toEqual([10]);
  // ATR(2) is 2.5, 2.25, 3.625, 5.3125. The close of 15 breaks the upper band, then 9 breaks back.
  close(result.appended, [14.5, 13.25, 11.375, 14.3125]);
  // A close of 14 on the third row flips one bar earlier.
  expect(result.corrected.length).toBe(4);
  expect(result.corrected[0]).toBeCloseTo(14.5, 10);
  close(result.reverted, result.appended);
  close(result.replay, result.appended.slice(0, 3));
  // With no band width every value sits at the bar midpoint.
  close(result.edited, [12, 11, 15, 9]);
  close(result.restored, result.edited);
});

test("E07.20 Ichimoku displaces its lines and follows corrections, replay, edits and restore", async ({ page }) => {
  await page.goto("/?runtimeTest=presentedFrame&backend=canvas2d");
  await wait_for_chart(page);
  const result = await page.evaluate(async () => {
    const { create_chart } = await import("/dist/charts_financial.js");
    const host = document.createElement("div");
    host.style.cssText = "width:600px;height:400px";
    document.body.append(host);
    const chart = await create_chart(host, { backend: "canvas2d" });
    try {
      const rows = [10, 12, 11, 15, 9].map((close, i) =>
        ({ time: 1_700_000_000 + i * 60, open: close, high: close + 1, low: close - 1, close }));
      const price = chart.add_series("candlestick");
      price.set_data(rows.slice(0, 4));
      const lines = chart.add_indicator(price, "ichimoku",
        { conversion: 1, base: 2, span: 3, displacement: 2 });
      const id = lines[0].indicator_info().binding_id;
      const read = () => lines.map(line => line.data().map(row => row.value));
      price.update(rows[4]);
      const appended = read();
      price.update({ ...rows[4], high: 20 });
      const corrected = read();
      price.update(rows[4]);
      chart.set_replay_clock_micros(rows[3].time * 1e6);
      const replay = read();
      chart.set_replay_clock_micros(null);
      // Slot 4 draws span A from the third row.
      const snapshot = chart.value_snapshot(4).find(row => row.series === lines[0]);
      chart.update_indicator(id, { base: 3 });
      const edited = read();
      const state = chart.export_state();
      const panes = lines.map(line => line.pane_index());
      chart.remove_indicator_binding(id);
      chart.import_state(state);
      const restored = chart.series_order().filter(series => series.indicator_info())
        .map(series => series.data().map(row => row.value));
      return { appended, corrected, replay, edited, restored, panes, snapshot: snapshot?.value,
        catalog: chart.indicator_schema("ichimoku").catalog };
    } finally {
      chart.remove();
      host.remove();
    }
  });
  expect(result.panes).toEqual([0, 0, 0, 0, 0]);
  expect(result.catalog.plots.map(plot => plot.warm_up_bars)).toEqual([26, 52, 9, 26, 1]);
  expect(result.appended).toEqual([
    [11.5, 11.25, 14, 10.5], [11, 13, 12], [10, 12, 11, 15, 9], [11, 11.5, 13, 12], [10, 12, 11, 15, 9],
  ]);
  // A higher high on the last row moves the windows that hold it.
  expect(result.corrected[2]).toEqual([10, 12, 11, 15, 14]);
  expect(result.replay.map(line => line.length)).toEqual([3, 2, 4, 3, 4]);
  expect(result.snapshot).toBeCloseTo(11.25, 10);
  expect(result.edited[3]).toEqual([11, 13, 12]);
  expect(result.restored).toEqual(result.edited);
});

test("E07.21 OBV totals signed volume and follows corrections, replay and restore", async ({ page }) => {
  await page.goto("/?runtimeTest=presentedFrame&backend=canvas2d");
  await wait_for_chart(page);
  const result = await page.evaluate(async () => {
    const { create_chart } = await import("/dist/charts_financial.js");
    const host = document.createElement("div");
    host.style.cssText = "width:600px;height:400px";
    document.body.append(host);
    const chart = await create_chart(host, { backend: "canvas2d" });
    try {
      const time = (i) => 1_700_000_000 + i * 60;
      const closes = [10, 12, 11, 11, 15].map((value, i) => ({ time: time(i), value }));
      const volumes = [100, 50, 30, 20, 40].map((value, i) => ({ time: time(i), value }));
      const price = chart.add_series("line");
      price.set_data(closes.slice(0, 4));
      const volume = chart.add_series("histogram");
      volume.set_data(volumes.slice(0, 4));
      const [line] = chart.add_indicator(price, "obv", { volume_source: volume });
      const id = line.indicator_info().binding_id;
      const read = () => line.data().map(row => row.value);
      price.update(closes[4]);
      volume.update(volumes[4]);
      const appended = read();
      price.update({ ...closes[2], value: 13 });
      const price_corrected = read();
      price.update(closes[2]);
      volume.update({ ...volumes[1], value: 500 });
      const volume_corrected = read();
      volume.update(volumes[1]);
      chart.set_replay_clock_micros(time(3) * 1e6);
      const replay = read();
      chart.set_replay_clock_micros(null);
      const state = chart.export_state();
      const pane = line.pane_index();
      chart.remove_indicator_binding(id);
      chart.import_state(state);
      const restored = chart.series_order().filter(series => series.indicator_info())[0]
        .data().map(row => row.value);
      return { appended, price_corrected, volume_corrected, replay, restored, pane,
        catalog: chart.indicator_schema("obv").catalog };
    } finally {
      chart.remove();
      host.remove();
    }
  });
  expect(result.pane).toBeGreaterThan(0);
  expect(result.catalog.requires_volume).toBe(true);
  expect(result.appended).toEqual([0, 50, 20, 20, 60]);
  expect(result.price_corrected).toEqual([0, 50, 80, 60, 100]);
  expect(result.volume_corrected).toEqual([0, 500, 470, 470, 510]);
  expect(result.replay).toEqual([0, 50, 20, 20]);
  expect(result.restored).toEqual(result.appended);
});

test("E07.22 MFI weighs typical-price moves by volume through corrections, replay, edits and restore", async ({ page }) => {
  await page.goto("/?runtimeTest=presentedFrame&backend=canvas2d");
  await wait_for_chart(page);
  const result = await page.evaluate(async () => {
    const { create_chart } = await import("/dist/charts_financial.js");
    const host = document.createElement("div");
    host.style.cssText = "width:600px;height:400px";
    document.body.append(host);
    const chart = await create_chart(host, { backend: "canvas2d" });
    try {
      const at = (i) => 1_700_000_000 + i * 60;
      const rows = [10, 12, 11, 15, 9].map((close, i) =>
        ({ time: at(i), open: close, high: close, low: close, close }));
      const volumes = [100, 50, 30, 20, 40].map((value, i) => ({ time: at(i), value }));
      const price = chart.add_series("candlestick");
      price.set_data(rows.slice(0, 4));
      const volume = chart.add_series("histogram");
      volume.set_data(volumes.slice(0, 4));
      const [line] = chart.add_indicator(price, "mfi", { period: 2, volume_source: volume });
      const id = line.indicator_info().binding_id;
      const read = () => line.data().map(row => row.value);
      price.update(rows[4]);
      volume.update(volumes[4]);
      const appended = read();
      volume.update({ ...volumes[4], value: 100 });
      const reweighted = read();
      volume.update(volumes[4]);
      chart.set_replay_clock_micros(at(3) * 1e6);
      const replay = read();
      chart.set_replay_clock_micros(null);
      chart.update_indicator(id, { period: 4 });
      const edited = read();
      const state = chart.export_state();
      const pane = line.pane_index();
      chart.remove_indicator_binding(id);
      chart.import_state(state);
      const restored = chart.series_order().filter(series => series.indicator_info())[0]
        .data().map(row => row.value);
      return { appended, reweighted, replay, edited, restored, pane,
        catalog: chart.indicator_schema("mfi").catalog };
    } finally {
      chart.remove();
      host.remove();
    }
  });
  const close = (actual, expected) => {
    expect(actual.length).toBe(expected.length);
    actual.forEach((value, i) => expect(value).toBeCloseTo(expected[i], 10));
  };
  expect(result.pane).toBeGreaterThan(0);
  expect(result.catalog.requires_volume).toBe(true);
  expect(result.catalog.plots.map(plot => plot.warm_up_bars)).toEqual([15]);
  expect(result.catalog.levels).toEqual([20, 80]);
  // Money flows are 600 up, 330 down, 300 up and 360 down.
  close(result.appended, [100 * 600 / 930, 100 * 300 / 630, 100 * 300 / 660]);
  close(result.reweighted, [100 * 600 / 930, 100 * 300 / 630, 100 * 300 / 1200]);
  close(result.replay, result.appended.slice(0, 2));
  close(result.edited, [100 * 900 / 1590]);
  close(result.restored, result.edited);
});

test("E07.23 CCI scales typical price by mean deviation through corrections, replay, edits and restore", async ({ page }) => {
  await page.goto("/?runtimeTest=presentedFrame&backend=canvas2d");
  await wait_for_chart(page);
  const result = await page.evaluate(async () => {
    const { create_chart } = await import("/dist/charts_financial.js");
    const host = document.createElement("div");
    host.style.cssText = "width:600px;height:400px";
    document.body.append(host);
    const chart = await create_chart(host, { backend: "canvas2d" });
    try {
      const at = (i) => 1_700_000_000 + i * 60;
      const rows = [10, 12, 11, 15, 9].map((close, i) =>
        ({ time: at(i), open: close, high: close, low: close, close }));
      const price = chart.add_series("candlestick");
      price.set_data(rows.slice(0, 4));
      const [line] = chart.add_indicator(price, "cci", { period: 3 });
      const id = line.indicator_info().binding_id;
      const read = () => line.data().map(row => row.value);
      price.update(rows[4]);
      const appended = read();
      price.update({ ...rows[4], high: 15, low: 15, close: 15 });
      const corrected = read();
      price.update(rows[4]);
      chart.set_replay_clock_micros(at(3) * 1e6);
      const replay = read();
      chart.set_replay_clock_micros(null);
      chart.update_indicator(id, { period: 4 });
      const edited = read();
      const state = chart.export_state();
      const pane = line.pane_index();
      chart.remove_indicator_binding(id);
      chart.import_state(state);
      const restored = chart.series_order().filter(series => series.indicator_info())[0]
        .data().map(row => row.value);
      return { appended, corrected, replay, edited, restored, pane,
        catalog: chart.indicator_schema("cci").catalog };
    } finally {
      chart.remove();
      host.remove();
    }
  });
  const close = (actual, expected) => {
    expect(actual.length).toBe(expected.length);
    actual.forEach((value, i) => expect(value).toBeCloseTo(expected[i], 10));
  };
  expect(result.pane).toBeGreaterThan(0);
  expect(result.catalog.requires_volume).toBe(false);
  expect(result.catalog.plots.map(plot => plot.warm_up_bars)).toEqual([20]);
  expect(result.catalog.levels).toEqual([-100, 100]);
  close(result.appended, [0, 100, -80]);
  close(result.corrected, [0, 100, 50]);
  close(result.replay, [0, 100]);
  close(result.edited, [3 / (0.015 * 1.5), -2.75 / (0.015 * 1.75)]);
  close(result.restored, result.edited);
});

test("E07.24 Williams %R places the close in its range through corrections, replay, edits and restore", async ({ page }) => {
  await page.goto("/?runtimeTest=presentedFrame&backend=canvas2d");
  await wait_for_chart(page);
  const result = await page.evaluate(async () => {
    const { create_chart } = await import("/dist/charts_financial.js");
    const host = document.createElement("div");
    host.style.cssText = "width:600px;height:400px";
    document.body.append(host);
    const chart = await create_chart(host, { backend: "canvas2d" });
    try {
      const at = (i) => 1_700_000_000 + i * 60;
      const rows = [10, 12, 11, 15, 9].map((close, i) =>
        ({ time: at(i), open: close, high: close, low: close, close }));
      const price = chart.add_series("candlestick");
      price.set_data(rows.slice(0, 4));
      const [line] = chart.add_indicator(price, "williams_r", { period: 3 });
      const id = line.indicator_info().binding_id;
      const read = () => line.data().map(row => row.value);
      price.update(rows[4]);
      const appended = read();
      price.update({ ...rows[4], high: 13, low: 13, close: 13 });
      const corrected = read();
      price.update(rows[4]);
      chart.set_replay_clock_micros(at(3) * 1e6);
      const replay = read();
      chart.set_replay_clock_micros(null);
      chart.update_indicator(id, { period: 4 });
      const edited = read();
      const state = chart.export_state();
      const pane = line.pane_index();
      chart.remove_indicator_binding(id);
      chart.import_state(state);
      const restored = chart.series_order().filter(series => series.indicator_info())[0]
        .data().map(row => row.value);
      return { appended, corrected, replay, edited, restored, pane,
        catalog: chart.indicator_schema("williams_r").catalog };
    } finally {
      chart.remove();
      host.remove();
    }
  });
  const close = (actual, expected) => {
    expect(actual.length).toBe(expected.length);
    actual.forEach((value, i) => expect(value).toBeCloseTo(expected[i], 10));
  };
  expect(result.pane).toBeGreaterThan(0);
  expect(result.catalog.requires_volume).toBe(false);
  expect(result.catalog.plots.map(plot => plot.warm_up_bars)).toEqual([14]);
  expect(result.catalog.levels).toEqual([-80, -20]);
  close(result.appended, [-50, 0, -100]);
  close(result.corrected, [-50, 0, -50]);
  close(result.replay, [-50, 0]);
  close(result.edited, [0, -100]);
  close(result.restored, result.edited);
});

test("E07.25 ROC compares with the earlier close through corrections, replay, edits and restore", async ({ page }) => {
  await page.goto("/?runtimeTest=presentedFrame&backend=canvas2d");
  await wait_for_chart(page);
  const result = await page.evaluate(async () => {
    const { create_chart } = await import("/dist/charts_financial.js");
    const host = document.createElement("div");
    host.style.cssText = "width:600px;height:400px";
    document.body.append(host);
    const chart = await create_chart(host, { backend: "canvas2d" });
    try {
      const at = (i) => 1_700_000_000 + i * 60;
      const rows = [10, 12, 11, 15, 9].map((close, i) =>
        ({ time: at(i), open: close, high: close, low: close, close }));
      const price = chart.add_series("candlestick");
      price.set_data(rows.slice(0, 4));
      const [line] = chart.add_indicator(price, "roc", { period: 2 });
      const id = line.indicator_info().binding_id;
      const read = () => line.data().map(row => row.value);
      price.update(rows[4]);
      const appended = read();
      price.update({ ...rows[4], high: 22, low: 22, close: 22 });
      const corrected = read();
      price.update(rows[4]);
      chart.set_replay_clock_micros(at(3) * 1e6);
      const replay = read();
      chart.set_replay_clock_micros(null);
      chart.update_indicator(id, { period: 4 });
      const edited = read();
      const state = chart.export_state();
      const pane = line.pane_index();
      chart.remove_indicator_binding(id);
      chart.import_state(state);
      const restored = chart.series_order().filter(series => series.indicator_info())[0]
        .data().map(row => row.value);
      return { appended, corrected, replay, edited, restored, pane,
        catalog: chart.indicator_schema("roc").catalog };
    } finally {
      chart.remove();
      host.remove();
    }
  });
  const close = (actual, expected) => {
    expect(actual.length).toBe(expected.length);
    actual.forEach((value, i) => expect(value).toBeCloseTo(expected[i], 10));
  };
  expect(result.pane).toBeGreaterThan(0);
  expect(result.catalog.requires_volume).toBe(false);
  expect(result.catalog.plots.map(plot => plot.warm_up_bars)).toEqual([15]);
  expect(result.catalog.levels).toEqual([0]);
  close(result.appended, [10, 25, -200 / 11]);
  close(result.corrected, [10, 25, 100]);
  close(result.replay, [10, 25]);
  close(result.edited, [-10]);
  close(result.restored, result.edited);
});

test("E07.26 Donchian channels span the window through corrections, replay, edits and restore", async ({ page }) => {
  await page.goto("/?runtimeTest=presentedFrame&backend=canvas2d");
  await wait_for_chart(page);
  const result = await page.evaluate(async () => {
    const { create_chart } = await import("/dist/charts_financial.js");
    const host = document.createElement("div");
    host.style.cssText = "width:600px;height:400px";
    document.body.append(host);
    const chart = await create_chart(host, { backend: "canvas2d" });
    try {
      const at = (i) => 1_700_000_000 + i * 60;
      const rows = [10, 12, 11, 15, 9].map((close, i) =>
        ({ time: at(i), open: close, high: close + 1, low: close - 1, close }));
      const price = chart.add_series("candlestick");
      price.set_data(rows.slice(0, 4));
      const lines = chart.add_indicator(price, "donchian", { period: 3 });
      const id = lines[0].indicator_info().binding_id;
      const read = (series) => series.map(line => line.data().map(row => row.value));
      price.update(rows[4]);
      const appended = read(lines);
      price.update({ ...rows[4], high: 20 });
      const corrected = read(lines);
      price.update(rows[4]);
      chart.set_replay_clock_micros(at(3) * 1e6);
      const replay = read(lines);
      chart.set_replay_clock_micros(null);
      chart.update_indicator(id, { period: 4 });
      const edited = read(lines);
      const state = chart.export_state();
      const panes = lines.map(line => line.pane_index());
      chart.remove_indicator_binding(id);
      chart.import_state(state);
      const restored = read(chart.series_order().filter(series => series.indicator_info()));
      return { appended, corrected, replay, edited, restored, panes,
        catalog: chart.indicator_schema("donchian").catalog };
    } finally {
      chart.remove();
      host.remove();
    }
  });
  expect(result.panes).toEqual([0, 0, 0]);
  expect(result.catalog.requires_volume).toBe(false);
  expect(result.catalog.plots.map(plot => plot.warm_up_bars)).toEqual([20, 20, 20]);
  // [upper, middle, lower] over the three-row windows ending at rows 2, 3 and 4.
  expect(result.appended).toEqual([[13, 16, 16], [11, 13, 12], [9, 10, 8]]);
  expect(result.corrected).toEqual([[13, 16, 20], [11, 13, 14], [9, 10, 8]]);
  expect(result.replay).toEqual([[13, 16], [11, 13], [9, 10]]);
  expect(result.edited).toEqual([[16, 16], [12.5, 12], [9, 8]]);
  expect(result.restored).toEqual(result.edited);
});

test("E07.27 Keltner bands an EMA by ATR through corrections, replay, edits and restore", async ({ page }) => {
  await page.goto("/?runtimeTest=presentedFrame&backend=canvas2d");
  await wait_for_chart(page);
  const result = await page.evaluate(async () => {
    const { create_chart } = await import("/dist/charts_financial.js");
    const host = document.createElement("div");
    host.style.cssText = "width:600px;height:400px";
    document.body.append(host);
    const chart = await create_chart(host, { backend: "canvas2d" });
    try {
      const at = (i) => 1_700_000_000 + i * 60;
      const rows = [10, 12, 11, 15, 9].map((close, i) =>
        ({ time: at(i), open: close, high: close + 1, low: close - 1, close }));
      const price = chart.add_series("candlestick");
      price.set_data(rows.slice(0, 4));
      const lines = chart.add_indicator(price, "keltner", { period: 3, atr_period: 2 });
      const id = lines[0].indicator_info().binding_id;
      const read = (series) => series.map(line => line.data().map(row => row.value));
      price.update(rows[4]);
      const appended = read(lines);
      price.update({ ...rows[4], high: 14, low: 12, close: 13 });
      const corrected = read(lines);
      price.update(rows[4]);
      chart.set_replay_clock_micros(at(3) * 1e6);
      const replay = read(lines);
      chart.set_replay_clock_micros(null);
      chart.update_indicator(id, { period: 4, multiplier: 1 });
      const edited = read(lines);
      const parameters = lines[0].indicator_info().parameters;
      const state = chart.export_state();
      const panes = lines.map(line => line.pane_index());
      chart.remove_indicator_binding(id);
      chart.import_state(state);
      const restored = read(chart.series_order().filter(series => series.indicator_info()));
      return { appended, corrected, replay, edited, restored, panes, parameters,
        catalog: chart.indicator_schema("keltner").catalog };
    } finally {
      chart.remove();
      host.remove();
    }
  });
  const close = (actual, expected) => {
    expect(actual.map(line => line.length)).toEqual(expected.map(line => line.length));
    actual.forEach((line, i) => line.forEach((value, j) => expect(value).toBeCloseTo(expected[i][j], 10)));
  };
  expect(result.panes).toEqual([0, 0, 0]);
  expect(result.catalog.requires_volume).toBe(false);
  expect(result.catalog.plots.map(plot => plot.warm_up_bars)).toEqual([20, 20, 20]);
  // [upper, middle, lower]: EMA(3) is 11, 13, 11 and ATR(2) is 2.25, 3.625, 5.3125.
  close(result.appended, [[15.5, 20.25, 21.625], [11, 13, 11], [6.5, 5.75, 0.375]]);
  close(result.corrected, [[15.5, 20.25, 19.625], [11, 13, 13], [6.5, 5.75, 6.375]]);
  close(result.replay, [[15.5, 20.25], [11, 13], [6.5, 5.75]]);
  expect(result.parameters).toMatchObject({ period: 4, atr_period: 2, multiplier: 1 });
  close(result.edited, [[15.625, 16.1125], [12, 10.8], [8.375, 5.4875]]);
  close(result.restored, result.edited);
});

test("E07.28 every built-in study shares one source through corrections, replay, hiding, restore and removal", async ({ page }) => {
  await page.goto("/?runtimeTest=presentedFrame&backend=canvas2d");
  await wait_for_chart(page);
  const result = await page.evaluate(async () => {
    const { create_chart, financial_capabilities } = await import("/dist/charts_financial.js");
    const charts = [];
    const at = (i) => 1_700_000_000 + i * 60;
    const bar = (i, bump = 0) => {
      if (i === 30) return { time: at(i) };
      const close = 100 + ((i * 7) % 19) - ((i * 3) % 11) + bump;
      return { time: at(i), open: close - 1, high: close + 2 + (i % 3), low: close - 2 - (i % 4), close };
    };
    const rows = Array.from({ length: 90 }, (_, i) => bar(i));
    const volumes = rows.map(({ time }, i) => ({ time, value: (i * 13) % 17 }));
    const studies = financial_capabilities().studies;
    const make = async (price_rows, volume_rows) => {
      const host = document.createElement("div");
      host.style.cssText = "width:600px;height:900px";
      document.body.append(host);
      const chart = await create_chart(host, { backend: "canvas2d" });
      charts.push({ chart, host });
      const price = chart.add_series("candlestick");
      price.set_data(price_rows);
      const volume = chart.add_series("histogram");
      volume.set_data(volume_rows);
      return { chart, price, volume };
    };
    const add_all = ({ chart, price, volume }) => {
      for (const kind of studies) {
        const needs = chart.indicator_schema(kind).catalog.requires_volume;
        chart.add_indicator(price, kind, needs ? { volume_source: volume } : {});
      }
      // A study reading another study's output.
      const rsi = outputs(chart).find(series => series.indicator_info().kind === "rsi");
      chart.add_indicator(rsi, "sma", { period: 3 });
    };
    const outputs = (chart) => chart.series_order().filter(series => series.indicator_info());
    const snapshot = ({ chart, price }) => Object.fromEntries(outputs(chart).map(series => {
      const info = series.indicator_info();
      const key = `${info.kind}:${info.source === price ? "price" : "study"}:${info.output_index}`;
      return [key, { data: series.data(), pane: series.pane_index(), visible: info.style.visible }];
    }));
    const values = (state) => Object.fromEntries(Object.entries(snapshot(state))
      .map(([key, { data }]) => [key, data]));
    const fresh = async (price_rows, volume_rows) => {
      const state = await make(price_rows, volume_rows);
      add_all(state);
      return values(state);
    };
    try {
      const live = await make(rows.slice(0, 89), volumes.slice(0, 89));
      add_all(live);
      const { chart, price, volume } = live;
      price.update(rows[89]);
      volume.update(volumes[89]);
      const corrected_rows = rows.with(40, bar(40, 25));
      const corrected_volumes = volumes.with(40, { time: at(40), value: 90 });
      price.merge_history([corrected_rows[40]]);
      volume.merge_history([corrected_volumes[40]]);
      const corrected = values(live);
      const rebuilt = await fresh(corrected_rows, corrected_volumes);
      chart.set_replay_clock_micros(at(70) * 1e6);
      const replayed = values(live);
      const truncated = await fresh(corrected_rows.slice(0, 71), corrected_volumes.slice(0, 71));
      chart.set_replay_clock_micros(null);
      const resumed = values(live);

      for (const series of outputs(chart).filter(series => series.indicator_info().kind === "macd")) {
        series.set_indicator_output_style({ visible: false });
      }
      const before = snapshot(live);
      const restored = await make(corrected_rows, corrected_volumes);
      restored.chart.import_state(chart.export_state());
      const after = snapshot(restored);

      const rsi = outputs(chart).find(series => series.indicator_info().kind === "rsi");
      const total = outputs(chart).length;
      chart.remove_indicator_binding(rsi.indicator_info().binding_id);
      const without_rsi = outputs(chart).length;
      chart.remove_series(price);
      return { studies, corrected, rebuilt, replayed, truncated, resumed, before, after,
        counts: [total, without_rsi, outputs(chart).length] };
    } finally {
      for (const { chart, host } of charts) { chart.remove(); host.remove(); }
    }
  });
  const kinds = new Set(Object.keys(result.corrected).map(key => key.split(":")[0]));
  expect([...kinds].sort()).toEqual([...result.studies].sort());
  for (const [key, data] of Object.entries(result.corrected)) expect(data.length, key).toBeGreaterThan(0);
  expect(result.corrected).toEqual(result.rebuilt);
  expect(result.replayed).toEqual(result.truncated);
  expect(result.resumed).toEqual(result.corrected);
  expect(result.after).toEqual(result.before);
  const hidden = Object.entries(result.before).filter(([, output]) => !output.visible).map(([key]) => key);
  expect(hidden).toEqual(["macd:price:0", "macd:price:1", "macd:price:2"]);
  // Removing RSI takes its SMA with it; removing the price takes the rest.
  expect(result.counts).toEqual([result.counts[0], result.counts[0] - 2, 0]);
});

test("E07.28 narrow themed studies stay keyboard readable beside Lightweight Charts", async ({ page }, info) => {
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
    const rows = Array.from({ length: 80 }, (_, i) => {
      const close = 100 + 12 * Math.sin(i / 7) + (i % 5);
      return { time: 1_700_000_000 + i * 60, open: close - 1, high: close + 2, low: close - 3, close };
    });
    try {
      const price = chart.add_series("candlestick", { countdown_visible: false });
      price.set_data(rows);
      for (const kind of ["sma", "bollinger", "rsi", "macd"]) chart.add_indicator(price, kind, {});
      chart.time_scale().fit_content();
      const ref_price = baseline.addSeries(reference.CandlestickSeries);
      ref_price.setData(rows);
      const sma = chart.series_order().find(series => series.indicator_info()?.kind === "sma");
      const ref_sma = baseline.addSeries(reference.LineSeries);
      ref_sma.setData(sma.data());
      baseline.timeScale().fitContent();
      await frames();
      const dark = chart.take_screenshot().toDataURL();
      chart.apply_options({ theme: "light" });
      await frames();
      const light = chart.take_screenshot().toDataURL();
      const lightweight = baseline.takeScreenshot().toDataURL();

      const panes = [];
      for (const pane of new Set(chart.series_order().map(series => series.pane_index()))) {
        const members = chart.series_order().filter(series => series.pane_index() === pane);
        labels.length = 0;
        chart.accessibility().focus(pane);
        const press = key => document.activeElement.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true }));
        press("End");
        for (let i = 1; i < members.length; i++) press("ArrowDown");
        for (let i = 1; i < members.length; i++) press("ArrowUp");
        panes.push({ count: members.length, reached: new Set(labels).size, labels: [...new Set(labels)] });
      }
      return { dark, light, lightweight, panes };
    } finally {
      baseline.remove();
      chart.remove();
      host.remove();
      ref_host.remove();
    }
  });
  for (const name of ["dark", "light", "lightweight"]) {
    const body = Buffer.from(result[name].split(",")[1], "base64");
    await info.attach(`studies-${name}.png`, { body, contentType: "image/png" });
  }
  console.info(JSON.stringify(result.panes));
  expect(result.panes.length).toBe(3);
  // A lone series has nowhere to switch, so only shared panes announce a series.
  for (const pane of result.panes) expect(pane.reached).toBe(pane.count > 1 ? pane.count : 0);
});
