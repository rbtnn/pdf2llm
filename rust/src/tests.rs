use super::{
    document::{
        confident_spatial_table, merge_table_data, merge_wrapped_md_tables,
        parse_markdown_tables, reconcile_tables, remove_caption_table_residue,
        trim_table_leading_prose, Cell, Config,
    },
    drawio,
    graph::{Geometry, Node},
    layout::{
        above_caption_tables, annotate_headings, caption_tables, column_heading_with_continuations,
        demote_page_headers, merge_lowercase_heading_continuations, merge_wrapped_headings,
        normalize_text, promote_pair_chart_headings, render, reorder_columns, vertical_page, Span,
    },
};
fn span(x: u32, y: u32, w: u32, s: &str) -> Span {
    Span {
        x: x as f64,
        y: y as f64,
        right: (x + w) as f64,
        size: 10.,
        bold: false,
        mono: false,
        id: None,
        text: s.into(),
        confidence: None,
    }
}
#[test]
fn vertical_japanese_columns_are_read_right_to_left() {
    let mut spans = vec![Span {
        x: 54.,
        y: 46.,
        right: 140.,
        size: 18.,
        bold: false,
        mono: false,
        id: Some(0),
        text: "縦書き報告書 0".into(),
        confidence: None,
    }];
    let columns = [
        (495., "第一号表 0 年"),
        (390., "処理件数は123件"),
        (285., "確認結果は正常"),
        (180., "担当者は5名"),
    ];
    let mut id = 1;
    for (x, text) in columns {
        let mut y = 20.;
        for ch in text.chars() {
            if ch == ' ' {
                y += 21.;
                continue;
            }
            spans.push(Span {
                x,
                y,
                right: x + 10.,
                size: 15.,
                bold: false,
                mono: false,
                id: Some(id),
                text: ch.to_string(),
                confidence: None,
            });
            id += 1;
            y += 21.;
        }
    }
    let (md, used) = vertical_page(&spans).expect("vertical text");
    assert_eq!(used.len(), spans.len() - 1);
    assert!(md.starts_with("# 縦書き報告書 0"), "{md}");
    let first = md.find("第一号表 0 年").expect("first column");
    let second = md.find("処理件数は123件").expect("second column");
    let third = md.find("確認結果は正常").expect("third column");
    let fourth = md.find("担当者は5名").expect("fourth column");
    assert!(first < second && second < third && third < fourth, "{md}");
}

#[test]
fn wrapped_table_rows_merge_only_when_all_columns_continue() {
    let md = merge_wrapped_md_tables(
        "| A | B |\n| --- | --- |\n| one and | two and |\n| three | four |\n| Next | Row |",
    );
    assert!(md.contains("| one and three | two and four |"), "{md}");
    assert!(md.contains("| Next | Row |"));
}

#[test]
fn markdown_tables_preserve_escaped_pipes_and_html_spans() {
    let md = "Intro\n\n| Name | Value |\n| --- | --- |\n| A \\| B | 1 |\n\n              <table>\n<tr>\n<td colspan=\"2\">Header</td>\n<td rowspan=\"2\">Side &amp; left</td>\n</tr>\n              <tr>\n<td>A &lt; B</td>\n<td>done</td>\n</tr>\n</table>";
    let tables = parse_markdown_tables(md);
    assert_eq!(tables.len(), 2);
    assert_eq!(tables[0][1][0].text, "A | B");
    assert_eq!(tables[0][1][1].text, "1");
    assert_eq!(tables[1][0][0].colspan, 2);
    assert_eq!(tables[1][0][1].rowspan, 2);
    assert_eq!(tables[1][0][1].text, "Side & left");
    assert_eq!(tables[1][1][0].text, "A < B");
}

#[test]
fn wrapped_table_row_merge_keeps_source_span_ids() {
    let cell = |text: &str, ids: Vec<usize>| Cell {
        text: text.into(),
        colspan: 1,
        rowspan: 1,
        span_ids: ids,
    };
    let tables = vec![vec![
        vec![cell("first part", vec![1]), cell("second part", vec![2])],
        vec![cell("continued", vec![3]), cell("more", vec![4])],
    ]];
    let merged = merge_table_data(tables);
    assert_eq!(merged[0].len(), 1);
    assert_eq!(merged[0][0][0].text, "first part continued");
    assert_eq!(merged[0][0][0].span_ids, vec![1, 3]);
    assert_eq!(merged[0][0][1].span_ids, vec![2, 4]);
}

#[test]
fn json_tables_use_matching_rich_spans_and_keep_other_markdown_tables() {
    let cell = |text: &str, colspan, rowspan| Cell {
        text: text.into(),
        colspan,
        rowspan,
        span_ids: Vec::new(),
    };
    let rich = vec![vec![
        vec![cell("A", 2, 1), cell("B", 1, 1)],
        vec![cell("1", 1, 1), cell("2", 1, 1)],
    ]];
    let markdown = vec![
        vec![
            vec![cell("A", 1, 1), cell("B", 1, 1)],
            vec![cell("1", 1, 1), cell("2", 1, 1)],
        ],
        vec![
            vec![cell("Only markdown", 1, 1)],
            vec![cell("row", 1, 1)],
        ],
    ];
    let tables = reconcile_tables(markdown, rich);
    assert_eq!(tables.len(), 2);
    assert_eq!(tables[0][0][0].colspan, 2);
    assert_eq!(tables[1][1][0].text, "row");
}

#[test]
fn flattened_table_text_is_removed_after_the_rebuilt_table() {
    let table = "| A | B |\n| --- | --- |\n| alphabetical token | gamma delta |";
    let md = format!("Title\n\n{table}\n\n**alphabetical**\n\n**token** gamma delta\n\nOther body");
    let cleaned = remove_caption_table_residue(&md, table);
    assert!(cleaned.contains(table));
    assert!(!cleaned.contains("**alphabetical**"));
    assert!(cleaned.contains("Other body"));
}

#[test]
fn non_contents_headings_on_a_toc_page_are_demoted() {
    let md = annotate_headings(
        "# Contents\n\nIntroduction 1\n\nPart One 2\n\nSection A 3\n\nSection B 4\n\nSection C 5\n\n# Part I. Chapter One\n\nBody",
        &[span(0, 0, 100, "Body")],
    );
    assert!(md.contains("# Contents"), "{md}");
    assert!(!md.contains("# Part I. Chapter One"), "{md}");
    assert!(md.contains("Part I. Chapter One"), "{md}");
}

#[test]
fn uppercase_digit_page_header_before_larger_title_is_dropped() {
    let mut header = span(0, 0, 250, "MOHAVE COMMUNITY COLLEGE BIO181");
    header.size = 14.;
    let mut title = span(0, 20, 220, "Cellular Replication");
    title.size = 16.;
    let mut body = span(0, 60, 120, "Body text");
    body.size = 13.;
    let spans = vec![header, title, body.clone(), body.clone(), body];
    let md = annotate_headings(
        "MOHAVE COMMUNITY COLLEGE BIO181\n\nCellular Replication\n\nBody text",
        &spans,
    );
    assert!(!md.contains("# MOHAVE"), "{md}");
    assert!(md.contains("MOHAVE COMMUNITY COLLEGE BIO181"), "{md}");
}

#[test]
fn small_nonbold_eyebrow_before_large_bold_heading_is_not_a_heading() {
    let mut eyebrow = span(0, 0, 120, "Overview of product");
    eyebrow.size = 11.;
    let mut title = span(0, 20, 200, "Main title");
    title.size = 17.;
    title.bold = true;
    let mut base = span(0, 60, 80, "body");
    base.size = 5.;
    let spans = vec![eyebrow, title, base.clone(), base.clone(), base];
    let md = annotate_headings("# Overview of product\n\n# Main title\n\nbody", &spans);
    assert!(!md.contains("# Overview of product"), "{md}");
    assert!(md.contains("# Main title"), "{md}");
}

