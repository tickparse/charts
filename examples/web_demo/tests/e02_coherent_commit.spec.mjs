import { expect } from "@playwright/test";
import { test, wait_for_chart } from "./page_ready.mjs";

const BASE_TIME = 1_700_000_000;
const STEP = 60;

test.beforeEach(async ({ page }) => {
  page.on("pageerror", (error) => console.log(`[browser:pageerror] ${error.message}`));
});

test("E02 coherent multi-series commit: observer consistency, atomic rejection, and clean-rebuild parity", async ({ page }) => {
  await page.goto("/?runtimeTest=presentedFrame&backend=canvas2d&forceFallbackAdapter=1");
  await wait_for_chart(page);

  const report = await page.evaluate(async ({ baseTime, step }) => {
    const chart = window.__chart;
    const price = window.__main;
    const volume = chart.add_series("histogram", { price_scale_id: "" });
    chart.set_series_volume_source(price, volume);

    const ema = chart.add_ema(price, 5);
    const volStudy = chart.add_volume(price, 4, volume);
    const vp = chart.add_volume_profile(price, volume, { rows: 12 });

    const count = 40;
    const makePrice = (i) => {
      const o = 100 + Math.sin(i * 0.2) * 5 + i * 0.1;
      return { time: baseTime + i * step, open: o, high: o + 1.5, low: o - 1.5, close: o + 0.5 };
    };
    const makeVol = (i) => ({ time: baseTime + i * step, value: 100 + (i % 7) * 20 });

    const initPrice = Array.from({ length: count }, (_, i) => makePrice(i + 10));
    const initVol = Array.from({ length: count }, (_, i) => makeVol(i + 10));

    const observed = [];
    price.subscribe_data_changed((scope) => {
      const pRows = price.data();
      const vRows = volume.data();
      const lastP = pRows[pRows.length - 1];
      const lastV = vRows[vRows.length - 1];
      observed.push({
        source: "price_sub",
        scope,
        revision: chart.data_revision(),
        priceLen: pRows.length,
        volLen: vRows.length,
        lastPriceTime: lastP?.time ?? null,
        lastVolTime: lastV?.time ?? null,
        lastVolValue: lastV?.value ?? null,
        volStudyLen: volStudy[0].data().length,
        vpTotal: vp.snapshot().total_volume,
      });
    });

    const committedEvents = [];
    chart.subscribe_data_committed((ev) => {
      committedEvents.push({
        revision: ev.revision,
        reindex_count: ev.reindex_count,
        seriesCount: ev.series.length,
        priceLen: price.data().length,
        volLen: volume.data().length,
      });
    });

    // 1. Atomic initial replace commit for both price and volume.
    const c1 = chart.commit_data([
      { series: price, mode: "replace", data: initPrice },
      { series: volume, mode: "replace", data: initVol },
    ]);

    // 2. Joint tail append: price callback must already see the new volume and new revision!
    const nextIdx = count + 10;
    const c2 = chart.commit_data([
      { series: price, mode: "merge", data: [{ time: baseTime + nextIdx * step, open: 120, high: 124, low: 118, close: 123 }] },
      { series: volume, mode: "merge", data: [{ time: baseTime + nextIdx * step, value: 999 }] },
    ]);

    // 3. Atomic rejection: valid price patch + malformed volume patch (ms timestamp),
    // mixed valid+invalid rows with replace_range, derived indicator output overwrite, and
    // foreign chart handle must all reject without mutating price, volume, revision, or observers.
    const revBeforeErr = chart.data_revision();
    const obsBeforeErr = observed.length;
    const commitsBeforeErr = committedEvents.length;
    const volBeforeErr = volume.data().length;
    const errors = {};
    try {
      chart.commit_data([
        { series: price, mode: "merge", data: [{ time: baseTime + (nextIdx + 1) * step, open: 200, high: 205, low: 195, close: 202 }] },
        { series: volume, mode: "merge", data: [{ time: (baseTime + (nextIdx + 1) * step) * 1000, value: 500 }] },
      ]);
    } catch (e) {
      errors.msTimestamp = e.code;
    }
    try {
      chart.commit_data([
        { series: price, mode: "merge", data: [{ time: baseTime + (nextIdx + 1) * step, open: 200, high: 205, low: 195, close: 202 }] },
        {
          series: volume,
          mode: "merge",
          data: [
            { time: baseTime + (nextIdx + 1) * step, value: 120 },
            { time: baseTime + (nextIdx + 2) * step, value: Number.POSITIVE_INFINITY },
          ],
          replace_range: { start: baseTime + 15 * step, end: baseTime + 20 * step },
        },
      ]);
    } catch (e) {
      errors.mixedInvalid = e.code;
    }
    try {
      chart.commit_data([
        { series: ema, mode: "replace", data: [{ time: baseTime + 10 * step, value: 999 }] },
      ]);
    } catch (e) {
      errors.indicatorOutput = e.code;
    }
    // Foreign chart handle rejection (Finding 4 regression).
    const foreignHost = document.createElement("div");
    foreignHost.style.width = "200px";
    foreignHost.style.height = "120px";
    document.body.appendChild(foreignHost);
    let foreignLenAfter = null;
    try {
      const { create_chart } = await import("/dist/charts_financial.js");
      const foreignChart = await create_chart(foreignHost, { renderer: "canvas2d" });
      const foreignMain = foreignChart.add_series("candlestick");
      foreignMain.set_data([{ time: baseTime, open: 10, high: 12, low: 9, close: 11 }]);
      try {
        chart.commit_data([
          { series: foreignMain, mode: "replace", data: [{ time: baseTime, open: 777, high: 778, low: 776, close: 777 }] },
        ]);
      } catch (e) {
        errors.foreignHandle = e.code;
      }
      foreignLenAfter = foreignMain.data().length;
      foreignChart.remove();
    } finally {
      foreignHost.remove();
    }

    const volAfterErr = volume.data().length;
    const revAfterErr = chart.data_revision();
    const obsCountDeltaOnErr = observed.length - obsBeforeErr;
    const commitCountDeltaOnErr = committedEvents.length - commitsBeforeErr;

    // 4. Joint historical prepend + interior correction via typed columns.
    const prependTimes = new Float64Array(11);
    const pOpen = new Float64Array(11);
    const pHigh = new Float64Array(11);
    const pLow = new Float64Array(11);
    const pClose = new Float64Array(11);
    const vVal = new Float64Array(11);
    for (let i = 0; i < 10; i++) {
      const row = makePrice(i);
      prependTimes[i] = row.time;
      pOpen[i] = row.open;
      pHigh[i] = row.high;
      pLow[i] = row.low;
      pClose[i] = row.close;
      vVal[i] = makeVol(i).value;
    }
    // Interior correction at idx 25.
    prependTimes[10] = baseTime + 25 * step;
    pOpen[10] = 135;
    pHigh[10] = 140;
    pLow[10] = 130;
    pClose[10] = 138;
    vVal[10] = 1500;

    const c3 = chart.commit_data([
      { series: price, mode: "merge", columns: { times: prependTimes, open: pOpen, high: pHigh, low: pLow, close: pClose } },
      { series: volume, mode: "merge", columns: { times: prependTimes, open: vVal, high: vVal, low: vVal, close: vVal } },
    ]);

    return {
      c1,
      c2,
      c3,
      errors,
      volBeforeErr,
      volAfterErr,
      foreignLenAfter,
      revAfterErr,
      revBeforeErr,
      obsCountDeltaOnErr,
      commitCountDeltaOnErr,
      observed,
      committedEvents,
      finalPriceLen: price.data().length,
      finalVolLen: volume.data().length,
      emaLast: ema.last_value_data(true)?.value ?? null,
      volMaLast: volStudy[1].last_value_data(true)?.value ?? null,
      vpTotal: vp.snapshot().total_volume,
    };
  }, { baseTime: BASE_TIME, step: STEP });

  expect(report.c1.changed).toBe(true);
  expect(report.c1.reindex_count).toBe(1);
  expect(report.c2.changed).toBe(true);
  expect(report.c2.reindex_count).toBe(0);
  expect(report.c2.revision).toBe(report.c1.revision + 1);
  expect(report.c3.changed).toBe(true);
  expect(report.c3.reindex_count).toBe(1);

  // Atomic rejections verified (including mixed invalid + replace_range, indicator output, foreign handle).
  expect(report.errors).toEqual({
    msTimestamp: "invalid_data",
    mixedInvalid: "invalid_data",
    indicatorOutput: "unsupported_operation",
    foreignHandle: "invalid_handle",
  });
  expect(report.volAfterErr).toBe(report.volBeforeErr);
  expect(report.foreignLenAfter).toBe(1);
  expect(report.revAfterErr).toBe(report.revBeforeErr);
  expect(report.obsCountDeltaOnErr).toBe(0);
  expect(report.commitCountDeltaOnErr).toBe(0);

  // Critical invariant: no price callback EVER observed stale volume or stale revision!
  for (const obs of report.observed) {
    expect(obs.priceLen).toBe(obs.volLen);
    expect(obs.lastPriceTime).toBe(obs.lastVolTime);
    expect(obs.volStudyLen).toBe(obs.priceLen);
  }
  const tailObs = report.observed[1];
  expect(tailObs.revision).toBe(report.c2.revision);
  expect(tailObs.lastVolValue).toBe(999);
  expect(report.finalPriceLen).toBe(51);
  expect(report.finalVolLen).toBe(51);
  expect(report.emaLast).not.toBeNull();
  expect(report.volMaLast).not.toBeNull();
  expect(report.vpTotal).toBeGreaterThan(0);
});

