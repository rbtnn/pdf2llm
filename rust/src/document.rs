use crate::{
    bitmap, drawio,
    graph::{Diagram, Geometry},
    layout::{self, Span},
    ocr, Result,
};
use image::{DynamicImage, RgbImage};
use pdf_oxide::{
    converters::{ConversionOptions, TableMode},
    PdfDocument,
};
use serde::Serialize;
use std::{collections::BTreeSet, fs, path::Path};

#[derive(PartialEq, Clone, Copy)]
pub enum Ocr {
    Auto,
    Never,
    Always,
}
pub struct Config {
    pub body: bool,
    pub json: bool,
    pub range: Option<String>,
    pub password: Option<String>,
    pub companion: Option<std::path::PathBuf>,
    pub ocr: Ocr,
    pub images: bool,
    pub diagrams: bool,
    pub tables: bool,
    pub remove_margins: bool,
    pub image_limit: usize,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            body: false,
            json: false,
            range: None,
            password: None,
            companion: None,
            ocr: Ocr::Auto,
            images: true,
            diagrams: true,
            tables: true,
            remove_margins: false,
            image_limit: 40,
        }
    }
}
#[derive(PartialEq, Clone, Copy)]
pub enum Kind {
    Pdf,
    Image,
    Drawio,
}
impl Kind {
    pub fn of(p: &Path) -> Option<Self> {
        let name = p.file_name()?.to_str()?.to_ascii_lowercase();
        if name.ends_with(".drawio")
            || name.ends_with(".drawio.xml")
            || name.ends_with(".drawio.svg")
        {
            return Some(Self::Drawio);
        }
        match p.extension()?.to_str()?.to_ascii_lowercase().as_str() {
            "pdf" => Some(Self::Pdf),
            "jpg" | "png" | "jpeg" => Some(Self::Image),
            _ => None,
        }
    }
}
impl Config {
    pub fn pages(&self, count: usize) -> Result<Vec<usize>> {
        let Some(spec) = &self.range else {
            return Ok((1..=count).collect());
        };
        let mut selected = BTreeSet::new();
        for part in spec.split(',') {
            let (a, b) = part.split_once('-').unwrap_or((part, part));
            let num = |v: &str| {
                v.trim()
                    .parse::<usize>()
                    .ok()
                    .filter(|&n| n > 0)
                    .ok_or("invalid page number")
            };
            let (a, b) = (num(a)?, num(b)?);
            if a > b {
                return Err("reversed page range".into());
            }
            selected.extend(a..=count.min(b));
        }
        if selected.is_empty() {
            return Err("empty page range".into());
        }
        Ok(selected.into_iter().collect())
    }
}
#[derive(Default, Serialize)]
pub struct Page {
    page: usize,
    source: &'static str,
    width: f64,
    height: f64,
    unit: &'static str,
    markdown: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    spans: Vec<Span>,
    images: Vec<Figure>,
    graphs: Vec<Diagram>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    rules: Vec<crate::linework::Rule>,
    figure_alt: Vec<String>,
    tables: Vec<Vec<Vec<Cell>>>,
}
#[derive(Default, Serialize)]
struct Figure {
    width: u32,
    height: u32,
    placement: Option<[f64; 4]>,
    ocr: Vec<Span>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    rules: Vec<crate::linework::Rule>,
    text: String,
    graphs: Vec<Diagram>,
}
#[derive(Default, Serialize)]
pub struct Report {
    file: String,
    page_count: usize,
    pages: Vec<Page>,
    diagrams: Vec<Diagram>,
    #[serde(skip_serializing_if = "Option::is_none")]
    companion: Option<Companion>,
    pub warnings: Vec<String>,
}
#[derive(Serialize)]
struct Companion {
    file: String,
    diagrams: Vec<Diagram>,
}
impl Report {
    pub fn markdown(&self, body: bool) -> String {
        let mut chunks = Vec::new();
        if !body {
            chunks.push(format!("# {}", self.file));
        }
        for p in &self.pages {
            if !body {
                chunks.push(format!(
                    "## ページ {}{}",
                    p.page,
                    if p.source == "ocr" {
                        " (画像から OCR)"
                    } else {
                        ""
                    }
                ));
            }
            if !p.markdown.is_empty() {
                chunks.push(p.markdown.clone());
            } else if !body && p.graphs.is_empty() && p.images.is_empty() {
                chunks.push("_（テキストなし）_".into());
            }
            if body && p.source != "drawio" {
                continue;
            }
            for alt in &p.figure_alt {
                chunks.push(format!(
                    "### 図の代替テキスト（PDF 原文）\n> {}",
                    alt.replace('\n', "\n> ")
                ));
            }
            for (i, im) in p.images.iter().enumerate() {
                if !im.text.is_empty() {
                    chunks.push(format!(
                        "### 画像内テキスト {} ({}×{}px)\n> {}",
                        i + 1,
                        im.width,
                        im.height,
                        im.text.replace('\n', "\n> ")
                    ));
                }
                chunks.extend(im.graphs.iter().map(Diagram::markdown));
            }
            chunks.extend(p.graphs.iter().map(Diagram::markdown));
        }
        if !body && !self.diagrams.is_empty() {
            chunks
                .push("## 付録: draw.io 編集データ（PDF 表示との一致・ページ対応は未検証）".into());
            chunks.extend(self.diagrams.iter().map(Diagram::markdown));
        }
        if let Some(extra) = &self.companion {
            chunks.push(format!("## 別ファイルの編集図面: {}\n\n元の図形 ID・接続先を使用しています。PDF からの推定とは別の情報源です。ページの対応と版の一致は未確認です。",extra.file));
            chunks.extend(extra.diagrams.iter().map(Diagram::markdown));
        }
        chunks.join("\n\n") + "\n"
    }
    fn sheets(&mut self, diagrams: Vec<Diagram>, cfg: &Config) -> Result<()> {
        self.page_count = diagrams.len();
        let selected = cfg.pages(self.page_count)?;
        for (i, g) in diagrams.into_iter().enumerate() {
            if selected.binary_search(&(i + 1)).is_ok() {
                self.pages.push(Page {
                    page: i + 1,
                    source: "drawio",
                    graphs: vec![g],
                    unit: "parent-relative",
                    ..Default::default()
                });
            }
        }
        Ok(())
    }
    fn attachments(&mut self, doc: &PdfDocument) {
        let mut sources = vec![];
        if let Ok(info) = doc.effective_metadata() {
            if let Some(subject) = info.subject {
                sources.push(subject);
            }
        }
        if let Ok(files) = doc.extract_embedded_files() {
            for (name, data) in files {
                let ext = name.to_ascii_lowercase();
                if ext.ends_with(".drawio.png") {
                    if let Ok(Some(s)) = drawio::embedded_png(&data) {
                        sources.push(s);
                    }
                } else if [".xml", ".drawio", ".mxfile", ".drawio.svg"]
                    .iter()
                    .any(|s| ext.ends_with(s))
                {
                    if let Ok(s) = String::from_utf8(data) {
                        sources.push(s);
                    }
                }
            }
        }
        sources.sort();
        sources.dedup();
        for raw in sources {
            let prefix = raw.chars().take(512).collect::<String>().to_lowercase();
            if ![
                "<mxfile",
                "%3cmxfile",
                "<mxgraphmodel",
                "%3cmxgraphmodel",
                "<svg",
            ]
            .iter()
            .any(|needle| prefix.contains(needle))
            {
                continue;
            }
            match drawio::parse(&raw) {
                Ok(list) => self.diagrams.extend(list),
                Err(e) => self.warnings.push(format!("embedded diagram: {e}")),
            }
        }
    }
}

