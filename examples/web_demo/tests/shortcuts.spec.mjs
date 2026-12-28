import { expect } from "@playwright/test";
import { test, wait_for_chart } from "./page_ready.mjs";

// The engine shortcut table through the real DOM chart, accessibility layer and worker hosts.

test.use({ permissions: ["clipboard-read", "clipboard-write"] });

/** A scratch chart over the demo, with candles, focused by a click on its input overlay. */
async function make_chart(page, { accessibility = false } = {}) {
  await page.goto("/");
  await wait_for_chart(page);
  await page.evaluate(async (with_a11y) => {
    const mod = await import("/dist/charts_financial.js");
    const before = document.createElement("button");
    before.id = "before_scratch";
    before.textContent = "before";
    before.style.cssText = "position:fixed;left:0;top:0;z-index:60";
    const host = document.createElement("div");
    host.id = "scratch_chart";
    host.style.cssText = "position:fixed;left:0;top:40px;width:640px;height:400px;z-index:50;background:white;";
    const input = document.createElement("input");
    input.id = "scratch_input";
    input.style.cssText = "position:fixed;left:660px;top:40px;z-index:60";
    document.body.append(before, host, input);
    const chart = await mod.create_chart(host, { autoSize: true });
    const series = chart.add_series("candlestick");
    const bars = [];
    for (let i = 0; i < 300; i += 1) {
      const open = 100 + Math.sin(i / 9) * 10;
      bars.push({ time: 1_700_000_000 + i * 60, open, high: open + 2, low: open - 2, close: open + Math.cos(i / 5) });
    }
    series.set_data(bars);
    chart.reset_view();
    if (with_a11y) mod.enable_accessibility(chart, {});
    window.__sc = { mod, chart, series, host };
  }, accessibility);
  if (!accessibility) await focus_chart(page);
}

async function focus_chart(page) {
  await page.mouse.click(600, 60);
  await page.evaluate(() => overlay().focus());
}

/** Dispatch a raw keydown on the chart overlay (fields Playwright cannot set, such as code). */
const dispatch_key = (page, init) => page.evaluate((key_init) => {
  overlay().dispatchEvent(new KeyboardEvent("keydown", { bubbles: true, cancelable: true, ...key_init }));
}, init);

const range = (page) => page.evaluate(() => window.__sc.chart.time_scale().get_visible_logical_range());
const scale_mode = (page) => page.evaluate(() => window.__sc.chart.price_scale().options().mode);
const drawing_count = (page) => page.evaluate(() => window.__sc.chart.drawings().length);

test.beforeEach(async ({ page }) => {
  await page.addInitScript(() => {
    window.overlay = () => window.__sc.chart.overlay_el?.()
      ?? [...window.__sc.host.querySelectorAll("canvas")].at(-1);
  });
});

test("Alt+R resets the view, Alt+L then Alt+P switch the scale, Alt+T arms a trend line", async ({ page }) => {
  await make_chart(page);
  const initial = await range(page);
  await page.keyboard.press("PageUp");
  expect(await range(page)).not.toEqual(initial);
  await page.keyboard.press("Alt+r");
  expect(await range(page)).toEqual(initial);

  await page.keyboard.press("Alt+l");
  expect(await scale_mode(page)).toBe(1);
  await page.keyboard.press("Alt+p");
  expect(await scale_mode(page)).toBe(2);

  await page.keyboard.press("Alt+t");
  expect(await page.evaluate(() => window.__sc.chart.active_drawing_tool())).toBe("trend_line");
});

test("Ctrl+Alt+H hides every drawing; a held toggle runs once", async ({ page }) => {
  await make_chart(page);
  await page.evaluate(() => window.__sc.chart.add_drawing("trend_line",
    [{ logical: 100, price: 100 }, { logical: 150, price: 105 }]));
  await page.keyboard.press("Control+Alt+h");
  expect(await page.evaluate(() => window.__sc.chart.drawings_hidden())).toBe(true);

  await dispatch_key(page, { key: "l", code: "KeyL", altKey: true });
  await dispatch_key(page, { key: "l", code: "KeyL", altKey: true, repeat: true });
  await dispatch_key(page, { key: "l", code: "KeyL", altKey: true, repeat: true });
  expect(await scale_mode(page)).toBe(1);
});

