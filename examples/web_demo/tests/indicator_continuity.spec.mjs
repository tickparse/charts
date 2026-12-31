import { test, expect } from "@playwright/test";
import { PNG } from "pngjs";

async function open(page, backend = "canvas2d") {
  await page.goto(`/?backend=${backend}&forceFallbackAdapter=1`);
  await page.waitForFunction(expected => window.__chart?.backend() === expected, backend);
}

test("replacement history accepts a live bar and lower feed sequences", async ({ page }) => {
  await open(page);
  const result = await page.evaluate(() => {
    const price = window.__main;
    const footprint = window.__chart.add_series("footprint", { tick_size: 1, interval_seconds: 60 });
    const start = Math.floor(window.__data[0].time / 60) * 60;
    const bar = (index, close) => ({
      time: start + index * 60, open: close, high: close, low: close, close,
    });
    const trade = (index, price, sequence) => ({
      timestamp_micros: bar(index, price).time * 1_000_000, price, sequence, volume: 1,
    });
    price.set_data([bar(0, 90), bar(1, 91), bar(2, 92)]);
    footprint.set_trades([trade(0, 90, 900), trade(1, 91, 901), trade(2, 92, 902)]);
    price.set_data([bar(0, 101), bar(1, 102)]);
    footprint.set_trades([trade(0, 101, 1), trade(1, 102, 2)]);
    price.update(bar(2, 103));
    footprint.update_trade(trade(2, 103, 3));
    window.__chart.time_scale().fit_content();
    return {
      prices: price.data().map(row => row.close),
      trades: footprint.footprint_bars().map(row => row.poc_price),
    };
  });
  expect(result).toEqual({ prices: [101, 102, 103], trades: [101, 102, 103] });
});

for (const kind of ["line", "area"]) {
  test(`restore SMA, EMA and Volume Profile with ${kind} presentation`, async ({ page }) => {
    await open(page);
    const result = await page.evaluate(kind => {
      const chart = window.__chart;
      const price = window.__main;
      price.set_type(kind);
      const volume = chart.add_series("histogram", { visible: false });
      const install = base => {
        const bars = window.__data.slice(-4).map(({ time }, i) => ({
          time, open: base + 1, high: base + 5, low: base, close: base + i + 1,
        }));
        price.set_data(bars);
        volume.set_data(bars.map(({ time }) => ({ time, value: 10 })));
        chart.time_scale().fit_content();
        const sma = chart.add_sma(price, 2);
        const ema = chart.add_ema(price, 3);
        const profile = chart.add_volume_profile(price, volume, { rows: 5 });
        return { sma, ema, profile };
      };
      const first = install(100);
      chart.remove_indicator_binding(first.sma.id);
      chart.remove_indicator_binding(first.ema.id);
      first.profile.remove();
      const { sma, ema, profile } = install(200);
      return {
        sma: sma.data().at(-1).value, ema: ema.data().at(-1).value,
        bins: profile.snapshot().rows.map(row => row.volume),
      };
    }, kind);
    expect(result).toEqual({ sma: 203.5, ema: 203, bins: [8, 8, 8, 8, 8] });
  });
}

for (const backend of ["canvas2d", "webgpu"]) {
  test(`footprint keeps SMA, EMA and Volume Profile painted on ${backend}`, async ({ page }) => {
    await open(page, backend);
    await page.evaluate(() => {
      const chart = window.__chart;
      const price = window.__main;
      const volume = chart.add_series("histogram", { visible: false });
      const bars = window.__data.slice(-40);
      price.set_data(bars);
      volume.set_data(bars.map(({ time }) => ({ time, value: 100 })));
      chart.add_sma(price, 3).apply_options({ color: "#fa00fe", line_width: 4 });
      chart.add_ema(price, 12).apply_options({ color: "#00fefe", line_width: 4 });
      window.__profile = chart.add_volume_profile(price, volume, {
        rows: 10, up_color: "#feef00", down_color: "#feef00",
        value_area_up_color: "#feef00", value_area_down_color: "#feef00",
      });
      const footprint = chart.add_series("footprint", { tick_size: 1, interval_seconds: 60 });
      const last = bars.at(-1);
      footprint.set_trades([{
        timestamp_micros: last.time * 1_000_000, price: Math.round(last.close), volume: 100,
      }]);
      footprint.set_history_series(price);
      price.apply_options({ visible: false });
      chart.time_scale().fit_content();
    });
    const colors = async () => {
      const url = await page.evaluate(async () => {
        await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
        return window.__chart.take_screenshot().toDataURL();
      });
      const { data } = PNG.sync.read(Buffer.from(url.split(",")[1], "base64"));
      const counts = [0, 0, 0];
      for (let i = 0; i < data.length; i += 4) {
        const rgb = data.readUInt32BE(i) >>> 8;
        if (rgb === 0xfa00fe) counts[0]++;
        if (rgb === 0x00fefe) counts[1]++;
        if (rgb === 0xfeef00) counts[2]++;
      }
      return counts;
    };
    const [sma, ema, profile] = await colors();
    expect(sma).toBeGreaterThan(20);
    expect(ema).toBeGreaterThan(20);
    expect(profile).toBeGreaterThan(100);
    await page.evaluate(() => window.__profile.apply_options({ visible: false }));
    expect((await colors())[2]).toBe(0);
  });
}
