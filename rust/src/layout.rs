use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct Span {
    pub x: f64,
    pub y: f64,
    pub right: f64,
    pub size: f64,
    pub bold: bool,
    pub mono: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<usize>,
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub confidence: Option<f32>,
}
type Row = Vec<Span>;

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
pub(crate) fn join(row: &[Span]) -> String {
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
            if (s.y - r[0].y).abs() <= 0.30 * base {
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
fn gutter_structure(block: &[&[Span]], base: f64) -> Option<String> {
    if block.len() < 2 {
        return None;
    }
    let cuts = gutters(block, base);
    if cuts.is_empty() || cuts.len() > 30 {
        return None;
    }
    let grid: Vec<_> = block.iter().map(|r| columns(r, &cuts)).collect();
    let n = cuts.len() + 1;
    let header_like = grid.first().is_some_and(|row| {
        let header_max_words = row
            .iter()
            .map(|cell| join(cell).split_whitespace().count())
            .max()
            .unwrap_or(0);
        let short_header = row.iter().all(|cell| {
            let text = join(cell);
            !text.trim().is_empty()
                && text.split_whitespace().count() <= 4
                && text.chars().count() <= 40
        });
        let longer_body = grid.iter().skip(1).any(|body_row| {
            body_row.iter().any(|cell| {
                join(cell).split_whitespace().count() >= header_max_words + 2
            })
        });
        short_header && longer_body
    });
    let mut prose = block.len() >= 4 && n <= 3 && !header_like;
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
    let texts: Vec<Vec<String>> = grid
        .iter()
        .map(|row| row.iter().map(|cell| join(cell)).collect())
        .collect();
    let row_ys: Vec<f64> = block
        .iter()
        .filter_map(|row| row.first().map(|span| span.y))
        .collect();
    let texts = if n >= 3 || header_like {
        merge_spatial_wrapped_rows(texts, row_ys, base)
    } else {
        texts
    };
    let mut result = Vec::new();
    for (i, row) in texts.iter().enumerate() {
        let cells: Vec<_> = row
            .iter()
            .map(|cell| cell.replace('\\', "\\\\").replace('|', "\\|"))
            .collect();
        result.push(format!("| {} |", cells.join(" | ")));
        if i == 0 {
            result.push(format!("|{}", " --- |".repeat(n)));
        }
    }
    Some(result.join("\n"))
}
fn is_table_caption(text: &str) -> bool {
    let text =
        text.trim_start_matches(|c: char| matches!(c, '*' | '_' | '#' | ' ') || c.is_whitespace());
    let Some(rest) = text
        .strip_prefix("Table")
        .or_else(|| text.strip_prefix("table"))
    else {
        return false;
    };
    let rest = rest.trim_start();
    rest.starts_with(':') || rest.chars().next().is_some_and(|c| c.is_ascii_digit())
}
pub fn has_table_caption(spans: &[Span]) -> bool {
    let base = median(spans.iter().map(|s| s.size).collect()).max(1.);
    let groups = rows(spans.to_vec(), base);
    groups.iter().any(|row| is_table_caption(&join(row)))
}
fn near_table_caption(block: &[&[Span]], captions: &[f64], base: f64) -> bool {
    let Some(first) = block.first().and_then(|r| r.first()) else {
        return false;
    };
    let Some(last) = block.last().and_then(|r| r.first()) else {
        return false;
    };
    let (top, bottom) = (first.y - base * 15., last.y + base * 15.);
    captions.iter().any(|&y| (top..=bottom).contains(&y))
}
fn split_cells<'a>(row: &'a [Span], base: f64) -> Vec<&'a [Span]> {
    if row.is_empty() {
        return Vec::new();
    }
    let mut cells = Vec::new();
    let mut start = 0;
    for i in 1..row.len() {
        if row[i].x - row[i - 1].right > base * 0.45 {
            cells.push(&row[start..i]);
            start = i;
        }
    }
    cells.push(&row[start..]);
    cells
}
fn row_segments(row: &[Span], base: f64) -> Vec<&[Span]> {
    let mut segments = Vec::new();
    let mut start = 0usize;
    for i in 1..row.len() {
        if row[i].x - row[i - 1].right > base * 3.0 {
            segments.push(&row[start..i]);
            start = i;
        }
    }
    if start < row.len() {
        segments.push(&row[start..]);
    }
    segments
}

fn cell_text(cell: &[&Span]) -> String {
    let copy: Vec<Span> = cell.iter().map(|s| (*s).clone()).collect();
    join(&copy)
}
fn spatial_row_looks_like_wrap(row: &[String], columns: usize, previous: &[String]) -> bool {
    let populated: Vec<&str> = row
        .iter()
        .map(|cell| cell.trim())
        .filter(|cell| !cell.is_empty())
        .collect();
    let previous_populated = previous
        .iter()
        .filter(|cell| !cell.trim().is_empty())
        .count();
    if populated.is_empty() {
        return false;
    }
    let fragment = |text: &&str| {
        let Some(first) = text.chars().find(|c| !c.is_whitespace()) else {
            return false;
        };
        first.is_lowercase()
            || (first.is_ascii_digit() && text.split_whitespace().count() == 1)
    };
    if populated.len() < columns {
        // A wrapped continuation can be partial (for example a lone numeric
        // suffix). Only attach it when the previous row was more complete and
        // the row itself consists of numeric/lowercase continuation fragments.
        return previous_populated > populated.len() && populated.iter().all(fragment);
    }
    populated.iter().all(fragment)
}

fn merge_spatial_wrapped_rows(
    mut rows: Vec<Vec<String>>,
    ys: Vec<f64>,
    base: f64,
) -> Vec<Vec<String>> {
    if rows.len() < 2 {
        return rows;
    }
    let columns = rows.first().map_or(0, Vec::len);
    let mut merged: Vec<Vec<String>> = Vec::new();
    let mut last_y: Vec<f64> = Vec::new();
    for (row, y) in rows.drain(..).zip(ys) {
        if let (Some(previous), Some(&py)) = (merged.last_mut(), last_y.last()) {
            if y - py < base * 1.35 {
                if row.iter().all(|cell| cell.trim().is_empty()) {
                    if let Some(last) = last_y.last_mut() {
                        *last = y;
                    }
                    continue;
                }
                if spatial_row_looks_like_wrap(&row, columns, previous) {
                    for (dst, src) in previous.iter_mut().zip(row) {
                        if !src.trim().is_empty() {
                            if !dst.is_empty() {
                                dst.push(' ');
                            }
                            dst.push_str(src.trim());
                        }
                    }
                    if let Some(last) = last_y.last_mut() {
                        *last = y;
                    }
                    continue;
                }
            }
        }
        merged.push(row);
        last_y.push(y);
    }
    merged
}

fn merge_wrapped_rows(mut rows: Vec<Vec<String>>, ys: Vec<f64>, base: f64) -> Vec<Vec<String>> {
    if rows.len() < 2 {
        return rows;
    }
    let mut merged: Vec<Vec<String>> = Vec::new();
    let mut last_y: Vec<f64> = Vec::new();
    for (row, y) in rows.drain(..).zip(ys) {
        if let (Some(previous), Some(&py)) = (merged.last_mut(), last_y.last()) {
            if y - py < base * 1.35 {
                for (dst, src) in previous.iter_mut().zip(row) {
                    if !src.trim().is_empty() {
                        if !dst.is_empty() {
                            dst.push(' ');
                        }
                        dst.push_str(src.trim());
                    }
                }
                if let Some(last) = last_y.last_mut() {
                    *last = y;
                }
                continue;
            }
        }
        merged.push(row);
        last_y.push(y);
    }
    merged
}

fn anchored_structure(block: &[&[Span]], base: f64, relaxed: bool, wide: bool) -> Option<String> {
    if block.len() < 2 {
        return None;
    }
    let rows: Vec<Vec<&[Span]>> = block.iter().map(|r| split_cells(r, base)).collect();
    let tol = base * 0.9;
    let cluster = |positions: &[(f64, usize)]| -> Vec<f64> {
        let mut values = positions.to_vec();
        values.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut clusters: Vec<(f64, Vec<usize>)> = Vec::new();
        let mut last = f64::NEG_INFINITY;
        for (x, ri) in values {
            if let Some((mean, members)) = clusters.last_mut() {
                if (x - last).abs() <= tol {
                    let n = members.len() as f64;
                    *mean = (*mean * n + x) / (n + 1.);
                    members.push(ri);
                    last = x;
                    continue;
                }
            }
            clusters.push((x, vec![ri]));
            last = x;
        }
        let mut anchors = Vec::new();
        for (x, mut members) in clusters {
            members.sort_unstable();
            members.dedup();
            if members.len() >= 2 {
                anchors.push(x);
            }
        }
        anchors
    };
    let mut starts = Vec::new();
    let mut centers = Vec::new();
    for (ri, row) in rows.iter().enumerate() {
        for cell in row {
            starts.push((cell[0].x, ri));
            let center = (cell[0].x + cell.last().unwrap().right) * 0.5;
            centers.push((center, ri));
        }
    }
    let start_anchors = cluster(&starts);
    let center_anchors = cluster(&centers);
    let max_cells = rows.iter().map(Vec::len).max().unwrap_or(0);
    // Rows with the widest cell count are the real data rows. Their cell
    // centres recover columns even when upper header rows use merged or
    // centred labels that do not share left edges with the data.
    let full_rows: Vec<usize> = rows
        .iter()
        .enumerate()
        .filter(|(_, row)| row.len() == max_cells)
        .map(|(i, _)| i)
        .collect();
    let full_anchors = if max_cells >= 3 && full_rows.len() >= 2 {
        let mut full_centers = Vec::new();
        for (order, &ri) in full_rows.iter().enumerate() {
            for cell in &rows[ri] {
                if cell.is_empty() {
                    continue;
                }
                let center = (cell[0].x + cell.last().unwrap().right) * 0.5;
                full_centers.push((center, order));
            }
        }
        cluster(&full_centers)
    } else {
        Vec::new()
    };
    // Only fall back to centre-based anchors when left edges failed to recover
    // the column count present in the widest row (centred headers/data).
    let use_full = full_anchors.len() == max_cells && max_cells <= 10 && (wide || max_cells <= 4);
    let use_centers = !use_full
        && start_anchors.len() < max_cells
        && center_anchors.len() >= max_cells
        && center_anchors.len() >= 2
        && (wide || center_anchors.len() <= 4)
        && center_anchors.len() <= 10;
    // Wide tables with mixed alignment (left-aligned labels, centred numbers)
    // can split under both start and centre clustering. Cluster the data rows
    // by start OR centre OR similar-width overlap when both simple methods fail.
    let hybrid_anchors = if !use_full
        && !use_centers
        && max_cells >= 5
        && max_cells <= 10
        && full_rows.len() >= 2
        && rows.first().is_some_and(|row| {
            row.iter().all(|cell| {
                let text = join(cell);
                text.split_whitespace().count() <= 5 && text.chars().count() <= 60
            })
        }) {
        let mut cells: Vec<(usize, f64, f64)> = Vec::new();
        for (order, &ri) in full_rows.iter().enumerate() {
            for cell in &rows[ri] {
                if cell.is_empty() {
                    continue;
                }
                cells.push((order, cell[0].x, cell.last().unwrap().right));
            }
        }
        let count = cells.len();
        let mut parent: Vec<usize> = (0..count).collect();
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
        for i in 0..count {
            for j in (i + 1)..count {
                if cells[i].0 == cells[j].0 {
                    continue;
                }
                let (_, al, ar) = cells[i];
                let (_, bl, br) = cells[j];
                let ac = (al + ar) * 0.5;
                let bc = (bl + br) * 0.5;
                let wa = ar - al;
                let wb = br - bl;
                let minw = wa.min(wb);
                let maxw = wa.max(wb);
                let overlap = ar.min(br) - al.max(bl);
                if (al - bl).abs() <= tol
                    || (ac - bc).abs() <= tol
                    || (minw > 0. && maxw > 0. && minw * 2. >= maxw && overlap >= minw * 0.5)
                {
                    union(&mut parent, i, j);
                }
            }
        }
        let mut groups: std::collections::HashMap<usize, (f64, usize, std::collections::BTreeSet<usize>)> =
            std::collections::HashMap::new();
        for i in 0..count {
            let root = find(&mut parent, i);
            let center = (cells[i].1 + cells[i].2) * 0.5;
            let entry = groups
                .entry(root)
                .or_insert((0., 0, std::collections::BTreeSet::new()));
            entry.0 += center;
            entry.1 += 1;
            entry.2.insert(cells[i].0);
        }
        let mut anchors: Vec<f64> = groups
            .into_values()
            .filter(|(_, _, member_rows)| member_rows.len() >= 2)
            .map(|(sum, count, _)| sum / count as f64)
            .collect();
        anchors.sort_by(f64::total_cmp);
        if anchors.len() == max_cells {
            anchors
        } else {
            Vec::new()
        }
    } else {
        Vec::new()
    };
    let use_hybrid = !hybrid_anchors.is_empty();
    let anchors = if use_full {
        full_anchors
    } else if use_centers {
        center_anchors
    } else if use_hybrid {
        hybrid_anchors
    } else {
        start_anchors
    };
    let use_centers = use_centers || use_full || use_hybrid;
    if anchors.len() < 2 || (!wide && anchors.len() > 4) || anchors.len() > 10 {
        return None;
    }
    let n = anchors.len();
    let min_spacing = anchors
        .windows(2)
        .map(|pair| pair[1] - pair[0])
        .fold(f64::INFINITY, f64::min)
        .max(base);
    let mut grid: Vec<Vec<Vec<&Span>>> = vec![vec![Vec::new(); n]; block.len()];
    for (ri, cells) in rows.iter().enumerate() {
        // Centered header cells can start far from left-aligned data columns.
        // Allow the first row (a short header) a wider nearest-anchor radius.
        let header_row = ri == 0
            && cells.iter().all(|cell| {
                let text = join(cell);
                !text.trim().is_empty()
                    && text.split_whitespace().count() <= 4
                    && text.chars().count() <= 60
            });
        let limit = if header_row {
            tol * (1.5f64).max(min_spacing * 0.5)
        } else {
            tol * 1.5
        };
        for cell in cells {
            let x = if use_centers {
                (cell[0].x + cell.last().unwrap().right) * 0.5
            } else {
                cell[0].x
            };
            let j = anchors
                .iter()
                .enumerate()
                .min_by(|a, b| (x - a.1).abs().total_cmp(&(x - b.1).abs()))?
                .0;
            if (x - anchors[j]).abs() <= limit {
                grid[ri][j].extend(cell.iter());
            }
        }
    }
    let texts: Vec<Vec<String>> = grid
        .iter()
        .map(|row| row.iter().map(|cell| cell_text(cell)).collect())
        .collect();
    let row_ys: Vec<f64> = block
        .iter()
        .filter_map(|r| r.first().map(|s| s.y))
        .collect();
    let texts = if n > 4 {
        texts
    } else {
        merge_wrapped_rows(texts, row_ys, base)
    };
    if n == 2 {
        let first_column_header = texts
            .first()
            .and_then(|row| row.first())
            .is_some_and(|text| !text.trim().is_empty());
        if !first_column_header || !(3..=8).contains(&texts.len()) {
            return None;
        }
    }
    let all: Vec<&str> = texts
        .iter()
        .flat_map(|row| row.iter().map(String::as_str))
        .filter(|s| !s.is_empty())
        .collect();
    if all.len() < 4 {
        return None;
    }
    let short = all
        .iter()
        .filter(|s| s.split_whitespace().count() <= 3)
        .count();
    if !relaxed && n != 2 && short * 2 < all.len() {
        return None;
    }
    let mut prose = !relaxed && n != 2 && block.len() >= 4 && n <= 3;
    for c in 0..n {
        let cells: Vec<&str> = texts
            .iter()
            .map(|r| r[c].as_str())
            .filter(|s| !s.is_empty())
            .collect();
        if cells.is_empty() || cells.iter().all(|s| is_marker(s)) {
            return None;
        }
        let long = cells
            .iter()
            .filter(|s| s.split_whitespace().count() >= 5)
            .count();
        prose &= long * 2 >= cells.len() && cells.len() >= 3;
    }
    if prose {
        return Some(
            (0..n)
                .map(|c| {
                    texts
                        .iter()
                        .map(|r| r[c].as_str())
                        .filter(|s| !s.is_empty())
                        .collect::<Vec<_>>()
                        .join("\n")
                })
                .collect::<Vec<_>>()
                .join("\n\n"),
        );
    }
    // A caption followed by ordinary prose can align into accidental columns.
    // Reject blocks whose populated cells are overwhelmingly long sentences
    // unless the first row is a short header row.
    let long_cells = all
        .iter()
        .filter(|s| s.split_whitespace().count() >= 5)
        .count();
    let short_first_row = texts.first().is_some_and(|row| {
        row.iter().all(|cell| {
            cell.trim().is_empty() || cell.split_whitespace().count() <= 4
        })
    });
    if relaxed && n <= 4 && block.len() >= 4 && !short_first_row && long_cells * 10 >= all.len() * 5
    {
        return None;
    }
    if texts
        .iter()
        .filter(|r| r.iter().filter(|s| !s.is_empty()).count() >= 2)
        .count()
        < 2
    {
        return None;
    }
    let mut result = Vec::new();
    for (i, row) in texts.iter().enumerate() {
        let cells: Vec<_> = row
            .iter()
            .map(|s| s.replace('\\', "\\\\").replace('|', "\\|"))
            .collect();
        result.push(format!("| {} |", cells.join(" | ")));
        if i == 0 {
            result.push(format!("|{}", " --- |".repeat(n)));
        }
    }
    Some(result.join("\n"))
}
fn sparse_header_structure(block: &[&[Span]], base: f64) -> Option<String> {
    if block.len() < 3 {
        return None;
    }
    let header = split_cells(block[0], base);
    if header.len() < 2 || header.iter().any(|c| c.is_empty()) {
        return None;
    }
    let mut rows: Vec<Vec<String>> = vec![header.iter().map(|c| join(c)).collect()];
    let x0 = header[0][0].x;
    for row in &block[1..] {
        let cells = split_cells(row, base);
        if cells.len() != 1 || (cells[0][0].x - x0).abs() > base * 2. {
            return None;
        }
        let text = join(cells[0]);
        if text.split_whitespace().count() > 3 {
            return None;
        }
        let mut line = vec![text];
        line.resize(header.len(), String::new());
        rows.push(line);
    }
    let mut result = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        let cells: Vec<_> = row
            .iter()
            .map(|s| s.replace('\\', "\\\\").replace('|', "\\|"))
            .collect();
        result.push(format!("| {} |", cells.join(" | ")));
        if i == 0 {
            result.push(format!("|{}", " --- |".repeat(header.len())));
        }
    }
    Some(result.join("\n"))
}
fn structure(block: &[&[Span]], base: f64, allow_anchored: bool) -> Option<String> {
    if let Some(result) = gutter_structure(block, base) {
        if allow_anchored && !result.contains("| --- |") {
            if let Some(table) = anchored_structure(block, base, false, false) {
                if table.contains("| --- |") {
                    return Some(table);
                }
            }
        }
        return Some(result);
    }
    if allow_anchored {
        anchored_structure(block, base, false, false)
            .or_else(|| sparse_header_structure(block, base))
    } else {
        None
    }
}
fn separated(row: &[Span], base: f64) -> bool {
    row.windows(2).any(|p| p[1].x - p[0].right > base * 0.8)
}