test("set_shortcut remaps, disable_shortcut removes, a conflict throws and changes nothing", async ({ page }) => {
  await make_chart(page);
  const initial = await range(page);
  await page.evaluate(() => window.__sc.chart.set_shortcut("view.reset", ["Alt+Q"]));
  await page.keyboard.press("PageUp");
  const moved = await range(page);
  await page.keyboard.press("Alt+r");
  expect(await range(page)).toEqual(moved);
  await page.keyboard.press("Alt+q");
  expect(await range(page)).toEqual(initial);

  await page.evaluate(() => window.__sc.chart.disable_shortcut("scale.toggle_log"));
  await page.keyboard.press("Alt+l");
  expect(await scale_mode(page)).toBe(0);

  const result = await page.evaluate(() => {
    const chart = window.__sc.chart;
    const before = JSON.stringify(chart.shortcuts());
    let code = null;
    try {
      chart.set_shortcut("view.reset", ["Alt+P"]);
    } catch (error) {
      code = error.code;
    }
    let invalid = null;
    try {
      chart.set_shortcut("view.nothing", ["Alt+R"]);
    } catch (error) {
      invalid = error.code;
    }
    return { code, invalid, unchanged: JSON.stringify(chart.shortcuts()) === before,
      owner: chart.shortcut_for("Alt+P") };
  });
  expect(result).toEqual({ code: "shortcut_conflict", invalid: "invalid_options", unchanged: true,
    owner: "scale.toggle_percent" });
});

test("typing in a field and IME composition never trigger shortcuts", async ({ page }) => {
  await make_chart(page);
  await page.locator("#scratch_input").click();
  await page.keyboard.press("Alt+l");
  expect(await scale_mode(page)).toBe(0);
  await focus_chart(page);
  await dispatch_key(page, { key: "l", code: "KeyL", altKey: true, isComposing: true });
  expect(await scale_mode(page)).toBe(0);
});

test("a non-Latin layout letter undoes by its physical code", async ({ page }) => {
  await make_chart(page);
  await page.evaluate(() => window.__sc.chart.add_drawing("trend_line",
    [{ logical: 100, price: 100 }, { logical: 150, price: 105 }]));
  expect(await drawing_count(page)).toBe(1);
  await dispatch_key(page, { key: "я", code: "KeyZ", ctrlKey: true });
  expect(await drawing_count(page)).toBe(0);
});

test("Cmd+Z undoes on a Mac", async ({ page }) => {
  await page.addInitScript(() => {
    Object.defineProperty(Navigator.prototype, "platform", { get: () => "MacIntel" });
    Object.defineProperty(Navigator.prototype, "userAgentData", { get: () => ({ platform: "macOS" }) });
  });
  await make_chart(page);
  await page.evaluate(() => window.__sc.chart.add_drawing("trend_line",
    [{ logical: 100, price: 100 }, { logical: 150, price: 105 }]));
  await page.keyboard.press("Meta+z");
  expect(await drawing_count(page)).toBe(0);
});

test("Ctrl+C then Ctrl+V duplicates the selected drawing on its own pane", async ({ page }) => {
  await make_chart(page);
  const pane = await page.evaluate(() => {
    const { chart } = window.__sc;
    const line = chart.add_series("line");
    line.set_data(Array.from({ length: 300 }, (_, i) => ({ time: 1_700_000_000 + i * 60, value: 50 + i % 7 })));
    line.move_to_pane(1);
    const drawing = chart.add_drawing("trend_line",
      [{ logical: 100, price: 50 }, { logical: 150, price: 54 }], {}, 1);
    chart.set_selected_drawings([drawing]);
    return drawing.pane_index();
  });
  expect(pane).toBe(1);
  await page.evaluate(() => overlay().focus());
  await page.keyboard.press("Control+c");
  await page.keyboard.press("Control+v");
  await page.waitForFunction(() => window.__sc.chart.drawings().length === 2);
  const panes = await page.evaluate(() => window.__sc.chart.drawings().map((drawing) => drawing.pane_index()));
  expect(panes).toEqual([1, 1]);
});

test("arrow keys do not move a locked drawing", async ({ page }) => {
  await make_chart(page);
  const before = await page.evaluate(() => {
    const { chart } = window.__sc;
    const drawing = chart.add_drawing("trend_line",
      [{ logical: 100, price: 100 }, { logical: 150, price: 105 }], { locked: true });
    chart.set_selected_drawings([drawing]);
    return drawing.points();
  });
  await page.evaluate(() => overlay().focus());
  await page.keyboard.press("ArrowRight");
  await page.keyboard.press("ArrowUp");
  expect(await page.evaluate(() => window.__sc.chart.drawings()[0].points())).toEqual(before);
});

