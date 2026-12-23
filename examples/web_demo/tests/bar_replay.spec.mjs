import { expect } from "@playwright/test";
import { test, wait_for_chart } from "./page_ready.mjs";
import { PNG } from "pngjs";

// Bar replay through the real DOM host: the engine's trim cursor (no platform cursor, a thick
// primary line, the dimmed future), a click that trims, playback on the controller wake, and the
// Shift+arrow replay keys.

const PRIMARY = [37, 99, 235]; // semantic primary #2563eb
const START = 1_700_000_000;
const BARS = 60;

test.beforeEach(async ({ page }) => {
  page.on("pageerror", (error) => console.log(`[browser:pageerror] ${error.message}`));
});

async function load(page) {
  await page.goto("/?runtimeTest=presentedFrame&backend=canvas2d&forceFallbackAdapter=1");
  await wait_for_chart(page);
  await page.evaluate(({ start, bars }) => {
    const candles = Array.from({ length: bars }, (_, i) => ({
      time: start + i * 60, open: 100 + i, high: 103 + i, low: 98 + i, close: 101 + i,
    }));
    window.__main.set_data(candles);
    window.__chart.time_scale().fit_content();
    window.__replay_events = [];
    window.__chart.subscribe_replay_change((state) => window.__replay_events.push(state));
  }, { start: START, bars: BARS });
  await next_frame(page);
}

test("E05.1 ordinary reads follow the clock and raw history survives gaps and seeks", async ({ page }) => {
  await load(page);
  const result = await page.evaluate(() => {
    const chart = window.__chart;
    const series = window.__main;
    // Friday 15:59 ET, Monday 09:30 ET and 09:32 ET. No 09:31 row.
    const monday = Date.parse("2025-01-06T14:30:00Z") / 1000;
    const rows = [Date.parse("2025-01-03T20:59:00Z") / 1000, monday, monday + 120].map(
      (time, i) => ({ time, open: 10, low: 9, high: i === 2 ? 1e9 : 12, close: 11 }),
    );
    series.set_data(rows);
    const snapshots = [];
    for (const clock of [monday * 1e6 - 1, monday * 1e6, (monday + 90) * 1e6,
      monday * 1e6 - 1, monday * 1e6, null]) {
      chart.set_replay_clock_micros(clock);
      snapshots.push({
        visible: series.data(),
        raw: series.raw_history(),
        third: series.data_by_index(2),
        clock: chart.replay_clock_micros(),
      });
    }
    const line = chart.add_series("line");
    line.set_data([{ time: monday, value: 12 }, { time: monday + 60 }, { time: monday + 120, value: 13 }]);
    const sma = chart.add_sma(series, 2);
    chart.set_replay_clock_micros(monday * 1e6);
    let code;
    try { sma.raw_history(); } catch (error) { code = error.code; }
    return { rows, snapshots, code, visible: line.data(), raw: line.raw_history(), monday };
  });
  expect(result.code).toBe("unsupported_operation");
  expect(result.visible).toEqual([{ time: result.monday, value: 12 }]);
  expect(result.raw).toEqual([...result.visible, { time: result.monday + 60 }, { time: result.monday + 120, value: 13 }]);
  for (const [index, count] of [1, 2, 2, 1, 2, 3].entries()) {
    const snapshot = result.snapshots[index];
    expect(snapshot.visible).toEqual(result.rows.slice(0, count));
    expect(snapshot.raw).toEqual(result.rows);
    expect(snapshot.third).toEqual(count === 3 ? result.rows[2] : null);
    expect(snapshot.clock === null).toBe(count === 3);
  }
});