#[test]
fn paired_chart_titles_join_their_continuation_lines() {
    let mut top = Vec::new();
    for (i, text) in [
        "First dashboard chart title",
        "Second dashboard chart title",
    ]
    .iter()
    .enumerate()
    {
        let mut cell = span((i * 300) as u32, 20, 200, text);
        cell.size = 11.;
        top.push(cell);
    }
    let mut next = Vec::new();
    for (i, text) in ["summary", "details"].iter().enumerate() {
        let mut cell = span((i * 300) as u32, 40, 100, text);
        cell.size = 11.;
        next.push(cell);
    }
    let spans = vec![
        top[0].clone(),
        top[1].clone(),
        next[0].clone(),
        next[1].clone(),
        span(0, 80, 100, "Chart body"),
    ];
    let md = "First dashboard chart title\n\nsummary\n\nSecond dashboard chart title\n\ndetails\n\nChart body";
    let out = promote_pair_chart_headings(md, &spans);
    assert!(
        out.contains("# First dashboard chart title summary"),
        "{out}"
    );
    assert!(
        out.contains("# Second dashboard chart title details"),
        "{out}"
    );
}

#[test]
fn three_column_headings_join_short_continuations_only() {
    let mut head = Vec::new();
    for (i, text) in [
        "Comparison with Beauty Commerce",
        "Comparison Case of Domestic Subscription",
        "Education Content Platform PoC Case",
    ]
    .iter()
    .enumerate()
    {
        let x = [0, 200, 450][i];
        let mut cell = span(x, 30, [80, 150, 180][i], text);
        cell.size = 12.;
        head.push(cell);
    }
    let mut next = Vec::new();
    for (i, text) in [
        "Recommendation Models",
        "Platform Recommendation Model",
        "Comparison of prediction rates of correct/incorrect",
    ]
    .iter()
    .enumerate()
    {
        let x = [0, 200, 450][i];
        let mut cell = span(x, 45, [80, 150, 180][i], text);
        cell.size = 12.;
        next.push(cell);
    }
    let groups = vec![
        head,
        next,
        vec![span(0, 80, 100, "Body text")],
        vec![span(0, 100, 100, "More body")],
    ];
    let labels = column_heading_with_continuations(&groups, 0, 12.).unwrap();
    assert_eq!(
        labels,
        vec![
            "Comparison with Beauty Commerce Recommendation Models",
            "Comparison Case of Domestic Subscription Platform Recommendation Model",
            "Education Content Platform PoC Case",
        ]
    );
}

#[test]
fn long_heading_is_not_merged_with_next_heading() {
    let first = format!("# {} performance data", "long heading word".repeat(8));
    let joined = merge_wrapped_headings(vec![
        first.clone(),
        String::new(),
        "# Next section heading".into(),
    ]);
    assert!(joined.contains(&first), "{joined}");
    assert!(joined.contains("# Next section heading"), "{joined}");
}

#[test]
fn wide_table_above_its_caption_is_extracted() {
    let headers = [
        "Model", "Avg", "ARC", "Hella", "MMLU", "Truth", "Wino", "GSM",
    ];
    let values = [
        ["Cand. 1", "73", "70", "87", "65", "70", "81", "66"],
        ["Cand. 2", "72", "71", "88", "66", "72", "81", "59"],
    ];
    let mut spans = Vec::new();
    for (i, text) in headers.iter().enumerate() {
        spans.push(span((i * 60) as u32, 0, 45, text));
    }
    for (r, row) in values.iter().enumerate() {
        for (i, text) in row.iter().enumerate() {
            spans.push(span((i * 60) as u32, 20 + r as u32 * 20, 45, text));
        }
    }
    spans.push(span(0, 80, 120, "Table 1 Results"));
    let tables = above_caption_tables(&spans);
    assert_eq!(tables.len(), 1, "{tables:?}");
    assert!(tables[0]
        .0
        .contains("| Model | Avg | ARC | Hella | MMLU | Truth | Wino | GSM |"));
}

#[test]
fn reordered_numeric_table_residue_is_removed() {
    let table = "| Model | Score |\n| --- | --- |\n| alpha | 73.73 |\n| beta | 66.57 |";
    let md = format!("{table}\n\n**alpha** 73.73 **beta** 66.57\n\nOther body");
    let cleaned = remove_caption_table_residue(&md, table);
    assert!(cleaned.contains(table));
    assert!(!cleaned.contains("**alpha**"));
    assert!(cleaned.contains("Other body"));
}

#[test]
fn reordered_text_table_residue_is_removed() {
    let table = "| Topic | Detail |\n| --- | --- |\n| copyright | creative protected work |\n| license | sharing permitted content |";
    let md = format!(
        "{table}\n\n**creative protected work** sharing permitted content copyright\n\nOther body"
    );
    let cleaned = remove_caption_table_residue(&md, table);
    assert!(cleaned.contains(table));
    assert!(!cleaned.contains("**creative protected work**"));
    assert!(cleaned.contains("Other body"));
}

#[test]
fn multiline_cells_are_rebuilt_from_column_anchors() {
    let mut spans = Vec::new();
    for (i, text) in ["Stage", "Function", "Explanation", "Benefit"]
        .iter()
        .enumerate()
    {
        let mut cell = span((i * 100) as u32, 0, 70, text);
        cell.bold = true;
        spans.push(cell);
    }
    let mut first = span(0, 20, 80, "1. First");
    first.bold = true;
    spans.extend([
        first,
        span(100, 20, 70, "Alpha"),
        span(200, 20, 70, "Details A"),
        span(300, 20, 70, "Benefit A"),
    ]);
    let mut second = span(0, 70, 80, "2. Second");
    second.bold = true;
    spans.extend([
        second,
        span(0, 85, 80, "continued"),
        span(100, 70, 70, "Beta"),
        span(200, 70, 70, "Details B"),
        span(300, 68, 70, "Benefit B"),
    ]);
    let mut third = span(0, 120, 80, "3. Third");
    third.bold = true;
    spans.extend([
        third,
        span(0, 135, 80, "continued"),
        span(100, 120, 70, "Gamma"),
        span(300, 120, 70, "Benefit C"),
    ]);
    let tables = caption_tables(&spans);
    assert_eq!(tables.len(), 1, "{tables:?}");
    assert!(
        tables[0].contains("| 2. Second continued | Beta | Details B | Benefit B |"),
        "{}",
        tables[0]
    );
    assert!(
        tables[0].contains("| 3. Third continued | Gamma |  | Benefit C |"),
        "{}",
        tables[0]
    );
}

#[test]
fn multiline_rows_keep_an_empty_leading_cell() {
    let mut spans = Vec::new();
    for (i, text) in ["Stage", "Function", "Explanation", "Benefit"]
        .iter()
        .enumerate()
    {
        let mut cell = span((i * 100) as u32, 0, 70, text);
        cell.bold = true;
        spans.push(cell);
    }
    let mut first = span(0, 20, 80, "1. First");
    first.bold = true;
    spans.extend([
        first,
        span(100, 20, 70, "Alpha"),
        span(200, 20, 70, "Details A"),
        span(300, 20, 70, "Benefit A"),
        span(0, 35, 80, "continued"),
    ]);
    // A continuation group that starts in the second column must retain its
    // empty first cell rather than shifting Beta into the Stage column.
    spans.extend([
        span(100, 70, 70, "Beta"),
        span(200, 70, 70, "Details B"),
        span(300, 70, 70, "Benefit B"),
    ]);
    let mut third = span(0, 120, 80, "3. Third");
    third.bold = true;
    spans.extend([
        third,
        span(0, 135, 80, "continued"),
        span(100, 120, 70, "Gamma"),
        span(200, 120, 70, "Details C"),
        span(300, 120, 70, "Benefit C"),
    ]);
    let tables = caption_tables(&spans);
    assert_eq!(tables.len(), 1, "{tables:?}");
    assert!(
        tables[0].contains("|  | Beta | Details B | Benefit B |"),
        "{}",
        tables[0]
    );
}

