//! Editable diagrams: read XML and metadata only, never execute SVG or follow URLs.
use crate::{
    graph::{direction, Diagram, Edge, Node},
    Result,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use flate2::read::{DeflateDecoder, ZlibDecoder};
use roxmltree::Document;
use std::{
    collections::{HashMap, HashSet},
    io::Read,
};
const LIMIT: usize = 16 * 1024 * 1024;
fn inflate(input: impl Read) -> Result<String> {
    let mut data = String::new();
    input
        .take((LIMIT + 1) as u64)
        .read_to_string(&mut data)
        .map_err(|e| e.to_string())?;
    if data.len() > LIMIT {
        return Err("draw.io payload exceeds 16 MiB".into());
    }
    Ok(data)
}
fn decode(text: &str) -> Result<String> {
    let text = text.trim().trim_start_matches('\u{feff}');
    if !text.starts_with('%') {
        return Ok(text.into());
    }
    let mut data = Vec::with_capacity(text.len());
    let mut iter = text.bytes();
    while let Some(byte) = iter.next() {
        if byte == b'%' {
            let mut hex = || {
                iter.next()
                    .and_then(|b| (b as char).to_digit(16))
                    .ok_or("invalid draw.io percent encoding")
            };
            data.push((hex()? * 16 + hex()?) as u8);
        } else {
            data.push(byte);
        }
    }
    String::from_utf8(data).map_err(|e| e.to_string())
}
pub fn embedded_png(bytes: &[u8]) -> Result<Option<String>> {
    if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Ok(None);
    }
    let mut data = &bytes[8..];
    while data.len() >= 12 {
        let n = u32::from_be_bytes(data[..4].try_into().unwrap()) as usize;
        let chunk = data.get(8..8 + n).ok_or("short PNG chunk")?;
        let ty = &data[4..8];
        if n <= LIMIT && (ty == b"tEXt" || ty == b"zTXt") {
            if let Some(i) = chunk.iter().position(|b| *b == 0) {
                if &chunk[..i] == b"mxfile" || &chunk[..i] == b"mxGraphModel" {
                    let raw = if ty == b"zTXt" {
                        inflate(ZlibDecoder::new(chunk.get(i + 2..).ok_or("short zTXt")?))?
                    } else {
                        String::from_utf8_lossy(&chunk[i + 1..]).into_owned()
                    };
                    return decode(&raw).map(Some);
                }
            }
        }
        data = data.get(n + 12..).ok_or("missing PNG checksum")?;
    }
    Ok(None)
}
fn clean(s: &str, html: bool) -> String {
    let mut text = String::new();
    let mut rest = s;
    if html {
        while let Some((before, tail)) = rest.split_once('<') {
            text.push_str(before);
            let Some((tag, next)) = tail.split_once('>') else {
                text.push('<');
                rest = tail;
                break;
            };
            // Font and emphasis runs may split an identifier in the middle.
            let name = tag
                .trim_matches('/')
                .split_ascii_whitespace()
                .next()
                .unwrap_or("")
                .to_ascii_lowercase();
            if matches!(
                name.as_str(),
                "br" | "p" | "div" | "li" | "tr" | "td" | "hr"
            ) {
                text.push(' ');
            }
            if !tag.starts_with(|c: char| c.is_ascii_alphabetic() || c == '/' || c == '!') {
                text.push('<');
                text.push_str(tag);
                text.push('>');
            }
            rest = next;
        }
    }
    text.push_str(rest);
    if html {
        text = text
            .replace("&nbsp;", " ")
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&quot;", "\"")
            .replace("&amp;", "&");
    }
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}
fn service(icon: &str) -> String {
    if !icon.starts_with("mxgraph.aws") {
        return String::new();
    }
    let key = icon.rsplit('.').next().unwrap_or("");
    match key {
        "ec2" | "elastic_compute_cloud" => "Amazon EC2",
        "ec2_instance" => "EC2 Instance",
        "lambda" => "AWS Lambda",
        "s3" | "simple_storage_service" => "Amazon S3",
        "rds" | "relational_database_service" => "Amazon RDS",
        "dynamodb" => "Amazon DynamoDB",
        "cloudfront" => "Amazon CloudFront",
        "route_53" | "route53" => "Amazon Route 53",
        "api_gateway" => "Amazon API Gateway",
        "application_load_balancer" => "Application Load Balancer",
        "network_load_balancer" => "Network Load Balancer",
        "group_vpc" | "group_vpc2" | "vpc" => "VPC",
        "group_security_group" => "Security Group",
        "group_account" => "AWS Account",
        "group_aws_cloud_alt" => "AWS Cloud",
        "group_on_premise" | "group_on_premises" => "On-premises",
        "group_aws_step_functions_workflow" => "AWS Step Functions Workflow",
        "container_1" => "Container",
        "dataCenter" | "data_center" => "Data Center",
        "endpoints" => "VPC Endpoints",
        "ecs_service" => "Amazon ECS Service",
        "transit_gateway_attachment" => "Transit Gateway Attachment",
        "cloudwatch_2" => "Amazon CloudWatch",
        "ecr" => "Amazon ECR",
        "access_analyzer" => "IAM Access Analyzer",
        "vpc_network_access_analyzer" => "VPC Network Access Analyzer",
        "personal_health_dashboard" => "AWS Personal Health Dashboard",
        "budgets_2" => "AWS Budgets",
        "glue_crawlers" => "AWS Glue Crawlers",
        "glue_data_catalog" => "AWS Glue Data Catalog",
        "endpoint" => "VPC Endpoint",
        "group_private_subnet" => "Private Subnet",
        "group_public_subnet" => "Public Subnet",
        "group_availability_zone" => "Availability Zone",
        "group_aws_cloud" => "AWS Cloud",
        "group_region" => "Region",
        "nat_gateway" => "NAT Gateway",
        "internet_gateway" => "Internet Gateway",
        "ecs" => "Amazon ECS",
        "eks" => "Amazon EKS",
        "sqs" => "Amazon SQS",
        "sns" => "Amazon SNS",
        "cognito" => "Amazon Cognito",
        _ => return crate::bitmap::service_name(key).unwrap_or_else(|| icon.to_owned()),
    }
    .into()
}
struct Cell<'a> {
    id: &'a str,
    parent: &'a str,
    style: HashMap<&'a str, &'a str>,
    label: String,
    xml: roxmltree::Node<'a, 'a>,
}
// A draw.io frame can be a sibling, not an XML parent. Compare only boxes
// in the same coordinate system. Do not force a choice between overlapping frames.
fn infer_frames(nodes: &mut [Node], layers: &HashMap<&str, &str>) {
    let frames: Vec<_> = nodes
        .iter()
        .enumerate()
        .filter_map(|(i, n)| {
            if n.parent.is_some()
                || !n.shape.starts_with("mxgraph.aws")
                || !n.shape.contains(".group_")
            {
                return None;
            }
            let b = n.bbox?;
            Some((i, b))
        })
        .collect();
    if frames.len().saturating_mul(nodes.len()) > 3_000_000 {
        return;
    }
    let contains = |outer: [f64; 4], inner: [f64; 4]| {
        let [l, t, r, b] = outer;
        let [x, y, u, v] = inner;
        x >= l - 0.5
            && y >= t - 0.5
            && u <= r + 0.5
            && v <= b + 0.5
            && u > x
            && v > y
            && (r - l) * (b - t) > (u - x) * (v - y) * 1.01
    };
    for i in 0..nodes.len() {
        if nodes[i].parent.is_some() {
            continue;
        }
        let Some(inner) = nodes[i].bbox else { continue };
        let mut best = None;
        for &(j, b) in &frames {
            if layers.get(nodes[i].id.as_str()) != layers.get(nodes[j].id.as_str())
                || !contains(b, inner)
            {
                continue;
            }
            match best {
                None => best = Some((j, b)),
                Some((_, old)) if contains(old, b) => best = Some((j, b)),
                Some((_, old)) if contains(b, old) => (),
                _ => {
                    best = None;
                    break;
                }
            }
        }
        if let Some((j, _)) = best {
            nodes[i].inferred_parent = Some(nodes[j].id.clone());
        }
    }
}