fn opaque(image: DynamicImage) -> RgbImage {
    if !image.color().has_alpha() {
        return image.into_rgb8();
    }
    let mut rgba = image.into_rgba8();
    for p in rgba.pixels_mut() {
        let a = p[3] as u16;
        for v in &mut p.0[..3] {
            *v = ((a * u16::from(*v) + (255 - a) * 255 + 127) / 255) as u8;
        }
    }
    DynamicImage::ImageRgba8(rgba).into_rgb8()
}
pub(crate) fn decode(bytes: &[u8]) -> Result<RgbImage> {
    let format = image::guess_format(bytes).map_err(|e| e.to_string())?;
    if !matches!(format, image::ImageFormat::Png | image::ImageFormat::Jpeg) {
        return Err("expected PNG or JPEG".into());
    }
    let reader = image::ImageReader::with_format(std::io::Cursor::new(bytes), format);
    let (w, h) = reader.into_dimensions().map_err(|e| e.to_string())?;
    if u64::from(w) * u64::from(h) > 40_000_000 {
        return Err("image exceeds 40 MP".into());
    }
    image::load_from_memory_with_format(bytes, format)
        .map(opaque)
        .map_err(|e| e.to_string())
}
fn picture(im: RgbImage, cfg: &Config, do_ocr: bool) -> Result<Figure> {
    let (width, height) = im.dimensions();
    // Bound memory for pixel masks, without throwing away small text for OCR.
    let reduced = if cfg.diagrams && u64::from(width) * u64::from(height) > 12_000_000 {
        let ratio = (11_000_000. / (width as f64 * height as f64)).sqrt();
        Some(image::imageops::resize(
            &im,
            ((width as f64 * ratio) as u32).max(1),
            ((height as f64 * ratio) as u32).max(1),
            image::imageops::FilterType::Triangle,
        ))
    } else {
        None
    };
    let raster = reduced.as_ref().unwrap_or(&im);
    let sx = width as f64 / raster.width() as f64;
    let sy = height as f64 / raster.height() as f64;
    let mut icons = if cfg.diagrams {
        bitmap::icons(raster)
    } else {
        vec![]
    };
    // Small symbols can vanish on downsampling. Merge detections by position,
    // not by service name: repeated symbols can represent different instances.
    if reduced.is_some() {
        for mut icon in bitmap::icons(&im) {
            let [l, t, r, b] = icon.bbox.unwrap();
            let bb = [l / sx, t / sy, r / sx, b / sy];
            icon.bbox = Some(bb);
            if let Some(prior) = icons.iter_mut().find(|n| {
                n.bbox
                    .unwrap()
                    .iter()
                    .zip(bb)
                    .all(|(x, y)| (x - y).abs() <= 3.0)
            }) {
                if icon.similarity > prior.similarity {
                    *prior = icon;
                }
            } else {
                icons.push(icon);
            }
        }
    }
    let words = if !do_ocr {
        vec![]
    } else if icons.len() > 1 {
        let mut masked = im.clone();
        for icon in &icons {
            let [l, t, r, b] = icon.bbox.unwrap();
            let [l, t, r, b] = [l * sx, t * sy, r * sx, b * sy].map(|v| v.round() as u32);
            for y in t..b {
                for x in l..r {
                    masked.put_pixel(x, y, image::Rgb([255; 3]));
                }
            }
        }
        ocr::recognize(&masked)?
    } else {
        ocr::recognize(&im)?
    };
    if cfg.diagrams && do_ocr && !words.is_empty() && icons.len() >= 2 {
        for mut icon in bitmap::icons_with_captions(&im, &words) {
            if icon.shape != "icon + OCR" {
                continue;
            }
            let [l, t, r, b] = icon.bbox.unwrap();
            let bb = [l / sx, t / sy, r / sx, b / sy];
            if !icons.iter().any(|n| {
                n.bbox
                    .unwrap()
                    .iter()
                    .zip(bb)
                    .all(|(a, b)| (a - b).abs() <= 3.)
            }) {
                icon.bbox = Some(bb);
                icons.push(icon);
            }
        }
    }
    let mut sizes: Vec<_> = icons
        .iter()
        .filter_map(|i| i.bbox.map(|b| b[2] - b[0]))
        .collect();
    sizes.sort_by(f64::total_cmp);
    let scale = (sizes.get(sizes.len() / 2).copied().unwrap_or(42.) / 30.).clamp(1., 3.);
    let mut rules = Vec::new();
    let geom = if cfg.diagrams {
        let mut geometry = bitmap::geometry(raster, icons.clone());
        if cfg.json {
            rules = geometry.rules.clone();
            for r in &mut rules {
                r.project(sx, sy);
            }
        }
        if geometry.nodes.len() > 500 || geometry.lines.len() > 1400 {
            // Dense pages may exceed the wire-tracing budget. Keep the service
            // evidence even when the wiring has to be omitted.
            geometry = Geometry {
                nodes: icons.clone(),
                ..Default::default()
            };
        }
        Some(geometry)
    } else {
        None
    };

    let mut scaled = words.clone();
    for w in &mut scaled {
        w.x /= sx;
        w.right /= sx;
        w.y /= sy;
        w.size /= sy;
    }
    let mut graphs: Vec<_> = geom
        .and_then(|g| g.recover("raster", &scaled, scale))
        .into_iter()
        .collect();
    for g in &mut graphs {
        let assisted = g.nodes.iter().filter(|n| n.shape == "icon + OCR").count();
        if assisted > 0 {
            g.warnings.push(format!("画像の類似度だけでは未確定の候補 {assisted} 件は近くの OCR 文字列を併用。原図で確認してください。"));
        }
        if g.nodes.len() > 1 && g.edges.is_empty() {
            g.warnings
                .push("接続を復元できませんでした。線がないことを意味しません。".into());
        }
        for n in &mut g.nodes {
            if let Some(style) = &mut n.outline {
                style.width *= (sx + sy) * 0.5;
            }
            if let Some([l, t, r, b]) = n.bbox {
                n.bbox = Some([l * sx, t * sy, r * sx, b * sy]);
            }
        }
        for e in &mut g.edges {
            for pt in &mut e.points {
                pt[0] *= sx;
                pt[1] *= sy;
            }
        }
    }
    let text = if graphs.is_empty() && cfg.tables {
        layout::render(words.clone())
    } else {
        let mut sorted = words.clone();
        sorted.sort_by(|a, b| a.y.total_cmp(&b.y).then(a.x.total_cmp(&b.x)));
        sorted
            .iter()
            .map(|w| w.text.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    };
    Ok(Figure {
        width,
        height,
        ocr: words,
        rules,
        text,
        graphs,
        placement: None,
    })
}
// In a masked PDF image the transparent pixels can be stored as solid black.
// Composite the original placement (including its soft mask) when that dominates
// the decoded raster. Do not recolour genuinely dark artwork by assumption.
fn composite_if_needed(
    doc: &PdfDocument,
    index: usize,
    item: &pdf_oxide::extractors::PdfImage,
    img: RgbImage,
) -> RgbImage {
    let Some(b) = item.bbox() else { return img };
    if b.width < 12. || b.height < 12. || img.width() < 100 || img.height() < 80 {
        return img;
    }
    let mut samples = 0;
    let mut black = 0;
    for p in img.pixels().step_by(71) {
        samples += 1;
        if p.0.iter().all(|&v| v < 16) {
            black += 1;
        }
    }
    if black * 2 < samples {
        return img;
    }
    let mut opts = pdf_oxide::rendering::RenderOptions::default();
    opts.dpi = (img.width() as f32 * 72. / b.width)
        .round()
        .clamp(36., 300.) as u32;
    opts.max_output_pixels = 12_000_000;
    pdf_oxide::rendering::render_page_region(doc, index, (b.x, b.y, b.width, b.height), &opts)
        .ok()
        .and_then(|rendered| decode(&rendered.data).ok())
        .unwrap_or(img)
}

fn page_image(doc: &PdfDocument, index: usize) -> Result<RgbImage> {
    let mut opts = pdf_oxide::rendering::RenderOptions::default();
    opts.dpi = 160;
    opts.max_output_pixels = 12_000_000;
    let rendered =
        pdf_oxide::rendering::render_page(doc, index, &opts).map_err(|e| e.to_string())?;
    decode(&rendered.data)
}

#[derive(Serialize, Default, Clone, Debug, PartialEq, Eq)]
pub(crate) struct Cell {
    pub(crate) text: String,
    pub(crate) colspan: u32,
    pub(crate) rowspan: u32,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) span_ids: Vec<usize>,
}