test("E05.2 future corrections and appends leave replay readouts and autoscale unchanged", async ({ page }) => {
  await load(page);
  const checks = await page.evaluate(async (start) => {
    const { create_chart } = await import("/dist/charts_financial.js");
    const rows = Array.from({ length: 6 }, (_, i) => ({
      time: start + 60 * i, open: 100 + i, high: 102 + i, low: 98 + i, close: 101 + i,
    }));
    rows[5].high = rows[5].close = 1e9;

    async function fixture(data) {
      const host = document.createElement("div");
      host.style.cssText = "width:800px;height:400px";
      document.body.append(host);
      const chart = await create_chart(host, { backend: "canvas2d", autoSize: false });
      const series = chart.add_series("candlestick");
      series.set_data(data);
      chart.time_scale().fit_content();
      return {
        chart, series,
        async read(count) {
          await new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)));
          const snapshot = (index) => {
            const { series: handle, ...values } = chart.value_snapshot(index).find((s) => s.series === series);
            return values;
          };
          return {
            latest: snapshot(), exact: snapshot(count - 1), beyond: snapshot(count),
            global: series.last_value_data(true), visible: series.last_value_data(false),
            low: series.price_to_coordinate(98), high: series.price_to_coordinate(105),
          };
        },
        dispose() {
          chart.remove();
          host.remove();
        },
      };
    }

    const live = await fixture(rows);
    const results = [];
    async function compare(count) {
      const fresh = await fixture(rows.slice(0, count));
      try {
        results.push({ actual: await live.read(count), expected: await fresh.read(count) });
      } finally {
        fresh.dispose();
      }
    }
    try {
      for (const count of [3, 5, 3, 5]) {
        live.chart.set_replay_clock_micros(rows[count].time * 1e6 - 1);
        await compare(count);
      }
      rows[5] = { ...rows[5], high: 2e9, close: 2e9 };
      live.series.update(rows[5]);
      await compare(5);
      rows.push({ ...rows[5], time: start + 360, high: 3e9, close: 3e9 });
      live.series.update(rows[6]);
      await compare(5);
      live.chart.set_replay_clock_micros(rows[5].time * 1e6);
      await compare(6);
      live.chart.set_replay_clock_micros(null);
      // The append extended the live timeline. Match the fresh chart's full viewport on exit.
      live.chart.time_scale().fit_content();
      await compare(7);
      return results;
    } finally {
      live.dispose();
    }
  }, START);
  for (const { actual, expected } of checks) {
    expect(actual).toEqual(expected);
    expect(actual.beyond.close).toBeNull();
    expect(actual.visible.value).toBe(actual.latest.close);
  }
  expect(checks[0].actual.low - checks[0].actual.high).toBeGreaterThan(100);
  expect(checks.map(({ actual }) => actual.global.value)).toEqual([103, 105, 103, 105, 105, 105, 2e9, 3e9]);
});

test("E05.3 studies and higher-timeframe bars match fresh prefixes after seeks and corrections", async ({ page }) => {
  await load(page);
  const results = await page.evaluate(async () => {
    const { create_chart } = await import("/dist/charts_financial.js");
    const start = Date.parse("2026-01-15T00:00:00Z") / 1000;
    const rows = Array.from({ length: 12 }, (_, i) => ({
      time: start + 60 * i, open: 100 + i, high: 102 + i, low: 98 + i, close: 101 + i,
    }));
    rows[11].high = rows[11].close = 1e9;
    const calendar = {
      period: "intraday", intervalSeconds: 180,
      boundaries: [{ startTime: start, endTime: start + 720, sessionId: 1, tradingDate: "2026-01-15" }],
    };

    async function fixture(data) {
      const host = document.createElement("div");
      document.body.append(host);
      const chart = await create_chart(host, { backend: "canvas2d", width: 800, height: 400 });
      const source = chart.add_series("candlestick");
      source.set_data(data);
      const ema = chart.add_ema(source, 3);
      const target = chart.add_series("candlestick");
      chart.configure_resampled_series(source, target, calendar);
      const [confirmed] = chart.add_mtf_indicator(source, {
        mode: "calendar", ...calendar, partialBarPolicy: "confirmed_only",
      }, "sma", 1);
      const [developing] = chart.add_mtf_indicator(source, {
        mode: "utc_interval", intervalSeconds: 180, partialBarPolicy: "include",
      }, "sma", 1);
      return {
        chart, source,
        read: () => ({
          ema: ema.data(), target: target.data(), buckets: chart.resampled_bars(target),
          confirmed: confirmed.data(), confirmedBars: chart.mtf_indicator_bars(confirmed),
          developing: developing.data(), developingBars: chart.mtf_indicator_bars(developing),
        }),
        dispose() {
          chart.remove();
          host.remove();
        },
      };
    }

    const replay = await fixture(rows);
    const checks = [];
    async function compare(count) {
      const fresh = await fixture(rows.slice(0, count));
      try {
        checks.push({ actual: replay.read(), expected: fresh.read() });
      } finally {
        fresh.dispose();
      }
    }
    try {
      for (const count of [5, 10, 5, 10]) {
        replay.chart.set_replay_clock_micros(rows[count].time * 1e6 - 1);
        await compare(count);
      }
      for (const index of [11, 8]) {
        const price = index === 11 ? 2e9 : 900;
        rows[index] = { ...rows[index], high: price, close: price };
        replay.source.merge_history([rows[index]]);
        await compare(10);
      }
      replay.chart.set_replay_clock_micros(null);
      await compare(rows.length);
      return checks;
    } finally {
      replay.dispose();
    }
  });
  for (const { actual, expected } of results) {
    expect(actual).toEqual(expected);
    for (const output of Object.values(actual)) expect(output.length).toBeGreaterThan(0);
  }
  expect(results[4].actual).toEqual(results[3].actual);
  expect(results[5].actual.ema).not.toEqual(results[4].actual.ema);
  expect(results[5].actual.target[2].close).toBe(900);
  expect(results[6].actual.target.at(-1).close).toBe(2e9);
});

