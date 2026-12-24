/** Shared browser / Node conversion pipeline. Keep native, OCR and inferred evidence separate. */
import { parsePageRange } from './core.js';
import { parseDrawio, embeddedDiagrams, diagramMarkdown, drawioSource } from './drawio.js';
import { structurePage, removeRepeatedMargins } from './layout.js';
import { recognize } from './recognize.js';
import { checkCancelled, illustrations, pageRaster, vectorDiagram } from './analyze.js';

function statsForDocument() {
  return {
    textPages: 0,
    ocrPages: 0,
    tables: 0,
    ocrImages: 0,
    diagrams: 0,
    inferredDiagrams: 0,
    warnings: 0,
  };
}

export async function convertDrawio(bytes, options, env) {
  const diagrams = await parseDrawio(await drawioSource(bytes, env.DOMParser), env.DOMParser);
  const selected = parsePageRange(options.pageRange, diagrams.length);
  if (!selected.length) throw new Error('指定範囲に図がありません');
  const pages = selected.map((page) => {
    const diagram = diagrams[page - 1];
    return { page, source: 'drawio', markdown: diagramMarkdown(diagram), diagram, tables: [], images: [] };
  });
  return {
    pages,
    pageCount: diagrams.length,
    markdown: pages.map((p) => p.markdown).join('\n\n') + '\n',
    stats: { ...statsForDocument(), diagrams: pages.length },
  };
}