fn compact_spatial_table(spatial: &str) -> bool {
    let lines: Vec<&str> = spatial.lines().collect();
    let mut cells = 0usize;
    let mut short = 0usize;
    let mut max_columns = 0usize;
    let mut i = 0;
    while i + 1 < lines.len() {
        if lines[i].trim_start().starts_with('|')
            && lines[i + 1].trim_start().starts_with('|')
            && lines[i + 1].contains("---")
        {
            i += 2;
            let mut rows = 0;
            while i < lines.len() && lines[i].trim_start().starts_with('|') {
                let mut row_cells = 0;
                for cell in lines[i].trim().trim_matches('|').split('|') {
                    let text = cell.trim();
                    if text.is_empty() {
                        continue;
                    }
                    cells += 1;
                    row_cells += 1;
                    if text.split_whitespace().count() <= 4 {
                        short += 1;
                    }
                }
                max_columns = max_columns.max(row_cells);
                if row_cells >= 2 {
                    rows += 1;
                }
                i += 1;
            }
            if rows < 2 {
                return false;
            }
        } else {
            i += 1;
        }
    }
    cells >= 4 && max_columns >= 3 && short * 10 >= cells * 9
}

pub(crate) fn confident_spatial_table(spatial: &str) -> bool {
    let lines: Vec<&str> = spatial.lines().collect();
    let mut i = 0usize;
    while i + 1 < lines.len() {
        if lines[i].trim_start().starts_with('|') && lines[i + 1].contains("---") {
            let header: Vec<&str> = lines[i]
                .trim()
                .trim_matches('|')
                .split(" | ")
                .map(str::trim)
                .collect();
            let short_header = (2..=10).contains(&header.len())
                && header.iter().all(|cell| {
                    !cell.is_empty()
                        && cell.split_whitespace().count() <= 4
                        && cell.chars().count() <= 40
                });
            if !short_header {
                i += 1;
                continue;
            }
            let two_columns = header.len() == 2;
            i += 2;
            let mut rows = 0usize;
            let mut long_rows = 0usize;
            let mut two_column_rows = 0usize;
            while i < lines.len() && lines[i].trim_start().starts_with('|') {
                let cells: Vec<&str> = lines[i]
                    .trim()
                    .trim_matches('|')
                    .split(" | ")
                    .map(str::trim)
                    .collect();
                if cells.len() != header.len() {
                    rows = 0;
                    break;
                }
                let words: Vec<usize> = cells
                    .iter()
                    .map(|cell| cell.split_whitespace().count())
                    .collect();
                if words.iter().any(|count| *count >= 5) {
                    long_rows += 1;
                }
                if two_columns
                    && cells.iter().all(|cell| !cell.is_empty())
                    && words.iter().all(|count| *count >= 2)
                    && cells
                        .iter()
                        .all(|cell| cell.chars().any(|c| c.is_alphabetic()))
                {
                    two_column_rows += 1;
                }
                rows += 1;
                i += 1;
            }
            let confident = if two_columns {
                rows >= 2 && two_column_rows >= 2
            } else {
                rows >= 2 && long_rows >= 2
            };
            if confident {
                return true;
            }
        } else {
            i += 1;
        }
    }
    false
}

fn pipe_table_key(line: &str) -> String {
    line.trim()
        .trim_matches('|')
        .split('|')
        .map(layout::plain)
        .collect()
}

fn find_pipe_table(lines: &[&str], key: &str) -> Option<(usize, usize)> {
    let mut i = 0;
    while i + 1 < lines.len() {
        if lines[i].trim_start().starts_with('|')
            && lines[i + 1].contains("---")
            && pipe_table_key(lines[i]) == key
        {
            let start = i;
            i += 2;
            while i < lines.len() && lines[i].trim_start().starts_with('|') {
                i += 1;
            }
            return Some((start, i));
        }
        i += 1;
    }
    None
}

fn vector_table_keys(table: &crate::tables::Table) -> Vec<String> {
    let mut keys = Vec::new();
    for row in &table.rows {
        let mut combined = String::new();
        for cell in row {
            let key = layout::plain(&cell.text);
            if key.is_empty() {
                continue;
            }
            keys.push(key.clone());
            combined.push_str(&key);
        }
        if !combined.is_empty() {
            keys.push(combined);
        }
    }
    keys.sort();
    keys.dedup();
    keys
}

fn apply_vector_tables(markdown: &str, tables: &[crate::tables::Table]) -> (String, bool) {
    let mut text = markdown.to_owned();
    let mut used = false;
    for table in tables.iter() {
        let Some(header) = table.rows.first() else {
            continue;
        };
        let key: String = header.iter().map(|c| layout::plain(&c.text)).collect();
        if key.is_empty() {
            continue;
        }
        let lines: Vec<&str> = text.lines().collect();
        if let Some((start, end)) = find_pipe_table(&lines, &key) {
            let keys = vector_table_keys(table);
            let rendered = table.markdown();
            let mut out: Vec<String> = Vec::new();
            let mut insert_at = None;
            for (i, line) in lines.iter().enumerate() {
                if i == start {
                    insert_at = Some(out.len());
                    continue;
                }
                if i >= start && i < end {
                    continue;
                }
                let line_key = layout::plain(line);
                if !line_key.is_empty()
                    && (keys.binary_search(&line_key).is_ok()
                        || segmented_by_keys(&line_key, &keys))
                {
                    continue;
                }
                out.push((*line).to_owned());
            }
            let at = insert_at.unwrap_or(out.len());
            let replacement: Vec<String> = rendered.lines().map(str::to_owned).collect();
            out.splice(at..at, replacement);
            text = out.join("\n");
            used = true;
        } else if table.is_simple()
            && !text.contains("| ---")
            && !text.contains("|---")
            && !text.contains("<table")
        {
            let rendered = table.markdown();
            let merged = merge_spatial_tables(&text, &rendered);
            if merged != text {
                text = remove_caption_table_residue(&merged, &rendered);
                used = true;
            }
        }
    }
    (text, used)
}

fn segmented_by_keys(key: &str, keys: &[String]) -> bool {
    let text: Vec<char> = key.chars().collect();
    if text.len() < 4 {
        return false;
    }
    let mut best = vec![u8::MAX; text.len() + 1];
    best[0] = 0;
    for start in 0..text.len() {
        if best[start] == u8::MAX {
            continue;
        }
        for k in keys {
            let kc: Vec<char> = k.chars().collect();
            if kc.len() < 2 || start + kc.len() > text.len() {
                continue;
            }
            if text[start..start + kc.len()] == kc[..] {
                let next = start + kc.len();
                best[next] = best[next].min(best[start].saturating_add(1));
            }
        }
    }
    best[text.len()] != u8::MAX && best[text.len()] >= 2
}

fn md_table_blocks(markdown: &str) -> Vec<(usize, usize, Vec<String>, String)> {
    let lines: Vec<&str> = markdown.split('\n').collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i + 1 < lines.len() {
        if lines[i].trim_start().starts_with('|') && lines[i + 1].contains("---") {
            let start = i;
            i += 2;
            let mut cells = Vec::new();
            for line in &lines[start..start + 1] {
                cells.extend(line.trim().trim_matches('|').split('|').map(layout::plain));
            }
            while i < lines.len() && lines[i].trim_start().starts_with('|') {
                cells.extend(
                    lines[i]
                        .trim()
                        .trim_matches('|')
                        .split('|')
                        .map(layout::plain),
                );
                i += 1;
            }
            out.push((
                start,
                i,
                cells.into_iter().filter(|s| !s.is_empty()).collect(),
                layout::plain(lines[start]),
            ));
        } else {
            i += 1;
        }
    }
    out
}

