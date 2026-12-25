//! Some print drivers store a single page as a stack of independent image strips.
//! Classify only by placement. Ask the PDF renderer to composite the region so
//! clipping, repeated objects, masks and missing entries in extract_images survive.
use crate::Result;
use image::RgbImage;
use pdf_oxide::{
    extractors::PdfImage,
    rendering::{render_page_region, RenderOptions},
    PdfDocument,
};

#[derive(Clone, Copy)]
pub(crate) struct Band {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub pixels: u32,
}

fn region(mut bands: Vec<Band>, page_width: f64, page_height: f64) -> Option<(Band, u32)> {
    if !(2..=2048).contains(&bands.len()) {
        return None;
    }
    bands.sort_by(|a, b| a.y.total_cmp(&b.y));
    let first = bands[0];
    if (first.w as f64) < page_width * 0.45 || first.w < 20. || first.pixels < 80 {
        return None;
    }
    let mut end = first.y;
    let mut filled = 0.;
    for b in bands {
        if ![b.x, b.y, b.w, b.h].iter().all(|v| v.is_finite())
            || b.h <= 0.
            || b.w < b.h * 2.0
            || (b.x - first.x).abs() > 1.
            || (b.w - first.w).abs() > 1.
            || b.pixels.abs_diff(first.pixels) > 2
            || b.y < end - 1.0
            || b.y - end > b.h * 1.2
        {
            return None;
        }
        end = b.y + b.h;
        filled += b.h;
    }
    let height = end - first.y;
    if filled < height * 0.85 || (height as f64) < page_height * 0.35 {
        return None;
    }
    let native = 72. * first.pixels as f32 / first.w;
    let cap = 72. * (30_000_000. / (first.w * height)).sqrt();
    let dpi = native.min(cap).min(900.).round() as u32;
    if dpi < 36 {
        return None;
    }
    Some((Band { h: height, ..first }, dpi))
}

pub fn compose(
    doc: &PdfDocument,
    index: usize,
    images: &[PdfImage],
    width: f64,
    height: f64,
    top: f32,
) -> Result<Option<(RgbImage, [f64; 4])>> {
    if images.len() < 2 || doc.get_page_rotation(index).unwrap_or(0) != 0 {
        return Ok(None);
    }
    let bands = images
        .iter()
        .map(|i| {
            i.bbox().map(|b| Band {
                x: b.x,
                y: b.y,
                w: b.width,
                h: b.height,
                pixels: i.width(),
            })
        })
        .collect::<Option<Vec<_>>>();
    let Some((b, dpi)) = bands.and_then(|v| region(v, width, height)) else {
        return Ok(None);
    };
    let mut opts = RenderOptions::default();
    opts.dpi = dpi;
    opts.max_output_pixels = 32_000_000;
    let rendered =
        render_page_region(doc, index, (b.x, b.y, b.w, b.h), &opts).map_err(|e| e.to_string())?;
    let img = crate::document::decode(&rendered.data)?;
    Ok(Some((
        img,
        [b.x, top - b.y - b.h, b.x + b.w, top - b.y].map(f64::from),
    )))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn group_only_a_consistent_stack() {
        let band = |y| Band {
            x: 20.,
            y,
            w: 500.,
            h: 100.,
            pixels: 2000,
        };
        let (frame, dpi) = region(vec![band(210.), band(10.), band(110.)], 600., 700.).unwrap();
        assert_eq!(frame.h, 300.);
        assert_eq!(dpi, 288);
        assert!(region(vec![band(10.), band(80.), band(180.)], 600., 700.).is_none());
        assert!(region(vec![band(10.), band(110.), band(400.)], 600., 700.).is_none());
        assert!(region(
            vec![
                band(10.),
                Band {
                    x: 80.,
                    ..band(110.)
                },
                band(210.)
            ],
            600.,
            700.
        )
        .is_none());
    }
}
