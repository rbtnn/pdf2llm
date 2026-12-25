//! Geometric evidence, distinct from semantic links. Never close gaps in the
//! connector mask: the more permissive dash detector is for enclosure tests only.
use crate::graph::{Bounds, Geometry, Node, Point};
use image::RgbImage;
use serde::Serialize;
use std::collections::HashSet;

#[derive(Clone, Debug, Default, Serialize)]
pub struct Stroke {
    pub color: String,
    pub width: f64,
    pub dashed: bool,
}
#[derive(Debug, Clone, Serialize)]
pub struct Rule {
    pub from: Point,
    pub to: Point,
    pub stroke: Stroke,
    pub frame_side: bool,
}
impl Rule {
    pub fn new(from: Point, to: Point, stroke: Stroke) -> Self {
        Self {
            from,
            to,
            stroke,
            frame_side: false,
        }
    }
    pub fn project(&mut self, sx: f64, sy: f64) {
        self.stroke.width *= if self.vertical() { sx } else { sy };
        for p in [&mut self.from, &mut self.to] {
            p[0] *= sx;
            p[1] *= sy;
        }
    }
    fn vertical(&self) -> bool {
        (self.to[1] - self.from[1]).abs() > (self.to[0] - self.from[0]).abs()
    }
    fn axis(&self) -> f64 {
        let k = usize::from(!self.vertical());
        (self.to[k] + self.from[k]) * 0.5
    }
    fn span(&self) -> (f64, f64) {
        let k = usize::from(self.vertical());
        (self.from[k].min(self.to[k]), self.from[k].max(self.to[k]))
    }
    fn length(&self) -> f64 {
        let (l, r) = self.span();
        r - l
    }
    fn covers(&self, lo: f64, hi: f64, tol: f64) -> bool {
        let (start, end) = self.span();
        (start - lo).abs() <= tol && (end - hi).abs() <= tol
    }
}

fn hex(rgb: [u8; 3]) -> String {
    format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2])
}

// Perpendicular contrast rejects text backgrounds and interiors of large solid fills.
// Infer a dash pattern only from a repeated sequence of gaps, never one occlusion.
fn scan(im: &RgbImage, vertical: bool) -> Vec<Rule> {
    let (w, h) = (im.width() as usize, im.height() as usize);
    let (rows, cols, step) = if vertical { (w, h, w) } else { (h, w, 1) };
    let bytes = im.as_raw();
    let sample = |p: usize| [bytes[3 * p], bytes[3 * p + 1], bytes[3 * p + 2]];
    let tone = |p: usize| {
        let [r, g, b] = sample(p);
        i32::from(r.min(g).min(b))
    };
    let min_len = (w.max(h) / 55).clamp(24, 78);
    let gap = (w.max(h) / 145).clamp(8, 28);
    let mut candidates = Vec::<Rule>::new();
    for row in 0..rows {
        let begin = if vertical { row } else { row * w };
        let stride = if vertical { 1 } else { w };
        let is_ink = |col: usize| {
            let p = begin + col * step;
            let v = tone(p);
            if v > 224 {
                return false;
            }
            let delta = if v < 140 { 34 } else { 21 };
            (row < 5 || tone(p - 5 * stride) > v + delta)
                && (row + 5 >= rows || tone(p + 5 * stride) > v + delta)
        };
        let mut col = 0;
        while col < cols {
            if !is_ink(col) {
                col += 1;
                continue;
            }
            let start = col;
            let mut end = col;
            let mut hits = 0;
            let mut gaps = 0;
            let mut repeated = 0;
            let mut prev_period = 0usize;
            let mut prev_gap = 0usize;
            let mut prev_start = start;
            let mut longest = 0;
            let mut run = 0;
            let mut rgb = [0u64; 3];
            while col < cols && col - end <= gap + 1 {
                if is_ink(col) {
                    if col - end > 2 {
                        gaps += 1;
                        let period = col - prev_start;
                        let space = col - end - 1;
                        if period >= 6
                            && period.abs_diff(prev_period) <= 2
                            && space.abs_diff(prev_gap) <= 2
                        {
                            repeated += 1;
                        }
                        prev_period = period;
                        prev_gap = space;
                        prev_start = col;
                        run = 0;
                    }
                    end = col;
                    hits += 1;
                    run += 1;
                    longest = longest.max(run);
                    let pixel = sample(begin + col * step);
                    for c in 0..3 {
                        rgb[c] += u64::from(pixel[c]);
                    }
                }
                col += 1;
            }
            let len = end - start + 1;
            if len < min_len
                || hits * 100 < len * 32
                || (longest < min_len / 2 && (gaps < 3 || longest < 4))
            {
                continue;
            }
            // Coloured letters and adjacent boxes also produce interrupted
            // scan lines. Require a regular pitch as well as repeated blanks.
            let dashed = hits * 100 < len * 83 && gaps >= 3 && repeated * 2 >= gaps - 1;
            if !dashed && hits * 100 < len * 82 {
                continue;
            }
            let coord = |x| {
                if vertical {
                    [row as f64, x as f64]
                } else {
                    [x as f64, row as f64]
                }
            };
            let mut rule = Rule::new(
                coord(start),
                coord(end),
                Stroke {
                    width: 1.,
                    dashed,
                    color: hex(rgb.map(|v| (v / hits as u64) as u8)),
                },
            );
            if let Some(p) = candidates.iter_mut().rev().take(48).find(|p| {
                let (l, r) = p.span();
                (p.axis() + (p.stroke.width + 1.) / 2. - row as f64).abs() < 0.6
                    && (l - start as f64).abs() < 8.
                    && (r - end as f64).abs() < 8.
            }) {
                rule.stroke.width = p.stroke.width + 1.;
                let i = usize::from(!vertical);
                rule.from[i] -= p.stroke.width / 2.;
                rule.to[i] = rule.from[i];
                rule.stroke.dashed |= p.stroke.dashed;
                *p = rule;
            } else if candidates.len() < 12_000 {
                candidates.push(rule);
            }
        }
    }
    candidates.retain(|r| r.stroke.width <= 9.);
    candidates.sort_by(|a, b| b.length().total_cmp(&a.length()));
    candidates.truncate(480);
    candidates
}

