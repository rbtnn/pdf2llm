#!/usr/bin/env node
/**
 * テスト用フィクスチャを自前で生成する（著作物・既存 PDF は一切使わない）。
 *
 *   node tests/make-fixtures.mjs
 *
 * 生成物（tests/fixtures/）:
 *   sample.pdf                 テキスト + 箇条書き + 表（2 ページ）
 *   sample-encrypted.pdf       上記をパスワード付きにしたもの
 *   sample-encrypted.password  そのパスワード（テストで使う）
 *   scanned-sample.pdf         sample.pdf 1 ページ目を画像にした「画像だけの PDF」
 *   figure-sample.pdf          テキスト + 埋め込み図版（画像 OCR 用）
 */

import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { createCanvas, GlobalFonts } from '@napi-rs/canvas';
import { pdfjs, pdfjsAssetPaths } from '../node/env-node.js';
import { renderPageToCanvas } from '../docs/site/lib/pdftext.js';
import { buildSamplePdf, imagesToPdf, buildTextAndImagePdf, vectorSample } from './sample-pdf.mjs';

const here = path.dirname(fileURLToPath(import.meta.url));
const fixtures = path.join(here, 'fixtures');
fs.mkdirSync(fixtures, { recursive: true });

const password = 'sample-password';
fs.writeFileSync(path.join(fixtures, 'vector.pdf'), vectorSample());

// 1) テキスト + 表のサンプル
const sample = buildSamplePdf();
fs.writeFileSync(path.join(fixtures, 'sample.pdf'), sample);
console.log(`wrote sample.pdf (${(sample.length / 1024).toFixed(1)} kB)`);

// 2) パスワード付きサンプル
const encrypted = buildSamplePdf({ password });
fs.writeFileSync(path.join(fixtures, 'sample-encrypted.pdf'), encrypted);
fs.writeFileSync(path.join(fixtures, 'sample-encrypted.password'), `${password}\n`);
console.log(`wrote sample-encrypted.pdf (${(encrypted.length / 1024).toFixed(1)} kB)`);

// 3) 画像だけの PDF（スキャン PDF 相当）: sample.pdf 1 ページ目をラスタライズ
{
  const doc = await pdfjs.getDocument({
    data: new Uint8Array(sample).slice(),
    verbosity: 0,
    isEvalSupported: false,
    useSystemFonts: false,
    disableFontFace: true,
    ...pdfjsAssetPaths(),
  }).promise;
  const page = await doc.getPage(1);
  const canvas = await renderPageToCanvas(page, 150, createCanvas);
  const jpeg = canvas.toBuffer('image/jpeg', 85);
  const scanned = imagesToPdf([{ width: canvas.width, height: canvas.height, data: jpeg }], [0, 0, 595, 842]);
  fs.writeFileSync(path.join(fixtures, 'scanned-sample.pdf'), scanned);
  console.log(`wrote scanned-sample.pdf (${(scanned.length / 1024).toFixed(1)} kB)`);
  await doc.loadingTask?.destroy?.();
}

// 4) テキスト + 埋め込み図版（図の中の文字を OCR する経路のテスト用）
{
  GlobalFonts.registerFromPath(path.join(pdfjsAssetPaths().standardFontDataUrl,'LiberationSans-Regular.ttf'), 'FixtureSans');
  const w = 600;
  const h = 220;
  const canvas = createCanvas(w, h);
  const ctx = canvas.getContext('2d');
  ctx.fillStyle = '#ffffff';
  ctx.fillRect(0, 0, w, h);
  ctx.fillStyle = '#111111';
  ctx.font = '26px FixtureSans';
  ctx.fillText('Figure A: throughput by week', 20, 48);
  ctx.font = '20px FixtureSans';
  ctx.fillText('Week 1   12.5', 30, 100);
  ctx.fillText('Week 2   18.0', 30, 140);
  ctx.fillText('Week 3   21.5', 30, 180);
  const jpeg = canvas.toBuffer('image/jpeg', 92);
  fs.writeFileSync(path.join(fixtures, 'direct-image.png'), canvas.toBuffer('image/png'));
  fs.writeFileSync(path.join(fixtures, 'direct-photo.jpg'), jpeg);
  fs.writeFileSync(path.join(fixtures, 'direct-camera.JPEG'), jpeg);
  const figPdf = buildTextAndImagePdf(jpeg, { pxWidth: w, pxHeight: h });
  fs.writeFileSync(path.join(fixtures, 'figure-sample.pdf'), figPdf);
  console.log(`wrote figure-sample.pdf (${(figPdf.length / 1024).toFixed(1)} kB)`);
}

console.log(`\nfixtures ready: ${path.relative(path.resolve(here, '..'), fixtures)}/`);