test("E02 max_points under prepend at capacity, coupled OHLCV alignment, and repeated eviction", async ({ page }) => {
  await page.goto("/?runtimeTest=presentedFrame&backend=canvas2d&forceFallbackAdapter=1");
  await wait_for_chart(page);

  const report = await page.evaluate(async ({ baseTime, step }) => {
    const chart = window.__chart;
    const price = window.__main;
    const volume = chart.add_series("histogram", { price_scale_id: "" });
    chart.set_series_volume_source(price, volume);
    price.apply_options({ max_points: 64 });

    const rowP = (i) => ({ time: baseTime + i * step, open: 100, high: 102, low: 98, close: 101 });
    const rowV = (i) => ({ time: baseTime + i * step, value: 50 + i });

    // Fill to exact capacity (64 bars: 100..164).
    chart.commit_data([
      { series: price, mode: "replace", data: Array.from({ length: 64 }, (_, i) => rowP(100 + i)) },
      { series: volume, mode: "replace", data: Array.from({ length: 64 }, (_, i) => rowV(100 + i)) },
    ]);

    // Prepend 20 older bars at capacity: retains 100..164 without losing existing bars, reports bounds.
    const atCap = price.merge_history(Array.from({ length: 20 }, (_, i) => rowP(80 + i)));
    const evictionReport = price.last_eviction();

    // Repeated live appends across 10 cycles keep both coupled price and volume strictly <= 64 and aligned.
    let tip = 164;
    let maxSeenP = 0;
    let maxSeenV = 0;
    let allAligned = true;
    let lastEvictStart = null;
    let lastRetainedStart = null;
    for (let cycle = 0; cycle < 10; cycle++) {
      const batchP = Array.from({ length: 12 }, (_, i) => rowP(tip + i));
      const batchV = Array.from({ length: 12 }, (_, i) => rowV(tip + i));
      tip += 12;
      const res = chart.commit_data([
        { series: price, mode: "merge", data: batchP },
        { series: volume, mode: "merge", data: batchV },
      ]);
      const pData = price.data();
      const vData = volume.data();
      maxSeenP = Math.max(maxSeenP, pData.length);
      maxSeenV = Math.max(maxSeenV, vData.length);
      if (pData.length !== vData.length || pData[0].time !== vData[0].time) {
        allAligned = false;
      }
      if (res.series[0].evicted > 0) {
        lastEvictStart = res.series[0].evicted_start_time;
        lastRetainedStart = res.series[0].retained_start_time;
      }
    }

    return {
      atCap,
      evictionReport,
      maxSeenP,
      maxSeenV,
      allAligned,
      lastEvictStart,
      lastRetainedStart,
    };
  }, { baseTime: BASE_TIME, step: STEP });

  expect(report.atCap.changed).toBe(false);
  expect(report.atCap.reindex_count).toBe(0);
  expect(report.atCap.evicted).toBe(20);
  expect(report.atCap.evicted_start_time).toBe(BASE_TIME + 80 * STEP);
  expect(report.atCap.evicted_end_time).toBe(BASE_TIME + 99 * STEP);
  expect(report.atCap.retained_start_time).toBe(BASE_TIME + 100 * STEP);
  expect(report.atCap.total_rows).toBe(64);
  expect(report.evictionReport?.evicted).toBe(20);
  expect(report.maxSeenP).toBeLessThanOrEqual(64);
  expect(report.maxSeenV).toBeLessThanOrEqual(64);
  expect(report.allAligned).toBe(true);
  expect(report.lastEvictStart).not.toBeNull();
  expect(report.lastRetainedStart).toBeGreaterThan(report.lastEvictStart);
});