fn line_points(c: &Cell<'_>) -> Vec<[f64; 2]> {
    let point = |role: &str| -> Option<[f64; 2]> {
        let n = c
            .xml
            .descendants()
            .find(|n| n.has_tag_name("mxPoint") && n.attribute("as") == Some(role))?;
        Some([
            n.attribute("x")?.parse().ok()?,
            n.attribute("y")?.parse().ok()?,
        ])
    };
    match (point("sourcePoint"), point("targetPoint")) {
        (Some(a), Some(b)) => vec![a, b],
        _ => vec![],
    }
}

fn graph(model: roxmltree::Node<'_, '_>, name: &str) -> Result<Diagram> {
    if !model.has_tag_name("mxGraphModel") {
        return Err("missing mxGraphModel".into());
    }
    let mut g = Diagram {
        name: name.to_owned(),
        source: "drawio".into(),
        ..Default::default()
    };
    let mut cells = Vec::new();
    let mut by_id = HashMap::new();
    for xml in model.descendants().filter(|n| n.has_tag_name("mxCell")) {
        let wrapper = xml.parent_element().filter(|p| !p.has_tag_name("root"));
        let id = wrapper
            .and_then(|w| w.attribute("id"))
            .or_else(|| xml.attribute("id"))
            .ok_or("missing cell ID")?;
        let parent = xml.attribute("parent").unwrap_or("");
        let style: HashMap<_, _> = xml
            .attribute("style")
            .unwrap_or("")
            .split(';')
            .map(|s| s.split_once('=').unwrap_or((s, "1")))
            .collect();
        let label = clean(
            wrapper
                .and_then(|w| w.attribute("label"))
                .or_else(|| xml.attribute("value"))
                .unwrap_or(""),
            style.get("html") == Some(&"1"),
        );
        if id.is_empty() || by_id.insert(id, cells.len()).is_some() {
            return Err("duplicate or empty cell ID".into());
        }
        cells.push(Cell {
            id,
            parent,
            style,
            label,
            xml,
        });
    }
    let mut labels: HashMap<&str, Vec<&str>> = HashMap::new();
    let mut edges = vec![];
    for c in &cells {
        let mut p = Some(c);
        let mut hidden = false;
        let mut depth = 0;
        while let Some(a) = p {
            if a.xml.attribute("visible") == Some("0") {
                hidden = true;
                break;
            }
            depth += 1;
            if depth > 256 {
                return Err("cyclic or deeply nested groups".into());
            }
            p = by_id.get(a.parent).map(|i| &cells[*i]);
        }
        if hidden {
            continue;
        }
        if c.xml.attribute("edge") == Some("1") {
            edges.push(c);
            continue;
        }
        if c.xml.attribute("vertex") != Some("1") {
            continue;
        }
        let parent = by_id.get(c.parent).map(|i| &cells[*i]);
        if parent.is_some_and(|p| p.xml.attribute("edge") == Some("1")) {
            labels.entry(c.parent).or_default().push(&c.label);
            continue;
        }
        let shape = ["resIcon", "grIcon", "shape"]
            .iter()
            .find_map(|k| c.style.get(k))
            .copied()
            .or_else(|| {
                ["group", "text", "image", "rounded", "swimlane"]
                    .into_iter()
                    .find(|k| c.style.contains_key(k))
            })
            .unwrap_or("");
        let bbox = c
            .xml
            .children()
            .find(|n| n.has_tag_name("mxGeometry"))
            .map(|a| {
                let num = |name: &str| {
                    a.attribute(name)
                        .and_then(|v| v.parse::<f64>().ok())
                        .unwrap_or(0.)
                };
                let (x, y) = (num("x"), num("y"));
                [x, y, x + num("width"), y + num("height")]
            });
        g.nodes.push(Node {
            id: c.id.into(),
            label: c.label.clone(),
            service: service(shape),
            shape: shape.into(),
            parent: parent
                .filter(|p| p.xml.attribute("vertex") == Some("1"))
                .map(|p| p.id.to_owned()),
            bbox,
            similarity: None,
            outline: if (shape.contains(".group_")
                || matches!(shape, "rounded" | "rectangle" | "swimlane"))
                && c.style.get("strokeColor") != Some(&"none")
                && c.style.get("strokeWidth") != Some(&"0")
            {
                Some(crate::linework::Stroke {
                    color: c
                        .style
                        .get("strokeColor")
                        .copied()
                        .unwrap_or("default")
                        .into(),
                    width: c
                        .style
                        .get("strokeWidth")
                        .and_then(|v| v.parse::<f64>().ok())
                        .filter(|v| v.is_finite() && *v > 0.)
                        .unwrap_or(1.),
                    dashed: c.style.get("dashed") == Some(&"1"),
                })
            } else {
                None
            },
            inferred_parent: None,
        });
    }
    let layers = cells.iter().map(|c| (c.id, c.parent)).collect();
    infer_frames(&mut g.nodes, &layers);
    let ids: HashSet<_> = g.nodes.iter().map(|n| n.id.as_str()).collect();
    let mut free_lines = HashMap::new();
    for c in &edges {
        if c.xml.attribute("source").is_none() && c.xml.attribute("target").is_none() {
            *free_lines.entry(c.parent).or_insert(0usize) += 1;
        }
    }
    for c in edges {
        let from = c.xml.attribute("source").unwrap_or("");
        let to = c.xml.attribute("target").unwrap_or("");
        let mut parts = vec![c.label.as_str()];
        parts.extend(labels.remove(c.id).unwrap_or_default());
        parts.retain(|s| !s.is_empty());
        // Explicit connector waypoints are useful even when the source and target
        // are given by ID. Do not treat stale sourcePoint/targetPoint as overrides.
        let bends: Vec<[f64; 2]> = c
            .xml
            .descendants()
            .filter(|n| {
                n.has_tag_name("mxPoint")
                    && n.parent_element().is_some_and(|a| {
                        a.has_tag_name("Array") && a.attribute("as") == Some("points")
                    })
            })
            .filter_map(|n| {
                let x = n.attribute("x").unwrap_or("0").parse::<f64>().ok()?;
                let y = n.attribute("y").unwrap_or("0").parse::<f64>().ok()?;
                (x.is_finite() && y.is_finite()).then_some([x, y])
            })
            .collect();
        let free = from.is_empty() && to.is_empty();
        let points = if free {
            let mut p = line_points(c);
            if p.len() == 2 {
                p.splice(1..1, bends);
            }
            p
        } else {
            bends
        };
        let mut legend_label = None;
        if let [a, b] = points.as_slice() {
            if free
                && (a[1] - b[1]).abs() < 1.
                && free_lines.get(c.parent).copied().unwrap_or(0) >= 2
                && ids.contains(c.parent)
            {
                let right = a[0].max(b[0]);
                let mut nearby = g.nodes.iter().filter(|n| {
                    n.parent.as_deref() == Some(c.parent)
                        && n.shape == "text"
                        && !n.label.is_empty()
                        && n.bbox.is_some_and(|[l, t, _, bottom]| {
                            l >= right
                                && l - right <= (a[0] - b[0]).abs() * 0.5
                                && t <= a[1]
                                && bottom >= a[1]
                        })
                });
                if let Some(label) = nearby.next() {
                    if nearby.next().is_none() {
                        legend_label = Some(label.label.clone());
                    }
                }
            }
        }
        g.edges.push(Edge {
            color: c.style.get("strokeColor").copied().unwrap_or("").into(),
            legend_label,
            points,
            source: from.into(),
            target: to.into(),
            label: parts.join(" / "),
            resolved: ids.contains(from) && ids.contains(to),
            dashed: c.style.get("dashed") == Some(&"1"),
            direction: direction(
                c.style.get("startArrow").is_some_and(|v| *v != "none"),
                c.style.get("endArrow") != Some(&"none"),
            ),
            ..Default::default()
        });
    }
    // Hints require an unambiguous explicit visual key. Do not overwrite labels.
    let mut keys = HashMap::new();
    for e in &g.edges {
        let Some(description) = &e.legend_label else {
            continue;
        };
        if e.color.is_empty() || e.color == "default" || e.color == "none" {
            continue;
        }
        let key = (e.color.to_ascii_lowercase(), e.dashed, e.direction.clone());
        keys.entry(key)
            .and_modify(|v: &mut Option<String>| {
                if v.as_ref() != Some(description) {
                    *v = None;
                }
            })
            .or_insert_with(|| Some(description.clone()));
    }
    for e in g.edges.iter_mut().filter(|e| e.resolved) {
        e.legend_hint = keys
            .get(&(e.color.to_ascii_lowercase(), e.dashed, e.direction.clone()))
            .cloned()
            .flatten();
    }
    Ok(g)
}
fn xml(text: &str) -> Result<Document<'_>> {
    Document::parse(text).map_err(|e| e.to_string())
}
pub fn parse(input: &str) -> Result<Vec<Diagram>> {
    if input.len() > LIMIT {
        return Err("diagram exceeds 16 MiB".into());
    }
    let mut text = decode(input)?;
    // Ordinary SVG drawing elements are not an editable diagram.
    if text.starts_with("<svg")
        || text.starts_with("<?xml") && text.contains("<svg ")
        || text.starts_with("<!DOCTYPE svg")
    {
        let start = text.find("<svg").ok_or("missing SVG")?;
        text = decode(
            xml(&text[start..])?
                .root_element()
                .attribute("content")
                .ok_or("no draw.io content in SVG")?,
        )?;
    }
    let file = xml(&text)?;
    let root = file.root_element();
    if root.has_tag_name("mxGraphModel") {
        return Ok(vec![graph(root, "Diagram 1")?]);
    }
    if !root.has_tag_name("mxfile") {
        return Err("not a draw.io document".into());
    }
    let mut diagrams = Vec::new();
    let mut total = 0;
    for d in root.children().filter(|n| n.has_tag_name("diagram")) {
        let name = d.attribute("name").unwrap_or("Diagram");
        if let Some(model) = d.children().find(|n| n.has_tag_name("mxGraphModel")) {
            diagrams.push(graph(model, name)?);
        } else {
            let raw = d.text().unwrap_or("").trim();
            let expanded = if raw.starts_with('<') {
                raw.to_string()
            } else {
                let bytes = STANDARD.decode(raw).map_err(|e| e.to_string())?;
                decode(&inflate(DeflateDecoder::new(bytes.as_slice()))?)?
            };
            total += expanded.len();
            if total > LIMIT {
                return Err("expanded diagram exceeds 16 MiB".into());
            }
            diagrams.push(graph(xml(&expanded)?.root_element(), name)?);
        }
    }
    if diagrams.is_empty() {
        return Err("no draw.io sheets".into());
    }
    Ok(diagrams)
}
