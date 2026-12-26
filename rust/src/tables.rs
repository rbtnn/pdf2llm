//! Ruled-table geometry from PDF drawing paths.
//! Separate from diagram inference so --no-diagrams still recovers tables.
use crate::layout::{self, Span};
use pdf_oxide::elements::PathOperation;
use pdf_oxide::PdfDocument;
use std::collections::HashMap;

const AXIS_TOL: f64 = 1.6;
const COVER_TOL: f64 = 3.0;

#[derive(Clone, Debug, Default)]
pub struct Cell {
    pub text: String,
    pub rowspan: u32,
    pub colspan: u32,
    pub span_ids: Vec<usize>,
}

#[derive(Clone, Debug)]
pub struct Table {
    pub bbox: [f64; 4],
    pub rows: Vec<Vec<Cell>>,
    simple: bool,
}

impl Table {
    pub fn is_simple(&self) -> bool {
        self.simple
    }

    pub fn markdown(&self) -> String {
        if !self.simple {
            return self.html();
        }
        let cols = self.rows.iter().map(Vec::len).max().unwrap_or(0);
        let mut out = Vec::new();
        for (i, row) in self.rows.iter().enumerate() {
            let cells: Vec<String> = (0..cols)
                .map(|c| {
                    row.get(c)
                        .map(|cell| cell.text.replace('\\', "\\\\").replace('|', "\\|"))
                        .unwrap_or_default()
                })
                .collect();
            out.push(format!("| {} |", cells.join(" | ")));
            if i == 0 {
                out.push(format!("|{}", " --- |".repeat(cols)));
            }
        }
        out.join("\n")
    }

    pub fn html(&self) -> String {
        let mut out = String::from("<table>\n");
        for row in &self.rows {
            out.push_str("<tr>\n");
            for cell in row {
                out.push_str("<td");
                if cell.colspan > 1 {
                    out.push_str(&format!(" colspan=\"{}\"", cell.colspan));
                }
                if cell.rowspan > 1 {
                    out.push_str(&format!(" rowspan=\"{}\"", cell.rowspan));
                }
                out.push('>');
                let text = cell
                    .text
                    .replace('&', "&amp;")
                    .replace('<', "&lt;")
                    .replace('>', "&gt;");
                out.push_str(&text);
                out.push_str("</td>\n");
            }
            out.push_str("</tr>\n");
        }
        out.push_str("</table>\n");
        out
    }
}

#[derive(Clone, Copy, Debug)]
struct HLine {
    y: f64,
    x1: f64,
    x2: f64,
}

#[derive(Clone, Copy, Debug)]
struct VLine {
    x: f64,
    y1: f64,
    y2: f64,
}

