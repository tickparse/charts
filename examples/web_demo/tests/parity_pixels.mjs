import pixelmatch from "pixelmatch";
import { PNG } from "pngjs";

export function crop_png(source, x, y, width, height) {
  const output = new PNG({ width, height });
  PNG.bitblt(source, output, x, y, width, height, 0, 0);
  return output;
}

export function count_different(a, b) {
  if (a.width !== b.width || a.height !== b.height) throw new Error("parity images have different dimensions");
  return pixelmatch(a.data, b.data, new PNG({ width: a.width, height: a.height }).data, a.width, a.height, {
    threshold: 0,
    includeAA: true,
  });
}

// Rounded axis tags: Canvas2D computes analytic coverage, while 4x MSAA resolves in quarter steps.
// Chrome 161 on Windows moved these corner pixels from within 6 levels of each other to as far as 56
// apart. A few axis-strip pixels may differ by one sample (64). Every other pixel keeps `limit`.
export function edge_violations(a, b, pane_width, pane_height, limit) {
  if (a.width !== b.width || a.height !== b.height) throw new Error("parity images have different dimensions");
  const violations = [];
  let axis_pixels = 0;
  for (let i = 0; i < a.data.length; i += 4) {
    let delta = 0;
    for (let c = 0; c < 4; c += 1) delta = Math.max(delta, Math.abs(a.data[i + c] - b.data[i + c]));
    if (delta <= limit) continue;
    const x = (i / 4) % a.width;
    const y = Math.floor(i / 4 / a.width);
    if ((x >= pane_width || y >= pane_height) && delta <= 64) axis_pixels += 1;
    else violations.push(`${x},${y}: ${delta}`);
  }
  if (axis_pixels > 32) violations.push(`${axis_pixels} axis pixels over ${limit}`);
  return violations;
}

export function max_channel_delta(a, b) {
  if (a.width !== b.width || a.height !== b.height) throw new Error("parity images have different dimensions");
  let max_delta = 0;
  for (let i = 0; i < a.data.length; i += 1) {
    max_delta = Math.max(max_delta, Math.abs(a.data[i] - b.data[i]));
  }
  return max_delta;
}