// A caption spanning all columns destroys the gutter for the whole block.
// When this happens, look for a run of divided rows inside the block instead.
fn mixed_block(block: &[&[Span]], chunks: &mut Vec<String>, base: f64, allow_anchored: bool) {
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
        if let Some(s) = structure(&block[first..i], base, allow_anchored) {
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
fn flush(pending: &mut Vec<&[Span]>, chunks: &mut Vec<String>, base: f64, allow_anchored: bool) {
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
    } else if let Some(s) = structure(pending, base, allow_anchored) {
        chunks.push(s);
    } else {
        mixed_block(pending, chunks, base, allow_anchored);
    }
    pending.clear();
}
fn numbered_heading(text: &str) -> bool {
    let text = text.trim_start();
    let mut chars = text.chars().peekable();
    let mut digits = 0;
    while chars.peek().is_some_and(|c| c.is_ascii_digit()) {
        chars.next();
        digits += 1;
    }
    if digits == 0 || digits > 3 {
        return false;
    }
    while chars.peek() == Some(&'.') {
        chars.next();
        let mut part = 0;
        while chars.peek().is_some_and(|c| c.is_ascii_digit()) {
            chars.next();
            part += 1;
        }
        if part == 0 {
            break;
        }
    }
    while chars.peek().is_some_and(|c| c.is_whitespace()) {
        chars.next();
    }
    chars.next().is_some_and(|c| c.is_alphabetic())
}
fn labelled_caption(text: &str) -> bool {
    let text =
        text.trim_start_matches(|c: char| matches!(c, '*' | '_' | '`' | '#') || c.is_whitespace());
    let lower = text.to_ascii_lowercase();
    for prefix in ["table", "figure", "fig.", "diagram", "chart"] {
        if lower.starts_with(prefix) {
            let rest = text[prefix.len()..].trim_start();
            let rest = rest.trim_start_matches(':').trim_start();
            if rest.chars().next().is_some_and(|c| c.is_ascii_digit())
                || (prefix == "table" && text[prefix.len()..].trim_start().starts_with(':'))
            {
                return true;
            }
        }
    }
    false
}
fn toc_entry(text: &str) -> bool {
    let text = text.trim_end();
    let digits = text
        .chars()
        .rev()
        .take_while(|c| c.is_ascii_digit())
        .count();
    digits > 0 && (text.contains("....") || text.contains('\u{2026}'))
}
fn only_emphasis(line: &str) -> bool {
    let mut rest = line.trim();
    if rest.is_empty() {
        return false;
    }
    while !rest.is_empty() {
        let delim = if rest.starts_with("***") {
            "***"
        } else if rest.starts_with("**") {
            "**"
        } else if rest.starts_with('*') {
            "*"
        } else {
            return false;
        };
        let body = &rest[delim.len()..];
        let Some(end) = body.find(delim) else {
            return false;
        };
        if body[..end].trim().is_empty() {
            return false;
        }
        rest = body[end + delim.len()..].trim_start();
    }
    true
}
fn unstyled(line: &str) -> String {
    line.replace("***", "")
        .replace("**", "")
        .replace('*', "")
        .trim()
        .to_owned()
}
fn wrapped_heading(previous: &str, next: &str) -> bool {
    if !previous.starts_with('#') || !next.starts_with('#') {
        return false;
    }
    let previous_level = previous.chars().take_while(|c| *c == '#').count();
    let next_level = next.chars().take_while(|c| *c == '#').count();
    if previous_level != next_level {
        return false;
    }
    let tail = previous.trim_end();
    let last = tail
        .split_whitespace()
        .last()
        .unwrap_or("")
        .trim_matches(|c: char| !c.is_alphabetic());
    let connector = matches!(
        last,
        "of" | "and" | "the" | "for" | "to" | "in" | "on" | "with" | "or" | "a" | "an"
    );
    let next_text = next.trim_start_matches('#').trim_start();
    if numbered_heading(next_text) {
        return false;
    }
    if connector && next_text.chars().next().is_some_and(|c| c.is_lowercase()) {
        return true;
    }
    let next_word = next_text
        .split_whitespace()
        .next()
        .unwrap_or("")
        .trim_matches(|c: char| !c.is_alphabetic())
        .to_ascii_lowercase();
    if matches!(
        next_word.as_str(),
        "of" | "and" | "the" | "for" | "to" | "in" | "on" | "with" | "or" | "a" | "an"
    ) {
        return true;
    }
    if tail.ends_with('.') {
        let number = tail
            .trim_end_matches('.')
            .split_whitespace()
            .last()
            .unwrap_or("");
        if !number.is_empty()
            && number.len() <= 4
            && number.chars().all(|c| c.is_ascii_alphanumeric())
            && next_text.chars().next().is_some_and(|c| c.is_uppercase())
        {
            return true;
        }
    }
    if !tail.ends_with('.') && tail.chars().count() < 100 {
        let last_word = tail.split_whitespace().last().unwrap_or("");
        if last_word.chars().next().is_some_and(|c| c.is_lowercase()) {
            return true;
        }
    }
    false
}
fn continuation_heading_line(heading: &str, next: &str) -> bool {
    if !heading.starts_with('#') {
        return false;
    }
    let next = next.trim();
    if next.is_empty()
        || next.starts_with('#')
        || next.starts_with('|')
        || next.starts_with("```")
        || next.starts_with("- ")
        || next.starts_with("* ")
    {
        return false;
    }
    let capitalized_fragment = dangling_emphasis(next)
        && next.chars().next().is_some_and(|c| c.is_uppercase())
        && next.trim_matches(|c: char| c == '*' || c == '_').chars().count() <= 60
        && !next
            .trim_matches(|c: char| c == '*' || c == '_')
            .ends_with(['.', '?', '!', ';']);
    if !next.chars().next().is_some_and(|c| c.is_lowercase()) && !capitalized_fragment {
        return false;
    }
    let heading = heading.trim_end();
    if heading.ends_with(['.', '?', '!', ':', ';']) {
        return false;
    }
    heading.chars().count() + next.chars().count() <= 160
}

fn dangling_emphasis(line: &str) -> bool {
    let text = line.trim_end();
    (text.ends_with("**") && text.matches("**").count() % 2 == 1)
        || (text.ends_with('*') && !text.ends_with("**") && text.matches('*').count() % 2 == 1)
}

fn join_immediate_heading_continuations(lines: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let mut j = i + 1;
        while j < lines.len() && lines[j].trim().is_empty() {
            j += 1;
        }
        let next = lines.get(j).map(String::as_str).unwrap_or("");
        if j < lines.len() && dangling_emphasis(next) && continuation_heading_line(&lines[i], next)
        {
            let mut line = lines[i].trim_end().to_owned();
            let continuation = next
                .trim()
                .trim_end_matches('*')
                .trim_end_matches('_')
                .trim();
            line.push(' ');
            line.push_str(continuation);
            out.push(line);
            i = j + 1;
        } else {
            out.push(lines[i].clone());
            i += 1;
        }
    }
    out
}

fn merge_ampersand_headings(lines: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut i = 0usize;
    while i < lines.len() {
        if lines[i].starts_with('#') {
            let mut j = i + 1;
            while j < lines.len() && lines[j].trim().is_empty() {
                j += 1;
            }
            if j < lines.len() && lines[j].trim() == "&" {
                let mut k = j + 1;
                while k < lines.len() && lines[k].trim().is_empty() {
                    k += 1;
                }
                if k < lines.len() && lines[k].starts_with('#') {
                    let level = lines[i].chars().take_while(|c| *c == '#').count();
                    let next_level = lines[k].chars().take_while(|c| *c == '#').count();
                    if level == next_level {
                        let left = lines[i].trim_start_matches('#').trim();
                        let right = lines[k].trim_start_matches('#').trim();
                        out.push(format!("{} {} & {}", "#".repeat(level), left, right));
                        i = k + 1;
                        continue;
                    }
                }
            }
        }
        out.push(lines[i].clone());
        i += 1;
    }
    out
}