#[test]
fn bold_header_recoverns_table_without_caption() {
    let mut spans = Vec::new();
    for (i, text) in ["Version", "Date", "Change", "Affected"].iter().enumerate() {
        let mut cell = span((i * 120) as u32, 0, 70, text);
        cell.bold = true;
        spans.push(cell);
    }
    let mut split = span(390, 0, 50, "Sections");
    split.bold = true;
    spans.push(split);
    for (row, values) in [
        ["1.0", "April 30", "Original", "Intro"],
        ["1.1", "June 3", "Clarity edits", "Chapter 1"],
        ["1.2", "July 8", "Updates", "Chapter 2"],
    ]
    .iter()
    .enumerate()
    {
        for (i, text) in values.iter().enumerate() {
            spans.push(span((i * 120) as u32, 20 + row as u32 * 20, 70, text));
        }
    }
    let tables = caption_tables(&spans);
    assert_eq!(tables.len(), 1, "{tables:?}");
    assert!(tables[0].contains("| Version | Date | Change | AffectedSections |"));
    assert!(tables[0].contains("| 1.2 | July 8 | Updates | Chapter 2 |"));
}

#[test]
fn table_caption_allows_column_anchors_with_empty_cells() {
    let md = render(vec![
        span(0, 0, 100, "Table 1 Results"),
        span(0, 30, 150, "Wide header"),
        span(0, 45, 20, "A"),
        span(100, 45, 20, "B"),
        span(0, 60, 20, "1"),
        span(100, 60, 20, "2"),
    ]);
    assert!(md.contains("| Wide header |  |"), "{md}");
    assert!(md.contains("| A | B |"));
    assert!(md.contains("| 1 | 2 |"));
}

#[test]
fn wrapped_heading_lines_join_across_blank_lines() {
    let joined = merge_wrapped_headings(vec![
        "# Upstage aims to enrich your business by providing".into(),
        "".into(),
        "# Easy-to-Apply AI solutions".into(),
    ]);
    assert_eq!(
        joined,
        "# Upstage aims to enrich your business by providing Easy-to-Apply AI solutions"
    );
    let closed_emphasis = merge_wrapped_headings(vec![
        "# 5. Longer heading for document 0".into(),
        "".into(),
        "with a continuation line**".into(),
    ]);
    assert_eq!(
        closed_emphasis,
        "# 5. Longer heading for document 0 with a continuation line"
    );
    let preposition = merge_wrapped_headings(vec![
        "# SEAGRASS".into(),
        "".into(),
        "# IN SOUTH FLORIDA".into(),
    ]);
    assert_eq!(preposition, "# SEAGRASS IN SOUTH FLORIDA");
    let separate = merge_wrapped_headings(vec![
        "## Our Purpose".into(),
        "".into(),
        "## Our Mission".into(),
    ]);
    assert!(separate.contains("## Our Purpose\n\n## Our Mission"));
}

#[test]
fn table_of_contents_entries_with_page_numbers_are_demoted() {
    let md = annotate_headings(
        "# Table of Contents\n\n# MENDELIAN GENETICS . 80\n\n# Real Heading",
        &[],
    );
    assert!(md.contains("# Table of Contents"));
    assert!(!md.contains("# MENDELIAN GENETICS"), "{md}");
    assert!(md.contains("# Real Heading"));
}

#[test]
fn table_of_contents_title_becomes_a_heading_without_candidates() {
    let md = annotate_headings(
        "MOHAVE COMMUNITY COLLEGE BIO181 **Table of Contents**\n\nEntry .... 3",
        &[],
    );
    assert!(md.starts_with("# Table of Contents"), "{md}");
}

#[test]
fn plain_first_line_title_before_a_heading_is_detected() {
    let title = span(0, 0, 80, "Field Guide 0");
    let mut heading = span(0, 20, 100, "1. Scope and purpose 0");
    heading.bold = true;
    let md = annotate_headings(
        "Field Guide 0\n\n**1. Scope and purpose 0**\n\nBody text",
        &[title, heading],
    );
    assert!(md.starts_with("# Field Guide 0"), "{md}");
}

#[test]
fn numeric_chart_labels_are_not_headings() {
    let mut label = span(0, 0, 80, "0.03");
    label.size = 22.;
    let md = annotate_headings("0.03", &[label]);
    assert!(!md.lines().any(|line| line.starts_with('#')), "{md}");
}

#[test]
fn adjacent_large_heading_fragments_merge_without_absorbing_body() {
    let mut first = span(0, 0, 120, "Executive");
    first.size = 34.;
    first.bold = true;
    let mut second = span(0, 42, 120, "Summary");
    second.size = 34.;
    let body = span(220, 42, 200, "the way of doing business");
    let b2 = span(220, 80, 200, "India suffers from regulatory cholesterol");
    let b3 = span(220, 100, 200, "legislations and rules");
    let md = annotate_headings(
        "# Executive India suffers from\n\nbody\n\n# Summary legislations rules\n\nmore",
        &[first, second, body, b2, b3],
    );
    assert!(md.contains("# Executive Summary"), "{md}");
    assert!(!md.contains("# Summary"), "{md}");
    assert!(md.contains("India suffers from"), "{md}");
    assert!(md.contains("legislations rules"), "{md}");
}

#[test]
fn headings_ending_in_comma_or_dash_are_demoted() {
    let md = annotate_headings(
        "# Second, investigate whether the method-\n\n# Real heading\n\nBody",
        &[span(0, 0, 100, "Body")],
    );
    assert!(!md.contains("# Second"), "{md}");
    assert!(!md.contains("# Real heading-"), "{md}");
    assert!(md.contains("# Real heading"), "{md}");
}

#[test]
fn sentence_starter_and_roman_numeral_fragments_are_not_headings() {
    let md = annotate_headings(
        "# This\n\nBody\n\n# III.\n\nMore body\n\n# Summary\n\nDetails",
        &[span(0, 0, 100, "Body")],
    );
    assert!(!md.contains("# This"), "{md}");
    assert!(!md.contains("# III."), "{md}");
    assert!(md.contains("# Summary"), "{md}");
}

#[test]
fn lowercase_sentence_fragments_are_not_headings() {
    let mut fragment = span(0, 0, 160, "continuing from the previous line");
    fragment.size = 22.;
    let mut title = span(0, 30, 120, "Real heading");
    title.size = 22.;
    title.bold = true;
    let md = annotate_headings(
        "# continuing from the previous line\n\nReal heading",
        &[fragment, title],
    );
    assert!(!md.contains("# continuing"), "{md}");
    assert!(md.contains("# Real heading"), "{md}");
}

#[test]
fn lowercase_heading_continuation_after_connector_joins() {
    let lines = vec![
        "# Recommendation pack shows performance of".to_owned(),
        String::new(),
        "competing models even when using commercial data".to_owned(),
        String::new(),
        "Body".to_owned(),
    ];
    let joined = merge_lowercase_heading_continuations(lines).join("\n");
    assert!(
        joined.contains(
            "# Recommendation pack shows performance of competing models even when using commercial data"
        ),
        "{joined}"
    );
    assert!(joined.contains("Body"), "{joined}");
}