test("E05.4 profiles and drawing anchors use only the replay prefix", async ({ page }) => {
  await load(page);
  const checks = await page.evaluate(async (start) => {
    const { create_chart } = await import("/dist/charts_financial.js");
    const rows = [100, 102, 101, 104, 103, 10_000].map((price, i) => ({
      time: start + i * 60, open: price, high: price + 1, low: price - 1, close: price,
    }));
    const boundaries = [{ startTime: start, endTime: start + 360, sessionId: 1 }];

    async function fixture(count) {
      const host = document.createElement("div");
      document.body.append(host);
      const chart = await create_chart(host, { backend: "canvas2d", width: 800, height: 400 });
      const price = chart.add_series("candlestick");
      const volume = chart.add_series("histogram", { visible: false });
      const data = rows.slice(0, count);
      price.set_data(data);
      volume.set_data(data.map(({ time }, i) => ({ time, value: i === 5 ? 1e6 : i + 1 })));
      const source = { kind: "candles", price_series: price.id, volume_series: volume.id };
      function drawing(kind, ...indices) {
        const handle = chart.add_drawing(kind, indices.map(logical => ({ logical, price: 100 })));
        chart.configure_profile_drawing(handle, {
          source, tickSize: 1, rowCount: 8, valueAreaPercent: 70, bandMultiplier: 1, widthPercent: 30,
        });
        return () => chart.profile_drawing_snapshot(handle);
      }
      const fixed = drawing("fixed_range_volume_profile", 0, 2);
      const anchored = drawing("anchored_volume_profile", 1);
      const vwap = drawing("anchored_vwap", 1);
      const future = count === rows.length ? drawing("anchored_vwap", 5) : () => null;
      return {
        chart,
        read: () => ({
          fixed: fixed(), anchored: anchored(), vwap: vwap(), future: future(),
          profiles: chart.periodic_volume_profiles(source, boundaries, 1, 8, 70),
          tpo: chart.tpo_profiles({
            priceSeries: price.id, boundaries, periodSeconds: 60, tickSize: 1,
            valueAreaPercent: 70, initialBalancePeriods: 2,
          }),
        }),
        dispose() {
          chart.remove();
          host.remove();
        },
      };
    }

    const replay = await fixture(rows.length);
    const results = [];
    try {
      for (const count of [3, 5, 3, 5, 6]) {
        replay.chart.set_replay_clock_micros(count === rows.length ? null : rows[count].time * 1e6 - 1);
        const fresh = await fixture(count);
        try {
          results.push({ count, actual: replay.read(), expected: fresh.read() });
        } finally {
          fresh.dispose();
        }
      }
      return results;
    } finally {
      replay.dispose();
    }
  }, START);
  for (const { actual, expected, count } of checks) {
    expect(actual).toEqual(expected);
    expect(actual.fixed.data.totalVolume).toBe(6);
    expect(actual.anchored.data.totalVolume).toBe(actual.profiles[0].totalVolume - 1);
    expect(actual.vwap.data).toHaveLength(count - 1);
    expect(actual.tpo[0].initialBalanceHigh).toBe(103);
  }
  expect(checks.at(-1).actual.future.data[0].vwap).toBe(10_000);
});

