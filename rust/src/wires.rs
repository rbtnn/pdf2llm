//! Join strokes only where an endpoint touches a stroke. A crossing is not a junction.
use crate::graph::{direction, distance, segment, Edge, Node, Point};

#[derive(Clone, Copy)]
struct Terminal {
    wire: usize,
    last: bool,
    node: usize,
    arrow: bool,
}
type Wire = (Vec<Point>, bool);
fn find(roots: &mut [usize], mut i: usize) -> usize {
    while roots[i] != i {
        roots[i] = roots[roots[i]];
        i = roots[i];
    }
    i
}
fn attach(p: Point, pts: &[Point], tolerance: f64) -> bool {
    pts.windows(2).any(|s| segment(p, s[0], s[1]) <= tolerance)
}

pub fn trace(
    lines: Vec<Wire>,
    nodes: &[Node],
    scale: f64,
    endpoint: impl Fn(Point, Point) -> (Option<usize>, bool),
    allow_plain: bool,
) -> (Vec<Edge>, Vec<Node>, bool) {
    let mut edges = vec![];
    let mut junctions = vec![];
    let mut uncertain = false;
    let tol = 1.65 * scale;
    let lines: Vec<_> = lines
        .into_iter()
        .filter(|(p, _)| {
            (2..=128).contains(&p.len()) && distance(p[0], p[p.len() - 1]) > 3. * scale
        })
        .collect();
    // The previous all-or-nothing cap discarded every bend in dense pages.
    // Reject remote segments by their bounding boxes before exact projection.
    let envelopes: Vec<_> = lines
        .iter()
        .map(|(pts, _)| {
            let mut b = [
                f64::INFINITY,
                f64::INFINITY,
                f64::NEG_INFINITY,
                f64::NEG_INFINITY,
            ];
            for &[x, y] in pts {
                b[0] = b[0].min(x - tol);
                b[1] = b[1].min(y - tol);
                b[2] = b[2].max(x + tol);
                b[3] = b[3].max(y + tol);
            }
            b
        })
        .collect();
    let mut roots: Vec<_> = (0..lines.len()).collect();
    let mut terminals = Vec::new();
    let mut joins = vec![Vec::new(); lines.len()];
    for (i, (pts, dash)) in lines.iter().enumerate() {
        let end = pts.len() - 1;
        for (p, q, last) in [(pts[0], pts[1], false), (pts[end], pts[end - 1], true)] {
            let (node, arrow) = endpoint(p, q);
            if let Some(n) = node {
                terminals.push(Terminal {
                    wire: i,
                    last,
                    node: n,
                    arrow,
                });
                continue;
            }
            if arrow {
                uncertain = true;
                continue;
            }
            for (j, (other, d)) in lines.iter().enumerate() {
                let [l, t, r, b] = envelopes[j];
                if i == j || d != dash || p[0] < l || p[0] > r || p[1] < t || p[1] > b {
                    continue;
                }
                // In dense raster art, tightly spaced parallel rules must not
                // form an accidental bus. Require a real corner at a bend.
                if lines.len() > 360 && other.len() == 2 && pts.len() == 2 {
                    let parallel = (pts[0][0] == pts[1][0]) == (other[0][0] == other[1][0]);
                    if parallel && distance(p, other[0]).min(distance(p, other[1])) > 1.0 {
                        continue;
                    }
                }
                if !attach(p, other, tol) {
                    continue;
                }
                let a = find(&mut roots, i);
                let b = find(&mut roots, j);
                if a != b {
                    roots[b] = a;
                    joins[i].push((j, p));
                    joins[j].push((i, p));
                }
            }
        }
    }
    let mut groups = vec![Vec::new(); lines.len()];
    for t in terminals {
        groups[find(&mut roots, t.wire)].push(t);
    }
    for group in groups {
        let arrows = group.iter().filter(|t| t.arrow).count();
        if group.len() < 2 {
            uncertain |= arrows > 0;
            continue;
        }
        if arrows == 0 && !allow_plain {
            continue;
        }
        if group.len() > 2 {
            if arrows == 0 {
                continue;
            }
            let id = format!("n{}", nodes.len() + junctions.len() + 1);
            let mut seen = std::collections::HashSet::new();
            for t in &group {
                if !seen.insert(t.node) {
                    continue;
                }
                let (mut points, dashed) = lines[t.wire].clone();
                if t.last {
                    points.reverse();
                }
                edges.push(Edge {
                    source: nodes[t.node].id.clone(),
                    target: id.clone(),
                    resolved: true,
                    direction: direction(t.arrow, false),
                    dashed,
                    points,
                    ..Default::default()
                });
            }
            if seen.len() == 1 {
                edges.pop();
                continue;
            }
            junctions.push(Node {
                id,
                label: "共通の接続線（リソースではない）".into(),
                shape: "junction".into(),
                ..Default::default()
            });
            continue;
        }
        let (a, b) = (&group[0], &group[1]);
        if a.node == b.node {
            continue;
        }
        let (mut points, dashed) = lines[a.wire].clone();
        if a.last {
            points.reverse();
        }
        if a.wire != b.wire {
            // Walk the acyclic join graph to keep the bends for caption matching.
            let mut prev = vec![None; lines.len()];
            let mut queue = vec![a.wire];
            while let Some(k) = queue.pop() {
                if k == b.wire {
                    break;
                }
                for &(next, p) in &joins[k] {
                    if next != a.wire && prev[next].is_none() {
                        prev[next] = Some((k, p));
                        queue.push(next);
                    }
                }
            }
            let mut chain = vec![];
            let mut curr = b.wire;
            while let Some((k, p)) = prev[curr] {
                chain.push((curr, p));
                curr = k;
            }
            for (k, p) in chain.into_iter().rev() {
                let path = &lines[k].0;
                if distance(p, path[0]) < distance(p, path[path.len() - 1]) {
                    points.extend_from_slice(&path[1..]);
                } else {
                    points.extend(path[..path.len() - 1].iter().rev());
                }
            }
        }
        if distance(points[0], points[points.len() - 1]) < 8. * scale {
            continue;
        }
        edges.push(Edge {
            source: nodes[a.node].id.clone(),
            target: nodes[b.node].id.clone(),
            resolved: true,
            direction: direction(a.arrow, b.arrow),
            dashed,
            points,
            ..Default::default()
        });
    }
    (edges, junctions, uncertain)
}
