/**
 * ブラウザ UI（GitHub Pages などの静的ホスティングでそのまま動く）。
 *
 * - 選択された PDF を順に処理し、カード単位で結果を表示する
 * - 変換処理は lib/convert.js（Node CLI と共有）に丸投げする
 * - PDF は外部へ送信しない（依存資産も同一サイト内）
 */

import { convertPdf, convertDrawio, buildDocument } from './lib/convert.js';
import { createBrowserEnv, openDocument, setOcrLogger } from './lib/env-browser.js';

import { mountPreview } from './lib/preview.js';

const PREVIEW_CHARS = 40000;

const $ = (id) => document.getElementById(id);
const results = $('results');
const dropzone = $('dropzone');
const fileInput = $('file');

/** OCR の進捗を表示する対象のカード（ファイルは 1 件ずつ順に処理する） */
let activeCard = null;

setOcrLogger((m) => {
  if (!activeCard) return;
  if (m && m.status === 'recognizing text' && typeof m.progress === 'number') {
    activeCard.setProgress(m.progress, `OCR 実行中… ${Math.round(m.progress * 100)}%`);
  }
});

// --------------------------------------------------------------------------- //
// 小さな DOM ヘルパー
// --------------------------------------------------------------------------- //

function el(tag, props = {}, ...children) {
  const node = document.createElement(tag);
  for (const [k, v] of Object.entries(props)) {
    if (v === undefined || v === null || v === false) continue;
    if (k === 'class') node.className = v;
    else if (k === 'text') node.textContent = v;
    else if (k.startsWith('on')) node.addEventListener(k.slice(2), v);
    else node.setAttribute(k, v);
  }
  for (const child of children.flat()) {
    if (child === null || child === undefined) continue;
    node.append(child instanceof Node ? child : document.createTextNode(String(child)));
  }
  return node;
}

function readOptions() {
  return {
    ocrMode: $('opt-ocr').value,
    tables: $('opt-tables').checked,
    images: $('opt-images').checked,
    diagrams: $('opt-diagrams').checked,
    removeMargins: $('opt-margins').checked,
    lang: $('opt-lang').value,
    pageRange: $('opt-pages').value.trim() || null,
  };
}

function download(filename, text, mime = 'text/markdown') {
  const blob = new Blob([text], { type: `${mime};charset=utf-8` });
  const url = URL.createObjectURL(blob);
  const a = el('a', { href: url, download: filename });
  document.body.append(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 2000);
}

async function copyText(text) {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    const ta = el('textarea', { style: 'position:fixed;left:-9999px;top:0;' });
    ta.value = text;
    document.body.append(ta);
    ta.select();
    let ok = false;
    try {
      ok = document.execCommand('copy');
    } catch {
      ok = false;
    }
    ta.remove();
    return ok;
  }
}

// --------------------------------------------------------------------------- //
// 結果カード
// --------------------------------------------------------------------------- //

