import test from 'node:test';
import assert from 'node:assert/strict';
import { createCanvas } from '@napi-rs/canvas';
import { structurePage, removeRepeatedMargins, captionFor } from '../docs/site/lib/layout.js';
import { ruledTables } from '../docs/site/lib/tables.js';
import { rasterGeometry } from '../docs/site/lib/bitmap-diagram.js';
import { recoverGraph } from '../docs/site/lib/graph.js';
import { convertPdf } from '../docs/site/lib/convert.js';
import { vectorSample } from './sample-pdf.mjs';
import { loadDocument, createNodeEnv } from '../node/env-node.js';
import { projectIcon } from '../docs/site/lib/analyze.js';
import { describeTile } from '../docs/site/lib/icon-features.js';
import { rankTile } from '../docs/site/lib/icons.js';
import index from '../docs/site/lib/icon-index.js';

const word = (x, y, text, width = 100, extra = {}) => ({
  x0: x,
  y0: y,
  x1: x + width,
  y1: y + 10,
  text,
  ...extra,
});

test('real PDF operators yield a dashed directed edge, translated boxes and a ruled table', async () => {
  const doc = await loadDocument(new Uint8Array(vectorSample()));
  try {
    const env = createNodeEnv();
    const result = await convertPdf(doc, { ocrMode: 'never' }, env);
    const page = result.pages[0];
    assert.deepEqual(page.tables[0].rows, [
      ['Unit price', 'Count'],
      ['3.25', '5'],
    ]);
    assert.equal(page.tables[0].source, 'rules');
    assert.equal(page.graphs.length, 1);
    const { nodes, edges } = page.graphs[0];
    assert.equal(edges.length, 1);
    assert.equal(edges[0].direction, 'forward');
    assert.equal(edges[0].dashed, true);
    assert.equal(edges[0].label, 'HTTP:8080');
    assert.deepEqual(nodes[0].bbox, [45, 95, 135, 145]);
    assert.equal(nodes.find((n) => n.id === nodes[0].parent).label, 'Group A');
    assert.match(page.markdown, /Frontend/);
    const plain = await convertPdf(doc, { diagrams: false, tables: false, ocrMode: 'never' }, env);
    assert.doesNotMatch(plain.markdown, /mermaid|\| ---/);
  } finally {
    await doc.loadingTask.destroy();
  }
});

test('merged header and wrapped cell preserve their own rows', () => {
  const h = [0, 30, 60].map((y) => [
    [0, y],
    [200, y],
  ]);
  const v = [0, 100, 200].map((x) => [
    [x, x === 100 ? 30 : 0],
    [x, 60],
  ]);
  const words = [
    word(60, 4, 'Sales', 80),
    word(5, 32, 'New', 24),
    word(5, 46, 'York', 32),
    word(120, 32, '50', 12),
  ];
  const [{ info }] = ruledTables([...v, ...h], words);
  assert.match(info.markdown, /<td colspan="2">Sales/);
  assert.equal(info.rows[1][0], 'New\nYork');
  assert.equal(ruledTables([...v, ...h.slice(1)], words).length, 0);
});

test('spanning heading and bilingual prose columns retain reading order', () => {
  const words = [word(15, 10, '第1章 概要', 420, { fontSize: 22 })];
  for (let i = 0; i < 5; i++) {
    words.push(
      word(15, 40 + 14 * i, `左側の段落を順番に読みます。${i}`, 180, { fontSize: 10 }),
      word(245, 40 + 14 * i, `Read this after the left column ${i}.`, 185, { fontSize: 10 }),
    );
  }
  const { markdown, tables } = structurePage(words, 450, 600);
  assert.ok(markdown.startsWith('### 第1章'));
  assert.ok(markdown.indexOf('ます。4') < markdown.indexOf('Read this'));
  assert.equal(tables.length, 0);
});

test('monospace indentation survives and does not turn into table cells', () => {
  const { markdown } = structurePage(
    [word(12, 0, 'if a:', 30, { mono: true }), word(36, 15, 'call()', 36, { mono: true })],
    200,
    200,
  );
  assert.match(markdown, /```\nif a:\n    call\(\)\n```/);
});

test('only repeated isolated margin blocks are marked; a unique title is retained', () => {
  const pages = [1, 2, 3, 4].map((page) => ({
    page,
    height: 800,
    markdown: `## ページ ${page}\n\nManual\n\nContent ${page}`,
    blocks: [
      { type: 'body', bbox: [10, 0, 300, 20], markdown: 'Manual' },
      { type: 'body', bbox: [10, 100, 300, 110], markdown: `Content ${page}` },
    ],
  }));
  removeRepeatedMargins(pages);
  assert.equal(pages[0].blocks[0].omitted, 'repeated-margin');
  assert.equal(pages[0].blocks[1].omitted, undefined);
});