fn collect_paths(doc: &PdfDocument, index: usize, top: f64) -> (Vec<HLine>, Vec<VLine>) {
    let mut hs = Vec::new();
    let mut vs = Vec::new();
    let xy = |x: f32, y: f32| [x as f64, top - y as f64];
    let mut add = |a: [f64; 2], b: [f64; 2]| {
        let dx = (b[0] - a[0]).abs();
        let dy = (b[1] - a[1]).abs();
        if dy <= AXIS_TOL && dx >= 6. {
            hs.push(HLine {
                y: (a[1] + b[1]) * 0.5,
                x1: a[0].min(b[0]),
                x2: a[0].max(b[0]),
            });
        } else if dx <= AXIS_TOL && dy >= 6. {
            vs.push(VLine {
                x: (a[0] + b[0]) * 0.5,
                y1: a[1].min(b[1]),
                y2: a[1].max(b[1]),
            });
        }
    };
    for path in doc
        .extract_paths(index)
        .unwrap_or_default()
        .into_iter()
        .take(20_000)
    {
        let stroked = path.stroke_color.is_some();
        let filled = path.fill_color.is_some();
        let mut pts: Vec<[f64; 2]> = Vec::new();
        // PDF producers often draw table rules as thin filled polygons rather
        // than rectangles. Treat such subpaths like thin rectangles, and let
        // fills implicitly close their subpaths.
        let mut flush = |pts: &mut Vec<[f64; 2]>, close: bool, thin_hint: bool| {
            let close = close || (filled && !stroked);
            let thin = thin_hint
                || (filled
                    && !stroked
                    && !pts.is_empty()
                    && {
                        let (mut l, mut t, mut r, mut b) = (
                            f64::INFINITY,
                            f64::INFINITY,
                            f64::NEG_INFINITY,
                            f64::NEG_INFINITY,
                        );
                        for p in pts.iter() {
                            l = l.min(p[0]);
                            t = t.min(p[1]);
                            r = r.max(p[0]);
                            b = b.max(p[1]);
                        }
                        (r - l <= 2.5 && b - t >= 6.) || (b - t <= 2.5 && r - l >= 6.)
                    });
            if stroked || (filled && thin) {
                for s in pts.windows(2) {
                    add(s[0], s[1]);
                }
                if close && pts.len() >= 3 {
                    add(pts[pts.len() - 1], pts[0]);
                }
            }
            pts.clear();
        };
        for op in path.operations.iter().take(8_000) {
            match *op {
                PathOperation::MoveTo(x, y) => {
                    flush(&mut pts, false, false);
                    pts.push(xy(x, y));
                }
                PathOperation::LineTo(x, y) | PathOperation::CurveTo(_, _, _, _, x, y) => {
                    pts.push(xy(x, y));
                }
                PathOperation::Rectangle(x, y, w, h) => {
                    flush(&mut pts, false, false);
                    let thin = w.abs() <= 2.5 || h.abs() <= 2.5;
                    pts.extend([xy(x, y), xy(x + w, y), xy(x + w, y + h), xy(x, y + h)]);
                    flush(&mut pts, true, thin);
                }
                PathOperation::ClosePath => flush(&mut pts, true, false),
            }
        }
        flush(&mut pts, false, false);
    }
    (merge_h(hs), merge_v(vs))
}

fn merge_h(mut lines: Vec<HLine>) -> Vec<HLine> {
    lines.sort_by(|a, b| a.y.total_cmp(&b.y).then(a.x1.total_cmp(&b.x1)));
    let mut out: Vec<HLine> = Vec::new();
    for line in lines {
        if let Some(last) = out.last_mut() {
            let touches = line.x1 <= last.x2 + 2.5 && line.x2 >= last.x1 - 2.5;
            if (line.y - last.y).abs() <= AXIS_TOL && touches {
                last.x1 = last.x1.min(line.x1);
                last.x2 = last.x2.max(line.x2);
                continue;
            }
        }
        out.push(line);
    }
    out
}

fn merge_v(mut lines: Vec<VLine>) -> Vec<VLine> {
    lines.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y1.total_cmp(&b.y1)));
    let mut out: Vec<VLine> = Vec::new();
    for line in lines {
        if let Some(last) = out.last_mut() {
            let touches = line.y1 <= last.y2 + 2.5 && line.y2 >= last.y1 - 2.5;
            if (line.x - last.x).abs() <= AXIS_TOL && touches {
                last.y1 = last.y1.min(line.y1);
                last.y2 = last.y2.max(line.y2);
                continue;
            }
        }
        out.push(line);
    }
    out
}

fn intersects(h: &HLine, v: &VLine) -> bool {
    v.x >= h.x1 - AXIS_TOL
        && v.x <= h.x2 + AXIS_TOL
        && h.y >= v.y1 - AXIS_TOL
        && h.y <= v.y2 + AXIS_TOL
}

fn h_cover(lines: &[HLine], y: f64, x1: f64, x2: f64) -> bool {
    lines
        .iter()
        .any(|h| (h.y - y).abs() <= AXIS_TOL && h.x1 <= x1 + COVER_TOL && h.x2 >= x2 - COVER_TOL)
}

fn v_cover(lines: &[VLine], x: f64, y1: f64, y2: f64) -> bool {
    lines
        .iter()
        .any(|v| (v.x - x).abs() <= AXIS_TOL && v.y1 <= y1 + COVER_TOL && v.y2 >= y2 - COVER_TOL)
}

fn unique(mut values: Vec<f64>) -> Vec<f64> {
    values.sort_by(f64::total_cmp);
    let mut out = Vec::new();
    for value in values {
        if out
            .last()
            .is_none_or(|last: &f64| (value - *last).abs() > AXIS_TOL)
        {
            out.push(value);
        }
    }
    out
}

