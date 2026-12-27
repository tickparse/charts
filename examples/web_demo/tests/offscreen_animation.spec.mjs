import { test, expect } from "@playwright/test";

// Worker charts drive the last-price pulse and the candle-close countdown without host input.
// `live_bars` loads 1-minute bars ending at the current minute so the countdown row is shown.
async function create_worker_chart(page, { live_bars = false } = {}) {
  await page.goto("/");
  const supported = await page.evaluate(() =>
    typeof OffscreenCanvas !== "undefined"
    && "transferControlToOffscreen" in HTMLCanvasElement.prototype,
  );
  test.skip(!supported, "OffscreenCanvas transfer is unavailable in this browser");
  await page.evaluate((live) => {
    const gpu = document.createElement("canvas");
    const fallback = document.createElement("canvas");
    for (const canvas of [gpu, fallback]) {
      canvas.style.cssText = "position:fixed;left:0;top:0;width:640px;height:360px;z-index:1000";
      document.body.appendChild(canvas);
    }
    const worker = new Worker("/offscreen_chart_worker.js", { type: "module" });
    const messages = [];
    worker.onmessage = (event) => messages.push(event.data);
    worker.onerror = (event) => messages.push({ type: "error", message: event.message });
    const gpu_canvas = gpu.transferControlToOffscreen();
    const fallback_canvas = fallback.transferControlToOffscreen();
    worker.postMessage({
      type: "init", gpu_canvas, fallback_canvas, width: 640, height: 360, dpr: 1,
      backend: "canvas2d", bars: 500, live_bars: live,
    }, [gpu_canvas, fallback_canvas]);
    window.__offscreen_worker = { worker, messages };
  }, live_bars);
  await page.waitForFunction(() => window.__offscreen_worker.messages.some((message) =>
    message.type === "ready" || message.type === "error"));
  const ready = await page.evaluate(() => window.__offscreen_worker.messages.at(-1));
  expect(ready.type, ready.message).toBe("ready");
  return ready;
}

async function send(page, message) {
  const before = await page.evaluate((payload) => {
    const state = window.__offscreen_worker;
    state.worker.postMessage(payload);
    return state.messages.length;
  }, message);
  await page.waitForFunction((count) => window.__offscreen_worker.messages.length > count, before);
  const result = await page.evaluate(() => window.__offscreen_worker.messages.at(-1));
  expect(result.type, result.message).not.toBe("error");
  return result;
}

/** Frames the worker presents on its own during `ms`. An unhandled message type only replies
 * with state, so the probe itself renders nothing. */
async function idle_frames(page, ms) {
  const start = await send(page, { type: "state" });
  await page.waitForTimeout(ms);
  const end = await send(page, { type: "state" });
  return end.stats.presented_frames - start.stats.presented_frames;
}

/** Hash of the painted price-axis strip, where the countdown row is drawn. */
async function axis_hash(page) {
  return (await send(page, { type: "axis_pixels" })).hash;
}

async function remove_and_settle(page) {
  const removed = await send(page, { type: "remove" });
  expect(removed.type).toBe("removed");
  await page.waitForTimeout(1_500);
  const errors = await page.evaluate(() =>
    window.__offscreen_worker.messages.filter((message) => message.type === "error"));
  expect(errors).toEqual([]);
}

test.beforeEach(async ({ page }) => {
  page.on("pageerror", (error) => console.log(`[browser:pageerror] ${error.message}`));
});

test.afterEach(async ({ page }) => {
  await page.evaluate(() => window.__offscreen_worker?.worker.terminate());
});

test("worker last-price pulse animates without input and stops when nothing pulses", async ({ page }) => {
  await create_worker_chart(page);
  // The line adopts the primary series and keeps the existing data.
  const added = await send(page, { type: "add_series", kind: "line", options: { last_price_animation: true } });
  expect(added.options.last_price_animation).toBe(true);
  expect(await idle_frames(page, 500)).toBeGreaterThanOrEqual(5);

  // Deleting the only series leaves nothing to pulse (and no countdown), so the loop goes idle.
  await send(page, { type: "select_series", id: 0 });
  const deleted = await send(page, { type: "key", event: { key: "Delete" } });
  expect(deleted.series_ids).toEqual([]);
  expect(await idle_frames(page, 500)).toBe(0);

  // A new series with data pulses again, and remove() runs while that pulse is armed.
  const again = await send(page, { type: "add_series", kind: "line", options: { last_price_animation: true } });
  await send(page, { type: "set_data", bars: 500, series_id: again.id });
  expect(await idle_frames(page, 500)).toBeGreaterThanOrEqual(5);
  await remove_and_settle(page);
});

test("worker countdown text changes each second and stops when countdown_visible is off", async ({ page }) => {
  await create_worker_chart(page, { live_bars: true });
  // The construction-time candlestick series shows the countdown and has no pulse.
  const first = await axis_hash(page);
  await page.waitForTimeout(1_100);
  const second = await axis_hash(page);
  await page.waitForTimeout(1_100);
  const third = await axis_hash(page);
  expect(second).not.toBe(first);
  expect(third).not.toBe(second);

  const adopted = await send(page, { type: "add_series", kind: "candlestick", options: { countdown_visible: false } });
  expect(adopted.options.countdown_visible).toBe(false);
  const hidden = await axis_hash(page);
  expect(await idle_frames(page, 2_100)).toBe(0);
  expect(await axis_hash(page)).toBe(hidden);

  await remove_and_settle(page);
});

test("worker countdown skips its repaint while a pointer is down", async ({ page }) => {
  await create_worker_chart(page, { live_bars: true });
  const pointer = { pointer_id: 1, pointer_type: "mouse", x: 200, y: 150, button: 0, buttons: 1 };
  await send(page, { type: "pointer", event: { ...pointer, type: "down" } });
  expect(await idle_frames(page, 2_100)).toBe(0);

  await send(page, { type: "pointer", event: { ...pointer, type: "up", buttons: 0 } });
  const released = await axis_hash(page);
  await page.waitForTimeout(1_100);
  expect(await axis_hash(page)).not.toBe(released);
  await remove_and_settle(page);
});

test("worker remove() cancels a running countdown and pulse", async ({ page }) => {
  await create_worker_chart(page, { live_bars: true });
  await send(page, { type: "add_series", kind: "line", options: { last_price_animation: true, countdown_visible: true } });
  const before = await axis_hash(page);
  expect(await idle_frames(page, 1_200)).toBeGreaterThanOrEqual(5);
  expect(await axis_hash(page)).not.toBe(before);
  await remove_and_settle(page);
});
