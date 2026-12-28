import { expect } from "@playwright/test";
import { test, wait_for_chart } from "../tests/page_ready.mjs";

// Alt+F as a synthetic key press (Playwright keyboard input) in a headed Edge: checks that the
// chart's keydown handler arms the Fibonacci tool and calls preventDefault. Synthetic input cannot
// show whether the browser's own menu opened, so a person still checks that Alt+F leaves the
// Edge/Chrome menu closed.

test("Alt+F arms the Fibonacci tool and default-prevents the browser shortcut", async ({ page }) => {
  await page.goto("/");
  await wait_for_chart(page);
  await page.evaluate(async () => {
    const { create_chart } = await import("/dist/charts_financial.js");
    const host = document.createElement("div");
    host.id = "alt-f-host";
    host.style.cssText = "position:fixed;left:0;top:0;width:640px;height:400px;z-index:2147483647";
    document.body.append(host);
    const chart = await create_chart(host, { autoSize: false });
    chart.resize(640, 400);
    const series = chart.add_series("candlestick");
    series.set_data(Array.from({ length: 24 }, (_, i) => {
      const open = 100 + (i % 6);
      return { time: 1_769_904_000 + i * 3_600, open, high: open + 3, low: open - 3, close: open + 1 };
    }));
    chart.time_scale().fit_content();
    window.__alt_f = { chart, presses: [] };
    // Bubble phase on window runs after the chart's own keydown handler.
    window.addEventListener("keydown", (event) => {
      if (event.code === "KeyF") window.__alt_f.presses.push({ alt: event.altKey, prevented: event.defaultPrevented });
    });
    await new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)));
  });
  await page.mouse.click(320, 200);
  expect(await page.evaluate(() => window.__alt_f.chart.active_drawing_tool())).toBeNull();
  await page.keyboard.press("Alt+F");
  const result = await page.evaluate(() => ({
    tool: window.__alt_f.chart.active_drawing_tool(),
    presses: window.__alt_f.presses,
  }));
  console.log(`[alt-f] ${JSON.stringify(result)}`);
  expect(result.presses).toEqual([{ alt: true, prevented: true }]);
  expect(result.tool).toBe("fibonacci_retracement");
});
