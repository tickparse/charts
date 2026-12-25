import { writeFile } from "node:fs/promises";
import { expect } from "@playwright/test";
import { test, wait_for_chart } from "./page_ready.mjs";

test("E09.1 drawing ids survive edits, restore and sync and are never reused", async ({ page }) => {
  await page.goto("/?runtimeTest=presentedFrame&backend=canvas2d");
  await wait_for_chart(page);
  const result = await page.evaluate(async () => {
    const { create_chart } = await import("/dist/charts_financial.js");
    const hosts = [];
    const charts = [];
    const make_chart = async () => {
      const host = document.createElement("div");
      host.style.cssText = "width:720px;height:420px";
      document.body.append(host);
      hosts.push(host);
      const chart = await create_chart(host, { backend: "canvas2d" });
      charts.push(chart);
      chart.add_series("line").set_data(Array.from({ length: 20 }, (_, i) =>
        ({ time: 1_700_000_000 + i * 60, value: 100 + i })));
      return chart;
    };
    const ids = chart => chart.drawings().map(drawing => drawing.id);
    try {
      const chart = await make_chart();
      const add = (target, price) => target.add_drawing("horizontal_line", [{ logical: 5, price }]);
      const first = add(chart, 105);
      const second = add(chart, 110);
      second.set_points([{ logical: 6, price: 111 }]);
      second.remove();
      const undone = chart.undo_drawing();
      const after_undo = ids(chart);
      const clone = chart.clone_drawing(first, 1, 0);
      const pasted = chart.paste_drawings(chart.copy_drawings([first.id, second.id]));

      const restored = await make_chart();
      restored.import_state(chart.export_state());

      const peer = await make_chart();
      const synced = peer.apply_drawing_sync_payload(chart.drawing_sync_payload("source"));
      const newest = pasted[1];
      newest.remove();
      const resynced = peer.apply_drawing_sync_payload(chart.drawing_sync_payload("source"));
      const added = add(peer, 115).id;
      return {
        created: [first.id, second.id], undone, after_undo, clone: clone.id,
        pasted: pasted.map(drawing => drawing.id), newest: newest.id,
        source: ids(chart), restored: ids(restored), synced, resynced, added,
      };
    } finally {
      charts.forEach(chart => chart.remove());
      hosts.forEach(host => host.remove());
    }
  });
  const [first, second] = result.created;
  expect(result.undone).toBe(true);
  expect(result.after_undo).toEqual([first, second]);
  expect(result.clone).toBeGreaterThan(second);
  expect(result.pasted[0]).toBeGreaterThan(result.clone);
  expect(result.pasted[1]).toBeGreaterThan(result.pasted[0]);
  expect(result.restored).toEqual([first, second, result.clone, ...result.pasted]);
  expect([result.synced, result.resynced]).toEqual([true, true]);
  expect(result.added).toBeGreaterThan(result.newest);
});

