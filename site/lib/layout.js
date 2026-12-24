import { layoutPage, buildRows, median, joinWords, medianCharWidth } from './core.js';
import { ruledTables } from './tables.js';

const left = (row) => Math.min(...row.map((w) => w.x0));
const right = (row) => Math.max(...row.map((w) => w.x1));
const top = (row) => Math.min(...row.map((w) => w.y0));
const bottom = (row) => Math.max(...row.map((w) => w.y1));
const size = (row) => median(row.map((w) => w.fontSize || w.y1 - w.y0));
const text = (row) => joinWords(row);
const bounds = (row) => [left(row), top(row), right(row), bottom(row)];
const numbered =
  /^(?:第[一二三四五六七八九十百\d]+[章節部]|(?:Chapter|Appendix)\s+[\dA-Z]+\b|\d{1,2}(?:\.\d{1,2}){1,3}\s+)/i;

/** XY cut for prose only: require a persistent gutter and substantial text on both sides. */
function columns(words) {
  if (words.length < 8) return [words];
  const span = right(words) - left(words),
    spacing = Math.max(span * 0.032, medianCharWidth(words) * 1.9);
  const intervals = [...words].sort((a, b) => a.x0 - b.x0);
  let end = intervals[0].x1;
  const gaps = [];
  for (const w of intervals) {
    if (w.x0 - end >= spacing) gaps.push((end + w.x0) / 2);
    end = Math.max(end, w.x1);
  }
  if (!gaps.length || gaps.length > 2) return [words];
  const parts = Array.from({ length: gaps.length + 1 }, () => []);
  for (const w of words) parts[gaps.filter((x) => w.x0 > x).length].push(w);
  for (const part of parts) {
    if (!part.length || right(part) - left(part) < span * 0.2) return [words];
    const rows = buildRows(part),
      lines = rows.map(text);
    if (
      lines.length < 4 ||
      median(lines.map((l) => l.replace(/\s+/g, '').length)) < 12 ||
      lines.filter((l) => /[\p{L}]{2}/u.test(l)).length < lines.length * 0.8
    )
      return [words];
  }
  return parts;
}

function codeText(rows) {
  const start = Math.min(...rows.map(left)),
    cw = medianCharWidth(rows.flat()) || 6;
  const lines = rows.map((row) => {
    let out = '',
      x = start;
    for (const w of [...row].sort((a, b) => a.x0 - b.x0)) {
      out += ' '.repeat(Math.min(128, Math.max(0, Math.round((w.x0 - x) / cw)))) + w.text;
      x = w.x1;
    }
    return out;
  });
  const fence = '`'.repeat(
    Math.max(3, ...lines.map((s) => Math.max(0, ...(s.match(/`+/g) || []).map((v) => v.length + 1)))),
  );
  return [fence, ...lines, fence].join('\n');
}

export function structurePage(words, width, height, options = {}) {
  const tables = options.tables !== false ? ruledTables(options.rules, words) : [];
  const assigned = new Set(tables.flatMap((t) => t.words));
  const free = words.filter((w) => !assigned.has(w));
  const rows = buildRows(free);
  const body = median(rows.map(size));
  const events = rows.map((row) => ({ y: top(row), row }));
  for (const t of tables) events.push({ y: t.info.bbox[1], table: t.info });
  events.sort((a, b) => a.y - b.y);
  const blocks = [],
    found = [];
  let pending = [],
    code = [];
  function flush() {
    if (code.length) {
      blocks.push({ type: 'code', bbox: bounds(code.flat()), markdown: codeText(code) });
      code = [];
    }
    if (!pending.length) return;
    const cols = columns(pending.flat());
    for (const group of cols) {
      const content = layoutPage(group, width, height, {
        ...options,
        tables: options.tables !== false && cols.length === 1,
      });
      found.push(...content.tables);
      blocks.push({
        type: cols.length > 1 ? 'column' : 'body',
        bbox: bounds(group),
        markdown: content.markdown,
      });
    }
    pending = [];
  }
  for (const { row, table } of events) {
    if (table) {
      flush();
      found.push(table);
      blocks.push({ type: 'table', bbox: table.bbox, markdown: table.markdown });
      continue;
    }
    const mono = row.every((w) => w.mono);
    const value = text(row);
    const heading =
      body > 0 &&
      value.length <= 130 &&
      row.some((w) => w.fontSize) &&
      !mono &&
      (size(row) >= body * 1.28 ||
        (numbered.test(value) && (size(row) > body * 1.06 || row.some((w) => w.bold))));
    if (heading) {
      flush();
      const level = size(row) >= body * 1.65 ? 3 : 4;
      blocks.push({ type: 'heading', level, bbox: bounds(row), markdown: '#'.repeat(level) + ' ' + value });
    } else if (mono) {
      if (pending.length) flush();
      code.push(row);
    } else {
      if (code.length || (pending.length && top(row) - bottom(pending.at(-1)) > body * 1.6)) flush();
      pending.push(row);
    }
  }
  flush();
  return {
    blocks,
    tables: found,
    markdown: blocks
      .map((b) => b.markdown)
      .filter(Boolean)
      .join('\n\n'),
  };
}

/** Optional exact repeated margin removal. Keep the original text in JSON. */
export function removeRepeatedMargins(pages) {
  if (pages.length < 3) return;
  const seen = new Map(),
    candidates = [];
  for (const page of pages) {
    const eligible = page.blocks.filter(
      (b) => ['heading', 'body'].includes(b.type) && !b.markdown.includes('\n') && b.markdown.length < 140,
    );
    for (const block of eligible) {
      const side =
        block.bbox[3] < page.height * 0.09 ? 'top' : block.bbox[1] > page.height * 0.91 ? 'bottom' : '';
      if (!side) continue;
      const key = side + '|' + block.markdown.replace(/^(?:Page |ページ )?\d+$/i, '#');
      if (!seen.has(key)) seen.set(key, new Set());
      seen.get(key).add(page.page);
      candidates.push({ page, block, key });
    }
  }
  for (const { block, key } of candidates) {
    if (seen.get(key).size >= Math.max(3, pages.length * 0.7)) block.omitted = 'repeated-margin';
  }
}

export function captionFor(words, box) {
  if (!box) return null;
  const [l, t, r, b] = box;
  const candidates = buildRows(
    words.filter(
      (w) => w.x1 > l && w.x0 < r && ((w.y0 >= b - 3 && w.y0 < b + 35) || (w.y1 <= t + 3 && w.y1 > t - 35)),
    ),
  );
  const labels = candidates
    .map(text)
    .filter((s) => /^(?:図|[Ff]ig(?:ure)?\.?)\s*[\dA-Z一二三四五六七八九十]/.test(s));
  return labels.length === 1 ? labels[0] : null;
}