fn md_candidate_cells(table: &str) -> Vec<String> {
    table
        .lines()
        .filter(|line| line.trim_start().starts_with('|') && !line.contains("---"))
        .flat_map(|line| line.trim().trim_matches('|').split('|').map(layout::plain))
        .filter(|s| !s.is_empty())
        .collect()
}

fn md_candidate_keys(table: &str) -> Vec<String> {
    let mut keys = Vec::new();
    for line in table
        .lines()
        .filter(|line| line.trim_start().starts_with('|') && !line.contains("---"))
    {
        let mut row = String::new();
        for cell in line.trim().trim_matches('|').split('|') {
            let key = layout::plain(cell);
            if key.is_empty() {
                continue;
            }
            keys.push(key.clone());
            row.push_str(&key);
        }
        if !row.is_empty() {
            keys.push(row);
        }
    }
    keys.sort();
    keys.dedup();
    keys
}

fn overlap_count(a: &[String], b: &[String]) -> usize {
    a.iter().filter(|x| b.contains(x)).count()
}

pub(crate) fn remove_caption_table_residue(text: &str, candidate: &str) -> String {
    let keys = md_candidate_keys(candidate);
    let token = |word: &str| -> Option<String> {
        let value: String = word
            .chars()
            .filter(|c| c.is_alphanumeric())
            .flat_map(char::to_lowercase)
            .collect();
        (!value.is_empty()).then_some(value)
    };
    let mut vocabulary = BTreeSet::new();
    for word in candidate.split_whitespace() {
        if let Some(token) = token(word) {
            vocabulary.insert(token);
        }
    }
    let numeric_vocabulary = vocabulary
        .iter()
        .any(|token| token.chars().any(|c| c.is_ascii_digit()));
    let mut out = Vec::new();
    let mut in_table = false;
    for line in text.split('\n') {
        let trimmed = line.trim_start();
        if in_table && trimmed.starts_with('|') {
            out.push(line.to_owned());
            continue;
        }
        in_table = false;
        if trimmed.starts_with('|') {
            in_table = true;
            out.push(line.to_owned());
            continue;
        }
        let key = layout::plain(line);
        if key.chars().count() >= 8
            && keys
                .iter()
                .any(|candidate_key| candidate_key.contains(&key))
        {
            continue;
        }
        let tokens: Vec<String> = line
            .split_whitespace()
            .filter_map(|word| token(word))
            .collect();
        let known = tokens.iter().all(|word| vocabulary.contains(word));
        let numeric_line = tokens
            .iter()
            .any(|word| word.chars().any(|c| c.is_ascii_digit()));
        let distinctive = tokens
            .iter()
            .filter(|word| word.chars().count() >= 6)
            .count();
        if known
            && ((numeric_vocabulary && tokens.len() >= 3 && numeric_line)
                || (tokens.len() >= 4 && distinctive >= 2))
        {
            continue;
        }
        out.push(line.to_owned());
    }
    let mut clean: Vec<String> = Vec::new();
    for line in out {
        if line.is_empty() && clean.last().is_some_and(|s| s.is_empty()) {
            continue;
        }
        clean.push(line);
    }
    clean.join("\n").trim().to_owned()
}

fn apply_caption_tables(markdown: &str, candidates: &[String]) -> String {
    let mut text = markdown.to_owned();
    for candidate in candidates {
        let before = text.clone();
        let cells = md_candidate_cells(candidate);
        if cells.is_empty() {
            continue;
        }
        let candidate_header = candidate
            .lines()
            .next()
            .map(layout::plain)
            .unwrap_or_default();
        let blocks = md_table_blocks(&text);
        if let Some((start, end, existing, existing_header)) = blocks
            .iter()
            .max_by_key(|(_, _, existing, _)| overlap_count(existing, &cells))
        {
            if cells.len() > existing.len()
                && overlap_count(existing, &cells) > 0
                && *existing_header != candidate_header
            {
                let lines: Vec<&str> = text.split('\n').collect();
                let keys = md_candidate_keys(candidate);
                let mut merged: Vec<String> = Vec::new();
                for (i, line) in lines.iter().enumerate() {
                    if i == *start {
                        merged.extend(candidate.lines().map(str::to_owned));
                        continue;
                    }
                    if i >= *start && i < *end {
                        continue;
                    }
                    let key = layout::plain(line);
                    if !key.is_empty()
                        && (keys.binary_search(&key).is_ok() || segmented_by_keys(&key, &keys))
                    {
                        continue;
                    }
                    merged.push((*line).to_owned());
                }
                text = merged.join("\n");
            }
        } else if !text.contains("| ---") && !text.contains("|---") && !text.contains("<table") {
            let merged = merge_spatial_tables(&text, candidate);
            if merged != text {
                text = merged;
            }
        }
        if text != before {
            text = remove_caption_table_residue(&text, candidate);
        }
    }
    text
}

fn apply_above_caption_tables(markdown: &str, tables: &[(String, String)]) -> String {
    let mut text = markdown.to_owned();
    for (candidate, caption) in tables {
        let header = candidate
            .lines()
            .next()
            .map(layout::plain)
            .unwrap_or_default();
        if header.is_empty()
            || md_table_blocks(&text)
                .iter()
                .any(|(_, _, _, existing_header)| *existing_header == header)
        {
            continue;
        }
        let cells = md_candidate_cells(candidate);
        if cells.is_empty() {
            continue;
        }
        let blocks = md_table_blocks(&text);
        if let Some((start, end, existing, _)) = blocks
            .iter()
            .max_by_key(|(_, _, existing, _)| overlap_count(existing, &cells))
        {
            if cells.len() > existing.len() && overlap_count(existing, &cells) > 0 {
                let lines: Vec<&str> = text.split('\n').collect();
                let keys = md_candidate_keys(candidate);
                let mut merged: Vec<String> = Vec::new();
                for (i, line) in lines.iter().enumerate() {
                    if i == *start {
                        merged.extend(candidate.lines().map(str::to_owned));
                        continue;
                    }
                    if i >= *start && i < *end {
                        continue;
                    }
                    let key = layout::plain(line);
                    if !key.is_empty()
                        && (keys.binary_search(&key).is_ok() || segmented_by_keys(&key, &keys))
                    {
                        continue;
                    }
                    merged.push((*line).to_owned());
                }
                text = remove_caption_table_residue(&merged.join("\n"), candidate);
                continue;
            }
        }
        let needle: String = layout::plain(caption).chars().take(48).collect();
        if needle.is_empty() {
            continue;
        }
        let lines: Vec<&str> = text.split('\n').collect();
        let position = lines
            .iter()
            .position(|line| layout::plain(line).contains(&needle));
        if let Some(position) = position {
            let mut out: Vec<String> = Vec::new();
            out.extend(lines[..position].iter().map(|line| (*line).to_owned()));
            out.push(String::new());
            out.extend(candidate.lines().map(str::to_owned));
            out.push(String::new());
            out.extend(lines[position..].iter().map(|line| (*line).to_owned()));
            let joined = out.join("\n");
            text = remove_caption_table_residue(&joined, candidate);
        }
    }
    text
}

fn push_cell_fragments(keys: &mut Vec<String>, cell: &str) {
    let words: Vec<String> = cell
        .split_whitespace()
        .map(layout::plain)
        .filter(|word| !word.is_empty())
        .collect();
    for start in 0..words.len() {
        let mut fragment = String::new();
        for word in words.iter().skip(start).take(8) {
            fragment.push_str(word);
            let digits_only = fragment.len() >= 2
                && fragment.chars().all(|c| c.is_ascii_digit());
            if fragment.chars().count() >= 4 || digits_only {
                keys.push(fragment.clone());
            }
        }
    }
}

