/** Deterministic, axis-aligned raster analysis. No image leaves the client. */
import { detectIcons } from './icons.js';
import { recoverGraph } from './graph.js';
import { median } from './core.js';

function runs(mask, w, h, vertical, min) {
  const len = vertical ? h : w,
    rows = vertical ? w : h,
    out = [];
  for (let y = 0; y < rows; y++) {
    let start = -1;
    for (let x = 0; x <= len; x++) {
      if (x < len && mask[vertical ? x * w + y : y * w + x]) {
        if (start === -1) start = x;
        continue;
      }
      if (start < 0) continue;
      if (x - start >= min) {
        // Merge adjacent scan lines, but not parallel paths separated by white pixels.
        let prior;
        for (let j = out.length - 1; j >= 0 && j >= out.length - 32; j--) {
          const a = out[j];
          if (a.last === y - 1 && Math.abs(a.from - start) <= 5 && Math.abs(a.to - (x - 1)) <= 5) {
            prior = a;
            break;
          }
        }
        if (prior) {
          prior.from = Math.min(prior.from, start);
          prior.to = Math.max(prior.to, x - 1);
          prior.last = y;
        } else out.push({ from: start, to: x - 1, first: y, last: y });
        if (out.length > 1500) return [];
      }
      start = -1;
    }
  }
  const merged = [];
  for (const a of out.filter((a) => a.last - a.first <= 8).sort((a, b) => b.to - b.from - (a.to - a.from))) {
    const axis = (a.first + a.last) / 2;
    // Anti-aliasing at a crossing can split one row into two shorter fragments.
    const duplicate = merged.some(
      (b) => Math.abs(axis - b.axis) <= 3 && b.from <= a.from + 3 && b.to >= a.to - 3,
    );
    if (!duplicate) merged.push({ ...a, axis, vertical });
  }
  return merged;
}

function rectangles(horizontal, vertical, slack) {
  const boxes = [],
    sides = new Set();
  if (horizontal.length > 250 || vertical.length > 250) return { boxes, sides };
  const near = (p, q) => Math.abs(p - q) <= slack;
  for (const top of horizontal)
    for (const bot of horizontal) {
      if (bot.axis - top.axis < 16 || !near(top.from, bot.from) || !near(top.to, bot.to)) continue;
      const side = (x) =>
        vertical.find((v) => near(v.axis, x) && near(v.from, top.axis) && near(v.to, bot.axis));
      const left = side(top.from),
        right = side(top.to);
      if (!left || !right) continue;
      boxes.push({ bbox: [left.axis, top.axis, right.axis, bot.axis], shape: 'rectangle' });
      for (const line of [left, right, top, bot]) sides.add(line);
    }
  return { boxes, sides };
}

// Test for a short symmetric flare narrowing towards the end of a shaft.
// A perpendicular crossing alone has no sustained taper.
function headAt(line, end, ink) {
  const sign = end ? 1 : -1,
    x = end ? line.to : line.from,
    y = Math.round(line.axis);
  const widths = [];
  for (let i = 0; i < Math.min(28, (line.to - line.from) * 0.7); i++) {
    const a = x - sign * i;
    let left = 0,
      right = 0;
    if (ink(a, y)) {
      while (left < 16 && ink(a, y - left - 1)) left++;
      while (right < 16 && ink(a, y + right + 1)) right++;
    }
    widths.push([left, right]);
  }
  const thick = line.last - line.first + 1;
  for (let i = 3; i < widths.length - 2; i++) {
    const [l, r] = widths[i];
    if (l + r < thick + 2 || Math.min(l, r) < 2 || Math.abs(l - r) > 2 || l + r > i * 2 + 3) continue;
    const [l2, r2] = widths[i - 2];
    if (Math.min(l2, r2) < 1 || l2 + r2 > l + r + 1 || l2 + r2 < thick) continue;
    if (widths[i + 2][0] + widths[i + 2][1] > thick + 1) continue;
    if (widths[0][0] + widths[0][1] > l + r - 2) continue;
    const pt = (v) => (line.vertical ? [line.axis, v] : [v, line.axis]);
    return { tip: pt(x), base: pt(x - sign * i) };
  }
  return null;
}