#[test]
fn table_header_labels_with_aligned_rows_are_not_headings() {
    let mut title = span(0, 0, 200, "AI Packs");
    title.size = 22.;
    let headers = ["OCR", "Recommendation", "Product semantic search"];
    let rows = [
        [
            "Pack",
            "A solution that recognizes characters in images",
            "A solution that recommends products",
            "A solution for semantic search",
        ],
        [
            "Application",
            "Applicable to standardized documents and receipts",
            "Applicable to alternative product recommendations",
            "Applicable to unstructured text data",
        ],
    ];
    let mut spans = vec![title];
    for (i, text) in headers.iter().enumerate() {
        spans.push(span((100 + i * 200) as u32, 30, 90, text));
    }
    for (r, row) in rows.iter().enumerate() {
        for (i, text) in row.iter().enumerate() {
            let x = if i == 0 {
                0
            } else {
                (100 + (i - 1) * 200) as u32
            };
            spans.push(span(x, 50 + r as u32 * 20, 90, text));
        }
    }
    let md = annotate_headings(
        "# AI Packs\n\n# OCR\n\n# Recommendation\n\n# Product semantic search\n\nBody",
        &spans,
    );
    assert!(md.contains("# AI Packs"), "{md}");
    assert!(!md.contains("# OCR"), "{md}");
    assert!(!md.contains("# Recommendation"), "{md}");
    assert!(!md.contains("# Product semantic search"), "{md}");
}

#[test]
fn multirow_three_column_prose_is_not_a_column_heading() {
    let mut groups = Vec::new();
    for line in 0..4 {
        let mut row = Vec::new();
        for (column, text) in [
            "Left column paragraph",
            "Middle column paragraph",
            "Right column paragraph",
        ]
        .iter()
        .enumerate()
        {
            let mut span = span((column * 200) as u32, 30 + line * 15, 100, text);
            span.size = 10.;
            row.push(span);
        }
        groups.push(row);
    }
    assert!(
        column_heading_with_continuations(&groups, 0, 10.).is_none(),
        "{groups:?}"
    );
}

#[test]
fn three_column_labels_on_a_large_title_page_are_headings() {
    let mut title = span(0, 0, 250, "Program overview");
    title.size = 22.;
    let a = span(0, 30, 70, "Our Purpose");
    let b = span(200, 30, 70, "Our Mission");
    let c = span(400, 30, 70, "What We Do");
    let md = annotate_headings(
        "# Program overview\n\nOur Purpose\n\nOur Mission\n\nWhat We Do",
        &[title, a, b, c],
    );
    assert!(md.contains("# Program overview"));
    assert!(md.contains("Our Purpose"));
    assert!(md.contains("Our Mission"));
    assert!(md.contains("What We Do"));
}

#[test]
fn dense_small_bold_labels_are_not_all_headings() {
    let mut spans = vec![];
    let mut title = span(0, 0, 180, "Page title");
    title.size = 20.;
    title.bold = true;
    spans.push(title);
    let mut markdown = "# Page title\n\n".to_string();
    for i in 0..8 {
        let mut item = span(0, 30 + i * 15, 100, &format!("Small label {i}"));
        item.bold = true;
        spans.push(item);
        markdown.push_str(&format!("**Small label {i}**\n\n"));
    }
    spans.push(span(
        0,
        180,
        200,
        "This is the ordinary body paragraph for the page.",
    ));
    let md = annotate_headings(&markdown, &spans);
    assert!(md.contains("# Page title"));
    assert!(!md.contains("# Small label 0"), "{md}");
}

#[test]
fn caption_and_page_number_headings_are_demoted() {
    let md = annotate_headings(
        "# Figure 6.1.1: Survey results\n\n# 23\n\n# Real heading\n\nBody",
        &[],
    );
    assert!(!md.contains("# Figure 6.1.1"));
    assert!(!md.contains("# 23"));
    assert!(md.contains("# Real heading"), "{md}");
}

#[test]
fn numbered_heading_is_detected_without_a_font_size_jump() {
    let mut heading = span(0, 0, 100, "3. RECOLLECTION OF NATIONAL INITIATIVES");
    heading.size = 12.;
    let mut body = vec![
        span(0, 20, 100, "Body one"),
        span(0, 30, 100, "Body two"),
        span(0, 40, 100, "Body three"),
    ];
    for item in &mut body {
        item.size = 10.;
    }
    let md = render(vec![heading].into_iter().chain(body).collect());
    assert!(md.contains("# 3. RECOLLECTION OF NATIONAL INITIATIVES"));
}

#[test]
fn confident_spatial_table_accepts_short_header_and_long_rows() {
    let table = "| Column 1 | Column 2 | Column 3 |\n| --- | --- | --- |\n| Item 1-1 description with several words | Item 1-2 description with several words | Item 1-3 description with several words |\n| Item 2-1 description with several words | Item 2-2 description with several words | Item 2-3 description with several words |\n| Item 3-1 description with several words | Item 3-2 description with several words | Item 3-3 description with several words |";
    assert!(confident_spatial_table(table));
    let two_columns = "| Column 1 | Column 2 |\n| --- | --- |\n| Item 1-1 description with several words | Item 1-2 description with several words |\n| Item 2-1 description with several words | Item 2-2 description with several words |\n| Item 3-1 description with several words | Item 3-2 description with several words |";
    assert!(confident_spatial_table(two_columns));
    assert!(!confident_spatial_table(
        "| Left column content 0 | Right column content 0 |\n| --- | --- |\n| Left column content 1 | Right column content 1 |"
    ));
}

#[test]
fn borderless_multiline_table_keeps_wrapped_rows_inside_the_table() {
    let mut spans = Vec::new();
    for (i, text) in ["Column 1", "Column 2"].iter().enumerate() {
        spans.push(span((i * 300) as u32, 0, 80, text));
    }
    for row in 1..4 {
        let y = row as u32 * 20;
        let x = 0;
        spans.push(span(x, y, 200, &format!("Item {row}-1 description with several words")));
        spans.push(span(300, y, 200, &format!("Item {row}-2 description with several words")));
        if row != 1 {
            spans.push(span(300, y + 11, 20, &format!("value {row}")));
        }
    }
    let md = render(spans);
    assert!(md.contains("| Column 1 | Column 2 |"), "{md}");
    assert!(md.contains("Item 2-1 description with several words"), "{md}");
    assert!(md.contains("Item 3-1 description with several words"), "{md}");
    assert!(md.contains("value 3"), "{md}");
}

#[test]
fn sparse_header_table_keeps_empty_data_cells() {
    let md = render(vec![
        span(0, 0, 100, "Table 1 Results"),
        span(0, 30, 80, "Added cation"),
        span(160, 30, 150, "Settling rates"),
        span(0, 45, 30, "K+"),
        span(0, 60, 30, "Na+"),
        span(0, 75, 30, "Ca2+"),
    ]);
    assert!(md.contains("| Added cation | Settling rates |"), "{md}");
    assert!(md.contains("| K+ |  |"));
}

#[test]
fn heading_used_as_first_table_row_is_lifted() {
    let mut title = span(0, 0, 60, "6. ECO CIRCLE");
    title.bold = true;
    title.size = 18.;
    let mut rest = span(70, 0, 120, "COMPETENCE FRAMEWORK");
    rest.bold = true;
    rest.size = 18.;
    let md = annotate_headings(
        "| 6. ECO CIRCLE | COMPETENCE FRAMEWORK |\n| --- | --- |\n| A | B |",
        &[title, rest],
    );
    assert!(
        md.starts_with("# 6. ECO CIRCLE COMPETENCE FRAMEWORK\n\n| A | B |\n| --- | --- |"),
        "{md}"
    );
}

