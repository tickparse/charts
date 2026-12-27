import { expect } from "@playwright/test";
import { test, wait_for_chart } from "./page_ready.mjs";

const BASE_TIME = 1_700_000_000;
const STEP = 60;

test.beforeEach(async ({ page }) => {
  page.on("pageerror", (error) => console.log(`[browser:pageerror] ${error.message}`));
});

test("E01 bulk history merge: 50k+5k prepend, duplicates, correction, interval deletion, whitespace and validation parity", async ({ page }) => {
  await page.goto("/?runtimeTest=presentedFrame&backend=canvas2d&forceFallbackAdapter=1");
  await wait_for_chart(page);

  const report = await page.evaluate(({ baseTime, step }) => {
    const initial = 50_000;
    const prepend = 5_000;
    const main = window.__main;
    const chart = window.__chart;

    const makeBar = (i) => {
      const o = 100 + Math.sin(i * 0.013) * 10 + i * 0.001;
      return [o, o + 1.5, o - 1.5, o + 0.4];
    };

    const t0 = new Float64Array(initial);
    const o0 = new Float64Array(initial);
    const h0 = new Float64Array(initial);
    const l0 = new Float64Array(initial);
    const c0 = new Float64Array(initial);
    for (let i = 0; i < initial; i++) {
      const idx = prepend + i;
      const [o, h, l, c] = makeBar(idx);
      t0[i] = baseTime + idx * step;
      o0[i] = o;
      h0[i] = h;
      l0[i] = l;
      c0[i] = c;
    }
    main.set_data_typed({ times: t0, open: o0, high: h0, low: l0, close: c0 });

    // Scroll back into older history and pin drawing + crosshair before prepending.
    chart.time_scale().apply_options({ bar_spacing: 8 });
    chart.time_scale().scroll_to_position(-49_700, false);
    const anchorTime = baseTime + (prepend + 250) * step;
    const anchorXBefore = chart.time_scale().time_to_coordinate(anchorTime);
    const drawStart = baseTime + (prepend + 240) * step;
    const drawEnd = baseTime + (prepend + 260) * step;
    const drawing = chart.add_drawing("trend_line", [
      { logical: chart.time_scale().coordinate_to_logical(chart.time_scale().time_to_coordinate(drawStart)), price: 110 },
      { logical: chart.time_scale().coordinate_to_logical(chart.time_scale().time_to_coordinate(drawEnd)), price: 115 },
    ]);

    // Prepend 5,000 older bars + 50 overlapping + 10 last-wins duplicates via typed columns.
    const pt = new Float64Array(prepend + 60);
    const po = new Float64Array(prepend + 60);
    const ph = new Float64Array(prepend + 60);
    const pl = new Float64Array(prepend + 60);
    const pc = new Float64Array(prepend + 60);
    for (let i = 0; i < prepend + 50; i++) {
      const [o, h, l, c] = makeBar(i);
      const bump = i >= prepend ? 0.5 : 0;
      pt[i] = baseTime + i * step;
      po[i] = o + bump;
      ph[i] = h + bump;
      pl[i] = l + bump;
      pc[i] = c + bump;
    }
    for (let k = 0; k < 10; k++) {
      const idx = prepend + k;
      const [o, h, l, c] = makeBar(idx);
      pt[prepend + 50 + k] = baseTime + idx * step;
      po[prepend + 50 + k] = o + 2.0;
      ph[prepend + 50 + k] = h + 2.0;
      pl[prepend + 50 + k] = l + 2.0;
      pc[prepend + 50 + k] = c + 2.0;
    }

    const tPrependStart = performance.now();
    const prependRes = main.merge_history_typed({ times: pt, open: po, high: ph, low: pl, close: pc });
    const prependMs = performance.now() - tPrependStart;
    const anchorXAfter = chart.time_scale().time_to_coordinate(anchorTime);
    const drawingAfter = drawing.points();

    // Interior correction + explicit whitespace + half-open interval deletion via object API.
    const replaceRes = main.merge_history(
      [
        { time: baseTime + 20_000 * step, open: 200, high: 210, low: 195, close: 205 },
        { time: baseTime + 20_001 * step }, // explicit whitespace
      ],
      { replace_range: { start: baseTime + 20_000 * step, end: baseTime + 20_100 * step } },
    );

    // Pure tail append keeps fast path (reindex_count === 0).
    const tailRes = main.merge_history([
      { time: baseTime + (initial + prepend) * step, open: 150, high: 155, low: 149, close: 152 },
    ]);

    // Invalid batches throw structured ChartError and preserve state.
    const countBeforeError = main.data().length;
    const errors = {};
    try {
      main.merge_history_typed({
        times: new Float64Array([baseTime]),
        open: new Float64Array([]),
        high: new Float64Array([1]),
        low: new Float64Array([1]),
        close: new Float64Array([1]),
      });
    } catch (e) {
      errors.lengthMismatch = e.code;
    }
    try {
      main.merge_history([], { replace_range: { start: baseTime + 1000, end: baseTime + 500 } });
    } catch (e) {
      errors.reversedRange = e.code;
    }
    try {
      main.merge_history([{ time: (baseTime + 10) * 1000, open: 1, high: 2, low: 1, close: 2 }]);
    } catch (e) {
      errors.msTimestamp = e.code;
    }

    const finalData = main.data();
    const countAfterError = finalData.length;

    // Clean reload comparison on a second series in the same chart (or fresh array check).
    const cleanLen = finalData.length;
    const wsRow = finalData.find((row) => row.time === baseTime + 20_001 * step);
    const deletedRow = finalData.find((row) => row.time === baseTime + 20_050 * step);
    const correctedRow = finalData.find((row) => row.time === baseTime + 20_000 * step);
    const duplicateWinRow = finalData.find((row) => row.time === baseTime + prepend * step);
    const [expectedDupO] = makeBar(prepend);

    return {
      prependRes,
      prependMs,
      anchorDeltaPx: Math.abs(anchorXAfter - anchorXBefore),
      drawingShiftStart: Math.round(drawingAfter[0].logical) - (240 + prepend),
      drawingShiftEnd: Math.round(drawingAfter[1].logical) - (260 + prepend),
      replaceRes,
      tailRes,
      errors,
      countBeforeError,
      countAfterError,
      cleanLen,
      wsIsWhitespace: wsRow !== undefined && !("close" in wsRow),
      deletedIsAbsent: deletedRow === undefined,
      correctedClose: correctedRow?.close ?? null,
      duplicateWinMatches: Math.abs((duplicateWinRow?.open ?? 0) - (expectedDupO + 2.0)) < 1e-9,
    };
  }, { baseTime: BASE_TIME, step: STEP });

  expect(report.prependRes.reindex_count).toBe(1);
  expect(report.prependRes.inserted).toBe(5_000);
  expect(report.prependRes.updated).toBe(50);
  expect(report.prependRes.diagnostics.deduplicated).toBe(10);
  expect(report.anchorDeltaPx).toBeLessThan(1e-4);
  expect(report.drawingShiftStart).toBe(0);
  expect(report.drawingShiftEnd).toBe(0);
  expect(report.replaceRes.reindex_count).toBe(1);
  expect(report.replaceRes.deleted).toBe(98);
  expect(report.replaceRes.whitespace).toBe(1);
  expect(report.tailRes.reindex_count).toBe(0);
  expect(report.tailRes.inserted).toBe(1);
  expect(report.errors).toEqual({
    lengthMismatch: "invalid_data",
    reversedRange: "invalid_options",
    msTimestamp: "invalid_data",
  });
  expect(report.countAfterError).toBe(report.countBeforeError);
  expect(report.wsIsWhitespace).toBe(true);
  expect(report.deletedIsAbsent).toBe(true);
  expect(report.correctedClose).toBe(205);
  expect(report.duplicateWinMatches).toBe(true);
});

