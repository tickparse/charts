import { create_chart } from "@tickparse/charts";

const container = document.querySelector("#chart");
if (!(container instanceof HTMLElement)) throw new Error("missing #chart container");

const chart = await create_chart(container, { autoSize: true, time_zone: "America/New_York" });
const source = chart.add_series("candlestick", { visible: false });
const volume = chart.add_series("histogram", { visible: false });
const dailyTarget = chart.add_series("candlestick");
const dailyVolume = chart.add_series("histogram", { price_scale_id: "" });

const utc = (y, m, d, hh, mm) => Math.floor(Date.UTC(y, m - 1, d, hh, mm) / 1000);

// Host-resolved NYSE calendar across Spring DST transition (EST -> EDT) with pre-market,
// opening/closing auctions, regular hours, and post-market segments.
const boundaries = [
  { startTime: utc(2026, 3, 6, 9, 0), endTime: utc(2026, 3, 6, 14, 28), sessionId: 1, tradingDate: "2026-03-06", segment: "pre_market" },
  { startTime: utc(2026, 3, 6, 14, 28), endTime: utc(2026, 3, 6, 14, 30), sessionId: 1, tradingDate: "2026-03-06", segment: "auction" },
  { startTime: utc(2026, 3, 6, 14, 30), endTime: utc(2026, 3, 6, 21, 0), sessionId: 1, tradingDate: "2026-03-06", segment: "regular" },
  { startTime: utc(2026, 3, 6, 21, 0), endTime: utc(2026, 3, 6, 21, 5), sessionId: 1, tradingDate: "2026-03-06", segment: "auction" },
  { startTime: utc(2026, 3, 6, 21, 5), endTime: utc(2026, 3, 7, 1, 0), sessionId: 1, tradingDate: "2026-03-06", segment: "post_market" },
  { startTime: utc(2026, 3, 9, 8, 0), endTime: utc(2026, 3, 9, 13, 30), sessionId: 2, tradingDate: "2026-03-09", segment: "pre_market" },
  { startTime: utc(2026, 3, 9, 13, 30), endTime: utc(2026, 3, 9, 20, 0), sessionId: 2, tradingDate: "2026-03-09", segment: "regular" },
  { startTime: utc(2026, 3, 9, 20, 0), endTime: utc(2026, 3, 10, 0, 0), sessionId: 2, tradingDate: "2026-03-09", segment: "post_market" },
];

const rows = [
  { time: utc(2026, 3, 6, 13, 0), open: 99, high: 100, low: 98.5, close: 99.5, volume: 12 },
  { time: utc(2026, 3, 6, 14, 29), open: 99.5, high: 100, low: 99.5, close: 100, volume: 25 },
  { time: utc(2026, 3, 6, 14, 30), open: 100, high: 103, low: 99.8, close: 102, volume: 60 },
  { time: utc(2026, 3, 6, 20, 45), open: 102, high: 105, low: 101.5, close: 104.5, volume: 80 },
  { time: utc(2026, 3, 9, 13, 30), open: 106, high: 109, low: 105.5, close: 108, volume: 70 },
  { time: utc(2026, 3, 9, 19, 45), open: 108, high: 112, low: 107.5, close: 111, volume: 90 },
];

source.set_data(rows.map(({ volume: _v, ...bar }) => bar));
volume.set_data(rows.map(({ time, volume: value }) => ({ time, value })));

// Daily resampled series using RTH + auctions (excluding pre/post-market).
chart.configure_resampled_series(
  source,
  dailyTarget,
  {
    period: "day",
    boundaries,
    sessionFilter: { hours: "regular", includeAuctions: true },
    gapPolicy: "omit",
    partialBarPolicy: "include",
  },
  volume,
  dailyVolume,
);

// Calendar-aligned confirmed daily MTF SMA (zero lookahead: Friday closes before Monday opens).
const [dailyMtf] = chart.add_mtf_indicator(
  source,
  {
    mode: "calendar",
    period: "day",
    boundaries,
    sessionFilter: { hours: "regular", includeAuctions: false },
    partialBarPolicy: "confirmed_only",
  },
  "sma",
  1,
);

// Session-reset VWAP and periodic volume profiles consuming the exact same boundaries.
const profileSource = { kind: "candles", price_series: source.id, volume_series: volume.id };
const vwapBuckets = chart.periodic_vwap({
  source: profileSource,
  boundaries,
  resetPeriod: "day",
  sessionFilter: { hours: "extended", includeAuctions: false },
  bandMultiplier: 1.0,
});
const profiles = chart.periodic_volume_profiles(
  profileSource,
  boundaries,
  0.5,
  24,
  70,
  { hours: "regular", includeAuctions: false },
);

console.info("exchange sessions summary", {
  dailyBars: chart.resampled_bars(dailyTarget)?.map((b) => ({
    tradingDate: b.tradingDate,
    startTime: b.startTime,
    endTime: b.endTime,
    isPartial: b.isPartial,
    close: b.close,
    volume: b.volume,
  })),
  confirmedMtfBuckets: chart.mtf_indicator_bars(dailyMtf),
  weekendState: chart.classify_session_timestamp(source, boundaries, utc(2026, 3, 8, 15, 0)),
  openMissingState: chart.classify_session_timestamp(source, boundaries, utc(2026, 3, 6, 16, 0)),
  vwapSessions: vwapBuckets?.length ?? 0,
  profileSessions: profiles?.length ?? 0,
});
