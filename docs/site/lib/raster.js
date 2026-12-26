/**
 * 画像まわりの小道具（ブラウザ / Node 共用）。
 * canvas の生成だけは環境ごとの createCanvas を渡してもらう。
 */

// pdf.js の ImageKind
const GRAYSCALE_1BPP = 1;
const RGB_24BPP = 2;
const RGBA_32BPP = 3;

function toRgba(data, width, height, kind) {
  const n = width * height;
  const out = new Uint8ClampedArray(n * 4);
  if (kind === RGBA_32BPP) {
    out.set(data.subarray ? data.subarray(0, n * 4) : data);
    return out;
  }
  if (kind === RGB_24BPP) {
    for (let i = 0; i < n; i++) {
      out[i * 4] = data[i * 3];
      out[i * 4 + 1] = data[i * 3 + 1];
      out[i * 4 + 2] = data[i * 3 + 2];
      out[i * 4 + 3] = 255;
    }
    return out;
  }
  if (kind === GRAYSCALE_1BPP) {
    for (let i = 0; i < n; i++) {
      const byte = data[i >> 3];
      const bit = (byte >> (7 - (i & 7))) & 1;
      const v = bit ? 255 : 0;
      out[i * 4] = v;
      out[i * 4 + 1] = v;
      out[i * 4 + 2] = v;
      out[i * 4 + 3] = 255;
    }
    return out;
  }
  return null;
}

function isDrawable(v) {
  if (!v) return false;
  if (typeof ImageBitmap !== 'undefined' && v instanceof ImageBitmap) return true;
  if (typeof HTMLImageElement !== 'undefined' && v instanceof HTMLImageElement) return true;
  if (typeof HTMLCanvasElement !== 'undefined' && v instanceof HTMLCanvasElement) return true;
  if (typeof OffscreenCanvas !== 'undefined' && v instanceof OffscreenCanvas) return true;
  // 別 Realm の ImageBitmap など（ instanceof が効かないことがある ）
  return typeof v.close === 'function' && typeof v.width === 'number';
}

/**
 * pdf.js が返す画像オブジェクトをキャンバスに変換する。
 *
 * ブラウザでは { bitmap: ImageBitmap } 、Node では { data, kind, width, height } の
 * 生ビットマップになる。どちらも扱う。失敗したら null。
 */
export function canvasFromPdfImage(img, createCanvas) {
  if (!img) return null;
  if (typeof img.getContext === 'function') return img;
  const src = img.bitmap && img.bitmap.width ? img.bitmap : img;
  const w = src.width || img.width;
  const h = src.height || img.height;
  if (!w || !h) return null;

  const canvas = createCanvas(w, h);
  const ctx = canvas.getContext('2d');
  ctx.fillStyle = '#ffffff';
  ctx.fillRect(0, 0, w, h);

  if (isDrawable(src)) {
    try {
      ctx.drawImage(src, 0, 0, w, h);
      return canvas;
    } catch {
      /* 生データ扱いへフォールバック */
    }
  }
  if (src.data && src.kind !== undefined) {
    const rgba = toRgba(src.data, w, h, src.kind);
    if (rgba) {
      const imageData = ctx.createImageData(w, h);
      imageData.data.set(rgba);
      ctx.putImageData(imageData, 0, 0);
      return canvas;
    }
  }
  return null;
}

/** 画像の内容ハッシュ（縮小してピクセルを比較するので、同じ図版の再利用を検出できる）。 */
export function hashCanvas(canvas, createCanvas) {
  const size = 16;
  const small = createCanvas(size, size);
  const ctx = small.getContext('2d');
  ctx.fillStyle = '#ffffff';
  ctx.fillRect(0, 0, size, size);
  try {
    ctx.drawImage(canvas, 0, 0, size, size);
  } catch {
    return `${canvas.width}x${canvas.height}`;
  }
  const data = ctx.getImageData(0, 0, size, size).data;
  let h1 = 0x811c9dc5;
  let h2 = 0x1000193;
  for (let i = 0; i < data.length; i++) {
    h1 = (Math.imul(h1 ^ data[i], 0x01000193) >>> 0);
    h2 = (Math.imul(h2 + data[i] + i, 0x85ebca6b) >>> 0);
  }
  return `${canvas.width}x${canvas.height}-${h1.toString(36)}-${h2.toString(36)}`;
}

/** OCR しやすいように画像を拡大する（小さい図版は 2〜3 倍にすると精度が上がる）。 */
export function resizeCanvas(canvas, factor, createCanvas, pad = 16) {
  const w = Math.round(canvas.width * factor);
  const h = Math.round(canvas.height * factor);
  const out = createCanvas(w + pad * 2, h + pad * 2);
  const ctx = out.getContext('2d');
  ctx.fillStyle = '#ffffff';
  ctx.fillRect(0, 0, out.width, out.height);
  ctx.imageSmoothingEnabled = true;
  ctx.imageSmoothingQuality = 'high';
  ctx.drawImage(canvas, pad, pad, w, h);
  return out;
}