#[test]
fn larger_bold_run_is_recognized_beside_body_text() {
    let body = span(0, 0, 80, "Body");
    let mut heading = span(100, 0, 90, "Section heading");
    heading.bold = true;
    heading.size = 12.;
    let md = annotate_headings("Body\n\n**Section heading**", &[body, heading]);
    assert_eq!(md, "Body\n\n# Section heading");
}

#[test]
fn body_size_bold_line_is_a_heading() {
    let mut heading = span(0, 0, 100, "Section heading");
    heading.bold = true;
    let md = render(vec![heading, span(0, 15, 100, "Body text")]);
    assert!(md.starts_with("### Section heading\n\nBody text"));
}

#[test]
fn heading_may_span_many_word_runs() {
    let mut words = Vec::new();
    for (i, word) in ["Seven", "word", "heading", "with", "separate", "runs"]
        .into_iter()
        .enumerate()
    {
        let mut item = span((i * 15) as u32, 0, 12, word);
        item.bold = true;
        words.push(item);
    }
    words.push(span(0, 15, 100, "Body text"));
    let md = render(words);
    assert!(md.starts_with("### Seven word heading with separate runs\n\nBody text"));
}

#[test]
fn heading_does_not_absorb_the_next_baseline() {
    let mut heading = span(0, 0, 100, "Heading");
    heading.bold = true;
    heading.size = 12.;
    let mut body = span(0, 5, 100, "Body");
    body.size = 11.;
    let md = render(vec![heading, body]);
    assert!(md.starts_with("### Heading\n\nBody"));
}

#[test]
fn bold_markdown_lines_are_normalized_to_headings() {
    let mut heading = span(0, 0, 100, "Section heading");
    heading.bold = true;
    let md = annotate_headings("**Section heading**\n\nBody text", &[heading]);
    assert_eq!(md, "# Section heading\n\nBody text");
}

#[test]
fn duplicate_heading_spans_do_not_promote_a_later_table_fragment() {
    let mut top = span(0, 0, 100, "Version History");
    top.size = 16.;
    let mut section = span(0, 20, 100, "Version History");
    section.size = 16.;
    let mut body = span(0, 40, 100, "Body text");
    body.size = 10.;
    let spans = vec![top, section, body.clone(), body.clone(), body];
    let md = annotate_headings(
        "# Version History\n\n## Version History\n\n**Version History** **Change**\n\nBody text",
        &spans,
    );
    assert!(md.contains("**Version History** **Change**"), "{md}");
    assert_eq!(md.matches("Version History").count(), 3, "{md}");
    assert!(!md.contains("# Version History\n\nChange"), "{md}");
}

#[test]
fn inline_bold_heading_is_split_from_its_body() {
    let mut heading = span(0, 0, 100, "Section heading");
    heading.bold = true;
    let md = annotate_headings("**Section heading** Body text", &[heading]);
    assert_eq!(md, "# Section heading\n\nBody text");
}

#[test]
fn numbered_subheading_is_not_merged_into_preceding_heading() {
    let mut title = span(0, 0, 180, "Numerical differentiation");
    title.bold = true;
    title.size = 24.8;
    let mut sub = span(0, 30, 100, "3.1 Introduction");
    sub.bold = true;
    sub.size = 14.3;
    let mut body = span(0, 50, 200, "Body text");
    body.size = 10.;
    let spans = vec![title, sub, body.clone(), body.clone(), body];
    let md = annotate_headings(
        "# Numerical differentiation\n\n**3.1 Introduction**\n\nBody text",
        &spans,
    );
    assert!(
        md.contains("# Numerical differentiation\n\n# 3.1 Introduction"),
        "{md}"
    );
}

#[test]
fn body_size_bold_heading_is_found_in_a_mixed_column_row() {
    let mut left = span(0, 0, 120, "Left column body text");
    left.size = 10.9;
    let mut number = span(200, 0, 20, "B.1");
    number.bold = true;
    number.size = 10.9;
    let mut label = span(226, 0, 130, "Large Language Models");
    label.bold = true;
    label.size = 10.9;
    let mut right = span(200, 20, 140, "Following body text");
    right.size = 10.9;
    let spans = vec![
        left.clone(),
        number,
        label,
        right.clone(),
        left,
        right,
    ];
    let md = annotate_headings(
        "**B.1 Large Language Models**\n\nFollowing body text",
        &spans,
    );
    assert!(md.starts_with("# B.1 Large Language Models"), "{md}");
}

#[test]
fn consecutive_bold_table_labels_are_not_headings() {
    let mut title = span(0, 0, 200, "Promotional Materials");
    title.bold = true;
    title.size = 16.;
    let mut labels = Vec::new();
    for (row, text) in ["Messaging", "Events", "Goodies"].iter().enumerate() {
        let mut label = span(0, (20 + row * 10) as u32, 80, text);
        label.bold = true;
        label.size = 9.4;
        let mut cell = span(300, (20 + row * 10) as u32, 100, "Physical or digital");
        cell.size = 9.4;
        labels.push(label);
        labels.push(cell);
    }
    let mut body = span(0, 70, 200, "Get in contact with partners");
    body.size = 9.4;
    let spans = vec![
        title,
        labels[0].clone(),
        labels[1].clone(),
        labels[2].clone(),
        labels[3].clone(),
        labels[4].clone(),
        labels[5].clone(),
        body,
    ];
    let md = annotate_headings(
        "# Promotional Materials\n\n**Messaging**\n\n**Events**\n\n**Goodies**\n\nGet in contact with partners",
        &spans,
    );
    assert!(!md.contains("# Goodies"), "{md}");
    assert!(!md.contains("# Events"), "{md}");
    assert!(!md.contains("# Messaging"), "{md}");
}

#[test]
fn dangling_emphasis_continuation_joins_a_capitalized_heading() {
    let mut first = span(0, 0, 230, "9.5. Adapting to the New Normal: Changing");
    first.bold = true;
    first.size = 9.5;
    let mut second = span(0, 12, 100, "Business Models");
    second.bold = true;
    second.size = 9.5;
    let mut body = span(0, 30, 200, "In all survey phases");
    body.size = 9.5;
    let spans = vec![first, second, body.clone(), body];
    let md = annotate_headings(
        "**9.5. Adapting to the New Normal: Changing** **Business Models**\n\nIn all survey phases",
        &spans,
    );
    assert!(
        md.contains("# 9.5. Adapting to the New Normal: Changing Business Models"),
        "{md}"
    );
}

#[test]
fn subtle_nonbold_heading_is_preserved_between_body_sizes() {
    let mut title = span(0, 0, 160, "Narratives in Chuj");
    title.size = 14.;
    let mut body = span(0, 20, 220, "This collection of six narratives");
    body.size = 10.5;
    let mut section = span(0, 60, 180, "Introduction to the Texts");
    section.size = 12.5;
    let mut body2 = span(0, 80, 220, "Two of the stories are ultimately");
    body2.size = 10.5;
    let spans = vec![
        title,
        body.clone(),
        body.clone(),
        section,
        body2.clone(),
        body2,
    ];
    let md = annotate_headings(
        "# Narratives in Chuj\n\nThis collection of six narratives\n\nIntroduction to the Texts\n\nTwo of the stories are ultimately",
        &spans,
    );
    assert!(md.contains("# Introduction to the Texts"), "{md}");
}

#[test]
fn inline_bold_heading_is_split_from_paragraph_text() {
    let mut heading = span(0, 0, 300, "3.2.6. SDGs Dissemination in Social Media");
    heading.bold = true;
    heading.size = 12.;
    let mut body = span(0, 20, 220, "Information dissemination in the digital era");
    body.size = 12.;
    let md = annotate_headings(
        "Partnerships can be carried out formally. **3.2.6. SDGs Dissemination in Social Media** Information dissemination in the digital era",
        &[heading, body.clone(), body],
    );
    assert!(
        md.contains("# 3.2.6. SDGs Dissemination in Social Media"),
        "{md}"
    );
    assert!(md.contains("Partnerships can be carried out formally."), "{md}");
}