test("E09.5 synced and restored drawings keep their times on other bars without echo", async ({ page }) => {
  await page.goto("/?runtimeTest=presentedFrame&backend=canvas2d");
  await wait_for_chart(page);
  const result = await page.evaluate(async () => {
    const { create_chart } = await import("/dist/charts_financial.js");
    const hosts = [];
    const charts = [];
    const base_time = 1_700_000_100;
    const bars = window_ => Array.from({ length: window_.count }, (_, i) =>
      ({ time: base_time + window_.first + i * window_.step, value: 100 + (i % 7) }));
    const make_chart = async window_ => {
      const host = document.createElement("div");
      host.style.cssText = "width:720px;height:420px";
      document.body.append(host);
      hosts.push(host);
      const chart = await create_chart(host, { backend: "canvas2d" });
      charts.push(chart);
      const series = chart.add_series("line");
      if (window_) series.set_data(bars(window_));
      return { chart, series };
    };
    // Seconds after `base_time` that each anchor sits at on a chart showing `window_`.
    const offsets = (chart, window_) => chart.drawings()[0].points()
      .map(point => window_.first + point.logical * window_.step);
    const recent = { first: 6000, step: 60, count: 100 };
    const older = { first: 0, step: 60, count: 200 };
    const coarse = { first: 0, step: 300, count: 60 };
    try {
      const source = await make_chart(recent);
      const id = source.chart.add_drawing("trend_line",
        [{ logical: 60, price: 101 }, { logical: 80, price: 104 }]).id;
      const state = source.chart.export_state();

      // A peer that forwards every change it reports must send nothing back.
      const peer = await make_chart(older);
      const echoed = [];
      peer.chart.subscribe_drawing_changes(change => echoed.push(change));
      const synced = peer.chart.apply_drawing_sync_payload(source.chart.drawing_sync_payload("a"));
      const repeated = peer.chart.apply_drawing_sync_payload(source.chart.drawing_sync_payload("a"));
      const peer_offsets = offsets(peer.chart, older);
      peer.series.set_data(bars(coarse));
      const after_interval = offsets(peer.chart, coarse);

      // Restored before its bars arrive, then given an older window.
      const restored = await make_chart(null);
      restored.chart.import_state(state);
      restored.series.set_data(bars(older));

      return {
        id, synced, repeated, echoed: echoed.length,
        ids: [peer.chart, restored.chart].map(chart => chart.drawings().map(drawing => drawing.id)),
        peer: peer_offsets, after_interval, restored: offsets(restored.chart, older),
        saved: state.drawings[0].anchor_times.map(time => time - base_time),
      };
    } finally {
      charts.forEach(chart => chart.remove());
      hosts.forEach(host => host.remove());
    }
  });
  const times = [9600, 10800];
  expect(result.saved).toEqual(times);
  expect(result.peer).toEqual(times);
  expect(result.after_interval).toEqual(times);
  expect(result.restored).toEqual(times);
  expect([result.synced, result.repeated, result.echoed]).toEqual([true, false, 0]);
  expect(result.ids).toEqual([[result.id], [result.id]]);
});

test("E09 closure: narrow themed drawings stay keyboard reachable and report edits", async ({ page }, info) => {
  await page.goto("/?runtimeTest=presentedFrame&backend=canvas2d");
  await wait_for_chart(page);
  const result = await page.evaluate(async () => {
    const { create_chart } = await import("/dist/charts_financial.js");
    const host = document.createElement("div");
    host.style.cssText = "width:360px;height:640px";
    document.body.append(host);
    const chart = await create_chart(host, {
      width: 360, height: 640, autoSize: false, backend: "canvas2d", theme: "dark",
    });
    const frames = () => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
    try {
      chart.add_series("line").set_data(Array.from({ length: 60 }, (_, i) =>
        ({ time: 1_700_000_100 + i * 60, value: 100 + 8 * Math.sin(i / 7) })));
      chart.time_scale().fit_content();
      const kinds = [
        ["trend_line", [{ logical: 8, price: 95 }, { logical: 50, price: 106 }]],
        ["rectangle", [{ logical: 20, price: 99 }, { logical: 40, price: 104 }]],
        ["horizontal_line", [{ logical: 30, price: 108 }]],
      ];
      const drawings = kinds.map(([kind, points]) => chart.add_drawing(kind, points));
      await frames();
      const shots = { dark: chart.take_screenshot().toDataURL() };
      chart.apply_options({ theme: "light" });
      await frames();
      shots.light = chart.take_screenshot().toDataURL();

      const changes = [];
      chart.subscribe_drawing_changes(({ kind, source }) => changes.push([kind, source]));
      const reached = [];
      for (const drawing of drawings) {
        chart.accessibility().focus_target(`drawing:${drawing.id}`);
        const target = document.activeElement;
        const before = JSON.stringify(drawing.points());
        for (const key of ["Enter", "ArrowUp", "Enter"]) {
          target.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true }));
        }
        reached.push(JSON.stringify(drawing.points()) !== before);
      }
      return { shots, reached, moved: changes.filter(([kind]) => kind === "moved") };
    } finally {
      chart.remove();
      host.remove();
    }
  });
  for (const [name, url] of Object.entries(result.shots)) {
    const body = Buffer.from(url.split(",")[1], "base64");
    await info.attach(`${name}.png`, { body, contentType: "image/png" });
    await writeFile(info.outputPath(`${name}.png`), body);
  }
  expect(result.reached).toEqual([true, true, true]);
  expect(result.moved).toEqual(Array(3).fill(["moved", "user"]));
});
