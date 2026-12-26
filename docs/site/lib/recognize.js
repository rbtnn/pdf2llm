import { ocrWordsFromTsv } from './core.js';

/** Contrast-stretch the middle 98% of image intensities for a second OCR attempt. */
function stretch(canvas) {
  const { width, height } = canvas;
  if (!canvas.getContext || width * height > 12_000_000) return null;
  const ctx = canvas.getContext('2d');
  const pixels = ctx.getImageData(0, 0, width, height),
    a = pixels.data;
  const hist = new Uint32Array(256);
  for (let i = 0; i < a.length; i += 4) {
    a[i] = (77 * a[i] + 150 * a[i + 1] + 29 * a[i + 2]) >> 8;
    hist[a[i]]++;
  }
  function percentile(fraction) {
    let n = width * height * fraction;
    for (let i = 0; i < 256; i++) if ((n -= hist[i]) <= 0) return i;
    return 255;
  }
  const lo = percentile(0.01),
    hi = percentile(0.99),
    invert = percentile(0.5) < 120;
  if (hi - lo < 5) return null;
  for (let i = 0; i < a.length; i += 4) {
    const v = ((a[i] - lo) * 255) / (hi - lo);
    a[i] = a[i + 1] = a[i + 2] = invert ? 255 - v : v;
  }
  // The original canvas remains intact for colour recognition and later re-use.
  const out = canvas.ownerDocument
    ? canvas.ownerDocument.createElement('canvas')
    : new canvas.constructor(width, height);
  out.width = width;
  out.height = height;
  out.getContext('2d').putImageData(pixels, 0, 0);
  return out;
}

export async function recognize(canvas, env, opts, { dpi, psm, upscale = 1, scale = 1 }) {
  async function run(image, mode) {
    const data = await env.ocrImage(image, { lang: opts.lang, psm: mode, dpi, upscale });
    const words = ocrWordsFromTsv(data, scale / upscale, opts.minConf);
    if (upscale > 1)
      for (const w of words) {
        // resizeCanvas adds 16 px of white padding on every side.
        for (const key of ['x0', 'y0', 'x1', 'y1']) w[key] -= (16 * scale) / upscale;
      }
    return words;
  }
  let words = await run(canvas, psm),
    retry = false;
  if (!words.length && !opts.cancelled?.()) {
    const enhanced = stretch(canvas);
    if (enhanced) {
      retry = true;
      words = await run(enhanced, 11);
    }
  }
  const confidence = words.length
    ? Math.round(words.reduce((s, w) => s + w.confidence, 0) / words.length)
    : null;
  return { words, quality: { confidence, wordCount: words.length, retry } };
}