pub(crate) fn merge_wrapped_headings(lines: Vec<String>) -> String {
    let lines = join_immediate_heading_continuations(lines);
    let mut out: Vec<String> = Vec::new();
    for line in lines {
        if line.starts_with('#') {
            if let Some(index) = out.iter().rposition(|s| !s.trim().is_empty()) {
                if out[index + 1..].iter().all(|s| s.trim().is_empty())
                    && wrapped_heading(&out[index], &line)
                {
                    out.truncate(index + 1);
                    out[index].push(' ');
                    out[index].push_str(line.trim_start_matches('#').trim_start());
                    continue;
                }
            }
        }
        out.push(line);
    }
    out.join("\n")
}
pub(crate) fn merge_lowercase_heading_continuations(lines: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in lines {
        if !line.starts_with('#')
            && !line.trim().is_empty()
            && line
                .trim_start()
                .chars()
                .next()
                .is_some_and(|c| c.is_lowercase())
        {
            if let Some(index) = out.iter().rposition(|s| !s.trim().is_empty()) {
                let tail = out[index]
                    .trim_start_matches('#')
                    .split_whitespace()
                    .last()
                    .unwrap_or("")
                    .trim_matches(|c: char| !c.is_alphabetic());
                let connector = matches!(
                    tail,
                    "of" | "and" | "the" | "for" | "to" | "in" | "on" | "with" | "or" | "a" | "an"
                );
                if out[index].starts_with('#')
                    && connector
                    && out[index + 1..].iter().all(|s| s.trim().is_empty())
                {
                    out.truncate(index + 1);
                    out[index].push(' ');
                    out[index].push_str(line.trim());
                    continue;
                }
            }
        }
        out.push(line);
    }
    out
}

fn column_heading_row(row: &[Span], base: f64) -> Option<Vec<String>> {
    if row.len() != 3
        || row.iter().any(|s| s.bold || s.mono)
        || row.windows(2).any(|p| p[1].x - p[0].right <= base * 1.5)
    {
        return None;
    }
    let size = row[0].size;
    if row.iter().any(|s| (s.size - size).abs() > size * 0.05) {
        return None;
    }
    let gaps: Vec<f64> = row.windows(2).map(|p| p[1].x - p[0].right).collect();
    let (low, high) = (
        gaps.iter().copied().fold(f64::INFINITY, f64::min),
        gaps.iter().copied().fold(0., f64::max),
    );
    if high - low > high * 0.25 {
        return None;
    }
    let mut texts = Vec::new();
    for span in row {
        let text = span.text.trim();
        if text.is_empty()
            || text.split_whitespace().count() > 6
            || !text.chars().any(|c| c.is_alphabetic())
            || text.chars().count() > 80
            || text.ends_with(['.', ';', ','])
            || labelled_caption(text)
            || toc_entry(text)
        {
            return None;
        }
        texts.push(text.to_owned());
    }
    Some(texts)
}

fn column_heading_is_table_header(groups: &[Vec<Span>], index: usize, base: f64) -> bool {
    let Some(row) = groups.get(index) else {
        return false;
    };
    if row_size(row) > base * 1.25 {
        return false;
    }
    let cells = split_cells(row, base);
    if cells.len() != 3 {
        return false;
    }
    let anchors = [cells[0][0].x, cells[1][0].x, cells[2][0].x];
    let mut previous_y = row[0].y;
    let mut aligned_rows = 0;
    let mut saw_left_label = false;
    for next in groups.iter().skip(index + 1).take(12) {
        let gap = next[0].y - previous_y;
        if gap > base * 10. {
            break;
        }
        previous_y = next[0].y;
        let next_cells = split_cells(next, base);
        if next_cells.is_empty() {
            continue;
        }
        if next_cells
            .iter()
            .any(|cell| cell[0].x < anchors[0] - base * 1.5)
        {
            saw_left_label = true;
        }
        let spacing = (anchors[1] - anchors[0])
            .min(anchors[2] - anchors[1])
            .max(base);
        let mut aligned_columns = std::collections::BTreeSet::new();
        for cell in &next_cells {
            if let Some((column, anchor)) = anchors.iter().enumerate().min_by(|(_, a), (_, b)| {
                (cell[0].x - **a)
                    .abs()
                    .partial_cmp(&(cell[0].x - **b).abs())
                    .unwrap_or(std::cmp::Ordering::Equal)
            }) {
                if (cell[0].x - *anchor).abs() <= spacing * 0.45 {
                    aligned_columns.insert(column);
                }
            }
        }
        let aligned = aligned_columns.len();
        if aligned >= 2 {
            aligned_rows += 1;
            if saw_left_label && aligned_rows >= 2 {
                return true;
            }
        }
    }
    false
}

fn heading_fragment(text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.ends_with([',', ';', '-', '–', '—']) {
        return true;
    }
    let words: Vec<String> = trimmed
        .split_whitespace()
        .map(|word| {
            word.chars()
                .filter(|c| c.is_alphanumeric())
                .flat_map(char::to_lowercase)
                .collect::<String>()
        })
        .filter(|word| !word.is_empty())
        .collect();
    if words.len() == 1
        && matches!(
            words[0].as_str(),
            "a" | "an"
                | "the"
                | "this"
                | "that"
                | "these"
                | "those"
                | "it"
                | "they"
                | "we"
                | "you"
                | "there"
                | "here"
                | "in"
                | "on"
                | "for"
                | "as"
                | "when"
                | "while"
                | "although"
                | "because"
                | "however"
                | "therefore"
        )
    {
        return true;
    }
    let numeral = trimmed.trim_end_matches(['.', ' ', ':']);
    !numeral.is_empty()
        && numeral.len() <= 5
        && numeral
            .chars()
            .all(|c| matches!(c, 'I' | 'V' | 'X' | 'L' | 'C' | 'D' | 'M'))
        && trimmed.ends_with('.')
}

fn column_heading_is_prose(groups: &[Vec<Span>], index: usize, base: f64) -> bool {
    let Some(row) = groups.get(index) else {
        return false;
    };
    let cells = split_cells(row, base);
    if cells.len() != 3 {
        return false;
    }
    let anchors: Vec<f64> = cells.iter().map(|cell| cell[0].x).collect();
    let spacing = anchors
        .windows(2)
        .map(|pair| pair[1] - pair[0])
        .fold(f64::INFINITY, f64::min)
        .max(base);
    let tolerance = (spacing * 0.12).min(base * 0.9);
    let mut aligned_rows = 0;
    for next in groups.iter().skip(index + 1).take(12) {
        let next_cells = split_cells(next, base);
        if next_cells.is_empty() {
            continue;
        }
        let matched: Vec<&&[Span]> = next_cells
            .iter()
            .filter(|cell| {
                anchors
                    .iter()
                    .any(|anchor| (cell[0].x - *anchor).abs() <= tolerance)
            })
            .collect();
        let prose_cells = matched
            .iter()
            .filter(|cell| {
                let text = join(cell).trim().to_owned();
                let starts_lower = text
                    .chars()
                    .find(|c| c.is_alphabetic())
                    .is_some_and(|c| c.is_lowercase());
                starts_lower || text.ends_with(['.', '!', '?'])
            })
            .count();
        if prose_cells >= 2 {
            return true;
        }
        if matched.len() >= 2 {
            aligned_rows += 1;
            if aligned_rows >= 3 {
                return true;
            }
        }
    }
    false
}

pub(crate) fn column_heading_with_continuations(
    groups: &[Vec<Span>],
    index: usize,
    base: f64,
) -> Option<Vec<String>> {
    if column_heading_is_prose(groups, index, base) {
        return None;
    }
    let row = groups.get(index)?;
    let mut labels = column_heading_row(row, base)?;
    let cells = split_cells(row, base);
    if cells.len() != labels.len() {
        return None;
    }
    let anchors: Vec<f64> = cells.iter().map(|cell| cell[0].x).collect();
    let spacing = anchors
        .windows(2)
        .map(|pair| pair[1] - pair[0])
        .fold(f64::INFINITY, f64::min)
        .max(base);
    let size = row[0].size;
    for next in groups.iter().skip(index + 1).take(2) {
        let next_size = row_size(next);
        if (next_size - size).abs() > size * 0.1 {
            break;
        }
        let next_cells = split_cells(next, base);
        if next_cells.len() < 2 {
            break;
        }
        let mut additions = vec![String::new(); labels.len()];
        for cell in next_cells {
            let text = join(&cell);
            let Some((column, anchor)) = anchors.iter().enumerate().min_by(|(_, a), (_, b)| {
                (cell[0].x - **a)
                    .abs()
                    .partial_cmp(&(cell[0].x - **b).abs())
                    .unwrap_or(std::cmp::Ordering::Equal)
            }) else {
                continue;
            };
            if (cell[0].x - *anchor).abs() > spacing * 0.45
                || text.split_whitespace().count() > 4
                || text.chars().count() > 60
                || text.ends_with(['.', ';', ',', ':'])
            {
                continue;
            }
            additions[column] = text;
        }
        for (label, addition) in labels.iter_mut().zip(additions) {
            if !addition.is_empty() {
                label.push(' ');
                label.push_str(&addition);
            }
        }
    }
    Some(labels)
}

fn date_only_heading(text: &str) -> bool {
    let trimmed = text.trim().trim_matches(['*', '_', '`']);
    let words: Vec<&str> = trimmed.split_whitespace().collect();
    if !(2..=3).contains(&words.len()) {
        return false;
    }
    let month = matches!(
        words[0].trim_end_matches(',').to_ascii_lowercase().as_str(),
        "january"
            | "february"
            | "march"
            | "april"
            | "may"
            | "june"
            | "july"
            | "august"
            | "september"
            | "october"
            | "november"
            | "december"
    );
    if !month {
        return false;
    }
    let year = words
        .last()
        .map(|word| word.trim_matches(|c: char| !c.is_ascii_digit()))
        .filter(|word| word.len() == 4 && word.chars().all(|c| c.is_ascii_digit()));
    year.is_some()
}

fn heading_level(row: &[Span], base: f64) -> Option<u8> {
    let size = row_size(row);
    let mono = row.iter().all(|s| s.mono);
    let bold = row.iter().all(|s| s.bold);
    let text = join(row);
    let page_number = !text.is_empty()
        && text
            .chars()
            .all(|c| c.is_ascii_digit() || c.is_whitespace());
    if labelled_caption(&text) || toc_entry(&text) || page_number || date_only_heading(&text) {
        return None;
    }
    let numbered = numbered_heading(&text) && size >= base * 1.05;
    let first_word = text
        .split_whitespace()
        .next()
        .unwrap_or("")
        .trim_matches(|c: char| !c.is_alphabetic())
        .to_ascii_lowercase();
    let title_like = base >= 8.
        && size >= base * 1.18
        && text.chars().count() <= 80
        && text.split_whitespace().count() <= 10
        && text.chars().any(|c| c.is_lowercase())
        && text.chars().any(|c| c.is_alphabetic())
        && !text.contains(['(', ')', ',', ';', ':'])
        && !matches!(
            first_word.as_str(),
            "the" | "a" | "an" | "this" | "these" | "those" | "it" | "they" | "we" | "if"
        )
        && !text.chars().next().is_some_and(|c| c.is_ascii_digit())
        && !text.ends_with(['.', ';', ',', ':', '!', '?']);
    if mono
        || row.len() > 12
        || text.chars().count() > 120
        || (size < base * 1.25 && !(size >= base * 0.98 && bold) && !numbered && !title_like)
    {
        return None;
    }
    Some(if size >= base * 1.65 {
        1
    } else if size >= base * 1.32 {
        2
    } else {
        3
    })
}

pub(crate) fn plain(s: &str) -> String {
    s.chars()
        .filter(|c| !matches!(c, '*' | '_' | '`') && !c.is_whitespace())
        .collect()
}

fn append_heading_run(
    headings: &mut Vec<(String, String)>,
    run: &[&Span],
    nonbold_size: f64,
    base: f64,
) {
    if run.is_empty() {
        return;
    }
    let copy: Vec<Span> = run.iter().map(|s| (*s).clone()).collect();
    let title = join(&copy);
    let numbered = numbered_heading(&title) && run.iter().any(|s| s.size >= base * 0.98);
    if nonbold_size > 0. && run.iter().any(|s| s.size < nonbold_size * 1.08) && !numbered {
        return;
    }
    let key = plain(&title);
    let page_number = !title.is_empty()
        && title
            .chars()
            .all(|c| c.is_ascii_digit() || c.is_whitespace());
    if !labelled_caption(&title)
        && !toc_entry(&title)
        && !page_number
        && key.len() >= 2
        && title.chars().count() <= 120
        && !headings.iter().any(|(k, _)| *k == key)
    {
        headings.push((key, title));
    }
}

fn lift_table_title(markdown: &str, headings: &[(String, String)]) -> String {
    let lines: Vec<&str> = markdown.lines().collect();
    let Some(start) = lines.iter().position(|line| !line.trim().is_empty()) else {
        return markdown.to_owned();
    };
    if start + 2 >= lines.len()
        || !lines[start].trim_start().starts_with('|')
        || !lines[start + 1].contains("---")
    {
        return markdown.to_owned();
    }
    let key: String = lines[start]
        .trim()
        .trim_matches('|')
        .split('|')
        .map(plain)
        .collect();
    let Some((_, title)) = headings.iter().find(|(k, _)| *k == key) else {
        return markdown.to_owned();
    };
    let separator = lines[start + 1].to_owned();
    let mut out: Vec<String> = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        if i == start {
            out.push(format!("# {title}"));
            out.push(String::new());
        } else if i == start + 1 {
            continue;
        } else if i == start + 2 {
            out.push((*line).to_owned());
            out.push(separator.clone());
        } else {
            out.push((*line).to_owned());
        }
    }
    out.join("\n")
}

