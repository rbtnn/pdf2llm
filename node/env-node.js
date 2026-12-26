/**
 * Node 用アダプタ（CLI / テストから使う）。
 * コアの処理は docs/site/lib にあるものをそのまま共有する。
 */

import path from 'node:path';
import { decodePicture } from '../docs/site/lib/input.js';
import { DOMParser } from '@xmldom/xmldom';
import { createRequire } from 'node:module';
import { extractGeometry, extractWords as extractWordsShared, renderPageToCanvas, extractPageImages } from '../docs/site/lib/pdftext.js';
import { canvasFromPdfImage, hashCanvas, resizeCanvas } from '../docs/site/lib/raster.js';

const require = createRequire(import.meta.url);

export const pdfjs = await import('pdfjs-dist/legacy/build/pdf.mjs');
const pdfjsDir = path.dirname(require.resolve('pdfjs-dist/package.json'));

let canvasMod = null;
try {
  canvasMod = await import('@napi-rs/canvas');
} catch {
  canvasMod = null;
}

export const hasCanvas = !!canvasMod;
export const createCanvas = canvasMod ? (w, h) => canvasMod.createCanvas(w, h) : null;

export function pdfjsAssetPaths() {
  return {
    cMapUrl: path.join(pdfjsDir, 'cmaps') + '/',
    cMapPacked: true,
    standardFontDataUrl: path.join(pdfjsDir, 'standard_fonts') + '/',
    wasmUrl: path.join(pdfjsDir, 'wasm') + '/',
  };
}

/**
 * PDF を開く。暗号化 PDF で password が無い/誤っている場合は
 * name === 'PasswordException' の例外になる。
 */
export function loadDocument(bytes, password) {
  const opts = {
    data: bytes,
    verbosity: 0,
    isEvalSupported: false,
    useSystemFonts: false,
    disableFontFace: true,
    useWorkerFetch: false,
    ...pdfjsAssetPaths(),
  };
  if (password) opts.password = password;
  return pdfjs.getDocument(opts).promise;
}

let workerPromise = null;
let workerLang = null;
let chain = Promise.resolve();

async function getOcrWorker(lang, logger) {
  if (workerPromise && workerLang === lang) return workerPromise;
  const T = await import('tesseract.js');
  const langs = lang.split('+');
  const custom = process.env.PDF2LLM_TESSDATA;
  if (!custom && langs.some((l) => !['jpn', 'eng'].includes(l))) {
    throw new Error('追加言語は PDF2LLM_TESSDATA に .traineddata.gz のディレクトリを指定してください');
  }
  const langPath = custom ? path.resolve(custom) : path.join(import.meta.dirname, '../docs/site/vendor/lang');
  const { existsSync } = await import('node:fs');
  for (const code of langs) {
    if (!/^[a-zA-Z0-9_-]+$/.test(code) || !existsSync(path.join(langPath, `${code}.traineddata.gz`))) {
      throw new Error(`OCR 言語データがありません: ${code} (npm run prepare-site)`);
    }
  }
  workerPromise = T.createWorker(langs, 1, {
    langPath,
    cacheMethod: 'none',
    logger: logger || (() => {}),
    errorHandler: (e) => console.error('[ocr]', e),
  });
  workerLang = lang;
  return workerPromise;
}

export function createNodeEnv({ onProgress, onWarn, ocrProgress, lang = 'jpn+eng' } = {}) {
  return {
    DOMParser,
    progress: onProgress,
    decodeImage(bytes) {
      if (!canvasMod) throw Error('画像入力には @napi-rs/canvas が必要です');
      return decodePicture(bytes, createCanvas, data => canvasMod.loadImage(Buffer.from(data)));
    },
    warn: onWarn,
    geometry: page => extractGeometry(page, pdfjs),
    async extractWords(page) {
      return extractWordsShared(page, pdfjs);
    },
    async renderPage(page, dpi) {
      if (!createCanvas) throw new Error('画像からの OCR には @napi-rs/canvas が必要です');
      return renderPageToCanvas(page, dpi, createCanvas);
    },
    async ocrImage(image, { lang: l, psm, dpi, upscale = 1 }) {
      const worker = await getOcrWorker(l || lang, ocrProgress);
      let target = image;
      if (upscale > 1 && image && typeof image.toBuffer === 'function') {
        target = resizeCanvas(image, upscale, createCanvas);
      }
      const buf = target && typeof target.toBuffer === 'function' ? target.toBuffer('image/png') : target;
      const job = chain.then(async () => {
        await worker.setParameters({
          tessedit_pageseg_mode: String(psm || 3),
          preserve_interword_spaces: '1',
        });
        const { data } = await worker.recognize(buf, {}, { tsv: true, text: true });
        return data.tsv || '';
      });
      chain = job.catch(() => {});
      return job;
    },
    async extractImages(page) {
      if (!createCanvas) return [];
      const raw = await extractPageImages(page, pdfjs, (p, d) => renderPageToCanvas(p, d, createCanvas));
      const out = [];
      for (const { img, boxes } of raw) {
        const canvas = canvasFromPdfImage(img, createCanvas);
        if (canvas) out.push({ canvas, boxes });
      }
      return out;
    },
    async hashImage(canvas) {
      if (createCanvas) return hashCanvas(canvas, createCanvas);
      return `${canvas.width}x${canvas.height}`;
    },
  };
}

export async function terminateOcr() {
  if (workerPromise) {
    try {
      const w = await workerPromise;
      await w.terminate();
    } catch {
      /* ignore */
    }
  }
  workerPromise = null;
  workerLang = null;
}