// Bridge short, repeated gaps in coloured boundaries, not in connector paths.
// Accept only closed four-sided frames. A crossing with a frame is not a junction.
function colouredFrames(mask, w, h, scale) {
  function bridge(vertical) {
    const result = mask.slice(),
      stride = vertical ? w : 1;
    for (let row = 0; row < (vertical ? w : h); row++) {
      let previous = -Infinity;
      for (let i = vertical ? row : row * w, end = vertical ? w * h : (row + 1) * w; i < end; i += stride) {
        if (!mask[i]) continue;
        if (i - previous <= stride * 10 * scale)
          for (let j = previous + stride; j < i; j += stride) result[j] = 1;
        previous = i;
      }
    }
    return runs(result, w, h, vertical, Math.round(48 * scale));
  }
  return rectangles(bridge(false), bridge(true), 4 * scale).boxes;
}

export function rasterGeometry(pixels, icons = detectIcons(pixels)) {
  const { width: w, height: h, data } = pixels;
  const scale = Math.max(1, Math.min(3, (median(icons.map((i) => i.bbox[2] - i.bbox[0])) || 42) / 30));
  const mask = new Uint8Array(w * h),
    colour = icons.length ? new Uint8Array(w * h) : null;
  for (let i = 0; i < mask.length; i++) {
    const r = data[i * 4],
      g = data[i * 4 + 1],
      b = data[i * 4 + 2];
    if (data[i * 4 + 3] < 128) continue;
    const saturated = Math.max(r, g, b) - Math.min(r, g, b) > 88;
    if (saturated && colour) colour[i] = 1;
    if (r + g + b < 465 || saturated) mask[i] = 1;
  }
  for (const {
    bbox: [l, t, r, b],
  } of icons)
    for (let y = t; y < b; y++) mask.fill(0, y * w + l, y * w + r);
  const min = Math.max(14, Math.round(11 * scale));
  const horizontal = runs(mask, w, h, false, min),
    vertical = runs(mask, w, h, true, min);
  const { boxes, sides } = rectangles(horizontal, vertical, 3 * scale);
  if (colour) {
    for (const frame of colouredFrames(colour, w, h, scale)) {
      if (boxes.some((b) => b.bbox.every((v, i) => Math.abs(v - frame.bbox[i]) < 3 * scale))) continue;
      if (
        icons.some(
          (n) =>
            n.bbox[0] > frame.bbox[0] &&
            n.bbox[1] > frame.bbox[1] &&
            n.bbox[2] < frame.bbox[2] &&
            n.bbox[3] < frame.bbox[3],
        )
      )
        boxes.push(frame);
    }
  }
  const heads = [],
    lines = [],
    rules = [];
  const ink = (x, y) => x >= 0 && y >= 0 && x < w && y < h && mask[y * w + x];
  for (const row of [...horizontal, ...vertical]) {
    const { from, to, axis, vertical: v } = row;
    const points = v
      ? [
          [axis, from],
          [axis, to],
        ]
      : [
          [from, axis],
          [to, axis],
        ];
    rules.push(points);
    if (sides.has(row)) continue;
    lines.push({ points });
    for (const end of [false, true]) {
      const head = headAt(row, end, v ? (x, y) => ink(y, x) : ink);
      if (head) heads.push(head);
    }
  }
  // A chain of connectors can look like a rectangular frame once gaps are
  // filled. Reject it if a side runs through a recognised service tile.
  const filtered = boxes.filter(
    ({ bbox: [l, t, r, b] }) =>
      !icons.some(({ bbox: [x, y, u, v] }) => {
        if (u <= l || x >= r || v <= t || y >= b) return false;
        return x < l + 2 || u > r - 2 || y < t + 2 || v > b - 2;
      }),
  );
  return { boxes: [...icons, ...filtered], lines, heads, scale, rules, kind: 'raster' };
}

export function analyzeBitmap(canvas, words = [], options = {}) {
  const { width, height } = canvas;
  if (width < 15 || height < 15 || width * height > 12000000) return null;
  const pixels = canvas.getContext('2d').getImageData(0, 0, width, height);
  const icons = options.icons || detectIcons(pixels);
  if (!icons.length && (options.iconsOnly || !words.length)) return null;
  if (options.iconsOnly || width < 80 || height < 60) return { icons };
  const geometry = rasterGeometry(pixels, icons);
  const graph = recoverGraph({ ...geometry, words });
  if (!graph && !icons.length && !options.wantRules) return null;
  return { icons, graph, rules: geometry.rules };
}
