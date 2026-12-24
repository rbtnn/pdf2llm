/** Pool the contrast of white strokes against a coloured tile, independent of its resolution. */
const SIDE = 12;
export function describeTile({ data, width }, [l, t, r, b]) {
  const w = r - l,
    h = b - t;
  if (w < 15 || h < 15) return null;
  const cells = new Float32Array(SIDE * SIDE),
    counts = new Uint32Array(cells.length);
  let background = 0,
    red = 0,
    green = 0,
    blue = 0;
  for (let y = t; y < b; y++)
    for (let x = l; x < r; x++) {
      const pos = (y * width + x) * 4;
      if (data[pos + 3] < 192) continue;
      const R = data[pos],
        G = data[pos + 1],
        B = data[pos + 2];
      const chroma = Math.max(R, G, B) - Math.min(R, G, B);
      if (chroma > 50) {
        red += R;
        green += G;
        blue += B;
        background++;
      }
      const cell = Math.floor(((y - t + 0.5) * SIDE) / h) * SIDE + Math.floor(((x - l + 0.5) * SIDE) / w);
      cells[cell] += Math.max(0, 1 - chroma / 155) * Math.min(1, Math.min(R, G, B) / 180);
      counts[cell]++;
    }
  if (background < w * h * 0.5) return null;
  let mean = 0;
  for (let i = 0; i < cells.length; i++) {
    cells[i] /= counts[i] || 1;
    mean += cells[i];
  }
  mean /= cells.length;
  let norm = 0;
  for (let i = 0; i < cells.length; i++) {
    cells[i] -= mean;
    norm += cells[i] ** 2;
  }
  if (norm < 0.14) return null;
  const rgb = [red, green, blue].map((v) => Math.round(v / background));
  const divisor = Math.sqrt(norm);
  // Signed 8-bit descriptor; no source image or thumbnail is shipped.
  return { rgb, vector: Int8Array.from(cells, (v) => Math.round((127 * v) / divisor)) };
}

/** Find coherent, near-square colour fields. Separating hues avoids merging an arrow into an icon. */
export function colourTiles({ data, width: w, height: h }) {
  const ids = new Uint8Array(w * h),
    queue = new Uint32Array(w * h);
  for (let i = 0; i < ids.length; i++) {
    const r = data[4 * i],
      g = data[4 * i + 1],
      b = data[4 * i + 2];
    if (data[4 * i + 3] < 180 || Math.max(r, g, b) - Math.min(r, g, b) < 60) continue;
    ids[i] = r > g && r > b ? (g > b + 40 ? 1 : 2) : g > b ? 3 : b > r && g > r + 70 ? 4 : 5;
  }
  // A connector of the same colour can touch the tile. Cut thin bridges before
  // flood fill, retaining the untouched pixels for the actual comparison.
  const original = ids.slice();
  for (let y = 0; y < h; y++)
    for (let x = 0; x < w; x++) {
      const p = y * w + x,
        id = ids[p];
      if (!id) continue;
      let across = 0,
        down = 0;
      for (let k = -5; k <= 5; k++) {
        if (x + k >= 0 && x + k < w && original[p + k] === id) across++;
        if (original[p + k * w] === id) down++;
      }
      if (across < 5 || down < 5) ids[p] = 0;
    }
  const result = [];
  for (let i = 0; i < ids.length; i++) {
    const id = ids[i];
    if (!id) continue;
    let l = w,
      r = 0,
      t = h,
      b = 0,
      k = 0,
      n = 1;
    queue[0] = i;
    ids[i] = 0;
    while (k < n) {
      const p = queue[k++],
        x = p % w,
        y = (p / w) | 0;
      if (x < l) l = x;
      if (x > r) r = x;
      if (y < t) t = y;
      if (y > b) b = y;
      for (const j of [x ? p - 1 : -1, x < w - 1 ? p + 1 : -1, p - w, p + w]) {
        if (ids[j] === id) {
          ids[j] = 0;
          queue[n++] = j;
        }
      }
    }
    if (n < 100) continue;
    const xs = new Uint32Array(r - l + 1),
      ys = new Uint32Array(b - t + 1);
    for (let j = 0; j < n; j++) {
      xs[(queue[j] % w) - l]++;
      ys[Math.floor(queue[j] / w) - t]++;
    }
    const cutoff = Math.min(r - l + 1, b - t + 1) * 0.35;
    const loX = xs.findIndex((v) => v >= cutoff),
      loY = ys.findIndex((v) => v >= cutoff);
    if (loX < 0 || loY < 0) continue;
    r = l + xs.findLastIndex((v) => v >= cutoff);
    b = t + ys.findLastIndex((v) => v >= cutoff);
    l += loX;
    t += loY;
    const dx = r - l + 1,
      dy = b - t + 1;
    if (dx < 15 || dy < 15 || Math.abs(dx - dy) > Math.max(2, dx * 0.09) || n < 0.46 * dx * dy) continue;
    result.push([l, t, r + 1, b + 1]);
    if (result.length >= 400) break;
  }
  return result;
}
