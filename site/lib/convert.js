/**
 * pdf2llm convert — PDF ページを走査して Markdown を組み立てる。
 *
 * 環境依存の処理（PDF の読み込み・ページ描画・OCR・画像の取り出し）は
 * すべて env オブジェクト経由で受け取る。ブラウザでも Node でも同じコードが動く。
 *
 * env = {
 *   extractWords(page, {width, height}) : Promise<Word[]>
 *   renderPage(page, dpi)               : Promise<ImageLike>
 *   ocrImage(image, {lang, psm, dpi})   : Promise<string (TSV)>
 *   extractImages(page)                 : Promise<{canvas, boxes}[]> (省略可)
 *   hashImage(image)                    : Promise<string>        (省略可)
 *   progress(info) / warn(message)                               (省略可)
 * }
 */

import { layoutPage, ocrWordsFromTsv, parsePageRange } from './core.js';

import { parseDrawio, embeddedDiagrams, diagramMarkdown } from './drawio.js';

const TEXT_LAYER_MIN_CHARS = 20;

export async function convertDrawio(bytes, options, env) {
  const diagrams = await parseDrawio(new TextDecoder().decode(bytes), env.DOMParser);
  const selected = parsePageRange(options.pageRange, diagrams.length);
  if (!selected.length) throw new Error('指定範囲に図がありません');
  const pages = selected.map(page => {
    const diagram = diagrams[page - 1];
    return { page, source: 'drawio', markdown: diagramMarkdown(diagram), diagram, tables: [], images: [] };
  });
  return { pages, pageCount: diagrams.length, markdown: pages.map(p => p.markdown).join('\n\n') + '\n',
    stats: { textPages: 0, ocrPages: 0, tables: 0, ocrImages: 0, diagrams: pages.length } };
}

export function parseOptions(options = {}) {
  return {
    ocrMode: options.ocrMode || 'auto', // auto | always | never
    tables: options.tables !== false,
    images: options.images !== false,
    lang: options.lang || 'jpn+eng',
    dpi: options.dpi || 300,
    psm: options.psm || 3,
    minConf: options.minConf ?? 40,
    maxOcrImages: options.maxOcrImages ?? 40,
    ocrAllImages: !!options.ocrAllImages,
    pageRange: options.pageRange || null,
    cancelled: typeof options.cancelled === 'function' ? options.cancelled : null,
  };
}

// タグ付き PDF（AWS ホワイトペーパー等）の図の代替テキストは著者側の情報。
// リンク等の alt は図の説明ではないので取り込まない。
async function figureDescriptions(page) {
  const tree = await page.getStructTree?.();
  const texts = [];
  function visit(node) {
    if (node.role === 'Figure' && node.alt?.trim()) texts.push(node.alt.trim());
    node.children?.forEach(visit);
  }
  if (tree) visit(tree);
  return texts;
}