fn find(parent: &mut [usize], x: usize) -> usize {
    if parent[x] != x {
        parent[x] = find(parent, parent[x]);
    }
    parent[x]
}

fn union(parent: &mut [usize], a: usize, b: usize) {
    let (a, b) = (find(parent, a), find(parent, b));
    if a != b {
        parent[b] = a;
    }
}

fn median_size(spans: &[Span]) -> f64 {
    let mut sizes: Vec<f64> = spans.iter().map(|span| span.size).collect();
    sizes.sort_by(f64::total_cmp);
    sizes.get(sizes.len() / 2).copied().unwrap_or(10.).max(1.)
}

fn join_cell_spans(spans: &[Span], base: f64) -> String {
    let mut spans: Vec<&Span> = spans
        .iter()
        .filter(|span| !span.text.trim().is_empty())
        .collect();
    spans.sort_by(|a, b| a.y.total_cmp(&b.y).then(a.x.total_cmp(&b.x)));
    let mut out = String::new();
    let mut start = 0usize;
    while start < spans.len() {
        let y = spans[start].y;
        let mut end = start + 1;
        while end < spans.len() && (spans[end].y - y).abs() <= base * 0.4 {
            end += 1;
        }
        let mut line: Vec<Span> = spans[start..end].iter().map(|s| (*s).clone()).collect();
        line.sort_by(|a, b| a.x.total_cmp(&b.x));
        let text = layout::join(&line);
        let text = text.trim();
        if !text.is_empty() {
            if !out.is_empty() {
                out.push(' ');
            }
            out.push_str(text);
        }
        start = end;
    }
    out
}

fn extension_row(
    spans: &[Span],
    xs: &[f64],
    base: f64,
) -> Option<Vec<Cell>> {
    if spans.is_empty() || xs.len() < 2 {
        return None;
    }
    let nc = xs.len() - 1;
    let mut columns: Vec<Vec<Span>> = vec![Vec::new(); nc];
    for span in spans {
        if span.text.trim().is_empty() {
            continue;
        }
        let cx = (span.x + span.right) * 0.5;
        let col = xs
            .iter()
            .position(|x| cx < *x)
            .unwrap_or(xs.len())
            .saturating_sub(1);
        if cx >= xs[0] - COVER_TOL && cx <= xs[xs.len() - 1] + COVER_TOL && col < nc {
            columns[col].push(span.clone());
        }
    }
    let occupied = columns.iter().filter(|spans| !spans.is_empty()).count();
    if occupied < 2 {
        return None;
    }
    Some(
        columns
            .into_iter()
            .map(|spans| Cell {
                text: join_cell_spans(&spans, base),
                rowspan: 1,
                colspan: 1,
                span_ids: spans.iter().filter_map(|span| span.id).collect(),
            })
            .collect(),
    )
}

