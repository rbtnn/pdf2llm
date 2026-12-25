//! Japanese/English OCR, using embedded PP-OCR weights with the Rust RTen runtime.
use crate::{layout::Span, Result};
use image::{
    imageops::{crop_imm, resize, FilterType},
    RgbImage,
};
use rten::Model;
use rten_tensor::{prelude::*, NdTensor, Tensor};
use std::sync::OnceLock;

struct Models {
    det: Model,
    rec: Model,
    alphabet: Vec<&'static str>,
}
fn models() -> Result<&'static Models> {
    static MODELS: OnceLock<Result<Models>> = OnceLock::new();
    MODELS
        .get_or_init(|| {
            let load = |data| Model::load_static_slice(data).map_err(|e| e.to_string());
            let mut alphabet = vec![""];
            alphabet.extend(include_str!("../models/dict.txt").lines());
            alphabet.push(" ");
            Ok(Models {
                det: load(include_bytes!("../models/det.onnx"))?,
                rec: load(include_bytes!("../models/rec.onnx"))?,
                alphabet,
            })
        })
        .as_ref()
        .map_err(Clone::clone)
}

fn predict(model: &Model, im: &RgbImage, det: bool) -> Result<Tensor<f32>> {
    let (w, h) = (im.width() as usize, im.height() as usize);
    let mut input = vec![0f32; 3 * w * h];
    for (i, p) in im.pixels().enumerate() {
        for c in 0..3 {
            let val = p[2 - c] as f32 / 255.;
            input[c * w * h + i] = if det {
                (val - [0.485, 0.456, 0.406][c]) / [0.229, 0.224, 0.225][c]
            } else {
                2. * val - 1.
            };
        }
    }
    let t = NdTensor::from_data([1, 3, h, w], input);
    let output = model.run_one(t.into(), None).map_err(|e| e.to_string())?;
    Tensor::<f32>::try_from(output).map_err(|e| e.to_string())
}

type Box4 = [u32; 4];
// Connected components in the detector's probability mask. Coordinates use
// exclusive right/bottom so they can be passed to image::crop_imm directly.
fn regions(scores: &[f32], w: usize, h: usize, orig: (u32, u32)) -> Vec<Box4> {
    let mut mask: Vec<_> = scores.iter().map(|v| *v > 0.3).collect();
    let mut stack = Vec::new();
    let mut result = Vec::new();
    for i in 0..mask.len() {
        if !mask[i] {
            continue;
        }
        mask[i] = false;
        stack.push(i);
        let (mut l, mut t, mut r, mut b) = (w, h, 0, 0);
        let mut pixels = 0;
        let mut sum = 0.;
        while let Some(p) = stack.pop() {
            let (x, y) = (p % w, p / w);
            l = l.min(x);
            r = r.max(x + 1);
            t = t.min(y);
            b = b.max(y + 1);
            pixels += 1;
            sum += scores[p];
            for yy in y.saturating_sub(1)..=(y + 1).min(h - 1) {
                for xx in x.saturating_sub(1)..=(x + 1).min(w - 1) {
                    let j = yy * w + xx;
                    if mask[j] {
                        mask[j] = false;
                        stack.push(j);
                    }
                }
            }
        }
        if r - l < 3 || b - t < 3 || pixels < 10 || sum / (pixels as f32) < 0.53 {
            continue;
        }
        let pad = ((r - l) * (b - t) * 3 / (4 * ((r - l) + (b - t)))).max(2);
        let x = |x: usize| ((x.min(w) as u64 * orig.0 as u64) / w as u64) as u32;
        let y = |y: usize| ((y.min(h) as u64 * orig.1 as u64) / h as u64) as u32;
        result.push([
            x(l.saturating_sub(pad)),
            y(t.saturating_sub(pad)),
            x(r + pad),
            y(b + pad),
        ]);
    }
    result
}
fn decode(logits: &[f32], alphabet: &[&str]) -> (String, f32) {
    let mut last = 0;
    let mut text = String::new();
    let mut conf = 0.;
    let mut n = 0;
    for row in logits.chunks_exact(alphabet.len()) {
        let mut best = 0;
        for i in 1..row.len() {
            if row[i] > row[best] {
                best = i;
            }
        }
        if best != 0 && best != last {
            text.push_str(alphabet[best]);
            conf += row[best];
            n += 1;
        }
        last = best;
    }
    (text.trim().to_string(), conf / n.max(1) as f32)
}
fn detect(im: &RgbImage, m: &Models) -> Result<Vec<Box4>> {
    let (w, h) = im.dimensions();
    let scale = (1440. / w.max(h) as f32).min(2.0);
    let size = |v: u32| ((scale * v as f32 / 32.).round().max(1.) as u32) * 32;
    let det = resize(im, size(w), size(h), FilterType::Triangle);
    let output = predict(&m.det, &det, true)?;
    let data = output.to_vec();
    if data.len() != (det.width() * det.height()) as usize {
        return Err("unexpected OCR detector output".into());
    }
    Ok(regions(
        &data,
        det.width() as usize,
        det.height() as usize,
        (w, h),
    ))
}