function createCard(file) {
  const meta = el('p', { class: 'meta' });
  const bar = el('span');
  const barWrap = el('div', { class: 'progress' }, bar);
  const warn = el('pre', { class: 'warn', hidden: 'hidden' });
  const pre = el('pre', { class: 'output' });
  const truncated = el('p', { class: 'truncated' });
  const retryArea = el('div', { class: 'retry' });
  const preview = el('details', {class:'analysis-preview'});
  const body = el('div', { class: 'card-body' }, warn, preview, pre, truncated, retryArea);

  const btnCopy = el('button', { class: 'btn', type: 'button', disabled: 'disabled' }, 'コピー');
  const btnMd = el('button', { class: 'btn', type: 'button', disabled: 'disabled' }, '.md を保存');
  const btnJson = el('button', { class: 'btn', type: 'button', disabled: 'disabled' }, 'JSON を保存');
  const btnCancel = el('button', { class: 'btn', type: 'button' }, '中止');

  const card = {
    file,
    buttons: { copy: btnCopy, md: btnMd, json: btnJson, cancel: btnCancel },
    cancelled: false,
    warnings: [],
    markdown: '',
    json: null,
    el: el(
      'article',
      { class: 'card' },
      el(
        'div',
        { class: 'card-head' },
        el('div', {}, el('h2', { text: file.name }), meta),
        el('div', { class: 'actions' }, btnCopy, btnMd, btnJson, btnCancel),
      ),
      barWrap,
      body,
    ),
  };

  card.setState = (kind, message) => {
    meta.className = `meta ${kind}`;
    meta.textContent = message;
  };

  card.setProgress = (fraction, message) => {
    if (message) card.setState('busy', message);
    if (typeof fraction === 'number' && Number.isFinite(fraction)) {
      bar.style.width = `${Math.max(0, Math.min(100, Math.round(fraction * 100)))}%`;
    }
  };

  card.addWarning = (message) => {
    card.warnings.push(message);
    warn.hidden = false;
    warn.textContent = card.warnings.join('\n');
  };

  card.clearWarnings = () => {
    card.warnings = [];
    warn.hidden = true;
    warn.textContent = '';
  };

  card.clearRetry = () => {
    retryArea.replaceChildren();
    retryArea.style.display = 'none';
  };

  card.showRetry = (onSubmit) => {
    const input = el('input', { type: 'password', placeholder: 'パスワード', autocomplete: 'off' });
    const go = el(
      'button',
      { class: 'btn primary', type: 'button', onclick: () => onSubmit(input.value) },
      'このパスワードで再実行',
    );
    input.addEventListener('keydown', (e) => {
      if (e.key === 'Enter') onSubmit(input.value);
    });
    retryArea.replaceChildren(input, go);
    retryArea.style.display = 'flex';
    input.focus();
  };

  card.showResult = (markdown, result, pageCount) => {
    card.markdown = markdown;
    card.json = { file: file.name, stats: result.stats, pageCount, pages: result.pages, diagrams: result.diagrams };
    const s = result.stats;
    card.setState(
      'ok',
      `完了: ${result.pages.length}/${pageCount} ページ / 表 ${s.tables} 件 / OCR ${s.ocrPages} ページ・画像 ${s.ocrImages} 件` +
      (s.diagrams ? ` / draw.io ${s.diagrams} 図` : '') + (s.inferredDiagrams ? ` / 推定 ${s.inferredDiagrams} 図` : ''),
    );
    card.setProgress(1);
    mountPreview(preview,file,result);
    pre.textContent = markdown.slice(0, PREVIEW_CHARS);
    truncated.textContent =
      markdown.length > PREVIEW_CHARS
        ? `※ 長いため先頭 ${PREVIEW_CHARS.toLocaleString()} 文字のみ表示しています（残りは「.md を保存」で取得）`
        : '';
    pre.hidden = false;
    btnCopy.disabled = false;
    btnMd.disabled = false;
    btnJson.disabled = false;
    btnCancel.hidden = true;
  };

  card.setState('busy', '待機中…');
  bar.style.width = '0%';
  pre.hidden = true;
  btnCopy.onclick = async () => {
    const ok = await copyText(card.markdown);
    btnCopy.textContent = ok ? 'コピーしました' : 'コピー失敗';
    setTimeout(() => (btnCopy.textContent = 'コピー'), 1500);
  };
  btnMd.onclick = () => download(file.name.replace(/\.(pdf|drawio(?:\.(xml|png|svg))?)$/i, '') + '.md', card.markdown, 'text/markdown');
  btnJson.onclick = () =>
    download(file.name.replace(/\.(pdf|drawio(?:\.(xml|png|svg))?)$/i, '') + '.json', JSON.stringify(card.json, null, 2), 'application/json');
  btnCancel.onclick = () => {
    card.cancelled = true;
    card.setState('busy', '中止しています…');
  };

  return card;
}

// --------------------------------------------------------------------------- //
// 1 ファイルの処理
// --------------------------------------------------------------------------- //