fn merge_spatial_tables(markdown: &str, spatial: &str) -> String {
    let lines: Vec<&str> = spatial.lines().collect();
    let mut tables: Vec<(String, Vec<String>, Vec<String>)> = Vec::new();
    let mut i = 0;
    while i + 1 < lines.len() {
        if lines[i].trim_start().starts_with('|')
            && lines[i + 1].trim_start().starts_with('|')
            && lines[i + 1].contains("---")
        {
            let start = i;
            i += 2;
            while i < lines.len() && lines[i].trim_start().starts_with('|') {
                i += 1;
            }
            let block = lines[start..i].join("\n");
            let mut keys = Vec::new();
            let mut fragments = Vec::new();
            for line in &lines[start..i] {
                if line.contains("---") {
                    continue;
                }
                let mut row = String::new();
                for cell in line.trim().trim_matches('|').split('|') {
                    let cell = cell.trim().replace("\\|", "|");
                    let key = layout::plain(&cell);
                    if key.is_empty() {
                        continue;
                    }
                    keys.push(key.clone());
                    push_cell_fragments(&mut fragments, &cell);
                    row.push_str(&key);
                }
                if !row.is_empty() {
                    keys.push(row);
                }
            }
            keys.sort();
            keys.dedup();
            fragments.sort();
            fragments.dedup();
            tables.push((block, keys, fragments));
        } else {
            i += 1;
        }
    }
    if tables.is_empty() {
        return markdown.to_owned();
    }
    let mut text = markdown.to_owned();
    for (block, keys, fragments) in tables {
        let mut out = Vec::new();
        let mut inserted = false;
        let mut removed = false;
        let mut first_fragment = None;
        for line in text.split('\n') {
            let key = layout::plain(line);
            let exact = !key.is_empty()
                && (keys.binary_search(&key).is_ok() || segmented_by_keys(&key, &keys));
            let fragment = !key.is_empty()
                && (fragments.binary_search(&key).is_ok()
                    || segmented_by_keys(&key, &fragments));
            if exact || fragment {
                removed = true;
                if !inserted && exact {
                    out.push(String::new());
                    out.push(block.clone());
                    out.push(String::new());
                    inserted = true;
                } else if first_fragment.is_none() {
                    first_fragment = Some(out.len());
                }
                continue;
            }
            out.push(line.to_owned());
        }
        if !inserted && !removed {
            out.push(String::new());
            out.push(block);
        } else if !inserted {
            if let Some(at) = first_fragment {
                let mut joined: Vec<String> = out;
                joined.insert(at, block);
                out = joined;
            } else {
                out.push(block);
            }
        }
        let mut clean: Vec<String> = Vec::new();
        for line in out {
            if line.is_empty() && clean.last().is_some_and(|s| s.is_empty()) {
                continue;
            }
            clean.push(line);
        }
        text = clean.join("\n");
    }
    text.trim().to_owned()
}

fn continuation_cell(previous: &str, next: &str) -> bool {
    let a = previous.trim_end_matches(['*', '_']).trim_end();
    let b = next.trim_start_matches(['*', '_']).trim_start();
    if a.is_empty() || b.is_empty() || a.ends_with(['.', '?', '!']) {
        return false;
    }
    let last = a.split_whitespace().last().unwrap_or("");
    let next_first = b.chars().next();
    let next_lower = next_first.is_some_and(|c| c.is_lowercase());
    let next_word = next_first.is_some_and(|c| c.is_alphabetic() || c.is_ascii_digit());
    (last.chars().next().is_some_and(|c| c.is_lowercase()) && next_lower)
        || (a.ends_with([',', ';', '/', '-']) && next_word)
}

fn tables_rows_continue(previous: &[String], next: &[String]) -> bool {
    let mut pairs = 0;
    for (a, b) in previous.iter().zip(next) {
        if a.trim().is_empty() || b.trim().is_empty() {
            continue;
        }
        if !continuation_cell(a, b) {
            return false;
        }
        pairs += 1;
    }
    pairs >= 2
}

fn merge_text_rows(mut rows: Vec<Vec<String>>) -> Vec<Vec<String>> {
    let mut out: Vec<Vec<String>> = Vec::new();
    for row in rows.drain(..) {
        if let Some(previous) = out.last_mut() {
            if tables_rows_continue(previous, &row) {
                for (dst, src) in previous.iter_mut().zip(row) {
                    if !src.trim().is_empty() {
                        if !dst.is_empty() {
                            dst.push(' ');
                        }
                        dst.push_str(src.trim());
                    }
                }
                continue;
            }
        }
        out.push(row);
    }
    out
}

fn table_cells(line: &str) -> Vec<String> {
    line.trim()
        .trim_matches('|')
        .split('|')
        .map(|cell| cell.trim().to_owned())
        .collect()
}

fn prose_like_row(cells: &[String]) -> bool {
    let words: usize = cells.iter().map(|cell| cell.split_whitespace().count()).sum();
    let populated = cells.iter().filter(|cell| !cell.trim().is_empty()).count();
    let colon_end = cells
        .iter()
        .filter(|cell| !cell.trim().is_empty())
        .last()
        .is_some_and(|cell| cell.trim_end().trim_end_matches(['*', '_']).ends_with(':'));
    populated >= 2 && colon_end && words >= 8
}

fn short_header_row(cells: &[String]) -> bool {
    let populated = cells.iter().filter(|cell| !cell.trim().is_empty()).count();
    populated >= 2
        && cells.iter().all(|cell| {
            let text = cell.trim();
            text.is_empty()
                || (text.split_whitespace().count() <= 3
                    && text.chars().count() <= 40
                    && !text.ends_with(['.', ';', ':']))
        })
}

/// A Markdown table whose first row is a sentence followed by a real header row
/// (for example a table caption continuation captured as the header) should
/// keep the sentence as prose above the table.
pub(crate) fn trim_table_leading_prose(markdown: &str) -> String {
    let lines: Vec<&str> = markdown.split('\n').collect();
    let mut out: Vec<String> = Vec::new();
    let mut i = 0usize;
    while i < lines.len() {
        if i + 2 < lines.len()
            && lines[i].trim_start().starts_with('|')
            && lines[i + 1].contains("---")
            && lines[i + 2].trim_start().starts_with('|')
        {
            let header = table_cells(lines[i]);
            let first_body = table_cells(lines[i + 2]);
            if prose_like_row(&header) && short_header_row(&first_body) {
                out.push(header.join(" "));
                out.push(String::new());
                out.push(format!("| {} |", first_body.join(" | ")));
                out.push(lines[i + 1].to_owned());
                i += 3;
                continue;
            }
        }
        out.push(lines[i].to_owned());
        i += 1;
    }
    out.join("\n")
}

pub(crate) fn merge_wrapped_md_tables(markdown: &str) -> String {
    let lines: Vec<&str> = markdown.split('\n').collect();
    let mut out: Vec<String> = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        if i + 1 < lines.len()
            && lines[i].trim_start().starts_with('|')
            && lines[i + 1].contains("---")
        {
            out.push(lines[i].to_owned());
            out.push(lines[i + 1].to_owned());
            i += 2;
            let mut rows = Vec::new();
            while i < lines.len() && lines[i].trim_start().starts_with('|') {
                rows.push(
                    lines[i]
                        .trim()
                        .trim_matches('|')
                        .split('|')
                        .map(|s| s.trim().to_owned())
                        .collect::<Vec<_>>(),
                );
                i += 1;
            }
            for row in merge_text_rows(rows) {
                out.push(format!("| {} |", row.join(" | ")));
            }
        } else {
            out.push(lines[i].to_owned());
            i += 1;
        }
    }
    out.join("\n")
}

