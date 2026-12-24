/** Recover only connections supported by visible geometry, never by service names. */
import { distance } from './graphics.js';
import { buildRows, joinWords } from './core.js';

const area = ([l, t, r, b]) => (r - l) * (b - t);
const inside = ([x, y], [l, t, r, b], pad = 0) =>
  x >= l - pad && x <= r + pad && y >= t - pad && y <= b + pad;
const center = (w) => [(w.x0 + w.x1) / 2, (w.y0 + w.y1) / 2];
const phrase = (words) =>
  buildRows(words)
    .map((r) => joinWords(r))
    .join(' / ');
const direction = (start, end) => (start ? (end ? 'both' : 'reverse') : end ? 'forward' : 'none');
function edgeDistance([x, y], [l, t, r, b]) {
  return Math.abs(
    Math.hypot(Math.max(0, l - x, x - r), Math.max(0, t - y, y - b)) || Math.min(x - l, r - x, y - t, b - y),
  );
}
function pointToSegment([x, y], [a, b], [c, d]) {
  const u = c - a,
    v = d - b;
  const t = Math.min(1, Math.max(0, ((x - a) * u + (y - b) * v) / (u * u + v * v || 1)));
  return Math.hypot(x - a - t * u, y - b - t * v);
}
function closestUnique(items, score, max, margin) {
  let best,
    first = Infinity,
    second = Infinity;
  for (const item of items) {
    const d = score(item);
    if (d < first) {
      second = first;
      first = d;
      best = item;
    } else if (d < second) second = d;
  }
  return first <= max && second - first > margin ? best : null;
}

function pointArrow(p, q, heads, tolerance) {
  return closestUnique(
    heads,
    ({ tip, base }) => {
      const length = distance(tip, base),
        shaft = distance(p, q);
      const cosine =
        ((tip[0] - base[0]) * (p[0] - q[0]) + (tip[1] - base[1]) * (p[1] - q[1])) / (length * shaft);
      if (!(cosine > 0.86)) return Infinity;
      return pointToSegment(p, base, tip);
    },
    tolerance,
    0,
  );
}

// Split a stroke only at an explicit end-on-line T. Plain crossings remain independent.
function paths(lines, tolerance) {
  const segments = [];
  for (const line of lines) {
    const pts = line.points;
    if (pts.length < 2) continue;
    const cuts = [];
    if (lines.length <= 160 && pts.length <= 32) {
      for (const other of lines) {
        if (other === line || !!other.dashed !== !!line.dashed) continue;
        for (const p of [other.points[0], other.points.at(-1)]) {
          if (distance(p, pts[0]) <= tolerance || distance(p, pts.at(-1)) <= tolerance) continue;
          for (let i = 1; i < pts.length; i++) {
            if (pointToSegment(p, pts[i - 1], pts[i]) > tolerance) continue;
            if (!cuts.some((c) => distance(c.p, p) <= tolerance))
              cuts.push({ i, p, t: distance(p, pts[i - 1]) });
            break;
          }
        }
      }
    }
    let start = 0,
      prefix = [];
    for (const cut of cuts.sort((a, b) => a.i - b.i || a.t - b.t)) {
      segments.push({ ...line, points: [...prefix, ...pts.slice(start, cut.i), cut.p] });
      start = cut.i;
      prefix = [cut.p];
    }
    segments.push({ ...line, points: [...prefix, ...pts.slice(start)] });
  }
  return segments;
}

