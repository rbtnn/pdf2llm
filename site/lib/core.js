/**
 * pdf2llm core — 単語ボックスから「行・段落・表」を再構成する純粋関数群。
 *
 * ブラウザ（GitHub Pages のクライアントサイド JS）と Node CLI の両方から
 * 同じ関数を使う。DOM / Node 依存の API は一切使わない。
 *
 * 座標系は「ページの左上が原点、単位は pt」で統一する。
 * 単語は { x0, y0, x1, y1, text }。
 */

export function median(arr) {
  const a = arr.filter((v) => Number.isFinite(v)).sort((x, y) => x - y);
  if (!a.length) return 0;
  const mid = a.length >> 1;
  return a.length % 2 ? a[mid] : (a[mid - 1] + a[mid]) / 2;
}

export function isCjk(ch) {
  if (!ch) return false;
  const o = ch.codePointAt(0);
  return (
    (o >= 0x3000 && o <= 0x30ff) || // 記号・かな
    (o >= 0x3400 && o <= 0x9fff) || // 漢字
    (o >= 0xf900 && o <= 0xfaff) ||
    (o >= 0xff00 && o <= 0xff60) || // 全角形
    (o >= 0xffe0 && o <= 0xffe6) ||
    (o >= 0x20000 && o <= 0x2ffff)
  );
}

/** ASCII の記号（= + - など）。CJK の約物は対象外。 */
function isSym(ch) {
  if (!ch) return false;
  const o = ch.codePointAt(0);
  return o < 0x3000 && !/[\p{L}\p{N}]/u.test(ch) && !/\s/.test(ch);
}

/** その語の中での 1 文字の平均幅（フォントサイズに近い）。 */
function wordCharWidth(w) {
  const n = [...w.text].length;
  return n > 0 ? (w.x1 - w.x0) / n : 8;
}

function separator(left, right, gap, charW, cjkGap) {
  if (gap <= 0.1 * charW) return '';
  if (!isCjk(left) && !isCjk(right)) {
    if (gap <= 1.15 * charW) return ' ';
    if (gap <= 3.0 * charW) return '  ';
    return '    ';
  }
  if (gap <= cjkGap * charW) {
    // 記号が境界なら、PDF 側で入っていた空白を 1 つ残す
    if ((isSym(left) || isSym(right)) && gap > 0.15 * charW) return ' ';
    return '';
  }
  if (gap <= 2.2 * charW) return ' ';
  if (gap <= 5.0 * charW) return '  ';
  return '    ';
}

/**
 * 同じ行（または同じ表セル）の単語を連結する。
 * 座標の空きから空白の有無を推定する。
 *  - 列の境界のように大きく空いたところは空白（複数）を入れて列構造を保つ
 *  - 1 文字ずつ均等割り付けされた CJK の並びは、その中では空白を入れず連結する
 */
export function joinWords(words, charW = 8, cjkGap = 0.45, collapseSingles = false) {
  const ws = words.filter((w) => w.text && w.text.trim()).sort((a, b) => a.x0 - b.x0);
  if (!ws.length) return '';
  const singleCjk = (list) => list.every((w) => [...w.text].length === 1 && isCjk(w.text));
  if (collapseSingles && singleCjk(ws)) return ws.map((w) => w.text).join('');

  // 大きく空いたところ（＝列の境界）でクラスタに分ける
  let clusters = [[ws[0]]];
  if (!collapseSingles) {
    clusters = [[ws[0]]];
    for (let i = 1; i < ws.length; i++) {
      const a = ws[i - 1];
      const b = ws[i];
      const cw = Math.max(1, (wordCharWidth(a) + wordCharWidth(b)) / 2);
      if (b.x0 - a.x1 > 1.5 * cw) clusters.push([]);
      clusters[clusters.length - 1].push(b);
    }
  } else {
    clusters = [ws];
  }

  let out = '';
  let prevLast = null;
  for (const cluster of clusters) {
    if (!cluster.length) continue;
    if (out) {
      const a = prevLast;
      const b = cluster[0];
      const gap = b.x0 - a.x1;
      const cw = Math.max(1, (wordCharWidth(a) + wordCharWidth(b)) / 2);
      out += separator(a.text.slice(-1), b.text[0], gap, cw, cjkGap);
    }
    if (singleCjk(cluster)) {
      out += cluster.map((w) => w.text).join('');
    } else {
      let text = cluster[0].text;
      for (let i = 1; i < cluster.length; i++) {
        const a = cluster[i - 1];
        const b = cluster[i];
        const gap = b.x0 - a.x1;
        const cw = Math.max(1, (wordCharWidth(a) + wordCharWidth(b)) / 2);
        text += separator(a.text.slice(-1), b.text[0], gap, cw, cjkGap) + b.text;
      }
      out += text;
    }
    prevLast = cluster[cluster.length - 1];
  }
  return out;
}

