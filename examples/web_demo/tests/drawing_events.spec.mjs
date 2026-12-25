import { expect } from "@playwright/test";
import { test, wait_for_chart } from "./page_ready.mjs";

test("E09.2 committed drawing changes reach the host once, without drag previews", async ({ page }) => {
  await page.goto("/?runtimeTest=presentedFrame&backend=canvas2d");
  await wait_for_chart(page);
  await page.evaluate(async () => {
    const { create_chart } = await import("/dist/charts_financial.js");
    const host = document.createElement("div");
    host.id = "events-host";
    host.style.cssText = "position:fixed;left:0;top:0;width:720px;height:420px;z-index:1000";
    document.body.append(host);
    const chart = await create_chart(host, { width: 720, height: 420, autoSize: false, backend: "canvas2d" });
    chart.add_series("line").set_data(Array.from({ length: 20 }, (_, i) =>
      ({ time: 1_700_000_000 + i * 60, value: 100 + i })));
    chart.time_scale().fit_content();
    const changes = [];
    chart.subscribe_drawing_changes(change => changes.push(change));
    window.drawing_events = { chart, changes, host };
  });
  const api = await page.evaluate(() => {
    const { chart, changes } = window.drawing_events;
    const line = chart.add_drawing("horizontal_line", [{ logical: 5, price: 110 }]);
    line.set_points([{ logical: 6, price: 111 }]);
    line.apply_options({ color: "#ff0000" });
    return { id: line.id, changes: changes.splice(0) };
  });
  expect(api.changes.map(change => [change.kind, change.source, change.ids]))
    .toEqual(["created", "moved", "edited"].map(kind => [kind, "api", [api.id]]));
  expect(api.changes[1].revision).toBeGreaterThan(api.changes[0].revision);

  // Drag the line by pointer: nothing while the button is down, one user move on release.
  const at = await page.evaluate(() => {
    const { chart } = window.drawing_events;
    return { x: 200, y: chart.series_order()[0].price_to_coordinate(111) };
  });
  await page.mouse.move(at.x, at.y);
  await page.mouse.down();
  await page.mouse.move(at.x, at.y + 40, { steps: 4 });
  // The press selects the line; the drag in flight reports nothing else.
  expect(await page.evaluate(() => window.drawing_events.changes.splice(0)
    .map(change => [change.kind, change.source, change.ids])))
    .toEqual([["selected", "user", [api.id]]]);
  await page.mouse.up();
  const dragged = await page.evaluate(() => window.drawing_events.changes.splice(0));
  expect(dragged.map(change => [change.kind, change.source, change.ids]))
    .toEqual([["moved", "user", [api.id]]]);

  // A handler that edits sees its own change after the one it is handling.
  const nested = await page.evaluate(() => {
    const { chart, changes, host } = window.drawing_events;
    chart.subscribe_drawing_changes(change => {
      if (change.kind === "created") chart.drawings().at(-1).apply_options({ width: 3 });
    });
    chart.add_drawing("horizontal_line", [{ logical: 8, price: 105 }]);
    const seen = changes.splice(0).map(change => change.kind);
    chart.remove();
    host.remove();
    return seen;
  });
  expect(nested).toEqual(["created", "edited"]);
});

