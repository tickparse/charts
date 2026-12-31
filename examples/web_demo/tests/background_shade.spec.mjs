import { test, expect } from "@playwright/test";
import { PNG } from "pngjs";

const rgb = (value) => [
  Math.round(50 + 205 * value / 1000),
  50,
  Math.round(255 - 205 * value / 1000),
];

function pixel(image, x, y) {
  const offset = (y * image.width + x) * 4;
  return [...image.data.subarray(offset, offset + 3)];
}

function expect_color(actual, expected, message) {
  for (let channel = 0; channel < 3; channel += 1) {
    expect(
      Math.abs(actual[channel] - expected[channel]),
      `${message}: actual ${actual.join(",")} expected ${expected.join(",")}`,
    ).toBeLessThanOrEqual(1);
  }
}

const metrics = (page) => page.locator("#subject").evaluate((element) => element.__shade_fixture.metrics());

async function screenshot(page) {
  const locator = page.locator("#subject");
  const box = await locator.boundingBox();
  const image = PNG.sync.read(await locator.screenshot({ animations: "disabled" }));
  return { image, scale: image.width / box.width };
}

async function assert_strips(page, indices) {
  const state = await metrics(page);
  const { image, scale } = await screenshot(page);
  const { pane } = state;
  for (const index of indices) {
    const x = Math.round((pane.left + state.coordinates[index]) * scale);
    expect(x, `index ${index} must be visible`).toBeGreaterThanOrEqual(0);
    expect(x, `index ${index} must be visible`).toBeLessThan(image.width);
    const expected = rgb(state.values[index]);
    for (const y of [pane.top + 3, pane.top + pane.height - 4]) {
      expect_color(pixel(image, x, Math.round(y * scale)), expected, `strip ${index} at x=${x} y=${y}`);
    }
  }
}

// Adjacent strips must tile the pane: the white background has green 255, every shade has green 50.
async function assert_no_gaps(page) {
  const { pane, coordinates } = await metrics(page);
  const visible = coordinates.filter((x) => x !== null && x >= 0 && x <= pane.width);
  const { image, scale } = await screenshot(page);
  const y = Math.round((pane.top + 3) * scale);
  const left = Math.ceil((pane.left + visible[0]) * scale);
  const right = Math.floor((pane.left + visible.at(-1)) * scale);
  for (let x = left; x < right; x += 1) {
    expect(Math.abs(pixel(image, x, y)[1] - 50), `gap in the shade at x=${x}`).toBeLessThanOrEqual(1);
  }
}

test("background shade paints one strip per bar without affecting autoscale", async ({ browser }) => {
  for (const dpr of [1, 2]) {
    const context = await browser.newContext({ viewport: { width: 1280, height: 720 }, deviceScaleFactor: dpr });
    const page = await context.newPage();
    await page.goto("/background_shade.html");
    await page.waitForFunction(() => document.getElementById("subject")?.__shade_fixture?.metrics !== undefined);

    const initial = await page.locator("#subject").evaluate((element) => {
      const fixture = element.__shade_fixture;
      return {
        empty_range: fixture.empty_range,
        shade_only_range: fixture.shade_only_range,
        composed_range: fixture.composed_range,
        line_only_range: fixture.line_only_range,
        types: [fixture.series.shade.series_type(), fixture.series.line.series_type()],
        lengths: [fixture.series.shade.data().length, fixture.series.line.data().length],
      };
    });
    expect(initial.empty_range).toBeNull();
    expect(initial.shade_only_range).toBeNull();
    expect(initial.composed_range).toEqual(initial.line_only_range);
    expect(initial.types).toEqual(["background_shade", "line"]);
    expect(initial.lengths).toEqual([500, 500]);

    await assert_no_gaps(page);

    await page.locator("#subject").evaluate((element) => element.__shade_fixture.set_range(0, 20));
    await assert_strips(page, [2, 10, 18]);
    await assert_no_gaps(page);
    const clipped = await metrics(page);
    expect(clipped.coordinates[100]).toBeGreaterThan(clipped.pane.width);

    await page.locator("#subject").evaluate((element) => element.__shade_fixture.set_range(200, 260));
    await assert_strips(page, [205, 230, 255]);
    await assert_no_gaps(page);

    await page.locator("#subject").evaluate((element) => element.__shade_fixture.set_range(0, 499));
    await assert_no_gaps(page);

    await page.locator("#subject").evaluate((element) => element.__shade_fixture.resize(480, 260));
    await page.locator("#subject").evaluate((element) => element.__shade_fixture.set_range(200, 260));
    await assert_strips(page, [205, 230, 255]);
    await assert_no_gaps(page);
    await context.close();
  }
});
