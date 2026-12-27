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

  test("E04.2 shared rational tick quantization, half-tick rounding, high precision, and atomic rejection", async ({ page }) => {
    await page.goto("/?runtimeTest=presentedFrame&backend=canvas2d&forceFallbackAdapter=1");
    await wait_for_chart(page);

    const report = await page.evaluate(() => {
      const main = window.__main;
      main.set_data([
        { time: 1_700_000_000, open: 100, high: 102, low: 99, close: 100.025 },
        { time: 1_700_000_060, open: 100.025, high: 101, low: -2, close: -1.005 },
      ]);

      main.apply_options({ price_format: { type: "price", precision: 2, min_move: 0.01, rounding: "half_away_from_zero" } });
      const cent = {
        posAway: main.quantize_price(1.005),
        negAway: main.quantize_price(-1.005),
        negZeroFmt: main.price_formatter()(-0.001),
        negZeroVal: Object.is(main.quantize_price(-0.001), -0),
        posHalfUp: main.quantize_price(1.005, "half_up"),
        negHalfUp: main.quantize_price(-1.005, "half_up"),
        posHalfDown: main.quantize_price(1.005, "half_down"),
        negHalfDown: main.quantize_price(-1.005, "half_down"),
        even1005: main.quantize_price(1.005, "half_to_even"),
        even1015: main.quantize_price(1.015, "half_to_even"),
        floor029: main.quantize_price(0.29, "floor"),
        ceil007: main.quantize_price(0.07, "ceil"),
        truncNeg: main.quantize_price(-1.005, "trunc"),
        nanVal: main.quantize_price(Number.NaN),
      };

      main.apply_options({ price_format: { type: "price", precision: 2, min_move: 0.05, rounding: "half_to_even" } });
      const nickel = {
        exact015: main.quantize_price(0.15),
        half100025: main.quantize_price(100.025),
        half100075: main.quantize_price(100.075),
        fmt100025: main.price_formatter()(100.025),
        fmt100075: main.price_formatter()(100.075),
        optionsRounding: main.options().price_format.rounding,
      };

      main.apply_options({ price_format: { type: "price", precision: 2, min_move: 0.25, rounding: "half_away_from_zero" } });
      const quarter = {
        posHalf: main.quantize_price(100.125),
        negHalf: main.quantize_price(-100.125),
        evenHalf: main.quantize_price(100.125, "half_to_even"),
      };

      main.apply_options({
        price_format: {
          type: "price",
          precision: 5,
          increment: { numerator: 1, denominator: 32 },
          rounding: "half_away_from_zero",
        },
      });
      const r32 = {
        halfTick: main.quantize_price(100 + 1 / 64),
        halfTickEven: main.quantize_price(100 + 1 / 64, "half_to_even"),
        formatted: main.price_formatter()(100 + 1 / 64),
        optionsIncrement: main.options().price_format.increment,
      };

      main.apply_options({
        price_format: {
          type: "price",
          precision: 6,
          increment: { numerator: 1, denominator: 64 },
          rounding: "half_down",
        },
      });
      const r64 = {
        posHalf: main.quantize_price(100 + 1 / 128),
        negHalf: main.quantize_price(-(100 + 1 / 128)),
        negFmt: main.price_formatter()(-(100 + 1 / 128)),
      };

      main.apply_options({ price_format: { type: "price", precision: 8, min_move: 0.00000001, rounding: "half_away_from_zero" } });
      const sat = {
        exact3: main.quantize_price(0.00000003),
        halfPos: main.quantize_price(0.000000015),
        halfNeg: main.quantize_price(-0.000000015),
        fmtLarge: main.price_formatter()(999_999.12345678),
      };

      main.apply_options({ price_format: { type: "price", precision: 12, min_move: 1e-12 } });
      const p12 = {
        fmtPos: main.price_formatter()(0.123456789012),
        fmtNeg: main.price_formatter()(-0.123456789012),
      };

      const before = main.options().price_format;
      const errors = [];
      for (const bad of [
        { type: "price", min_move: 0 },
        { type: "price", precision: 16 },
        { type: "price", increment: { numerator: 0, denominator: 32 } },
        { type: "price", rounding: "bogus" },
      ]) {
        try {
          main.apply_options({ price_format: bad });
        } catch (err) {
          errors.push({ code: err.code ?? null, name: err.name ?? null });
        }
      }
      let badRoundingCode = null;
      try {
        main.quantize_price(1.0, "bogus");
      } catch (err) {
        badRoundingCode = err.code ?? null;
      }
      const after = main.options().price_format;

      return { cent, nickel, quarter, r32, r64, sat, p12, errors, badRoundingCode, before, after };
    });

    expect(report.cent).toEqual({
      posAway: 1.01,
      negAway: -1.01,
      negZeroFmt: "0.00",
      negZeroVal: false,
      posHalfUp: 1.01,
      negHalfUp: -1.0,
      posHalfDown: 1.0,
      negHalfDown: -1.01,
      even1005: 1.0,
      even1015: 1.02,
      floor029: 0.29,
      ceil007: 0.07,
      truncNeg: -1.0,
      nanVal: null,
    });
    expect(report.nickel).toEqual({
      exact015: 0.15,
      half100025: 100.0,
      half100075: 100.1,
      fmt100025: "100.00",
      fmt100075: "100.10",
      optionsRounding: "half_to_even",
    });
    expect(report.quarter).toEqual({
      posHalf: 100.25,
      negHalf: -100.25,
      evenHalf: 100.0,
    });
    expect(report.r32).toEqual({
      halfTick: 100 + 1 / 32,
      halfTickEven: 100.0,
      formatted: "100.03125",
      optionsIncrement: { numerator: 1, denominator: 32 },
    });
    expect(report.r64).toEqual({
      posHalf: 100.0,
      negHalf: -(100 + 1 / 64),
      negFmt: "\u2212100.015625",
    });
    expect(report.sat).toEqual({
      exact3: 0.00000003,
      halfPos: 0.00000002,
      halfNeg: -0.00000002,
      fmtLarge: "999,999.12345678",
    });
    expect(report.p12).toEqual({
      fmtPos: "0.123456789012",
      fmtNeg: "\u22120.123456789012",
    });
    expect(report.errors).toEqual([
      { code: "invalid_options", name: "ChartError" },
      { code: "invalid_options", name: "ChartError" },
      { code: "invalid_options", name: "ChartError" },
      { code: "invalid_options", name: "ChartError" },
    ]);
    expect(report.badRoundingCode).toBe("invalid_options");
    expect(report.after).toEqual(report.before);
  });

  test("E04.3 fractional display (1/32 and 1/64 slash/quote), shared consumer labels, and bit-exact round-trip parsing", async ({ page }) => {
    await page.goto("/?runtimeTest=presentedFrame&backend=canvas2d&forceFallbackAdapter=1");
    await wait_for_chart(page);

    const report = await page.evaluate(() => {
      const main = window.__main;
      const raw = [
        { time: 1_700_000_000, open: 118 + 1 / 32, high: 119, low: 117.5, close: 118 + 1 / 32 },
        { time: 1_700_000_060, open: 118 + 1 / 32, high: 119, low: 118, close: 118 + 33 / 64 },
      ];
      main.set_data(raw);

      // 1/32 slash style
      main.apply_options({ price_format: { type: "fractional", denominator: 32, style: "slash" } });
      const slash32Opts = main.options().price_format;
      const slash32Pos = main.format_price_label(118 + 1 / 32);
      const slash32Neg = main.format_price_label(-(118 + 1 / 32));
      const slash32HalfEven = main.format_price_label(118 + 1 / 64, "half_to_even");
      const slash32Parsed = main.parse_price(slash32Pos.text);
      const slash32NegParsed = main.parse_price(slash32Neg.text);

      // 1/32 quote style
      main.apply_options({ price_format: { type: "fractional", denominator: 32, style: "quote" } });
      const quote32Pos = main.format_price_label(118 + 16 / 32);
      const quote32Parsed = main.parse_price(quote32Pos.text);

      // 1/64 quote + slash round-trips (including CME half-32nds)
      main.apply_options({ price_format: { type: "fractional", denominator: 64, style: "quote" } });
      const quote64Half = main.format_price_label(110 + 33 / 64);
      const quote64Neg = main.format_price_label(-(110 + 1 / 64));
      const quote64Parsed = main.parse_price(quote64Half.text);
      const quote64NegParsed = main.parse_price(quote64Neg.text);

      main.apply_options({ price_format: { type: "fractional", denominator: 64, style: "slash" } });
      const slash64 = main.format_price_label(110 + 33 / 64);
      const slash64Parsed = main.parse_price(slash64.text);

      // Atomic error rejection on invalid fractional options
      const before = main.options().price_format;
      const badCodes = [];
      for (const bad of [
        { type: "fractional", denominator: 1 },
        { type: "fractional", denominator: 2048 },
        { type: "fractional", style: "unknown" },
      ]) {
        try {
          main.apply_options({ price_format: bad });
        } catch (err) {
          badCodes.push(err.code ?? null);
        }
      }
      const after = main.options().price_format;
      const rawPreserved = main.data();

      return {
        slash32Opts,
        slash32Pos,
        slash32Neg,
        slash32HalfEven,
        slash32Parsed,
        slash32NegParsed,
        quote32Pos,
        quote32Parsed,
        quote64Half,
        quote64Neg,
        quote64Parsed,
        quote64NegParsed,
        slash64,
        slash64Parsed,
        badCodes,
        before,
        after,
        raw,
        rawPreserved,
      };
    });

    expect(report.slash32Opts.type).toBe("fractional");
    expect(report.slash32Opts.denominator).toBe(32);
    expect(report.slash32Opts.style).toBe("slash");
    expect(report.slash32Pos).toEqual({ price: 118 + 1 / 32, text: "118 1/32" });
    expect(report.slash32Neg).toEqual({ price: -(118 + 1 / 32), text: "\u2212118 1/32" });
    expect(report.slash32HalfEven).toEqual({ price: 118, text: "118" });
    expect(report.slash32Parsed).toBe(118 + 1 / 32);
    expect(report.slash32NegParsed).toBe(-(118 + 1 / 32));

    expect(report.quote32Pos).toEqual({ price: 118.5, text: "118'16" });
    expect(report.quote32Parsed).toBe(118.5);

    expect(report.quote64Half).toEqual({ price: 110 + 33 / 64, text: "110'165" });
    expect(report.quote64Neg).toEqual({ price: -(110 + 1 / 64), text: "\u2212110'005" });
    expect(report.quote64Parsed).toBe(110 + 33 / 64);
    expect(report.quote64NegParsed).toBe(-(110 + 1 / 64));

    expect(report.slash64).toEqual({ price: 110 + 33 / 64, text: "110 33/64" });
    expect(report.slash64Parsed).toBe(110 + 33 / 64);

    expect(report.badCodes).toEqual(["invalid_options", "invalid_options", "invalid_options"]);
    expect(report.after).toEqual(report.before);
    expect(report.rawPreserved).toEqual(report.raw);
  });

  test("E04.4 price-dependent tick tables, bidirectional stepping, boundary ties, and atomic validation", async ({ page }) => {
    await page.goto("/?runtimeTest=presentedFrame&backend=canvas2d&forceFallbackAdapter=1");
    await wait_for_chart(page);

    const report = await page.evaluate(() => {
      const main = window.__main;
      const raw = [
        { time: 1_700_000_000, open: 2.9, high: 2.98, low: 2.85, close: 2.95 },
        { time: 1_700_000_060, open: 2.95, high: 3.25, low: 2.9, close: 3.15 },
      ];
      main.set_data(raw);

      main.apply_options({
        price_format: {
          type: "price",
          precision: 2,
          tick_table: [
            { min_price: 0, min_move: 0.05, precision: 2 },
            { min_price: 3, min_move: 0.1, precision: 2 },
          ],
        },
      });
      const tableOpts = main.options().price_format.tick_table;

      const up = [2.9];
      for (let i = 0; i < 4; i += 1) up.push(main.step_price(up[up.length - 1], 1));
      const down = [3.2];
      for (let i = 0; i < 4; i += 1) down.push(main.step_price(down[down.length - 1], -1));
      const jumpUp = main.step_price(2.9, 4);
      const jumpDown = main.step_price(3.2, -4);

      const ties = {
        belowAway: main.quantize_price(2.975, "half_away_from_zero"),
        belowDown: main.quantize_price(2.975, "half_down"),
        belowEven: main.quantize_price(2.975, "half_to_even"),
        aboveAway: main.quantize_price(3.05, "half_away_from_zero"),
        aboveDown: main.quantize_price(3.05, "half_down"),
        aboveEven: main.quantize_price(3.05, "half_to_even"),
      };

      // SEC Rule 612 precision switch at $1.00.
      main.apply_options({
        price_format: {
          type: "price",
          precision: 2,
          tick_table: [
            { min_price: 0, min_move: 0.0001, precision: 4 },
            { min_price: 1, min_move: 0.01, precision: 2 },
          ],
        },
      });
      const rule612 = {
        sub: main.format_price_label(0.9999),
        cross: main.format_price_label(0.99996),
        above: main.format_price_label(1.005),
        stepUp: main.step_price(0.9999, 2),
        stepDown: main.step_price(1.01, -2),
      };

      const before = main.options().price_format;
      const badCodes = [];
      for (const bad of [
        { type: "price", tick_table: [] },
        { type: "price", tick_table: [{ min_price: 3, min_move: 0.1 }, { min_price: 1, min_move: 0.05 }] },
        { type: "price", tick_table: [{ min_price: 0, min_move: 0 }] },
      ]) {
        try {
          main.apply_options({ price_format: bad });
        } catch (err) {
          badCodes.push(err.code ?? null);
        }
      }
      try {
        main.step_price(1.0, 1.5);
      } catch (err) {
        badCodes.push(err.code ?? null);
      }
      const after = main.options().price_format;

      main.apply_options({ price_format: { type: "price", precision: 2, min_move: 0.05, tick_table: null } });
      const clearedTable = main.options().price_format.tick_table ?? null;
      const clearedStep = main.step_price(3.0, 1);

      return {
        tableOpts,
        up,
        down,
        jumpUp,
        jumpDown,
        ties,
        rule612,
        badCodes,
        before,
        after,
        clearedTable,
        clearedStep,
        raw,
        rawAfter: main.data(),
      };
    });

    expect(report.tableOpts?.length).toBe(2);
    expect(report.up).toEqual([2.9, 2.95, 3.0, 3.1, 3.2]);
    expect(report.down).toEqual([3.2, 3.1, 3.0, 2.95, 2.9]);
    expect(report.jumpUp).toBe(3.2);
    expect(report.jumpDown).toBe(2.9);
    expect(report.ties).toEqual({
      belowAway: 3.0,
      belowDown: 2.95,
      belowEven: 3.0,
      aboveAway: 3.1,
      aboveDown: 3.0,
      aboveEven: 3.0,
    });
    expect(report.rule612).toEqual({
      sub: { price: 0.9999, text: "0.9999" },
      cross: { price: 1.0, text: "1.00" },
      above: { price: 1.01, text: "1.01" },
      stepUp: 1.01,
      stepDown: 0.9999,
    });
    expect(report.badCodes).toEqual(["invalid_options", "invalid_options", "invalid_options", "invalid_options"]);
    expect(report.after).toEqual(report.before);
    expect(report.clearedTable).toBeNull();
    expect(report.clearedStep).toBe(3.05);
    expect(report.rawAfter).toEqual(report.raw);
  });

  test("E04.5 snapping, repeated dragging, and label-vs-export drift parity", async ({ page }) => {
    await page.goto("/?runtimeTest=presentedFrame&backend=canvas2d&forceFallbackAdapter=1");
    await wait_for_chart(page);

    // 1. Setup US Options tick table ($0.05 below $3.00, $0.10 at/above $3.00) and horizontal line at 2.90.
    const setup = await page.evaluate(() => {
      const chart = window.__chart;
      const main = window.__main;
      const raw = [
        { time: 1_700_000_000, open: 2.75, high: 3.55, low: 2.65, close: 2.91234567 },
        { time: 1_700_000_060, open: 2.91234567, high: 3.6, low: 2.7, close: 3.18765432 },
        { time: 1_700_000_120, open: 3.18765432, high: 3.6, low: 2.7, close: 3.0 },
      ];
      main.set_data(raw);
      main.apply_options({
        price_format: {
          type: "price",
          precision: 2,
          tick_table: [
            { min_price: 0, min_move: 0.05, precision: 2 },
            { min_price: 3, min_move: 0.1, precision: 2 },
          ],
        },
      });
      chart.time_scale().fit_content();
      window.__e045_raw = raw;
      window.__e045_hline = chart.add_drawing("horizontal_line", [{ logical: 1, price: 2.9 }]);
      const rect = document.querySelector("#chart_container canvas:last-of-type").getBoundingClientRect();
      return {
        x: rect.left + 160,
        yStart: rect.top + main.price_to_coordinate(2.9),
        yPeak: rect.top + main.price_to_coordinate(3.2),
      };
    });

    // Click to select the horizontal line, then drive real ArrowUp/ArrowDown nudges across $3.00 (5 cycles).
    await page.mouse.click(setup.x, setup.yStart);
    const nudgePeaks = [];
    const nudgeReturns = [];
    for (let cycle = 0; cycle < 5; cycle += 1) {
      for (let s = 0; s < 4; s += 1) await page.keyboard.press("ArrowUp");
      nudgePeaks.push(await page.evaluate(() => window.__e045_hline.points()[0].price));
      for (let s = 0; s < 4; s += 1) await page.keyboard.press("ArrowDown");
      nudgeReturns.push(await page.evaluate(() => window.__e045_hline.points()[0].price));
    }

    // Drive real pointer drags from 2.90 up to 3.20 and back to 2.90 repeated 5x.
    const dragPeaks = [];
    const dragReturns = [];
    for (let cycle = 0; cycle < 5; cycle += 1) {
      await page.mouse.move(setup.x, setup.yStart);
      await page.mouse.down();
      await page.mouse.move(setup.x, setup.yPeak, { steps: 4 });
      await page.mouse.up();
      dragPeaks.push(await page.evaluate(() => window.__e045_hline.points()[0].price));

      await page.mouse.move(setup.x, setup.yPeak);
      await page.mouse.down();
      await page.mouse.move(setup.x, setup.yStart, { steps: 4 });
      await page.mouse.up();
      dragReturns.push(await page.evaluate(() => window.__e045_hline.points()[0].price));
    }

    // 2. Trading order real pointer drag across the $3.00 tick-table boundary.
    const tradeSetup = await page.evaluate(() => {
      const chart = window.__chart;
      const main = window.__main;
      window.__e045_intents = [];
      chart.trading().subscribe_intents((intent) => window.__e045_intents.push(intent));
      chart.trading().apply_snapshot({
        instrument: {},
        positions: [],
        orders: [
          {
            id: "e045-ord",
            side: "buy",
            kind: "limit",
            role: "take_profit",
            status: "working",
            price: 2.9,
            quantity: 5,
            revision: 1,
          },
        ],
        executions: [],
        round_trips: [],
      });
      const rect = document.querySelector("#chart_container canvas:last-of-type").getBoundingClientRect();
      const yFromCss = main.price_to_coordinate(2.9);
      const width = Math.round(chart.time_scale().width());
      let dragXCss = null;
      for (let x = width - 4; x > 20; x -= 2) {
        const hit = chart.trading().hit_at(x, yFromCss);
        if (hit?.id === "e045-ord" && hit.kind === "order_line") {
          dragXCss = x;
          break;
        }
      }
      return {
        x: dragXCss == null ? null : rect.left + dragXCss,
        yFrom: rect.top + yFromCss,
        yAbove: rect.top + main.price_to_coordinate(3.11),
      };
    });
    expect(tradeSetup.x).not.toBeNull();
    await page.mouse.move(tradeSetup.x, tradeSetup.yFrom);
    await page.mouse.down();
    await page.mouse.move(tradeSetup.x, tradeSetup.yAbove, { steps: 5 });
    await page.mouse.up();

    const report = await page.evaluate(() => {
      const chart = window.__chart;
      const main = window.__main;
      const exportedState = chart.export_state();
      const exportedPrice = exportedState.drawings.find((d) => d.id === window.__e045_hline.id)?.anchors?.[0]?.price ?? null;
      const sharedLabel = main.format_price_label(exportedPrice);
      const parsedBack = sharedLabel ? main.parse_price(sharedLabel.text) : null;

      const intent = window.__e045_intents[0] ?? null;
      const orderPrice = chart.trading().state().orders.find((o) => o.id === "e045-ord")?.price ?? null;
      const orderLabel = orderPrice != null ? main.format_price_label(orderPrice) : null;
      const orderParsed = orderLabel ? main.parse_price(orderLabel.text) : null;

      // Fractional 1/64 quote 64-tick up/down stepping without drift.
      main.apply_options({ price_format: { type: "fractional", denominator: 64, style: "quote" } });
      let frac = 110 + 33 / 64;
      for (let i = 0; i < 64; i += 1) frac = main.step_price(frac, 1);
      for (let i = 0; i < 64; i += 1) frac = main.step_price(frac, -1);
      const fracLabel = main.format_price_label(frac);
      const fracParsed = fracLabel ? main.parse_price(fracLabel.text) : null;

      return {
        exportedPrice,
        sharedLabel,
        parsedBack,
        intentPrice: intent?.price ?? null,
        orderPrice,
        orderLabel,
        orderParsed,
        frac,
        fracLabel,
        fracParsed,
        raw: window.__e045_raw,
        rawAfter: main.data(),
      };
    });

    expect(nudgePeaks.every((p) => p === 3.2)).toBe(true);
    expect(nudgeReturns.every((p) => p === 2.9)).toBe(true);
    expect(dragPeaks.every((p) => p === 3.2)).toBe(true);
    expect(dragReturns.every((p) => p === 2.9)).toBe(true);
    expect(report.exportedPrice).toBe(2.9);
    expect(report.sharedLabel).toEqual({ price: 2.9, text: "2.90" });
    expect(report.parsedBack).toBe(2.9);

    expect(report.intentPrice).toBe(3.1);
    expect(report.orderPrice).toBe(3.1);
    expect(report.orderLabel).toEqual({ price: 3.1, text: "3.10" });
    expect(report.orderParsed).toBe(3.1);

    expect(report.frac).toBe(110 + 33 / 64);
    expect(report.fracLabel).toEqual({ price: 110 + 33 / 64, text: "110'165" });
    expect(report.fracParsed).toBe(110 + 33 / 64);
    expect(report.rawAfter).toEqual(report.raw);
  });
});
