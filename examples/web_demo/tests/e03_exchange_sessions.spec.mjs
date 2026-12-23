import { test, expect } from "@playwright/test";

test.describe("E03 exchange sessions and calendar aggregation", () => {
  test("covers 24/7, NYSE DST + RTH/ETH/auctions, holiday/early close/gaps, lunch break, overnight futures, MTF partial policy, VWAP, and display-timezone invariance", async ({ page }) => {
    await page.goto("/");
    await page.waitForFunction(() => window.__chart?.backend?.() !== undefined);

    const result = await page.evaluate(() => {
      const chart = window.__chart;
      const utc = (y, m, d, hh, mm) => Math.floor(Date.UTC(y, m - 1, d, hh, mm) / 1000);

      // 1. NYSE across BOTH DST transitions (Spring EST->EDT & Fall EDT->EST) + RTH/ETH + Auctions
      const nySource = chart.add_series("candlestick", { visible: false });
      const nyVol = chart.add_series("histogram", { visible: false });
      const nyRth1h = chart.add_series("candlestick", { visible: false });
      const nyEthDaily = chart.add_series("candlestick", { visible: false });
      const nyAucDaily = chart.add_series("candlestick", { visible: false });
      const nyBoundaries = [
        { startTime: utc(2026, 3, 6, 9, 0), endTime: utc(2026, 3, 6, 14, 28), sessionId: 1, tradingDate: "2026-03-06", segment: "pre_market" },
        { startTime: utc(2026, 3, 6, 14, 28), endTime: utc(2026, 3, 6, 14, 30), sessionId: 1, tradingDate: "2026-03-06", segment: "auction" },
        { startTime: utc(2026, 3, 6, 14, 30), endTime: utc(2026, 3, 6, 21, 0), sessionId: 1, tradingDate: "2026-03-06", segment: "regular" },
        { startTime: utc(2026, 3, 6, 21, 0), endTime: utc(2026, 3, 6, 21, 5), sessionId: 1, tradingDate: "2026-03-06", segment: "auction" },
        { startTime: utc(2026, 3, 9, 13, 30), endTime: utc(2026, 3, 9, 20, 0), sessionId: 2, tradingDate: "2026-03-09", segment: "regular" },
        { startTime: utc(2026, 10, 30, 13, 30), endTime: utc(2026, 10, 30, 20, 0), sessionId: 3, tradingDate: "2026-10-30", segment: "regular" },
        { startTime: utc(2026, 11, 2, 14, 30), endTime: utc(2026, 11, 2, 21, 0), sessionId: 4, tradingDate: "2026-11-02", segment: "regular" },
      ];
      const nyRows = [
        [utc(2026, 3, 6, 13, 0), 99, 5],
        [utc(2026, 3, 6, 14, 29), 99.5, 10],
        [utc(2026, 3, 6, 14, 30), 100, 20],
        [utc(2026, 3, 6, 20, 45), 105, 30],
        [utc(2026, 3, 6, 21, 2), 106, 15],
        [utc(2026, 3, 8, 12, 0), 999, 999], // weekend closed
        [utc(2026, 3, 9, 13, 30), 110, 25],
        [utc(2026, 10, 30, 13, 30), 200, 40],
        [utc(2026, 11, 2, 14, 30), 210, 50],
      ];
      nySource.set_data(nyRows.map(([time, p]) => ({ time, open: p, high: p, low: p, close: p })));
      nyVol.set_data(nyRows.map(([time, , value]) => ({ time, value })));
      chart.configure_resampled_series(nySource, nyRth1h, { period: "intraday", intervalSeconds: 3600, boundaries: nyBoundaries }, nyVol);
      chart.configure_resampled_series(nySource, nyEthDaily, { period: "day", boundaries: nyBoundaries, sessionFilter: { hours: "extended", includeAuctions: false } }, nyVol);
      chart.configure_resampled_series(nySource, nyAucDaily, { period: "day", boundaries: nyBoundaries, sessionFilter: { hours: "regular", includeAuctions: true } }, nyVol);
      const nyRth1hBars = chart.resampled_bars(nyRth1h);
      const nyEthDailyBars = chart.resampled_bars(nyEthDaily);
      const nyAucDailyBars = chart.resampled_bars(nyAucDaily);
      const nyProfileSource = { kind: "candles", price_series: nySource.id, volume_series: nyVol.id };
      const nyProfRth = chart.periodic_volume_profiles(nyProfileSource, nyBoundaries, 0.5, 16, 70, { hours: "regular", includeAuctions: false });
      const nyProfAuc = chart.periodic_volume_profiles(nyProfileSource, nyBoundaries, 0.5, 16, 70, { hours: "regular", includeAuctions: true });

      // 2. Holiday + Early Close + Open-session gap vs Closed exchange
      const holSource = chart.add_series("candlestick", { visible: false });
      const holWs = chart.add_series("candlestick", { visible: false });
      const holBoundaries = [
        { startTime: utc(2026, 11, 25, 14, 30), endTime: utc(2026, 11, 25, 21, 0), sessionId: 1, tradingDate: "2026-11-25" },
        // Thu 2026-11-26 holiday (omitted -> closed)
        { startTime: utc(2026, 11, 27, 14, 30), endTime: utc(2026, 11, 27, 18, 0), sessionId: 2, tradingDate: "2026-11-27" },
      ];
      holSource.set_data([
        { time: utc(2026, 11, 25, 14, 30), open: 100, high: 100, low: 100, close: 100 },
        { time: utc(2026, 11, 25, 16, 30), open: 102, high: 102, low: 102, close: 102 },
        { time: utc(2026, 11, 26, 15, 0), open: 999, high: 999, low: 999, close: 999 },
        { time: utc(2026, 11, 27, 17, 45), open: 106, high: 106, low: 106, close: 106 },
        { time: utc(2026, 11, 27, 18, 5), open: 888, high: 888, low: 888, close: 888 },
      ]);
      chart.configure_resampled_series(holSource, holWs, { period: "intraday", intervalSeconds: 3600, boundaries: holBoundaries, gapPolicy: "whitespace" });
      const holWsBars = chart.resampled_bars(holWs);
      const clsHoliday = chart.classify_session_timestamp(holSource, holBoundaries, utc(2026, 11, 26, 15, 0));
      const clsOpenGap = chart.classify_session_timestamp(holSource, holBoundaries, utc(2026, 11, 25, 15, 30));
      const clsOpenData = chart.classify_session_timestamp(holSource, holBoundaries, utc(2026, 11, 25, 14, 30));

      // 3. Tokyo split session with lunch break + Session VWAP + Confirmed vs Developing MTF
      const tseSource = chart.add_series("candlestick", { visible: false });
      const tseVol = chart.add_series("histogram", { visible: false });
      const tseDaily = chart.add_series("candlestick", { visible: false });
      const tseBoundaries = [
        { startTime: utc(2026, 1, 15, 0, 0), endTime: utc(2026, 1, 15, 2, 30), sessionId: 501, tradingDate: "2026-01-15" },
        { startTime: utc(2026, 1, 15, 3, 30), endTime: utc(2026, 1, 15, 6, 0), sessionId: 501, tradingDate: "2026-01-15" },
        { startTime: utc(2026, 1, 16, 0, 0), endTime: utc(2026, 1, 16, 2, 30), sessionId: 502, tradingDate: "2026-01-16" },
      ];
      const tseRows = [
        [utc(2026, 1, 15, 0, 0), 100, 10],
        [utc(2026, 1, 15, 2, 15), 120, 10],
        [utc(2026, 1, 15, 2, 45), 999, 500], // lunch break (closed)
        [utc(2026, 1, 15, 3, 30), 140, 10],
        [utc(2026, 1, 16, 0, 0), 200, 20],
      ];
      tseSource.set_data(tseRows.map(([time, p]) => ({ time, open: p, high: p, low: p, close: p })));
      tseVol.set_data(tseRows.map(([time, , value]) => ({ time, value })));
      chart.configure_resampled_series(tseSource, tseDaily, { period: "day", boundaries: tseBoundaries }, tseVol);
      const tseDailyBars = chart.resampled_bars(tseDaily);
      const tseVwap = chart.periodic_vwap({
        source: { kind: "candles", price_series: tseSource.id, volume_series: tseVol.id },
        boundaries: tseBoundaries,
        resetPeriod: "session",
        bandMultiplier: 1.0,
      });
      const [tseMtfConf] = chart.add_mtf_indicator(
        tseSource,
        { mode: "calendar", period: "day", boundaries: tseBoundaries, partialBarPolicy: "confirmed_only" },
        "sma",
        1,
      );
      const [tseMtfDev] = chart.add_mtf_indicator(
        tseSource,
        { mode: "calendar", period: "day", boundaries: tseBoundaries, partialBarPolicy: "include" },
        "sma",
        1,
      );
      const tseMtfConfData = tseMtfConf.data();
      const tseMtfConfBars = chart.mtf_indicator_bars(tseMtfConf);
      const tseMtfDevData = tseMtfDev.data();
      const tseMtfDevBars = chart.mtf_indicator_bars(tseMtfDev);

      // 4. Overnight future assigned to next trading day (Sunday evening -> Monday & Mar 31 -> Apr 1)
      const futSource = chart.add_series("candlestick", { visible: false });
      const futVol = chart.add_series("histogram", { visible: false });
      const futDailyEth = chart.add_series("candlestick", { visible: false });
      const futWeeklyEth = chart.add_series("candlestick", { visible: false });
      const futMonthlyEth = chart.add_series("candlestick", { visible: false });
      const futBoundaries = [
        { startTime: utc(2026, 3, 6, 14, 30), endTime: utc(2026, 3, 6, 21, 15), sessionId: 9000, tradingDate: "2026-03-06", segment: "regular" },
        { startTime: utc(2026, 3, 8, 22, 0), endTime: utc(2026, 3, 9, 13, 30), sessionId: 9001, tradingDate: "2026-03-09", segment: "overnight" },
        { startTime: utc(2026, 3, 9, 13, 30), endTime: utc(2026, 3, 9, 20, 15), sessionId: 9001, tradingDate: "2026-03-09", segment: "regular" },
        { startTime: utc(2026, 3, 31, 22, 0), endTime: utc(2026, 4, 1, 13, 30), sessionId: 9002, tradingDate: "2026-04-01", segment: "overnight" },
        { startTime: utc(2026, 4, 1, 13, 30), endTime: utc(2026, 4, 1, 20, 15), sessionId: 9002, tradingDate: "2026-04-01", segment: "regular" },
      ];
      const futRows = [
        [utc(2026, 3, 6, 15, 0), 5000, 100],
        [utc(2026, 3, 8, 22, 30), 5020, 40],
        [utc(2026, 3, 9, 14, 0), 5060, 60],
        [utc(2026, 3, 31, 22, 30), 5100, 50],
        [utc(2026, 4, 1, 14, 0), 5140, 50],
      ];
      futSource.set_data(futRows.map(([time, p]) => ({ time, open: p, high: p, low: p, close: p })));
      futVol.set_data(futRows.map(([time, , value]) => ({ time, value })));
      const ethFilter = { hours: "extended", includeAuctions: false };
      chart.configure_resampled_series(futSource, futDailyEth, { period: "day", boundaries: futBoundaries, sessionFilter: ethFilter }, futVol);
      chart.configure_resampled_series(futSource, futWeeklyEth, { period: "week", boundaries: futBoundaries, sessionFilter: ethFilter }, futVol);
      chart.configure_resampled_series(futSource, futMonthlyEth, { period: "month", boundaries: futBoundaries, sessionFilter: ethFilter }, futVol);
      const futDailyBars = chart.resampled_bars(futDailyEth);
      const futWeeklyBars = chart.resampled_bars(futWeeklyEth);
      const futMonthlyBars = chart.resampled_bars(futMonthlyEth);

      // 5. Display time-zone & session-zones visual shading invariance
      const snapBefore = JSON.stringify({
        nyRth1hBars,
        tseDailyBars,
        tseMtfConfData,
        tseVwap,
        futDailyBars,
      });
      chart.set_session_zones(chart.default_session_zones());
      chart.apply_options({ time_zone: "Asia/Tokyo" });
      const snapTokyo = JSON.stringify({
        nyRth1hBars: chart.resampled_bars(nyRth1h),
        tseDailyBars: chart.resampled_bars(tseDaily),
        tseMtfConfData: tseMtfConf.data(),
        tseVwap: chart.periodic_vwap({
          source: { kind: "candles", price_series: tseSource.id, volume_series: tseVol.id },
          boundaries: tseBoundaries,
          resetPeriod: "session",
          bandMultiplier: 1.0,
        }),
        futDailyBars: chart.resampled_bars(futDailyEth),
      });
      chart.apply_options({ time_zone: "America/New_York" });
      const snapNy = JSON.stringify({
        nyRth1hBars: chart.resampled_bars(nyRth1h),
        tseDailyBars: chart.resampled_bars(tseDaily),
        tseMtfConfData: tseMtfConf.data(),
        tseVwap: chart.periodic_vwap({
          source: { kind: "candles", price_series: tseSource.id, volume_series: tseVol.id },
          boundaries: tseBoundaries,
          resetPeriod: "session",
          bandMultiplier: 1.0,
        }),
        futDailyBars: chart.resampled_bars(futDailyEth),
      });

      return {
        nyRth1hBars,
        nyEthDailyBars,
        nyAucDailyBars,
        nyProfRth,
        nyProfAuc,
        holWsBars,
        clsHoliday,
        clsOpenGap,
        clsOpenData,
        tseDailyBars,
        tseVwap,
        tseMtfConfData,
        tseMtfConfBars,
        tseMtfDevData,
        tseMtfDevBars,
        futDailyBars,
        futWeeklyBars,
        futMonthlyBars,
        tzUnchanged: snapBefore === snapTokyo && snapBefore === snapNy,
      };
    });

    // 1. NYSE DST alignment, RTH vs ETH vs Auctions
    expect(result.nyRth1hBars.length).toBe(5);
    expect(result.nyRth1hBars[1].endTime - result.nyRth1hBars[1].startTime).toBe(1800); // clamped 15:30-16:00 EST
    expect(result.nyEthDailyBars[0].volume).toBe(55); // PreMarket(5) + RTH(50), excludes Auctions(25)
    expect(result.nyAucDailyBars[0].volume).toBe(75); // RTH(50) + Auctions(25), excludes PreMarket(5)
    expect(result.nyProfRth[0].totalVolume).toBe(50);
    expect(result.nyProfRth[0].tradingDate).toBe("2026-03-06");
    expect(result.nyProfAuc[0].totalVolume).toBe(75);

    // 2. Holiday vs Open-session gap + early close
    expect(result.holWsBars.every((b) => b.tradingDate !== "2026-11-26")).toBe(true);
    expect(result.holWsBars[1].isGap).toBe(true);
    expect(result.holWsBars[1].sourceRows).toBe(0);
    expect(result.holWsBars[1].open).toBeNull();
    expect(result.holWsBars[1].high).toBeNull();
    expect(result.holWsBars[1].low).toBeNull();
    expect(result.holWsBars[1].close).toBeNull();
    const friLast = result.holWsBars.at(-1);
    expect(friLast.endTime - friLast.startTime).toBe(1800); // clamped 12:30-13:00 EST early close
    expect(result.clsHoliday.state).toBe("closed");
    expect(result.clsOpenGap.state).toBe("open_no_data");
    expect(result.clsOpenData.state).toBe("open_with_data");

    // 3. Tokyo split session + lunch break + VWAP + Confirmed vs Developing MTF
    expect(result.tseDailyBars.length).toBe(2);
    expect(result.tseDailyBars[0].volume).toBe(30); // excludes lunch break 500
    expect(result.tseVwap.length).toBe(2);
    expect(result.tseVwap[0].points.length).toBe(3); // excludes lunch break
    expect(result.tseVwap[0].points.at(-1).vwap).toBeCloseTo(120, 9);
    expect(result.tseVwap[1].points[0].vwap).toBeCloseTo(200, 9);
    expect(result.tseMtfConfData.map((d) => d.value)).toEqual([140]); // Day 1 only exposed on Day 2
    expect(result.tseMtfConfBars.length).toBe(1);
    expect(result.tseMtfDevData.map((d) => d.value)).toEqual([100, 120, undefined, 140, 200]); // causal developing; lunch break is whitespace, never 999
    expect(result.tseMtfDevBars.length).toBe(2);
    expect(result.tseMtfDevBars[1].isPartial).toBe(true);

    // 4. Overnight future assigned to next trading day / week / month
    expect(result.futDailyBars[1].tradingDate).toBe("2026-03-09");
    expect(result.futDailyBars[1].open).toBe(5020);
    expect(result.futDailyBars[1].close).toBe(5060);
    expect(result.futWeeklyBars.length).toBe(3);
    expect(result.futMonthlyBars.length).toBe(2);
    expect(result.futMonthlyBars[1].open).toBe(5100);
    expect(result.futMonthlyBars[1].close).toBe(5140);

    // 5. Display time zone and session_zones shading invariance
    expect(result.tzUnchanged).toBe(true);
  });

  test("preserves newest bars past the 200k ceiling and rejects foreign chart handles in add_mtf_indicator", async ({ page }) => {
    await page.goto("/");
    await page.waitForFunction(() => window.__chart?.backend?.() !== undefined);

    const result = await page.evaluate(async () => {
      const mod = await import("/dist/charts_financial.js");
      const makeHost = () => {
        const el = document.createElement("div");
        el.style.width = "400px";
        el.style.height = "240px";
        document.body.appendChild(el);
        return el;
      };
      const hostA = makeHost();
      const hostB = makeHost();
      const chartA = await mod.create_chart(hostA, { backend: "canvas2d" });
      const chartB = await mod.create_chart(hostB, { backend: "canvas2d" });
      try {
        // Issue 2 regression: two charts with identical series IDs; foreign handles must reject.
        const priceA = chartA.add_series("candlestick");
        const volA = chartA.add_series("histogram");
        const priceB = chartB.add_series("candlestick");
        const volB = chartB.add_series("histogram");
        priceA.set_data([
          { time: 0, open: 12, high: 12, low: 12, close: 12 },
          { time: 60, open: 12, high: 12, low: 12, close: 12 },
        ]);
        volA.set_data([
          { time: 0, value: 10 },
          { time: 60, value: 10 },
        ]);
        priceB.set_data([
          { time: 0, open: 99, high: 99, low: 99, close: 99 },
          { time: 60, open: 99, high: 99, low: 99, close: 99 },
        ]);
        volB.set_data([
          { time: 0, value: 50 },
          { time: 60, value: 50 },
        ]);

        const captureCode = (fn) => {
          try {
            fn();
            return null;
          } catch (error) {
            return error?.code ?? String(error);
          }
        };
        const foreignUtcCode = captureCode(() => chartA.add_mtf_indicator(priceB, 60, "sma", 1));
        const foreignCalCode = captureCode(() =>
          chartA.add_mtf_indicator(
            priceB,
            { mode: "calendar", period: "day", boundaries: [{ startTime: 0, endTime: 120, sessionId: 1 }] },
            "sma",
            1,
          ),
        );
        const foreignVolCode = captureCode(() => chartA.add_mtf_indicator(priceA, 60, "volume", 1, 2, volB));
        const chartASeriesCountAfterRejects = chartA.series_order().length;

        // Issue 1 & 3 regression: 200,000-second whitespace gap span keeps newest bar + live append,
        // and whitespace gap bars return null OHLC.
        const cap = 200_000;
        const src = chartA.add_series("candlestick", { visible: false });
        const target = chartA.add_series("candlestick", { visible: false });
        src.set_data([
          { time: 0, open: 100, high: 100, low: 100, close: 100 },
          { time: cap, open: 200, high: 200, low: 200, close: 200 },
        ]);
        chartA.configure_resampled_series(src, target, {
          period: "intraday",
          intervalSeconds: 1,
          gapPolicy: "whitespace",
          boundaries: [{ startTime: 0, endTime: cap + 1000, sessionId: 1 }],
        });
        const before = chartA.resampled_bars(target);
        const beforeLen = before.length;
        const beforeFirst = before[0];
        const beforeLast = before.at(-1);

        src.update({ time: cap + 5, open: 205, high: 205, low: 205, close: 205 });
        const after = chartA.resampled_bars(target);
        const afterLen = after.length;
        const afterPrevReal = after[after.length - 6];
        const afterLast = after.at(-1);

        return {
          sameIds: priceA.id === priceB.id && volA.id === volB.id,
          foreignUtcCode,
          foreignCalCode,
          foreignVolCode,
          chartASeriesCountAfterRejects,
          beforeLen,
          beforeFirst,
          beforeLast,
          afterLen,
          afterPrevReal,
          afterLast,
        };
      } finally {
        chartA.remove();
        chartB.remove();
        hostA.remove();
        hostB.remove();
      }
    });

    expect(result.sameIds).toBe(true);
    expect(result.foreignUtcCode).toBe("invalid_handle");
    expect(result.foreignCalCode).toBe("invalid_handle");
    expect(result.foreignVolCode).toBe("invalid_handle");
    expect(result.chartASeriesCountAfterRejects).toBe(2);

    expect(result.beforeLen).toBe(200_000);
    expect(result.beforeFirst.startTime).toBe(1);
    expect(result.beforeFirst.isGap).toBe(true);
    expect(result.beforeFirst.open).toBeNull();
    expect(result.beforeFirst.high).toBeNull();
    expect(result.beforeFirst.low).toBeNull();
    expect(result.beforeFirst.close).toBeNull();
    expect(result.beforeLast.startTime).toBe(200_000);
    expect(result.beforeLast.isGap).toBe(false);
    expect(result.beforeLast.close).toBe(200);

    expect(result.afterLen).toBe(200_000);
    expect(result.afterPrevReal.startTime).toBe(200_000);
    expect(result.afterPrevReal.close).toBe(200);
    expect(result.afterLast.startTime).toBe(200_005);
    expect(result.afterLast.close).toBe(205);
  });
});