pub fn raster(im: &RgbImage) -> Vec<Rule> {
    let mut v = scan(im, false);
    v.extend(scan(im, true));
    v
}
fn comparable(a: &str, b: &str) -> bool {
    if a == b {
        return true;
    }
    let value = |s: &str| {
        s.strip_prefix('#')
            .and_then(|v| u32::from_str_radix(v, 16).ok())
    };
    let (Some(x), Some(y)) = (value(a), value(b)) else {
        return false;
    };
    [0, 8, 16]
        .iter()
        .all(|k| ((x >> k) & 255u32).abs_diff((y >> k) & 255u32) < 76)
}

// Match by direction, perpendicular distance and shared length. A crossing
// with a boundary is not itself a frame side.
fn aligned(p: Point, q: Point, rule: &Rule, tol: f64) -> bool {
    let a = usize::from(rule.vertical());
    let b = 1 - a;
    if (p[b] - rule.axis()).abs() > tol || (q[b] - rule.axis()).abs() > tol {
        return false;
    }
    let (lo, hi) = rule.span();
    let span = (p[a] - q[a]).abs();
    span >= 8. && hi.min(p[a].max(q[a])) - lo.max(p[a].min(q[a])) >= span * 0.85
}

pub fn filter_wires(g: &mut Geometry, scale: f64) {
    let sides: Vec<_> = g.rules.iter().filter(|r| r.frame_side).collect();
    let tol = scale.clamp(1., 2.5);
    if !sides.is_empty() {
        g.lines.retain(|(pts, _)| {
            !pts.windows(2)
                .all(|pair| sides.iter().any(|s| aligned(pair[0], pair[1], s, tol)))
        });
    }
    // Rejoin only repetitive dashes, never a single break behind a label.
    // Bound the number of paths and leave final endpoint validation to trace().
    for rule in g
        .rules
        .iter()
        .filter(|r| !r.frame_side && r.stroke.dashed && r.length() >= 45. * tol)
    {
        if g.lines.len() >= 1400 {
            break;
        }
        if !g.lines.iter().any(|(pts, _)| {
            pts.len() == 2
                && aligned(
                    rule.from,
                    rule.to,
                    &Rule::new(pts[0], pts[1], Stroke::default()),
                    tol,
                )
        }) {
            g.lines.push((vec![rule.from, rule.to], true));
        }
    }
}

