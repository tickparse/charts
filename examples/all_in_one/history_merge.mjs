import { create_chart } from "@tickparse/charts";

const container = document.querySelector("#chart");
if (!(container instanceof HTMLElement)) throw new Error("missing #chart container");

const chart = await create_chart(container, { autoSize: true });
const candles = chart.add_series("candlestick");

const step = 60;
const start = 1_700_000_000;
const initial = Array.from({ length: 200 }, (_, i) => {
  const open = 100 + Math.sin(i * 0.08) * 5;
  return {
    time: start + (i + 100) * step,
    open,
    high: open + 1.5,
    low: open - 1.5,
    close: open + 0.4,
  };
});
candles.set_data(initial);

// Prepend older history via typed columns (zero per-row JS objects, single timeline reindex).
const prependCount = 100;
const times = new Float64Array(prependCount);
const open = new Float64Array(prependCount);
const high = new Float64Array(prependCount);
const low = new Float64Array(prependCount);
const close = new Float64Array(prependCount);
for (let i = 0; i < prependCount; i++) {
  times[i] = start + i * step;
  open[i] = 98 + Math.cos(i * 0.08) * 3;
  high[i] = open[i] + 1.2;
  low[i] = open[i] - 1.2;
  close[i] = open[i] + 0.3;
}
const prependResult = candles.merge_history_typed({ times, open, high, low, close });

// Replace a half-open [from, to) window with an interior correction + explicit whitespace row,
// deleting any other existing timestamps inside [from, to).
const replaceResult = candles.merge_history(
  [
    { time: start + 150 * step, open: 105, high: 108, low: 103, close: 107 },
    { time: start + 151 * step }, // explicit whitespace slot
  ],
  { replace_range: { start: start + 150 * step, end: start + 155 * step } },
);

console.info("history merge summary", { prependResult, replaceResult });
