//! Ruled-table geometry from PDF drawing paths.
//! Separate from diagram inference so --no-diagrams still recovers tables.
use crate::layout::{self, Span};
use pdf_oxide::elements::PathOperation;
use pdf_oxide::PdfDocument;
use std::collections::HashMap;

const AXIS_TOL: f64 = 1.6;

#[derive(Clone, Debug)]
pub struct Cell {
    pub text: String,
    pub rowspan: u32,
    pub colspan: u32,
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
        let mut flush = |pts: &mut Vec<[f64; 2]>, close: bool, thin: bool| {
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
            if (line.y - last.y).abs() <= AXIS_TOL && line.x1 <= last.x2 + 2.5 {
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
            if (line.x - last.x).abs() <= AXIS_TOL && line.y1 <= last.y2 + 2.5 {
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
        .any(|h| (h.y - y).abs() <= AXIS_TOL && h.x1 <= x1 + AXIS_TOL && h.x2 >= x2 - AXIS_TOL)
}

fn v_cover(lines: &[VLine], x: f64, y1: f64, y2: f64) -> bool {
    lines
        .iter()
        .any(|v| (v.x - x).abs() <= AXIS_TOL && v.y1 <= y1 + AXIS_TOL && v.y2 >= y2 - AXIS_TOL)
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

fn build_table(hs: &[HLine], vs: &[VLine], spans: &[Span]) -> Option<Table> {
    if hs.len() < 2 || vs.len() < 2 {
        return None;
    }
    let ys = unique(hs.iter().map(|h| h.y).collect());
    let xs = unique(vs.iter().map(|v| v.x).collect());
    if ys.len() < 2 || xs.len() < 2 || (ys.len() - 1) * (xs.len() - 1) < 2 {
        return None;
    }
    let nr = ys.len() - 1;
    let nc = xs.len() - 1;
    let mut parent: Vec<usize> = (0..nr * nc).collect();
    let cell = |r: usize, c: usize| r * nc + c;
    for r in 0..nr {
        for c in 0..nc {
            if c + 1 < nc && !v_cover(vs, xs[c + 1], ys[r], ys[r + 1]) {
                union(&mut parent, cell(r, c), cell(r, c + 1));
            }
            if r + 1 < nr && !h_cover(hs, ys[r + 1], xs[c], xs[c + 1]) {
                union(&mut parent, cell(r, c), cell(r + 1, c));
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
    let bbox = [xs[0], ys[0], xs[xs.len() - 1], ys[ys.len() - 1]];
    let mut assigned: HashMap<usize, Vec<Span>> = HashMap::new();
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
            let root = find(&mut parent, cell(r, c));
            if groups.contains_key(&root) {
                assigned.entry(root).or_default().push(span.clone());
            }
        }
    }
    let mut group_cells: Vec<(usize, usize, Cell)> = Vec::new();
    for (root, (r0, r1, c0, c1, _)) in groups {
        let mut text_spans = assigned.remove(&root).unwrap_or_default();
        text_spans.sort_by(|a, b| a.y.total_cmp(&b.y).then(a.x.total_cmp(&b.x)));
        group_cells.push((
            r0,
            c0,
            Cell {
                text: layout::join(&text_spans),
                rowspan: (r1 - r0 + 1) as u32,
                colspan: (c1 - c0 + 1) as u32,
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
                text: "2".into(),
                confidence: None,
            },
        ];
        let table = build_table(&h, &v, &spans).unwrap();
        assert!(table.is_simple());
        assert!(table.markdown().contains("| A | B |"));
        assert!(table.markdown().contains("| 1 | 2 |"));
    }
}
