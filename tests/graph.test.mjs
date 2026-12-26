import test from 'node:test';
import assert from 'node:assert/strict';
import { recoverGraph } from '../docs/site/lib/graph.js';

const box = (l, t, r, b) => ({ bbox: [l, t, r, b] });
const word = (text, x0, y0, x1, y1) => ({ text, x0, y0, x1, y1 });
const line = (points, dashed = false) => ({ points, dashed });
const head = (tip, base) => ({ tip, base });

test('two rectangles, label, and arrow produce a directed edge', () => {
  const boxes = [box(0, 0, 100, 60), box(200, 0, 300, 60)];
  const words = [word('Alpha', 20, 20, 80, 40), word('Beta', 220, 20, 280, 40)];
  const lines = [
    line([
      [100, 30],
      [200, 30],
    ]),
  ];
  const heads = [head([200, 30], [180, 30])];
  const g = recoverGraph({ boxes, lines, words, heads });
  assert.ok(g);
  assert.equal(g.nodes.length, 2);
  assert.equal(g.edges.length, 1);
  const e = g.edges[0];
  assert.equal(e.direction, 'forward');
  assert.equal(e.dashed, false);
  const src = g.nodes.find((n) => n.id === e.source);
  const dst = g.nodes.find((n) => n.id === e.target);
  assert.equal(src.label, 'Alpha');
  assert.equal(dst.label, 'Beta');
});

test('crossed independent paths do not create a junction', () => {
  const boxes = [box(0, 0, 80, 40), box(200, 0, 280, 40), box(0, 200, 80, 240), box(200, 200, 280, 240)];
  const words = [
    word('A', 10, 10, 30, 30),
    word('B', 210, 10, 230, 30),
    word('C', 10, 210, 30, 230),
    word('D', 210, 210, 230, 230),
  ];
  const lines = [
    line([
      [80, 20],
      [200, 220],
    ]),
    line([
      [80, 220],
      [200, 20],
    ]),
  ];
  const heads = [head([200, 220], [194, 210]), head([200, 20], [194, 30])];
  const g = recoverGraph({ boxes, lines, words, heads });
  assert.ok(g);
  assert.equal(g.edges.length, 2);
  assert.equal(g.nodes.length, 4);
  const labels = new Map(g.nodes.map((n) => [n.id, n.label]));
  assert.deepEqual(
    g.edges.map((e) => [labels.get(e.source), labels.get(e.target), e.direction]),
    [
      ['A', 'D', 'forward'],
      ['C', 'B', 'forward'],
    ],
  );
});

test('nested boxes are parent/child, siblings are not', () => {
  const boxes = [box(0, 0, 300, 200), box(20, 20, 140, 100), box(160, 20, 280, 100)];
  const words = [word('Outer', 10, 5, 60, 18), word('Left', 30, 30, 80, 50), word('Right', 170, 30, 220, 50)];
  const g = recoverGraph({ boxes, lines: [], words, heads: [] });
  assert.ok(g);
  const byLabel = Object.fromEntries(g.nodes.map((n) => [n.label, n]));
  assert.equal(byLabel.Left.parent, byLabel.Outer.id);
  assert.equal(byLabel.Right.parent, byLabel.Outer.id);
  assert.notEqual(byLabel.Left.parent, byLabel.Right.id);
});

test('no spurious endpoint when line does not touch a box', () => {
  const boxes = [box(0, 0, 100, 60), box(200, 0, 300, 60)];
  const words = [word('One', 20, 20, 80, 40), word('Two', 220, 20, 280, 40)];
  const lines = [
    line([
      [120, 30],
      [180, 30],
    ]),
  ];
  const heads = [head([180, 30], [160, 30])];
  const g = recoverGraph({ boxes, lines, words, heads });
  assert.equal(g, null);
});

test('tabular grid yields no graph', () => {
  const boxes = [];
  for (let r = 0; r < 3; r++) {
    for (let c = 0; c < 3; c++) {
      boxes.push(box(c * 100, r * 40, c * 100 + 90, r * 40 + 30));
    }
  }
  const words = boxes.map((b, i) =>
    word(`c${i}`, b.bbox[0] + 5, b.bbox[1] + 5, b.bbox[0] + 40, b.bbox[1] + 25),
  );
  const lines = [];
  for (let r = 0; r < 3; r++) {
    lines.push(
      line([
        [0, r * 40 + 35],
        [290, r * 40 + 35],
      ]),
    );
  }
  const g = recoverGraph({ boxes, lines, words, heads: [] });
  assert.equal(g, null);
});

test('dashed line with bidirectional heads reports both', () => {
  const boxes = [box(0, 0, 100, 60), box(200, 0, 300, 60)];
  const words = [word('X', 20, 20, 80, 40), word('Y', 220, 20, 280, 40)];
  const lines = [
    line(
      [
        [100, 30],
        [200, 30],
      ],
      true,
    ),
  ];
  const heads = [head([100, 30], [120, 30]), head([200, 30], [180, 30])];
  const g = recoverGraph({ boxes, lines, words, heads });
  assert.ok(g);
  assert.equal(g.edges.length, 1);
  assert.equal(g.edges[0].dashed, true);
  assert.equal(g.edges[0].direction, 'both');
});
