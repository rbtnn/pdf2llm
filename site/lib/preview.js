/** Render only the selected page. User-provided text is never interpreted as HTML or SVG. */
import { openDocument, createBrowserEnv } from './env-browser.js';

function element(tag, text) {
  const el = document.createElement(tag);
  if (text) el.textContent = text;
  return el;
}

function drawioLayout(diagram) {
  const byId = new Map(diagram.nodes.map((n) => [n.id, n]));
  const boxes = new Map();
  for (const n of diagram.nodes) {
    const g = n.geometry;
    if (!(+g?.width > 0 && +g?.height > 0)) continue;
    let x = +g.x || 0,
      y = +g.y || 0,
      p = n;
    while (p.parent && byId.has(p.parent)) {
      const parent = byId.get(p.parent);
      if (p.geometry?.relative === '1') {
        x *= +parent.geometry?.width || 1;
        y *= +parent.geometry?.height || 1;
      }
      x += +parent.geometry?.x || 0;
      y += +parent.geometry?.y || 0;
      p = parent;
    }
    boxes.set(n.id, [x, y, x + +g.width, y + +g.height]);
  }
  // Some XML (e.g. hand-authored exports) lacks geometry. Use an explicit schematic instead.
  const schematic = boxes.size !== diagram.nodes.length;
  if (schematic)
    diagram.nodes.forEach((n, i) => {
      const x = 30 + (i % 3) * 260,
        y = 30 + Math.floor(i / 3) * 110;
      boxes.set(n.id, [x, y, x + 200, y + 60]);
    });
  const all = [...boxes.values()];
  const l = Math.min(...all.map((b) => b[0])) - 20,
    t = Math.min(...all.map((b) => b[1])) - 20;
  const w = Math.max(...all.map((b) => b[2])) - l + 20,
    h = Math.max(...all.map((b) => b[3])) - t + 20;
  const nodes = diagram.nodes.map((n) => ({
    ...n,
    bbox: boxes.get(n.id).map((v, i) => v - (i % 2 ? t : l)),
  }));
  const points = new Map(
    nodes.map((n) => [n.id, [(n.bbox[0] + n.bbox[2]) / 2, (n.bbox[1] + n.bbox[3]) / 2]]),
  );
  const edges = diagram.edges
    .filter((e) => e.resolved)
    .map((e) => ({ ...e, points: [points.get(e.source), points.get(e.target)] }));
  return { nodes, edges, viewport: [w, h], schematic };
}

async function background(file, page, graph) {
  const bytes = await file.arrayBuffer();
  if (page.input === 'image') return createBrowserEnv().decodeImage(bytes);
  const doc = await openDocument(new Uint8Array(bytes), document.getElementById('opt-password').value);
  try {
    const p = await doc.getPage(page.page),
      env = createBrowserEnv();
    if (graph?.imageIndex !== undefined) return (await env.extractImages(p))[graph.imageIndex]?.canvas;
    return await env.renderPage(p, Math.min(144, (72 * 1700) / Math.max(page.width, page.height)));
  } finally {
    await doc.loadingTask?.destroy?.();
  }
}