export function recoverGraph({ boxes, lines, words, heads = [], kind = 'vector', scale = 1 }) {
  if (!boxes.length || boxes.length > 400 || lines.length > 700 || heads.length > 750 || words.length > 5000)
    return null;
  const tolerance = 1.6 * scale,
    gap = 6 * scale;
  const ordered = [];
  for (const box of [...boxes].sort((a, b) => area(a.bbox) - area(b.bbox))) {
    const prev = ordered.find((n) => n.bbox.every((v, i) => Math.abs(v - box.bbox[i]) < tolerance));
    if (!prev) ordered.push({ ...box });
    else if (box.service) Object.assign(prev, box);
  }
  const nodes = ordered.map((b, i) => ({ ...b, id: `n${i + 1}`, label: '', parent: null }));
  const labelled = new Map(nodes.map((n) => [n, []]));
  const parents = new Set();
  for (const n of nodes) {
    const [l, t, r, b] = n.bbox;
    const parent = nodes.find(
      (m) => area(m.bbox) > area(n.bbox) * 1.08 && inside([l, t], m.bbox, 1) && inside([r, b], m.bbox, 1),
    );
    if (parent) {
      n.parent = parent.id;
      parents.add(parent);
    }
  }
  const outside = [];
  for (const w of words) {
    const p = center(w);
    const node = nodes.find((n) => inside(p, n.bbox));
    if (node?.service && kind === 'raster') continue; // glyphs inside an icon are not OCR labels
    if (
      node &&
      (!parents.has(node) || (p[1] < node.bbox[1] + 24 * scale && p[0] < node.bbox[0] + 105 * scale))
    )
      labelled.get(node).push(w);
    else outside.push(w);
  }
  // Service icons commonly have captions directly below, rather than inside.
  for (const row of buildRows(outside)) {
    for (const word of row) {
      const [x, y] = center(word);
      const icon = closestUnique(
        nodes.filter((n) => n.service),
        (n) => {
          const [l, t, r, b] = n.bbox;
          const dy = y >= b ? y - b : t - y;
          if (dy < 0 || dy > 23 * scale || x < l - 39 * scale || x > r + 39 * scale) return Infinity;
          return Math.hypot((x - (l + r) / 2) * 0.55, dy);
        },
        40 * scale,
        3 * scale,
      );
      if (icon) labelled.get(icon).push(word);
    }
  }
  const assigned = new Set();
  for (const [n, ws] of labelled) {
    n.label = phrase(ws);
    if (n.service && ws.length) {
      // Prefer nearby text independently corroborating the icon. Other words remain
      // in the raw image transcript; do not mislabel a node with a neighbour's note.
      const terms = n.service
        .toLowerCase()
        .split(' ')
        .filter((s) => s.length > 2 && !['amazon', 'aws', 'service'].includes(s));
      const rows = buildRows(ws).map((r) => ({ text: joinWords(r), y: center(r[0])[1] }));
      const matches = rows.filter((r) => terms.some((t) => r.text.toLowerCase().includes(t)));
      if (matches.length) {
        const mid = (n.bbox[1] + n.bbox[3]) / 2;
        n.label = matches.sort((a, b) => Math.abs(a.y - mid) - Math.abs(b.y - mid))[0].text;
      } else if (kind === 'raster') n.label = '';
    }
    ws.forEach((w) => assigned.add(w));
  }
  const leaves = nodes.filter((n) => !parents.has(n) && (n.service || n.label));
  const endpoint = (p) => closestUnique(leaves, (n) => edgeDistance(p, n.bbox), gap, scale);
  const valid = lines.filter(
    (l) => l.points.length > 1 && distance(l.points[0], l.points.at(-1)) > tolerance && l.points.length < 128,
  );
  const segments = paths(valid, tolerance);
  if (segments.length > 1200) return null;
  const ends = segments.flatMap((s, i) =>
    [false, true].map((reverse) => {
      const points = reverse ? [...s.points].reverse() : s.points;
      const p = points[0],
        q = points.find((v) => distance(v, p) > tolerance) || points.at(-1);
      const arrow = pointArrow(p, q, heads, 2.5 * scale);
      let node = endpoint(arrow?.tip || p);
      if (!node && arrow && kind === 'raster') {
        const dx = arrow.tip[0] - arrow.base[0],
          dy = arrow.tip[1] - arrow.base[1],
          len = Math.hypot(dx, dy);
        node = closestUnique(
          leaves.filter((n) => n.service),
          (n) => {
            const d = edgeDistance(arrow.tip, n.bbox);
            const probe = [arrow.tip[0] + ((d + 1) * dx) / len, arrow.tip[1] + ((d + 1) * dy) / len];
            return inside(probe, n.bbox) ? d : Infinity;
          },
          12 * scale,
          3 * scale,
        );
      }
      return { i, reverse, p, arrow, node, points };
    }),
  );
  const edges = [],
    uncertain = [];
  function add(a, b, points, branch) {
    if (!a.node || !b.node || a.node === b.node) return;
    if (branch && !b.arrow && !a.arrow) return;
    const { dashed, color } = segments[a.i];
    // Do not treat borders or ruling lines touching a corner as links.
    if (!a.arrow && !b.arrow) {
      const corner = ({
        p: [x, y],
        node: {
          bbox: [l, t, r, b],
        },
      }) =>
        Math.min(Math.abs(x - l), Math.abs(x - r)) < tolerance &&
        Math.min(Math.abs(y - t), Math.abs(y - b)) < tolerance;
      if (
        corner(a) ||
        corner(b) ||
        distance(a.p, b.p) < 10 * scale ||
        edgeDistance(a.p, a.node.bbox) > tolerance ||
        edgeDistance(b.p, b.node.bbox) > tolerance
      )
        return;
    }
    edges.push({
      id: `e${edges.length + 1}`,
      source: a.node.id,
      target: b.node.id,
      resolved: true,
      direction: direction(a.arrow, b.arrow),
      dashed: !!dashed,
      color,
      points,
      label: '',
      branch,
    });
  }
  // Explicit endpoints form components. Ambiguous multi-source branches are not expanded.
  const used = new Set();
  for (const first of ends) {
    if (!first.node || used.has(first.i)) continue;
    const queue = [first],
      terminals = [],
      component = new Set();
    while (queue.length) {
      const a = queue.pop();
      if (component.has(a.i)) continue;
      component.add(a.i);
      used.add(a.i);
      const b = ends[2 * a.i + (a.reverse ? 0 : 1)];
      for (const e of [a, b]) {
        if (e.node) {
          terminals.push(e);
          continue;
        }
        if (e.arrow) continue;
        for (const other of ends)
          if (
            !other.node &&
            !other.arrow &&
            !component.has(other.i) &&
            !!segments[other.i].dashed === !!segments[e.i].dashed &&
            distance(e.p, other.p) < tolerance
          )
            queue.push(other);
      }
    }
    if (component.size === 1 && terminals.length === 2) {
      add(terminals[0], terminals[1], first.points, false);
      continue;
    }
    const sources = terminals.filter((e) => !e.arrow),
      targets = terminals.filter((e) => e.arrow);
    if (terminals.length > 2 && sources.length !== 1 && targets.length >= 2) {
      // Keep the shared line as a junction. No invented pairwise links between the leaves.
      const junction = {
        id: `n${nodes.length + 1}`,
        label: '共通の接続線（リソースではない）',
        shape: 'junction',
        parent: null,
        bbox: null,
      };
      nodes.push(junction);
      for (const t of terminals) {
        edges.push({
          id: `e${edges.length + 1}`,
          source: t.node.id,
          target: junction.id,
          resolved: true,
          direction: t.arrow ? 'reverse' : 'none',
          dashed: !!segments[t.i].dashed,
          points: t.points,
          label: '',
          branch: true,
        });
      }
      uncertain.push('共有線の各端を示しています。個々の経路は未確定です');
      continue;
    }
    const pairs =
      terminals.length === 2 ? [terminals] : sources.length === 1 ? targets.map((t) => [sources[0], t]) : [];
    if (!pairs.length && terminals.some((e) => e.arrow))
      uncertain.push('分岐または接続先が未確定の線があります');
    for (const [a, b] of pairs) {
      const pending = [[a, a.points]],
        traced = new Set();
      while (pending.length) {
        const [curr, pts] = pending.pop();
        if (traced.has(curr.i)) continue;
        traced.add(curr.i);
        if (curr.i === b.i) {
          add(a, b, pts, terminals.length > 2);
          break;
        }
        for (const next of ends)
          if (
            !next.node &&
            component.has(next.i) &&
            !traced.has(next.i) &&
            distance(pts.at(-1), next.p) < tolerance
          )
            pending.push([next, pts.concat(next.points.slice(1))]);
      }
    }
  }
  const edgeWords = new Map(edges.map((e) => [e, []]));
  if (edges.length <= 200)
    for (const w of outside) {
      if (assigned.has(w)) continue;
      const p = center(w);
      const edge = closestUnique(
        edges,
        (e) => {
          let d = Infinity;
          for (let i = 1; i < e.points.length; i++)
            d = Math.min(d, pointToSegment(p, e.points[i - 1], e.points[i]));
          return d;
        },
        14 * scale,
        3 * scale,
      );
      if (edge) edgeWords.get(edge).push(w);
    }
  for (const [e, ws] of edgeWords) e.label = phrase(ws);
  const connected = new Set(edges.flatMap((e) => [e.source, e.target]));
  if (heads.length && ends.some((e) => e.arrow && !e.node))
    uncertain.push('端点を特定できなかった矢印があります');
  const kept = nodes.filter(
    (n) => connected.has(n.id) || n.service || (n.parent && n.label && !edges.length && !heads.length),
  );
  for (const n of kept) {
    const parent = nodes.find((m) => m.id === n.parent);
    if (parent && !kept.includes(parent)) kept.push(parent);
  }
  if (
    !edges.length &&
    !kept.some((n) => n.service) &&
    (kept.length < 3 || !kept.some((n) => parents.has(n) && n.label))
  )
    return null;
  if (heads.length && !edges.length) uncertain.push('矢印の接続先を特定できません');
  return {
    name: kind === 'vector' ? 'PDF ベクター図' : '画像内の図',
    kind,
    nodes: kept,
    edges,
    warnings: [...new Set(uncertain)],
  };
}