pub(crate) fn merge_table_data(tables: Vec<Vec<Vec<Cell>>>) -> Vec<Vec<Vec<Cell>>> {
    tables
        .into_iter()
        .map(|table| {
            let mut out: Vec<Vec<Cell>> = Vec::new();
            for row in table {
                let simple = row.iter().all(|c| c.colspan == 1 && c.rowspan == 1);
                let merge = simple
                    && out.last().is_some_and(|previous| {
                        tables_rows_continue(
                            &previous.iter().map(|c| c.text.clone()).collect::<Vec<_>>(),
                            &row.iter().map(|c| c.text.clone()).collect::<Vec<_>>(),
                        )
                    });
                if merge {
                    if let Some(previous) = out.last_mut() {
                        for (dst, src) in previous.iter_mut().zip(row) {
                            if !src.text.trim().is_empty() {
                                if !dst.text.is_empty() {
                                    dst.text.push(' ');
                                }
                                dst.text.push_str(src.text.trim());
                            }
                            dst.span_ids.extend(src.span_ids);
                            dst.span_ids.sort_unstable();
                            dst.span_ids.dedup();
                        }
                        continue;
                    }
                }
                out.push(row);
            }
            out
        })
        .collect()
}

fn table_data(doc: &PdfDocument, index: usize) -> Vec<Vec<Vec<Cell>>> {
    doc.extract_tables(index)
        .unwrap_or_default()
        .into_iter()
        .map(|table| {
            table
                .rows
                .into_iter()
                .map(|row| {
                    row.cells
                        .into_iter()
                        .map(|c| Cell {
                            text: c.text,
                            colspan: c.colspan,
                            rowspan: c.rowspan,
                            span_ids: Vec::new(),
                        })
                        .collect::<Vec<_>>()
                })
                .collect::<Vec<_>>()
        })
        .filter(|t| t.len() >= 2)
        .collect()
}

fn decode_html_text(input: &str) -> String {
    input
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
}

fn tag_attribute(tag: &str, name: &str) -> Option<u32> {
    let lower = tag.to_ascii_lowercase();
    let needle = format!("{name}=");
    let start = lower.find(&needle)? + needle.len();
    let rest = tag[start..].trim_start();
    let quote = *rest.as_bytes().first()?;
    if quote == b'"' || quote == b'\'' {
        let end = rest[1..].find(quote as char)?;
        rest[1..1 + end].parse().ok()
    } else {
        rest.split(|c: char| c.is_whitespace() || c == '>')
            .next()?
            .parse()
            .ok()
    }
}

fn parse_html_table(block: &str) -> Vec<Vec<Cell>> {
    let lower = block.to_ascii_lowercase();
    let mut rows = Vec::new();
    let mut position = 0usize;
    while let Some(relative) = lower[position..].find("<tr") {
        let start = position + relative;
        let Some(open_end) = lower[start..].find('>') else {
            break;
        };
        let open_end = start + open_end;
        let Some(close_relative) = lower[open_end + 1..].find("</tr>") else {
            break;
        };
        let close = open_end + 1 + close_relative;
        let row = &block[open_end + 1..close];
        let row_lower = &lower[open_end + 1..close];
        let mut cells = Vec::new();
        let mut cursor = 0usize;
        loop {
            let td = row_lower[cursor..].find("<td").map(|i| cursor + i);
            let th = row_lower[cursor..].find("<th").map(|i| cursor + i);
            let Some(cell_start) = (match (td, th) {
                (Some(a), Some(b)) => Some(a.min(b)),
                (Some(a), None) => Some(a),
                (None, Some(b)) => Some(b),
                (None, None) => None,
            }) else {
                break;
            };
            let Some(tag_end_relative) = row_lower[cell_start..].find('>') else {
                break;
            };
            let tag_end = cell_start + tag_end_relative;
            let tag = &row[cell_start..=tag_end];
            let close_tag = if row_lower[cell_start..].starts_with("<td") {
                "</td>"
            } else {
                "</th>"
            };
            let content_start = tag_end + 1;
            let Some(close_relative) = row_lower[content_start..].find(close_tag) else {
                break;
            };
            let content_end = content_start + close_relative;
            cells.push(Cell {
                text: decode_html_text(&row[content_start..content_end])
                    .trim()
                    .to_owned(),
                colspan: tag_attribute(tag, "colspan").unwrap_or(1).max(1),
                rowspan: tag_attribute(tag, "rowspan").unwrap_or(1).max(1),
                span_ids: Vec::new(),
            });
            cursor = content_end + close_tag.len();
        }
        if !cells.is_empty() {
            rows.push(cells);
        }
        position = close + "</tr>".len();
    }
    rows
}

fn split_pipe_cells(line: &str) -> Vec<Cell> {
    let text = line.trim();
    let text = text.strip_prefix('|').unwrap_or(text);
    let text = text.strip_suffix('|').unwrap_or(text);
    let mut cells = Vec::new();
    let mut current = String::new();
    let mut backslashes = 0usize;
    for ch in text.chars() {
        if ch == '|' && backslashes % 2 == 0 {
            cells.push(Cell {
                text: current.trim().replace("\\|", "|"),
                colspan: 1,
                rowspan: 1,
                span_ids: Vec::new(),
            });
            current.clear();
        } else {
            current.push(ch);
        }
        backslashes = if ch == '\\' {
            backslashes + 1
        } else {
            0
        };
    }
    cells.push(Cell {
        text: current.trim().replace("\\|", "|"),
        colspan: 1,
        rowspan: 1,
        span_ids: Vec::new(),
    });
    cells
}

fn pipe_separator(line: &str) -> bool {
    let text = line.trim();
    text.starts_with('|')
        && text.contains('-')
        && text
            .chars()
            .all(|c| matches!(c, '|' | '-' | ':' | ' ' | '\t'))
}

pub(crate) fn parse_markdown_tables(markdown: &str) -> Vec<Vec<Vec<Cell>>> {
    let lines: Vec<&str> = markdown.lines().collect();
    let mut tables = Vec::new();
    let mut i = 0usize;
    while i < lines.len() {
        let trimmed = lines[i].trim_start();
        if trimmed.starts_with("<table") {
            let mut block = String::new();
            while i < lines.len() {
                block.push_str(lines[i]);
                block.push('\n');
                let done = lines[i].contains("</table>");
                i += 1;
                if done {
                    break;
                }
            }
            let table = parse_html_table(&block);
            if !table.is_empty() {
                tables.push(table);
            }
        } else if trimmed.starts_with('|')
            && i + 1 < lines.len()
            && pipe_separator(lines[i + 1])
        {
            let mut table = vec![split_pipe_cells(lines[i])];
            i += 2;
            while i < lines.len()
                && lines[i].trim_start().starts_with('|')
                && !pipe_separator(lines[i])
            {
                table.push(split_pipe_cells(lines[i]));
                i += 1;
            }
            if !table.is_empty() {
                tables.push(table);
            }
        } else {
            i += 1;
        }
    }
    tables
}

fn tables_match(a: &[Vec<Cell>], b: &[Vec<Cell>]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(left, right)| {
            left.len() == right.len()
                && left
                    .iter()
                    .zip(right)
                    .all(|(a, b)| layout::plain(&a.text) == layout::plain(&b.text))
        })
}

pub(crate) fn reconcile_tables(
    markdown_tables: Vec<Vec<Vec<Cell>>>,
    rich_tables: Vec<Vec<Vec<Cell>>>,
) -> Vec<Vec<Vec<Cell>>> {
    let mut used = vec![false; rich_tables.len()];
    markdown_tables
        .into_iter()
        .map(|table| {
            let found = rich_tables
                .iter()
                .enumerate()
                .position(|(i, rich)| !used[i] && tables_match(rich, &table));
            match found {
                Some(index) => {
                    used[index] = true;
                    rich_tables[index].clone()
                }
                None => table,
            }
        })
        .collect()
}