test("E09.3 group, lock, visibility and selection changes reach the host", async ({ page }) => {
  await page.goto("/?runtimeTest=presentedFrame&backend=canvas2d");
  await wait_for_chart(page);
  const result = await page.evaluate(async () => {
    const { create_chart } = await import("/dist/charts_financial.js");
    const host = document.createElement("div");
    document.body.append(host);
    const chart = await create_chart(host, { width: 720, height: 420, autoSize: false, backend: "canvas2d" });
    chart.add_series("line").set_data(Array.from({ length: 20 }, (_, i) =>
      ({ time: 1_700_000_000 + i * 60, value: 100 + i })));
    const ids = [110, 105].map(price => chart.add_drawing("horizontal_line", [{ logical: 5, price }]).id);
    chart.set_selected_drawings([]);
    const changes = [];
    chart.subscribe_drawing_changes(({ kind, source, ids }) => changes.push([kind, source, ids]));
    const step = edit => { edit(); return changes.splice(0); };
    const steps = [
      step(() => chart.drawings().forEach(drawing => drawing.apply_options({ group_id: "levels" }))),
      step(() => chart.set_drawing_group_visibility("levels", false)),
      step(() => chart.set_drawing_group_visibility("levels", true)),
      step(() => chart.set_drawing_group_locked("levels", true)),
      step(() => chart.set_selected_drawings(ids)),
      step(() => chart.set_selected_drawings(ids)),
      step(() => chart.set_selected_drawings([])),
      step(() => chart.set_selected_drawings(ids)),
      step(() => chart.cancel_drawing_interaction()),
    ];
    chart.remove();
    host.remove();
    return { ids, steps };
  });
  const [first, second] = result.ids;
  const both = [["edited", "api", result.ids]];
  expect(result.steps).toEqual([
    [["edited", "api", [first]], ["edited", "api", [second]]],
    both,
    both,
    both,
    [["selected", "api", result.ids]],
    [],
    [["selected", "api", []]],
    [["selected", "api", result.ids]],
    [["selected", "api", []]],
  ]);
});

test("E09.4 undo, redo and state import report their cause once", async ({ page }) => {
  await page.goto("/?runtimeTest=presentedFrame&backend=canvas2d");
  await wait_for_chart(page);
  const api = await page.evaluate(async () => {
    const { create_chart } = await import("/dist/charts_financial.js");
    const open = async () => {
      const host = document.createElement("div");
      host.style.cssText = "position:fixed;left:0;top:0;width:720px;height:420px;z-index:1000";
      document.body.append(host);
      const chart = await create_chart(host, { width: 720, height: 420, autoSize: false, backend: "canvas2d" });
      chart.add_series("line").set_data(Array.from({ length: 20 }, (_, i) =>
        ({ time: 1_700_000_000 + i * 60, value: 100 + i })));
      chart.time_scale().fit_content();
      const changes = [];
      chart.subscribe_drawing_changes(({ kind, source, cause, ids }) =>
        changes.push([kind, source, cause, ids]));
      return { chart, changes, host };
    };
    const { chart, changes, host } = await open();
    window.drawing_events = { chart, changes, host, open };
    const step = edit => { edit(); chart.render(); return changes.splice(0); };
    let id;
    const steps = [
      step(() => { id = chart.add_drawing("horizontal_line", [{ logical: 5, price: 110 }]).id; }),
      step(() => chart.undo_drawing()),
      step(() => chart.redo_drawing()),
      step(() => chart.set_selected_drawings([])),
    ];
    return { id, steps };
  });
  const { id } = api;
  expect(api.steps).toEqual([
    [["created", "api", "edit", [id]]],
    [["deleted", "api", "undo", [id]]],
    [["created", "api", "redo", [id]], ["selected", "api", "redo", [id]]],
    [["selected", "api", "edit", []]],
  ]);

  // The keyboard shortcuts are the user's undo and redo. The click focuses the chart on empty space.
  const take = () => page.evaluate(() => window.drawing_events.changes.splice(0));
  await page.mouse.click(300, 40);
  expect(await take()).toEqual([]);
  await page.keyboard.press("Control+z");
  expect(await take()).toEqual([["deleted", "user", "undo", [id]]]);
  await page.keyboard.press("Control+Shift+Z");
  expect(await take()).toEqual([["created", "user", "redo", [id]], ["selected", "user", "redo", [id]]]);

  // A state restore keeps ids, so a fresh chart reports the drawing as created once.
  const restored = await page.evaluate(async () => {
    const { chart, host, open } = window.drawing_events;
    const state = chart.export_state();
    chart.remove();
    host.remove();
    const next = await open();
    next.chart.import_state(state);
    next.chart.render();
    const seen = next.changes.splice(0);
    next.chart.remove();
    next.host.remove();
    return seen;
  });
  expect(restored).toEqual([["created", "api", "import", [id]]]);
});