test("Tab to the accessibility layer, then Ctrl+Z undoes through the engine table", async ({ page }) => {
  await make_chart(page, { accessibility: true });
  await page.evaluate(() => window.__sc.chart.add_drawing("trend_line",
    [{ logical: 100, price: 100 }, { logical: 150, price: 105 }]));
  await page.locator("#before_scratch").focus();
  await page.keyboard.press("Tab");
  expect(await page.evaluate(() => document.activeElement?.className)).toContain("charts-a11y-layer");
  await page.keyboard.press("Control+z");
  expect(await drawing_count(page)).toBe(0);
  await page.keyboard.press("Alt+l");
  expect(await scale_mode(page)).toBe(1);
});

test.describe("worker chart", () => {
  async function create_worker_chart(page) {
    await page.goto("/");
    const supported = await page.evaluate(() =>
      typeof OffscreenCanvas !== "undefined" && "transferControlToOffscreen" in HTMLCanvasElement.prototype);
    test.skip(!supported, "OffscreenCanvas transfer is unavailable in this browser");
    await page.evaluate(() => {
      const host = document.createElement("div");
      host.style.cssText = "position:fixed;left:0;top:0;width:640px;height:360px;z-index:1000;background:white";
      const gpu = document.createElement("canvas");
      const fallback = document.createElement("canvas");
      host.append(gpu, fallback);
      document.body.appendChild(host);
      const worker = new Worker("/offscreen_chart_worker.js", { type: "module" });
      const messages = [];
      worker.onmessage = (event) => messages.push(event.data);
      worker.onerror = (event) => messages.push({ type: "error", message: event.message });
      const gpu_canvas = gpu.transferControlToOffscreen();
      const fallback_canvas = fallback.transferControlToOffscreen();
      worker.postMessage({ type: "init", gpu_canvas, fallback_canvas, width: 640, height: 360, dpr: 1,
        backend: "canvas2d", bars: 2_000 }, [gpu_canvas, fallback_canvas]);
      window.__offscreen_worker = { worker, messages };
    });
    await page.waitForFunction(() => window.__offscreen_worker.messages.some((m) =>
      m.type === "ready" || m.type === "error"));
    const ready = await page.evaluate(() => window.__offscreen_worker.messages.at(-1));
    expect(ready.type, ready.message).toBe("ready");
    return ready;
  }

  async function send(page, message) {
    const before = await page.evaluate((payload) => {
      const state = window.__offscreen_worker;
      const count = state.messages.length;
      state.worker.postMessage(payload);
      return count;
    }, message);
    await page.waitForFunction((count) => window.__offscreen_worker.messages.length > count, before);
    const result = await page.evaluate(() => window.__offscreen_worker.messages.at(-1));
    expect(result.type, result.message).not.toBe("error");
    return result;
  }

  const alt = (key) => ({ type: "key", event: { key, code: `Key${key.toUpperCase()}`, alt_key: true } });

  test.afterEach(async ({ page }) => {
    await page.evaluate(() => window.__offscreen_worker?.worker.terminate());
  });

  test("worker Alt+R, Alt+L, Alt+P, remap and conflict use the engine table", async ({ page }) => {
    const ready = await create_worker_chart(page);
    const moved = await send(page, { type: "key", event: { key: "PageUp" } });
    expect(moved.range).not.toEqual(ready.range);
    const reset = await send(page, alt("r"));
    expect(reset.bar_spacing).toBe(6);
    expect(reset.range).not.toEqual(moved.range);

    expect((await send(page, alt("l"))).price_scale_mode).toBe(1);
    expect((await send(page, alt("p"))).price_scale_mode).toBe(2);
    expect((await send(page, { ...alt("p"), event: { ...alt("p").event, composing: true } })).price_scale_mode)
      .toBe(2);

    const remapped = await send(page, { type: "shortcut", method: "set_shortcut", args: ["scale.toggle_log", ["Alt+K"]] });
    expect(remapped.error).toBeNull();
    expect((await send(page, alt("l"))).price_scale_mode).toBe(2);
    expect((await send(page, alt("k"))).price_scale_mode).toBe(1);

    const conflict = await send(page, { type: "shortcut", method: "set_shortcut", args: ["view.reset", ["Alt+K"]] });
    expect(conflict.error).toBe("shortcut_conflict");
    expect(conflict.shortcuts.find((entry) => entry.id === "view.reset").keys).toEqual(["Home", "Alt+R"]);

    const disabled = await send(page, { type: "shortcut", method: "disable_shortcut", args: ["scale.toggle_log"] });
    expect(disabled.shortcuts.find((entry) => entry.id === "scale.toggle_log").keys).toEqual([]);
    expect((await send(page, alt("k"))).price_scale_mode).toBe(1);
  });
});