export function medianCharWidth(words) {
  const vals = words.filter((w) => w.text && w.text.trim()).map((w) => (w.x1 - w.x0) / Math.max(1, [...w.text].length));
  return vals.length ? median(vals) : 8;
}

function cy(w) {
  return (w.y0 + w.y1) / 2;
}

function rowCy(row) {
  return median(row.map(cy));
}

/** 単語を視覚的な行（同じベースライン）にまとめる。 */
export function buildRows(words) {
  if (!words.length) return [];
  const medH = median(words.map((w) => w.y1 - w.y0)) || 10;
  const tol = Math.max(2, 0.45 * medH);
  const sorted = [...words].sort((a, b) => cy(a) - cy(b) || a.x0 - b.x0);
  const rows = [];
  for (const w of sorted) {
    let placed = false;
    for (let i = rows.length - 1; i >= Math.max(0, rows.length - 3); i--) {
      if (Math.abs(cy(w) - rowCy(rows[i])) <= tol) {
        rows[i].push(w);
        placed = true;
        break;
      }
    }
    if (!placed) rows.push([w]);
  }
  rows.sort((a, b) => rowCy(a) - rowCy(b));
  return rows;
}

function rowX0(r) {
  return Math.min(...r.map((w) => w.x0));
}
function rowX1(r) {
  return Math.max(...r.map((w) => w.x1));
}

/** 縦の空きが大きいところで「表・段落のかたまり」に分割する。 */
export function splitBlocks(rows) {
  if (rows.length < 2) return rows.length ? [rows] : [];
  const deltas = [];
  for (let i = 1; i < rows.length; i++) {
    const d = rowCy(rows[i]) - rowCy(rows[i - 1]);
    if (d > 0.1) deltas.push(d);
  }
  const pitch = median(deltas) || 10;
  const gapThr = Math.max(6, 1.5 * pitch);
  const blocks = [];
  let cur = [rows[0]];
  for (let i = 1; i < rows.length; i++) {
    if (rowCy(rows[i]) - rowCy(rows[i - 1]) > gapThr) {
      blocks.push(cur);
      cur = [rows[i]];
    } else {
      cur.push(rows[i]);
    }
  }
  blocks.push(cur);
  return blocks;
}

function mdCell(s) {
  const t = String(s).replace(/\\/g, '\\\\').replace(/\|/g, '\\|').replace(/\s*\n\s*/g, ' ').trim();
  return t || ' ';
}

const MARKER_RE = /^(?:[•・\-–—*◦▪▫‣⁃∙›»○●◎■□◆◇▶►]|\(?\d{1,2}[.)]|[\u2460-\u2473])$/;

export function isListMarker(text) {
  return MARKER_RE.test(String(text || '').replace(/\s+/g, ''));
}

/**
 * 列ごとに、セルの右端（または左端）が揃っているかを見る。
 * 帳票では右揃えの数値と中央寄せの見出しが混在するため「片端だけ揃っていれば OK」。
 * どちらも揃っていない＝語の割り当てミスなので、その場合は表にしない。
 */
function tableIsConsistent(grid, charW) {
  const tol = Math.max(4, 1.5 * charW);
  const ncols = grid[0].length;
  for (let c = 0; c < ncols; c++) {
    const cells = grid.filter((row) => row[c].length).map((row) => joinWords(row[c], charW, 0.45, true));
    // 箇条書きの記号だけの列 = 表ではなく箇条書き
    if (cells.length && cells.every(isListMarker)) return false;
    const lefts = [];
    const rights = [];
    for (const row of grid) {
      if (row[c].length) {
        lefts.push(Math.min(...row[c].map((w) => w.x0)));
        rights.push(Math.max(...row[c].map((w) => w.x1)));
      }
    }
    if (lefts.length < 2) continue;
    const spreadL = Math.max(...lefts) - Math.min(...lefts);
    const spreadR = Math.max(...rights) - Math.min(...rights);
    if (spreadL > tol && spreadR > tol) return false;
  }
  return true;
}