fn descriptions(doc: &PdfDocument, count: usize) -> Vec<Vec<String>> {
    use pdf_oxide::structure::{StructChild, StructType};
    let mut pages = vec![Vec::new(); count];
    let Ok(Some(tree)) = doc.structure_tree() else {
        return pages;
    };
    let mut stack: Vec<_> = tree.root_elements.iter().rev().collect();
    while let Some(elem) = stack.pop() {
        if elem.struct_type == StructType::Figure {
            let page = elem.page.or_else(|| {
                elem.children.iter().find_map(|c| match c {
                    StructChild::MarkedContentRef { page, .. } => Some(*page),
                    _ => None,
                })
            });
            if let (Some(p), Some(alt)) = (
                page,
                elem.alt_text.as_deref().or(elem.actual_text.as_deref()),
            ) {
                if (p as usize) < count && !alt.trim().is_empty() {
                    pages[p as usize].push(alt.trim().to_owned());
                }
            }
        }
        stack.extend(elem.children.iter().rev().filter_map(|c| {
            if let StructChild::StructElem(s) = c {
                Some(s.as_ref())
            } else {
                None
            }
        }));
    }
    pages
}

fn pdf(path: &Path, cfg: &Config, report: &mut Report) -> Result<()> {
    let doc = PdfDocument::open(path).map_err(|e| e.to_string())?;
    if doc.is_encrypted()
        && !doc
            .authenticate(cfg.password.as_deref().unwrap_or("").as_bytes())
            .map_err(|e| e.to_string())?
    {
        return Err("password required or incorrect (--password-file)".into());
    }
    let count = doc.page_count().map_err(|e| e.to_string())?;
    if count == 0 {
        return Err("empty PDF".into());
    }
    report.page_count = count;
    let mut opts = ConversionOptions::default();
    opts.strip_running_headers_footers = cfg.remove_margins;
    if !cfg.tables {
        opts.extract_tables = false;
        opts.table_mode = TableMode::Off;
    }
    let mut descriptions = if cfg.images && !cfg.body {
        descriptions(&doc, count)
    } else {
        vec![]
    };
    let mut remaining = cfg.image_limit;
    for num in cfg.pages(count)? {
        let index = num - 1;
        let (x0, y0, x1, y1) = doc.get_page_media_box(index).map_err(|e| e.to_string())?;
        let (width, height) = ((x1 - x0).abs() as f64, (y1 - y0).abs() as f64);
        let mut p = Page {
            page: num,
            source: "text",
            width,
            height,
            unit: "pt",
            ..Default::default()
        };
        let spans = doc.extract_spans(index).unwrap_or_default();
        p.spans = spans
            .iter()
            .map(|s| {
                let mut a = layout::from_pdf(s);
                a.y = y1 as f64 - a.y;
                a
            })
            .filter(|s| !s.text.is_empty())
            .collect();
        for (id, span) in p.spans.iter_mut().enumerate() {
            span.id = Some(id);
        }
        let vertical = layout::vertical_page(&p.spans);
        let vertical_page = vertical.is_some();
        if let Some((markdown, _used)) = vertical {
            p.markdown = layout::normalize_text(&markdown);
        } else {
            p.markdown = doc
                .to_markdown(index, &opts)
                .unwrap_or_else(|e| {
                    report
                        .warnings
                        .push(format!("p.{num} layout fallback: {e}"));
                    String::new()
                })
                .trim()
                .to_owned();
            p.markdown = layout::normalize_text(&p.markdown);
            p.markdown = layout::reorder_columns(&p.markdown, &p.spans, width);
        }
        let vector_tables = if cfg.tables && !vertical_page {
            crate::tables::extract(&doc, index, y1 as f64, &p.spans)
        } else {
            Vec::new()
        };
        if !vertical_page
            && (p.markdown.is_empty()
                || (cfg.tables
                    && !p.markdown.contains("|---")
                    && !p.markdown.contains("| ---")
                    && !p.markdown.contains("<table")))
        {
            let spatial = layout::render(p.spans.clone());
            if p.markdown.is_empty() {
                p.markdown = spatial;
            } else if (layout::has_table_caption(&p.spans)
                || compact_spatial_table(&spatial)
                || (confident_spatial_table(&spatial) && vector_tables.is_empty()))
                && spatial.lines().filter(|s| s.starts_with("| ")).count() >= 4
                && spatial.contains("| --- |")
            {
                p.markdown = merge_spatial_tables(&p.markdown, &spatial);
            }
        }
        if !vertical_page {
            let (markdown, _vector_used) = apply_vector_tables(&p.markdown, &vector_tables);
            p.markdown = markdown
                .replace("\\~", "~")
                .replace("\\#", "#")
                .replace("\\*", "*")
                .replace("\\_", "_");
            p.markdown = layout::annotate_headings(&p.markdown, &p.spans);
            p.markdown = layout::promote_pair_chart_headings(&p.markdown, &p.spans);
            p.markdown = layout::demote_page_headers(&p.markdown, &p.spans, height);
            p.markdown = trim_table_leading_prose(&p.markdown);
            p.markdown = merge_wrapped_md_tables(&p.markdown);
            if cfg.tables {
                let candidates = layout::caption_tables(&p.spans);
                if !candidates.is_empty() {
                    p.markdown = apply_caption_tables(&p.markdown, &candidates);
                }
                let above = layout::above_caption_tables(&p.spans);
                if !above.is_empty() {
                    p.markdown = apply_above_caption_tables(&p.markdown, &above);
                }
            }
        }
        if cfg.tables && cfg.json {
            let mut rich: Vec<Vec<Vec<Cell>>> = vector_tables
                .iter()
                .map(|t| {
                    t.rows
                        .iter()
                        .map(|row| {
                            row.iter()
                                .map(|cell| Cell {
                                    text: cell.text.clone(),
                                    colspan: cell.colspan,
                                    rowspan: cell.rowspan,
                                    span_ids: cell.span_ids.clone(),
                                })
                                .collect()
                        })
                        .collect()
                })
                .collect();
            rich.extend(table_data(&doc, index));
            rich = merge_table_data(rich);
            let markdown_tables = parse_markdown_tables(&p.markdown);
            p.tables = reconcile_tables(markdown_tables, rich);
        }
        if let Some(alt) = descriptions.get_mut(index) {
            p.figure_alt = std::mem::take(alt);
        }
        let empty = p.markdown.is_empty();
        let mut geom = if cfg.diagrams {
            crate::graph::vector(&doc, index, y1 as f64)
        } else {
            Geometry::default()
        };
        let mut scanned = false;
        if cfg.images || empty {
            match doc.extract_images(index) {
                Ok(mut images) => {
                    if empty
                        && (cfg.ocr == Ocr::Auto
                            || (cfg.ocr == Ocr::Never && cfg.diagrams && cfg.images))
                        && images.len() > 1
                    {
                        let composite =
                            crate::strips::compose(&doc, index, &images, width, height, y1);
                        match composite.and_then(|img| {
                            img.map(|(im, pos)| {
                                picture(im, cfg, cfg.ocr != Ocr::Never).map(|f| (f, pos))
                            })
                            .transpose()
                        }) {
                            Ok(Some((mut f, pos)))
                                if !f.text.is_empty() || !f.graphs.is_empty() =>
                            {
                                f.placement = Some(pos);
                                p.markdown = std::mem::take(&mut f.text);
                                p.source = if cfg.ocr == Ocr::Never {
                                    "image"
                                } else {
                                    "ocr"
                                };
                                scanned = true;
                                p.images.push(f);
                                images.clear();
                            }
                            Err(e) => report.warnings.push(format!(
                                "p.{num} strip composition failed, using individual images: {e}"
                            )),
                            _ => (),
                        }
                    }
                    for item in images {
                        if let Some(alt) = item
                            .marked_content_alt()
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                        {
                            if !p.figure_alt.iter().any(|v| v == alt) {
                                p.figure_alt.push(alt.into());
                            }
                        }
                        let pos = item.bbox().map(|b| {
                            [
                                b.x as f64,
                                (y1 - b.y - b.height) as f64,
                                (b.x + b.width) as f64,
                                (y1 - b.y) as f64,
                            ]
                        });
                        let full = empty
                            && pos.is_some_and(|[l, t, r, b]| {
                                (r - l) * (b - t) > width * height * 0.85
                            });
                        if !cfg.images && !full || item.width() < 15 || item.height() < 15 {
                            continue;
                        }
                        if cfg.ocr == Ocr::Never && !cfg.diagrams {
                            continue;
                        }
                        if u64::from(item.width()) * u64::from(item.height()) > 40_000_000 {
                            report.warnings.push(format!("p.{num} image exceeds 40 MP"));
                            continue;
                        }
                        let img = match item.to_dynamic_image() {
                            Ok(img) => opaque(img),
                            Err(e) => {
                                report.warnings.push(format!("p.{num} image: {e}"));
                                continue;
                            }
                        };
                        let img = composite_if_needed(&doc, index, &item, img);
                        if let Some([l, t, r, b]) = pos.filter(|_| {
                            cfg.diagrams && item.width().abs_diff(item.height()) < item.width() / 8
                        }) {
                            let matches = bitmap::icons(&img);
                            if matches.len() == 1 {
                                let mut n = matches.into_iter().next().unwrap();
                                let [x, y, u, v] = n.bbox.unwrap();
                                if u - x > 0.62 * img.width() as f64 {
                                    let sx = (r - l) / img.width() as f64;
                                    let sy = (b - t) / img.height() as f64;
                                    n.bbox = Some([l + sx * x, t + sy * y, l + sx * u, t + sy * v]);
                                    geom.nodes.push(n);
                                    continue;
                                }
                            }
                        }
                        let ocr = cfg.ocr == Ocr::Auto && (full || remaining > 0);
                        if !full && ocr {
                            remaining -= 1;
                        }
                        if cfg.ocr == Ocr::Auto
                            && !ocr
                            && !report
                                .warnings
                                .iter()
                                .any(|s| s == "image OCR limit reached")
                        {
                            report.warnings.push("image OCR limit reached".into());
                        }
                        if !ocr && !cfg.diagrams {
                            continue;
                        }
                        match picture(img, cfg, ocr) {
                            Ok(mut f) => {
                                if full && ocr && !f.text.is_empty() && !scanned {
                                    p.source = "ocr";
                                    p.markdown = std::mem::take(&mut f.text);
                                    scanned = true;
                                }
                                f.placement = pos;
                                if !f.text.is_empty()
                                    || !f.graphs.is_empty()
                                    || !f.ocr.is_empty()
                                    || !f.rules.is_empty()
                                {
                                    p.images.push(f);
                                }
                            }
                            Err(e) => report.warnings.push(format!("p.{num} image OCR: {e}")),
                        }
                    }
                }
                Err(e) => report.warnings.push(format!("p.{num} images: {e}")),
            }
        }
        if cfg.ocr == Ocr::Always
            || (empty
                && !scanned
                && cfg.ocr == Ocr::Auto
                && p.images.iter().all(|f| f.text.is_empty()))
        {
            match page_image(&doc, index).and_then(|im| picture(im, cfg, true)) {
                Ok(mut f) => {
                    if !f.text.is_empty() {
                        if !empty {
                            p.markdown.push_str("\n\n### ページ OCR（照合用）\n\n");
                        } else {
                            p.source = "ocr";
                        }
                        p.markdown.push_str(&std::mem::take(&mut f.text));
                    }
                    if !f.ocr.is_empty() || !f.graphs.is_empty() {
                        p.images.push(f);
                    }
                }
                Err(e) => report.warnings.push(format!("p.{num} page OCR: {e}")),
            }
        }
        if p.markdown.is_empty() {
            report.warnings.push(format!(
                "p.{num} no text layer; check images and OCR output"
            ));
        }
        if cfg.diagrams {
            // A vector service glyph is not a PDF image object. Match rendered
            // tiles only when their borders coincide with actual square paths.
            if cfg.images
                && !geom.lines.is_empty()
                && geom.nodes.len() < 500
                && x0 == 0.
                && y0 == 0.
                && doc.get_page_rotation(index).unwrap_or(0) == 0
            {
                let squares = geom
                    .nodes
                    .iter()
                    .filter_map(|n| n.bbox)
                    .filter(|[l, t, r, b]| {
                        (12.0..=120.0).contains(&(r - l)) && ((r - l) - (b - t)).abs() < 2.
                    })
                    .collect::<Vec<_>>();
                if !squares.is_empty() {
                    if let Ok(im) = page_image(&doc, index) {
                        let sx = width / im.width() as f64;
                        let sy = height / im.height() as f64;
                        for mut icon in bitmap::icons(&im) {
                            let [l, t, r, b] = icon.bbox.unwrap();
                            let projected = [l * sx, t * sy, r * sx, b * sy];
                            if let Some(square) = squares
                                .iter()
                                .find(|s| s.iter().zip(projected).all(|(v, x)| (v - x).abs() < 3.))
                            {
                                icon.bbox = Some(*square);
                                geom.nodes.push(icon);
                            }
                        }
                    }
                }
            }
            if cfg.json {
                p.rules = geom.rules.clone();
            }
            if let Some(g) = geom.recover("vector", &p.spans, 1.) {
                p.graphs.push(g);
            }
        }
        if !cfg.json {
            p.spans.clear();
        }
        report.pages.push(p);
    }
    if cfg.diagrams && cfg.range.is_none() {
        report.attachments(&doc);
    }
    Ok(())
}

