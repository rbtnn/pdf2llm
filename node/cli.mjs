#!/usr/bin/env node
/**
 * pdf2llm — Node CLI（ブラウザ版と同じコアを共有する）
 *
 * 使い方:
 *   node node/cli.mjs document.pdf            # -> document.md
 *   node node/cli.mjs -o text/ pdfs/*.pdf
 *   node node/cli.mjs --password-file pw.txt --pages 3-5 doc.pdf
 */

import fs from 'node:fs';
import path from 'node:path';
import { parseArgs } from 'node:util';
import { inputKind, outputStem } from '../docs/site/lib/input.js';
import { convertPdf, convertDrawio, convertImage, buildDocument, parseOptions } from '../docs/site/lib/convert.js';
import { createNodeEnv, loadDocument, terminateOcr, hasCanvas } from './env-node.js';

const HELP = `pdf2llm — PDF を LLM が読める Markdown（本文 + 表 + 画像 OCR）に変換する

使い方:
  pdf2llm [options] <file.pdf | image.png | image.jpg | image.jpeg | file.drawio | directory> ...

オプション:
  -o, --out <dir>           出力ディレクトリ（'-' で標準出力）
      --json                JSON も出力する
      --json-dir <dir>      JSON の出力先
      --password <pw>       PDF のパスワード
      --password-file <f>   パスワードを書いたファイル
      --pages <spec>        ページ範囲 (例: 1-5 / 3 / 1-3,7)
      --ocr <mode>          auto (既定) | always | never
      --lang <langs>        tesseract の言語 (既定: eng+jpn)
      --dpi <n>             ページ OCR の解像度 (既定: 300)
      --psm <n>             ページ OCR の --psm (既定: 3)
      --min-conf <n>        OCR の語の信頼度しきい値 (既定: 40)
      --no-tables           表の再構成をしない
      --no-images           画像の OCR をしない
      --no-diagrams         PDF の図面解析・編集データ付録を無効化
      --remove-margins      繰り返し出現する独立ヘッダーとフッターを省略
      --ocr-all-images      ページ全体を覆う画像も OCR する
      --max-ocr-images <n>  画像 OCR の上限 (既定: 40)
  -v, --verbose             進捗を表示
  -h, --help
`;

function collectFiles(inputs) {
  const out = [];
  for (const input of inputs) {
    let st;
    try {
      st = fs.statSync(input);
    } catch {
      console.error(`[warn] 見つかりません: ${input}`);
      continue;
    }
    if (st.isDirectory()) {
      for (const name of fs.readdirSync(input).sort()) {
        if (inputKind(name) && fs.statSync(path.join(input,name)).isFile()) out.push(path.join(input, name));
      }
    } else {
      out.push(input);
    }
  }
  return out;
}

function humanSize(n) {
  if (n > 1e6) return `${(n / 1e6).toFixed(1)} MB`;
  if (n > 1e3) return `${(n / 1e3).toFixed(1)} kB`;
  return `${n} B`;
}

