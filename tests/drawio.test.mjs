import { test } from 'node:test';
import assert from 'node:assert/strict';
import { deflateRawSync, deflateSync, crc32 } from 'node:zlib';
import { createCanvas } from '@napi-rs/canvas';
import { readFileSync } from 'node:fs';
import { convertDrawio, convertImage, convertPdf } from '../docs/site/lib/convert.js';
import { createNodeEnv, loadDocument, pdfjs } from '../node/env-node.js';
import { imagePlacements } from '../docs/site/lib/pdftext.js';

const source = readFileSync(new URL('./architecture.drawio', import.meta.url), 'utf8');
const bytes = (text) => new TextEncoder().encode(text);
const env = createNodeEnv();
const raw = source.match(/<mxGraphModel>.*<\/mxGraphModel>/s)[0];
const compressed = deflateRawSync(encodeURIComponent(raw)).toString('base64');

// Small valid PDF with a Subject or a compressed XML attachment, exercising pdf.js itself.
function pdf(attachment) {
  const payload = `<mxfile><diagram>${compressed}</diagram></mxfile>`;
  const objects = [
    `<< /Type /Catalog /Pages 2 0 R ${attachment ? '/Names << /EmbeddedFiles << /Names [(diagram.drawio) 5 0 R] >> >>' : ''} >>`,
    '<< /Type /Pages /Kids [3 0 R] /Count 1 >>',
    '<< /Type /Page /Parent 2 0 R /MediaBox [0 0 600 800] /Resources << >> >>',
    `<< /Subject (${attachment ? 'Other' : encodeURIComponent(payload)}) >>`,
    '<< /Type /Filespec /F (diagram.drawio) /EF << /F 6 0 R >> >>',
    `<< /Type /EmbeddedFile /Subtype /application#2Fvnd.jgraph.mxfile /Length ${payload.length} >>\nstream\n${payload}\nendstream`,
  ];
  let data = '%PDF-1.7\n';
  let xref = 'xref\n0 7\n0000000000 65535 f \n';
  objects.forEach((obj, i) => {
    xref += `${String(data.length).padStart(10, '0')} 00000 n \n`;
    data += `${i + 1} 0 obj\n${obj}\nendobj\n`;
  });
  return bytes(
    `${data}${xref}trailer\n<< /Size 7 /Root 1 0 R /Info 4 0 R >>\nstartxref\n${data.length}\n%%EOF`,
  );
}

test('uncompressed XML: keep group, wrapped label, edge label; exclude hidden layers', async () => {
  const result = await convertDrawio(bytes(source), {}, env);
  const d = result.pages[0].diagram;
  assert.equal(d.nodes.length, 3);
  assert.equal(d.nodes[1].parent, 'v');
  assert.equal(d.nodes[1].service, 'Amazon EC2');
  assert.equal(d.edges[0].label, 'TCP:5432');
  assert.match(result.markdown, /N2 → N3（破線）TCP:5432/);
  assert.doesNotMatch(result.markdown, /Invisible/);
});

test('generic draw.io: ordinary flowchart and unrelated labels do not activate AWS mapping', async () => {
  const file = `<mxGraphModel><root><mxCell id="0"/><mxCell id="1" parent="0"/>
    <mxCell id="a" parent="1" vertex="1" value="申請" style="shape=mxgraph.other.lambda;"/>
    <mxCell id="b" parent="1" vertex="1" value="承認？" style="rhombus;"/>
    <mxCell id="c" edge="1" source="a" target="b" parent="1" value="提出"/>
  </root></mxGraphModel>`;
  const result = await convertDrawio(bytes(file), {}, env);
  assert.match(result.markdown, /承認？ \| rhombus/);
  assert.match(result.markdown, /N1 → N2（実線）提出/);
  assert.doesNotMatch(result.markdown, /AWS|Amazon/);
});

test('ordinary PDF retains body, table cell spaces, and does not generate diagram guesses', async () => {
  const doc = await loadDocument(
    new Uint8Array(readFileSync(new URL('./fixtures/sample.pdf', import.meta.url))),
  );
  try {
    const result = await convertPdf(doc, { ocrMode: 'never' }, env);
    assert.equal(result.pages.length, 2);
    assert.equal(result.pages[0].tables[0].rows[1][0], 'Blue widget');
    assert.match(result.markdown, /Quarterly Operations Note/);
    assert.doesNotMatch(result.markdown, /AWS|Amazon|draw\.io|mermaid/);
  } finally {
    await doc.loadingTask.destroy();
  }
});

test('read a draw.io SVG content attribute without rendering its contents', async () => {
  const encoded = source.replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('"', '&quot;');
  const svg = bytes(`<svg xmlns="http://www.w3.org/2000/svg" content="${encoded}"/>`);
  const result = await convertDrawio(svg, {}, env);
  assert.match(result.markdown, /subgraph N1/);
  assert.match(result.markdown, /Amazon EC2/);
});

