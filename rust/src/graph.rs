//! Evidence shared by draw.io, native PDF paths and raster diagrams.
use crate::layout::Span;
use crate::linework::{Rule, Stroke};
use serde::Serialize;
use std::collections::HashMap;
use std::fmt::Write;

pub type Bounds = [f64; 4];
pub type Point = [f64; 2];
#[derive(Debug, Serialize, Default, Clone)]
pub struct Node {
    pub id: String,
    pub label: String,
    pub service: String,
    pub shape: String,
    pub parent: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inferred_parent: Option<String>,
    pub bbox: Option<Bounds>,
    pub similarity: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outline: Option<Stroke>,
}
#[derive(Debug, Serialize, Default)]
pub struct Edge {
    pub source: String,
    pub target: String,
    pub label: String,
    pub direction: String,
    pub dashed: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub color: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub legend_label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub legend_hint: Option<String>,
    pub resolved: bool,
    pub points: Vec<Point>,
}
#[derive(Debug, Serialize, Default)]
pub struct Diagram {
    pub name: String,
    pub source: String,
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
    pub warnings: Vec<String>,
}
fn cell(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('\\', "\\\\")
        .replace('|', "\\|")
        .replace(['\r', '\n'], " ")
}
fn escape(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if c.is_alphanumeric() || " ._:/-".contains(c) {
            out.push(c);
        } else {
            let _ = write!(out, "#{};", c as u32);
        }
    }
    out
}
pub fn direction(start: bool, end: bool) -> String {
    match (start, end) {
        (true, true) => "both",
        (false, true) => "forward",
        (true, false) => "reverse",
        _ => "none",
    }
    .into()
}
impl Diagram {
    pub fn markdown(&self) -> String {
        let exact = self.source == "drawio";
        let mut md = format!(
            "### {}（{}）\n\n",
            cell(&self.name),
            if exact {
                "draw.io 編集データ"
            } else {
                "図形から推定・原図と要照合"
            }
        );
        for w in &self.warnings {
            let _ = writeln!(md, "> {}\n", cell(w));
        }
        let ids: HashMap<_, _> = self
            .nodes
            .iter()
            .enumerate()
            .map(|(i, n)| (n.id.as_str(), format!("N{}", i + 1)))
            .collect();
        // Large diagrams often contain many instances with the same label. Make
        // every link readable without first looking up two opaque node IDs.
        let by_id: HashMap<_, _> = self.nodes.iter().map(|n| (n.id.as_str(), n)).collect();
        let endpoint_name = |s: &str| {
            let Some(n) = by_id.get(s) else {
                return String::new();
            };
            let name = match (n.service.as_str(), n.label.as_str()) {
                ("", "") => n.shape.clone(),
                ("", label) => label.into(),
                (ty, label) if label.is_empty() || label.eq_ignore_ascii_case(ty) => ty.into(),
                (ty, label) => format!("{ty}: {label}"),
            };
            let parent = n
                .parent
                .as_deref()
                .or(n.inferred_parent.as_deref())
                .and_then(|p| ids.get(p));
            if let Some(p) = parent {
                format!(
                    "{} [{}{}]",
                    cell(&name),
                    p,
                    if n.inferred_parent.is_some() { "?" } else { "" }
                )
            } else {
                cell(&name)
            }
        };
        let mut flow = "```mermaid\nflowchart TD\n".to_string();
        let mut children: HashMap<&str, Vec<(&str, String)>> = HashMap::new();
        md.push_str("| ID | ラベル | 図形 / サービス | 親グループ |\n| --- | --- | --- | --- |\n");
        for n in &self.nodes {
            let id = &ids[n.id.as_str()];
            let ty = if n.service.is_empty() {
                &n.shape
            } else {
                &n.service
            };
            let parent = n
                .parent
                .as_deref()
                .or(n.inferred_parent.as_deref())
                .and_then(|k| ids.get(k))
                .map(String::as_str)
                .unwrap_or("");
            let score = n
                .similarity
                .map(|v| {
                    if n.shape == "icon + OCR" {
                        format!("（類似度 {v:.3}・OCR併用候補）")
                    } else {
                        format!("（類似度 {v:.3}）")
                    }
                })
                .unwrap_or_default();
            let _ = writeln!(
                md,
                "| {id} | {} | {}{score} | {parent}{} |",
                cell(&n.label),
                cell(ty),
                if n.inferred_parent.is_some() {
                    "（配置から推定）"
                } else {
                    ""
                }
            );
            children.entry(parent).or_default().push((
                id,
                format!("{id}[\"{id} {} {}\"]", escape(ty), escape(&n.label)),
            ));
        }
        fn render_nodes(
            flow: &mut String,
            children: &HashMap<&str, Vec<(&str, String)>>,
            parent: &str,
            depth: usize,
        ) {
            let Some(items) = children.get(parent) else {
                return;
            };
            let pad = "  ".repeat(depth);
            for (id, label) in items {
                if children.contains_key(id) {
                    let _ = writeln!(flow, "{pad}subgraph {label}");
                    render_nodes(flow, children, id, depth + 1);
                    let _ = writeln!(flow, "{pad}end");
                } else {
                    let _ = writeln!(flow, "{pad}{label}");
                }
            }
        }
        render_nodes(&mut flow, &children, "", 1);
        if self.nodes.iter().any(|n| n.outline.is_some()) {
            md.push_str(
                "\n枠の情報（色・線種・内側の ID。図上の包含で、通信や権限を意味しません）:\n\n",
            );
            for n in &self.nodes {
                let Some(s) = &n.outline else {
                    continue;
                };
                let id = &ids[n.id.as_str()];
                let inner = children
                    .get(id.as_str())
                    .map(|v| v.iter().map(|(k, _)| *k).collect::<Vec<_>>().join(", "))
                    .unwrap_or_default();
                let _ = writeln!(
                    md,
                    "- {id} {} {}{}",
                    cell(&s.color),
                    if s.dashed { "破線" } else { "実線" },
                    if inner.is_empty() {
                        String::new()
                    } else {
                        format!(" → 内側: {inner}")
                    }
                );
            }
        }
        if self.edges.iter().any(|e| e.legend_label.is_some()) {
            md.push_str("\n凡例候補（横線と隣接ラベルから推定。接続には含めません）:\n\n");
            for e in &self.edges {
                if let Some(label) = &e.legend_label {
                    let _ = writeln!(
                        md,
                        "- {} {} {}: {}",
                        cell(&e.color),
                        if e.dashed { "破線" } else { "実線" },
                        e.direction,
                        cell(label)
                    );
                }
            }
        }
        if self.edges.iter().any(|e| e.legend_label.is_none()) {
            md.push_str("\n接続（図上の表記であり、通信許可を示しません。角括弧内は親、? は配置からの推定）:\n\n");
        }
        for e in self.edges.iter().filter(|e| e.legend_label.is_none()) {
            let key = |s: &str| ids.get(s).map(String::as_str).unwrap_or("不明");
            let (a, b) = (key(&e.source), key(&e.target));
            let arrow = match e.direction.as_str() {
                "forward" => "→",
                "reverse" => "←",
                "both" => "↔",
                _ => "―",
            };
            let _ = writeln!(
                md,
                "- {a} {arrow} {b}（{}）{}",
                if self.source == "raster" {
                    if e.dashed {
                        "破線・推定"
                    } else {
                        "推定"
                    }
                } else if e.dashed {
                    "破線"
                } else {
                    "実線"
                },
                format_args!(
                    "{}{}",
                    cell(&e.label),
                    if e.color.is_empty() {
                        String::new()
                    } else {
                        format!(" [{}]", cell(&e.color))
                    }
                )
            );
            if !e.resolved {
                continue;
            }
            let _ = writeln!(
                md,
                "  - {} {arrow} {}",
                endpoint_name(&e.source),
                endpoint_name(&e.target)
            );
            if let Some(hint) = &e.legend_hint {
                let _ = writeln!(md, "  - 凡例との一致候補: {}", cell(hint));
            }
            let (a, b) = if e.direction == "reverse" {
                (b, a)
            } else {
                (a, b)
            };
            let link = match (e.direction.as_str(), e.dashed) {
                ("both", true) => "<-.->",
                ("both", false) => "<-->",
                ("none", true) => "-.-",
                ("none", false) => "---",
                (_, true) => "-.->",
                _ => "-->",
            };
            let label = if e.label.is_empty() {
                String::new()
            } else {
                format!("|\"{}\"|", escape(&e.label))
            };
            let _ = writeln!(flow, "  {a} {link}{label} {b}");
        }
        if !self.nodes.is_empty() {
            md.push('\n');
            md.push_str(&flow);
            md.push_str("```");
        }
        md
    }
}

