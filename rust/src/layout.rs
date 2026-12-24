use roxmltree::Node;
use std::collections::HashMap;

#[derive(Debug)]
struct Span {
    x: f64,
    y: f64,
    right: f64,
    size: f64,
    bold: bool,
    mono: bool,
    text: String,
}
type Row = Vec<Span>;

fn number(node: Node<'_, '_>, key: &str) -> f64 {
    node.attribute(key)
        .and_then(|v| v.parse::<f64>().ok())
        .filter(|v| v.is_finite())
        .unwrap_or_default()
}
fn median(mut data: Vec<f64>) -> f64 {
    if data.is_empty() {
        return 0.;
    }
    let mid = (data.len() - 1) / 2;
    *data.select_nth_unstable_by(mid, f64::total_cmp).1
}
fn east_asian(c: char) -> bool {
    matches!(c,'\u{3000}'..='\u{30ff}'|'\u{3400}'..='\u{9fff}'|'\u{f900}'..='\u{faff}'|'\u{ff00}'..='\u{ffef}')
}
fn join(row: &[Span]) -> String {
    let mut out = String::new();
    for (i, s) in row.iter().enumerate() {
        if i > 0 {
            let prev = &row[i - 1];
            let space = (s.x - prev.right) / s.size.max(1.);
            let cjk = s.text.starts_with(east_asian) || prev.text.ends_with(east_asian);
            if space > 2. {
                out.push_str("    ");
            } else if space > 0.45 || (!cjk && space > 0.10) {
                out.push(' ');
            }
        }
        out.push_str(&s.text);
    }
    out
}
fn rows(mut spans: Row, base: f64) -> Vec<Row> {
    spans.sort_by(|a, b| a.y.total_cmp(&b.y));
    let mut result: Vec<Row> = Vec::new();
    for s in spans {
        if let Some(r) = result.last_mut() {
            if (s.y - r[0].y).abs() <= 0.42 * base {
                r.push(s);
                continue;
            }
        }
        result.push(vec![s]);
    }
    for row in &mut result {
        row.sort_by(|a, b| a.x.total_cmp(&b.x));
    }
    result
}
fn row_size(row: &[Span]) -> f64 {
    median(row.iter().map(|s| s.size).collect())
}

/// Determine gutters over the entire block, not just the first two lines.
fn gutters(rows: &[&[Span]], base: f64) -> Vec<f64> {
    let mut spans: Vec<_> = rows.iter().flat_map(|r| r.iter()).collect();
    spans.sort_by(|a, b| a.x.total_cmp(&b.x));
    let mut end = spans[0].right;
    let mut cuts = Vec::new();
    for s in spans {
        if s.x - end > base * 0.55 {
            cuts.push((s.x + end) / 2.);
        }
        end = end.max(s.right);
    }
    cuts
}
fn columns<'a>(row: &'a [Span], cuts: &[f64]) -> Vec<&'a [Span]> {
    let mut result = Vec::new();
    let mut rest = row;
    for &cut in cuts {
        let (cell, next) = rest.split_at(rest.partition_point(|s| s.x < cut));
        result.push(cell);
        rest = next;
    }
    result.push(rest);
    result
}
fn is_marker(s: &str) -> bool {
    matches!(s, "•" | "-" | "–" | "・" | "●" | "*" | "▪" | "◦")
        || (s.len() < 5
            && (s.ends_with('.') || s.ends_with(')'))
            && s.starts_with(|c: char| c.is_ascii_digit()))
}
fn structure(block: &[&[Span]], base: f64) -> Option<String> {
    if block.len() < 2 {
        return None;
    }
    let cuts = gutters(block, base);
    if cuts.is_empty() || cuts.len() > 30 {
        return None;
    }
    let grid: Vec<_> = block.iter().map(|r| columns(r, &cuts)).collect();
    let n = cuts.len() + 1;
    let mut prose = block.len() >= 4 && n <= 3;
    let mut aligned = true;
    for c in 0..n {
        let cells: Vec<_> = grid
            .iter()
            .map(|r| r[c])
            .filter(|s| !s.is_empty())
            .collect();
        if cells.is_empty() || cells.iter().all(|s| s.len() == 1 && is_marker(&s[0].text)) {
            return None;
        }
        let long = cells
            .iter()
            .filter(|s| {
                s.iter()
                    .map(|span| span.text.chars().filter(|c| c.is_alphabetic()).count())
                    .sum::<usize>()
                    >= 12
            })
            .count();
        prose &= long * 2 >= cells.len() && cells.len() >= 3;
        let range = |weight: f64| {
            let pos = |s: &&[Span]| s[0].x * (1. - weight) + s.last().unwrap().right * weight;
            let (low, high) = cells
                .iter()
                .map(pos)
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), v| {
                    (l.min(v), h.max(v))
                });
            high - low
        };
        // Headers may be centred even when the values are right aligned.
        aligned &= range(0.).min(range(1.)).min(range(0.5)) <= base * 1.6;
    }
    if prose {
        return Some(
            (0..n)
                .map(|c| {
                    grid.iter()
                        .filter(|r| !r[c].is_empty())
                        .map(|r| join(r[c]))
                        .collect::<Vec<_>>()
                        .join("\n")
                })
                .collect::<Vec<_>>()
                .join("\n\n"),
        );
    }
    if !aligned
        || grid
            .iter()
            .filter(|r| r.iter().filter(|s| !s.is_empty()).count() >= 2)
            .count()
            < 2
    {
        return None;
    }
    let mut result = Vec::new();
    for (i, row) in grid.iter().enumerate() {
        let cells: Vec<_> = row
            .iter()
            .map(|cell| join(cell).replace('\\', "\\\\").replace('|', "\\|"))
            .collect();
        result.push(format!("| {} |", cells.join(" | ")));
        if i == 0 {
            result.push(format!("|{}", " --- |".repeat(n)));
        }
    }
    Some(result.join("\n"))
}
fn separated(row: &[Span], base: f64) -> bool {
    row.windows(2).any(|p| p[1].x - p[0].right > base * 0.8)
}