pub fn read(path: &Path, cfg: &Config) -> Result<Report> {
    let mut report = Report {
        file: path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
        ..Default::default()
    };
    match Kind::of(path).ok_or("unknown input type")? {
        Kind::Pdf => {
            if let Some(extra) = &cfg.companion {
                if Kind::of(extra) != Some(Kind::Drawio) {
                    return Err(
                        "--with-drawio requires a .drawio, .drawio.xml or .drawio.svg file".into(),
                    );
                }
                let diagrams = drawio::parse(
                    &fs::read_to_string(extra).map_err(|e| format!("draw.io: {e}"))?,
                )?;
                report.companion = Some(Companion {
                    file: extra
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned(),
                    diagrams,
                });
            }
            pdf(path, cfg, &mut report)?;
        }
        Kind::Drawio => report.sheets(
            drawio::parse(&fs::read_to_string(path).map_err(|e| e.to_string())?)?,
            cfg,
        )?,
        Kind::Image => {
            let bytes = fs::read(path).map_err(|e| e.to_string())?;
            if cfg.diagrams {
                match drawio::embedded_png(&bytes)
                    .and_then(|v| v.map(|s| drawio::parse(&s)).transpose())
                {
                    Ok(Some(sheets)) => {
                        report.sheets(sheets, cfg)?;
                        return Ok(report);
                    }
                    Err(e) => report.warnings.push(format!("PNG metadata: {e}")),
                    _ => (),
                }
            }
            cfg.pages(1)?;
            let ocr = cfg.ocr != Ocr::Never;
            let f = picture(decode(&bytes)?, cfg, ocr)?;
            if f.text.is_empty() {
                report.warnings.push("no image text recognised".into());
            }
            report.page_count = 1;
            report.pages.push(Page {
                page: 1,
                source: if ocr { "ocr" } else { "image" },
                width: f.width as f64,
                height: f.height as f64,
                unit: "px",
                markdown: f.text,
                spans: f.ocr,
                graphs: f.graphs,
                rules: f.rules,
                ..Default::default()
            });
        }
    }
    Ok(report)
}