for (const type of ['tEXt', 'zTXt'])
  test(`read editable PNG ${type}`, async () => {
    const image = createCanvas(5, 5).toBuffer('image/png');
    const text = bytes(encodeURIComponent(source));
    const data = Buffer.concat([
      Buffer.from('mxGraphModel\0'),
      type === 'zTXt' ? Buffer.concat([Buffer.of(0), deflateSync(text)]) : text,
    ]);
    const chunk = Buffer.alloc(data.length + 12);
    chunk.writeUInt32BE(data.length);
    chunk.write(type, 4);
    data.copy(chunk, 8);
    chunk.writeUInt32BE(crc32(chunk.subarray(4, -4)), chunk.length - 4);
    const packed = Buffer.concat([image.subarray(0, -12), chunk, image.subarray(-12)]);
    const result = await convertDrawio(packed, {}, env);
    const automatic = await convertImage(packed, {}, env);
    assert.equal(automatic.pages[0].source, 'drawio');
    assert.equal(automatic.markdown, result.markdown);
    assert.match(result.markdown, /TCP:5432/);
    await assert.rejects(() => convertDrawio(image, {}, env), /編集データ/);
  });

test('transparent PNG uses a white background, supports no OCR, rejects non-images', async () => {
  const png = createCanvas(64, 48).toBuffer('image/png');
  const canvas = await env.decodeImage(png);
  assert.deepEqual([...canvas.getContext('2d').getImageData(0, 0, 1, 1).data], [255, 255, 255, 255]);
  const result = await convertImage(png, { ocrMode: 'never' }, { decodeImage: env.decodeImage });
  assert.equal(result.pages[0].input, 'image');
  assert.equal(result.stats.ocrPages, 0);
  await assert.rejects(() => convertImage(bytes('not an image'), {}, env), /PNG .*JPEG/);
});

test('multiple sheets, compressed XML and page filtering', async () => {
  const file = source.replace('</mxfile>', `<diagram name="Second">${compressed}</diagram></mxfile>`);
  const result = await convertDrawio(bytes(file), { pageRange: '2' }, env);
  assert.equal(result.pageCount, 2);
  assert.equal(result.pages.length, 1);
  assert.match(result.markdown, /Second/);
  assert.doesNotMatch(result.markdown, /Web 構成/);
});

for (const [name, style, expected] of [
  ['reverse', 'startArrow=block;endArrow=none', '←'],
  ['both', 'startArrow=block;endArrow=block', '↔'],
  ['none', 'endArrow=none', '―'],
]) {
  test(`arrow: ${name}`, async () => {
    const file = source.replace('endArrow=classic', style);
    const result = await convertDrawio(bytes(file), {}, env);
    assert.equal(result.pages[0].diagram.edges[0].direction, name);
    assert.ok(result.markdown.includes(`N2 ${expected} N3`));
  });
}

test('preserve four independent EC2 placements across two groups and a Japanese edge label', async () => {
  const file = readFileSync(new URL('./two-zones.drawio', import.meta.url));
  const result = await convertDrawio(file, {}, env);
  const graph = result.pages[0].diagram;
  assert.deepEqual(
    graph.nodes.filter((n) => n.service === 'Amazon EC2').map((n) => n.parent),
    ['priv1', 'priv1', 'priv2', 'priv2'],
  );
  assert.ok(graph.edges.some((e) => e.label.includes('レプリケーション') && e.dashed));
});

test('unconnected edge is not invented in Mermaid', async () => {
  const result = await convertDrawio(bytes(source.replace('target="db"', '')), {}, env);
  assert.match(result.markdown, /接続先不明/);
  assert.doesNotMatch(result.markdown, /-\.->/);
});

for (const attachment of [true, false]) {
  test(`PDF ${attachment ? 'attachment' : 'Subject'}: extract without assigning PDF page`, async () => {
    const doc = await loadDocument(pdf(attachment));
    try {
      const result = await convertPdf(doc, { ocrMode: 'never' }, env);
      assert.equal(result.diagrams.length, 1);
      assert.match(result.markdown, /Amazon EC2/);
      assert.doesNotMatch(result.pages[0].markdown, /EC2/);
      const limited = await convertPdf(doc, { ocrMode: 'never', pageRange: '1' }, env);
      assert.equal(limited.diagrams.length, 0);
    } finally {
      await doc.loadingTask.destroy();
    }
  });
}

test('figure alt retained, links omitted; never disables both OCR paths', async () => {
  const page = {
    getViewport: () => ({ width: 500, height: 700 }),
    getStructTree: () => ({
      children: [
        { role: 'Figure', alt: 'Diagram of service flow' },
        { role: 'Link', alt: 'Other link' },
      ],
    }),
  };
  const doc = { numPages: 1, getPage: () => page };
  let calls = 0;
  const result = await convertPdf(
    doc,
    { ocrMode: 'never' },
    {
      extractWords: () => [],
      extractImages: () => {
        calls++;
        return [];
      },
      renderPage: () => calls++,
    },
  );
  assert.equal(calls, 0);
  assert.deepEqual(result.pages[0].figureAlt, ['Diagram of service flow']);
});

test('separate placements of an identical image with nested transforms', () => {
  const { OPS, Util } = pdfjs;
  const ops = {
    fnArray: [OPS.save, OPS.transform, OPS.paintImageXObject, OPS.restore, OPS.paintImageXObjectRepeat],
    argsArray: [null, [50, 0, 0, 30, 10, 40], ['logo'], null, ['logo', 20, 25, [80, 90, 120, 90]]],
  };
  assert.deepEqual(imagePlacements(ops, [1, 0, 0, -1, 0, 200], OPS, Util.transform).get('logo'), [
    [10, 130, 60, 160],
    [80, 85, 100, 110],
    [120, 85, 140, 110],
  ]);
});