function paint(canvas, graph, image, page, show) {
  const [w, h] = graph?.viewport || [page.width, page.height];
  if (!(w > 0 && h > 0 && Number.isFinite(w + h))) throw Error('座標を表示できません');
  const scale = Math.min(3, 1600 / w, 2200 / h);
  canvas.width = Math.ceil(w * scale);
  canvas.height = Math.ceil(h * scale);
  const c = canvas.getContext('2d');
  c.scale(scale, scale);
  c.fillStyle = 'white';
  c.fillRect(0, 0, w, h);
  if (image) c.drawImage(image, 0, 0, w, h);
  if (!show && image) return;
  const u = 1 / scale;
  function box(bbox, color, id) {
    if (!bbox) return;
    const [x, y, r, b] = bbox;
    c.lineWidth = 2 * u;
    c.strokeStyle = color;
    c.strokeRect(x, y, r - x, b - y);
    if (!id) return;
    c.font = `bold ${19 * u}px sans-serif`;
    const span = c.measureText(id).width + 10 * u;
    const top = Math.max(0, y - 23 * u);
    c.fillStyle = color;
    c.fillRect(x, top, span, 23 * u);
    c.fillStyle = 'white';
    c.fillText(id, x + 4 * u, top + 18 * u);
  }
  if (!graph) {
    page.blocks.forEach((b, i) => box(b.bbox, b.type === 'heading' ? '#7c3aed' : '#0369a1', String(i + 1)));
    page.tables.forEach((t) => box(t.bbox, '#047857', '表'));
    page.images.forEach((im) => im.boxes.forEach((b) => box(b, '#b45309', '図')));
    return;
  }
  const arrow = (a, b) => {
    const angle = Math.atan2(b[1] - a[1], b[0] - a[0]);
    c.beginPath();
    c.moveTo(...b);
    for (const sign of [-1, 1])
      c.lineTo(b[0] - 14 * u * Math.cos(angle + sign * 0.45), b[1] - 14 * u * Math.sin(angle + sign * 0.45));
    c.fillStyle = '#be123c';
    c.fill();
  };
  for (const edge of graph.edges) {
    const pts = edge.points;
    if (!pts?.length) continue;
    c.lineWidth = 3 * u;
    c.strokeStyle = '#be123c';
    c.setLineDash(edge.dashed ? [6 * u, 4 * u] : []);
    c.beginPath();
    c.moveTo(...pts[0]);
    for (const p of pts.slice(1)) c.lineTo(...p);
    c.stroke();
    if (['forward', 'both'].includes(edge.direction)) arrow(pts.at(-2), pts.at(-1));
    if (['reverse', 'both'].includes(edge.direction)) arrow(pts[1], pts[0]);
  }
  c.setLineDash([]);
  graph.nodes.forEach((n, i) => {
    box(n.bbox, n.service ? '#0369a1' : '#047857', `N${i + 1}`);
    if (!image && n.bbox) {
      const [x, y, r] = n.bbox;
      c.fillStyle = '#172554';
      c.font = `${18 * u}px sans-serif`;
      c.fillText(n.label || n.service || '', x + 2 * u, y + 21 * u, Math.max(1, r - x - 4 * u));
    }
  });
}

export function mountPreview(root, file, result) {
  root.replaceChildren();
  const entries = [];
  for (const page of result.pages) {
    if (page.diagram) entries.push({ name: page.diagram.name, diagram: page.diagram });
    else {
      entries.push({ name: `p.${page.page} 本文・表・画像`, page });
      for (const graph of page.graphs)
        entries.push({ name: `p.${page.page} ${graph.name}（推定）`, page, graph });
    }
  }
  for (const diagram of result.diagrams || []) entries.push({ name: `付録: ${diagram.name}`, diagram });
  if (!entries.length) return;
  const summary = element('summary', '解析結果を図で確認'),
    select = element('select'),
    canvas = element('canvas');
  canvas.hidden = true;
  select.setAttribute('aria-label', '確認するページ・図');
  entries.forEach((e, i) => select.add(new Option(e.name, String(i))));
  const firstGraph = entries.findIndex((e) => e.graph);
  if (firstGraph >= 0) select.selectedIndex = firstGraph;
  const overlay = element('input');
  overlay.type = 'checkbox';
  overlay.checked = true;
  const label = element('label');
  label.append(overlay, ' 検出範囲を重ねる');
  const legend = element('p'),
    list = element('ol'),
    bar = element('div');
  bar.className = 'preview-toolbar';
  bar.append(select, label);
  root.append(summary, bar, legend, canvas, list);
  let ticket = 0;
  async function update() {
    const seq = ++ticket;
    canvas.hidden = true;
    list.replaceChildren();
    if (!root.open) {
      canvas.width = 1;
      canvas.height = 1;
      return;
    }
    const entry = entries[select.selectedIndex];
    legend.textContent = '読み込み中…';
    label.hidden = !!entry.diagram;
    try {
      const graph = entry.diagram ? drawioLayout(entry.diagram) : entry.graph;
      const img = entry.diagram ? null : await background(file, entry.page, graph);
      if (seq !== ticket) return;
      paint(canvas, graph, img, entry.page, overlay.checked);
      canvas.hidden = false;
      legend.textContent = entry.diagram
        ? '編集データの概略図。線は端点間を直線表示します。' +
          (graph.schematic ? ' 座標不足のため自動整列。' : '')
        : graph
          ? '青・緑: 図形候補 / 赤: 接続候補。原図と照合してください。'
          : '番号: 読み順 / 紫: 見出し / 緑: 表 / 茶: 画像';
      graph?.nodes.forEach((n, i) =>
        list.append(
          element('li', `N${i + 1}: ${[n.service, n.label].filter(Boolean).join(' / ') || '名称不明'}`),
        ),
      );
    } catch (e) {
      if (seq === ticket)
        legend.textContent =
          e.name === 'PasswordException'
            ? 'パスワード欄に再入力して開き直してください。'
            : `表示できません: ${e.message}`;
    }
  }
  root.ontoggle = update;
  select.onchange = update;
  overlay.onchange = update;
}
