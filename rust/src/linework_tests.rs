use crate::{
    graph::{Geometry, Node},
    layout::Span,
    linework::{frames, raster, Rule, Stroke},
};
use image::{Rgb, RgbImage};

fn text(x: f64, y: f64, s: &str) -> Span {
    Span {
        x,
        y,
        right: x + 28.,
        size: 10.,
        bold: false,
        mono: false,
        id: None,
        text: s.into(),
        confidence: None,
    }
}
fn frame(im: &mut RgbImage, bb: [u32; 4], color: [u8; 3], dashed: bool) {
    let [l, t, r, b] = bb;
    for x in l..=r {
        if !dashed || (x - l) % 14 < 8 {
            for y in [t, b] {
                im.put_pixel(x, y, Rgb(color));
            }
        }
    }
    for y in t..=b {
        if !dashed || (y - t) % 14 < 8 {
            for x in [l, r] {
                im.put_pixel(x, y, Rgb(color));
            }
        }
    }
}
#[test]
fn infer_nested_groups_from_monochrome_and_dashed_borders_without_icons() {
    let mut im = RgbImage::from_pixel(610, 340, Rgb([255; 3]));
    frame(&mut im, [18, 18, 592, 317], [100; 3], true);
    frame(&mut im, [54, 110, 230, 210], [44; 3], false);
    frame(&mut im, [361, 110, 537, 210], [44; 3], false);
    let mut g = Geometry {
        rules: raster(&im),
        ..Default::default()
    };
    frames(&mut g, 1.);
    assert_eq!(g.rules.iter().filter(|s| s.frame_side).count(), 12);
    let diagram = g
        .recover(
            "raster",
            &[
                text(25., 30., "Group"),
                text(100., 145., "Alpha"),
                text(420., 145., "Beta"),
            ],
            1.,
        )
        .unwrap();
    assert!(diagram.edges.is_empty());
    let outer = diagram.nodes.iter().find(|n| n.label == "Group").unwrap();
    assert!(outer.outline.as_ref().unwrap().dashed);
    assert_eq!(
        diagram
            .nodes
            .iter()
            .filter(|n| n.parent.as_ref() == Some(&outer.id))
            .count(),
        2
    );
}
#[test]
fn distinguish_crossing_wires_from_sides_and_keep_unlinked_evidence() {
    let mut g = Geometry::default();
    let mut side = Rule::new([50., 20.], [50., 240.], Stroke::default());
    side.frame_side = true;
    g.rules.push(side);
    g.lines.push((vec![[50., 50.], [50., 170.]], false));
    g.lines.push((vec![[12., 100.], [130., 100.]], false));
    crate::linework::filter_wires(&mut g, 1.);
    assert_eq!(g.lines.len(), 1);
    assert_eq!(g.lines[0].0[0], [12., 100.]);
    assert_eq!(g.rules.len(), 1);
}

#[test]
fn borderless_diagram_dashes_are_not_joined_across_a_single_break() {
    let mut im = RgbImage::from_pixel(270, 120, Rgb([255; 3]));
    for x in 10..250 {
        if x % 12 < 7 {
            im.put_pixel(x, 25, Rgb([20, 60, 145]));
        }
        if !(125..130).contains(&x) {
            im.put_pixel(x, 70, Rgb([0; 3]));
        }
    }
    let rules = raster(&im);
    assert_eq!(rules.iter().filter(|r| r.stroke.dashed).count(), 1);
    let dashed = rules.iter().find(|r| r.stroke.dashed).unwrap();
    assert_eq!(dashed.stroke.color, "#143C91");
    assert!(!dashed.frame_side);
}
#[test]
fn intersecting_frames_do_not_own_the_same_icon_by_accident() {
    let mut g = Geometry::default();
    for bb in [[0., 0., 160., 160.], [85., 50., 310., 230.]] {
        g.nodes.push(Node {
            bbox: Some(bb),
            shape: "frame".into(),
            outline: Some(Stroke::default()),
            ..Default::default()
        });
    }
    g.nodes.push(Node {
        service: "Example".into(),
        bbox: Some([90., 60., 110., 80.]),
        ..Default::default()
    });
    let diagram = g.recover("raster", &[], 1.).unwrap();
    assert!(diagram
        .nodes
        .iter()
        .find(|n| n.service == "Example")
        .unwrap()
        .parent
        .is_none());
}

#[test]
fn an_open_frame_and_a_flat_table_are_not_graphs() {
    let mut im = RgbImage::from_pixel(300, 220, Rgb([255; 3]));
    frame(&mut im, [20, 20, 280, 200], [0; 3], false);
    for y in 0..220 {
        im.put_pixel(280, y, Rgb([255; 3]));
    }
    let mut g = Geometry {
        rules: raster(&im),
        ..Default::default()
    };
    frames(&mut g, 1.);
    assert!(g.nodes.is_empty());
    let mut grid = Geometry::default();
    for x in [10., 80., 150.] {
        for y in [10., 60.] {
            grid.nodes.push(Node {
                bbox: Some([x, y, x + 70., y + 50.]),
                label: "Cell".into(),
                outline: Some(Stroke::default()),
                ..Default::default()
            });
        }
    }
    assert!(grid.recover("vector", &[], 1.).is_none());
}
#[test]
fn separate_vector_segments_close_a_frame_without_joining_nearby_unrelated_lines() {
    let mut g = Geometry::default();
    for (a, b) in [
        ([20., 30.], [170., 30.]),
        ([170., 110.], [20., 110.]),
        ([20., 30.], [20., 110.]),
        ([170., 110.], [170., 30.]),
        ([220., 30.], [400., 30.]),
    ] {
        g.rules.push(Rule::new(
            a,
            b,
            Stroke {
                color: "#345678".into(),
                dashed: false,
                width: 1.5,
            },
        ));
    }
    frames(&mut g, 1.);
    assert_eq!(g.nodes.len(), 1);
    assert_eq!(g.nodes[0].bbox, Some([20., 30., 170., 110.]));
    assert!(!g.rules[4].frame_side);
}