/**
 * ブロックが表なら { lines, info } を返す。そうでなければ null。
 * 列の境界は「ブロック全体で 1 語も被っていない縦の帯」として求める。
 */
export function tryTable(block, pageW, charW) {
  const thr = Math.max(3, 0.012 * pageW);
  const intervals = [];
  for (const row of block) for (const w of row) intervals.push([w.x0, w.x1]);
  if (!intervals.length) return null;
  intervals.sort((a, b) => a[0] - b[0]);
  const cols = [];
  for (const [a, b] of intervals) {
    if (cols.length && a <= cols[cols.length - 1][1] + thr) {
      cols[cols.length - 1][1] = Math.max(cols[cols.length - 1][1], b);
    } else {
      cols.push([a, b]);
    }
  }
  if (cols.length < 2) return null;

  const colIndex = (x) => {
    let best = 0;
    let bestD = Infinity;
    for (let i = 0; i < cols.length; i++) {
      if (x >= cols[i][0] && x <= cols[i][1]) return i;
      const d = Math.min(Math.abs(x - cols[i][0]), Math.abs(x - cols[i][1]));
      if (d < bestD) {
        bestD = d;
        best = i;
      }
    }
    return best;
  };

  const grid = block.map(() => cols.map(() => []));
  block.forEach((row, ri) => {
    for (const w of row) grid[ri][colIndex((w.x0 + w.x1) / 2)].push(w);
  });

  const filled = grid.filter((row) => row.filter((c) => c.length).length >= 2);
  if (filled.length < 2) return null;
  if (!tableIsConsistent(grid, charW)) return null;

  const cellText = (cell) => mdCell(joinWords(cell, charW, 0.45, true));
  const lines = [];
  const header = grid[0].map(cellText);
  lines.push('| ' + header.join(' | ') + ' |');
  lines.push('|' + header.map(() => ' --- ').join('|') + '|');
  for (let i = 1; i < grid.length; i++) {
    lines.push('| ' + grid[i].map(cellText).join(' | ') + ' |');
  }

  const flat = block.flat();
  const info = {
    bbox: [
      Math.round(Math.min(...flat.map((w) => w.x0)) * 10) / 10,
      Math.round(Math.min(...flat.map((w) => w.y0)) * 10) / 10,
      Math.round(Math.max(...flat.map((w) => w.x1)) * 10) / 10,
      Math.round(Math.max(...flat.map((w) => w.y1)) * 10) / 10,
    ],
    rows: grid.map((row) => row.map((cell) => joinWords(cell, charW, 0.45, true))),
    markdown: lines.join('\n'),
  };
  return { lines, info };
}

function splitParagraphs(rows, pitch, charW, cjkGap, baseX) {
  const base = baseX ?? Math.min(...rows.map(rowX0));
  const groups = [];
  let cur = [rows[0]];
  for (let i = 1; i < rows.length; i++) {
    const gap = rowCy(rows[i]) - rowCy(rows[i - 1]);
    if (gap > 1.45 * pitch) {
      groups.push(cur);
      cur = [];
    }
    cur.push(rows[i]);
  }
  groups.push(cur);
  return groups.map((group) =>
    group.map((row) => {
      let level = charW > 0 ? Math.round((rowX0(row) - base) / (2.2 * charW)) : 0;
      level = Math.max(0, Math.min(4, level));
      return '  '.repeat(level) + joinWords(row, charW, cjkGap);
    }),
  );
}

/**
 * 1 ページ分の単語を Markdown にする。
 * @returns {{markdown: string, tables: object[], rowCount: number}}
 */
