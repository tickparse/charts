import { expect } from "@playwright/test";
import { test, wait_for_chart } from "./page_ready.mjs";

test.describe("E04.1 price formatters trace and raw feed survival", () => {
  test("traces price_format, min_move, precision, and custom formatters across ticks, crosshair, markers, drawings, accessibility, and raw exports", async ({ page }) => {
    await page.goto("/?runtimeTest=presentedFrame&backend=canvas2d&forceFallbackAdapter=1");
    await wait_for_chart(page);

    const result = await page.evaluate(() => {
      const chart = window.__chart;
      chart.apply_options({ leftPriceScale: { visible: true } });

      const rawBars = [
        { time: 1_700_000_000, open: 100.12345678, high: 105.98765432, low: 99.00000001, close: 101.25789123 },
        { time: 1_700_000_060, open: 101.25789123, high: 103.5, low: 100.125, close: 102.375 },
        { time: 1_700_000_120, open: 102.375, high: 104.25, low: 101.0, close: 103.12345678 },
      ];
      const main = window.__main;
      main.set_data(rawBars);

      const leftSeries = chart.add_series("line", {
        price_scale_id: "left",
        price_format: { type: "price", precision: 4, min_move: 0.0001 },
      });
      leftSeries.set_data([
        { time: 1_700_000_000, value: 1.11111 },
        { time: 1_700_000_060, value: 1.23456 },
        { time: 1_700_000_120, value: 1.34567 },
      ]);

      const volSeries = chart.add_series("histogram", {
        pane_index: 1,
        price_format: { type: "volume", precision: 1 },
      });
      volSeries.set_data([
        { time: 1_700_000_000, value: 1500 },
        { time: 1_700_000_060, value: 2500 },
        { time: 1_700_000_120, value: 2_500_000 },
      ]);

      main.set_markers([
        {
          time: 1_700_000_000,
          position: "atPriceTop",
          price: 101.25789123,
          shape: "circle",
          color: "#f59e0b",
          text: "M1",
        },
      ]);

      const drawing = chart.add_drawing(
        "horizontal_line",
        [{ logical: 0, price: 101.25789123 }],
      );
      const leftDrawing = chart.add_drawing(
        "horizontal_line",
        [{ logical: 1, price: 1.23456 }],
        { price_scale_id: "left" },
      );

      chart.time_scale().fit_content();

      const snapFor = (series, idx) =>
        chart.value_snapshot(idx).find((entry) => entry.series === series) ?? null;

      // Capture crosshair subscription payload for raw vs formatted values.
      let crosshairRawClose = null;
      let crosshairFormattedClose = null;
      const onCrosshair = (params) => {
        const pt = params.series_data.get(main);
        if (pt && "close" in pt) crosshairRawClose = pt.close;
        const s = params.value_snapshot.find((entry) => entry.series === main);
        if (s) crosshairFormattedClose = s.formatted_close;
      };
      chart.subscribe_crosshair_move(onCrosshair);

      const snapshots = {};

      // 1. Default format (precision 2, min_move 0.01)
      snapshots.defaultFmt = {
        mainFmt: main.price_formatter()(101.25789123),
        mainLast: main.last_value_data(true),
        mainSnap0: snapFor(main, 0)?.formatted_close ?? null,
        leftFmt: leftSeries.price_formatter()(1.23456),
        volFmt: volSeries.price_formatter()(2_500_000),
      };

      // 2. min_move 0.25 and 0.05 and high precision 1e-8 and negative values
      main.apply_options({ price_format: { type: "price", precision: 2, min_move: 0.25 } });
      snapshots.quarterTick = {
        fmt: main.price_formatter()(101.25789123),
        snap0: snapFor(main, 0)?.formatted_close ?? null,
      };

      main.apply_options({ price_format: { type: "price", precision: 2, min_move: 0.05 } });
      snapshots.nickelTick = {
        fmt: main.price_formatter()(101.23),
        negFmt: main.price_formatter()(-12.34),
      };

      main.apply_options({ price_format: { type: "price", precision: 8, min_move: 0.00000001 } });
      snapshots.highPrecision = {
        fmt: main.price_formatter()(0.00000001),
        snap0: snapFor(main, 0)?.formatted_close ?? null,
      };

      // 3. Chart-level localization.price_formatter applies to default-format main series
      //    without overriding leftSeries (4-dec) or volSeries (volume), and clears via undefined.
      main.apply_options({ price_format: { type: "price", precision: 2, min_move: 0.01 } });
      chart.apply_options({
        localization: {
          price_formatter: (p) => `$${p.toFixed(1)}`,
        },
      });
      snapshots.chartLocalization = {
        mainFmt: main.price_formatter()(101.25789123),
        mainSnap0: snapFor(main, 0)?.formatted_close ?? null,
        leftFmt: leftSeries.price_formatter()(1.23456),
        leftSnap1: snapFor(leftSeries, 1)?.formatted_value ?? null,
        volFmt: volSeries.price_formatter()(2_500_000),
        volSnap2: snapFor(volSeries, 2)?.formatted_value ?? null,
      };

      // 4. Per-series custom formatter beats chart-level localization.price_formatter.
      main.apply_options({
        price_format: {
          type: "custom",
          min_move: 0.01,
          formatter: (p) => `C:${p.toFixed(3)}`,
        },
      });
      snapshots.seriesCustom = {
        mainFmt: main.price_formatter()(101.25789123),
        mainSnap0: snapFor(main, 0)?.formatted_close ?? null,
        mainLast: main.last_value_data(true),
      };

      // 5. Clearing chart-level localization.price_formatter via undefined restores built-in.
      main.apply_options({ price_format: { type: "price", precision: 2, min_move: 0.01 } });
      chart.apply_options({ localization: { price_formatter: undefined } });
      snapshots.clearedLocalization = {
        mainFmt: main.price_formatter()(101.25789123),
        mainSnap0: snapFor(main, 0)?.formatted_close ?? null,
      };

      // 6. Cycle coarse / volume / percent / custom / scale modes and prove raw feed & drawing anchors survive.
      main.apply_options({ price_format: { type: "price", precision: 0, min_move: 1 } });
      main.apply_options({ price_format: { type: "volume" } });
      main.apply_options({ price_format: { type: "percent", precision: 0 } });
      main.apply_options({
        price_format: { type: "custom", formatter: () => "MASKED" },
      });
      chart.price_scale("right").apply_options({ mode: 2 }); // Percentage
      chart.price_scale("right").apply_options({ mode: 1 }); // Logarithmic
      chart.price_scale("right").apply_options({ mode: 0 }); // Normal

      const dataAfter = main.data();
      const byIndex0 = main.data_by_index(0);
      const snapAfter0 = snapFor(main, 0);
      const lastAfter = main.last_value_data(true);
      const drawingPoints = drawing.points();
      const leftDrawingPoints = leftDrawing.points();
      const exportedState = chart.export_state();
      const exportedDrawing = exportedState.drawings.find((d) => d.id === drawing.id);

      // Restore 8-decimal display to prove formatted output reflects surviving raw feed precision.
      main.apply_options({ price_format: { type: "price", precision: 8, min_move: 0.00000001 } });
      const restoredSnap0 = snapFor(main, 0)?.formatted_close ?? null;

      // Dispatch a real mousemove over bar 0 to verify subscribe_crosshair_move exposes
      // both exact raw feed numbers in series_data and formatted strings in value_snapshot.
      const bar0X = chart.time_scale().time_to_coordinate(1_700_000_000);
      const bar0Y = main.price_to_coordinate(101.25789123);
      if (bar0X !== null && bar0Y !== null) {
        const overlay = chart.chart_element().querySelector("canvas:last-of-type") ?? chart.chart_element();
        const rect = overlay.getBoundingClientRect();
        overlay.dispatchEvent(new PointerEvent("pointermove", {
          clientX: rect.left + bar0X,
          clientY: rect.top + bar0Y,
          bubbles: true,
        }));
      }

      chart.unsubscribe_crosshair_move(onCrosshair);

      return {
        snapshots,
        rawBars,
        dataAfter,
        byIndex0,
        snapAfter0: snapAfter0
          ? { open: snapAfter0.open, high: snapAfter0.high, low: snapAfter0.low, close: snapAfter0.close, formatted_close: snapAfter0.formatted_close }
          : null,
        lastAfter,
        drawingPoints,
        leftDrawingPoints,
        exportedDrawingPrice: exportedDrawing?.anchors?.[0]?.price ?? null,
        restoredSnap0,
        crosshairRawClose,
        crosshairFormattedClose,
      };
    });

    expect(result.snapshots.defaultFmt.mainFmt).toBe("101.26");
    expect(result.snapshots.defaultFmt.mainSnap0).toBe("101.26");
    expect(result.snapshots.defaultFmt.mainLast?.formatted).toBe("103.12");
    expect(result.snapshots.defaultFmt.mainLast?.value).toBe(103.12345678);
    expect(result.snapshots.defaultFmt.leftFmt).toBe("1.2346");
    expect(result.snapshots.defaultFmt.volFmt).toBe("2.5M");

    expect(result.snapshots.quarterTick.fmt).toBe("101.25");
    expect(result.snapshots.quarterTick.snap0).toBe("101.25");
    expect(result.snapshots.nickelTick.fmt).toBe("101.25");
    expect(result.snapshots.nickelTick.negFmt).toBe("\u221212.35");
    expect(result.snapshots.highPrecision.fmt).toBe("0.00000001");
    expect(result.snapshots.highPrecision.snap0).toBe("101.25789123");

    // Precedence: localization.price_formatter applies to default main series without clobbering 4-dec or volume.
    expect(result.snapshots.chartLocalization.mainFmt).toBe("$101.3");
    expect(result.snapshots.chartLocalization.mainSnap0).toBe("$101.3");
    expect(result.snapshots.chartLocalization.leftFmt).toBe("1.2346");
    expect(result.snapshots.chartLocalization.leftSnap1).toBe("1.2346");
    expect(result.snapshots.chartLocalization.volFmt).toBe("2.5M");
    expect(result.snapshots.chartLocalization.volSnap2).toBe("2.5M");

    // Precedence: per-series custom formatter beats chart-level localization.price_formatter.
    expect(result.snapshots.seriesCustom.mainFmt).toBe("C:101.258");
    expect(result.snapshots.seriesCustom.mainSnap0).toBe("C:101.258");
    expect(result.snapshots.seriesCustom.mainLast?.formatted).toBe("C:103.123");
    expect(result.snapshots.seriesCustom.mainLast?.value).toBe(103.12345678);

    // Clearing chart-level localization.price_formatter restores default 2-decimal output.
    expect(result.snapshots.clearedLocalization.mainFmt).toBe("101.26");
    expect(result.snapshots.clearedLocalization.mainSnap0).toBe("101.26");

    // Raw feed values and drawing anchors survive all display format and scale mode changes bit-for-bit.
    expect(result.dataAfter).toEqual(result.rawBars);
    expect(result.byIndex0).toEqual(result.rawBars[0]);
    expect(result.snapAfter0).toEqual({
      open: 100.12345678,
      high: 105.98765432,
      low: 99.00000001,
      close: 101.25789123,
      formatted_close: "MASKED",
    });
    expect(result.lastAfter?.value).toBe(103.12345678);
    expect(result.lastAfter?.formatted).toBe("MASKED");
    expect(result.drawingPoints[0]?.price).toBe(101.25789123);
    expect(result.leftDrawingPoints[0]?.price).toBe(1.23456);
    expect(result.exportedDrawingPrice).toBe(101.25789123);
    expect(result.restoredSnap0).toBe("101.25789123");
    expect(result.crosshairRawClose).toBe(101.25789123);
    expect(result.crosshairFormattedClose).toBe("101.25789123");
  });
});
