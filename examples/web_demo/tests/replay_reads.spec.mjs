import { expect } from "@playwright/test";
import { test, wait_for_chart } from "./page_ready.mjs";

// Public reads during replay: advanced and custom series report only the rows the replay clock
// shows, and every stored row returns as the clock moves forward or replay ends.

test("advanced and custom series reads follow replay and keep every row", async ({ page }) => {
  await page.goto("/?runtimeTest=presentedFrame&backend=canvas2d&forceFallbackAdapter=1");
  await wait_for_chart(page);
  const result = await page.evaluate(() => {
    const chart = window.__chart;
    const times = Array.from({ length: 6 }, (_, i) => 1_700_000_000 + i * 60);
    window.__main.set_data(times.map((time) => ({ time, open: 10, high: 12, low: 8, close: 11 })));

    const payloads = {
      grouped_bars: { values: [1, 2] },
      heatmap: { cells: [{ low: 8, high: 12, amount: 50 }] },
      hlc_area: { high: 12, low: 8, close: 11 },
      pretty_histogram: { value: 11 },
      background_shade: { value: 50 },
      stacked_area: { values: [1, 2] },
      stacked_bars: { values: [1, 2] },
      whisker_box: { quartiles: [8, 9, 10, 11, 12], outliers: [] },
    };
    const series = Object.entries(payloads).map(([kind, payload]) => {
      const handle = chart.add_series(kind);
      handle.set_data(times.map((time) => ({ time, ...payload })));
      return [kind, handle];
    });
    const custom = chart.add_custom_series({
      price_value_builder: (item) => [item.value],
      render() {},
    });
    custom.set_data(times.map((time, value) => ({ time, value })));
    series.push(["custom", custom]);
    const heatmap = series.find(([kind]) => kind === "heatmap")[1];

    const read = () => Object.fromEntries(series.map(([kind, handle]) => [kind, {
      times: handle.data().map((row) => row.time),
      last: handle.data_by_index(5)?.time ?? null,
    }]));
    const steps = [];
    chart.replay_select_time(times[2] * 1_000_000);
    steps.push(read());
    chart.replay_step_forward();
    steps.push(read());
    chart.replay_step_back();
    steps.push(read());
    // Recoloring rewrites the series; rows hidden by replay must survive it.
    heatmap.apply_options({ cell_shader: () => "#123456" });
    chart.replay_exit();
    steps.push(read());
    return { times, steps, colors: heatmap.data().map((row) => row.cells[0].color) };
  });

  for (const [step, visible] of [3, 4, 3, 6].entries()) {
    for (const [kind, rows] of Object.entries(result.steps[step])) {
      expect(rows, `${kind} at step ${step}`).toEqual({
        times: result.times.slice(0, visible),
        last: visible === 6 ? result.times[5] : null,
      });
    }
  }
  expect(result.colors).toHaveLength(6);
  expect(new Set(result.colors).size).toBe(1);
});

test("footprint bars, TPO profiles and saved state show no future bars through replay", async ({ page }) => {
  await page.goto("/?runtimeTest=presentedFrame&backend=canvas2d&forceFallbackAdapter=1");
  await wait_for_chart(page);
  const result = await page.evaluate(() => {
    const chart = window.__chart;
    const times = Array.from({ length: 6 }, (_, i) => 1_700_000_040 + i * 60);
    window.__main.set_data(times.map((time, i) =>
      ({ time, open: 100 + i, high: 102 + i, low: 98 + i, close: 101 + i })));
    const footprint = chart.add_series("footprint", { tick_size: 1, interval_seconds: 60 });
    footprint.set_trades(times.map((time, i) => ({
      timestamp_micros: time * 1_000_000 + 1, price: 100 + i, volume: 1, aggressor: "buy", session_id: 1,
    })));
    const tpo = chart.add_series("tpo", { periodSeconds: 60, tickSize: 1 });
    tpo.set_data(times.map((time, i) => ({ time, open: 100 + i, high: 101 + i, low: 99 + i, close: 100 + i })));
    tpo.set_sessions([{ startTime: times[0], endTime: times[5] + 60, sessionId: 1 }]);
    const saved = JSON.stringify(chart.export_state());

    const read = () => ({
      main: window.__main.data().length,
      footprint: footprint.footprint_bars().length,
      // Each TPO period is one bar, so the highest period number counts the bars it saw.
      tpo: Math.max(0, ...tpo.profiles().flatMap((profile) => profile.rows.flatMap((row) => row.periods))),
      state_unchanged: JSON.stringify(chart.export_state()) === saved,
    });
    const steps = [];
    chart.replay_select_time(times[2] * 1_000_000);
    steps.push(read());
    chart.replay_step_forward();
    steps.push(read());
    chart.replay_step_back();
    steps.push(read());
    chart.replay_exit();
    steps.push(read());
    return { steps, tpo_full: tpo.profiles()[0].rows.length };
  });

  const periods_at = (bars) => result.steps.find((step) => step.main === bars)?.tpo;
  expect(result.steps.map((step) => step.main)).toEqual([3, 4, 3, 6]);
  for (const step of result.steps) {
    expect(step.footprint, "footprint_bars").toBe(step.main);
    expect(step.state_unchanged, "export_state").toBe(true);
  }
  // TPO period numbers grow with the visible bars and never reach a hidden one.
  expect(periods_at(3)).toBeLessThan(periods_at(4));
  expect(periods_at(4)).toBeLessThan(periods_at(6));
  expect(result.steps[0].tpo).toBe(result.steps[2].tpo);
});
