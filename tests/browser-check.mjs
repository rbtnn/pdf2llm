#!/usr/bin/env node
/**
 * ブラウザ版（docs/site/）の E2E テスト。
 *
 *   node tests/make-fixtures.mjs   # 先に自前サンプルを生成しておく
 *   node tests/browser-check.mjs
 *
 * docs/site/ を静的サーバで配信し、headless Chromium で実際に PDF を投入して検証する。
 * テストデータは自前生成のサンプルだけを使う。
 * npm run prepare-site を済ませる。外部ネットワーク要求はテスト失敗。
 * 開発依存の playwright-core と環境にある Chromium を使用。
 */

import fs from 'node:fs';
import http from 'node:http';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { chromium } from 'playwright-core';

const here = path.dirname(fileURLToPath(import.meta.url));
const root = path.resolve(here, '..');
const siteDir = path.join(root, 'docs', 'site');
const fixtures = path.join(here, 'fixtures');

if (!fs.existsSync(path.join(fixtures, 'sample.pdf'))) {
  console.error('テスト用フィクスチャがありません。先に `node tests/make-fixtures.mjs` を実行してください。');
  process.exit(1);
}

const MIME = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.mjs': 'text/javascript; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.json': 'application/json; charset=utf-8',
  '.svg': 'image/svg+xml',
  '.pdf': 'application/pdf',
};

function serve(dir) {
  const server = http.createServer((req, res) => {
    const urlPath = decodeURIComponent((req.url || '/').split('?')[0]);
    const rel = urlPath === '/' ? 'index.html' : urlPath.replace(/^\/+/, '');
    const file = path.join(dir, rel);
    if (!file.startsWith(dir) || !fs.existsSync(file) || fs.statSync(file).isDirectory()) {
      res.writeHead(404);
      res.end('not found');
      return;
    }
    res.writeHead(200, { 'content-type': MIME[path.extname(file)] || 'application/octet-stream' });
    fs.createReadStream(file).pipe(res);
  });
  return new Promise((resolve) => server.listen(0, '127.0.0.1', () => resolve(server)));
}

function findChromium() {
  if (process.env.CHROMIUM_PATH) return process.env.CHROMIUM_PATH;
  const bases = [
    process.env.PLAYWRIGHT_BROWSERS_PATH,
    path.join(process.env.HOME || '', '.cache/ms-playwright'),
    '/ms-playwright',
    '/root/.cache/ms-playwright',
    '/usr/local/share/ms-playwright',
  ].filter(Boolean);
  for (const base of bases) {
    if (!fs.existsSync(base)) continue;
    for (const name of fs.readdirSync(base)) {
      if (!name.startsWith('chromium')) continue;
      for (const sub of [
        'chrome-linux64/chrome',
        'chrome-linux/chrome',
        'chrome-headless-shell-linux64/chrome-headless-shell',
      ]) {
        const p = path.join(base, name, sub);
        if (fs.existsSync(p)) return p;
      }
    }
  }
  return null;
}

const results = [];
function check(name, ok, detail = '') {
  results.push({ name, ok });
  console.log(`${ok ? 'PASS' : 'FAIL'}  ${name}${detail ? ` — ${detail}` : ''}`);
}

