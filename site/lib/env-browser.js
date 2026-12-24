/**
 * ブラウザ用アダプタ（GitHub Pages の静的サイトで動くクライアントサイド版）。
 *
 * 依存ライブラリは npm run prepare-site で配置したローカル資産から読み込む:
 *   - pdf.js        : PDF のテキスト抽出とページ描画
 *   - tesseract.js  : OCR（日本語 + 英語）
 *
 * PDF はブラウザから一切外部へ送信しない。すべて端末内で処理する。
 */

import { decodePicture } from './input.js';
import { extractGeometry, extractWords, renderPageToCanvas, extractPageImages } from './pdftext.js';
import { canvasFromPdfImage, hashCanvas, resizeCanvas } from './raster.js';

const VENDOR = new URL('../vendor/', import.meta.url).href;
const PDFJS_BASE = `${VENDOR}pdfjs-dist`;

let pdfjsPromise = null;

export function getPdfjs() {
  if (!pdfjsPromise) {
    pdfjsPromise = import(`${PDFJS_BASE}/build/pdf.min.mjs`).then((lib) => {
      lib.GlobalWorkerOptions.workerSrc = `${PDFJS_BASE}/build/pdf.worker.min.mjs`;
      return lib;
    });
  }
  return pdfjsPromise;
}

/**
 * PDF を開く。パスワードが要る場合は name === 'PasswordException' で失敗する。
 * （pdf.js は ArrayBuffer を転送して消費するので、呼び出し側で毎回コピーを渡すこと）
 */
export async function openDocument(bytes, password) {
  const pdfjs = await getPdfjs();
  const opts = {
    data: bytes,
    cMapUrl: `${PDFJS_BASE}/cmaps/`,
    cMapPacked: true,
    standardFontDataUrl: `${PDFJS_BASE}/standard_fonts/`,
    wasmUrl: `${PDFJS_BASE}/wasm/`,
    useSystemFonts: false,
    // ImageBitmap は描画後に再利用できない場合がある。OCR 用に生の画素を要求する。
    isOffscreenCanvasSupported: false,
    isImageDecoderSupported: false,
  };
  if (password) opts.password = password;
  return pdfjs.getDocument(opts).promise;
}

let ocrLogger = null;
export function setOcrLogger(fn) {
  ocrLogger = fn;
}

const ocrWorkers = new Map();

async function getOcrWorker(lang) {
  if (ocrWorkers.has(lang)) return ocrWorkers.get(lang);
  const mod = await import(`${VENDOR}tesseract.js/dist/tesseract.esm.min.js`);
  // このビルドは default エクスポートしか持たない
  const T = mod.default ?? mod;
  const worker = await T.createWorker(lang.split('+'), 1, {
    workerPath: `${VENDOR}tesseract.js/dist/worker.min.js`,
    workerBlobURL: false,
    corePath: `${VENDOR}tesseract.js-core`,
    langPath: `${VENDOR}lang`,
    cacheMethod: 'none',
    logger: (m) => ocrLogger?.(m),
    errorHandler: (e) => console.error('[ocr]', e),
  });
  ocrWorkers.set(lang, worker);
  return worker;
}

export async function terminateOcr() {
  for (const job of ocrWorkers.values()) {
    try {
      const w = await job;
      await w.terminate();
    } catch {
      /* ignore */
    }
  }
  ocrWorkers.clear();
}

function createCanvas(w, h) {
  const c = document.createElement('canvas');
  c.width = w;
  c.height = h;
  return c;
}

export function createBrowserEnv({ onProgress, onWarn, lang = 'jpn+eng' } = {}) {
  return {
    progress: onProgress,
    decodeImage: bytes => decodePicture(bytes, createCanvas, (data,type) => createImageBitmap(new Blob([data], {type}))),
    warn: onWarn,
    geometry: async page => extractGeometry(page, await getPdfjs()),
    async extractWords(page) {
      const pdfjs = await getPdfjs();
      return extractWords(page, pdfjs);
    },
    async renderPage(page, dpi) {
      return renderPageToCanvas(page, dpi, createCanvas);
    },
    async ocrImage(image, { lang: l, psm, dpi, upscale = 1 }) {
      const worker = await getOcrWorker(l || lang);
      const target = upscale > 1 ? resizeCanvas(image, upscale, createCanvas) : image;
      await worker.setParameters({
        tessedit_pageseg_mode: String(psm || 3),
        preserve_interword_spaces: '1',
      });
      const { data } = await worker.recognize(target, {}, { tsv: true, text: true });
      return data.tsv || '';
    },
    async extractImages(page) {
      const pdfjs = await getPdfjs();
      const raw = await extractPageImages(page, pdfjs, (p, d) => renderPageToCanvas(p, d, createCanvas));
      const out = [];
      for (const { img, boxes } of raw) {
        const canvas = canvasFromPdfImage(img, createCanvas);
        if (canvas) out.push({ canvas, boxes });
      }
      return out;
    },
    async hashImage(canvas) {
      return hashCanvas(canvas, createCanvas);
    },
  };
}