test('margin filtering does not remove identical text in the body', async () => {
  const page = { getViewport: () => ({ width: 600, height: 800 }) };
  const env = {
    extractWords: () => [word(10, 5, 'Manual'), word(10, 170, 'Manual'), word(10, 780, 'Footer')],
  };
  const doc = { numPages: 3, getPage: () => page };
  const a = await convertPdf(doc, { removeMargins: true }, env);
  assert.equal(a.pages[0].markdown, '## ページ 1\n\nManual');
  assert.equal(a.pages[0].blocks[2].markdown, 'Footer');
  const b = await convertPdf(doc, {}, env);
  assert.match(b.pages[0].markdown, /Footer/);
});

test('caption must be near and unambiguous', () => {
  const words = [word(10, 105, '図3: システム図')];
  assert.equal(captionFor(words, [0, 0, 200, 100]), '図3: システム図');
  assert.equal(captionFor([...words, word(10, 120, 'Figure 4')], [0, 0, 200, 100]), null);
});

test('short valid title does not trigger page OCR; empty forced OCR preserves it', async () => {
  const page = { getViewport: () => ({ width: 100, height: 150 }) };
  const doc = { numPages: 1, getPage: () => page };
  let calls = 0;
  const env = {
    extractWords: () => [word(0, 10, '表紙')],
    renderPage: () => ({}),
    ocrImage: () => {
      calls++;
      return '';
    },
  };
  const a = await convertPdf(doc, {}, env);
  assert.equal(calls, 0);
  assert.match(a.markdown, /表紙/);
  const b = await convertPdf(doc, { ocrMode: 'always' }, env);
  assert.equal(calls, 1);
  assert.match(b.markdown, /表紙/);
});

test('a T branch with two confirmed heads is not a crossing', () => {
  const graph = recoverGraph({
    boxes: [
      [0, 60, 50, 100],
      [200, 0, 250, 40],
      [200, 120, 250, 160],
    ].map((bbox) => ({ bbox })),
    lines: [
      [
        [50, 80],
        [125, 80],
      ],
      [
        [125, 20],
        [125, 140],
      ],
      [
        [125, 20],
        [200, 20],
      ],
      [
        [125, 140],
        [200, 140],
      ],
    ].map((points) => ({ points })),
    heads: [20, 140].map((y) => ({ tip: [200, y], base: [190, y] })),
    words: [word(10, 70, 'A', 10), word(215, 15, 'B', 10), word(215, 135, 'C', 10)],
  });
  assert.equal(graph.edges.length, 2);
  assert.ok(graph.edges.every((e) => e.branch && e.direction === 'forward'));
});

test('raster graphic with two generic boxes and an arrow does not require AWS labels', () => {
  const canvas = createCanvas(300, 100),
    ctx = canvas.getContext('2d');
  ctx.fillStyle = 'white';
  ctx.fillRect(0, 0, 300, 100);
  ctx.lineWidth = 2;
  ctx.strokeRect(10, 15, 70, 70);
  ctx.strokeRect(220, 15, 70, 70);
  ctx.fillStyle = 'black';
  ctx.fillRect(83, 49, 123, 2);
  ctx.beginPath();
  ctx.moveTo(205, 43);
  ctx.lineTo(217, 50);
  ctx.lineTo(205, 57);
  ctx.closePath();
  ctx.fill();
  const pixels = ctx.getImageData(0, 0, 300, 100),
    geometry = rasterGeometry(pixels);
  const g = recoverGraph({ ...geometry, words: [word(28, 45, 'Input', 40), word(235, 45, 'Output', 40)] });
  assert.equal(g.edges.length, 1);
  assert.equal(g.edges[0].direction, 'forward');
});

test('descriptor lookup, empty colour tile rejection and placement coordinates', () => {
  const [name, rgb, v] = index.find(([name]) => name === 'AWS Lambda');
  assert.equal(rankTile({ rgb, vector: new Int8Array(Buffer.from(v, 'base64')) })[0][0], name);
  const c = createCanvas(48, 48),
    ctx = c.getContext('2d');
  ctx.fillStyle = 'orange';
  ctx.fillRect(0, 0, 48, 48);
  assert.equal(describeTile(ctx.getImageData(0, 0, 48, 48), [0, 0, 48, 48]), null);
  assert.deepEqual(
    projectIcon({ bbox: [2, 4, 98, 96] }, 100, 100, [50, 50, 100, 100]).bbox,
    [51, 52, 99, 98],
  );
});