async function main() {
  const executablePath = findChromium();
  if (!executablePath) {
    console.error('Chromium のパスを CHROMIUM_PATH で指定してください');
    return 1;
  }

  const server = await serve(siteDir);
  const baseURL = `http://127.0.0.1:${server.address().port}/`;
  const browser = await chromium.launch({ executablePath });
  const page = await browser.newPage();
  const errors = [];
  await page.context().route('**/*', route => {
    const url = route.request().url();
    if (url.startsWith(baseURL) || /^(data|blob):/.test(url)) return route.continue();
    errors.push(`外部通信: ${url}`);
    return route.abort();
  });
  page.on('pageerror', (e) => errors.push(`pageerror: ${e.message}`));
  page.on('console', (msg) => {
    if (msg.type() !== 'error') return;
    const text = msg.text();
    // tesseract.js / その wasm が出す無害なメッセージは無視する
    if (/^Warning: Parameter not found/.test(text)) return;
    if (/^(Estimating resolution as|Detected \d+ diacritics)/.test(text)) return;
    errors.push(`console: ${text}`);
  });

  const outputs = () => page.$$eval('.card .output', (nodes) => nodes.map((n) => n.textContent));
  const waitOk = (n, timeout = 180000) =>
    page.waitForFunction(
      (count) => document.querySelectorAll('.card .meta.ok').length >= count,
      n,
      { timeout },
    );

  try {
    await page.goto(baseURL, { waitUntil: 'load' });
    check('ページが開ける', (await page.title()).length > 0, await page.title());

    // 1) テキスト + 表 + 箇条書き
    await page.setInputFiles('#file', path.join(fixtures, 'sample.pdf'));
    await waitOk(1, 60000);
    let md = (await outputs())[0] || '';
    check('text: 本文が取れる', md.includes('Quarterly Operations Note') && md.includes('pipeline tests'));
    check('text: 表が GFM テーブルになる', md.includes('| Item | Quantity | Unit price |') && md.includes('| Blue widget | 12 | 3.50 |'));
    check('text: 箇条書きは表にしない', md.includes('• First bullet item') && !/^\| • \|/m.test(md));

    // 2) 本文中の図版の OCR
    await page.setInputFiles('#file', path.join(fixtures, 'figure-sample.pdf'));
    await waitOk(2, 120000);
    md = (await outputs())[1] || '';
    check('image: 図の中の文字が入る', md.includes('画像内テキスト') && /Figure A: throughput by week/.test(md));
    check('image: 本文のテキストも出る', md.includes('Figure demo page'));

    // 3) 画像だけの PDF（OCR 経路）
    await page.setInputFiles('#file', path.join(fixtures, 'scanned-sample.pdf'));
    await waitOk(3, 180000);
    md = (await outputs())[2] || '';
    check('ocr: 見出しに「(画像から OCR)」が付く', md.includes('(画像から OCR)'));
    check('ocr: 本文が読める', /Quarterly|Ouarterly/.test(md) && md.includes('pipeline tests'));

    // 4) パスワード付き PDF: まず失敗 → 再入力で成功
    await page.setInputFiles('#file', path.join(fixtures, 'sample-encrypted.pdf'));
    await page.waitForSelector('.card:nth-child(4) .meta.err', { timeout: 60000 });
    const errText = await page.$eval('.card:nth-child(4) .meta.err', (n) => n.textContent);
    check('password: 未入力ならエラー表示', /パスワード/.test(errText), errText);
    await page.fill('.card:nth-child(4) .retry input', 'wrong-password');
    await page.click('.card:nth-child(4) .retry button');
    await page.waitForFunction(
      () => {
        const m = document.querySelector('.card:nth-child(4) .meta');
        return m && m.classList.contains('err') && /パスワード/.test(m.textContent);
      },
      null,
      { timeout: 60000 },
    );
    check('password: 誤りは再びエラー', true);
    const password = fs.readFileSync(path.join(fixtures, 'sample-encrypted.password'), 'utf8').trim();
    await page.fill('.card:nth-child(4) .retry input', password);
    await page.click('.card:nth-child(4) .retry button');
    await waitOk(4, 60000);
    md = (await outputs())[3] || '';
    check('password: 正しいパスワードで成功', md.includes('Blue widget') && md.includes('| Green widget | 7 | 1.20 |'));

    await page.setInputFiles('#file', path.join(here, 'architecture.drawio'));
    await waitOk(5, 10000);
    md = (await outputs())[4] || '';
    check('draw.io: AWS と接続線', md.includes('Amazon EC2') && md.includes('TCP:5432'));
    await page.locator('.card:nth-child(5) summary').click();
    await page.waitForSelector('.card:nth-child(5) canvas:visible', {timeout:10000});
    check('draw.io: プレビュー', await page.locator('.card:nth-child(5) .analysis-preview li').count() === 3);

    await page.setInputFiles('#file', path.join(fixtures, 'vector.pdf'));
    await waitOk(6, 20000);
    md = (await outputs())[5] || '';
    check('vector: 実線・破線とラベル', md.includes('（破線）HTTP:8080') && md.includes('Backend'));
    const preview = page.locator('.card:nth-child(6) .analysis-preview');
    await preview.locator('summary').click();
    await page.waitForSelector('.card:nth-child(6) canvas:visible', {timeout:10000});
    check('vector: 原図への重ね描き', await preview.locator('li').count() === 3);
    await preview.locator('select').selectOption('0');
    await page.waitForFunction(()=>document.querySelector('.card:nth-child(6) .analysis-preview p').textContent.includes('読み順'),null,{timeout:10000});
    check('vector: 本文・表に切り替え', await preview.locator('canvas').isVisible());
    await page.selectOption('#opt-lang','eng');
    await page.setInputFiles('#file', ['direct-image.png','direct-photo.jpg','direct-camera.JPEG'].map(name=>path.join(fixtures,name)));
    await waitOk(9,60000);
    const images=(await outputs()).slice(6);
    check('画像ファイル: PNG/JPG/JPEG 混在 OCR', images.length===3 && images.every(m=>/throughput by week/i.test(m)));
    await page.locator('.card:nth-child(7) summary').click();
    await page.waitForSelector('.card:nth-child(7) canvas:visible',{timeout:10000});
    check('画像ファイル: プレビュー', await page.locator('.card:nth-child(7) canvas').isVisible());
    check('JS エラー・外部通信なし', errors.length === 0, errors.slice(0, 3).join(' / '));
  } finally {
    await browser.close();
    server.close();
  }

  const failed = results.filter((r) => !r.ok);
  console.log(`\n${results.length - failed.length}/${results.length} passed`);
  return failed.length ? 1 : 0;
}

process.exitCode = await main();