// A caption spanning all columns destroys the gutter for the whole block.
// When this happens, look for a run of divided rows inside the block instead.
fn mixed_block(block: &[&[Span]], chunks: &mut Vec<String>, base: f64) {
    let mut start = 0;
    let mut i = 0;
    while i < block.len() {
        if !separated(block[i], base) {
            i += 1;
            continue;
        }
        let first = i;
        while i < block.len() && separated(block[i], base) {
            i += 1;
        }
        if let Some(s) = structure(&block[first..i], base) {
            if first > start {
                chunks.push(
                    block[start..first]
                        .iter()
                        .map(|r| join(r))
                        .collect::<Vec<_>>()
                        .join("\n"),
                );
            }
            chunks.push(s);
            start = i;
        }
    }
    if start < block.len() {
        chunks.push(
            block[start..]
                .iter()
                .map(|r| join(r))
                .collect::<Vec<_>>()
                .join("\n"),
        );
    }
}
fn flush(pending: &mut Vec<&[Span]>, chunks: &mut Vec<String>, base: f64) {
    if pending.is_empty() {
        return;
    }
    if pending.iter().all(|row| row.iter().all(|s| s.mono)) {
        let x = pending.iter().map(|r| r[0].x).fold(f64::INFINITY, f64::min);
        let code = pending
            .iter()
            .map(|r| {
                let indent = ((r[0].x - x) / (base * 0.6)).round().clamp(0., 128.) as usize;
                format!("{}{}", " ".repeat(indent), join(r))
            })
            .collect::<Vec<_>>()
            .join("\n");
        let fence = if code.contains("```") { "~~~~" } else { "```" };
        chunks.push(format!("{fence}\n{code}\n{fence}"));
    } else if let Some(s) = structure(pending, base) {
        chunks.push(s);
    } else {
        mixed_block(pending, chunks, base);
    }
    pending.clear();
}
fn render(spans: Row) -> String {
    let base = median(spans.iter().map(|s| s.size).collect()).max(1.);
    let rows = rows(spans, base);
    let mut chunks = Vec::new();
    let mut pending: Vec<&[Span]> = Vec::new();
    let mut prev = None;
    let mut last_mono = false;
    for row in &rows {
        let size = row_size(row);
        let mono = row.iter().all(|s| s.mono);
        let heading = !mono
            && row.len() <= 5
            && join(row).chars().count() <= 120
            && (size >= base * 1.25 || (size >= base * 1.08 && row.iter().all(|s| s.bold)));
        let y = row[0].y;
        let in_grid = separated(row, base) && pending.last().is_some_and(|r| separated(r, base));
        let gap = if in_grid { 3.0 } else { 2.05 };
        if heading || mono != last_mono || prev.is_some_and(|v: f64| y - v > base * gap) {
            flush(&mut pending, &mut chunks, base);
        }
        if heading {
            let level = if size >= base * 1.65 {
                "#"
            } else if size >= base * 1.32 {
                "##"
            } else {
                "###"
            };
            chunks.push(format!("{level} {}", join(row)));
        } else {
            pending.push(row);
        }
        prev = Some(y);
        last_mono = mono;
    }
    flush(&mut pending, &mut chunks, base);
    chunks.join("\n\n")
}

pub fn parse(xml: &str) -> Result<Vec<String>, String> {
    let xml = xml.replacen("<!DOCTYPE pdf2xml SYSTEM \"pdf2xml.dtd\">", "", 1);
    let doc = roxmltree::Document::parse(&xml).map_err(|e| format!("Poppler XML: {e}"))?;
    let mut fonts = HashMap::new();
    let mut pages = Vec::new();
    for page in doc
        .root_element()
        .children()
        .filter(|n| n.has_tag_name("page"))
    {
        let mut spans = Vec::new();
        for n in page.children().filter(Node::is_element) {
            if n.has_tag_name("fontspec") {
                let font = n.attribute("family").unwrap_or("").to_ascii_lowercase();
                fonts.insert(
                    n.attribute("id").unwrap_or(""),
                    (
                        number(n, "size"),
                        ["mono", "courier", "consolas"]
                            .iter()
                            .any(|s| font.contains(s)),
                        font.contains("bold"),
                    ),
                );
                continue;
            }
            if !n.has_tag_name("text") {
                continue;
            }
            let text: String = n
                .descendants()
                .filter(Node::is_text)
                .filter_map(|s| s.text())
                .collect();
            let text = text.trim();
            if text.is_empty() {
                continue;
            }
            let height = number(n, "height").abs();
            let (size, mono, bold) = fonts
                .get(n.attribute("font").unwrap_or(""))
                .copied()
                .unwrap_or((height, false, false));
            let x = number(n, "left");
            spans.push(Span {
                x,
                y: number(n, "top") + height * 0.5,
                right: x + number(n, "width"),
                size: size.abs().max(1.),
                bold: bold || n.children().any(|c| c.has_tag_name("b")),
                mono,
                text: text.to_string(),
            });
        }
        pages.push(render(spans));
    }
    if pages.is_empty() {
        return Err("Poppler produced no pages".into());
    }
    Ok(pages)
}