fn toc_page_number(text: &str) -> bool {
    let Some(last) = text.split_whitespace().last() else {
        return false;
    };
    let last = last.trim_matches(|c: char| !c.is_alphanumeric());
    !last.is_empty()
        && (last.chars().all(|c| c.is_ascii_digit())
            || (last.len() <= 5
                && last.chars().all(|c| {
                    matches!(
                        c.to_ascii_lowercase(),
                        'i' | 'v' | 'x' | 'l' | 'c' | 'd' | 'm'
                    )
                })))
}

fn trailing_page_number(text: &str) -> bool {
    let text = text.trim_end();
    let digits = text
        .chars()
        .rev()
        .take_while(|c| c.is_ascii_digit())
        .count();
    if !(1..=4).contains(&digits) || digits == text.len() {
        return false;
    }
    let before = text[..text.len() - digits].trim_end();
    before.ends_with('.') || before.ends_with('…')
}

fn sanitize_existing_headings(markdown: &str) -> String {
    let mut in_toc = false;
    markdown
        .split('\n')
        .map(|line| {
            let trimmed = line.trim_start();
            if !trimmed.starts_with('#') {
                return line.to_owned();
            }
            let title = trimmed.trim_start_matches('#').trim_start();
            if plain(title) == plain("Table of Contents") {
                in_toc = true;
                return line.to_owned();
            }
            let page_number = !title.is_empty()
                && title
                    .chars()
                    .all(|c| c.is_ascii_digit() || c.is_whitespace());
            let starts_lower = title
                .chars()
                .find(|c| c.is_alphabetic())
                .is_some_and(|c| c.is_lowercase());
            if labelled_caption(title)
                || toc_entry(title)
                || page_number
                || date_only_heading(title)
                || starts_lower
                || heading_fragment(title)
                || (in_toc && trailing_page_number(title))
            {
                title.to_owned()
            } else {
                line.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn add_toc_heading(markdown: &str) -> String {
    let mut lines: Vec<String> = markdown.split('\n').map(str::to_owned).collect();
    let has_toc = lines
        .iter()
        .any(|line| line.starts_with('#') && plain(line) == plain("Table of Contents"));
    if !has_toc {
        for line in &mut lines {
            if !line.starts_with('#')
                && (line.contains("**Table of Contents**") || line.trim() == "Table of Contents")
            {
                *line = "# Table of Contents".into();
                break;
            }
        }
    }
    lines.join("\n")
}

#[derive(Clone)]
struct HeadingFragment {
    text: String,
    key: String,
    x: f64,
    y: f64,
    size: f64,
}

fn split_fragment_headings(markdown: &str, groups: &[Vec<Span>], base: f64) -> String {
    let mut fragments = Vec::new();
    for row in groups {
        let Some(first) = row.first() else {
            continue;
        };
        if first.size < base * 1.25 {
            continue;
        }
        let largest = row.iter().map(|s| s.size).fold(0., f64::max);
        let end = row
            .iter()
            .position(|span| span.size < largest * 0.84)
            .unwrap_or(row.len());
        let text = join(&row[..end.max(1)]);
        let key = plain(&text);
        if key.is_empty()
            || text.split_whitespace().count() > 3
            || text.chars().count() > 60
            || text.ends_with(['.', ';', ',', ':'])
        {
            continue;
        }
        fragments.push(HeadingFragment {
            text,
            key,
            x: first.x,
            y: first.y,
            size: first.size,
        });
    }
    let mut lines: Vec<String> = markdown.split('\n').map(str::to_owned).collect();
    let mut parts: Vec<Option<(HeadingFragment, String)>> = vec![None; lines.len()];
    for (index, line) in lines.iter().enumerate() {
        let trimmed = line.trim_start();
        if !trimmed.starts_with('#') {
            continue;
        }
        let title = trimmed.trim_start_matches('#').trim_start();
        let title_key = plain(title);
        let Some(fragment) = fragments
            .iter()
            .filter(|fragment| title_key.starts_with(&fragment.key))
            .max_by_key(|fragment| fragment.key.len())
            .cloned()
        else {
            continue;
        };
        if title_key.len() <= fragment.key.len() {
            continue;
        }
        let mut seen = 0usize;
        let mut split = None;
        for (offset, c) in title.char_indices() {
            if c.is_alphanumeric() {
                seen += 1;
            }
            if seen >= fragment.key.chars().count() {
                split = Some(title[offset + c.len_utf8()..].trim_start().to_owned());
                break;
            }
        }
        let Some(rest) = split else {
            continue;
        };
        if rest.split_whitespace().count() < 2 {
            continue;
        }
        parts[index] = Some((fragment, rest));
    }

    let mut split_indices: Vec<usize> = parts
        .iter()
        .enumerate()
        .filter_map(|(index, part)| part.as_ref().map(|_| index))
        .collect();
    split_indices.sort_by(|a, b| {
        parts[*a]
            .as_ref()
            .unwrap()
            .0
            .y
            .partial_cmp(&parts[*b].as_ref().unwrap().0.y)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let mut groups_of_parts: Vec<Vec<usize>> = Vec::new();
    for index in split_indices {
        let fragment = &parts[index].as_ref().unwrap().0;
        if let Some(group) = groups_of_parts.last_mut() {
            let previous = &parts[*group.last().unwrap()].as_ref().unwrap().0;
            if (fragment.x - previous.x).abs() <= base * 2.
                && (fragment.size - previous.size).abs() <= previous.size * 0.1
                && fragment.y - previous.y <= previous.size * 1.6
            {
                group.push(index);
                continue;
            }
        }
        groups_of_parts.push(vec![index]);
    }
    let mut replacements: std::collections::BTreeMap<usize, (bool, String, String)> =
        std::collections::BTreeMap::new();
    for group in groups_of_parts {
        if group.len() < 2 {
            continue;
        }
        let combined = group
            .iter()
            .map(|index| parts[*index].as_ref().unwrap().0.text.clone())
            .collect::<Vec<_>>()
            .join(" ");
        for (position, index) in group.into_iter().enumerate() {
            let rest = parts[index].as_ref().unwrap().1.clone();
            replacements.insert(index, (position == 0, combined.clone(), rest));
        }
    }
    if replacements.is_empty() {
        return markdown.to_owned();
    }
    let mut out = Vec::new();
    for (index, line) in lines.drain(..).enumerate() {
        if let Some((first, title, rest)) = replacements.get(&index) {
            if *first {
                out.push(format!("# {title}"));
            }
            if !rest.is_empty() {
                out.push(String::new());
                out.push(rest.clone());
            }
        } else {
            out.push(line);
        }
    }
    out.join("\n")
}

pub fn promote_pair_chart_headings(markdown: &str, spans: &[Span]) -> String {
    let base = median(spans.iter().map(|s| s.size).collect()).max(1.);
    let groups = rows(spans.to_vec(), base);
    let mut pairs = Vec::new();
    for (index, top_row) in groups.iter().enumerate() {
        let top_size = row_size(top_row);
        if top_row.iter().any(|span| span.bold) || top_size < base * 0.9 || top_size > base * 3. {
            continue;
        }
        let top = split_cells(top_row, base);
        if top.len() != 2 {
            continue;
        }
        let spacing = top[1][0].x - top[0][0].x;
        if spacing <= base * 3. {
            continue;
        }
        let mut valid_title = true;
        for column in 0..2 {
            let title = join(&top[column]);
            if title.split_whitespace().count() < 4
                || !title.chars().next().is_some_and(|c| c.is_uppercase())
            {
                valid_title = false;
                break;
            }
        }
        if !valid_title {
            continue;
        }
        for next in groups.iter().skip(index + 1).take(4) {
            let mut valid = true;
            let mut continuations = [String::new(), String::new()];
            for column in 0..2 {
                let anchor = top[column][0].x;
                let rest_spans: Vec<&Span> = next
                    .iter()
                    .filter(|span| (span.x - anchor).abs() <= spacing * 0.45)
                    .filter(|span| {
                        (span.size - top[column][0].size).abs() <= top[column][0].size * 0.15
                    })
                    .collect();
                if rest_spans.is_empty() {
                    valid = false;
                    break;
                }
                let rest = rest_spans
                    .iter()
                    .map(|span| span.text.trim())
                    .collect::<Vec<_>>()
                    .join(" ");
                if rest.split_whitespace().count() > 2 {
                    valid = false;
                    break;
                }
                continuations[column] = rest;
            }
            if valid {
                for column in 0..2 {
                    pairs.push((plain(&join(&top[column])), plain(&continuations[column])));
                }
                break;
            }
        }
    }
    if pairs.is_empty() {
        return markdown.to_owned();
    }
    let lines: Vec<String> = markdown.split('\n').map(str::to_owned).collect();
    let mut used = std::collections::BTreeSet::new();
    let mut replacements: std::collections::BTreeMap<usize, (Option<String>, bool)> =
        std::collections::BTreeMap::new();
    for (first_key, continuation_key) in pairs {
        let Some(first) = lines
            .iter()
            .enumerate()
            .position(|(index, line)| !used.contains(&index) && plain(line) == first_key)
        else {
            continue;
        };
        let next = (first + 1..lines.len()).find(|index| {
            let key = plain(&lines[*index]);
            !used.contains(index)
                && !key.is_empty()
                && key.starts_with(&continuation_key)
                && key.len() <= continuation_key.len() + 2
        });
        let Some(next) = next else {
            continue;
        };
        let title = format!(
            "# {} {}",
            lines[first].trim_start_matches('#').trim(),
            lines[next].trim_start_matches('#').trim()
        );
        used.insert(first);
        used.insert(next);
        replacements.insert(first, (Some(title), false));
        replacements.insert(next, (None, true));
    }
    if replacements.is_empty() {
        return markdown.to_owned();
    }
    let mut out = Vec::new();
    for (index, line) in lines.into_iter().enumerate() {
        if let Some((title, drop)) = replacements.get(&index) {
            if !*drop {
                if let Some(title) = title {
                    out.push(title.clone());
                }
            }
        } else {
            out.push(line);
        }
    }
    out.join("\n")
}

fn small_bold_heading_run(row: &[Span], base: f64) -> Option<(f64, f64, String, f64)> {
    let mut indices: Vec<usize> = row
        .iter()
        .enumerate()
        .filter(|(_, span)| {
            span.bold
                && !span.mono
                && !span.text.trim().is_empty()
                && span.size >= base * 0.65
                && span.size <= base * 1.12
        })
        .map(|(i, _)| i)
        .collect();
    if indices.is_empty() {
        return None;
    }
    // Split bold spans into horizontally separated runs; only a single run is
    // treated as a heading candidate so table headers and columns are skipped.
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for index in indices.drain(..) {
        if let Some(group) = groups.last_mut() {
            let previous = &row[*group.last().unwrap()];
            let current = &row[index];
            if current.x - previous.right <= base * 0.9
                && (current.size - previous.size).abs() <= previous.size * 0.12
            {
                group.push(index);
                continue;
            }
        }
        groups.push(vec![index]);
    }
    if groups.len() != 1 {
        return None;
    }
    let run = &groups[0];
    let x0 = row[*run.first().unwrap()].x;
    let x1 = row[*run.last().unwrap()].right;
    let size = row[*run.first().unwrap()].size;
    let text = join(&run.iter().map(|&i| row[i].clone()).collect::<Vec<_>>());
    if text.trim().is_empty() {
        return None;
    }
    // Reject inline bold lead-ins followed by normal text in the same column.
    let same_column_nonbold = row.iter().enumerate().any(|(i, span)| {
        !run.contains(&i)
            && !span.bold
            && !span.text.trim().is_empty()
            && span.right >= x0 - base * 0.8
            && span.x <= x1 + base * 0.8
    });
    if same_column_nonbold {
        return None;
    }
    Some((x0, x1, text, size))
}

fn small_bold_headings(
    groups: &[Vec<Span>],
    base: f64,
    table_keys: &std::collections::HashSet<String>,
) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < groups.len() {
        let Some((x0, _x1, first_text, size)) = small_bold_heading_run(&groups[i], base) else {
            i += 1;
            continue;
        };
        let mut parts = vec![first_text];
        let bold_y = |row: &[Span]| {
            row.iter()
                .filter(|span| span.bold && !span.text.trim().is_empty())
                .map(|span| span.y)
                .fold(f64::INFINITY, f64::min)
        };
        let mut last_y = bold_y(&groups[i]);
        let mut j = i + 1;
        while j < groups.len() {
            let next_y = bold_y(&groups[j]);
            if next_y - last_y > size * 1.8 {
                break;
            }
            let Some((next_x0, _next_x1, next_text, next_size)) =
                small_bold_heading_run(&groups[j], base)
            else {
                break;
            };
            if (next_x0 - x0).abs() > base * 1.2
                || (next_size - size).abs() > size * 0.12
            {
                break;
            }
            parts.push(next_text);
            last_y = next_y;
            j += 1;
        }
        let title = parts.join(" ");
        let key = plain(&title);
        let mut right_clusters = 0usize;
        let mut last_right = f64::NEG_INFINITY;
        for span in groups[i]
            .iter()
            .filter(|span| !span.bold && !span.text.trim().is_empty() && span.x > _x1 + base)
            .collect::<Vec<_>>()
        {
            if span.x - last_right > base * 1.5 {
                right_clusters += 1;
            }
            last_right = last_right.max(span.right);
        }
        let mut saw_body = false;
        let mut next_bold_label = false;
        let mut previous_bold_label = false;
        for previous in groups[..i].iter().rev().take(20) {
            if let Some((previous_x0, _previous_x1, _previous_text, _previous_size)) =
                small_bold_heading_run(previous, base)
            {
                if (previous_x0 - x0).abs() <= base * 1.2 {
                    previous_bold_label = true;
                    break;
                }
            }
            if previous.iter().any(|span| {
                !span.bold
                    && !span.text.trim().is_empty()
                    && (span.x - x0).abs() <= base * 1.2
            }) {
                break;
            }
        }
        for next in groups.iter().skip(j).take(20) {
            if let Some((next_x0, _next_x1, _next_text, _next_size)) =
                small_bold_heading_run(next, base)
            {
                if (next_x0 - x0).abs() <= base * 1.2 {
                    next_bold_label = true;
                    break;
                }
            }
            if next.iter().any(|span| {
                !span.bold
                    && !span.text.trim().is_empty()
                    && (span.x - x0).abs() <= base * 1.2
            }) {
                saw_body = true;
                break;
            }
        }
        let valid = title.chars().count() <= 100
            && title.split_whitespace().count() <= 12
            && title.chars().filter(|c| c.is_alphabetic()).count() >= 3
            && title
                .chars()
                .find(|c| c.is_alphabetic())
                .is_some_and(|c| !c.is_lowercase())
            && !title.contains([',', ';', ':'])
            && !title.ends_with(['.', '!', '?'])
            && !labelled_caption(&title)
            && !toc_entry(&title)
            && !heading_fragment(&title)
            && !key.is_empty()
            && !table_keys.contains(&key)
            && right_clusters < 2
            && saw_body
            && !next_bold_label
            && !previous_bold_label;
        if valid && !out.iter().any(|(k, _): &(String, String)| *k == key) {
            out.push((key, title));
        }
        i = j.max(i + 1);
    }
    out
}

fn promote_multiline_headings(markdown: &str, headings: &[(String, String)]) -> String {
    let lines: Vec<&str> = markdown.split('\n').collect();
    let mut out: Vec<String> = Vec::new();
    let mut i = 0usize;
    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim_start();
        if !trimmed.starts_with('#') && !line.trim().is_empty() {
            let line_key = plain(line);
            if line_key.chars().count() >= 10 {
                if let Some((key, title)) = headings
                    .iter()
                    .find(|(key, _)| key.len() > line_key.len() && key.starts_with(&line_key))
                {
                    let mut combined = line_key.clone();
                    let mut j = i + 1;
                    while j < lines.len() && combined.chars().count() < key.chars().count() {
                        if lines[j].trim().is_empty() {
                            j += 1;
                            continue;
                        }
                        let next_key = plain(lines[j]);
                        if next_key.is_empty() {
                            break;
                        }
                        combined.push_str(&next_key);
                        j += 1;
                    }
                    if combined == *key {
                        out.push(format!("# {title}"));
                        i = j;
                        continue;
                    }
                }
            }
        }
        out.push(line.to_owned());
        i += 1;
    }
    out.join("\n")
}

fn short_heading_suffix(key: &str, base_key: &str) -> bool {
    if key.len() <= base_key.len() || !key.starts_with(base_key) {
        return false;
    }
    let suffix = &key[base_key.len()..];
    suffix.chars().count() <= 3
        && suffix
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '↑' | '↓' | '°'))
}

pub fn annotate_headings(markdown: &str, spans: &[Span]) -> String {
    let cleaned = sanitize_existing_headings(&add_toc_heading(markdown));
    let base = median(spans.iter().map(|s| s.size).collect()).max(1.);
    let groups = rows(spans.to_vec(), base);
    let split = split_fragment_headings(&cleaned, &groups, base);
    let markdown = split.as_str();
    let caption_continuations: std::collections::HashSet<String> = groups
        .windows(2)
        .filter_map(|pair| {
            let previous = &pair[0];
            let next = &pair[1];
            if !is_table_caption(&join(previous)) {
                return None;
            }
            let prev_x = previous.first().map(|s| s.x).unwrap_or(0.);
            let next_x = next.first().map(|s| s.x).unwrap_or(0.);
            let prev_size = row_size(previous);
            let next_size = row_size(next);
            let gap = next[0].y - previous[0].y;
            ((next_x - prev_x).abs() <= base * 4.
                && (next_size - prev_size).abs() <= prev_size * 0.15
                && gap <= prev_size * 1.8)
                .then(|| plain(&join(next)))
        })
        .collect();
    let mut headings: Vec<(String, String)> = Vec::new();
    let mut large_keys: std::collections::HashSet<String> = std::collections::HashSet::new();
    let segment_near = |row: &[Span], x: f64| -> Option<Vec<Span>> {
        row_segments(row, base)
            .into_iter()
            .find(|segment| {
                segment
                    .first()
                    .is_some_and(|span| (span.x - x).abs() <= base * 2.5)
            })
            .map(|segment| segment.to_vec())
    };
    let superscript_after = |seg: &[Span], seg_index: usize| -> String {
        let seg_y = seg.first().map(|s| s.y).unwrap_or(0.);
        let size = row_size(seg);
        let seg_right = seg
            .iter()
            .map(|s| s.right)
            .fold(f64::NEG_INFINITY, f64::max);
        let mut parts: Vec<(f64, String)> = Vec::new();
        for (ri, row) in groups.iter().enumerate() {
            if ri == seg_index {
                continue;
            }
            for span in row {
                if span.text.trim().is_empty() || span.size > size * 0.8 {
                    continue;
                }
                if (span.y - seg_y).abs() > size * 0.8 || span.y > seg_y + size * 0.2 {
                    continue;
                }
                if span.x < seg_right - base * 0.3 || span.x > seg_right + size * 1.5 {
                    continue;
                }
                parts.push((span.x, span.text.trim().to_owned()));
            }
        }
        parts.sort_by(|a, b| a.0.total_cmp(&b.0));
        let text: String = parts.into_iter().map(|(_, text)| text).collect();
        if text.chars().count() > 6 {
            String::new()
        } else {
            text
        }
    };
    let mut gi = 0usize;
    while gi < groups.len() {
        let row = &groups[gi];
        let segments: Vec<Vec<Span>> = if row.iter().any(|span| span.size >= base * 1.5) {
            row_segments(row, base)
                .into_iter()
                .map(|segment| segment.to_vec())
                .collect()
        } else {
            vec![row.to_vec()]
        };
        let mut consumed_to = gi + 1;
        for segment in &segments {
            let seg = segment.as_slice();
            let row_text = join(seg);
            let numeral_only_row = !row_text.is_empty()
                && row_text.chars().all(|c| c.is_ascii_digit() || c == '.')
                && row_text.chars().any(|c| c.is_ascii_digit());
            let numeral_heading = numeral_only_row
                && seg
                    .iter()
                    .any(|span| span.size >= base * 1.4 && !span.text.trim().is_empty());
            if heading_level(seg, base).is_none() && !numeral_heading {
                continue;
            }
            let size = row_size(seg);
            let x0 = seg.first().map(|s| s.x).unwrap_or(0.);
            let mut title = row_text.clone();
            let mut gj = gi + 1;
            if numeral_heading {
                let mut k = gj;
                let mut merged = false;
                while k < groups.len() && k <= gj + 6 {
                    let Some(next) = segment_near(&groups[k], x0) else {
                        k += 1;
                        continue;
                    };
                    let next_x = next.first().map(|s| s.x).unwrap_or(0.);
                    let next_y = next[0].y;
                    if heading_level(&next, base).is_some()
                        && (next_x - x0).abs() <= base * 2.5
                        && next_y - seg[0].y <= size * 2.5
                    {
                        let next_text = join(&next);
                        if !next_text.is_empty()
                            && next_text.chars().count() + title.chars().count() <= 160
                        {
                            title.push(' ');
                            title.push_str(&next_text);
                            gj = k + 1;
                            merged = true;
                        }
                    }
                    break;
                }
                if !merged {
                    continue;
                }
            } else if size >= base * 1.8 {
                let mut last_y = seg[0].y;
                let mut k = gj;
                while k < groups.len() && k <= gj + 8 {
                    let Some(next) = segment_near(&groups[k], x0) else {
                        k += 1;
                        continue;
                    };
                    if heading_level(&next, base).is_none() {
                        break;
                    }
                    let next_size = row_size(&next);
                    if (next_size - size).abs() > size * 0.12 {
                        break;
                    }
                    let next_x = next.first().map(|s| s.x).unwrap_or(0.);
                    if (next_x - x0).abs() > base * 2.5 {
                        break;
                    }
                    let next_y = next[0].y;
                    if next_y - last_y > size * 2.5 {
                        break;
                    }
                    let next_text = join(&next);
                    let continues = title
                        .trim_end()
                        .ends_with([',', ';', ':', '.', '-', '–', '—'])
                        || next_text
                            .chars()
                            .find(|c| c.is_alphabetic())
                            .is_some_and(|c| c.is_lowercase());
                    if !continues {
                        break;
                    }
                    title.push(' ');
                    title.push_str(&next_text);
                    last_y = next_y;
                    gj = k + 1;
                    k = gj;
                }
            }
            let superscript = superscript_after(seg, gi);
            if !superscript.is_empty() && !title.ends_with(&superscript) {
                title.push(' ');
                title.push_str(&superscript);
            }
            let key = plain(&title);
            if !key.is_empty()
                && title.chars().count() <= 160
                && !caption_continuations.contains(&key)
            {
                if row_size(seg) >= base * 1.8 {
                    large_keys.insert(key.clone());
                }
                headings.push((key, title));
            }
            consumed_to = consumed_to.max(gj);
        }
        gi = consumed_to;
    }
    for row in &groups {
        let nonbold_size = row
            .iter()
            .filter(|s| !s.bold)
            .map(|s| s.size)
            .fold(0., f64::max);
        let mut run: Vec<&Span> = Vec::new();
        for span in row {
            if span.bold && span.size >= base * 1.08 {
                run.push(span);
            } else {
                append_heading_run(&mut headings, &run, nonbold_size, base);
                run.clear();
            }
        }
        append_heading_run(&mut headings, &run, nonbold_size, base);
    }
    for row in &groups {
        let mut end = 0;
        while end < row.len() && row[end].bold && row[end].size >= base * 0.98 {
            end += 1;
        }
        if end > 0 && end < row.len() {
            let title = join(&row[..end]);
            let key = plain(&title);
            if numbered_heading(&title)
                && title.chars().count() <= 120
                && !headings.iter().any(|(k, _)| *k == key)
            {
                headings.push((key, title));
            }
        }
    }
    let table_keys: std::collections::HashSet<String> = markdown
        .lines()
        .filter(|line| line.trim_start().starts_with('|') && !line.contains("---"))
        .flat_map(|line| line.trim().trim_matches('|').split('|'))
        .map(|cell| plain(&cell.trim().replace("\\|", "|")))
        .filter(|key| !key.is_empty())
        .collect();
    for (key, title) in small_bold_headings(&groups, base, &table_keys) {
        if !headings.iter().any(|(k, _)| *k == key) {
            headings.push((key, title));
        }
    }
    let small_suspects: std::collections::HashSet<String> = groups
        .iter()
        .filter(|row| {
            let size = row_size(row);
            heading_level(row, base).is_some() && row.iter().all(|s| s.bold) && size < base * 1.3
        })
        .map(|row| plain(&join(row)))
        .collect();
    let has_large_heading = groups
        .iter()
        .any(|row| heading_level(row, base).is_some() && row_size(row) >= base * 1.5);
    let eyebrow_headings: std::collections::BTreeSet<String> = groups
        .windows(2)
        .filter_map(|pair| {
            let previous = &pair[0];
            let next = &pair[1];
            let previous_text = join(previous);
            let next_text = join(next);
            let previous_nonbold = !previous.iter().any(|span| span.bold);
            let ordinary = heading_level(previous, base).is_some()
                && heading_level(next, base).is_some()
                && previous_nonbold
                && next.iter().any(|span| span.bold)
                && row_size(next) >= row_size(previous) * 1.4;
            let page_header = previous_nonbold
                && previous_text.chars().any(|c| c.is_alphabetic())
                && !previous_text.chars().any(|c| c.is_lowercase())
                && previous_text.chars().any(|c| c.is_ascii_digit())
                && next_text.chars().any(|c| c.is_lowercase())
                && row_size(next) > row_size(previous) * 1.05;
            (ordinary || page_header).then(|| plain(&previous_text))
        })
        .collect();
    let toc_page = markdown
        .lines()
        .filter(|line| toc_page_number(line))
        .count()
        >= 5
        && markdown.lines().any(|line| {
            let key = plain(line.trim_start_matches('#')).to_lowercase();
            key == "contents" || key == "tableofcontents"
        });
    if toc_page {
        headings.retain(|(_, title)| {
            let key = plain(title).to_lowercase();
            key == "contents" || key == "tableofcontents"
        });
    }
    headings.retain(|(key, _)| !eyebrow_headings.contains(key));
    headings.retain(|(_, title)| {
        let alphabetic = title.chars().filter(|c| c.is_alphabetic()).count();
        (alphabetic >= 2 || (alphabetic >= 1 && title.chars().any(|c| c.is_ascii_digit())))
            && !title
                .chars()
                .find(|c| c.is_alphabetic())
                .is_some_and(|c| c.is_lowercase())
            && !heading_fragment(title)
    });
    let parallel_labels: std::collections::BTreeSet<String> = groups
        .iter()
        .enumerate()
        .filter_map(|(index, row)| {
            let cells = split_cells(row, base);
            if cells.len() < 3
                || cells.iter().any(|cell| {
                    let text = join(cell);
                    text.split_whitespace().count() > 4
                        || text.chars().count() > 60
                        || text.ends_with(['.', ';', ','])
                        || is_table_caption(&text)
                        || toc_entry(&text)
                })
            {
                return None;
            }
            let keys: Vec<String> = cells.iter().map(|cell| plain(&join(cell))).collect();
            let heading_count = keys
                .iter()
                .filter(|key| headings.iter().any(|(candidate, _)| candidate == *key))
                .count();
            (heading_count >= 2 || column_heading_is_table_header(&groups, index, base))
                .then_some(keys)
        })
        .flatten()
        .collect();
    headings.retain(|(key, _)| !parallel_labels.contains(key));
    let max_heading_size = groups
        .iter()
        .filter(|row| heading_level(row, base).is_some())
        .map(|row| row_size(row))
        .fold(0., f64::max);
    let dense_demote: std::collections::HashSet<String> = groups
        .iter()
        .filter(|row| heading_level(row, base).is_some() && row_size(row) < max_heading_size * 0.8)
        .map(|row| plain(&join(row)))
        .collect();
    let large_heading_keys: std::collections::HashSet<String> = groups
        .iter()
        .filter(|row| heading_level(row, base).is_some() && row_size(row) >= max_heading_size * 0.8)
        .map(|row| plain(&join(row)))
        .chain(large_keys)
        .collect();
    let column_sets: Vec<Vec<String>> = groups
        .iter()
        .enumerate()
        .filter_map(|(index, row)| {
            let size = row_size(row);
            (size >= base * 0.9
                && size < max_heading_size * 0.75
                && !column_heading_is_table_header(&groups, index, base))
            .then(|| column_heading_with_continuations(&groups, index, base))
            .flatten()
        })
        .collect();
    let column_allowed: Option<std::collections::HashSet<String>> = if column_sets.len() == 1 {
        let columns = &column_sets[0];
        for column in columns {
            let key = plain(column);
            if !headings.iter().any(|(k, _)| *k == key) {
                headings.push((key, column.clone()));
            }
        }
        let mut allowed = large_heading_keys.clone();
        allowed.extend(columns.iter().map(|s| plain(s)));
        Some(allowed)
    } else {
        None
    };
    if let Some(allowed) = &column_allowed {
        headings.retain(|(key, _)| {
            allowed.contains(key)
                || allowed
                    .iter()
                    .any(|allowed_key| short_heading_suffix(key, allowed_key))
        });
    }
    let suppress_small = has_large_heading && small_suspects.len() >= 8;
    if suppress_small {
        headings.retain(|(key, _)| !dense_demote.contains(key));
    }
    for row in &groups {
        let mut end = 0;
        while end < row.len() && row[end].bold && row[end].size >= base * 0.98 {
            end += 1;
        }
        if end > 0 && end < row.len() && row[end].x - row[end - 1].right > base * 0.8 {
            let title = join(&row[..end]);
            let key = plain(&title);
            if numbered_heading(&title)
                && title.chars().count() <= 120
                && !headings.iter().any(|(k, _)| *k == key)
            {
                headings.push((key, title));
            }
        }
    }
    if let Some((index, row)) = groups
        .iter()
        .enumerate()
        .find(|(_, row)| !join(row).trim().is_empty())
    {
        let text = join(row);
        let chars = text.chars().count();
        let words = text.split_whitespace().count();
        let key = plain(&text);
        let first_alpha = text.chars().find(|c| c.is_alphabetic());
        let has_lower = text.chars().any(|c| c.is_lowercase());
        let first = row.first().map(|s| s.size).unwrap_or(0.);
        if first >= base * 0.99
            && first <= base * 1.02
            && first_alpha.is_some_and(|c| c.is_uppercase())
            && has_lower
            && (4..=80).contains(&chars)
            && (1..=12).contains(&words)
            && !text.chars().next().is_some_and(|c| c.is_ascii_digit())
            && !is_table_caption(&text)
            && !labelled_caption(&text)
            && !toc_entry(&text)
            && !text.trim_end().ends_with(['.', ';', ','])
            && groups
                .get(index + 1)
                .is_some_and(|next| heading_level(next, base).is_some())
            && !headings.iter().any(|(k, _)| *k == key)
        {
            headings.push((key, text));
        }
    }
    if headings.is_empty() {
        for row in &groups {
            let text = join(row);
            let chars = text.chars().count();
            let words = text.split_whitespace().count();
            if row.first().is_some_and(|s| s.size >= base * 0.99)
                && (4..=100).contains(&chars)
                && (1..=12).contains(&words)
                && text.chars().any(|c| c.is_alphabetic())
                && !eyebrow_headings.contains(&plain(&text))
                && !is_table_caption(&text)
                && !text.trim_end().ends_with(['.', ';', ','])
            {
                headings.push((plain(&text), text));
                break;
            }
        }
    }
    if headings.is_empty() {
        return markdown.to_owned();
    }
    let markdown = lift_table_title(markdown, &headings);
    let mut content_lines = 0usize;
    if suppress_small {
        headings.retain(|(key, _)| !dense_demote.contains(key));
    }
    let mut heading_budget: std::collections::HashMap<String, usize> =
        std::collections::HashMap::new();
    for (key, _) in &headings {
        *heading_budget.entry(key.clone()).or_default() += 1;
    }
    let mut heading_uses: std::collections::HashMap<String, usize> =
        std::collections::HashMap::new();
    let mut take_heading = |key: &str| -> bool {
        let limit = heading_budget
            .get(key)
            .copied()
            .unwrap_or(usize::MAX);
        let used = heading_uses.entry(key.to_owned()).or_default();
        if *used >= limit {
            false
        } else {
            *used += 1;
            true
        }
    };
    let markdown = promote_multiline_headings(&markdown, &headings);
    let lines: Vec<String> = markdown
        .split('\n')
        .map(|line| {
            let trimmed = line.trim_start();
            if !line.trim().is_empty() {
                content_lines += 1;
            }
            if trimmed.starts_with('#') {
                let title = trimmed.trim_start_matches('#').trim_start();
                let level = trimmed.chars().take_while(|c| *c == '#').count();
                let title_key = plain(title);
                if let Some((key, heading)) = headings.iter().find(|(key, _)| {
                    (key.len() > title_key.len()
                        && key.ends_with(&title_key)
                        && key[..key.len() - title_key.len()]
                            .chars()
                            .all(|c| c.is_ascii_digit() || c == '.'))
                        || short_heading_suffix(key, &title_key)
                }) {
                    if take_heading(key) {
                        return format!("{} {heading}", "#".repeat(level.max(1)));
                    }
                }
                let page_number = !title.is_empty()
                    && title
                        .chars()
                        .all(|c| c.is_ascii_digit() || c.is_whitespace());
                let toc_title = matches!(
                    plain(title).to_lowercase().as_str(),
                    "contents" | "tableofcontents"
                );
                let keep_heading = !(labelled_caption(title)
                    || toc_entry(title)
                    || page_number
                    || (toc_page && !toc_title)
                    || caption_continuations.contains(&plain(title))
                    || eyebrow_headings.contains(&plain(title))
                    || (suppress_small
                        && !large_heading_keys.contains(&plain(title))
                        && !column_allowed
                            .as_ref()
                            .is_some_and(|allowed| allowed.contains(&plain(title))))
                    || (parallel_labels.contains(&plain(title))
                        && !column_allowed
                            .as_ref()
                            .is_some_and(|allowed| allowed.contains(&plain(title))))
                    || column_allowed
                        .as_ref()
                        .is_some_and(|allowed| !allowed.contains(&plain(title))));
                if keep_heading && take_heading(&plain(title)) {
                    line.to_owned()
                } else {
                    title.to_owned()
                }
            } else if !line.trim().is_empty() {
                if content_lines == 1
                    && only_emphasis(trimmed)
                    && !labelled_caption(trimmed)
                    && !toc_entry(trimmed)
                    && trimmed.chars().count() <= 120
                {
                    let title = unstyled(trimmed);
                    if take_heading(&plain(&title)) {
                        return format!("# {title}");
                    }
                    return line.to_owned();
                }
                let line_key = plain(line);
                let numeric_suffix = headings.iter().find(|(key, _)| {
                    key.len() > line_key.len()
                        && key.ends_with(&line_key)
                        && key[..key.len() - line_key.len()]
                            .chars()
                            .all(|c| c.is_ascii_digit() || c == '.')
                        && (!suppress_small
                            || large_heading_keys.contains(key)
                            || column_allowed
                                .as_ref()
                                .is_some_and(|allowed| allowed.contains(key)))
                });
                if let Some((key, title)) = numeric_suffix {
                    if take_heading(key) {
                        return format!("# {title}");
                    }
                }
                if let Some((key, title)) = headings.iter().find(|(key, _)| {
                    short_heading_suffix(key, &line_key)
                        && (!suppress_small
                            || large_heading_keys.contains(key)
                            || column_allowed
                                .as_ref()
                                .is_some_and(|allowed| allowed.contains(key)))
                }) {
                    if take_heading(key) {
                        return format!("# {title}");
                    }
                }
                if let Some((key, title)) = headings.iter().find(|(key, _)| {
                    *key == line_key
                        && (!suppress_small
                            || large_heading_keys.contains(key)
                            || column_allowed
                                .as_ref()
                                .is_some_and(|allowed| allowed.contains(key)))
                }) {
                    return if take_heading(key) {
                        format!("# {title}")
                    } else {
                        line.to_owned()
                    };
                }
                let split = headings
                    .iter()
                    .filter(|(key, title)| {
                        (!suppress_small
                            || large_heading_keys.contains(key)
                            || column_allowed
                                .as_ref()
                                .is_some_and(|allowed| allowed.contains(key)))
                            && trimmed.find(title).is_some_and(|pos| {
                                trimmed[..pos]
                                    .chars()
                                    .all(|c| c.is_whitespace() || matches!(c, '*' | '_' | '`'))
                            })
                    })
                    .max_by_key(|(_, title)| title.len())
                    .and_then(|(key, title)| {
                        let pos = trimmed.find(title)?;
                        let rest = trimmed[pos + title.len()..].trim_start_matches(|c: char| {
                            c == '*' || c == '_' || c.is_whitespace()
                        });
                        (!rest.is_empty()).then(|| {
                            (key.clone(), format!("# {title}\n\n{rest}"))
                        })
                    });
                let inline = headings
                    .iter()
                    .filter(|(_key, title)| {
                        trimmed.find(&format!("**{title}**")).is_some_and(|pos| {
                            pos > 0
                                && trimmed[..pos].trim_end().chars().last().is_some_and(|c| {
                                    c.is_ascii_digit() || matches!(c, '.' | '!' | '?' | ':' | ';')
                                })
                                && !trimmed[pos + title.len() + 4..].trim().is_empty()
                        })
                    })
                    .max_by_key(|(_, title)| title.len())
                    .and_then(|(key, title)| {
                        let marker = format!("**{title}**");
                        let pos = trimmed.find(&marker)?;
                        if pos == 0 {
                            return None;
                        }
                        let prefix = trimmed[..pos].trim_end();
                        let suffix = trimmed[pos + marker.len()..].trim_start();
                        Some((
                            key.clone(),
                            format!("{prefix}\n\n# {title}\n\n{suffix}"),
                        ))
                    });
                match split {
                    Some((key, rendered)) if take_heading(&key) => rendered,
                    _ => match inline {
                        Some((key, rendered)) if take_heading(&key) => rendered,
                        _ => line.to_owned(),
                    },
                }
            } else {
                line.to_owned()
            }
        })
        .flat_map(|rendered| rendered.split('\n').map(str::to_owned).collect::<Vec<_>>())
        .collect::<Vec<_>>();
    sanitize_existing_headings(&merge_wrapped_headings(merge_ampersand_headings(
        merge_lowercase_heading_continuations(lines),
    )))
}

pub fn demote_page_headers(markdown: &str, spans: &[Span], height: f64) -> String {
    if spans.is_empty() || height <= 0. {
        return markdown.to_owned();
    }
    let base = median(spans.iter().map(|s| s.size).collect()).max(1.);
    let groups = rows(spans.to_vec(), base);
    let mut headers = std::collections::HashSet::new();
    for row in &groups {
        let y = row.first().map(|s| s.y).unwrap_or(f64::INFINITY);
        let size = row_size(row);
        let text = join(row);
        let bold = row.iter().any(|s| s.bold);
        let all_caps = text.chars().any(|c| c.is_alphabetic())
            && !text.chars().any(|c| c.is_lowercase())
            && text.split_whitespace().count() <= 4;
        let has_page_number = row_segments(row, base).iter().any(|segment| {
            let text = join(segment);
            let trimmed = text.trim();
            !trimmed.is_empty()
                && trimmed.len() <= 4
                && trimmed.chars().all(|c| c.is_ascii_digit())
        }) && row_segments(row, base).len() >= 2;
        let top_small = y < height * 0.06 && size <= base * 1.3;
        let top_caps = y < height * 0.06 && all_caps && size <= base * 1.6;
        let top_plain = y < height * 0.10 && !bold && size <= base * 1.05 && has_page_number;
        if top_small || top_caps || top_plain {
            headers.insert(plain(&text));
            for segment in row_segments(row, base) {
                let key = plain(&join(segment));
                if !key.is_empty() {
                    headers.insert(key);
                }
            }
        }
    }
    if headers.is_empty() {
        return markdown.to_owned();
    }
    let total_headings = markdown
        .lines()
        .filter(|line| line.trim_start().starts_with('#'))
        .count();
    let mut demoted = 0usize;
    let rendered: Vec<String> = markdown
        .split('\n')
        .map(|line| {
            let trimmed = line.trim_start();
            if !trimmed.starts_with('#') {
                return line.to_owned();
            }
            let title = trimmed.trim_start_matches('#').trim_start();
            if headers.contains(&plain(title)) {
                demoted += 1;
                title.to_owned()
            } else {
                line.to_owned()
            }
        })
        .collect();
    if total_headings > 0 && demoted >= total_headings {
        return markdown.to_owned();
    }
    rendered.join("\n")
}

/// Extract spatial tables directly after table captions. The caller compares
fn is_bold_header_row(row: &[Span], base: f64) -> bool {
    let cells = split_cells(row, base);
    if cells.len() < 3 || row.iter().any(|s| !s.bold || s.mono) {
        return false;
    }
    let size = row[0].size;
    if size < base * 0.75
        || size >= base * 2.
        || row.iter().any(|s| (s.size - size).abs() > size * 0.08)
    {
        return false;
    }
    cells.iter().all(|cell| {
        let text = join(cell);
        text.split_whitespace().count() <= 6
            && text.chars().count() <= 60
            && !text.ends_with(['.', ';', ','])
            && !is_table_caption(&text)
            && !toc_entry(&text)
    })
}

fn multiline_header_table(header: &[Span], rows: &[&[Span]], base: f64) -> Option<String> {
    let header_cells = split_cells(header, base);
    if header_cells.len() < 3 {
        return None;
    }
    let anchors: Vec<f64> = header_cells.iter().map(|c| c[0].x).collect();
    let column = |span: &Span| -> usize {
        anchors
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| {
                (span.x - **a)
                    .abs()
                    .partial_cmp(&(span.x - **b).abs())
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .map(|(i, _)| i)
            .unwrap_or(0)
    };
    let mut label_ys = Vec::new();
    for row in rows {
        if row
            .iter()
            .any(|s| column(s) <= 1 && !s.text.trim().is_empty())
        {
            label_ys.push(row[0].y);
        }
    }
    label_ys.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    label_ys.dedup();
    let label_line_count = label_ys.len();
    let mut merged_starts: Vec<f64> = Vec::new();
    let mut last_label_y = f64::NEG_INFINITY;
    for y in label_ys {
        if merged_starts.is_empty() || y - last_label_y > base * 2.5 {
            merged_starts.push(y);
        }
        last_label_y = y;
    }
    if merged_starts.len() < 2 || label_line_count <= merged_starts.len() {
        return None;
    }
    let has_numbered_start = rows.iter().any(|row| {
        row.iter().any(|s| {
            let text = s.text.trim();
            column(s) == 0
                && text.chars().next().is_some_and(|c| c.is_ascii_digit())
                && text.chars().take_while(|c| c.is_ascii_digit()).count() <= 2
                && text.chars().nth(1).is_some_and(|c| c == '.' || c == ')')
        })
    });
    if !has_numbered_start {
        return None;
    }
    let mut cells = vec![vec![Vec::new(); anchors.len()]; merged_starts.len()];
    for row in rows {
        let y = row[0].y;
        let row_index = merged_starts
            .iter()
            .rposition(|start| y + base >= *start)
            .unwrap_or(0);
        let mut grouped: Vec<Vec<&Span>> = vec![Vec::new(); anchors.len()];
        for span in *row {
            if span.text.trim().is_empty() {
                continue;
            }
            grouped[column(span)].push(span);
        }
        for (col, spans) in grouped.into_iter().enumerate() {
            if spans.is_empty() {
                continue;
            }
            let text = spans
                .iter()
                .map(|s| s.text.trim())
                .collect::<Vec<_>>()
                .join(" ");
            cells[row_index][col].push((y, text));
        }
    }
    let mut lines = vec![header_cells
        .iter()
        .map(|c| join(c).replace('|', "/"))
        .collect::<Vec<_>>()
        .join(" | ")];
    for row in &mut cells {
        let mut values = Vec::new();
        for lines_in_cell in row {
            lines_in_cell
                .sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
            values.push(
                lines_in_cell
                    .iter()
                    .map(|(_, text)| text.trim())
                    .filter(|text| !text.is_empty())
                    .collect::<Vec<_>>()
                    .join(" ")
                    .replace('|', "/"),
            );
        }
        // Keep an empty leading cell: it still represents its column.
        lines.push(values.join(" | "));
    }
    if lines.len() < 4 {
        return None;
    }
    let columns = lines[0].matches('|').count() + 1;
    let mut out = Vec::new();
    out.push(format!("| {} |", lines[0]));
    out.push(format!("| {} |", vec!["---"; columns].join(" | ")));
    for line in lines.into_iter().skip(1) {
        out.push(format!("| {} |", line));
    }
    Some(out.join("\n"))
}

/// these candidates against existing Markdown tables before accepting one.
pub fn caption_tables(spans: &[Span]) -> Vec<String> {
    let base = median(spans.iter().map(|s| s.size).collect()).max(1.);
    let groups = rows(spans.to_vec(), base);
    let mut result = Vec::new();
    for (ci, caption) in groups.iter().enumerate() {
        if !is_table_caption(&join(caption)) {
            continue;
        }
        let start = ci + 1;
        if start >= groups.len() {
            continue;
        }
        let first_gap = groups[start][0].y - caption[0].y;
        if first_gap > base * 8. {
            continue;
        }
        let mut start = start;
        // A wrapped caption continuation line (single cell) is not the table
        // header. Skip it when a multi-cell header row follows.
        while start + 1 < groups.len() {
            let cells = split_cells(&groups[start], base);
            if cells.len() > 1 {
                break;
            }
            let text = join(&groups[start]);
            let starts_lower = text
                .chars()
                .find(|c| c.is_alphabetic())
                .is_some_and(|c| c.is_lowercase());
            let short_digit = text.chars().count() <= 12
                && text.chars().next().is_some_and(|c| c.is_ascii_digit());
            if text.chars().count() > 60 || !(starts_lower || short_digit) {
                break;
            }
            if split_cells(&groups[start + 1], base).len() > 1 {
                start += 1;
            } else {
                break;
            }
        }
        let mut end = start;
        let mut previous_y = groups[start][0].y;
        while end < groups.len() {
            let text = join(&groups[end]);
            let gap = groups[end][0].y - previous_y;
            if end > start && gap > base * 5. {
                break;
            }
            if end > start && is_table_caption(&text) {
                break;
            }
            if end > start && groups[end].len() == 1 && text.chars().count() > 60 {
                break;
            }
            previous_y = groups[end][0].y;
            end += 1;
            if end - start >= 40 {
                break;
            }
        }
        if end - start < 2 {
            continue;
        }
        let block: Vec<&[Span]> = groups[start..end].iter().map(Vec::as_slice).collect();
        if let Some(table) = anchored_structure(&block, base, true, false) {
            if table.contains("| --- |") {
                result.push(table);
            }
        }
    }
    for (start, row) in groups.iter().enumerate() {
        if !is_bold_header_row(row, base) {
            continue;
        }
        let mut end = start + 1;
        let mut previous_y = row[0].y;
        while end < groups.len() {
            let text = join(&groups[end]);
            let gap = groups[end][0].y - previous_y;
            if gap > base * 5. {
                break;
            }
            if split_cells(&groups[end], base).len() == 1 && text.chars().count() > 60 {
                break;
            }
            previous_y = groups[end][0].y;
            end += 1;
            if end - start >= 40 {
                break;
            }
        }
        if end - start < 3 {
            continue;
        }
        let block: Vec<&[Span]> = groups[start..end].iter().map(Vec::as_slice).collect();
        let anchored = anchored_structure(&block, base, true, false);

        let mut multi_end = start + 1;
        let mut multi_previous_y = row[0].y;
        while multi_end < groups.len() {
            let text = join(&groups[multi_end]);
            let gap = groups[multi_end][0].y - multi_previous_y;
            if gap > base * 8. {
                break;
            }
            if split_cells(&groups[multi_end], base).len() == 1
                && text.chars().count() > 60
                && (groups[multi_end][0].x - row[0].x).abs() < base * 2.
            {
                break;
            }
            multi_previous_y = groups[multi_end][0].y;
            multi_end += 1;
            if multi_end - start >= 80 {
                break;
            }
        }
        let multi_block: Vec<&[Span]> = groups[start + 1..multi_end]
            .iter()
            .map(Vec::as_slice)
            .collect();
        let multiline = multiline_header_table(row, &multi_block, base);
        let table = match (anchored, multiline) {
            (Some(a), Some(m)) => {
                if a.lines().count() <= 4 || m.lines().count() <= a.lines().count() {
                    Some(m)
                } else {
                    Some(a)
                }
            }
            (Some(a), None) => Some(a),
            (None, Some(m)) => Some(m),
            (None, None) => None,
        };
        if let Some(table) = table {
            if table.contains("| --- |") {
                result.push(table);
            }
        }
    }
    result.retain(|table| table.lines().filter(|l| l.starts_with("| ")).count() >= 4);
    result
}

pub fn above_caption_tables(spans: &[Span]) -> Vec<(String, String)> {
    let base = median(spans.iter().map(|s| s.size).collect()).max(1.);
    let groups = rows(spans.to_vec(), base);
    let mut result = Vec::new();
    for (ci, caption) in groups.iter().enumerate() {
        if !is_table_caption(&join(caption)) || ci == 0 {
            continue;
        }
        let mut above_start = ci;
        let mut above_next_y = caption[0].y;
        while above_start > 0 {
            let index = above_start - 1;
            let row = &groups[index];
            let text = join(row);
            let gap = above_next_y - row[0].y;
            if ci - above_start > 0 && gap > base * 5. {
                break;
            }
            if ci - above_start > 0
                && split_cells(row, base).len() == 1
                && text.chars().count() > 60
            {
                break;
            }
            if is_table_caption(&text)
                || labelled_caption(&text)
                || (ci - above_start > 1 && heading_level(row, base).is_some())
            {
                break;
            }
            if split_cells(row, base).len() == 1
                && (text.trim_end().ends_with(['.', ':'])
                    || text.trim_start().starts_with("Source"))
            {
                break;
            }
            above_start = index;
            above_next_y = row[0].y;
            if ci - above_start >= 40 {
                break;
            }
        }
        if ci - above_start < 2 {
            continue;
        }
        let block: Vec<&[Span]> = groups[above_start..ci].iter().map(Vec::as_slice).collect();
        if let Some(table) = anchored_structure(&block, base, true, true) {
            // Multi-level headers can have a single merged cell on the first
            // line; use the widest populated row to decide table width.
            let header_columns = table
                .lines()
                .filter(|line| !line.contains("---"))
                .map(|line| {
                    line.trim()
                        .trim_matches('|')
                        .split('|')
                        .filter(|cell| !cell.trim().is_empty())
                        .count()
                })
                .max()
                .unwrap_or(0);
            if table.contains("| --- |") && header_columns >= 5 {
                result.push((table, join(caption)));
            }
        }
    }
    result.retain(|(table, _)| table.lines().filter(|l| l.starts_with("| ")).count() >= 2);
    result
}

fn single_vertical_char(text: &str) -> Option<char> {
    let trimmed = text.trim();
    let mut chars = trimmed.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) if !c.is_whitespace() => Some(c),
        _ => None,
    }
}

fn vertical_column_groups(spans: &[Span]) -> Vec<(f64, Vec<usize>, String)> {
    if spans.len() < 8 {
        return Vec::new();
    }
    let base = median(spans.iter().map(|s| s.size).collect()).max(1.);
    let mut candidates: Vec<usize> = spans
        .iter()
        .enumerate()
        .filter(|(_, span)| single_vertical_char(&span.text).is_some())
        .map(|(i, _)| i)
        .collect();
    if candidates.len() < 8 {
        return Vec::new();
    }
    candidates.sort_by(|&a, &b| {
        spans[a]
            .x
            .total_cmp(&spans[b].x)
            .then(spans[a].y.total_cmp(&spans[b].y))
    });
    let tolerance = (base * 0.45).max(2.0);
    let mut clusters: Vec<(f64, Vec<usize>)> = Vec::new();
    for idx in candidates {
        let x = spans[idx].x;
        if let Some((mean, members)) = clusters.last_mut() {
            if (x - *mean).abs() <= tolerance {
                let n = members.len() as f64;
                *mean = (*mean * n + x) / (n + 1.);
                members.push(idx);
                continue;
            }
        }
        clusters.push((x, vec![idx]));
    }
    let mut result = Vec::new();
    for (mean_x, mut members) in clusters {
        if members.len() < 4 {
            continue;
        }
        members.sort_by(|&a, &b| spans[a].y.total_cmp(&spans[b].y));
        let sizes: Vec<f64> = members.iter().map(|&i| spans[i].size).collect();
        let size = median(sizes.clone());
        if size <= 0. {
            continue;
        }
        let min_size = sizes.iter().cloned().fold(f64::INFINITY, f64::min);
        let max_size = sizes.iter().cloned().fold(0., f64::max);
        if max_size > min_size * 1.35 {
            continue;
        }
        let cjk_chars = members
            .iter()
            .filter(|&&i| spans[i].text.chars().any(east_asian))
            .count();
        if cjk_chars < 2 {
            continue;
        }
        let x_left = members
            .iter()
            .map(|&i| spans[i].x)
            .fold(f64::INFINITY, f64::min);
        let x_right = members
            .iter()
            .map(|&i| spans[i].right)
            .fold(0., f64::max);
        let y_top = spans[*members.first().unwrap()].y - size;
        let y_bottom = spans[*members.last().unwrap()].y + size;
        let overlaps_horizontal = spans.iter().enumerate().any(|(i, span)| {
            if members.contains(&i) || single_vertical_char(&span.text).is_some() {
                return false;
            }
            span.y >= y_top
                && span.y <= y_bottom
                && span.right >= x_left - size
                && span.x <= x_right + size
        });
        if overlaps_horizontal {
            continue;
        }
        let mut gaps = Vec::new();
        let mut valid = true;
        for pair in members.windows(2) {
            let gap = spans[pair[1]].y - spans[pair[0]].y;
            if gap <= 0. || gap > size * 4.5 {
                valid = false;
                break;
            }
            gaps.push(gap);
        }
        if !valid || gaps.is_empty() {
            continue;
        }
        let step = median(gaps.clone());
        if !(size * 0.75..=size * 2.2).contains(&step) {
            continue;
        }
        let regular = gaps
            .iter()
            .filter(|&&gap| {
                let slots = (gap / step).round();
                (1. ..=3.).contains(&slots) && (gap - slots * step).abs() <= step * 0.35
            })
            .count();
        if regular * 10 < gaps.len() * 7 {
            continue;
        }
        let mut text = String::new();
        for (index, &span_index) in members.iter().enumerate() {
            if index > 0 {
                let gap = spans[span_index].y - spans[members[index - 1]].y;
                let slots = (gap / step).round().max(1.) as usize;
                for _ in 1..slots {
                    text.push(' ');
                }
            }
            text.push_str(&spans[span_index].text.trim());
        }
        result.push((mean_x, members, text));
    }
    result
}

pub(crate) fn vertical_page(spans: &[Span]) -> Option<(String, Vec<usize>)> {
    let groups = vertical_column_groups(spans);
    if groups.is_empty() {
        return None;
    }
    let mut used = vec![false; spans.len()];
    let mut columns: Vec<(f64, String)> = Vec::new();
    for (x, members, text) in groups {
        for &index in &members {
            used[index] = true;
        }
        columns.push((x, text));
    }
    if used.iter().filter(|&&flag| flag).count() < 8 {
        return None;
    }
    columns.sort_by(|a, b| b.0.total_cmp(&a.0));
    let vertical_text = columns
        .into_iter()
        .map(|(_, text)| text)
        .collect::<Vec<_>>()
        .join("\n");
    let vertical_size = median(
        spans
            .iter()
            .enumerate()
            .filter(|(i, _)| used[*i])
            .map(|(_, span)| span.size)
            .collect(),
    );
    let remaining: Vec<Span> = spans
        .iter()
        .enumerate()
        .filter(|(i, _)| !used[*i])
        .map(|(_, span)| span.clone())
        .collect();
    let remaining_size = median(remaining.iter().map(|span| span.size).collect());
    let base = if remaining.is_empty() {
        1.
    } else {
        remaining_size.min(vertical_size * 0.7).max(1.)
    };
    let horizontal = render_with_base(remaining, base).trim().to_owned();
    let mut markdown = horizontal;
    if !markdown.is_empty() {
        markdown.push_str("\n\n");
    }
    markdown.push_str(&vertical_text);
    let used_indices = used
        .into_iter()
        .enumerate()
        .filter_map(|(i, flag)| flag.then_some(i))
        .collect();
    Some((markdown, used_indices))
}

pub fn render(spans: Row) -> String {
    let base = median(spans.iter().map(|s| s.size).collect()).max(1.);
    render_with_base(spans, base)
}

fn render_with_base(spans: Row, base: f64) -> String {
    let rows = rows(spans, base);
    let captions: Vec<f64> = rows
        .iter()
        .filter(|row| is_table_caption(&join(row)))
        .map(|row| row[0].y)
        .collect();
    let mut chunks = Vec::new();
    let mut pending: Vec<&[Span]> = Vec::new();
    let mut prev = None;
    let mut last_mono = false;
    for row in &rows {
        let level = heading_level(row, base);
        let mono = row.iter().all(|s| s.mono);
        let y = row[0].y;
        // A wrapped continuation can have only one populated cell. Look back a
        // few rows so it does not break a table block at the next row gap.
        let in_grid = separated(row, base)
            && pending
                .iter()
                .rev()
                .take(3)
                .any(|r| separated(r, base));
        let gap = if in_grid { 3.0 } else { 2.05 };
        if level.is_some() || mono != last_mono || prev.is_some_and(|v: f64| y - v > base * gap) {
            let allow = near_table_caption(&pending, &captions, base);
            flush(&mut pending, &mut chunks, base, allow);
        }
        if let Some(level) = level {
            chunks.push(format!("{} {}", "#".repeat(level as usize), join(row)));
        } else {
            pending.push(row);
        }
        prev = Some(y);
        last_mono = mono;
    }
    let allow = near_table_caption(&pending, &captions, base);
    flush(&mut pending, &mut chunks, base, allow);
    chunks.join("\n\n")
}

fn column_ranges(spans: &[Span], base: f64, width: f64) -> Vec<(f64, f64)> {
    // Wide spans (full-width headings/paragraphs) can bridge every column and
    // hide the gutters; ignore them when locating column boundaries.
    let intervals: Vec<(f64, f64)> = spans
        .iter()
        .filter(|span| !span.text.trim().is_empty())
        .filter(|span| width <= 0. || span.right - span.x <= width * 0.5)
        .map(|span| (span.x, span.right))
        .collect();
    if intervals.len() < 6 {
        return Vec::new();
    }
    let mut xs: Vec<f64> = intervals.iter().flat_map(|(l, r)| [*l, *r]).collect();
    xs.sort_by(f64::total_cmp);
    xs.dedup_by(|a, b| (*a - *b).abs() <= 0.1);
    if xs.len() < 2 {
        return Vec::new();
    }
    let min_x = xs[0];
    let max_x = *xs.last().unwrap();
    // Allow a small number of spanning elements (such as a page title) to
    // cross a gutter without hiding the column structure.
    let threshold = 1usize;
    let mut gaps: Vec<(f64, f64)> = Vec::new();
    for window in xs.windows(2) {
        let mid = (window[0] + window[1]) * 0.5;
        let coverage = intervals
            .iter()
            .filter(|(l, r)| *l < mid && *r > mid)
            .count();
        if coverage <= threshold {
            if let Some(last) = gaps.last_mut() {
                if window[0] <= last.1 + 0.1 {
                    last.1 = window[1];
                    continue;
                }
            }
            gaps.push((window[0], window[1]));
        }
    }
    let gutters: Vec<(f64, f64)> = gaps
        .into_iter()
        .filter(|(l, r)| {
            let width = r - l;
            width >= base * 2.0
                && *l > min_x + (max_x - min_x) * 0.10
                && *r < max_x - (max_x - min_x) * 0.10
        })
        .collect();
    if gutters.is_empty() {
        return Vec::new();
    }
    let mut ranges: Vec<(f64, f64)> = Vec::new();
    let mut start = min_x;
    for (l, r) in gutters {
        ranges.push((start, l));
        start = r;
    }
    ranges.push((start, max_x));
    ranges
}

/// Reorder Markdown blocks by page columns when the page has a clear vertical
/// gutter (multi-column layout). Only applies when every block maps cleanly to
/// one column; pages with spanning elements are left unchanged.
pub fn reorder_columns(markdown: &str, spans: &[Span], width: f64) -> String {
    if spans.len() < 12 || width <= 0. {
        return markdown.to_owned();
    }
    let base = median(spans.iter().map(|s| s.size).collect()).max(1.);
    let ranges = column_ranges(spans, base, width);
    if ranges.len() < 2 {
        return markdown.to_owned();
    }
    // Require every column to contain a reasonable share of the text.
    for &(l, r) in &ranges {
        let count = spans
            .iter()
            .filter(|span| {
                let cx = (span.x + span.right) * 0.5;
                !span.text.trim().is_empty() && cx >= l - 1. && cx <= r + 1.
            })
            .count();
        if count < 4 {
            return markdown.to_owned();
        }
    }
    // Table-of-contents pages have dot leaders/page numbers that create
    // apparent indent columns; do not reorder them.
    let mut page_numbers: Vec<u32> = Vec::new();
    for line in markdown.lines() {
        let trimmed = line.trim_end();
        let digits = trimmed
            .chars()
            .rev()
            .take_while(|c| c.is_ascii_digit())
            .count();
        if digits == 0 || digits > 4 {
            continue;
        }
        let before = trimmed[..trimmed.len() - digits].trim_end();
        if !before.is_empty()
            && before.chars().any(|c| c.is_alphabetic())
            && before
                .chars()
                .last()
                .is_some_and(|c| c.is_alphabetic() || c == '.' || c == '\u{2026}')
        {
            if let Ok(number) = trimmed[trimmed.len() - digits..].parse::<u32>() {
                page_numbers.push(number);
            }
        }
    }
    let increasing = page_numbers
        .windows(2)
        .filter(|pair| pair[1] > pair[0])
        .count();
    if increasing >= 2 && page_numbers.len() >= 3 {
        return markdown.to_owned();
    }
    let blocks: Vec<&str> = markdown
        .split("\n\n")
        .filter(|block| !block.trim().is_empty())
        .collect();
    if blocks.len() < 3 {
        return markdown.to_owned();
    }
    let mut placed: Vec<(usize, f64, usize)> = Vec::new();
    for (index, block) in blocks.iter().enumerate() {
        let block_lines: Vec<&str> = block
            .lines()
            .filter(|line| !line.trim().is_empty())
            .take(6)
            .collect();
        if block_lines.is_empty() {
            return markdown.to_owned();
        }
        let mut block_column: Option<usize> = None;
        let mut block_y = f64::INFINITY;
        for raw_line in block_lines {
            let first_line = raw_line
                .trim_start_matches(|c: char| matches!(c, '#' | '-' | '*' | '>' | ' '));
            let key: String = plain(first_line).chars().take(24).collect();
            if key.chars().count() < 3 {
                // Very short lines (such as an ampersand between two headings)
                // follow the previously placed block in reading order.
                if let Some(column) = block_column.or_else(|| placed.last().map(|(c, _, _)| *c)) {
                    block_column = Some(column);
                    continue;
                }
                return markdown.to_owned();
            }
            let mut best_len = 0usize;
            let mut columns = std::collections::BTreeSet::new();
            let mut min_y = f64::INFINITY;
            for span in spans {
                let text = plain(&span.text);
                let n = text.chars().count();
                if n < 3 {
                    continue;
                }
                let matched = if key == text || key.starts_with(&text) {
                    n
                } else if n >= 6 && text.contains(&key) {
                    key.chars().count()
                } else {
                    0
                };
                if matched == 0 {
                    continue;
                }
                let cx = (span.x + span.right) * 0.5;
                if let Some(column) = ranges
                    .iter()
                    .position(|&(l, r)| cx >= l - 1. && cx <= r + 1.)
                {
                    if matched > best_len {
                        best_len = matched;
                        columns.clear();
                        columns.insert(column);
                        min_y = span.y;
                    } else if matched == best_len {
                        columns.insert(column);
                        min_y = min_y.min(span.y);
                    }
                }
            }
            if columns.len() != 1 {
                return markdown.to_owned();
            }
            let column = *columns.iter().next().unwrap();
            if let Some(existing) = block_column {
                if existing != column {
                    return markdown.to_owned();
                }
            } else {
                block_column = Some(column);
            }
            block_y = block_y.min(min_y);
        }
        let Some(column) = block_column else {
            return markdown.to_owned();
        };
        placed.push((column, block_y, index));
    }
    placed.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then(a.1.total_cmp(&b.1))
            .then(a.2.cmp(&b.2))
    });
    let order: Vec<usize> = placed.iter().map(|(_, _, index)| *index).collect();
    if order.iter().enumerate().all(|(i, j)| i == *j) {
        return markdown.to_owned();
    }
    order
        .into_iter()
        .map(|index| blocks[index].trim())
        .collect::<Vec<_>>()
        .join("\n\n")
}