test("E01 split timeline with missing bars reindexes once per bulk merge", async ({ page }) => {
  await page.goto("/?runtimeTest=presentedFrame&backend=canvas2d&forceFallbackAdapter=1");
  await wait_for_chart(page);

  const result = await page.evaluate(({ baseTime, step }) => {
    const s1 = window.__main;
    const s2 = window.__chart.add_series("line");

    s1.set_data(
      Array.from({ length: 100 }, (_, i) => ({
        time: baseTime + (100 + i * 2) * step,
        open: 100, high: 102, low: 98, close: 101,
      })),
    );
    s2.set_data(
      Array.from({ length: 100 }, (_, i) => ({
        time: baseTime + (101 + i * 3) * step,
        value: 50 + i,
      })),
    );

    const mergeRes = s1.merge_history(
      Array.from({ length: 60 }, (_, i) => ({
        time: baseTime + (40 + i) * step,
        open: 95, high: 97, low: 93, close: 96,
      })),
      { replace_range: { start: baseTime + 120 * step, end: baseTime + 160 * step } },
    );

    return {
      reindex_count: mergeRes.reindex_count,
      inserted: mergeRes.inserted,
      deleted: mergeRes.deleted,
      s1Count: s1.data().length,
      s2Count: s2.data().length,
    };
  }, { baseTime: BASE_TIME, step: STEP });

  expect(result.reindex_count).toBe(1);
  expect(result.inserted).toBe(60);
  expect(result.deleted).toBe(20);
  expect(result.s1Count).toBe(140);
  expect(result.s2Count).toBe(100);
});
