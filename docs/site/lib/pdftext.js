/**
 * pdf.js（ブラウザ版 / Node 版）から単語ボックスと画像オブジェクトを取り出す。
 *
 * pdf.js の TextItem は「単語」ではなく「テキストの塊」なので、
 * 文字数から座標を按分して語に分割する。座標は「ページ左上が原点・単位 pt」。
 */

import { walkGraphics, vectorGeometry } from './graphics.js';

export async function extractGeometry(page, pdfjs) {
  return vectorGeometry(await page.getOperatorList(), page.getViewport({ scale: 1 }).transform, pdfjs);
}

function isSpace(ch) {
  return ch === ' ' || ch === '\t' || ch === '\u3000' || ch === '\u00a0';
}

/** @returns {Promise<Array<{x0:number,y0:number,x1:number,y1:number,text:string}>>} */
export async function extractWords(page, pdfjs) {
  const viewport = page.getViewport({ scale: 1 });
  const tf = viewport.transform;
  const content = await page.getTextContent();
  const words = [];

  for (const item of content.items) {
    const str = item.str;
    if (typeof str !== 'string' || !str.trim()) continue;
    // viewport 変換を合成して、回転・平行移動込みの座標を得る
    const m = pdfjs.Util.transform(tf, item.transform);
    const font = `${content.styles?.[item.fontName]?.fontFamily || ''} ${item.fontName}`;
    const originX = m[4];
    const originY = m[5];
    const dirLen = Math.hypot(m[0], m[1]) || 1;
    const ux = m[0] / dirLen;
    const uy = m[1] / dirLen;
    const advance = (item.width || 0) / Math.max(1, str.length); // 1 文字あたりの送り幅
    const upX = m[2];
    const upY = m[3];
    const height = Math.hypot(upX, upY) || item.height || 10;
    const descent = 0.25 * height;

    let i = 0;
    while (i < str.length) {
      if (isSpace(str[i])) {
        i++;
        continue;
      }
      let j = i;
      while (j < str.length && !isSpace(str[j])) j++;
      const ax = originX + ux * advance * i;
      const ay = originY + uy * advance * i;
      const bx = originX + ux * advance * j;
      const by = originY + uy * advance * j;
      const xs = [ax, bx, ax + upX, bx + upX];
      const ys = [ay + descent, by + descent, ay + upY, by + upY];
      words.push({
        x0: Math.min(...xs),
        y0: Math.min(...ys),
        x1: Math.max(...xs),
        y1: Math.max(...ys),
        text: str.slice(i, j),
        fontSize: height,
        mono: /monospace|courier|consolas|menlo/i.test(font),
        bold: /bold|black|heavy/i.test(font),
      });
      i = j;
    }
  }
  return words;
}

/** ページをキャンバスに描画する（OCR 用のラスタライズ）。 */
export async function renderPageToCanvas(page, dpi, createCanvas) {
  const scale = dpi / 72;
  const viewport = page.getViewport({ scale });
  if (viewport.width * viewport.height > 40_000_000) throw new Error('描画サイズが大きすぎます。DPI を下げてください');
  const canvas = createCanvas(Math.ceil(viewport.width), Math.ceil(viewport.height));
  const ctx = canvas.getContext('2d');
  ctx.fillStyle = '#ffffff';
  ctx.fillRect(0, 0, canvas.width, canvas.height);
  await page.render({ canvasContext: ctx, viewport, canvas }).promise;
  return canvas;
}

function getPageObject(page, id, timeoutMs = 3000) {
  return new Promise((resolve) => {
    let done = false;
    const finish = (v) => {
      if (done) return;
      done = true;
      resolve(v ?? null);
    };
    try {
      const pool = id.startsWith('g_') ? page.commonObjs : page.objs;
      if (pool.has(id)) return finish(pool.get(id));
      const v = pool.get(id, finish);
      if (v !== null && v !== undefined) finish(v);
    } catch {
      finish(null);
    }
    setTimeout(() => finish(null), timeoutMs);
  });
}

/** 画素数ではなく PDF の単位正方形を表示座標へ変換。同じ画像の配置もすべて残す。 */
export function imagePlacements(ops, viewport, OPS, transform) {
  const placements = new Map();
  function add(key, [a, b, c, d, x, y]) {
    if (!placements.has(key)) placements.set(key, []);
    const xs = [x, x+a, x+c, x+a+c], ys = [y, y+b, y+d, y+b+d];
    const box = [Math.min(...xs), Math.min(...ys), Math.max(...xs), Math.max(...ys)];
    placements.get(key).push(box.map(n => Math.round(n * 10) / 10));
  }
  walkGraphics(ops, viewport, OPS, transform, (op, args, { matrix }) => {
    if (op === OPS.paintImageXObjectRepeat) {
      const [id, sx, sy, points] = args;
      for (let j = 0; j < points.length; j += 2) add(id, transform(matrix, [sx, 0, 0, sy, points[j], points[j+1]]));
    } else if (op === OPS.paintImageXObject || op === OPS.paintInlineImageXObject || op === OPS.paintJpegXObject) {
      add(args[0], matrix);
    }
  });
  return placements;
}

/**
 * ページに貼り込まれた画像を配置とともに取り出す。
 * 画像オブジェクトを解決させるため、先にページを 1 回描画する。
 */
export async function extractPageImages(page, pdfjs, renderCanvas) {
  const OPS = pdfjs.OPS;
  const ops = await page.getOperatorList();
  const placements = imagePlacements(ops, page.getViewport({ scale: 1 }).transform, OPS, pdfjs.Util.transform);
  if (!placements.size) return [];
  await renderCanvas(page, 96);
  const out = [];
  for (const [key, boxes] of placements) {
    const img = typeof key === 'string' ? await getPageObject(page, key) : key;
    if (img) out.push({ img, boxes });
  }
  return out;
}