#[test]
fn page_header_is_demoted_only_when_another_heading_remains() {
    let mut header = span(0, 20, 180, "Jailed for Doing Business");
    header.bold = true;
    header.size = 10.;
    let mut title = span(0, 100, 220, "Executive Summary");
    title.bold = true;
    title.size = 30.;
    let spans = vec![header, title];
    let md = demote_page_headers(
        "# Jailed for Doing Business\n\nBody\n\n# Executive Summary",
        &spans,
        842.,
    );
    assert!(!md.contains("# Jailed for Doing Business"), "{md}");
    assert!(md.contains("# Executive Summary"), "{md}");
    let only = demote_page_headers("# Jailed for Doing Business\n\nBody", &spans, 842.);
    assert!(only.contains("# Jailed for Doing Business"), "{only}");
}

#[test]
fn uppercase_table_caption_is_not_a_heading() {
    let mut caption = span(0, 0, 240, "TABLE 22: COMMERCIAL LAWS WITH MANY CLAUSES");
    caption.bold = true;
    caption.size = 13.;
    let mut body = span(0, 20, 180, "Body text");
    body.size = 10.;
    let md = annotate_headings(
        "# TABLE 22: COMMERCIAL LAWS WITH MANY CLAUSES\n\nBody text",
        &[caption, body.clone(), body],
    );
    assert!(!md.contains("# TABLE 22"), "{md}");
}

#[test]
fn header_continuation_is_not_merged_into_numeric_data_row() {
    let md = merge_wrapped_md_tables(
        "| Number of | Number of |\n| --- | --- |\n| commune/ sangkat | candidates |\n| 1 | 1,652 |",
    );
    assert!(md.contains("| commune/ sangkat | candidates |"), "{md}");
    assert!(md.contains("| 1 | 1,652 |"), "{md}");
}

#[test]
fn caption_continuation_line_is_not_used_as_table_header() {
    let mut caption = span(0, 0, 160, "Table 2. Contents of Saccharometers");
    caption.size = 10.;
    let mut cont = span(200, 15, 80, "concentrations.");
    cont.size = 10.;
    let mut h1 = span(0, 30, 60, "Saccharometer");
    h1.size = 10.;
    let mut h2 = span(150, 30, 60, "DI Water");
    h2.size = 10.;
    let mut d1 = span(0, 45, 20, "1");
    d1.size = 10.;
    let mut d2 = span(150, 45, 40, "8 ml");
    d2.size = 10.;
    let mut d3 = span(0, 60, 20, "2");
    d3.size = 10.;
    let mut d4 = span(150, 60, 40, "12 ml");
    d4.size = 10.;
    let spans = vec![caption, cont, h1, h2, d1, d2, d3, d4];
    let tables = caption_tables(&spans);
    assert_eq!(tables.len(), 1, "{tables:?}");
    assert!(tables[0].contains("Saccharometer"), "{}", tables[0]);
    assert!(!tables[0].contains("concentrations"), "{}", tables[0]);
}

#[test]
fn centered_header_cells_align_with_left_aligned_data_columns() {
    let mut caption = span(0, 0, 160, "Table 1. Centered header");
    caption.size = 10.;
    let mut h1 = span(10, 20, 40, "Name");
    h1.size = 10.;
    let mut h2 = span(110, 20, 40, "Value");
    h2.size = 10.;
    let mut d1 = span(0, 35, 60, "Alpha");
    d1.size = 10.;
    let mut d2 = span(100, 35, 60, "10");
    d2.size = 10.;
    let mut d3 = span(0, 50, 60, "Beta");
    d3.size = 10.;
    let mut d4 = span(100, 50, 60, "20");
    d4.size = 10.;
    let spans = vec![caption, h1, h2, d1, d2, d3, d4];
    let tables = caption_tables(&spans);
    assert_eq!(tables.len(), 1, "{tables:?}");
    assert!(tables[0].contains("| Name | Value |"), "{}", tables[0]);
}

#[test]
fn leading_prose_row_moves_out_of_markdown_table() {
    let md = trim_table_leading_prose(
        "| *GreenComp* consists of 12 competences | organised into the four main areas below: |\n|---|---|\n| **Area** | **Competence** |\n| one | two |",
    );
    assert!(md.contains("*GreenComp* consists of 12 competences organised into the four main areas below:"), "{md}");
    assert!(md.contains("| **Area** | **Competence** |"), "{md}");
}

#[test]
fn date_only_heading_is_demoted() {
    let mut title = span(0, 0, 200, "Restrictions on Land Ownership");
    title.size = 25.;
    title.bold = true;
    let mut date = span(0, 40, 80, "June 2023");
    date.size = 15.;
    let mut body = span(0, 70, 200, "The Law Library of Congress");
    body.size = 10.5;
    let md = annotate_headings(
        "# Restrictions on Land Ownership\n\n### June 2023\n\nThe Law Library of Congress",
        &[title, date, body],
    );
    assert!(md.contains("\nJune 2023\n"), "{md}");
    assert!(!md.contains("### June 2023"), "{md}");
}

#[test]
fn ampersand_joins_two_headings() {
    let mut first = span(0, 0, 160, "WHY IT IS IMPORTANT");
    first.size = 16.;
    first.bold = true;
    let mut amp = span(0, 20, 8, "&");
    amp.size = 16.;
    let mut second = span(0, 40, 140, "WHAT YOU CAN DO");
    second.size = 16.;
    second.bold = true;
    let mut body = span(0, 70, 200, "Body text");
    body.size = 10.;
    let md = annotate_headings(
        "## WHY IT IS IMPORTANT\n\n&\n\n## WHAT YOU CAN DO\n\nBody text",
        &[first, amp, second, body.clone(), body],
    );
    assert!(md.contains("## WHY IT IS IMPORTANT & WHAT YOU CAN DO"), "{md}");
}

#[test]
fn small_bold_heading_continues_across_offset_baselines() {
    let mut left1 = span(0, 0, 200, "Left column body text that wraps");
    left1.size = 12.;
    let mut h1 = span(250, 2, 100, "Mitosis and");
    h1.size = 10.;
    h1.bold = true;
    let mut h2 = span(250, 18, 60, "Meiosis");
    h2.size = 10.;
    h2.bold = true;
    let mut left2 = span(0, 20, 220, "divided into three parts of the cycle");
    left2.size = 12.;
    let mut right2 = span(250, 30, 120, "Similiar processes");
    right2.size = 10.;
    let mut body = span(0, 50, 200, "More body text");
    body.size = 12.;
    let md = annotate_headings(
        "**Mitosis and** **Meiosis**\n\nSimiliar processes\n\nMore body text",
        &[left1, h1, h2, left2, right2, body],
    );
    assert!(md.contains("# Mitosis and Meiosis"), "{md}");
}

#[test]
fn large_wrapped_heading_is_promoted_as_one_line() {
    let mut h1 = span(0, 0, 300, "Upstage offers 3 AI packs that process unstructured information and data,");
    h1.size = 22.;
    let mut h2 = span(0, 30, 200, "making a tangible impact on your business");
    h2.size = 22.;
    let mut body1 = span(0, 60, 200, "Body text one");
    body1.size = 11.;
    let mut body2 = span(0, 75, 200, "Body text two");
    body2.size = 11.;
    let mut body3 = span(0, 90, 200, "Body text three");
    body3.size = 11.;
    let mut body4 = span(0, 105, 200, "Body text four");
    body4.size = 11.;
    let md = annotate_headings(
        "Upstage offers 3 AI packs that process unstructured information and data,\n\nmaking a tangible impact on your business\n\nBody text one\n\nBody text two",
        &[h1, h2, body1, body2, body3, body4],
    );
    assert!(
        md.contains("# Upstage offers 3 AI packs that process unstructured information and data, making a tangible impact on your business"),
        "{md}"
    );
}

