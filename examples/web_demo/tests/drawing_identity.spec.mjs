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