async function main() {
  let parsed;
  try {
    parsed = parseArgs({
      allowPositionals: true,
      options: {
        out: { type: 'string', short: 'o' },
        json: { type: 'boolean', default: false },
        'json-dir': { type: 'string' },
        password: { type: 'string' },
        'password-file': { type: 'string' },
        pages: { type: 'string' },
        ocr: { type: 'string', default: 'auto' },
        // この版の Node 用 WASM は jpn+eng の順だと追加言語の初期化に失敗する。
        lang: { type: 'string', default: 'eng+jpn' },
        dpi: { type: 'string', default: '300' },
        psm: { type: 'string', default: '3' },
        'min-conf': { type: 'string', default: '40' },
        'no-tables': { type: 'boolean', default: false },
        'no-images': { type: 'boolean', default: false },
        'no-diagrams': { type: 'boolean', default: false },
        'remove-margins': { type: 'boolean', default: false },
        'ocr-all-images': { type: 'boolean', default: false },
        'max-ocr-images': { type: 'string', default: '40' },
        verbose: { type: 'boolean', short: 'v', default: false },
        help: { type: 'boolean', short: 'h', default: false },
      },
    });
  } catch (e) {
    console.error(String(e.message || e));
    console.error(HELP);
    process.exit(2);
  }

  const { values, positionals } = parsed;
  if (values.help || !positionals.length) {
    console.log(HELP);
    process.exit(values.help ? 0 : 1);
  }

  const files = collectFiles(positionals);
  if (!files.length) {
    console.error('エラー: 対象ファイルがありません');
    process.exit(1);
  }

  let password = values.password;
  if (values['password-file']) {
    password = fs.readFileSync(values['password-file'], 'utf8').trim();
  }

  const options = parseOptions({
    ocrMode: values.ocr,
    tables: !values['no-tables'],
    images: !values['no-images'],
    diagrams: !values['no-diagrams'],
    removeMargins: values['remove-margins'],
    lang: values.lang,
    dpi: Number(values.dpi),
    psm: Number(values.psm),
    minConf: Number(values['min-conf']),
    maxOcrImages: Number(values['max-ocr-images']),
    ocrAllImages: values['ocr-all-images'],
    pageRange: values.pages,
  });

  if (!['auto', 'always', 'never'].includes(options.ocrMode)) {
    console.error('エラー: --ocr は auto | always | never');
    process.exit(2);
  }
  if (!Number.isFinite(options.dpi) || options.dpi < 1 || !Number.isInteger(options.maxOcrImages) || options.maxOcrImages < 0 ||
      !Number.isInteger(options.psm) || options.psm < 1 || options.psm > 13 || !(options.minConf>=0 && options.minConf<=100)) {
    console.error('エラー: DPI、PSM、OCR 信頼度または画像数が不正です');
    process.exit(2);
  }
  if (!hasCanvas && options.ocrMode !== 'never') {
    console.error('[warn] @napi-rs/canvas が見つかりません。画像だけのページの OCR はできません。');
    options.ocrMode = 'never';
  }

  const outIsStdout = values.out === '-';
  if (values.out && !outIsStdout) fs.mkdirSync(values.out, { recursive: true });
  if (values['json-dir']) fs.mkdirSync(values['json-dir'], { recursive: true });

  let exitCode = 0;
  const usedOutputs = new Set();

  for (const file of files) {
    const bytes = new Uint8Array(fs.readFileSync(file));
    const kind = inputKind(file) || 'pdf';
    let doc;
    try {
      if (kind === 'pdf') doc = await loadDocument(bytes, password);
    } catch (e) {
      if (e && e.name === 'PasswordException') {
        console.error(
          `[error] ${file}: パスワードが必要です（--password / --password-file を指定してください）`,
        );
        exitCode = 1;
        continue;
      }
      console.error(`[error] ${file}: ${e?.message || e}`);
      exitCode = 1;
      continue;
    }

    const env = createNodeEnv({
      lang: options.lang,
      onProgress: (info) => {
        if (!values.verbose) return;
        if (info.stage === 'page-start') {
          process.stderr.write(`\r  p.${info.page} (${info.index + 1}/${info.total})  `);
        } else if (info.stage === 'image-ocr') {
          process.stderr.write(`\r  p.${info.page} 画像オーバーレイ ${info.index}  `);
        }
      },
      onWarn: (m) => console.error(`[warn] ${m}`),
    });

    const started = Date.now();
    let result;
    try {
      if (kind === 'image') result = await convertImage(bytes, options, env);
      else if (kind === 'drawio') result = await convertDrawio(bytes, options, env);
      else result = await convertPdf(doc, options, env);
    } catch (e) {
      console.error(`[error] ${file}: ${e?.stack || e?.message || e}`);
      exitCode = 1;
      continue;
    } finally {
      await doc?.loadingTask?.destroy?.();
    }
    if (values.verbose) process.stderr.write('\n');

    const pageCount = result.pageCount ?? doc.numPages;
    const stem = outputStem(path.basename(file));
    const markdown = buildDocument(path.basename(file), path.resolve(file), result, {
      pageCount,
    });

    if (outIsStdout) {
      process.stdout.write(markdown);
      continue;
    }

    const dir = values.out ? values.out : path.dirname(file);
    const mdPath = path.join(dir, stem + '.md');
    const jsonPath = path.join(values['json-dir'] || dir, stem + '.json');
    const targets = (values.json ? [mdPath, jsonPath] : [mdPath]).map(p => path.resolve(p));
    if (targets.some(p => usedOutputs.has(p))) {
      console.error(`[error] ${file}: 同一バッチ内で出力先が重複します。別の出力先を指定してください`);
      exitCode = 1;
      continue;
    }
    targets.forEach(p => usedOutputs.add(p));
    fs.writeFileSync(mdPath, markdown, 'utf8');

    const secs = ((Date.now() - started) / 1000).toFixed(1);
    console.log(
      `${file} -> ${mdPath}  (pages=${result.pages.length}, tables=${result.stats.tables}, ` +
        `drawio=${result.stats.diagrams}, inferred=${result.stats.inferredDiagrams}, ` +
        `ocr_pages=${result.stats.ocrPages}, ocr_images=${result.stats.ocrImages}, ${secs}s, ` +
        `${humanSize(Buffer.byteLength(markdown))})`,
    );

    if (values.json) {
      fs.writeFileSync(
        jsonPath,
        JSON.stringify({ file: path.resolve(file), stats: result.stats, pages: result.pages, diagrams: result.diagrams }, null, 2),
        'utf8',
      );
    }
  }

  await terminateOcr();
  process.exitCode = exitCode;
}

await main();
