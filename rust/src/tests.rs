use super::{
    document::Config,
    drawio,
    graph::{Geometry, Node},
    layout::{render, Span},
};
fn span(x: u32, y: u32, w: u32, s: &str) -> Span {
    Span {
        x: x as f64,
        y: y as f64,
        right: (x + w) as f64,
        size: 10.,
        bold: false,
        mono: false,
        text: s.into(),
        confidence: None,
    }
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
fn reject_cycles() {
    assert!(
        drawio::parse("<mxGraphModel><root><mxCell id='a' parent='a'/></root></mxGraphModel>")
            .is_err()
    );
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