#[derive(Default)]
pub struct Geometry {
    pub nodes: Vec<Node>,
    pub lines: Vec<(Vec<Point>, bool)>,
    pub heads: Vec<(Point, Point)>,
    pub rules: Vec<Rule>,
}
pub fn distance(a: Point, b: Point) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}
fn area([l, t, r, b]: Bounds) -> f64 {
    (r - l) * (b - t)
}
fn inside([x, y]: Point, [l, t, r, b]: Bounds) -> bool {
    l <= x && x <= r && t <= y && y <= b
}
fn border([x, y]: Point, [l, t, r, b]: Bounds) -> f64 {
    if inside([x, y], [l, t, r, b]) {
        (x - l).min(r - x).min(y - t).min(b - y)
    } else {
        (l - x).max(x - r).max(0.).hypot((t - y).max(y - b).max(0.))
    }
}
pub(crate) fn segment(p: Point, a: Point, b: Point) -> f64 {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let t =
        (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / (dx * dx + dy * dy).max(1e-6)).clamp(0., 1.);
    distance(p, [a[0] + dx * t, a[1] + dy * t])
}
fn nearest<T>(items: &[T], score: impl Fn(&T) -> f64, max: f64, margin: f64) -> Option<usize> {
    let (mut best, mut next, mut id) = (f64::INFINITY, f64::INFINITY, None);
    for (i, c) in items.iter().enumerate() {
        let d = score(c);
        if d < best {
            next = best;
            best = d;
            id = Some(i);
        } else if d < next {
            next = d;
        }
    }
    id.filter(|_| best <= max && next - best > margin)
}
fn center(w: &Span) -> Point {
    [(w.x + w.right) * 0.5, w.y]
}
pub fn vector(doc: &pdf_oxide::PdfDocument, index: usize, top: f64) -> Geometry {
    use pdf_oxide::elements::PathOperation::*;
    let mut g = Geometry::default();
    let xy = |x: f32, y: f32| [x as f64, top - y as f64];
    for path in doc
        .extract_paths(index)
        .unwrap_or_default()
        .into_iter()
        .take(20000)
    {
        let mut pts = Vec::new();
        let dashed = path
            .dash_pattern
            .as_ref()
            .is_some_and(|(v, _)| !v.is_empty());
        let style = path.stroke_color.as_ref().map(|c| Stroke {
            color: format!(
                "#{:02X}{:02X}{:02X}",
                (c.r * 255.).round() as u8,
                (c.g * 255.).round() as u8,
                (c.b * 255.).round() as u8
            ),
            width: f64::from(path.stroke_width),
            dashed,
        });
        let mut flush = |pts: &mut Vec<Point>, close: bool| {
            if let Some(s) = &style {
                let remaining = 2500usize.saturating_sub(g.rules.len());
                for seg in pts.windows(2).take(remaining) {
                    if distance(seg[0], seg[1]) >= 8. {
                        g.rules.push(Rule::new(seg[0], seg[1], s.clone()));
                    }
                }
                if close
                    && pts.len() >= 3
                    && g.rules.len() < 2500
                    && distance(pts[0], pts[pts.len() - 1]) >= 8.
                {
                    g.rules
                        .push(Rule::new(pts[pts.len() - 1], pts[0], s.clone()));
                }
            }
            if pts.len() >= 2 && distance(pts[0], pts[pts.len() - 1]) < 0.1 {
                pts.pop();
            }
            if pts.len() == 3 {
                for i in 0..3 {
                    let tip = pts[i];
                    let a = pts[(i + 1) % 3];
                    let b = pts[(i + 2) % 3];
                    let base = [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5];
                    let len = distance(tip, base);
                    let w = distance(a, b);
                    if (2.0..=24.0).contains(&len)
                        && w > len * 0.25
                        && w < len * 1.8
                        && (distance(tip, a) - distance(tip, b)).abs() < len * 0.35
                    {
                        g.heads.push((tip, base));
                    }
                }
            }
            if close && (4..=16).contains(&pts.len()) {
                let mut bbox = [
                    f64::INFINITY,
                    f64::INFINITY,
                    f64::NEG_INFINITY,
                    f64::NEG_INFINITY,
                ];
                for p in pts.iter() {
                    bbox[0] = bbox[0].min(p[0]);
                    bbox[1] = bbox[1].min(p[1]);
                    bbox[2] = bbox[2].max(p[0]);
                    bbox[3] = bbox[3].max(p[1]);
                }
                if bbox[2] - bbox[0] >= 12. && bbox[3] - bbox[1] >= 10. {
                    g.nodes.push(Node {
                        bbox: Some(bbox),
                        shape: "rectangle".into(),
                        outline: style.clone(),
                        ..Default::default()
                    });
                }
            } else if !close && path.stroke_color.is_some() && (2..=128).contains(&pts.len()) {
                g.lines.push((std::mem::take(pts), dashed));
            }
            pts.clear();
        };
        for op in path.operations.iter().take(8000) {
            match *op {
                MoveTo(x, y) => {
                    flush(&mut pts, false);
                    pts.push(xy(x, y));
                }
                LineTo(x, y) | CurveTo(_, _, _, _, x, y) => pts.push(xy(x, y)),
                Rectangle(x, y, w, h) => {
                    flush(&mut pts, false);
                    pts.extend([xy(x, y), xy(x + w, y), xy(x + w, y + h), xy(x, y + h)]);
                    flush(&mut pts, true);
                }
                ClosePath => flush(&mut pts, true),
            }
        }
        flush(&mut pts, false);
        if g.nodes.len() > 500 || g.lines.len() > 1400 || g.heads.len() > 2000 {
            break;
        }
    }
    crate::linework::frames(&mut g, 1.);
    g
}
impl Geometry {
    pub fn recover(mut self, source: &str, words: &[Span], scale: f64) -> Option<Diagram> {
        if self.nodes.is_empty()
            || self.nodes.len() > 500
            || self.lines.len() > 1400
            || words.len() > 8000
        {
            return None;
        }
        crate::linework::filter_wires(&mut self, scale);
        self.nodes
            .sort_by(|a, b| area(a.bbox.unwrap()).total_cmp(&area(b.bbox.unwrap())));
        let mut nodes = Vec::<Node>::new();
        for mut n in self.nodes {
            let bb = n.bbox?;
            if let Some(existing) = nodes.iter_mut().find(|e| {
                e.bbox
                    .unwrap()
                    .iter()
                    .zip(bb)
                    .all(|(a, b)| (*a - b).abs() < 2. * scale)
            }) {
                if existing.outline.is_none() {
                    existing.outline = n.outline;
                }
                if !n.service.is_empty() {
                    existing.service = n.service;
                    existing.similarity = n.similarity;
                    existing.shape = n.shape;
                }
            } else {
                n.id = format!("n{}", nodes.len() + 1);
                nodes.push(n);
            }
        }
        let mut group = vec![false; nodes.len()];
        for i in 0..nodes.len() {
            let bb = nodes[i].bbox?;
            let mut containers = nodes.iter().enumerate().filter(|(_, n)| {
                let b = n.bbox.unwrap();
                n.service.is_empty()
                    && area(b) > area(bb) * 1.08
                    && inside([bb[0], bb[1]], b)
                    && inside([bb[2], bb[3]], b)
            });
            if let Some((j, smallest)) = containers.next() {
                // Do not choose an arbitrary parent in the intersection of two
                // unrelated frames. Neither a service tile nor a label is a frame.
                let [l, t, r, b] = smallest.bbox?;
                if containers.all(|(_, n)| {
                    let [x, y, u, v] = n.bbox.unwrap();
                    x <= l + scale && y <= t + scale && u >= r - scale && v >= b - scale
                }) {
                    group[j] = true;
                    nodes[i].parent = Some(nodes[j].id.clone());
                }
            }
        }
        let mut outside = Vec::new();
        let mut ordered: Vec<_> = words.iter().collect();
        ordered.sort_by(|a, b| a.y.total_cmp(&b.y).then(a.x.total_cmp(&b.x)));
        for w in ordered {
            let p = center(w);
            let inside_node = nodes.iter().position(|n| inside(p, n.bbox.unwrap()));
            if let Some(i) = inside_node.filter(|&i| {
                !group[i]
                    || (p[1] - nodes[i].bbox.unwrap()[1] < 22. * scale
                        && p[0] - nodes[i].bbox.unwrap()[0] < 120. * scale)
            }) {
                if nodes[i].service.is_empty() {
                    if !nodes[i].label.is_empty() {
                        nodes[i].label.push(' ');
                    }
                    nodes[i].label.push_str(&w.text);
                }
                continue;
            }
            let icon = nearest(
                &nodes,
                |n| {
                    if n.service.is_empty() {
                        return f64::INFINITY;
                    }
                    let [l, t, r, b] = n.bbox.unwrap();
                    let dy = (t - p[1]).max(p[1] - b).max(0.);
                    if dy > 24. * scale {
                        return f64::INFINITY;
                    }
                    (p[0] - (l + r) / 2.).hypot(dy)
                },
                35. * scale,
                3. * scale,
            );
            if let Some(i) = icon {
                let n = &mut nodes[i];
                if !n.label.is_empty() {
                    n.label.push(' ');
                }
                n.label.push_str(&w.text);
            } else {
                outside.push(w);
            }
        }
        let endpoint = |p: Point, q: Point| {
            let head = self.heads.iter().find(|(tip, base)| {
                let cos = ((tip[0] - base[0]) * (p[0] - q[0]) + (tip[1] - base[1]) * (p[1] - q[1]))
                    / (distance(*tip, *base) * distance(p, q)).max(1e-6);
                cos > 0.86 && segment(p, *tip, *base) < 2.5 * scale
            });
            let target = head.map(|h| h.0).unwrap_or(p);
            let node = nearest(
                &nodes,
                |n| {
                    if n.service.is_empty() && n.label.is_empty() {
                        f64::INFINITY
                    } else {
                        border(target, n.bbox.unwrap())
                    }
                },
                if head.is_some() {
                    9. * scale
                } else {
                    2. * scale
                },
                scale,
            );
            let mut node = node.filter(|&i| !group[i]);
            if source == "raster" && node.is_none() {
                if let Some(&(tip, base)) = head {
                    let length = distance(tip, base).max(0.1);
                    node = nearest(
                        &nodes,
                        |n| {
                            if n.service.is_empty() {
                                return f64::INFINITY;
                            }
                            let bounds = n.bbox.unwrap();
                            let d = border(tip, bounds);
                            let probe = [
                                tip[0] + (d + 1.) * (tip[0] - base[0]) / length,
                                tip[1] + (d + 1.) * (tip[1] - base[1]) / length,
                            ];
                            if inside(probe, bounds) {
                                d
                            } else {
                                f64::INFINITY
                            }
                        },
                        12. * scale,
                        3. * scale,
                    );
                }
            }
            (node, head.is_some())
        };
        let allow_plain = source != "raster" && (!self.heads.is_empty() || nodes.len() <= 6);
        let (mut edges, junctions, uncertain) =
            crate::wires::trace(self.lines, &nodes, scale, endpoint, allow_plain);
        crate::linework::annotate(&mut edges, &self.rules, scale);
        nodes.extend(junctions);
        if edges.len() < 200 {
            for w in outside {
                let p = center(w);
                if let Some(i) = nearest(
                    &edges,
                    |e| {
                        e.points
                            .windows(2)
                            .map(|s| segment(p, s[0], s[1]))
                            .fold(f64::INFINITY, f64::min)
                    },
                    14. * scale,
                    3. * scale,
                ) {
                    if !edges[i].label.is_empty() {
                        edges[i].label.push(' ');
                    }
                    edges[i].label.push_str(&w.text);
                }
            }
        }
        // Framed, labelled sections convey structure even without arrows. Do not
        // turn a flat grid of text cells or an ordinary page border into a diagram.
        let nested = nodes.iter().enumerate().any(|(i, n)| {
            group.get(i) == Some(&true)
                && n.outline.is_some()
                && !n.label.is_empty()
                && nodes
                    .iter()
                    .filter(|child| {
                        child.parent.as_ref() == Some(&n.id)
                            && child.outline.is_some()
                            && !child.label.is_empty()
                    })
                    .count()
                    >= 2
        });
        if edges.is_empty() && !nested && !nodes.iter().any(|n| !n.service.is_empty()) {
            return None;
        }
        let mut keep = vec![false; nodes.len()];
        for (i, n) in nodes.iter().enumerate() {
            keep[i] = !n.service.is_empty()
                || edges.iter().any(|e| e.source == n.id || e.target == n.id)
                || (nested && n.outline.is_some() && n.parent.is_some() && !n.label.is_empty());
        }
        for i in 0..nodes.len() {
            if keep[i] {
                if let Some(p) = &nodes[i].parent {
                    if let Some(j) = nodes.iter().position(|n| n.id == *p) {
                        keep[j] = true;
                    }
                }
            }
        }
        let nodes = nodes
            .into_iter()
            .zip(keep)
            .filter_map(|(n, k)| k.then_some(n))
            .collect();
        Some(Diagram {
            name: if source == "raster" {
                "画像内の図"
            } else {
                "PDF ベクター図"
            }
            .into(),
            source: source.into(),
            nodes,
            edges,
            warnings: if uncertain {
                vec!["接続先を確定できない線があります".into()]
            } else {
                vec![]
            },
        })
    }
}