fn build_table(hs: &[HLine], vs: &[VLine], spans: &[Span]) -> Option<Table> {
    if hs.len() < 2 || vs.len() < 2 {
        return None;
    }
    let ys = unique(hs.iter().map(|h| h.y).collect());
    let mut xs = unique(vs.iter().map(|v| v.x).collect());
    // Some tables use internal vertical rules without outer side borders, or
    // place the outer borders only around the header. Horizontal rules still
    // define the table width, so keep their well-supported outer edges as
    // column boundaries. Requiring two aligned rules avoids treating a single
    // stray underline as a phantom column.
    if !hs.is_empty() {
        let left = hs
            .iter()
            .map(|h| h.x1)
            .min_by(f64::total_cmp)
            .unwrap_or(f64::INFINITY);
        let right = hs
            .iter()
            .map(|h| h.x2)
            .max_by(f64::total_cmp)
            .unwrap_or(f64::NEG_INFINITY);
        let supported = |target: f64, left_edge: bool| {
            hs.iter()
                .filter(|h| {
                    let edge = if left_edge { h.x1 } else { h.x2 };
                    (edge - target).abs() <= AXIS_TOL
                })
                .count()
                >= 2
        };
        if supported(left, true) && xs.first().is_none_or(|x| left < x - AXIS_TOL) {
            xs.push(left);
        }
        if supported(right, false) && xs.last().is_none_or(|x| right > x + AXIS_TOL) {
            xs.push(right);
        }
        xs = unique(xs);
    }
    if ys.len() < 2 || xs.len() < 2 || (ys.len() - 1) * (xs.len() - 1) < 2 {
        return None;
    }
    let nr = ys.len() - 1;
    let nc = xs.len() - 1;
    let bbox = [xs[0], ys[0], xs[xs.len() - 1], ys[ys.len() - 1]];
    let mut raw: HashMap<(usize, usize), Vec<Span>> = HashMap::new();
    for span in spans {
        if span.text.trim().is_empty() {
            continue;
        }
        let cx = (span.x + span.right) * 0.5;
        if cx < bbox[0] || cx > bbox[2] || span.y < bbox[1] || span.y > bbox[3] {
            continue;
        }
        let c = xs
            .iter()
            .position(|x| cx < *x)
            .unwrap_or(xs.len())
            .saturating_sub(1);
        let r = ys
            .iter()
            .position(|y| span.y < *y)
            .unwrap_or(ys.len())
            .saturating_sub(1);
        if r < nr && c < nc {
            raw.entry((r, c)).or_default().push(span.clone());
        }
    }
    let occupied = |r: usize, c: usize| {
        raw.get(&(r, c))
            .is_some_and(|spans| spans.iter().any(|s| !s.text.trim().is_empty()))
    };
    let mut parent: Vec<usize> = (0..nr * nc).collect();
    let cell = |r: usize, c: usize| r * nc + c;
    for r in 0..nr {
        for c in 0..nc {
            if c + 1 < nc && !v_cover(vs, xs[c + 1], ys[r], ys[r + 1]) {
                // A missing rule between two text-bearing cells can be an
                // unstyled table border rather than a merged cell. Empty
                // cells on both sides likewise stay separate so blank form
                // rows do not collapse into accidental rowspans.
                let left = occupied(r, c);
                let right = occupied(r, c + 1);
                if left != right {
                    union(&mut parent, cell(r, c), cell(r, c + 1));
                }
            }
            if r + 1 < nr && !h_cover(hs, ys[r + 1], xs[c], xs[c + 1]) {
                let above = occupied(r, c);
                let below = occupied(r + 1, c);
                if above != below {
                    union(&mut parent, cell(r, c), cell(r + 1, c));
                }
            }
        }
    }
    let mut groups: HashMap<usize, (usize, usize, usize, usize, usize)> = HashMap::new();
    for r in 0..nr {
        for c in 0..nc {
            let root = find(&mut parent, cell(r, c));
            let e = groups.entry(root).or_insert((r, r, c, c, 0));
            e.0 = e.0.min(r);
            e.1 = e.1.max(r);
            e.2 = e.2.min(c);
            e.3 = e.3.max(c);
            e.4 += 1;
        }
    }
    for (r0, r1, c0, c1, count) in groups.values().copied() {
        if count != (r1 - r0 + 1) * (c1 - c0 + 1) {
            return None;
        }
    }
    let mut assigned: HashMap<usize, Vec<Span>> = HashMap::new();
    for ((r, c), spans) in raw {
        let root = find(&mut parent, cell(r, c));
        if groups.contains_key(&root) {
            assigned.entry(root).or_default().extend(spans);
        }
    }
    let base = median_size(spans);
    let mut group_cells: Vec<(usize, usize, Cell)> = Vec::new();
    for (root, (r0, r1, c0, c1, _)) in groups {
        let mut text_spans = assigned.remove(&root).unwrap_or_default();
        text_spans.sort_by(|a, b| a.y.total_cmp(&b.y).then(a.x.total_cmp(&b.x)));
        group_cells.push((
            r0,
            c0,
            Cell {
                text: join_cell_spans(&text_spans, base),
                rowspan: (r1 - r0 + 1) as u32,
                colspan: (c1 - c0 + 1) as u32,
                span_ids: text_spans.iter().filter_map(|span| span.id).collect(),
            },
        ));
    }
    group_cells.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));
    let simple = group_cells
        .iter()
        .all(|(_, _, c)| c.rowspan == 1 && c.colspan == 1);
    let mut rows: Vec<Vec<Cell>> = vec![Vec::new(); nr];
    let mut any = false;
    for (row, _, cell) in group_cells {
        any |= !cell.text.trim().is_empty();
        rows[row].push(cell);
    }
    if !any {
        return None;
    }

    let center_inside = |span: &Span| {
        let cx = (span.x + span.right) * 0.5;
        cx >= bbox[0] - COVER_TOL && cx <= bbox[2] + COVER_TOL
    };
    let top: Vec<Span> = spans
        .iter()
        .filter(|span| {
            !span.text.trim().is_empty()
                && center_inside(span)
                && span.y < ys[0]
                && ys[0] - span.y <= base * 2.5
        })
        .cloned()
        .collect();
    let vertical_bottom = vs
        .iter()
        .map(|v| v.y2)
        .fold(ys[ys.len() - 1], f64::max);
    let bottom_limit = vertical_bottom.min(ys[ys.len() - 1] + base * 12.0);
    let bottom_candidates: Vec<Span> = spans
        .iter()
        .filter(|span| {
            !span.text.trim().is_empty()
                && center_inside(span)
                && span.y > ys[ys.len() - 1]
                && span.y <= bottom_limit
        })
        .cloned()
        .collect();
    let bottom = bottom_candidates
        .iter()
        .map(|span| span.y)
        .min_by(f64::total_cmp)
        .filter(|first| *first - ys[ys.len() - 1] <= base * 3.0)
        .and_then(|_| extension_row(&bottom_candidates, &xs, base));
    let top_row = extension_row(&top, &xs, base);
    if let Some(row) = top_row {
        any |= row.iter().any(|cell| !cell.text.trim().is_empty());
        rows.insert(0, row);
    }
    if let Some(row) = bottom {
        any |= row.iter().any(|cell| !cell.text.trim().is_empty());
        rows.push(row);
    }
    let _ = any;
    let bbox = [
        bbox[0],
        top.iter().map(|s| s.y).min_by(f64::total_cmp).unwrap_or(bbox[1]).min(bbox[1]),
        bbox[2],
        bottom_candidates
            .iter()
            .map(|s| s.y)
            .max_by(f64::total_cmp)
            .unwrap_or(bbox[3])
            .max(bbox[3]),
    ];
    Some(Table { bbox, rows, simple })
}

