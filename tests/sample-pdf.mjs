/**
 * テスト用の「自前サンプル PDF」を作る。
 *
 * 著作物を使わずにテストできるよう、内容もこのファイルで書いた架空のものだけを使う。
 * 生成するもの:
 *   - buildSamplePdf()            … 見出し・段落・箇条書き・表・キー値の 2 ページ
 *   - buildSamplePdf({password})  … 上記を RC4 40bit で暗号化したもの
 *   - imagesToPdf(images, box)    … 画像だけの PDF（スキャン PDF 相当）
 */

import { createHash } from 'node:crypto';

// --------------------------------------------------------------------------- //
// 最小限の PDF ビルダー
// --------------------------------------------------------------------------- //

const PAD = Buffer.from(
  '28BF4E5E4E758A4164004E56FFFA01082E2E00B6D0683E802F0CA9FE6453697A'.match(/../g).map((h) => parseInt(h, 16)),
);

function padPassword(pw) {
  const b = Buffer.from(String(pw).slice(0, 32), 'latin1');
  if (b.length >= 32) return b.subarray(0, 32);
  return Buffer.concat([b, PAD.subarray(0, 32 - b.length)]);
}

function rc4(key, data) {
  const S = new Uint8Array(256);
  for (let i = 0; i < 256; i++) S[i] = i;
  let j = 0;
  for (let i = 0; i < 256; i++) {
    j = (j + S[i] + key[i % key.length]) & 0xff;
    [S[i], S[j]] = [S[j], S[i]];
  }
  const out = Buffer.alloc(data.length);
  let i = 0;
  j = 0;
  for (let k = 0; k < data.length; k++) {
    i = (i + 1) & 0xff;
    j = (j + S[i]) & 0xff;
    [S[i], S[j]] = [S[j], S[i]];
    out[k] = data[k] ^ S[(S[i] + S[j]) & 0xff];
  }
  return out;
}

function md5(...parts) {
  const h = createHash('md5');
  for (const p of parts) h.update(p);
  return h.digest();
}

function int32le(n) {
  const b = Buffer.alloc(4);
  b.writeInt32LE(n, 0);
  return b;
}

/**
 * 標準セキュリティハンドラ（V=1 / R=2 / 40bit RC4）で暗号化する文書を組み立てる。
 * 文字列・ストリームはすべて RC4、辞書の O/U は仕様どおりに計算する。
 */
function buildEncryptionState(userPassword, ownerPassword, fileId, permissions = -44) {
  const oKey = md5(padPassword(ownerPassword || userPassword)).subarray(0, 5);
  const O = rc4(oKey, padPassword(userPassword)); // 32 bytes
  const key = md5(padPassword(userPassword), O, int32le(permissions), fileId).subarray(0, 5);
  const U = rc4(key, PAD); // 32 bytes (R=2)
  const objectKey = (num) => md5(key, Buffer.from([num & 0xff, (num >> 8) & 0xff, (num >> 16) & 0xff, 0, 0])).subarray(0, 10);
  return {
    O,
    U,
    key,
    permissions,
    encrypt: (num, data) => rc4(objectKey(num), data),
    dict(num) {
      const id = Buffer.from(`${num} 0 R`).toString('latin1');
      void id;
      return (
        `<< /Filter /Standard /V 1 /R 2 /Length 40 ` +
        `/O <${O.toString('hex')}> /U <${U.toString('hex')}> /P ${permissions} >>`
      );
    },
  };
}

/**
 * オブジェクトの配列から PDF を組み立てる。
 * @param {Array<{num:number, body:Buffer|string}>} objects
 */