export async function convertPdf(pdfDoc, options, env) {
  const opts = parseOptions(options);
  const numPages = pdfDoc.numPages;
  const pageNumbers = parsePageRange(opts.pageRange, numPages);
  if (!pageNumbers.length) throw new Error('指定範囲にページがありません');
  const stats = { textPages: 0, ocrPages: 0, tables: 0, ocrImages: 0 };
  const mdPages = [];
  const jsonPages = [];
  const seenHashes = new Map(); // hash -> 最初にテキストを取れたページ番号
  const attempted = new Set(); // OCR を試した画像（写真など文字が無かったものも再試行しない）
  let ocrCount = 0;

  for (let i = 0; i < pageNumbers.length; i++) {
    if (opts.cancelled?.()) {
      const err = new Error('処理を中止しました');
      err.name = 'AbortError';
      throw err;
    }
    const pageNo = pageNumbers[i];
    env.progress?.({ stage: 'page-start', page: pageNo, index: i, total: pageNumbers.length });
    const page = await pdfDoc.getPage(pageNo);
    const { width: pw, height: ph } = page.getViewport({ scale: 1 });
    const figureAlt = await figureDescriptions(page).catch(e => {
      env.warn?.(`p.${pageNo}: 図の代替テキスト取得失敗 (${e.message})`);
      return [];
    });

    let words = await env.extractWords(page, { width: pw, height: ph });
    let source = 'text';
    const textLen = words.reduce((n, w) => n + w.text.length, 0);

    const wantOcr = opts.ocrMode === 'always' || (opts.ocrMode === 'auto' && textLen < TEXT_LAYER_MIN_CHARS);
    if (wantOcr && opts.ocrMode !== 'never') {
      try {
        env.progress?.({ stage: 'ocr-render', page: pageNo });
        const img = await env.renderPage(page, opts.dpi);
        env.progress?.({ stage: 'ocr-running', page: pageNo });
        const tsv = await env.ocrImage(img, { lang: opts.lang, psm: opts.psm, dpi: opts.dpi });
        const recognized = ocrWordsFromTsv(tsv, 72 / opts.dpi, opts.minConf);
        if (recognized.length || !words.length) {
          words = recognized;
          source = 'ocr';
        }
      } catch (e) {
        env.warn?.(`p.${pageNo}: OCR に失敗したためテキストレイヤーを使います (${e?.message || e})`);
      }
    }
    stats[source === 'ocr' ? 'ocrPages' : 'textPages']++;

    const layout = layoutPage(words, pw, ph, { tables: opts.tables, cjkGap: source === 'ocr' ? 0.65 : 0.45 });
    stats.tables += layout.tables.length;

    // --- 本文中の画像（図・グラフ・貼り込まれた帳票など）の OCR ---
    const imageBlocks = [];
    if (opts.ocrMode !== 'never' && opts.images && source === 'text' && typeof env.extractImages === 'function') {
      let list = [];
      try {
        list = await env.extractImages(page);
      } catch (e) {
        env.warn?.(`p.${pageNo}: 画像の取り出しに失敗しました (${e?.message || e})`);
      }
      for (const entry of list) {
        const im = entry.canvas || entry;
        const w = im.width, h = im.height;
        const boxes = entry.boxes || [];
        const block = { width: w, height: h, boxes };
        imageBlocks.push(block);
        if (w < 48 || h < 24) { block.skipped = 'small'; continue; }
        // 大きいというだけで図やスキャン本文を除外しない。領域内に本文がある場合のみ重複扱い。
        if (!opts.ocrAllImages && boxes.length && boxes.every(([l,t,r,b]) =>
          (r-l)*(b-t) > 0.5 * pw * ph && words.filter(v => v.x0 >= l && v.x1 <= r &&
            v.y0 >= t + (b-t)*0.15 && v.y1 <= b - (b-t)*0.15).length >= 20)) {
          block.skipped = 'too-large';
          continue;
        }
        let hash = '';
        try {
          hash = typeof env.hashImage === 'function' ? await env.hashImage(im) : `${w}x${h}`;
        } catch {
          hash = `${w}x${h}`;
        }
        if (attempted.has(hash)) {
          if (seenHashes.has(hash)) {
            block.duplicateOfPage = seenHashes.get(hash);
          }
          continue;
        }
        if (ocrCount >= opts.maxOcrImages) { block.skipped = 'limit'; continue; }
        attempted.add(hash);
        ocrCount++;
        stats.ocrImages++;
        let text = '';
        try {
          env.progress?.({ stage: 'image-ocr', page: pageNo, index: ocrCount });
          // 小さい図版は拡大してから OCR すると文字が読める
          const maxDim = Math.max(w, h);
          const upscale = maxDim < 1400 ? Math.max(1, Math.min(3, Math.round(1400 / maxDim))) : 1;
          const tsv = await env.ocrImage(im, { lang: opts.lang, psm: 6, dpi: 72, upscale });
          const w2 = ocrWordsFromTsv(tsv, 1 / upscale, opts.minConf);
          text = layoutPage(w2, w, h, { tables: false, cjkGap: 0.65 }).markdown;
        } catch (e) {
          env.warn?.(`p.${pageNo}: 画像の OCR に失敗しました (${e?.message || e})`);
        }
        if (text.replace(/\s/g, '').length < 5) continue; // 文字の無い画像（写真・図）は無視
        seenHashes.set(hash, pageNo);
        block.text = text;
      }
    }

    const chunks = [];
    if (layout.markdown) chunks.push(layout.markdown);
    for (const alt of figureAlt) chunks.push(`### 図の代替テキスト（PDF 原文）\n> ${alt.replace(/\s+/g, ' ')}`);
    const limited = imageBlocks.filter(b => b.skipped === 'limit').length;
    if (limited) chunks.push(`> 画像 OCR 上限により ${limited} 件を省略`);
    for (const b of imageBlocks) {
      if (b.text) {
        const head = `### 画像内テキスト (p.${pageNo}, ${b.width}x${b.height}px)`;
        const body = b.text
          .split('\n')
          .map((l) => (l.trim() ? `> ${l}` : '>'))
          .join('\n');
        chunks.push(head + '\n' + body);
      } else if (b.duplicateOfPage) {
        chunks.push(`### 画像 (p.${pageNo}) — p.${b.duplicateOfPage} と同じ画像のため省略`);
      } else if (b.skipped === 'too-large') {
        chunks.push(`### 画像 (p.${pageNo}, ${b.width}x${b.height}px) — 本文と重なる大画像のため OCR を省略`);
      }
    }

    const heading = `## ページ ${pageNo}${source === 'ocr' ? ' (画像から OCR)' : ''}`;
    const md = heading + '\n\n' + (chunks.length ? chunks.join('\n\n') : '_（テキストなし）_');
    mdPages.push(md);
    jsonPages.push({ page: pageNo, source, markdown: md, tables: layout.tables, images: imageBlocks, figureAlt });
    env.progress?.({ stage: 'page-done', page: pageNo, index: i, total: pageNumbers.length });
  }

  // ページ範囲を限定した場合、他ページの編集データを出さない。
  const diagrams = opts.pageRange ? [] : await embeddedDiagrams(pdfDoc, env);
  if (diagrams.length) {
    stats.diagrams = diagrams.length;
    mdPages.push('## 付録: 埋め込み図面（ページ対応未確定）', ...diagrams.map(diagramMarkdown));
  }
  return {
    diagrams,
    markdown: mdPages.join('\n\n') + '\n',
    pages: jsonPages,
    stats,
  };
}

/** 文書全体（ヘッダー付き）の Markdown を組み立てる。 */
export function buildDocument(name, fileLabel, result, meta = {}) {
  const s = result.stats;
  const lines = [
    `# ${name}`,
    '',
    `- 元ファイル: ${fileLabel}`,
  ];
  if (meta.pageCount) lines.push(`- ページ数: ${meta.pageCount}`);
  lines.push(`- テキスト抽出: ${s.textPages} ページ / OCR: ${s.ocrPages} ページ`);
  lines.push(`- 表: ${s.tables} 件 / 画像 OCR: ${s.ocrImages} 件`);
  if (s.diagrams) lines.push(`- draw.io: ${s.diagrams} 図`);
  lines.push('', '---', '', '');
  return lines.join('\n') + result.markdown;
}
