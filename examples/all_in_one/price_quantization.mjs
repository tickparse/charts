import { create_chart } from "@tickparse/charts";

const container = document.querySelector("#chart");
if (!(container instanceof HTMLElement)) throw new Error("missing #chart container");

const chart = await create_chart(container, { autoSize: true });

// 1. E-mini S&P 500 quarter-tick (0.25) with explicit half-to-even rounding.
const es = chart.add_series("candlestick", {
  price_format: {
    type: "price",
    precision: 2,
    min_move: 0.25,
    rounding: "half_to_even",
  },
});
es.set_data([
  { time: 1_700_000_000, open: 5000.0, high: 5001.25, low: 4999.75, close: 5000.5 },
  { time: 1_700_000_060, open: 5000.5, high: 5002.0, low: 5000.25, close: 5001.75 },
]);

// 2. US Treasury 1/32 & 1/64 fractional display (slash & CME quote styles, standard + complete).
const zb = chart.add_series("line", {
  price_scale_id: "left",
  price_format: {
    type: "fractional",
    denominator: 32,
    style: "quote",
    rounding: "half_away_from_zero",
  },
});
zb.set_data([
  { time: 1_700_000_000, value: 118.0 + 16 / 32 },
  { time: 1_700_000_060, value: 118.0 + 17 / 32 },
]);

const zn = chart.add_series("line", {
  price_scale_id: "left",
  price_format: {
    type: "fractional",
    denominator: 64,
    style: "quote",
    rounding: "half_away_from_zero",
  },
});
zn.set_data([
  { time: 1_700_000_000, value: 110.0 + 32 / 64 },
  { time: 1_700_000_060, value: 110.0 + 33 / 64 },
]);

// 3. Crypto satoshi-scale 8-decimal increment (0.00000001).
const btc = chart.add_series("line", {
  pane_index: 1,
  price_format: {
    type: "price",
    precision: 8,
    min_move: 0.00000001,
    rounding: "half_away_from_zero",
  },
});
btc.set_data([
  { time: 1_700_000_000, value: 0.00000001 },
  { time: 1_700_000_060, value: 0.00000003 },
]);

// 4. US Options price-dependent tick table ($0.05 below $3.00, $0.10 at/above $3.00).
const opt = chart.add_series("line", {
  pane_index: 2,
  price_format: {
    type: "price",
    precision: 2,
    tick_table: [
      { min_price: 0, min_move: 0.05, precision: 2 },
      { min_price: 3, min_move: 0.1, precision: 2 },
    ],
  },
});
opt.set_data([
  { time: 1_700_000_000, value: 2.95 },
  { time: 1_700_000_060, value: 3.1 },
]);

chart.time_scale().fit_content();

const zbLabel = zb.format_price_label(118.0 + 1 / 64);
const znLabel = zn.format_price_label(110.0 + 33 / 64);

console.info("quantization summary", {
  esHalfToEven: es.quantize_price(5000.125),
  esHalfUp: es.quantize_price(5000.125, "half_up"),
  esFormatted: es.price_formatter()(5000.125),
  zbLabel,
  zbParsed: zbLabel ? zb.parse_price(zbLabel.text) : null,
  znLabel,
  znParsed: znLabel ? zn.parse_price(znLabel.text) : null,
  btcHalfTick: btc.quantize_price(0.000000015),
  btcFormatted: btc.price_formatter()(0.000000015),
  optStepUp: opt.step_price(2.95, 2),
  optStepDown: opt.step_price(3.1, -2),
  optBoundaryTieEven: opt.quantize_price(2.975, "half_to_even"),
});