export function vectorSample() {
  const content = [
    'q 1 0 0 1 20 40 cm',
    '10 90 390 160 re S',
    '25 135 90 50 re S 270 135 100 50 re S',
    'q [5 2] 0 d 115 160 m 260 160 l S Q',
    '260 155 m 270 160 l 260 165 l h f',
    textLine(25,230,'Group A'), textLine(40,155,'Frontend'), textLine(290,155,'Backend'), textLine(168,168,'HTTP:8080'),
    '10 5 220 60 re S 120 5 m 120 65 l S 10 35 m 230 35 l S',
    textLine(20,45,'Unit price'),textLine(140,45,'Count'),textLine(20,15,'3.25'),textLine(145,15,'5'),
    'Q',
  ].join('\n');
  return serializePdf([
    {num:1,body:'<< /Type /Catalog /Pages 2 0 R >>'},
    {num:2,body:'<< /Type /Pages /Kids [3 0 R] /Count 1 >>'},
    {num:3,body:'<< /Type /Page /Parent 2 0 R /MediaBox [0 0 440 320] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>'},
    {num:4,body:`<< /Length ${content.length} >>\nstream\n${content}\nendstream`},
    {num:5,body:'<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>'},
  ],{rootId:1});
}

function serializePdf(objects, { rootId, fileId, encryptId }) {
  const chunks = [Buffer.from('%PDF-1.4\n%\xE2\xE3\xCF\xD3\n', 'latin1')];
  const offsets = new Map();
  let offset = chunks[0].length;
  const sorted = [...objects].sort((a, b) => a.num - b.num);
  for (const obj of sorted) {
    const body = Buffer.isBuffer(obj.body) ? obj.body : Buffer.from(obj.body, 'latin1');
    offsets.set(obj.num, offset);
    const head = Buffer.from(`${obj.num} 0 obj\n`, 'latin1');
    const tail = Buffer.from('\nendobj\n', 'latin1');
    chunks.push(head, body, tail);
    offset += head.length + body.length + tail.length;
  }
  const maxNum = sorted[sorted.length - 1].num;
  const xrefPos = offset;
  let xref = `xref\n0 ${maxNum + 1}\n0000000000 65535 f \n`;
  for (let n = 1; n <= maxNum; n++) {
    const off = offsets.get(n);
    xref += off === undefined ? '0000000000 65535 f \n' : `${String(off).padStart(10, '0')} 00000 n \n`;
  }
  let trailer = `trailer\n<< /Size ${maxNum + 1} /Root ${rootId} 0 R`;
  if (encryptId) trailer += ` /Encrypt ${encryptId} 0 R`;
  if (fileId) trailer += ` /ID [<${fileId.toString('hex')}> <${fileId.toString('hex')}>]`;
  trailer += ` >>\nstartxref\n${xrefPos}\n%%EOF\n`;
  chunks.push(Buffer.from(xref + trailer, 'latin1'));
  return Buffer.concat(chunks);
}

function escapePdfString(s) {
  // WinAnsiEncoding（cp1252）に置き換える。• は 0x95。
  const winAnsi = s
    .replace(/\u2022/g, '\x95')
    .replace(/\u2014/g, '\x97')
    .replace(/\u2013/g, '\x96')
    .replace(/\u201c/g, '\x93')
    .replace(/\u201d/g, '\x94');
  return winAnsi.replace(/\\/g, '\\\\').replace(/\(/g, '\\(').replace(/\)/g, '\\)');
}

/** テキストを絶対座標に置くだけの 1 行（WinAnsi の範囲だけを使う） */
function textLine(x, y, text, size = 11, font = '/F1') {
  return `BT ${font} ${size} Tf 1 0 0 1 ${x} ${y} Tm (${escapePdfString(text)}) Tj ET\n`;
}

// --------------------------------------------------------------------------- //
// サンプル文書（内容はすべてこのファイルで書いた架空のもの）
// --------------------------------------------------------------------------- //

