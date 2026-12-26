//! Pure Rust implementation of the browser's numeric tile matcher.
use crate::graph::{Geometry, Node};
use base64::{engine::general_purpose::STANDARD, Engine};
use image::RgbImage;
use std::{collections::HashMap, sync::OnceLock};

struct Descriptor {
    name: String,
    color: [i32; 3],
    vector: [i8; 144],
    norm: f32,
}
type Tile = [usize; 4];
fn catalog() -> &'static [Descriptor] {
    static DATA: OnceLock<Vec<Descriptor>> = OnceLock::new();
    // Only the generated numeric rows are decoded. There is no script engine.
    DATA.get_or_init(|| {
        let rows: Vec<(String, [i32; 3], String)> =
            serde_json::from_str(include_str!("../models/service-icons.json"))
                .expect("service descriptors");
        rows.into_iter()
            .map(|(name, color, code)| {
                let bytes = STANDARD.decode(code).expect("catalog base64");
                let vector: [i8; 144] = std::array::from_fn(|i| bytes[i] as i8);
                let norm = vector
                    .iter()
                    .map(|&x| f32::from(x).powi(2))
                    .sum::<f32>()
                    .sqrt();
                Descriptor {
                    name,
                    color,
                    vector,
                    norm,
                }
            })
            .collect()
    })
}
pub fn service_name(key: &str) -> Option<String> {
    catalog()
        .iter()
        .find(|d| {
            let name = d
                .name
                .trim_start_matches("Amazon ")
                .trim_start_matches("AWS ");
            name.replace(' ', "_").eq_ignore_ascii_case(key)
        })
        .map(|d| d.name.clone())
}
fn descriptors(im: &RgbImage, [l, t, r, b]: Tile, best: &mut HashMap<&'static str, f32>) {
    let (w, h) = (r - l, b - t);
    if w < 15 || h < 15 {
        return;
    }
    let mut cells = [0f32; 144];
    let mut counts = [0usize; 144];
    let mut rgb = [0u64; 3];
    let mut bg = 0;
    for y in t..b {
        for x in l..r {
            let pixel = im.get_pixel(x as u32, y as u32).0;
            let lo = *pixel.iter().min().unwrap();
            let chroma = *pixel.iter().max().unwrap() - lo;
            if chroma > 50 {
                bg += 1;
                for c in 0..3 {
                    rgb[c] += u64::from(pixel[c]);
                }
            }
            let i = ((y - t) * 2 + 1) * 6 / h * 12 + ((x - l) * 2 + 1) * 6 / w;
            cells[i] += (1. - f32::from(chroma) / 155.).max(0.) * (f32::from(lo) / 180.).min(1.);
            counts[i] += 1;
        }
    }
    if bg * 2 < w * h {
        return;
    }
    for (v, c) in cells.iter_mut().zip(counts) {
        *v /= c.max(1) as f32;
    }
    let mean = cells.iter().sum::<f32>() / 144.;
    let norm = cells.iter().map(|x| (x - mean).powi(2)).sum::<f32>().sqrt();
    if norm * norm < 0.14 {
        return;
    }
    let vec = cells.map(|x| ((x - mean) * 127. / norm).round() as i32);
    let norm = (vec.iter().map(|&v| v * v).sum::<i32>() as f32).sqrt();
    let rgb = rgb.map(|v| (v as f64 / bg as f64).round() as i32);
    for d in catalog() {
        let colour = (0..3).map(|i| (rgb[i] - d.color[i]).pow(2)).sum::<i32>();
        let dot = vec
            .iter()
            .zip(&d.vector)
            .map(|(&x, &y)| x * i32::from(y))
            .sum::<i32>();
        let score = dot as f32 / (norm * d.norm) - if colour > 10000 { 0.04 } else { 0. };
        if score > 0. {
            let entry = best.entry(d.name.as_str()).or_default();
            *entry = entry.max(score);
        }
    }
}
fn match_icon(im: &RgbImage, bbox: Tile, labels: &[crate::layout::Span]) -> Option<Node> {
    let mut scores = HashMap::new();
    descriptors(im, bbox, &mut scores);
    let rank = |scores: &HashMap<&'static str, f32>| {
        let mut best = ("", 0f32, 0f32);
        for (&name, &s) in scores {
            if s > best.1 {
                best = (name, s, best.1);
            } else if s > best.2 {
                best.2 = s;
            }
        }
        best
    };
    let (_, s, v) = rank(&scores);
    if s < 0.88 && (s > 0.63 || (s > 0.55 && s - v > 0.15)) && bbox[2] - bbox[0] < 100 {
        for mask in 1..16 {
            let [l, t, r, b] = bbox;
            descriptors(
                im,
                [
                    l + (mask & 1),
                    t + ((mask >> 1) & 1),
                    r - ((mask >> 2) & 1),
                    b - ((mask >> 3) & 1),
                ],
                &mut scores,
            );
        }
    }
    let (name, s, v) = rank(&scores);
    // Small group decorations can resemble service tiles after downsampling.
    let minimum = if bbox[2] - bbox[0] < 36 { 0.88 } else { 0.82 };
    let strong = s >= minimum && s - v >= 0.055;
    let confirmed = !strong
        && s >= 0.53
        && s - v >= 0.025
        && !name.is_empty()
        && caption_matches(name, bbox, labels);
    if !strong && !confirmed {
        return None;
    }
    Some(Node {
        service: name.into(),
        bbox: Some(bbox.map(|x| x as f64)),
        shape: if confirmed {
            "icon + OCR"
        } else {
            "service icon"
        }
        .into(),
        similarity: Some((s * 1000.).round() / 1000.),
        ..Default::default()
    })
}
// Require independent evidence from a nearby caption, never diagram-wide text.
// Matching the full canonical name (or a specific abbreviation) avoids shared
// words such as "gateway", "service", and "elastic" causing false matches.
fn caption_matches(name: &str, [l, t, r, b]: Tile, labels: &[crate::layout::Span]) -> bool {
    let norm = |s: &str| {
        s.chars()
            .filter(char::is_ascii_alphanumeric)
            .map(|c| c.to_ascii_lowercase())
            .collect::<String>()
    };
    let bare = name
        .trim_start_matches("Amazon ")
        .trim_start_matches("AWS ");
    let key = norm(bare);
    let alias = match key.as_str() {
        "simplestorageservice" => "s3",
        "elasticcontainerservice" => "ecs",
        "elasticcontainerregistry" => "ecr",
        "elasticcomputecloud" => "ec2",
        "elastickubernetesservice" => "eks",
        "elasticloadbalancing" => "elb",
        "elasticfilesystem" => "efs",
        "relationaldatabaseservice" => "rds",
        "simplequeueservice" => "sqs",
        "simplenotificationservice" => "sns",
        "virtualprivatecloud" => "vpc",
        "elasticblockstore" => "ebs",
        "applicationloadbalancer" => "alb",
        "networkloadbalancer" => "nlb",
        "identityandaccessmanagement" => "iam",
        "keymanagementservice" => "kms",
        _ => "",
    };
    let (cx, w) = ((l + r) as f64 / 2., (r - l) as f64);
    let mut nearby = labels
        .iter()
        .filter(|s| {
            let d = (s.y - b as f64).max(t as f64 - s.y);
            d >= -1.
                && d <= w * 0.95
                && ((s.x + s.right) * 0.5 - cx).abs() < w * 0.78
                && s.confidence.unwrap_or(1.) >= 0.70
        })
        .collect::<Vec<_>>();
    nearby.sort_by(|a, b| a.y.total_cmp(&b.y).then(a.x.total_cmp(&b.x)));
    let text = nearby
        .iter()
        .map(|s| s.text.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    let clean = norm(&text);
    let matches = |s: &str| {
        !s.is_empty()
            && (if s.len() > 3 {
                clean.contains(s)
            } else {
                text.split(|c: char| !c.is_ascii_alphanumeric())
                    .any(|token| token.eq_ignore_ascii_case(s))
                    || clean == format!("amazon{s}")
                    || clean == format!("aws{s}")
            })
    };
    matches(&key) || matches(alias)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn caption_needs_the_right_location_confidence_and_service() {
        let mut word = crate::layout::Span {
            x: 10.,
            right: 90.,
            y: 96.,
            size: 12.,
            text: "Amazon S3".into(),
            confidence: Some(0.95),
            mono: false,
            bold: false,
            id: None,
        };
        let matches = |name: &str, w: &crate::layout::Span| {
            caption_matches(name, [10, 0, 90, 80], std::slice::from_ref(w))
        };
        assert!(matches("Amazon Simple Storage Service", &word));
        assert!(!matches("Amazon EC2", &word));
        word.text = "Amazon S33".into();
        assert!(!matches("Amazon Simple Storage Service", &word));
        word.text = "Amazon EC2".into();
        word.y = 500.;
        assert!(!matches("Amazon EC2", &word));
        word.y = 96.;
        word.confidence = Some(0.4);
        assert!(!matches("Amazon EC2", &word));
    }
}

pub fn icons(im: &RgbImage) -> Vec<Node> {
    icons_with_captions(im, &[])
}
pub fn icons_with_captions(im: &RgbImage, labels: &[crate::layout::Span]) -> Vec<Node> {
    let (w, h) = (im.width() as usize, im.height() as usize);
    if w < 15 || h < 15 || w * h > 32_000_000 {
        return vec![];
    }
    let mut result = Vec::new();
    let mut attempts = 0;
    let mut ids: Vec<u8> = im
        .pixels()
        .map(|pixel| {
            let [r, g, b] = pixel.0.map(i32::from);
            if r.max(g).max(b) - r.min(g).min(b) < 60 {
                0
            } else if r > g && r > b {
                if g > b + 40 {
                    1
                } else {
                    2
                }
            } else if g > b {
                3
            } else if b > r && g > r + 70 {
                4
            } else {
                5
            }
        })
        .collect();
    let original = ids.clone();
    for (i, id) in ids.iter_mut().enumerate() {
        if *id == 0 {
            continue;
        }
        let (x, y) = (i % w, i / w);
        let across = (x.saturating_sub(5)..=(x + 5).min(w - 1))
            .filter(|xx| original[y * w + xx] == *id)
            .count();
        let down = (y.saturating_sub(5)..=(y + 5).min(h - 1))
            .filter(|yy| original[yy * w + x] == *id)
            .count();
        if across < 5 || down < 5 {
            *id = 0;
        }
    }
    let mut queue = Vec::<u32>::new();
    for i in 0..w * h {
        let id = ids[i];
        if id == 0 {
            continue;
        }
        let (mut l, mut t, mut r, mut b) = (w, h, 0, 0);
        queue.clear();
        queue.push(i as u32);
        ids[i] = 0;
        let mut k = 0;
        while k < queue.len() {
            let p = queue[k] as usize;
            k += 1;
            let (x, y) = (p % w, p / w);
            l = l.min(x);
            r = r.max(x);
            t = t.min(y);
            b = b.max(y);
            for j in [
                if x > 0 { p - 1 } else { p },
                if x + 1 < w { p + 1 } else { p },
                p.wrapping_sub(w),
                p + w,
            ] {
                if j < ids.len() && ids[j] == id {
                    ids[j] = 0;
                    queue.push(j as u32);
                }
            }
        }
        if k < 100 {
            continue;
        }
        let mut xs = vec![0; r - l + 1];
        let mut ys = vec![0; b - t + 1];
        for &p in &queue {
            let p = p as usize;
            xs[p % w - l] += 1;
            ys[p / w - t] += 1;
        }
        let min = (xs.len().min(ys.len()) as f32 * 0.35).ceil() as usize;
        let Some(dx) = xs.iter().position(|v| *v >= min) else {
            continue;
        };
        let Some(dy) = ys.iter().position(|v| *v >= min) else {
            continue;
        };
        r = l + xs.iter().rposition(|v| *v >= min).unwrap() + 1;
        b = t + ys.iter().rposition(|v| *v >= min).unwrap() + 1;
        l += dx;
        t += dy;
        let (dx, dy) = (r - l, b - t);
        if dx < 15
            || dy < 15
            || dx.abs_diff(dy) as f64 > (0.09 * dx as f64).max(2.)
            || k * 100 < 46 * dx * dy
        {
            continue;
        }
        let tile = [l, t, r, b];
        if let Some(n) =
            match_icon(im, tile, labels).or_else(|| crate::variants::classify(im, tile))
        {
            result.push(n);
        }
        attempts += 1;
        if attempts >= 400 {
            break;
        }
    }
    // A compact standalone icon may consist of several disconnected strokes.
    if result.is_empty() && w.max(h) <= 320 && w.min(h) >= 24 && w.max(h) <= 2 * w.min(h) {
        if let Some(icon) = crate::variants::classify(im, [0, 0, w, h]) {
            result.push(icon);
        }
    }
    result
}

#[derive(Clone, Copy)]
struct Run {
    lo: usize,
    hi: usize,
    axis: usize,
    end: usize,
}
impl Run {
    fn mid(self) -> usize {
        (self.axis + self.end) / 2
    }
}
fn runs(mask: &[bool], w: usize, h: usize, vertical: bool) -> Vec<Run> {
    let (cols, rows) = if vertical { (h, w) } else { (w, h) };
    let mut lines = Vec::<Run>::new();
    for y in 0..rows {
        let mut start = None;
        for x in 0..=cols {
            if x < cols && mask[if vertical { x * w + y } else { y * w + x }] {
                start.get_or_insert(x);
                continue;
            }
            let Some(lo) = start.take() else {
                continue;
            };
            if x - lo < 15 {
                continue;
            }
            if let Some(line) = lines
                .iter_mut()
                .rev()
                .take(32)
                .find(|s| s.end + 1 == y && s.lo.abs_diff(lo) < 6 && s.hi.abs_diff(x - 1) < 6)
            {
                line.lo = line.lo.min(lo);
                line.hi = line.hi.max(x - 1);
                line.end = y;
            } else {
                lines.push(Run {
                    lo,
                    hi: x - 1,
                    axis: y,
                    end: y,
                });
            }
            // Dense text used to discard *every* line as soon as the limit
            // was reached. Retain the longest thin candidates from all rows.
            if lines.len() > 3200 {
                lines.retain(|s| s.end - s.axis < 9);
                if lines.len() > 1600 {
                    lines.select_nth_unstable_by_key(1600, |s| std::cmp::Reverse(s.hi - s.lo));
                    lines.truncate(1600);
                }
            }
        }
    }
    lines.sort_by_key(|l| std::cmp::Reverse(l.hi - l.lo));
    let mut keep = Vec::<Run>::new();
    for l in lines {
        if l.end - l.axis < 9
            && !keep
                .iter()
                .any(|p| p.mid().abs_diff(l.mid()) <= 3 && l.lo + 3 >= p.lo && l.hi <= p.hi + 3)
        {
            keep.push(l);
            if keep.len() >= 650 {
                break;
            }
        }
    }
    keep
}

// Reconstruct dashed coloured group boundaries in a separate mask. Never
// bridge gaps in the connector mask or use colour to infer a service name.
fn frames(im: &RgbImage, icons: &[Node]) -> Vec<Node> {
    if icons.is_empty() {
        return vec![];
    }
    let (w, h) = (im.width() as usize, im.height() as usize);
    let mask: Vec<bool> = im
        .pixels()
        .map(|p| {
            let [r, g, b] = p.0;
            r.max(g).max(b) - r.min(g).min(b) > 88
        })
        .collect();
    let bridged = |vertical: bool| {
        let mut work = mask.clone();
        let (rows, cols, stride) = if vertical { (w, h, w) } else { (h, w, 1) };
        for y in 0..rows {
            let mut last = None;
            for x in 0..cols {
                let pos = if vertical { x * w + y } else { y * w + x };
                if mask[pos] {
                    if let Some(prev) = last {
                        if pos - prev <= 14 * stride {
                            for j in (prev + stride..pos).step_by(stride) {
                                work[j] = true;
                            }
                        }
                    }
                    last = Some(pos);
                }
            }
        }
        runs(&work, w, h, vertical)
            .into_iter()
            .filter(|r| r.hi - r.lo >= 50)
            .collect::<Vec<_>>()
    };
    let horizontal = bridged(false);
    let vertical = bridged(true);
    if horizontal.len() > 180 || vertical.len() > 180 {
        return vec![];
    }
    let mut result = Vec::<Node>::new();
    for a in &horizontal {
        for b in &horizontal {
            if a.mid() + 50 >= b.mid() || a.lo.abs_diff(b.lo) > 7 || a.hi.abs_diff(b.hi) > 7 {
                continue;
            }
            let side = |x| {
                vertical.iter().find(|s| {
                    s.mid().abs_diff(x) <= 7
                        && s.lo.abs_diff(a.mid()) <= 7
                        && s.hi.abs_diff(b.mid()) <= 7
                })
            };
            let (Some(left), Some(right)) = (side(a.lo), side(a.hi)) else {
                continue;
            };
            let bbox = [left.mid(), a.mid(), right.mid(), b.mid()].map(|v| v as f64);
            let [l, t, r, d] = bbox;
            let mut any = false;
            let mut cuts = false;
            for icon in icons {
                let [x, y, u, v] = icon.bbox.unwrap();
                if u <= l || v <= t || x >= r || y >= d {
                    continue;
                }
                if x < l + 2. || y < t + 2. || u > r - 2. || v > d - 2. {
                    cuts = true;
                    break;
                }
                any = true;
            }
            if any
                && !cuts
                && !result.iter().any(|n| {
                    n.bbox
                        .unwrap()
                        .iter()
                        .zip(bbox)
                        .all(|(x, y)| (x - y).abs() < 4.)
                })
            {
                result.push(Node {
                    bbox: Some(bbox),
                    shape: "group boundary".into(),
                    ..Default::default()
                });
            }
        }
    }
    result
}

/// Detect axial strokes, closed frames and arrowheads before recovering endpoint links.
pub fn geometry(im: &RgbImage, nodes: Vec<Node>) -> Geometry {
    let (w, h) = (im.width() as usize, im.height() as usize);
    let mut g = Geometry {
        nodes,
        ..Default::default()
    };
    if w * h > 12_000_000 {
        return g;
    }
    let mut mask: Vec<bool> = im
        .pixels()
        .map(|p| {
            let [r, g, b] = p.0.map(i32::from);
            r + g + b < 465 || r.max(g).max(b) - r.min(g).min(b) > 88
        })
        .collect();
    for n in &g.nodes {
        let [l, t, r, b] = n.bbox.unwrap().map(|v| v as usize);
        for y in t..b {
            mask[y * w + l..y * w + r].fill(false);
        }
    }
    g.rules = crate::linework::raster(im);
    let boundaries = frames(im, &g.nodes);
    g.nodes.extend(boundaries);
    let a = runs(&mask, w, h, false);
    let b = runs(&mask, w, h, true);
    let mut sides = std::collections::HashSet::new();
    if a.len() < 250 && b.len() < 250 {
        for (i, top) in a.iter().enumerate() {
            for (j, bot) in a.iter().enumerate() {
                if top.mid() + 16 >= bot.mid()
                    || top.lo.abs_diff(bot.lo) > 4
                    || top.hi.abs_diff(bot.hi) > 4
                {
                    continue;
                }
                let side = |x| {
                    b.iter().position(|s| {
                        s.mid().abs_diff(x) <= 4
                            && s.lo.abs_diff(top.mid()) <= 4
                            && s.hi.abs_diff(bot.mid()) <= 4
                    })
                };
                if let (Some(l), Some(r)) = (side(top.lo), side(top.hi)) {
                    sides.extend([(false, i), (false, j), (true, l), (true, r)]);
                    g.nodes.push(Node {
                        bbox: Some(
                            [b[l].mid(), top.mid(), b[r].mid(), bot.mid()].map(|x| x as f64),
                        ),
                        shape: "rectangle".into(),
                        ..Default::default()
                    });
                }
            }
        }
    }
    for (v, lines) in [(false, a), (true, b)] {
        for (i, line) in lines.iter().enumerate() {
            if sides.contains(&(v, i)) {
                continue;
            }
            let y = line.mid() as isize;
            let coord = |x: isize| {
                if v {
                    [y as f64, x as f64]
                } else {
                    [x as f64, y as f64]
                }
            };
            g.lines.push((
                vec![coord(line.lo as isize), coord(line.hi as isize)],
                false,
            ));
            let ink = |x: isize, y: isize| {
                let (x, y) = if v { (y, x) } else { (x, y) };
                x >= 0
                    && y >= 0
                    && (x as usize) < w
                    && (y as usize) < h
                    && mask[(y as usize) * w + x as usize]
            };
            for (x, sign) in [(line.lo as isize, 1), (line.hi as isize, -1)] {
                let widths: Vec<_> = (0..28isize.min((line.hi - line.lo) as isize * 2 / 3))
                    .map(|i| {
                        let at = x + i * sign;
                        let side =
                            |d: isize| (1isize..=16).take_while(|j| ink(at, y + j * d)).count();
                        if ink(at, y) {
                            (side(-1), side(1))
                        } else {
                            (0, 0)
                        }
                    })
                    .collect();
                let thick = line.end - line.axis + 1;
                for k in 3..widths.len().saturating_sub(2) {
                    let (l, r) = widths[k];
                    let (m, n) = widths[k - 2];
                    if l + r >= thick + 2
                        && l.min(r) >= 2
                        && l.abs_diff(r) <= 2
                        && l + r <= 2 * k + 3
                        && m.min(n) >= 1
                        && (thick..=l + r + 1).contains(&(m + n))
                        && widths[k + 2].0 + widths[k + 2].1 <= thick + 1
                        && widths[0].0 + widths[0].1 + 2 <= l + r
                    {
                        g.heads.push((coord(x), coord(x + k as isize * sign)));
                        break;
                    }
                }
            }
        }
    }
    crate::linework::frames(&mut g, (w.max(h) as f64 / 1600.).clamp(1., 2.5));
    g
}
