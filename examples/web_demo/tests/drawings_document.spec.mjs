import { readFileSync } from "node:fs";
import { expect } from "@playwright/test";
import { test, wait_for_chart } from "./page_ready.mjs";

// chart.export_drawings / chart.import_drawings through the real package and WASM build: a round
// trip that keeps drawings on an indicator pane, atomic failure, the clipboard refusal, and saves
// written by 0.1.1 in all three drawing formats.

const fixture = name => readFileSync(
  new URL(`../../../crates/charts_engine/fixtures/drawings/${name}`, import.meta.url), "utf8");
const FIXTURES = {
  document: fixture("v0_1_1_document.json"),
  clipboard: fixture("v0_1_1_clipboard.json"),
  sync: fixture("v0_1_1_sync.json"),
};

async function run(page, body) {
  await page.goto("/?runtimeTest=presentedFrame&backend=canvas2d");
  await wait_for_chart(page);
  return page.evaluate(async ({ source, fixtures }) => {
    const { create_chart } = await import("/dist/charts_financial.js");
    const hosts = [];
    const charts = [];
    // A price series and an RSI pane, as a host restores them before the drawings.
    const make_chart = async (with_rsi = true) => {
      const host = document.createElement("div");
      host.style.cssText = "width:720px;height:420px";
      document.body.append(host);
      hosts.push(host);
      const chart = await create_chart(host, { backend: "canvas2d" });
      charts.push(chart);
      const price = chart.add_series("line");
      price.set_data(Array.from({ length: 20 }, (_, i) =>
        ({ time: 1_700_000_000 + i * 60, value: 100 + i })));
      if (with_rsi) chart.add_indicator(price, "rsi", { period: 14 });
      return chart;
    };
    const error_of = action => {
      try {
        action();
        return null;
      } catch (error) {
        return { name: error.name, code: error.code, message: error.message };
      }
    };
    const summary = chart => chart.drawings().map(drawing =>
      ({ kind: drawing.kind(), pane: drawing.pane_index(), color: drawing.options().color }));
    try {
      // eslint-disable-next-line no-new-func
      return await new Function("make_chart", "error_of", "summary", "fixtures", `return (async () => {${source}})();`)(
        make_chart, error_of, summary, fixtures);
    } finally {
      charts.forEach(chart => chart.remove());
      hosts.forEach(host => host.remove());
    }
  }, { source: body, fixtures: FIXTURES });
}

test("drawings round-trip onto their indicator pane and replace existing drawings", async ({ page }) => {
  const result = await run(page, `
    const source = await make_chart();
    source.add_drawing("trend_line", [{ logical: 2, price: 101 }, { logical: 8, price: 107 }], { color: "#ff0000" });
    source.add_drawing("horizontal_line", [{ logical: 5, price: 70 }], { color: "#00aa00" }, 1);
    const document = source.export_drawings();

    const target = await make_chart();
    target.add_drawing("horizontal_line", [{ logical: 3, price: 90 }]);
    const imported = target.import_drawings(document);
    const reimported = target.import_drawings(JSON.stringify(target.export_drawings())).drawing_ids.length;

    // Import clears drawing undo: the replaced drawing cannot come back. (Indicator steps stay,
    // so this uses a chart whose only history is the drawing edit.)
    const plain = await make_chart(false);
    plain.add_drawing("horizontal_line", [{ logical: 3, price: 90 }]);
    plain.import_drawings({ ...document, drawings: document.drawings.slice(0, 1) });
    const plain_after_import = summary(plain);
    return {
      schema: [document.schema, document.schema_version],
      source: summary(source), target: summary(target), imported, reimported,
      undo: plain.undo_drawing(), plain_after_import, after_undo: summary(plain),
    };
  `);
  expect(result.schema).toEqual(["charts-drawings", 1]);
  expect(result.target).toEqual(result.source);
  expect(result.target.map(drawing => drawing.pane)).toEqual([0, 1]);
  expect(result.imported.drawing_ids.map(entry => entry.document_id)).toEqual([1, 2]);
  expect(result.reimported).toBe(2);
  expect(result.plain_after_import).toEqual(result.source.slice(0, 1));
  expect(result.undo).toBe(false);
  expect(result.after_undo).toEqual(result.plain_after_import);
});

