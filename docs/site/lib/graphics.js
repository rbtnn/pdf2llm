/** Project PDF.js 6.5 display-list primitives into the same top-left coordinates as text. */
export function walkGraphics(ops, viewport, OPS, transform, visit) {
  let state = { matrix: viewport, dashed: false, stroke: '#000000', fill: '#000000' };
  const stack = [];
  for (let i = 0; i < ops.fnArray.length; i++) {
    const op = ops.fnArray[i],
      args = ops.argsArray[i] || [];
    if (op === OPS.save || op === OPS.paintFormXObjectBegin) {
      stack.push({ ...state });
      if (op === OPS.paintFormXObjectBegin && args[0]) state.matrix = transform(state.matrix, args[0]);
    } else if (op === OPS.restore || op === OPS.paintFormXObjectEnd) {
      if (stack.length) state = stack.pop();
    } else if (op === OPS.transform) state.matrix = transform(state.matrix, args);
    else if (op === OPS.setDash) state.dashed = !!args[0]?.length;
    else if (op === OPS.setStrokeRGBColor) state.stroke = args[0];
    else if (op === OPS.setFillRGBColor) state.fill = args[0];
    else if (op === OPS.setGState) {
      for (const [key, value] of args[0] || []) if (key === 'D') state.dashed = !!value[0]?.length;
    } else if (visit(op, args, state) === false) break;
  }
}

export function bounds(points) {
  let l = Infinity,
    t = Infinity,
    r = -Infinity,
    b = -Infinity;
  for (const [x, y] of points) {
    l = Math.min(l, x);
    t = Math.min(t, y);
    r = Math.max(r, x);
    b = Math.max(b, y);
  }
  return [l, t, r, b];
}
export const distance = (p, q) => Math.hypot(p[0] - q[0], p[1] - q[1]);

// A triangle can point in three directions. Keep plausible tips; the shaft must
// independently corroborate the direction. An open chevron has just one tip.
function arrowTips(points, closed, heads) {
  if (points.length !== 3) return;
  for (const i of closed ? [0, 1, 2] : [1]) {
    const tip = points[i],
      a = points[(i + 1) % 3],
      b = points[(i + 2) % 3];
    const base = [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2];
    const length = distance(tip, base),
      width = distance(a, b);
    if (
      length >= 2 &&
      length <= 24 &&
      width >= length * 0.25 &&
      width <= length * 1.8 &&
      Math.abs(distance(a, tip) - distance(b, tip)) <= length * 0.35
    )
      heads.push({ tip, base });
  }
}

export function vectorGeometry(ops, viewport, pdfjs) {
  const { OPS, Util } = pdfjs;
  const lines = [],
    heads = [],
    boxes = [],
    rules = [];
  let truncated = false,
    budget = 60000;
  function record(points, closed, stroked, filled, state) {
    if (points.length < 2) return;
    if (distance(points[0], points.at(-1)) < 0.1) {
      closed = true;
      points.pop();
    }
    if (points.length < 2) return;
    const bbox = bounds(points),
      [l, t, r, b] = bbox,
      w = r - l,
      h = b - t;
    const style = { dashed: state.dashed, color: stroked ? state.stroke : state.fill };
    if (points.length === 3) arrowTips(points, closed || filled, heads);
    if (closed || (filled && !stroked)) {
      if (points.length === 2) return;
      const rectangular =
        points.length === 4 &&
        points.every(([x, y]) => Math.min(x - l, r - x) < 0.3 && Math.min(y - t, b - y) < 0.3);
      if (rectangular && Math.min(w, h) <= 2 && Math.max(w, h) >= 10) {
        rules.push(
          w > h
            ? [
                [l, (t + b) / 2],
                [r, (t + b) / 2],
              ]
            : [
                [(l + r) / 2, t],
                [(l + r) / 2, b],
              ],
        );
      }
      if (stroked && rectangular)
        rules.push(
          [
            [l, t],
            [r, t],
          ],
          [
            [r, t],
            [r, b],
          ],
          [
            [l, b],
            [r, b],
          ],
          [
            [l, t],
            [l, b],
          ],
        );
      if (w < 12 || h < 10 || points.length > 48) return;
      // Only rounded boxes/ellipses with convincing area, not arbitrary closed artwork.
      const area =
        Math.abs(
          points.reduce((v, [x, y], i) => {
            const q = points[(i + 1) % points.length];
            return v + x * q[1] - q[0] * y;
          }, 0),
        ) / 2;
      if (rectangular || (stroked && area > 0.68 * w * h))
        boxes.push({ bbox, ...style, shape: rectangular ? 'rectangle' : 'rounded' });
    } else if (stroked && Math.max(w, h) >= 4) {
      lines.push({ points, ...style });
      for (let i = 1; i < points.length; i++) {
        const p = points[i - 1],
          q = points[i];
        if (distance(p, q) >= 8 && Math.min(Math.abs(p[0] - q[0]), Math.abs(p[1] - q[1])) < 0.4)
          rules.push([p, q]);
      }
    }
  }
  walkGraphics(ops, viewport, OPS, Util.transform, (op, args, state) => {
    if (op !== OPS.constructPath) return;
    const [paint, data] = args;
    if (!data?.[0]?.length || paint === OPS.endPath) return;
    const stroked = [
      OPS.stroke,
      OPS.closeStroke,
      OPS.fillStroke,
      OPS.eoFillStroke,
      OPS.closeFillStroke,
      OPS.closeEOFillStroke,
    ].includes(paint);
    const filled = paint !== OPS.stroke && paint !== OPS.closeStroke;
    const autoClose = [OPS.closeStroke, OPS.closeFillStroke, OPS.closeEOFillStroke].includes(paint);
    const [a, b, c, d, e, f] = state.matrix;
    const raw = data[0];
    let i = 0,
      points = [];
    const read = () => {
      const x = raw[i++],
        y = raw[i++];
      return [a * x + c * y + e, b * x + d * y + f];
    };
    function flush(closed) {
      if (points.length && points.every((p) => p.every(Number.isFinite)))
        record(points, closed, stroked, filled, state);
      points = [];
    }
    // DrawOPS (not OPS): move, line, cubic, quadratic, close.
    while (i < raw.length) {
      if (--budget < 0) {
        truncated = true;
        return false;
      }
      const cmd = raw[i++];
      if (cmd === 0) {
        flush(false);
        points.push(read());
      } else if (cmd === 1) points.push(read());
      else if (cmd === 4) flush(true);
      else if ((cmd === 2 || cmd === 3) && points.length) {
        const start = points.at(-1),
          control = read(),
          second = cmd === 2 ? read() : null,
          end = read();
        for (let j = 1; j <= 6; j++) {
          const t = j / 6,
            s = 1 - t;
          points.push(
            [0, 1].map((k) =>
              second
                ? s ** 3 * start[k] + 3 * s * s * t * control[k] + 3 * s * t * t * second[k] + t ** 3 * end[k]
                : s * s * start[k] + 2 * s * t * control[k] + t * t * end[k],
            ),
          );
        }
      } else return;
    }
    flush(autoClose);
  });
  return { lines, boxes, heads, rules, truncated };
}
