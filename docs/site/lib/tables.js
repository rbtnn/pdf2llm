/** Recover grids from touching horizontal/vertical rules, including missing dividers. */
import { buildRows, joinWords } from './core.js';

const uniqueAxes = (values) => values.sort((a, b) => a - b).filter((x, i, all) => !i || x - all[i - 1] > 2);
const within = (x, l, r) => l - 2 <= x && x <= r + 2;
function covered(lines, axis, low, high) {
  let end = low;
  for (const line of lines) {
    if (Math.abs(line.at - axis) <= 2 && line.start <= end + 2) end = Math.max(end, line.end);
    if (end >= high - 2) return true;
  }
  return false;
}

function grid(horizontal, vertical, words) {
  const xs = uniqueAxes(vertical.map((v) => v.at)),
    ys = uniqueAxes(horizontal.map((h) => h.at));
  const cols = xs.length - 1,
    rows = ys.length - 1;
  if (cols < 2 || rows < 2 || cols > 60 || rows > 300 || rows * cols > 4000) return null;
  if ([xs, ys].some((arr) => arr.some((x, i) => i && x - arr[i - 1] < 4))) return null;
  horizontal.sort((a, b) => a.start - b.start);
  vertical.sort((a, b) => a.start - b.start);
  const bbox = [xs[0], ys[0], xs[cols], ys[rows]];
  if (
    ![ys[0], ys[rows]].every((y) => covered(horizontal, y, xs[0], xs[cols])) ||
    ![xs[0], xs[cols]].every((x) => covered(vertical, x, ys[0], ys[rows]))
  )
    return null;
  const cells = Array.from({ length: rows * cols }, (_, i) => ({
    row: Math.floor(i / cols),
    col: i % cols,
    words: [],
  }));
  const cellAt = (r, c) => cells[r * cols + c];
  for (const w of words) {
    const x = (w.x0 + w.x1) / 2,
      y = (w.y0 + w.y1) / 2;
    if (x < xs[0] || y < ys[0] || x >= xs[cols] || y >= ys[rows]) continue;
    const c = xs.findIndex((v) => v > x) - 1,
      r = ys.findIndex((v) => v > y) - 1;
    cellAt(r, c).words.push(w);
  }
  const groups = [];
  for (const cell of cells) {
    if (cell.used) continue;
    const { row: r, col: c } = cell;
    let right = c + 1,
      bottom = r + 1;
    while (right < cols && !covered(vertical, xs[right], ys[r], ys[r + 1])) right++;
    while (bottom < rows && !covered(horizontal, ys[bottom], xs[c], xs[c + 1])) bottom++;
    const ws = [];
    // Reject non-rectangular spans and inconsistent borders instead of guessing.
    for (let i = r; i < bottom; i++)
      for (let j = c; j < right; j++) {
        const sub = cellAt(i, j);
        if (
          sub.used ||
          covered(horizontal, ys[i + 1], xs[j], xs[j + 1]) !== (i === bottom - 1) ||
          covered(vertical, xs[j + 1], ys[i], ys[i + 1]) !== (j === right - 1)
        )
          return null;
        sub.used = true;
        ws.push(...sub.words);
      }
    if (ws.some((w) => w.x0 < xs[c] - 3 || w.x1 > xs[right] + 3)) return null;
    const text = buildRows(ws)
      .map((row) => joinWords(row))
      .join('\n');
    groups.push({ row: r, col: c, rowspan: bottom - r, colspan: right - c, text, words: ws });
  }
  const filled = groups.filter((c) => c.text);
  if (
    filled.length < 3 ||
    new Set(filled.map((c) => c.row)).size < 2 ||
    new Set(filled.map((c) => c.col)).size < 2
  )
    return null;
  const merged = groups.some((g) => g.rowspan > 1 || g.colspan > 1);
  const matrix = Array.from({ length: rows }, () => Array(cols).fill(''));
  for (const g of groups) matrix[g.row][g.col] = g.text;
  const lines = [];
  if (merged) {
    lines.push('<table>');
    for (let r = 0; r < rows; r++) {
      lines.push(
        '<tr>' +
          groups
            .filter((g) => g.row === r)
            .map((g) => {
              const attrs = ['rowspan', 'colspan']
                .filter((k) => g[k] > 1)
                .map((k) => ` ${k}="${g[k]}"`)
                .join('');
              const body = g.text
                .replaceAll('&', '&amp;')
                .replaceAll('<', '&lt;')
                .replaceAll('>', '&gt;')
                .replaceAll('\n', '<br>');
              return `<td${attrs}>${body}</td>`;
            })
            .join('') +
          '</tr>',
      );
    }
    lines.push('</table>');
  } else {
    for (const row of matrix)
      lines.push(
        '| ' + row.map((s) => s.replace(/([\\|])/g, '\\$1').replaceAll('\n', '<br>')).join(' | ') + ' |',
      );
    lines.splice(1, 0, '| ' + '--- | '.repeat(cols).trim());
  }
  return {
    words: groups.flatMap((g) => g.words),
    info: {
      source: 'rules',
      bbox,
      rows: matrix,
      cells: groups.map(({ words, ...g }) => g),
      markdown: lines.join('\n'),
    },
  };
}

export function ruledTables(rules, words) {
  if (!rules || rules.length < 4 || rules.length > 3000 || !words.length) return [];
  const h = [],
    v = [];
  for (const [[x, y], [u, z]] of rules) {
    if (Math.abs(y - z) < 1) h.push({ at: y, start: Math.min(x, u), end: Math.max(x, u) });
    else if (Math.abs(x - u) < 1) v.push({ at: x, start: Math.min(y, z), end: Math.max(y, z) });
  }
  if (h.length < 3 || v.length < 3) return [];
  // Union intersecting rules. Separate tables on the page must not share axes.
  const parent = Array.from({ length: h.length + v.length }, (_, i) => i);
  function find(i) {
    while (parent[i] !== i) {
      parent[i] = parent[parent[i]];
      i = parent[i];
    }
    return i;
  }
  for (const [i, a] of h.entries())
    for (const [j, b] of v.entries()) {
      if (within(a.at, b.start, b.end) && within(b.at, a.start, a.end)) parent[find(i)] = find(h.length + j);
    }
  const sets = new Map();
  [...h, ...v].forEach((line, i) => {
    const root = find(i);
    if (!sets.has(root)) sets.set(root, [[], []]);
    sets.get(root)[i < h.length ? 0 : 1].push(line);
  });
  const found = [],
    assigned = new Set();
  for (const [horizontal, vertical] of sets.values()) {
    if (horizontal.length < 3 || vertical.length < 3) continue;
    const result = grid(horizontal, vertical, words);
    if (!result || result.words.some((w) => assigned.has(w))) continue;
    for (const w of result.words) assigned.add(w);
    found.push(result);
  }
  return found;
}
