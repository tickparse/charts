import { create_chart } from "@tickparse/charts";

const container = document.querySelector("#chart");
if (!(container instanceof HTMLElement)) throw new Error("missing #chart container");

const chart = await create_chart(container, { autoSize: true });
const candles = chart.add_series("candlestick", { max_points: 500 });
const volume = chart.add_series("histogram", { price_scale_id: "" });

// Couple OHLC price and volume so retention eviction keeps both timelines aligned.
chart.set_series_volume_source(candles, volume);
const ema = chart.add_ema(candles, 20);
const volStudy = chart.add_volume(candles, 20, volume);
const vp = chart.add_volume_profile(candles, volume, { rows: 24 });

// Observe coherent commits: every callback sees the final price, volume, studies, and revision.
chart.subscribe_data_committed((commit) => {
  console.info("coherent commit", {
    revision: commit.revision,
    reindexCount: commit.reindex_count,
    series: commit.series.map((s) => ({
      id: s.series_id,
      total: s.total_rows,
      evicted: s.evicted,
      evictedRange: [s.evicted_start_time, s.evicted_end_time],
      retainedRange: [s.retained_start_time, s.retained_end_time],
    })),
    emaLast: ema.last_value_data(true)?.value ?? null,
    volumeMaLast: volStudy[1]?.last_value_data(true)?.value ?? null,
    profileVolume: vp.snapshot().total_volume,
  });
});

const step = 60;
const start = 1_700_000_000;
const count = 480;
const priceRows = Array.from({ length: count }, (_, i) => {
  const open = 100 + Math.sin(i * 0.06) * 6;
  return {
    time: start + (i + 100) * step,
    open,
    high: open + 1.5,
    low: open - 1.5,
    close: open + 0.4,
  };
});
const volumeRows = priceRows.map((bar, i) => ({
  time: bar.time,
  value: 100 + (i % 50) * 10,
}));

// Single atomic multi-series commit: validates all patches upfront, updates both series together,
// recomputes EMA, Volume study, and Volume Profile once, and publishes one data_revision().
chart.commit_data([
  { series: candles, mode: "replace", data: priceRows },
  { series: volume, mode: "replace", data: volumeRows },
]);

// Joint historical prepend that crosses max_points=500: evicts oldest rows on both coupled series
// and reports exact eviction bounds so a host cache can reconcile cleanly.
const prependCount = 60;
const olderPrices = Array.from({ length: prependCount }, (_, i) => ({
  time: start + (40 + i) * step,
  open: 97,
  high: 99,
  low: 96,
  close: 98,
}));
const olderVolumes = olderPrices.map((bar) => ({ time: bar.time, value: 120 }));

const result = chart.commit_data([
  { series: candles, mode: "merge", data: olderPrices },
  { series: volume, mode: "merge", data: olderVolumes },
]);
console.info("prepend commit revision", result.revision, candles.last_eviction());