pub fn normalize_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\u{00ad}' {
            out.push(c);
            continue;
        }
        // A soft hyphen followed by a line break is word hyphenation. Join the
        // continuation without leaving the line break as a paragraph boundary.
        let mut ahead = chars.clone();
        let mut newline = false;
        while let Some(c) = ahead.next_if(|c| c.is_whitespace()) {
            newline |= c == '\n' || c == '\r';
        }
        if newline {
            while chars.next_if(|c| c.is_whitespace()).is_some() {}
        }
    }
    out = out
        .replace('\u{2212}', "-")
        .replace('\u{00a0}', " ")
        .replace('\u{200b}', "");
    for (from, to) in [
        ('\u{fb00}', "ff"),
        ('\u{fb01}', "fi"),
        ('\u{fb02}', "fl"),
        ('\u{fb03}', "ffi"),
        ('\u{fb04}', "ffl"),
        ('\u{fb05}', "st"),
        ('\u{fb06}', "st"),
    ] {
        out = out.replace(from, to);
    }
    // Table-of-contents dot leaders are sometimes emitted as ". . . ." with
    // single spaces between dots. Join them back into contiguous dots.
    let mut collapsed = String::with_capacity(out.len());
    let mut chars = out.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '.' {
            let mut dots = String::from(".");
            loop {
                let mut ahead = chars.clone();
                let mut spaces = 0usize;
                while ahead.peek() == Some(&' ') {
                    ahead.next();
                    spaces += 1;
                }
                if spaces > 0 && ahead.peek() == Some(&'.') {
                    for _ in 0..spaces {
                        chars.next();
                    }
                    chars.next();
                    dots.push('.');
                } else {
                    break;
                }
            }
            collapsed.push_str(&dots);
        } else {
            collapsed.push(c);
        }
    }
    collapsed
}

pub fn from_pdf(text: &pdf_oxide::layout::TextSpan) -> Span {
    let b = text.bbox;
    Span {
        x: b.x as f64,
        y: (b.y + b.height * 0.5) as f64,
        right: (b.x + b.width) as f64,
        size: text.font_size.abs().max(1.) as f64,
        bold: text.font_weight.is_bold(),
        mono: text.is_monospace,
        id: None,
        text: normalize_text(text.text.trim()),
        confidence: None,
    }
}