#[test]
fn two_row_wide_table_above_caption_is_recovered() {
    let mut header = Vec::new();
    for (i, text) in ["ARC", "HellaSwag", "MMLU", "TruthfulQA", "Winogrande", "GSM8K"]
        .iter()
        .enumerate()
    {
        let mut s = span((i * 35) as u32, 0, 30, text);
        s.size = 8.;
        header.push(s);
    }
    let mut data = Vec::new();
    for (i, text) in ["0.06", "N/A", "0.15", "0.28", "N/A", "0.70"]
        .iter()
        .enumerate()
    {
        let mut s = span((i * 35) as u32, 14, 25, text);
        s.size = 8.;
        data.push(s);
    }
    let mut caption = span(0, 40, 300, "Table 9: Data contamination test results");
    caption.size = 10.;
    let mut spans = header;
    spans.extend(data);
    spans.push(caption);
    let tables = above_caption_tables(&spans);
    assert_eq!(tables.len(), 1, "{tables:?}");
    assert!(tables[0].0.contains("| ARC | HellaSwag | MMLU | TruthfulQA | Winogrande | GSM8K |"), "{}", tables[0].0);
    assert!(tables[0].0.contains("| 0.06 | N/A | 0.15 | 0.28 | N/A | 0.70 |"), "{}", tables[0].0);
}

#[test]
fn right_aligned_numeric_column_does_not_split_into_two_columns() {
    let mut caption = span(0, 0, 200, "Table: Accredited observers");
    caption.size = 9.;
    let mut header = vec![
        span(0, 20, 20, "No."),
        span(30, 20, 80, "Name of organization"),
        span(260, 20, 80, "Number of observers"),
    ];
    for s in &mut header {
        s.size = 9.;
    }
    let mut spans = vec![caption];
    spans.extend(header);
    let names = ["Alpha Organization", "Beta Organization", "Gamma Organization"];
    let values = ["17,266", "9,835", "711"];
    for (i, (name, value)) in names.iter().zip(values).enumerate() {
        let y = 35 + i as u32 * 15;
        let mut a = span(0, y, 12, &format!("{}", i + 1));
        let mut b = span(30, y, 120, name);
        let mut c = span(260 + (3 - value.len() as u32) * 2, y, 40, value);
        a.size = 9.;
        b.size = 9.;
        c.size = 9.;
        spans.extend([a, b, c]);
    }
    let tables = caption_tables(&spans);
    assert_eq!(tables.len(), 1, "{tables:?}");
    let lines: Vec<&str> = tables[0].lines().collect();
    assert!(lines[0].contains("| No. | Name of organization | Number of observers |"), "{}", tables[0]);
    for line in &lines {
        assert_eq!(line.matches('|').count(), 4, "{line}");
    }
}

#[test]
fn multi_level_centered_header_uses_data_columns() {
    let mut spans = Vec::new();
    let mut top = span(300, 0, 80, "Training Datasets");
    top.size = 8.;
    spans.push(top);
    let mut h2 = vec![
        span(100, 12, 50, "Properties"),
        span(210, 12, 50, "Instruction"),
        span(390, 12, 50, "Alignment"),
    ];
    for s in &mut h2 {
        s.size = 8.;
    }
    spans.extend(h2);
    let names = ["Alpaca-GPT4", "OpenOrca", "Synth. Math-Instruct", "Orca DPO Pairs", "Ultrafeedback Cleaned", "Synth. Math-Alignment"];
    let data_x = [180u32, 220, 275, 335, 400, 475];
    let data_w = [20u32, 25, 25, 25, 25, 25];
    for (name, (x, w)) in names.iter().zip(data_x.iter().zip(data_w)) {
        let center = x + w / 2;
        let nw = (name.len() as u32 * 4).min(70);
        let nx = center.saturating_sub(nw / 2);
        let mut s = span(nx, 26, nw, name);
        s.size = 8.;
        spans.push(s);
    }
    let rows = [
        ("Total # Samples", ["52K", "2.91M", "126K", "12.9K", "60.8K", "126K"]),
        ("Maximum # Samples Used", ["52K", "100K", "52K", "12.9K", "60.8K", "20.1K"]),
        ("Open Source", ["O", "O", "X", "O", "O", "X"]),
    ];
    for (ri, (label, values)) in rows.iter().enumerate() {
        let y = 40 + ri as u32 * 12;
        let mut l = span(85, y, 80, label);
        l.size = 8.;
        spans.push(l);
        for (value, (x, w)) in values.iter().zip(data_x.iter().zip(data_w)) {
            let mut v = span(*x, y, w, value);
            v.size = 8.;
            spans.push(v);
        }
    }
    let mut caption = span(0, 90, 300, "Table 1: Training datasets");
    caption.size = 10.;
    spans.push(caption);
    let tables = above_caption_tables(&spans);
    assert_eq!(tables.len(), 1, "{tables:?}");
    let table = &tables[0].0;
    assert!(table.contains("Alpaca-GPT4"), "{table}");
    assert!(table.contains("OpenOrca"), "{table}");
    assert!(table.contains("Total # Samples"), "{table}");
    assert!(table.lines().all(|line| line.matches('|').count() == 8), "{table}");
}

#[test]
fn spaced_toc_dot_leaders_are_joined() {
    assert_eq!(normalize_text("Chapter 1 . . . . . . . 5"), "Chapter 1 ....... 5");
    assert_eq!(normalize_text("Sentence. Next"), "Sentence. Next");
}

#[test]
fn two_column_blocks_are_reordered_left_to_right() {
    let mut spans = Vec::new();
    for i in 0..6 {
        let mut l = span(20, (i * 15) as u32, 120, &format!("Left paragraph line {i}"));
        l.size = 10.;
        let mut r = span(300, (i * 15) as u32, 120, &format!("Right paragraph line {i}"));
        r.size = 10.;
        spans.push(l);
        spans.push(r);
    }
    let markdown = "Right paragraph line 0\n\nLeft paragraph line 0\n\nRight paragraph line 1\n\nLeft paragraph line 1";
    let out = reorder_columns(markdown, &spans, 500.);
    assert!(
        out.find("Left paragraph line 0").unwrap() < out.find("Right paragraph line 0").unwrap(),
        "{out}"
    );
}

#[test]
fn superscript_suffix_joins_heading() {
    let mut head = span(100, 30, 60, "SOTA");
    head.size = 23.;
    let mut sup = span(162, 24, 8, "2");
    sup.size = 9.;
    let mut body = span(100, 60, 200, "Body text");
    body.size = 10.;
    let md = annotate_headings("# SOTA\n\nBody text", &[head, sup, body.clone(), body]);
    assert!(md.starts_with("# SOTA 2"), "{md}");
}

#[test]
fn standalone_section_number_joins_title() {
    let mut number = span(140, 20, 20, "4");
    number.size = 24.8;
    number.bold = true;
    let mut title = span(140, 50, 120, "Basis Fields");
    title.size = 17.2;
    title.bold = true;
    let mut body = span(140, 80, 200, "Body text");
    body.size = 10.9;
    let md = annotate_headings("## Basis Fields\n\nBody text", &[number, title, body.clone(), body]);
    assert!(md.starts_with("## 4 Basis Fields"), "{md}");
}