test("a failed import changes nothing and keeps undo", async ({ page }) => {
  const result = await run(page, `
    const chart = await make_chart();
    chart.add_drawing("trend_line", [{ logical: 2, price: 101 }, { logical: 8, price: 107 }]);
    chart.add_drawing("horizontal_line", [{ logical: 5, price: 70 }], {}, 1);
    const before = summary(chart);
    const good = chart.export_drawings();
    const missing_pane = structuredClone(good);
    missing_pane.drawings[1].pane_index = 7;
    const duplicate = structuredClone(good);
    duplicate.drawings[1].id = duplicate.drawings[0].id;
    const unsafe = structuredClone(good);
    unsafe.drawings[0].points[0].price = 1e300;
    const newer = { ...good, schema_version: 2 };
    const errors = {
      missing_pane: error_of(() => chart.import_drawings(missing_pane)),
      duplicate: error_of(() => chart.import_drawings(duplicate)),
      unsafe: error_of(() => chart.import_drawings(unsafe)),
      version: error_of(() => chart.import_drawings(newer)),
      malformed: error_of(() => chart.import_drawings("{")),
    };
    const unchanged = summary(chart);
    const undo = chart.undo_drawing();
    return { before, unchanged, errors, undo, after_undo: chart.drawings().length };
  `);
  expect(result.unchanged).toEqual(result.before);
  expect(result.errors.missing_pane).toMatchObject({ name: "ChartError", code: "invalid_data" });
  expect(result.errors.duplicate).toMatchObject({ name: "ChartError", code: "invalid_data" });
  expect(result.errors.unsafe).toMatchObject({ name: "ChartError", code: "invalid_data" });
  expect(result.errors.version).toMatchObject({ name: "ChartError", code: "persistence_version_error" });
  expect(result.errors.malformed).toMatchObject({ name: "ChartError", code: "serialization_error" });
  expect(result.undo).toBe(true);
  expect(result.after_undo).toBe(1);
});

test("clipboard data is refused with a pointer to paste_drawings", async ({ page }) => {
  const result = await run(page, `
    const chart = await make_chart();
    const drawing = chart.add_drawing("horizontal_line", [{ logical: 5, price: 105 }]);
    const clipboard = chart.copy_drawings([drawing.id]);
    const error = error_of(() => chart.import_drawings(clipboard));
    const big = [0, 1].map(i =>
      chart.add_drawing("text", [{ logical: 2 + i, price: 101 }], { text: "x".repeat(40000) }).id);
    return { error, count: chart.drawings().length, copy: error_of(() => chart.copy_drawings(big)) };
  `);
  expect(result.error).toMatchObject({ name: "ChartError", code: "serialization_error" });
  expect(result.error.message).toContain("paste_drawings");
  expect(result.count).toBe(3);
  expect(result.copy).toMatchObject({ name: "ChartError", code: "resource_limit" });
  expect(result.copy.message).toContain("size limit");
});

test("saves written by 0.1.1 load in every drawing format", async ({ page }) => {
  const result = await run(page, `
    const imported = await make_chart();
    imported.import_drawings(fixtures.document);
    const pasted = await make_chart();
    pasted.paste_drawings(fixtures.clipboard);
    const synced = await make_chart();
    const applied = synced.apply_drawing_sync_payload(fixtures.sync);
    return {
      document: summary(imported), clipboard: summary(pasted).map(d => d.kind),
      sync: summary(synced), applied,
    };
  `);
  const expected = [
    { kind: "trend_line", pane: 0, color: "#ff0000" },
    { kind: "horizontal_line", pane: 1, color: "#00aa00" },
  ];
  expect(result.document).toEqual(expected);
  expect(result.clipboard).toEqual(["trend_line", "horizontal_line"]);
  expect(result.applied).toBe(true);
  expect(result.sync).toEqual(expected);
});
