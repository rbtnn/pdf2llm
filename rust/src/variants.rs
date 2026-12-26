//! Offline nearest-prototype classifier for alternate artwork. Templates are
//! grouped by semantic label before the runner-up margin is applied.
use crate::graph::Node;
use base64::{engine::general_purpose::STANDARD, Engine};
use image::RgbImage;
use std::sync::OnceLock;
type Tile = [usize; 4];
struct Prototype {
    library: String,
    name: String,
    dark: bool,
    profile: [i8; 256],
    norm: f32,
}
fn bank() -> &'static [Prototype] {
    static DATA: OnceLock<Vec<Prototype>> = OnceLock::new();
    DATA.get_or_init(|| {
        let rows: Vec<(String, String, String, String, String)> =
            serde_json::from_str(include_str!("../models/variants.json")).expect("variant catalog");
        rows.into_iter()
            .map(|(library, _, name, mode, v)| {
                let raw = STANDARD.decode(v).expect("variant feature");
                assert_eq!(raw.len(), 256);
                let profile = std::array::from_fn(|i| raw[i] as i8);
                let norm = profile
                    .iter()
                    .map(|&x| (x as f32).powi(2))
                    .sum::<f32>()
                    .sqrt();
                Prototype {
                    library,
                    name,
                    dark: mode == "dark",
                    profile,
                    norm,
                }
            })
            .collect()
    })
}
fn feature(im: &RgbImage, [l, t, r, b]: Tile, dark: bool) -> Option<[f32; 256]> {
    let (w, h) = (r - l, b - t);
    if w.min(h) < 16 || w.max(h) > 640 {
        return None;
    }
    let rgb = |x: usize, y: usize| im.get_pixel(x as u32, y as u32).0;
    let mut saturated = 0;
    for y in t..b {
        for x in l..r {
            let [a, b, c] = rgb(x, y);
            if a.max(b).max(c) - a.min(b).min(c) > 45 {
                saturated += 1;
            }
        }
    }
    if !dark && saturated * 10 < w * h {
        return None;
    }
    let white = saturated * 100 > w * h * 55;
    let ink = |x, y| {
        let [a, b, c] = rgb(x, y);
        let low = a.min(b).min(c) as f32;
        (if dark {
            (240. - f32::from(a.max(b).max(c))) / 165.
        } else if white {
            (low - 88.) / 158.
        } else {
            (240. - low) / 165.
        })
        .clamp(0., 1.)
    };
    let (mut left, mut top, mut right, mut bottom) = (r, b, l, t);
    for y in t..b {
        for x in l..r {
            if ink(x, y) > 0.45 {
                left = left.min(x);
                top = top.min(y);
                right = right.max(x + 1);
                bottom = bottom.max(y + 1);
            }
        }
    }
    if right < left + 12 || bottom < top + 12 {
        return None;
    }
    let mut cells = [0f32; 256];
    let mut count = [0u32; 256];
    for y in top..bottom {
        for x in left..right {
            let i = (2 * (y - top) + 1) * 8 / (bottom - top) * 16
                + (2 * (x - left) + 1) * 8 / (right - left);
            cells[i] += ink(x, y);
            count[i] += 1;
        }
    }
    for (v, n) in cells.iter_mut().zip(count) {
        *v /= n.max(1) as f32;
    }
    let mean = cells.iter().sum::<f32>() / 256.;
    let norm = cells.iter().map(|x| (x - mean).powi(2)).sum::<f32>().sqrt();
    if norm < 1.2 {
        return None;
    }
    Some(cells.map(|v| (v - mean) / norm))
}

pub fn classify(im: &RgbImage, bbox: Tile) -> Option<Node> {
    let mut by_name: std::collections::HashMap<&str, (f32, &Prototype)> =
        std::collections::HashMap::new();
    for dark in [false, true] {
        let Some(f) = feature(im, bbox, dark) else {
            continue;
        };
        for p in bank().iter().filter(|p| p.dark == dark) {
            let s = f
                .iter()
                .zip(&p.profile)
                .map(|(&x, &y)| x * (y as f32))
                .sum::<f32>()
                / p.norm;
            let entry = by_name.entry(p.name.as_str()).or_insert((s, p));
            if s > entry.0 {
                *entry = (s, p);
            }
        }
    }
    let mut scored: Vec<_> = by_name.into_values().collect();
    scored.sort_by(|a, b| b.0.total_cmp(&a.0));
    let (best, winner) = *scored.first()?;
    let next = scored.get(1).map(|x| x.0).unwrap_or(0.);
    if best < 0.88 || best - next < 0.065 {
        return None;
    }
    let p = winner;
    Some(Node {
        bbox: Some(bbox.map(|x| x as f64)),
        service: p.name.clone(),
        shape: format!("variant:{}", p.library),
        similarity: Some((best * 1000.).round() / 1000.),
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn valid_prototypes() {
        assert!(bank().len() > 100);
        assert!(bank().iter().any(|p| !p.dark));
        assert!(bank().iter().any(|p| p.dark));
        for p in bank() {
            assert!(p.norm > 0. && !p.name.is_empty() && !p.library.is_empty());
        }
    }
    #[test]
    fn reject_plain_squares() {
        for rgb in [[255, 255, 255], [0, 0, 0], [0, 120, 255]] {
            let im = RgbImage::from_pixel(60, 60, image::Rgb(rgb));
            assert!(classify(&im, [0, 0, 60, 60]).is_none());
        }
    }
}
