import { analyzeBitmap } from './bitmap-diagram.js';
import { recoverGraph } from './graph.js';
import { captionFor, structurePage } from './layout.js';
import { recognize } from './recognize.js';

export function checkCancelled(opts) {
  if (!opts.cancelled?.()) return;
  const err = new Error('処理を中止しました');
  err.name = 'AbortError';
  throw err;
}

export function projectIcon(icon, width, height, [l, t, r, b]) {
  return {
    ...icon,
    bbox: icon.bbox.map((v, i) => (i % 2 ? t + (v * (b - t)) / height : l + (v * (r - l)) / width)),
  };
}

export function pageRaster(canvas, words, dpi, opts) {
  const s = dpi / 72;
  const pixels = words.map((w) => ({ ...w, x0: w.x0 * s, x1: w.x1 * s, y0: w.y0 * s, y1: w.y1 * s }));
  const result = analyzeBitmap(canvas, pixels, { wantRules: opts.tables });
  const rules = result?.rules?.map((pair) => pair.map((p) => p.map((x) => x / s))) || [];
  const graph = result?.graph;
  if (graph) graph.viewport = [canvas.width, canvas.height];
  return { rules, graph };
}

// Share OCR preprocessing between embedded figures and standalone images.
export function recognizePicture(im, matches, env, opts, psm = 6) {
  const w = im.width, h = im.height;
  const diagram = matches.length >= 2;
  const upscale = Math.max(1, Math.min(3, Math.round((diagram ? 2000 : 1400) / Math.max(w, h))));
  let target = im;
  if (diagram) {
    // Mask recognised pictograms only on the copy used for OCR.
    target = im.ownerDocument ? im.ownerDocument.createElement('canvas') : new im.constructor(w, h);
    target.width = w;
    target.height = h;
    const ctx = target.getContext('2d');
    ctx.drawImage(im, 0, 0);
    ctx.fillStyle = '#fff';
    for (const { bbox: [l, t, r, b] } of matches) ctx.fillRect(l, t, r - l, b - t);
  }
  return recognize(target, env, opts, { dpi: 72, psm: diagram ? 11 : psm, upscale });
}

/** OCR budget counts distinct images. A repeated icon may have many separate placements. */
export async function illustrations(page, pageNo, words, width, height, env, opts, cache, stats, warn) {
  const blocks = [],
    graphs = [],
    icons = [];
  const entries = await env.extractImages(page);
  for (const entry of entries) {
    checkCancelled(opts);
    const im = entry.canvas || entry,
      w = im.width,
      h = im.height,
      boxes = entry.boxes || [];
    const block = { width: w, height: h, boxes };
    blocks.push(block);
    if (boxes.length === 1) block.caption = captionFor(words, boxes[0]);
    if (w * h > 12000000) warn(`大画像 ${w}×${h} は図形解析の対象外です`);
    const smallTile =
      Math.min(w, h) >= 15 &&
      Math.max(w, h) / Math.min(w, h) < 1.15 &&
      (Math.max(w, h) < 150 || boxes.every(([l, t, r, b]) => Math.max(r - l, b - t) < 120));
    if (smallTile && opts.diagrams) {
      const detected = analyzeBitmap(im, [], { iconsOnly: true })?.icons || [];
      if (detected.length === 1 && detected[0].bbox[2] - detected[0].bbox[0] > w * 0.62) {
        block.icon = detected[0];
        for (const box of boxes) icons.push(projectIcon(block.icon, w, h, box));
        continue;
      }
    }
    if (w < 48 || h < 24) {
      block.skipped = 'small';
      continue;
    }
    if (
      !opts.ocrAllImages &&
      boxes.length &&
      boxes.every(
        ([l, t, r, b]) =>
          (r - l) * (b - t) > 0.5 * width * height &&
          words.filter(
            (v) => v.x0 >= l && v.x1 <= r && v.y0 >= t + (b - t) * 0.15 && v.y1 <= b - (b - t) * 0.15,
          ).length >= 20,
      )
    ) {
      block.skipped = 'too-large';
      continue;
    }
    let hash;
    try {
      hash = await env.hashImage?.(im);
    } catch {
      /* A failed hash must not hide a same-size image. */
    }
    if (hash && cache.has(hash)) {
      block.duplicateOfPage = cache.get(hash);
      continue;
    }
    if (stats.ocrImages >= opts.maxOcrImages) {
      block.skipped = 'limit';
      continue;
    }
    stats.ocrImages++;
    env.progress?.({ stage: 'image-ocr', page: pageNo, index: stats.ocrImages });
    const matches =
      opts.diagrams && im.getContext ? analyzeBitmap(im, [], { iconsOnly: true })?.icons || [] : [];
    let labels = [];
    try {
      const result = await recognizePicture(im, matches, env, opts);
      labels = result.words;
      block.ocr = result.quality;
      if (hash) cache.set(hash, pageNo);
    } catch (e) {
      warn(`画像 OCR 失敗: ${e.message}`);
    }
    let raster;
    if (opts.diagrams || opts.tables) {
      try {
        raster = analyzeBitmap(im, labels, { wantRules: opts.tables, icons: matches });
      } catch (e) {
        warn(`画像の図形解析失敗: ${e.message}`);
      }
    }
    if (opts.diagrams && raster?.graph) {
      const graph = raster.graph;
      graph.viewport = [w, h];
      graph.imageIndex = blocks.length - 1;
      graph.name = block.caption || `画像 ${blocks.length} の図`;
      graphs.push(graph);
    }
    if (labels.length) {
      const layout = structurePage(labels, w, h, { tables: false, cjkGap: 0.65 });
      block.text = layout.markdown;
      if (opts.tables && raster?.rules?.length && !raster.graph) {
        const tabular = structurePage(labels, w, h, { tables: true, rules: raster.rules, cjkGap: 0.65 });
        if (tabular.tables.some((t) => t.source === 'rules')) {
          block.tables = tabular.tables;
          block.text = tabular.markdown;
          stats.tables += tabular.tables.length;
        }
      }
    }
  }
  return { blocks, graphs, icons };
}

export async function vectorDiagram(page, width, height, words, geom, icons, env, opts) {
  // Sample rendered vector service tiles as well as separate image objects. Restrict
  // this expensive pass to pages with square paths resembling service icons.
  const squares = geom.boxes.filter(
    ({ bbox: [l, t, r, b] }) => r - l >= 12 && r - l <= 120 && Math.abs(r - l - b + t) < 2,
  );
  if (
    opts.images &&
    env.renderPage &&
    squares.length &&
    squares.length < 250 &&
    width * height < 3000000 &&
    (geom.lines.length || geom.heads.length || words.some((w) => /AWS|Amazon/.test(w.text)))
  ) {
    const canvas = await env.renderPage(page, 144);
    const detected = analyzeBitmap(canvas, [], { iconsOnly: true })?.icons || [];
    for (const icon of detected) {
      const projected = projectIcon(icon, canvas.width, canvas.height, [0, 0, width, height]);
      if (squares.some((s) => s.bbox.every((x, i) => Math.abs(x - projected.bbox[i]) < 4)))
        icons.push(projected);
    }
  }
  const graph = recoverGraph({ ...geom, boxes: [...icons, ...geom.boxes], words });
  if (graph) graph.viewport = [width, height];
  return graph;
}