export function layoutPage(words, pageW, pageH, opts = {}) {
  const { tables = true, cjkGap = 0.45 } = opts;
  const rows = buildRows(words);
  if (!rows.length) return { markdown: '', tables: [], rowCount: 0 };
  const charW = medianCharWidth(words);
  const deltas = [];
  for (let i = 1; i < rows.length; i++) {
    const d = rowCy(rows[i]) - rowCy(rows[i - 1]);
    if (d > 0.1) deltas.push(d);
  }
  const pitch = median(deltas) || rows[0][0].y1 - rows[0][0].y0 || 10;
  const baseX = Math.min(...rows.map(rowX0));

  const chunks = [];
  const found = [];
  for (const block of splitBlocks(rows)) {
    const table = tables ? tryTable(block, pageW, charW) : null;
    if (table) {
      chunks.push(table.lines);
      found.push(table.info);
    } else {
      chunks.push(...splitParagraphs(block, pitch, charW, cjkGap, baseX));
    }
  }
  return {
    markdown: chunks
      .filter((c) => c && c.length)
      .map((c) => c.join('\n'))
      .join('\n\n')
      .trim(),
    tables: found,
    rowCount: rows.length,
  };
}

// OCR で意味のある記号だけの語（=, +, −, ・, 括弧など）も残すための許可リスト。
// これが無いと「=」や「・」がノイズ扱いで消えてしまう。
const SYMBOL_WHITELIST = new Set([
  ...'=+−-×÷<>≤≥.,;:!?/\\%#&@*^_{}[]()~|',
  ...'「」『』、。・…‥—–―‐⁻₋',
]);

/**
 * OCR が数字を全角・丸付き数字（①②⑤）に誤認識することがあるので直す。
 * ASCII の英数字を含む語だけを対象にして、日本語の丸付き番号（箇条書き）は残す。
 */
export function normalizeOcrText(text) {
  if (!/[A-Za-z0-9]/.test(text)) return text;
  let out = '';
  for (const ch of text) {
    const o = ch.codePointAt(0);
    if (o >= 0xff10 && o <= 0xff19) out += String.fromCharCode(o - 0xff10 + 0x30);
    else if (o >= 0xff21 && o <= 0xff3a) out += String.fromCharCode(o - 0xff21 + 0x41);
    else if (o >= 0xff41 && o <= 0xff5a) out += String.fromCharCode(o - 0xff41 + 0x61);
    else if (o >= 0x2460 && o <= 0x2473) out += String(o - 0x2460 + 1);
    else if (o === 0x24ea || o === 0x24ff || o === 0x3007) out += '0';
    else out += ch;
  }
  return out;
}

function hasContent(text) {
  for (const ch of text) {
    if (/[\p{L}\p{N}]/u.test(ch) || isCjk(ch) || SYMBOL_WHITELIST.has(ch)) return true;
  }
  return false;
}

/** OCR の TSV（tesseract の出力）を単語ボックス列に変換する。 */
export function ocrWordsFromTsv(tsv, scale, minConf = 40) {
  const words = [];
  if (!tsv) return words;
  const lines = tsv.split(/\r?\n/);
  for (let i = 1; i < lines.length; i++) {
    const line = lines[i];
    if (!line) continue;
    const p = line.split('\t');
    if (p.length < 12 || p[0] !== '5') continue;
    const text = p.slice(11).join(' ').trim();
    if (!text) continue;
    // 罫線を「|」や「_」と誤認識しただけの語は表の罫線ノイズなので捨てる
    if (/^[|｜丨│┃_＿~～]+$/.test(text)) continue;
    const conf = parseFloat(p[10]);
    if (!(conf >= minConf)) continue;
    if (!hasContent(text)) continue;
    const left = parseFloat(p[6]);
    const top = parseFloat(p[7]);
    const width = parseFloat(p[8]);
    const height = parseFloat(p[9]);
    if (!(width > 1) || !(height > 1)) continue;
    words.push({
      x0: left * scale,
      y0: top * scale,
      x1: (left + width) * scale,
      y1: (top + height) * scale,
      confidence: conf,
      text: normalizeOcrText(text),
    });
  }
  return words;
}

/** "1-3,5" のようなページ指定を配列に。 */
export function parsePageRange(spec, numPages) {
  if (!spec || !String(spec).trim()) {
    return Array.from({ length: numPages }, (_, i) => i + 1);
  }
  const set = new Set();
  for (const part of String(spec).split(',')) {
    const s = part.trim();
    if (!s) continue;
    const m = s.match(/^(\d+)\s*-\s*(\d+)$/);
    if (m) {
      for (let p = Math.max(1, +m[1]); p <= Math.min(numPages, +m[2]); p++) set.add(p);
    } else if (/^\d+$/.test(s)) {
      const p = +s;
      if (p >= 1 && p <= numPages) set.add(p);
    }
  }
  return [...set].sort((a, b) => a - b);
}