fn starts(size: u32) -> Vec<u32> {
    let last = size.saturating_sub(1408);
    let steps = last.div_ceil(1088).max(1);
    if last == 0 {
        return vec![0];
    }
    (0..=steps)
        .map(|i| ((last as u64 * i as u64) / steps as u64) as u32)
        .collect()
}

// Keep detection near the source resolution. Overlap tiles, reject detections
// clipped at internal seams and recognise each surviving crop only once.
fn tiled_regions(im: &RgbImage, m: &Models) -> Result<Vec<Box4>> {
    let (width, height) = im.dimensions();
    if width.max(height) <= 1800 {
        return detect(im, m);
    }
    let mut boxes = Vec::new();
    let xs = starts(width);
    let ys = starts(height);
    if xs.len() * ys.len() > 64 {
        return detect(im, m);
    }
    for &y in &ys {
        for &x in &xs {
            let w = width.min(1408);
            let h = height.min(1408);
            let tile = crop_imm(im, x, y, w, h).to_image();
            for [l, t, r, b] in detect(&tile, m)? {
                if (x > 0 && l < 3)
                    || (y > 0 && t < 3)
                    || (x + w < width && r + 3 >= w)
                    || (y + h < height && b + 3 >= h)
                {
                    continue;
                }
                boxes.push([x + l, y + t, x + r, y + b]);
            }
            if boxes.len() > 6000 {
                return Err("OCR tile region limit exceeded".into());
            }
        }
    }
    boxes.sort_by_key(|[l, t, r, b]| std::cmp::Reverse((r - l) * (b - t)));
    let mut keep = Vec::<Box4>::new();
    for [l, t, r, b] in boxes {
        let duplicate = keep.iter().any(|&[x, y, u, v]| {
            let overlap = r.min(u).saturating_sub(x.max(l)) * b.min(v).saturating_sub(y.max(t));
            overlap * 10 >= (r - l) * (b - t) * 6
        });
        if !duplicate {
            keep.push([l, t, r, b]);
        }
    }
    keep.sort_by_key(|b| (b[1], b[0]));
    if keep.is_empty() {
        return detect(im, m);
    }
    Ok(keep)
}

pub fn recognize(im: &RgbImage) -> Result<Vec<Span>> {
    let m = models()?;
    let (w, h) = im.dimensions();
    if w < 4 || h < 4 {
        return Ok(Vec::new());
    }
    let regions = tiled_regions(im, m)?;
    if regions.len() > 1500 {
        return Err("OCR region limit exceeded".into());
    }
    let mut words = Vec::new();
    for [l, t, r, b] in regions {
        if r <= l || b <= t {
            continue;
        }
        let crop = crop_imm(im, l, t, r - l, b - t).to_image();
        let rw = ((r - l) * 48 / (b - t)).clamp(24, 2048).next_multiple_of(8);
        let input = resize(&crop, rw, 48, FilterType::Triangle);
        let pred = predict(&m.rec, &input, false)?;
        if pred.shape().last() != Some(&m.alphabet.len()) {
            return Err("OCR alphabet mismatch".into());
        }
        let (text, confidence) = decode(&pred.to_vec(), &m.alphabet);
        if text.is_empty() || confidence < 0.45 {
            continue;
        }
        words.push(Span {
            x: l as f64,
            right: r as f64,
            y: (t + b) as f64 / 2.,
            size: (b - t) as f64,
            bold: false,
            mono: false,
            text,
            confidence: Some(confidence),
        });
    }
    Ok(words)
}

#[cfg(test)]
mod tests {
    #[test]
    fn ctc_collapses_repeats_but_not_separated_characters() {
        let (s, _) = super::decode(&[0., 1., 0., 1., 1., 0., 0., 1.], &["", "日"]);
        assert_eq!(s, "日日");
    }
    #[test]
    fn adjacent_mask_rows_do_not_join_across_page_edges() {
        let mut p = vec![0.; 30 * 20];
        for y in 0..10 {
            for x in [0, 1, 2, 27, 28, 29] {
                p[30 * y + x] = 1.;
            }
        }
        assert_eq!(super::regions(&p, 30, 20, (30, 20)).len(), 2);
    }
}
