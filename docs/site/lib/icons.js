import index from './icon-index.js';
import { colourTiles, describeTile } from './icon-features.js';

const catalog = index.map(([name, rgb, b64]) => ({
  name,
  rgb,
  vector: Int8Array.from(atob(b64), (c) => c.charCodeAt(0)),
}));

export function rankTile(d) {
  if (!d) return [];
  const best = new Map();
  for (const ref of catalog) {
    const dr = d.rgb[0] - ref.rgb[0],
      dg = d.rgb[1] - ref.rgb[1],
      db = d.rgb[2] - ref.rgb[2];
    // Some previous editions used a different category colour for the same glyph.
    const changedColour = dr * dr + dg * dg + db * db > 100 ** 2;
    let dot = 0,
      a = 0,
      b = 0;
    for (let i = 0; i < ref.vector.length; i++) {
      const x = ref.vector[i],
        y = d.vector[i];
      dot += x * y;
      a += x * x;
      b += y * y;
    }
    const score = dot / Math.sqrt(a * b) - (changedColour ? 0.04 : 0);
    if (score > (best.get(ref.name) || 0)) best.set(ref.name, score);
  }
  return [...best].sort((a, b) => b[1] - a[1]).slice(0, 2);
}

export function detectIcons(pixels) {
  const icons = [];
  for (const bbox of colourTiles(pixels)) {
    const best = rankTile(describeTile(pixels, bbox));
    let [first, second] = best;
    // One edge pixel changes the descriptor substantially on a small resampled tile.
    // Allow a one-pixel inset; require the same separation from the best runner-up.
    // JPEG colour bleeding can add a pixel on two sides. Retry a weaker
    // first pass only when it already separates the top two candidates.
    const retry = first && (first[1] > 0.63 || (first[1] > 0.55 && first[1] - (second?.[1] || 0) > 0.15));
    if (retry && first[1] < 0.88 && bbox[2] - bbox[0] < 100) {
      const candidates = new Map(best);
      for (let mask = 1; mask < 16; mask++) {
        const crop = bbox.map((v, i) => v + ((mask >> i) & 1) * (i < 2 ? 1 : -1));
        for (const [name, score] of rankTile(describeTile(pixels, crop))) {
          if (score > (candidates.get(name) || 0)) candidates.set(name, score);
        }
      }
      [first, second] = [...candidates].sort((a, b) => b[1] - a[1]);
    }
    // A tie between two services is not evidence for either one.
    if (!first || first[1] < 0.82 || first[1] - (second?.[1] || 0) < 0.055) continue;
    icons.push({ bbox, service: first[0], similarity: +first[1].toFixed(3), evidence: 'tile-match' });
  }
  return icons;
}