async function runFile(file, card, passwordOverride) {
  const options = readOptions();
  const password = passwordOverride ?? $('opt-password').value;
  card.cancelled = false;
  card.clearRetry();
  card.clearWarnings();
  card.setProgress(0, 'PDF を読み込んでいます…');
  card.buttons.cancel.hidden = false;
  card.buttons.copy.disabled = true;
  card.buttons.md.disabled = true;
  card.buttons.json.disabled = true;
  activeCard = card;

  let doc = null;
  try {
    const buffer = await file.arrayBuffer();
    if (/\.drawio(?:\.(xml|png|svg))?$/i.test(file.name)) {
      const result = await convertDrawio(buffer, options, {});
      const md = buildDocument(file.name, file.name, result, { pageCount: result.pageCount });
      card.showResult(md, result, result.pageCount);
      return;
    }
    // pdf.js はバッファを転送して消費するのでコピーを渡す
    doc = await openDocument(new Uint8Array(buffer.slice(0)), password);
    const env = createBrowserEnv({
      lang: options.lang,
      onProgress: (info) => {
        if (info.stage === 'page-start') {
          card.setProgress(info.index / info.total, `ページ ${info.page} / ${info.total} を処理中…`);
        } else if (info.stage === 'ocr-render') {
          card.setProgress(undefined, `ページ ${info.page} を OCR 用に画像化しています…`);
        } else if (info.stage === 'ocr-running') {
          card.setProgress(undefined, `ページ ${info.page} を OCR しています…`);
        } else if (info.stage === 'image-ocr') {
          card.setProgress(undefined, `ページ ${info.page} の画像 ${info.index} を OCR しています…`);
        } else if (info.stage === 'page-done') {
          card.setProgress((info.index + 1) / info.total, `ページ ${info.page} / ${info.total} 完了`);
        }
      },
      onWarn: (message) => card.addWarning(message),
    });

    const result = await convertPdf(
      doc,
      {
        ...options,
        cancelled: () => card.cancelled,
      },
      env,
    );

    const markdown = buildDocument(file.name, file.name, result, { pageCount: doc.numPages });
    card.showResult(markdown, result, doc.numPages);
  } catch (e) {
    if (e && e.name === 'PasswordException') {
      card.setState('err', 'パスワードが必要です（暗号化 PDF）');
      card.showRetry((pw) => enqueueRun(file, card, pw));
      return;
    }
    if (e && e.name === 'AbortError') {
      card.setState('err', '中止しました');
      return;
    }
    console.error(e);
    card.setState('err', `エラー: ${e?.message || e}`);
    card.addWarning(String(e?.stack || e?.message || e));
  } finally {
    activeCard = null;
    try {
      await doc?.loadingTask?.destroy?.();
    } catch {
      /* ignore */
    }
  }
}

// 逐次実行（同時に走らせない）
let queue = Promise.resolve();

function enqueueRun(file, card, password) {
  queue = queue.then(() => runFile(file, card, password));
  return queue;
}

function handleFiles(fileList) {
  const files = [...fileList].filter((f) => /\.(pdf|drawio(?:\.(xml|png|svg))?)$/i.test(f.name) || f.type === 'application/pdf');
  const rejected = [...fileList].filter((f) => !files.includes(f));
  for (const file of files) {
    const card = createCard(file);
    results.append(card.el);
    card.el.scrollIntoView({ behavior: 'smooth', block: 'nearest' });
    enqueueRun(file, card);
  }
  if (rejected.length) {
    const card = createCard(rejected[0]);
    card.setState('err', `PDF / draw.io 以外は処理できません: ${rejected.map((f) => f.name).join(', ')}`);
    card.el.querySelector('.actions').remove();
    results.append(card.el);
  }
}

// --------------------------------------------------------------------------- //
// イベント
// --------------------------------------------------------------------------- //

dropzone.addEventListener('click', () => fileInput.click());
dropzone.addEventListener('keydown', (e) => {
  if (e.key === 'Enter' || e.key === ' ') {
    e.preventDefault();
    fileInput.click();
  }
});
fileInput.addEventListener('change', () => {
  if (fileInput.files?.length) handleFiles(fileInput.files);
  fileInput.value = '';
});

for (const type of ['dragenter', 'dragover']) {
  document.addEventListener(type, (e) => {
    e.preventDefault();
    dropzone.classList.add('dragover');
  });
}
for (const type of ['dragleave', 'drop']) {
  document.addEventListener(type, (e) => {
    e.preventDefault();
    if (type === 'dragleave' && e.relatedTarget) return;
    dropzone.classList.remove('dragover');
  });
}
document.addEventListener('drop', (e) => {
  const dt = e.dataTransfer;
  if (dt?.files?.length) handleFiles(dt.files);
});