for (const options of [
  { kind: "renko_fixed", box_size: 2, wicks: true },
  { kind: "renko_atr", period: 2 },
  { kind: "line_break", lines: 2 },
  { kind: "kagi", reversal_size: 2 },
  { kind: "point_and_figure", box_size: 2, reversal_boxes: 2 },
]) {
  test(`E05.5 ${options.kind} matches fresh source prefixes through repeated steps`, async ({ page }) => {
    await load(page);
    const results = await page.evaluate(async ({ options, start }) => {
      const { create_chart } = await import("/dist/charts_financial.js");
      // Several bricks can share a source time. Bound the final spike to 500 fixed boxes.
      // Give Wilder ATR a trending warmup so each selected row produces a completed brick.
      const prices = options.kind === "renko_atr"
        ? [100, 101, 110, 125, 145, 170, 200, 235, 1085]
        : [100, 108, 96, 110, 90, 112, 85, 120, 1085];
      const rows = prices.map((price, i) => ({
        time: start + 60 * i, open: price, high: price + 1, low: price - 1, close: price,
      }));
      async function fixture(data) {
        const host = document.createElement("div");
        document.body.append(host);
        const chart = await create_chart(host, { backend: "canvas2d", width: 800, height: 400 });
        const series = chart.add_series("candlestick");
        chart.configure_synthetic_bar_series(series, options);
        chart.set_synthetic_bar_source(series, data);
        return {
          chart,
          read() {
            const data = series.data();
            return {
              data, bars: data.map((_, i) => chart.synthetic_bar_at(series, i)),
              beyond: chart.synthetic_bar_at(series, data.length),
            };
          },
          dispose() {
            chart.remove();
            host.remove();
          },
        };
      }

      const replay = await fixture(rows);
      const checks = [];
      try {
        const chart = replay.chart;
        for (const action of [
          () => chart.replay_select_time(rows[4].time * 1e6),
          () => chart.replay_select_time(rows[6].time * 1e6),
          () => chart.replay_step_back(),
          () => chart.replay_step_forward(),
          () => chart.replay_step_back(),
          () => chart.replay_step_forward(),
          () => chart.replay_jump_to_realtime(),
        ]) {
          action();
          const clock = chart.replay_clock_micros();
          const prefix = rows.filter(row => clock === null || row.time * 1e6 <= clock);
          const fresh = await fixture(prefix);
          try {
            checks.push({ count: prefix.length, actual: replay.read(), expected: fresh.read() });
          } finally {
            fresh.dispose();
          }
        }
        return checks;
      } finally {
        replay.dispose();
      }
    }, { options, start: START });
    for (const { actual, expected } of results) {
      expect(actual).toEqual(expected);
      expect(actual.bars.length).toBeGreaterThan(0);
      expect(actual.beyond).toBeNull();
    }
    expect(results.map(check => check.count)).toEqual([5, 7, 6, 7, 6, 7, 9]);
    expect(results.at(-1).actual.bars.at(-1).close).toBeGreaterThan(500);
  });
}