pub fn annotate(edges: &mut [crate::graph::Edge], rules: &[Rule], scale: f64) {
    for e in edges {
        let Some(pair) = e.points.windows(2).max_by(|a, b| {
            crate::graph::distance(a[0], a[1]).total_cmp(&crate::graph::distance(b[0], b[1]))
        }) else {
            continue;
        };
        if let Some(r) = rules
            .iter()
            .filter(|r| !r.frame_side && aligned(pair[0], pair[1], r, scale.clamp(1., 2.5)))
            .min_by(|a, b| a.length().total_cmp(&b.length()))
        {
            e.color = r.stroke.color.clone();
            e.dashed |= r.stroke.dashed;
        }
    }
}

fn cuts_tile(bb: Bounds, n: &Node) -> bool {
    let Some([u, v, x, y]) = n.bbox else {
        return false;
    };
    let [l, t, r, b] = bb;
    u < r && v < b && x > l && y > t && (u < l - 2. || x > r + 2. || v < t - 2. || y > b + 2.)
}

/// Match four independently observed sides. Reject cells within a larger grid,
/// and loops made from connectors crossing the centre of an icon.
pub fn frames(g: &mut Geometry, scale: f64) {
    if g.rules.len() > 2500 {
        return;
    }
    let tol = (scale * 4.).clamp(3., 10.);
    let mut axes = [vec![], vec![]];
    for (i, r) in g.rules.iter().enumerate() {
        if r.length() < 15. || (r.from[0] - r.to[0]).abs().min((r.from[1] - r.to[1]).abs()) > 1. {
            continue;
        }
        axes[usize::from(r.vertical())].push(i);
    }
    let [mut hs, mut vs] = axes;
    if hs.len() < 2 || vs.len() < 2 {
        return;
    }
    for axis in [&mut hs, &mut vs] {
        axis.sort_by(|&i, &j| g.rules[i].axis().total_cmp(&g.rules[j].axis()));
    }
    let mut used = HashSet::new();
    let mut checks = 0;
    for (k, &i) in hs.iter().enumerate() {
        let a = &g.rules[i];
        let (l, r) = a.span();
        let t = a.axis();
        if r - l < tol * 3. {
            continue;
        }
        for &j in &hs[k + 1..] {
            let b = &g.rules[j];
            // The last dash can end just short of the geometrical corner.
            let tol = if a.stroke.dashed && b.stroke.dashed {
                (tol * 2.5).min(18.)
            } else {
                tol
            };
            let bottom = b.axis();
            if bottom - t < tol * 2.
                || !b.covers(l, r, tol)
                || !comparable(&a.stroke.color, &b.stroke.color)
            {
                continue;
            }
            checks += 1;
            if checks > 5000 {
                break;
            }
            let side = |x: f64| {
                let first = vs.partition_point(|&id| g.rules[id].axis() < x - tol);
                vs[first..]
                    .iter()
                    .copied()
                    .take_while(|&id| g.rules[id].axis() <= x + tol)
                    .filter(|&id| {
                        g.rules[id].covers(t, bottom, tol)
                            && comparable(&a.stroke.color, &g.rules[id].stroke.color)
                    })
                    .min_by(|&u, &v| {
                        (g.rules[u].axis() - x)
                            .abs()
                            .total_cmp(&(g.rules[v].axis() - x).abs())
                    })
            };
            let (Some(u), Some(v)) = (side(l), side(r)) else {
                continue;
            };
            let bbox = [g.rules[u].axis(), t, g.rules[v].axis(), bottom];
            if g.nodes
                .iter()
                .any(|n| !n.service.is_empty() && cuts_tile(bbox, n))
            {
                continue;
            }
            let mut style = a.stroke.clone();
            style.dashed = [i, j, u, v]
                .iter()
                .filter(|&&id| g.rules[id].stroke.dashed)
                .count()
                >= 2;
            used.extend([i, j, u, v]);
            if let Some(n) = g.nodes.iter_mut().find(|n| {
                n.bbox
                    .is_some_and(|bb| bb.iter().zip(bbox).all(|(x, y)| (x - y).abs() < tol))
            }) {
                if n.service.is_empty() {
                    n.outline = Some(style);
                }
            } else if g.nodes.len() < 430 {
                g.nodes.push(Node {
                    shape: "frame".into(),
                    bbox: Some(bbox),
                    outline: Some(style),
                    ..Default::default()
                });
            }
        }
        if checks > 5000 {
            break;
        }
    }
    for id in used {
        g.rules[id].frame_side = true;
    }
}