function samplePageContents() {
  const page1 = [
    textLine(72, 760, 'Quarterly Operations Note', 18),
    textLine(72, 730, 'This is a small self-made sample document for pipeline tests.'),
    textLine(72, 712, 'It contains paragraphs, bullet items, and a small table.'),

    // 箇条書き
    textLine(72, 670, '\u2022 First bullet item in the sample document.'),
    textLine(72, 654, '\u2022 Second bullet item that is long enough to wrap onto the next line so we can'),
    textLine(92, 638, 'check how wrapped lines are joined by the layout engine.'),
    textLine(72, 622, '\u2022 Third bullet item: numbers 12, 345 and symbols = + - are kept.'),

    // 見出しと表（列は座標の空きで表現する）
    textLine(72, 580, 'Line items', 13),
    textLine(72, 552, 'Item', 10),
    textLine(240, 552, 'Quantity', 10),
    textLine(360, 552, 'Unit price', 10),
    textLine(72, 536, 'Blue widget', 10),
    textLine(240, 536, '12', 10),
    textLine(360, 536, '3.50', 10),
    textLine(72, 520, 'Green widget', 10),
    textLine(240, 520, '7', 10),
    textLine(360, 520, '1.20', 10),
    textLine(72, 504, 'Yellow gadget', 10),
    textLine(240, 504, '3', 10),
    textLine(360, 504, '9.99', 10),

    // キー値のブロック
    textLine(72, 460, 'Customer: Example Trading Co.'),
    textLine(72, 444, 'Prepared by: Operations Team'),
    textLine(72, 428, 'Note: figures in this document are fictional.'),
  ].join('');

  const page2 = [
    textLine(72, 760, 'Appendix', 16),
    textLine(72, 730, 'This second page exists only so that multi-page extraction can be tested.'),
    textLine(72, 714, 'The layout engine should split the text into separate page sections.'),
    textLine(72, 690, '\u2022 Alpha item'),
    textLine(72, 674, '\u2022 Beta item'),
    textLine(72, 650, 'Contact: someone@example.invalid'),
  ].join('');
  return [page1, page2];
}

/**
 * サンプル PDF を作る。
 * @param {{password?: string}} [opts]
 */
export function buildSamplePdf(opts = {}) {
  const [c1, c2] = samplePageContents();
  const fileId = createHash('md5').update('pdf2llm-sample-document').digest();
  const objects = [];
  const encryption = opts.password ? buildEncryptionState(opts.password, opts.password, fileId) : null;

  const streamObj = (num, content) => {
    const raw = Buffer.from(content, 'latin1');
    const data = encryption ? encryption.encrypt(num, raw) : raw;
    return {
      num,
      body: Buffer.concat([
        Buffer.from(`<< /Length ${data.length} >>\nstream\n`, 'latin1'),
        data,
        Buffer.from('\nendstream', 'latin1'),
      ]),
    };
  };

  objects.push({ num: 1, body: '<< /Type /Catalog /Pages 2 0 R >>' });
  objects.push({ num: 2, body: '<< /Type /Pages /Kids [3 0 R 5 0 R] /Count 2 >>' });
  objects.push({
    num: 3,
    body:
      '<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] ' +
      '/Resources << /Font << /F1 7 0 R >> >> /Contents 4 0 R >>',
  });
  objects.push(streamObj(4, c1));
  objects.push({
    num: 5,
    body:
      '<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] ' +
      '/Resources << /Font << /F1 7 0 R >> >> /Contents 6 0 R >>',
  });
  objects.push(streamObj(6, c2));
  objects.push({ num: 7, body: '<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>' });

  let encryptId = null;
  if (encryption) {
    encryptId = 8;
    objects.push({ num: encryptId, body: encryption.dict(encryptId) });
  }
  return serializePdf(objects, { rootId: 1, fileId: encryption ? fileId : null, encryptId });
}