for (const [theme, width] of [["light", 720], ["dark", 320]]) {
  test(`E05.6 shared clock on 24/7 and equity calendars, ${theme} ${width}px`, async ({ page }, info) => {
    await load(page);
    const checks = await page.evaluate(async ({ theme, width }) => {
      const { create_chart } = await import("/dist/charts_financial.js");
      const reference = await import("/node_modules/lightweight-charts/dist/lightweight-charts.standalone.production.mjs");
      const friday = Date.parse("2026-01-16T14:30:00Z") / 1000;
      const day = 86400;
      const clocks = [1, 2, 1, 2, null].map(d => d === null ? null : (friday + d * day) * 1e6);
      const results = [];
      for (const market of ["continuous", "equity"]) {
        // US equities reopen Tuesday after the Monday holiday.
        const days = market === "equity" ? [0, 4] : [0, 1, 2, 3, 4];
        const boundaries = days.map(d => ({
          startTime: friday + d * day, endTime: friday + d * day + (market === "equity" ? 23400 : day),
          sessionId: d + 1,
        }));
        const rows = days.flatMap(d => [0, 60].map(offset => ({
          time: friday + d * day + offset, open: 100 + d, low: 98 + d,
          high: d === 4 ? 1e9 : 105 + d, close: d === 4 ? 1e9 : 101 + d,
        })));
        async function fixture(data) {
          const host = document.createElement("div");
          host.style.cssText = `width:${width}px;height:300px`;
          document.body.append(host);
          let point;
          const chart = await create_chart(host, {
            backend: "canvas2d", theme, width, height: 300, autoSize: false,
            accessibility: {
              data_scope: "all", time_formatter: String,
              describe_point(p) { point = p; return p.time; },
            },
          });
          const candles = chart.add_series("candlestick", { countdown_visible: false });
          candles.set_data(data);
          const target = chart.add_series("candlestick", { visible: false });
          chart.configure_resampled_series(candles, target, { period: "intraday", intervalSeconds: 300, boundaries });
          return {
            project(clock) {
              chart.set_replay_clock_micros(clock);
              return chart.resampled_bars(target);
            },
            fit() {
              chart.time_scale().fit_content();
            },
            image: () => chart.take_screenshot().toDataURL(),
            lastPoint() {
              chart.accessibility().focus();
              point = null;
              document.activeElement.dispatchEvent(new KeyboardEvent("keydown", { key: "End", bubbles: true }));
              document.activeElement.blur();
              return point;
            },
            dispose() {
              chart.remove();
              host.remove();
            },
          };
        }
        const painted = () => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
        const replay = await fixture(rows);
        // Paint the live spike first so the retained price axis starts wide.
        replay.fit();
        await painted();
        const container = document.createElement("div");
        document.body.append(container);
        const baseline = reference.createChart(container, { width, height: 300 });
        const ref = baseline.addSeries(reference.CandlestickSeries);
        try {
          for (const clock of clocks) {
            const data = rows.filter(row => clock === null || row.time * 1e6 <= clock);
            ref.setData(data);
            const fresh = await fixture(data);
            try {
              const bars = replay.project(clock);
              const expected = fresh.project(clock);
              // Negotiate axis widths before fitting the same logical range on both charts.
              await painted();
              replay.fit();
              fresh.fit();
              await painted();
              const image = replay.image();
              results.push({
                market, clock, bars, expected, image, fresh: fresh.image(),
                point: replay.lastPoint(), last: ref.data().at(-1).time, count: data.length,
              });
            } finally {
              fresh.dispose();
            }
          }
        } finally {
          baseline.remove();
          container.remove();
          replay.dispose();
        }
      }
      return results;
    }, { theme, width });
    for (const [i, check] of checks.entries()) {
      const body = Buffer.from(check.image.split(",")[1], "base64");
      await info.attach(`${theme}-${check.market}-${i}.png`, { body, contentType: "image/png" });
      const other = Buffer.from(check.fresh.split(",")[1], "base64");
      if (!body.equals(other)) await info.attach("fresh.png", { body: other, contentType: "image/png" });
      expect(body.equals(other), `${check.market} at ${check.clock}`).toBe(true);
      expect(check.bars).toEqual(check.expected);
      expect(check.point.point_count).toBe(check.count);
      expect(check.point.time).toBe(String(check.last));
    }
    expect(checks.map(check => check.bars.length)).toEqual([2, 3, 2, 3, 5, 1, 1, 1, 1, 2]);
  });
}

async function next_frame(page) {
  await page.evaluate(() => new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve))));
}

/** Page coordinates of bar `index`, halfway down the main pane. */
async function bar_point(page, index) {
  return page.evaluate((index) => {
    const bounds = document.getElementById("chart_container").getBoundingClientRect();
    const pane_height = bounds.height - window.__chart.wasm.time_scale_height();
    return {
      x: bounds.left + window.__chart.wasm.pane_left() + window.__chart.time_scale().logical_to_coordinate(index),
      y: bounds.top + pane_height / 2,
      pane_x: window.__chart.time_scale().logical_to_coordinate(index) + window.__chart.wasm.pane_left(),
      pane_height,
      chart_width: bounds.width,
    };
  }, index);
}