pub fn extract(doc: &PdfDocument, index: usize, top: f64, spans: &[Span]) -> Vec<Table> {
    let (hs, vs) = collect_paths(doc, index, top);
    if hs.is_empty() || vs.is_empty() {
        return Vec::new();
    }
    let n = hs.len() + vs.len();
    let mut parent: Vec<usize> = (0..n).collect();
    for (hi, h) in hs.iter().enumerate() {
        for (vi, v) in vs.iter().enumerate() {
            if intersects(h, v) {
                union(&mut parent, hi, hs.len() + vi);
            }
        }
    }
    let mut comps: HashMap<usize, (Vec<usize>, Vec<usize>)> = HashMap::new();
    for hi in 0..hs.len() {
        let root = find(&mut parent, hi);
        comps.entry(root).or_default().0.push(hi);
    }
    for vi in 0..vs.len() {
        let root = find(&mut parent, hs.len() + vi);
        comps.entry(root).or_default().1.push(vi);
    }
    let mut tables = Vec::new();
    for (his, vis) in comps.values() {
        if his.len() < 2 || vis.len() < 2 {
            continue;
        }
        let hh: Vec<HLine> = his.iter().map(|&i| hs[i]).collect();
        let vv: Vec<VLine> = vis.iter().map(|&i| vs[i]).collect();
        if let Some(table) = build_table(&hh, &vv, spans) {
            tables.push(table);
        }
    }
    tables.sort_by(|a, b| {
        a.bbox[1]
            .total_cmp(&b.bbox[1])
            .then(a.bbox[0].total_cmp(&b.bbox[0]))
    });
    tables
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn horizontal_merge_keeps_disjoint_segments() {
        let merged = merge_h(vec![
            HLine { y: 10., x1: 50., x2: 100. },
            HLine { y: 10.5, x1: 0., x2: 30. },
        ]);
        assert_eq!(merged.len(), 2);
        assert!(merged.iter().any(|h| h.x1 == 0. && h.x2 == 30.));
    }

    #[test]
    fn horizontal_merge_bridges_nearby_adjacent_rules() {
        let merged = merge_h(vec![
            HLine { y: 10., x1: 50., x2: 100. },
            HLine { y: 10.5, x1: 0., x2: 30. },
            HLine { y: 11., x1: 25., x2: 55. },
        ]);
        assert_eq!(merged.len(), 2);
        assert!(merged.iter().any(|h| h.x1 == 0. && h.x2 == 55.));
    }

    #[test]
    fn vertical_merge_keeps_disjoint_segments() {
        let merged = merge_v(vec![
            VLine { x: 10., y1: 50., y2: 100. },
            VLine { x: 10.5, y1: 0., y2: 30. },
        ]);
        assert_eq!(merged.len(), 2);
        assert!(merged.iter().any(|v| v.y1 == 0. && v.y2 == 30.));
    }

    #[test]
    fn rejects_simple_frame() {
        let h = [
            HLine {
                y: 10.,
                x1: 0.,
                x2: 100.,
            },
            HLine {
                y: 40.,
                x1: 0.,
                x2: 100.,
            },
        ];
        let v = [
            VLine {
                x: 0.,
                y1: 10.,
                y2: 40.,
            },
            VLine {
                x: 100.,
                y1: 10.,
                y2: 40.,
            },
        ];
        assert!(build_table(&h, &v, &[]).is_none());
    }

    #[test]
    fn merges_missing_internal_borders_into_spans() {
        let h = [
            HLine {
                y: 0.,
                x1: 0.,
                x2: 100.,
            },
            HLine {
                y: 20.,
                x1: 0.,
                x2: 100.,
            },
            HLine {
                y: 40.,
                x1: 0.,
                x2: 100.,
            },
        ];
        let v = [
            VLine {
                x: 0.,
                y1: 0.,
                y2: 40.,
            },
            VLine {
                x: 50.,
                y1: 20.,
                y2: 40.,
            },
            VLine {
                x: 100.,
                y1: 0.,
                y2: 40.,
            },
        ];
        let spans = [
            Span {
                x: 60.,
                y: 10.,
                right: 80.,
                size: 10.,
                bold: false,
                mono: false,
                id: None,
                text: "Header".into(),
                confidence: None,
            },
            Span {
                x: 5.,
                y: 30.,
                right: 20.,
                size: 10.,
                bold: false,
                mono: false,
                id: None,
                text: "A".into(),
                confidence: None,
            },
            Span {
                x: 55.,
                y: 30.,
                right: 70.,
                size: 10.,
                bold: false,
                mono: false,
                id: None,
                text: "B".into(),
                confidence: None,
            },
        ];
        let table = build_table(&h, &v, &spans).unwrap();
        assert!(!table.is_simple());
        assert!(table.html().contains("colspan=\"2\""));
        assert!(table.html().contains("Header"));
    }

    #[test]
    fn extends_ruled_grid_with_aligned_header_and_tail_rows() {
        let h = [
            HLine { y: 20., x1: 0., x2: 100. },
            HLine { y: 40., x1: 0., x2: 100. },
        ];
        let v = [
            VLine { x: 0., y1: 20., y2: 60. },
            VLine { x: 50., y1: 20., y2: 60. },
        ];
        let spans = [
            Span { x: 10., y: 5., right: 30., size: 10., bold: false, mono: false, id: Some(1), text: "Header".into(), confidence: None },
            Span { x: 60., y: 5., right: 80., size: 10., bold: false, mono: false, id: Some(2), text: "Value".into(), confidence: None },
            Span { x: 10., y: 30., right: 20., size: 10., bold: false, mono: false, id: Some(3), text: "Pack".into(), confidence: None },
            Span { x: 60., y: 30., right: 80., size: 10., bold: false, mono: false, id: Some(4), text: "Description".into(), confidence: None },
            Span { x: 10., y: 50., right: 20., size: 10., bold: false, mono: false, id: Some(5), text: "Tail".into(), confidence: None },
            Span { x: 60., y: 50., right: 90., size: 10., bold: false, mono: false, id: Some(6), text: "Bottom".into(), confidence: None },
        ];
        let table = build_table(&h, &v, &spans).unwrap();
        assert_eq!(table.rows.len(), 3);
        assert_eq!(table.rows[0][0].text, "Header");
        assert_eq!(table.rows[2][1].text, "Bottom");
    }

    #[test]
    fn missing_rule_between_two_populated_cells_keeps_columns() {
        let h = [
            HLine { y: 0., x1: 0., x2: 150. },
            HLine { y: 20., x1: 0., x2: 150. },
            HLine { y: 40., x1: 0., x2: 150. },
        ];
        let v = [
            VLine { x: 50., y1: 0., y2: 40. },
            VLine { x: 100., y1: 20., y2: 40. },
        ];
        let spans = [
            Span { x: 10., y: 10., right: 20., size: 10., bold: false, mono: false, id: Some(1), text: "Row".into(), confidence: None },
            Span { x: 60., y: 10., right: 80., size: 10., bold: false, mono: false, id: Some(2), text: "Mitosis".into(), confidence: None },
            Span { x: 110., y: 10., right: 130., size: 10., bold: false, mono: false, id: Some(3), text: "Meiosis".into(), confidence: None },
            Span { x: 10., y: 30., right: 20., size: 10., bold: false, mono: false, id: Some(4), text: "A".into(), confidence: None },
            Span { x: 60., y: 30., right: 70., size: 10., bold: false, mono: false, id: Some(5), text: "1".into(), confidence: None },
            Span { x: 110., y: 30., right: 120., size: 10., bold: false, mono: false, id: Some(6), text: "2".into(), confidence: None },
        ];
        let table = build_table(&h, &v, &spans).unwrap();
        assert!(table.is_simple());
        assert!(table.markdown().contains("| Row | Mitosis | Meiosis |"));
    }

    #[test]
    fn missing_rule_between_empty_cells_keeps_rows_apart() {
        let h = [
            HLine { y: 0., x1: 0., x2: 100. },
            HLine { y: 20., x1: 0., x2: 50. },
            HLine { y: 40., x1: 0., x2: 100. },
        ];
        let v = [
            VLine { x: 0., y1: 0., y2: 40. },
            VLine { x: 50., y1: 0., y2: 40. },
        ];
        let spans = [
            Span { x: 10., y: 10., right: 20., size: 10., bold: false, mono: false, id: Some(1), text: "Header".into(), confidence: None },
            Span { x: 10., y: 30., right: 20., size: 10., bold: false, mono: false, id: Some(2), text: "Row".into(), confidence: None },
        ];
        let table = build_table(&h, &v, &spans).unwrap();
        assert_eq!(table.rows.len(), 2);
        assert!(table.rows.iter().all(|row| row.len() == 2));
    }

    #[test]
    fn builds_markdown_table() {
        let h = [
            HLine {
                y: 10.,
                x1: 0.,
                x2: 100.,
            },
            HLine {
                y: 25.,
                x1: 0.,
                x2: 100.,
            },
            HLine {
                y: 40.,
                x1: 0.,
                x2: 100.,
            },
        ];
        let v = [
            VLine {
                x: 0.,
                y1: 10.,
                y2: 40.,
            },
            VLine {
                x: 50.,
                y1: 10.,
                y2: 40.,
            },
            VLine {
                x: 100.,
                y1: 10.,
                y2: 40.,
            },
        ];
        let spans = [
            Span {
                x: 2.,
                y: 18.,
                right: 20.,
                size: 10.,
                bold: false,
                mono: false,
                id: Some(10),
                text: "A".into(),
                confidence: None,
            },
            Span {
                x: 52.,
                y: 18.,
                right: 70.,
                size: 10.,
                bold: false,
                mono: false,
                id: Some(11),
                text: "B".into(),
                confidence: None,
            },
            Span {
                x: 2.,
                y: 33.,
                right: 20.,
                size: 10.,
                bold: false,
                mono: false,
                id: Some(12),
                text: "1".into(),
                confidence: None,
            },
            Span {
                x: 52.,
                y: 33.,
                right: 70.,
                size: 10.,
                bold: false,
                mono: false,
                id: Some(13),
                text: "2".into(),
                confidence: None,
            },
        ];
        let table = build_table(&h, &v, &spans).unwrap();
        assert!(table.is_simple());
        assert!(table.markdown().contains("| A | B |"));
        assert!(table.markdown().contains("| 1 | 2 |"));
        assert_eq!(table.rows[0][0].span_ids, vec![10]);
        assert_eq!(table.rows[0][1].span_ids, vec![11]);
        assert_eq!(table.rows[1][0].span_ids, vec![12]);
        assert_eq!(table.rows[1][1].span_ids, vec![13]);

    }
}