#[test]
fn table_caption_continuation_is_not_a_heading() {
    let mut caption = span(60, 20, 300, "Table 1: Percentage of Government Positions Held by Women During the");
    caption.size = 10.;
    caption.bold = true;
    let mut cont = span(45, 32, 200, "Presidencies of Corazon Aquino and Fidel Ramos");
    cont.size = 10.;
    cont.bold = true;
    let mut body = span(60, 60, 200, "Body text");
    body.size = 9.;
    let md = annotate_headings(
        "Table 1: Percentage of Government Positions Held by Women During the\n\n## Presidencies of Corazon Aquino and Fidel Ramos\n\nBody text",
        &[caption, cont, body.clone(), body],
    );
    assert!(!md.contains("# Presidencies"), "{md}");
}

#[test]
fn top_page_header_with_page_number_is_demoted_but_plain_title_is_kept() {
    let mut header = span(90, 75, 150, "Chapter 3. Numerical differentiation");
    header.size = 10.;
    let mut pageno = span(500, 75, 10, "35");
    pageno.size = 10.;
    let mut heading = span(90, 200, 120, "3.7.3 Formulae");
    heading.size = 14.;
    let md = demote_page_headers(
        "# Chapter 3. Numerical differentiation\n\n# 3.7.3 Formulae",
        &[header, pageno, heading.clone(), heading],
        842.,
    );
    assert!(!md.contains("# Chapter 3"), "{md}");
    let mut title = span(60, 65, 150, "Field Guide 60");
    title.size = 10.;
    let mut body = span(60, 100, 200, "Body text");
    body.size = 10.;
    let md2 = demote_page_headers("# Field Guide 60\n\n# 1. Scope", &[title, body], 842.);
    assert!(md2.contains("# Field Guide 60"), "{md2}");
}

#[test]
fn normalize_pdf_hyphenation_and_ligatures() {
    assert_eq!(
        normalize_text("ar\u{00ad}e \u{fb01}eld o\u{fb03}ce"),
        "are field office"
    );
    assert_eq!(
        normalize_text("1\u{2212}2\u{00a0}units\u{200b}"),
        "1-2 units"
    );
    assert_eq!(
        normalize_text("ar\u{00ad}\n\ne \u{00ad}symmetric"),
        "are symmetric"
    );
}

#[test]
fn japanese_words_do_not_gain_spaces() {
    assert_eq!(
        render(vec![span(0, 0, 20, "日本"), span(22, 0, 30, "語&英語")]),
        "日本語&英語"
    );
}
#[test]
fn wide_caption_does_not_erase_columns() {
    let md = render(vec![
        span(0, 0, 160, "Totals"),
        span(0, 15, 50, "A|B"),
        span(100, 15, 20, "Price"),
        span(0, 30, 60, "Blue widget"),
        span(100, 30, 20, "20"),
    ]);
    assert!(md.contains("| A\\|B | Price |"));
    assert!(md.contains("| Blue widget | 20 |"));
}
#[test]
fn read_prose_down_each_column() {
    let mut words = vec![];
    for i in 0..5 {
        words.push(span(0, i * 15, 120, &format!("Left column content {i}")));
        words.push(span(160, i * 15, 120, &format!("Right column content {i}")));
    }
    let md = render(words);
    assert!(md.find("Left column content 4").unwrap() < md.find("Right column content 0").unwrap());
    assert!(!md.contains("| ---"));
}
#[test]
fn list_markers_are_not_tables() {
    let md = render(vec![
        span(0, 0, 5, "•"),
        span(30, 0, 60, "First"),
        span(0, 15, 5, "•"),
        span(30, 15, 60, "Second"),
    ]);
    assert!(!md.contains("| ---"));
}
#[test]
fn page_filter_clips_to_bounds_without_enumerating_unavailable_pages() {
    let mut cfg = Config {
        range: Some("2-999999999,3,1".into()),
        ..Default::default()
    };
    assert_eq!(cfg.pages(3).unwrap(), [1, 2, 3]);
    for wrong in ["-1", "0", "10", "2-1", "1,x"] {
        cfg.range = Some(wrong.into());
        assert!(cfg.pages(3).is_err());
    }
}
#[test]
fn read_wrapped_nodes_annotations_and_hidden_layers() {
    let g = drawio::parse(include_str!("../tests/data/architecture.drawio"))
        .unwrap()
        .remove(0);
    assert_eq!(g.nodes.len(), 3);
    assert_eq!(g.nodes[1].parent.as_deref(), Some("v"));
    assert_eq!(g.nodes[1].service, "Amazon EC2");
    assert_eq!(g.edges[0].label, "TCP:5432");
    assert!(g.edges[0].dashed);
    assert!(!g.markdown().contains("Invisible"));
}
#[test]
fn read_compressed_sheet_and_skip_unresolved_edges_in_mermaid() {
    use base64::{engine::general_purpose::STANDARD, Engine};
    use std::io::Write;
    let raw="<mxGraphModel><root><mxCell id='1' vertex='1' value='申請'/><mxCell id='2' edge='1' source='1'/></root></mxGraphModel>";
    let mut z = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
    z.write_all(raw.replace('<', "%3C").as_bytes()).unwrap();
    let code = STANDARD.encode(z.finish().unwrap());
    let md = drawio::parse(&format!("<mxfile><diagram>{code}</diagram></mxfile>"))
        .unwrap()
        .remove(0)
        .markdown();
    assert!(md.contains("申請"));
    assert!(md.contains("不明"));
    assert!(!md.contains("-->"));
}
#[test]
fn formatting_runs_do_not_split_identifiers() {
    let g=drawio::parse(r#"<mxGraphModel><root><mxCell id="x" vertex="1" style="html=1" value="&lt;span&gt;XYZ&lt;/span&gt;&lt;b&gt;123&lt;/b&gt;&lt;br&gt;Unit"/></root></mxGraphModel>"#).unwrap();
    assert_eq!(g[0].nodes[0].label, "XYZ123 Unit");
}
#[test]
fn reject_cycles() {
    assert!(
        drawio::parse("<mxGraphModel><root><mxCell id='a' parent='a'/></root></mxGraphModel>")
            .is_err()
    );
}
#[test]
fn a_bend_survives_hundreds_of_unrelated_strokes() {
    let mut g = Geometry::default();
    for bbox in [[0., 0., 20., 20.], [90., 100., 110., 120.]] {
        g.nodes.push(Node {
            label: "Box".into(),
            bbox: Some(bbox),
            ..Default::default()
        });
    }
    g.lines.push((vec![[20., 10.], [100., 10.]], false));
    g.lines.push((vec![[100., 10.], [100., 100.]], false));
    g.heads.push(([100., 100.], [100., 94.]));
    for i in 0..400 {
        let y = 200. + 10. * i as f64;
        g.lines.push((vec![[0., y], [40., y]], false));
    }
    let d = g.recover("raster", &[], 1.).unwrap();
    assert_eq!(d.edges.len(), 1);
    assert_eq!(d.edges[0].direction, "forward");
    assert_eq!(d.edges[0].points.len(), 3);
}
#[test]
fn an_intersection_without_an_endpoint_is_not_a_junction() {
    let mut g = Geometry::default();
    for (x, y) in [(0., 50.), (200., 50.), (100., 0.), (100., 100.)] {
        g.nodes.push(Node {
            label: "n".into(),
            bbox: Some([x, y, x + 20., y + 20.]),
            ..Default::default()
        });
    }
    g.lines = vec![
        (vec![[20., 60.], [200., 60.]], false),
        (vec![[110., 20.], [110., 100.]], false),
    ];
    let graph = g.recover("vector", &[], 1.).unwrap();
    assert_eq!(graph.edges.len(), 2);
    assert_eq!(graph.nodes.len(), 4);
}