export function parseOptions(options = {}) {
  return {
    ocrMode: options.ocrMode || 'auto',
    tables: options.tables !== false,
    images: options.images !== false,
    diagrams: options.diagrams !== false,
    removeMargins: !!options.removeMargins,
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

const quote = (text) =>
  text
    .split('\n')
    .map((line) => (line.trim() ? `> ${line}` : '>'))
    .join('\n');
function pageMarkdown(p) {
  const chunks = p.blocks
    .filter((b) => !b.omitted)
    .map((b) => b.markdown)
    .filter(Boolean);
  if (p.nativeText) chunks.push('### 元のテキストレイヤー（照合用）\n' + quote(p.nativeText));
  for (const alt of p.figureAlt) chunks.push(`### 図の代替テキスト（PDF 原文）\n${quote(alt)}`);
  const limited = p.images.filter((b) => b.skipped === 'limit').length;
  if (limited) chunks.push(`> 画像 OCR 上限により ${limited} 件を省略`);
  for (const b of p.images) {
    if (b.text) {
      const title = b.caption ? `: ${b.caption}` : '';
      chunks.push(`### 画像内テキスト (p.${p.page}, ${b.width}x${b.height}px)${title}\n${quote(b.text)}`);
    } else if (b.duplicateOfPage) {
      chunks.push(`### 画像 (p.${p.page}) — p.${b.duplicateOfPage} と同じ画像のため省略`);
    } else if (b.skipped === 'too-large') {
      chunks.push(`### 画像 (p.${p.page}) — 本文と重なる大画像のため OCR を省略`);
    }
  }
  for (const graph of p.graphs) chunks.push(diagramMarkdown(graph));
  const heading = `## ページ ${p.page}${p.source === 'ocr' ? ' (画像から OCR)' : ''}`;
  return heading + '\n\n' + (chunks.join('\n\n') || '_（テキストなし）_');
}

async function convertPage(page, pageNo, opts, env, cache, stats) {
  const { width, height } = page.getViewport({ scale: 1 });
  const warnings = [],
    graphs = [];
  function warn(message) {
    warnings.push(message);
    stats.warnings++;
    env.warn?.(`p.${pageNo}: ${message}`);
  }
  const figureAlt = await figureDescriptions(page).catch((e) => {
    warn(`図の代替テキスト取得失敗: ${e.message}`);
    return [];
  });
  let geometry = { boxes: [], heads: [], lines: [], rules: [] };
  if (opts.tables || opts.diagrams) {
    try {
      if (env.geometry) geometry = await env.geometry(page);
      if (geometry.truncated) warn('描画命令の上限に達したため一部の図形を省略');
    } catch (e) {
      warn(`図形解析失敗: ${e.message}`);
    }
  }
  let words;
  try {
    words = await env.extractWords(page, { width, height });
  } catch (e) {
    if (opts.ocrMode === 'never') throw e;
    words = [];
    warn(`テキスト取得失敗、OCR を試行: ${e.message}`);
  }
  let source = 'text',
    ocr,
    nativeText;
  const native = words;
  // A short, valid heading is not a reason to discard the text layer. Mixed pages
  // have a separate embedded-image pass, even if only the running header is text.
  if (opts.ocrMode === 'always' || (opts.ocrMode === 'auto' && !native.length)) {
    try {
      env.progress?.({ stage: 'ocr-render', page: pageNo });
      const img = await env.renderPage(page, opts.dpi);
      checkCancelled(opts);
      env.progress?.({ stage: 'ocr-running', page: pageNo });
      const result = await recognize(img, env, opts, { dpi: opts.dpi, psm: opts.psm, scale: 72 / opts.dpi });
      ocr = result.quality;
      if (result.words.length || !native.length) {
        words = result.words;
        source = 'ocr';
        if (native.length) nativeText = structurePage(native, width, height, { tables: false }).markdown;
        if (opts.diagrams || opts.tables) {
          const raster = pageRaster(img, words, opts.dpi, opts);
          if (raster.graph && opts.diagrams) graphs.push(raster.graph);
          if (!geometry.rules.length) geometry.rules = raster.rules;
        }
      } else warn('OCR は空のため元のテキストを保持しました');
    } catch (e) {
      if (e.name === 'AbortError') throw e;
      warn(`ページ OCR または画像解析に失敗: ${e.message}`);
    }
  }
  checkCancelled(opts);
  stats[source === 'ocr' ? 'ocrPages' : 'textPages']++;
  const layout = structurePage(words, width, height, {
    tables: opts.tables,
    rules: geometry.rules,
    cjkGap: source === 'ocr' ? 0.65 : 0.45,
  });
  stats.tables += layout.tables.length;
  let images = [],
    icons = [];
  if (opts.images && opts.ocrMode !== 'never' && source === 'text' && env.extractImages) {
    try {
      const data = await illustrations(page, pageNo, words, width, height, env, opts, cache, stats, warn);
      images = data.blocks;
      icons = data.icons;
      graphs.push(...data.graphs);
    } catch (e) {
      if (e.name === 'AbortError') throw e;
      warn(`画像の取り出しに失敗: ${e.message}`);
    }
  }
  if (opts.diagrams && (geometry.boxes.length || icons.length)) {
    try {
      const graph = await vectorDiagram(page, width, height, words, geometry, icons, env, opts);
      if (graph) graphs.push(graph);
    } catch (e) {
      warn(`図面の復元に失敗: ${e.message}`);
    }
  }
  checkCancelled(opts);
  stats.inferredDiagrams += graphs.length;
  const info = {
    page: pageNo,
    width,
    height,
    source,
    ocr,
    nativeText,
    blocks: layout.blocks,
    tables: layout.tables,
    images,
    figureAlt,
    graphs,
    warnings,
  };
  return info;
}

export async function convertPdf(pdfDoc, options, env) {
  const opts = parseOptions(options);
  const pageNumbers = parsePageRange(opts.pageRange, pdfDoc.numPages);
  if (!pageNumbers.length) throw new Error('指定範囲にページがありません');
  const stats = statsForDocument(),
    pages = [],
    cache = new Map();
  for (const [index, pageNo] of pageNumbers.entries()) {
    checkCancelled(opts);
    const event = { page: pageNo, index, total: pageNumbers.length };
    env.progress?.({ ...event, stage: 'page-start' });
    const page = await pdfDoc.getPage(pageNo);
    try {
      pages.push(await convertPage(page, pageNo, opts, env, cache, stats));
    } finally {
      page.cleanup?.();
    }
    env.progress?.({ ...event, stage: 'page-done' });
  }
  if (opts.removeMargins) removeRepeatedMargins(pages);
  for (const page of pages) page.markdown = pageMarkdown(page);
  const mdPages = pages.map((p) => p.markdown);
  // Document attachments cannot safely be attributed to a selected subset of pages.
  const diagrams = opts.pageRange || !opts.diagrams ? [] : await embeddedDiagrams(pdfDoc, env);
  if (diagrams.length) {
    stats.diagrams = diagrams.length;
    mdPages.push('## 付録: 埋め込み図面（ページ対応未確定）', ...diagrams.map(diagramMarkdown));
  }
  return { diagrams, markdown: mdPages.join('\n\n') + '\n', pages, stats };
}

export function buildDocument(name, fileLabel, result, meta = {}) {
  const s = result.stats;
  const lines = [`# ${name}`, '', `- 元ファイル: ${fileLabel}`];
  if (meta.pageCount) lines.push(`- ページ数: ${meta.pageCount}`);
  if (s.textPages + s.ocrPages)
    lines.push(
      `- テキスト抽出: ${s.textPages} ページ / OCR: ${s.ocrPages} ページ`,
      `- 表: ${s.tables} 件 / 画像 OCR: ${s.ocrImages} 件`,
    );
  if (s.diagrams) lines.push(`- draw.io: ${s.diagrams} 図`);
  if (s.inferredDiagrams) lines.push(`- 図形からの推定: ${s.inferredDiagrams} 図（原図と照合してください）`);
  if (s.warnings) lines.push(`- 警告: ${s.warnings} 件（詳細は JSON を参照）`);
  return lines.join('\n') + '\n\n---\n\n' + result.markdown;
}