/** 画像だけの PDF（スキャン PDF 相当）を組み立てる。 */
export function imagesToPdf(images, mediaBox) {
  // mediaBox は [x0, y0, x1, y1] （ふつう x0=y0=0）
  const mbW = mediaBox[2] - mediaBox[0];
  const mbH = mediaBox[3] - mediaBox[1];
  const objects = [];
  let next = 1;
  const add = (body) => {
    const num = next++;
    objects.push({ num, body });
    return num;
  };
  const catalogId = add('<< /Type /Catalog /Pages 2 0 R >>');
  const pagesId = add('<< /Type /Pages /Kids [] /Count 0 >>');
  const pageIds = [];
  for (const img of images) {
    const pageId = add(null);
    const imgId = add(
      Buffer.concat([
        Buffer.from(
          `<< /Type /XObject /Subtype /Image /Width ${img.width} /Height ${img.height} ` +
            `/ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length ${img.data.length} >>\nstream\n`,
        ),
        img.data,
        Buffer.from('\nendstream'),
      ]),
    );
    const content = `q ${mbW} 0 0 ${mbH} 0 0 cm /Im0 Do Q\n`;
    const contentId = add(
      Buffer.concat([
        Buffer.from(`<< /Length ${content.length} >>\nstream\n`, 'latin1'),
        Buffer.from(content, 'latin1'),
        Buffer.from('endstream', 'latin1'),
      ]),
    );
    objects[objects.indexOf(objects.find((o) => o.num === pageId))].body =
      `<< /Type /Page /Parent ${pagesId} 0 R /MediaBox [0 0 ${mbW} ${mbH}] ` +
      `/Resources << /XObject << /Im0 ${imgId} 0 R >> >> /Contents ${contentId} 0 R >>`;
    pageIds.push(pageId);
  }
  objects[objects.indexOf(objects.find((o) => o.num === pagesId))].body =
    `<< /Type /Pages /Kids [${pageIds.map((id) => `${id} 0 R`).join(' ')}] /Count ${pageIds.length} >>`;
  void catalogId;
  return serializePdf(objects, { rootId: 1 });
}

/**
 * テキストと図版（JPEG）が同じページに載っている PDF。
 * 「本文ページに貼り込まれた図を OCR する」経路のテスト用。
 */
export function buildTextAndImagePdf(jpeg, { pxWidth, pxHeight, mediaBox = [0, 0, 595, 842] } = {}) {
  const mbW = mediaBox[2] - mediaBox[0];
  const mbH = mediaBox[3] - mediaBox[1];
  const figW = 360;
  const figH = Math.round((figW * pxHeight) / pxWidth);
  const figY = 520;

  const content = [
    textLine(72, 780, 'Figure demo page', 18),
    textLine(72, 748, 'This page has paragraph text and an embedded figure.'),
    textLine(72, 730, 'The figure below is a raster image that has its own labels.'),
    `q ${figW} 0 0 ${figH} 72 ${figY} cm /Im0 Do Q\n`,
    textLine(72, 480, 'Text below the figure closes the page.'),
  ].join('');

  const objects = [
    { num: 1, body: '<< /Type /Catalog /Pages 2 0 R >>' },
    { num: 2, body: '<< /Type /Pages /Kids [3 0 R] /Count 1 >>' },
    {
      num: 3,
      body:
        `<< /Type /Page /Parent 2 0 R /MediaBox [0 0 ${mbW} ${mbH}] ` +
        '/Resources << /Font << /F1 6 0 R >> /XObject << /Im0 4 0 R >> >> /Contents 5 0 R >>',
    },
    {
      num: 4,
      body: Buffer.concat([
        Buffer.from(
          `<< /Type /XObject /Subtype /Image /Width ${pxWidth} /Height ${pxHeight} ` +
            `/ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length ${jpeg.length} >>\nstream\n`,
        ),
        jpeg,
        Buffer.from('\nendstream'),
      ]),
    },
    {
      num: 5,
      body: Buffer.concat([
        Buffer.from(`<< /Length ${Buffer.byteLength(content, 'latin1')} >>\nstream\n`, 'latin1'),
        Buffer.from(content, 'latin1'),
        Buffer.from('endstream', 'latin1'),
      ]),
    },
    { num: 6, body: '<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>' },
  ];
  return serializePdf(objects, { rootId: 1 });
}