async function overlay_cursor(page) {
  return page.evaluate(() => {
    const canvases = document.querySelectorAll("#chart_container canvas");
    return canvases[canvases.length - 1].style.cursor;
  });
}

async function capture(page) {
  const data_url = await page.evaluate(() => window.__chart.take_screenshot().toDataURL("image/png"));
  return PNG.sync.read(Buffer.from(data_url.split(",")[1], "base64"));
}

/** Share of pane rows whose pixel at column `x` is the primary color. */
function primary_column_share(png, x, height) {
  let hits = 0;
  for (let y = 0; y < height; y++) {
    const o = (y * png.width + Math.round(x)) * 4;
    if (PRIMARY.every((channel, i) => Math.abs(png.data[o + i] - channel) <= 30)) hits += 1;
  }
  return hits / height;
}

const close_of = (index) => (START + (index + 1) * 60) * 1_000_000 - 1;

test("the trim cursor replaces the platform cursor and a click trims at the bar", async ({ page }) => {
  await load(page);
  const point = await bar_point(page, 20);
  await page.mouse.move(point.x, point.y);
  expect(await overlay_cursor(page)).toBe("crosshair");

  const armed = await page.evaluate(() => window.__chart.replay_select_start());
  expect(armed.phase).toBe("selecting");
  await page.mouse.move(point.x + 1, point.y);
  await page.mouse.move(point.x, point.y);
  expect(await overlay_cursor(page)).toBe("none");
  await next_frame(page);
  const trim = await capture(page);
  // The screenshot is in device pixels. The 2 CSS px primary line spans the pane, so half a CSS
  // pixel either side of its center still belongs to it.
  const scale = trim.width / point.chart_width;
  for (const dx of [-0.5, 0, 0.5]) {
    expect(primary_column_share(trim, (point.pane_x + dx) * scale, Math.floor(point.pane_height * scale)))
      .toBeGreaterThan(0.6);
  }

  await page.mouse.click(point.x, point.y);
  const state = await page.evaluate(() => window.__chart.replay_state());
  expect(state).toMatchObject({ phase: "paused", clock_micros: close_of(20), can_step_back: true, can_step_forward: true });
  expect(await overlay_cursor(page)).toBe("crosshair");
  const events = await page.evaluate(() => window.__replay_events.map((event) => event.phase));
  expect(events).toEqual(["selecting", "paused"]);
});

test("playback advances on the controller wake and the replay keys step and pause", async ({ page }) => {
  await load(page);
  await page.evaluate(({ time }) => {
    window.__chart.replay_select_time(time);
    window.__chart.set_replay_speed(10);
    window.__chart.replay_play();
  }, { time: (START + 10 * 60) * 1_000_000 });
  await page.waitForFunction((clock) => window.__chart.replay_state().clock_micros >= clock, close_of(13));

  const overlay = page.locator("#chart_container canvas:last-of-type");
  await overlay.focus();
  await page.keyboard.press("Shift+ArrowDown");
  const paused = await page.evaluate(() => window.__chart.replay_state());
  expect(paused.phase).toBe("paused");
  await page.waitForTimeout(300);
  expect((await page.evaluate(() => window.__chart.replay_state())).clock_micros).toBe(paused.clock_micros);

  await page.keyboard.press("Shift+ArrowRight");
  const stepped = await page.evaluate(() => window.__chart.replay_state().clock_micros);
  expect(stepped).toBe(paused.clock_micros + 60_000_000);
  await page.keyboard.press("Shift+ArrowLeft");
  expect(await page.evaluate(() => window.__chart.replay_state().clock_micros)).toBe(paused.clock_micros);

  const done = await page.evaluate(() => window.__chart.replay_jump_to_realtime());
  expect(done).toMatchObject({ phase: "off", clock_micros: null });
  await expect(page.evaluate(() => window.__chart.replay_step_forward())).rejects.toThrow(/start bar/);
});

