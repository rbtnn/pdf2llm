use super::layout::parse;

fn page(lines: &str) -> String {
    let xml = format!(
        r#"<pdf2xml><page><fontspec id="0" size="10" family="Regular"/>{lines}</page></pdf2xml>"#
    );
    parse(&xml).unwrap().remove(0)
}

fn span(x: usize, y: usize, w: usize, text: &str) -> String {
    format!(r#"<text top="{y}" left="{x}" width="{w}" height="10" font="0">{text}</text>"#)
}

#[test]
fn japanese_and_nested_text() {
    let lines = span(0, 0, 20, "日本") + &span(22, 0, 30, "<b>語</b>&amp;英語");
    assert_eq!(page(&lines), "日本語&英語");
}

#[test]
fn wide_caption_does_not_erase_columns() {
    let lines = span(0, 0, 160, "Totals")
        + &span(0, 15, 50, "A|B")
        + &span(100, 15, 20, "Price")
        + &span(0, 30, 60, "Blue widget")
        + &span(100, 30, 20, "20");
    let md = page(&lines);
    assert!(md.contains("| A\\|B | Price |"));
    assert!(md.contains("| Blue widget | 20 |"));
}

#[test]
fn read_prose_down_each_column() {
    let mut xml = String::new();
    for i in 0..5 {
        xml += &span(0, 15 * i, 120, &format!("Left column content {i}"));
        xml += &span(160, 15 * i, 120, &format!("Right column content {i}"));
    }
    let md = page(&xml);
    assert!(md.find("Left column content 4").unwrap() < md.find("Right column content 0").unwrap());
    assert!(!md.contains("| ---"));
}

#[test]
fn list_markers_are_not_tables() {
    let lines = span(0, 0, 5, "•")
        + &span(30, 0, 60, "First")
        + &span(0, 15, 5, "•")
        + &span(30, 15, 60, "Second");
    assert!(!page(&lines).contains('|'));
}

#[test]
fn malformed_or_pageless_xml_is_an_error() {
    assert!(parse("<pdf2xml/>").is_err());
    assert!(parse("<page>").is_err());
}
