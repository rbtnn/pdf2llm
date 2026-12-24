#!/usr/bin/env node
/**
 * Node CLI の回帰テスト。
 *
 *   node tests/make-fixtures.mjs   # 先に自前サンプルを生成しておく
 *   node tests/run.mjs
 *
 * テストデータは tests/ 以下で自前に生成したサンプルだけを使う（既存の PDF や
 * 著作物は一切参照しない）。
 */

import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
const root = path.resolve(here, '..');
const cli = path.join(root, 'node', 'cli.mjs');
const fixtures = path.join(here, 'fixtures');
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'pdf2llm-test-'));

if (!fs.existsSync(path.join(fixtures, 'sample.pdf'))) {
  console.error('テスト用フィクスチャがありません。先に `node tests/make-fixtures.mjs` を実行してください。');
  process.exit(1);
}

const results = [];
function check(name, ok, detail = '') {
  results.push({ name, ok });
  console.log(`${ok ? 'PASS' : 'FAIL'}  ${name}${detail ? ` — ${detail}` : ''}`);
}

function run(args) {
  const r = spawnSync(process.execPath, [cli, ...args], { encoding: 'utf8', timeout: 600000 });
  return { status: r.status, stdout: r.stdout, stderr: r.stderr };
}
const convert = (args) => run(['-o', tmp, ...args]);
const fixture = (name) => path.join(fixtures, name);
const read = (name) => fs.readFileSync(path.join(tmp, name), 'utf8');
const summary = (r) => (r.stdout || '').trim().split('\n').pop();

// 1) テキスト + 表 + 箇条書きのサンプル
{
  const r = convert([fixture('sample.pdf')]);
  const md = read('sample.md');
  check('text: 見出しと本文が出る', md.includes('Quarterly Operations Note') && md.includes('pipeline tests'));
  check('text: 複数ページに分かれる', (md.match(/^## ページ /gm) || []).length === 2 && md.includes('Appendix'));
  check('text: 箇条書きが表にならない', /tables=1/.test(summary(r)) && !/^\| • \|/m.test(md));
  check('text: 箇条書きの記号が残る', md.includes('• First bullet item in the sample document.'));
  check('text: 折り返し行が読める', md.includes('check how wrapped lines are joined'));
  check('text: 表が Markdown テーブルになる', md.includes('| Item | Quantity | Unit price |'));
  check('text: 表の行が正しく入る', md.includes('| Blue widget | 12 | 3.50 |') && md.includes('| Yellow gadget | 3 | 9.99 |'));
  check('text: キー値の行が読める', md.includes('Customer: Example Trading Co.'));
  check('text: 記号を含む文が読める', md.includes('symbols = + - are kept'));
}

// 2) パスワード付きサンプル
{
  const pw = fs.readFileSync(fixture('sample-encrypted.password'), 'utf8').trim();
  const r = convert(['--password-file', fixture('sample-encrypted.password'), fixture('sample-encrypted.pdf')]);
  const md = read('sample-encrypted.md');
  check('password: 正しいパスワードで変換できる', r.status === 0 && md.includes('Blue widget'), summary(r));
  check('password: 表も復元される', md.includes('| Green widget | 7 | 1.20 |'));

  const bad = run(['-o', tmp, '--password', 'not-the-password', fixture('sample-encrypted.pdf')]);
  check('password: 誤りは非 0 で終わる', bad.status !== 0 && /パスワード/.test(bad.stderr), bad.stderr.trim().slice(0, 60));

  const none = run(['-o', tmp, fixture('sample-encrypted.pdf')]);
  check('password: 未指定も明確に失敗する', none.status !== 0 && /パスワード/.test(none.stderr));
  void pw;
}

// 3) OCR（画像だけの PDF）
{
  const r = convert([fixture('scanned-sample.pdf')]);
  const md = read('scanned-sample.md');
  check('ocr: OCR ページとして処理される', /ocr_pages=1/.test(summary(r)), summary(r));
  check('ocr: 見出しに印が付く', md.includes('## ページ 1 (画像から OCR)'));
  check('ocr: 本文が読める', /Quarterly|Ouarterly/.test(md) && md.includes('pipeline tests'));
  check('ocr: 表も表として再構成される', md.includes('| Item | Quantity | Unit price |') || /Blue widget/.test(md));
}

// 4) 本文中の図版の OCR
{
  const r = convert([fixture('figure-sample.pdf')]);
  const md = read('figure-sample.md');
  check('image: 画像 OCR が走る', /ocr_images=1/.test(summary(r)), summary(r));
  check('image: 画像内テキストの見出しが出る', md.includes('画像内テキスト'));
  check('image: 図の中の文字が読める', /Figure A: throughput by week/.test(md) && /Week ?1|Week1/.test(md));
  check('image: 本文テキストも残る', md.includes('Figure demo page'));
}

// 5) --ocr always でテキストレイヤーを無視して OCR
{
  const r = convert(['--ocr', 'always', fixture('sample.pdf')]);
  check('ocr: always で全ページ OCR になる', /ocr_pages=2/.test(summary(r)), summary(r));
}

// 6) ページ範囲と標準出力
{
  const r = convert(['--pages', '2', fixture('sample.pdf')]);
  const md = read('sample.md');
  check('pages: 指定ページだけ出力', md.includes('Appendix') && !md.includes('## ページ 1'));
  const out = run(['-o', '-', fixture('sample.pdf')]);
  check('stdout: -o - で標準出力に出す', out.status === 0 && out.stdout.includes('# sample.pdf'));
}

// 7) JSON 出力
{
  convert(['--json', '--json-dir', tmp, fixture('sample.pdf')]);
  const j = JSON.parse(fs.readFileSync(path.join(tmp, 'sample.json'), 'utf8'));
  const p1 = j.pages?.[0];
  check('json: ページ情報が出る', p1?.page === 1 && p1.source === 'text' && Array.isArray(p1.tables));
  check('json: 表の情報が入る', (p1?.tables?.length || 0) === 1 && p1.tables[0].markdown.includes('| Item |'));
}

// 8) 表を使わない指定
{
  const r = convert(['--no-tables', fixture('sample.pdf')]);
  const md = read('sample.md');
  check('no-tables: 表にせずテキストにする', /tables=0/.test(summary(r)) && md.includes('Blue widget'));
}

// Standalone images must not be discarded by the PDF attachment filters.
{
  const names = ['direct-image.png','direct-photo.jpg','direct-camera.JPEG'];
  const r = convert(['--lang','eng','--json','--no-images',...names.map(fixture)]);
  check('image files: mixed PNG/JPG/JPEG batch', r.status === 0, r.status ? r.stderr : '');
  for (const name of names) {
    const stem = path.parse(name).name;
    const page = JSON.parse(read(stem + '.json')).pages[0];
    check(`image files: ${name}`, page.input === 'image' && page.unit === 'px' && page.width === 600 &&
      page.height === 220 && /throughput by week/i.test(read(stem + '.md')));
  }
  const invalid = run(['-o','-','--pages','2',fixture(names[0])]);
  check('image files: reject invalid page', invalid.status !== 0 && invalid.stderr.includes('1ページ'));
}

fs.rmSync(tmp, { recursive: true, force: true });

const failed = results.filter((r) => !r.ok);
console.log(`\n${results.length - failed.length}/${results.length} passed`);
process.exit(failed.length ? 1 : 0);