test("the demo replay toolbar drives the active chart through the public API", async ({ page }) => {
  await page.goto("/");
  await wait_for_chart(page, { grid: true });
  const bar = page.locator("#replay_bar");
  await expect(bar).toBeHidden();

  await page.locator("#replay_toggle").click();
  await expect(bar).toHaveAttribute("data-phase", "selecting");
  await expect(page.locator("#replay_hint")).toBeVisible();
  await expect(page.locator("#replay_play")).toBeHidden();

  const point = await page.evaluate(() => {
    const bounds = document.getElementById("chart_container").getBoundingClientRect();
    return { x: bounds.left + bounds.width * 0.4, y: bounds.top + bounds.height * 0.4 };
  });
  await page.mouse.move(point.x, point.y);
  await page.mouse.click(point.x, point.y);
  await expect(bar).toHaveAttribute("data-phase", "paused");
  await expect(page.locator("#replay_toggle")).toHaveAttribute("aria-pressed", "true");
  const start = await page.evaluate(() => window.__chart.replay_state().clock_micros);
  expect(start).not.toBeNull();
  await expect(page.locator("#replay_clock")).toContainText("UTC");

  await page.locator("#replay_forward").click();
  const stepped = await page.evaluate(() => window.__chart.replay_state().clock_micros);
  expect(stepped).toBeGreaterThan(start);
  await page.locator("#replay_back").click();
  expect(await page.evaluate(() => window.__chart.replay_state().clock_micros)).toBe(start);

  await page.locator("#replay_speed").selectOption("5");
  await page.locator("#replay_step").selectOption("900");
  expect(await page.evaluate(() => window.__chart.replay_state())).toMatchObject({
    speed: 5, step: { kind: "interval", micros: 900_000_000 },
  });

  await page.locator("#replay_play").click();
  await expect(bar).toHaveAttribute("data-phase", "playing");
  await page.locator("#replay_play").click();
  await expect(bar).toHaveAttribute("data-phase", "paused");

  await page.locator("#replay_exit").click();
  await expect(bar).toBeHidden();
  await expect(page.locator("#replay_toggle")).toHaveAttribute("aria-pressed", "false");
  expect((await page.evaluate(() => window.__chart.replay_state())).phase).toBe("off");
});

test("a phone shows the trim line on entry and one tap on the chart starts replay", async ({ page, browserName }) => {
  test.skip(browserName !== "chromium", "Firefox lacks Touch constructors and WebKit forbids synthetic construction");
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto("/");
  await wait_for_chart(page, { grid: true });
  await page.locator("#more_toggle").click();
  await page.locator("#replay_toggle").click();
  const bar = page.locator("#replay_bar");
  await expect(bar).toHaveAttribute("data-phase", "selecting");
  // The menu closes so the chart is free for the tap that picks the start bar.
  await expect(page.locator("#header_tools")).toHaveAttribute("data-open", "false");

  const result = await page.evaluate(() => {
    const chart = window.__chart;
    const overlay = chart.chart_element().querySelector("canvas:last-of-type");
    const rect = chart.chart_element().getBoundingClientRect();
    const crosshair = () => {
      const point = new Float64Array(2);
      chart.wasm.controller_crosshair_into(point);
      return Array.from(point);
    };
    const parked = crosshair();
    const x = rect.left + chart.wasm.pane_left() + chart.wasm.time_scale_width() * 0.4;
    const y = rect.top + chart.wasm.pane_height(0) / 2;
    const touch = new Touch({
      identifier: 61, target: overlay, clientX: x, clientY: y, pageX: x, pageY: y,
      screenX: x, screenY: y, radiusX: 1, radiusY: 1, rotationAngle: 0, force: 0.5,
    });
    const send = (type, touches, changed) => overlay.dispatchEvent(new TouchEvent(type, {
      touches, targetTouches: touches, changedTouches: changed, bubbles: true, cancelable: true,
    }));
    send("touchstart", [touch], [touch]);
    send("touchend", [], [touch]);
    return { parked, after: crosshair(), phase: chart.replay_state().phase };
  });
  expect(Number.isFinite(result.parked[0])).toBe(true);
  expect(result.phase).toBe("paused");
  expect(Number.isNaN(result.after[0])).toBe(true);
  await expect(bar).toHaveAttribute("data-phase", "paused");
  await expect(page.locator("#replay_play")).toBeInViewport();
  await expect(page.locator("#replay_exit")).toBeInViewport();
});
