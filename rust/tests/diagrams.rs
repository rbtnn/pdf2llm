use std::fs;
use std::process::Command;

// Construct a print-style PDF with no text layer, cutting through the title.
fn striped_pdf() -> Vec<u8> {
    let im = image::load_from_memory(include_bytes!("data/direct-image.png"))
        .unwrap()
        .into_rgb8();
    let (w, h) = im.dimensions();
    let rows = [0, 36, 110, 170, h];
    let mut data = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    let mut add = |bytes: &[u8]| {
        offsets.push(data.len());
        data.extend(format!("{} 0 obj\n", offsets.len()).as_bytes());
        data.extend(bytes);
        data.extend(b"\nendobj\n");
    };
    add(b"<< /Type /Catalog /Pages 2 0 R >>");
    add(b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>");
    add(format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {w} {h}] /Resources << /XObject << /A 4 0 R /B 5 0 R /C 6 0 R /D 7 0 R >> >> /Contents 8 0 R >>").as_bytes());
    let mut commands = String::new();
    for (bounds, key) in rows.windows(2).zip(['A', 'B', 'C', 'D']) {
        let height = bounds[1] - bounds[0];
        let start = (w * bounds[0] * 3) as usize;
        let len = (w * height * 3) as usize;
        let mut object=format!("<< /Type /XObject /Subtype /Image /Width {w} /Height {height} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Length {len} >>\nstream\n").into_bytes();
        object.extend(&im.as_raw()[start..start + len]);
        object.extend(b"\nendstream");
        add(&object);
        commands.push_str(&format!(
            "q {w} 0 0 {height} 0 {} cm /{key} Do Q\n",
            h - bounds[1]
        ));
    }
    add(format!(
        "<< /Length {} >>\nstream\n{commands}endstream",
        commands.len()
    )
    .as_bytes());
    let xref = data.len();
    data.extend(b"xref\n0 9\n0000000000 65535 f \n");
    for off in offsets {
        data.extend(format!("{off:010} 00000 n \n").as_bytes());
    }
    data.extend(
        format!("trailer\n<< /Size 9 /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n").as_bytes(),
    );
    data
}

#[test]
fn compose_strips_and_keep_companion_separate() {
    let folder = std::env::temp_dir().join(format!("pdf2llm-bands-{}", std::process::id()));
    fs::create_dir(&folder).unwrap();
    let path = folder.join("print.pdf");
    fs::write(&path, striped_pdf()).unwrap();
    let extra = folder.join("print.drawio");
    fs::write(&extra, include_bytes!("data/architecture.drawio")).unwrap();
    let run = |options: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_pdf2llm"))
            .current_dir(&folder)
            .arg("--json")
            .args(options)
            .arg("print.pdf")
            .output()
            .unwrap()
    };
    let result = run(&[]);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let read = || {
        serde_json::from_slice::<serde_json::Value>(&fs::read(folder.join("print.json")).unwrap())
            .unwrap()
    };
    let first = read();
    assert!(first["companion"].is_null());
    assert_eq!(first["pages"][0]["images"].as_array().unwrap().len(), 1);
    assert!(first["pages"][0]["markdown"]
        .as_str()
        .unwrap()
        .to_lowercase()
        .contains("throughput"));
    assert!(run(&["--with-drawio", "print.drawio"]).status.success());
    let second = read();
    assert_eq!(second["pages"], first["pages"]);
    assert_eq!(
        second["companion"]["diagrams"][0]["edges"][0]["label"],
        "TCP:5432"
    );
    assert!(!run(&["--pages", "1", "--with-drawio", "print.drawio"])
        .status
        .success());
    fs::remove_dir_all(folder).unwrap();
}

#[test]
fn distinguish_explicit_groups_inferred_frames_legends_and_unresolved_lines() {
    let folder = std::env::temp_dir().join(format!("pdf2llm-frames-{}", std::process::id()));
    fs::create_dir(&folder).unwrap();
    let path = folder.join("frames.drawio");
    fs::write(&path,r##"<mxGraphModel><root>
      <mxCell id="root"/><mxCell id="L" parent="root"/><mxCell id="L2" parent="root"/>
      <mxCell id="a" parent="L" vertex="1" style="grIcon=mxgraph.aws4.group_account;"><mxGeometry width="600" height="400"/></mxCell>
      <mxCell id="v" parent="L" vertex="1" style="grIcon=mxgraph.aws4.group_vpc2;"><mxGeometry x="10" y="40" width="350" height="300"/></mxCell>
      <mxCell id="s" parent="L" vertex="1" style="resIcon=mxgraph.aws4.ecs_service;"><mxGeometry x="30" y="60" width="40" height="40"/></mxCell>
      <mxCell id="e" parent="a" vertex="1" style="shape=mxgraph.aws4.ec2;"><mxGeometry x="30" y="60" width="40" height="40"/></mxCell>
      <mxCell id="other" parent="L2" vertex="1"><mxGeometry x="30" y="60" width="40" height="40"/></mxCell>
      <mxCell id="key" parent="L" vertex="1" style="group;"/>
      <mxCell id="legend" parent="key" vertex="1" value="Messages" style="text;"><mxGeometry x="100" y="10" width="90" height="20"/></mxCell>
      <mxCell id="example" parent="key" edge="1" style="strokeColor=#008800;dashed=1;"><mxGeometry><mxPoint x="10" y="20" as="sourcePoint"/><mxPoint x="90" y="20" as="targetPoint"/></mxGeometry></mxCell>
      <mxCell id="dangling" parent="key" edge="1"><mxGeometry><mxPoint x="10" y="70" as="sourcePoint"/><mxPoint x="90" y="70" as="targetPoint"/></mxGeometry></mxCell>
      <mxCell id="link" parent="L" edge="1" source="s" target="e" style="strokeColor=#008800;dashed=1;"><mxGeometry relative="1" as="geometry"><mxPoint x="1" y="2" as="sourcePoint"/><Array as="points"><mxPoint x="120" y="110"/><mxPoint x="120" y="200"/></Array></mxGeometry></mxCell>
    </root></mxGraphModel>"##).unwrap();
    let status = Command::new(env!("CARGO_BIN_EXE_pdf2llm"))
        .arg("--json")
        .arg(path)
        .status()
        .unwrap();
    assert!(status.success());
    let result: serde_json::Value =
        serde_json::from_slice(&fs::read(folder.join("frames.json")).unwrap()).unwrap();
    let g = &result["pages"][0]["graphs"][0];
    let nodes = &g["nodes"];
    assert_eq!(nodes[1]["inferred_parent"], "a");
    assert_eq!(nodes[2]["inferred_parent"], "v");
    assert_eq!(nodes[2]["service"], "Amazon ECS Service");
    assert!(nodes[2]["parent"].is_null());
    assert_eq!(nodes[3]["parent"], "a");
    assert!(nodes[3]["inferred_parent"].is_null());
    assert!(nodes[4]["inferred_parent"].is_null());
    assert_eq!(g["edges"][0]["legend_label"], "Messages");
    assert_eq!(g["edges"][0]["resolved"], false);
    assert!(g["edges"][1]["legend_label"].is_null());
    assert_eq!(g["edges"][2]["resolved"], true);
    assert_eq!(
        g["edges"][2]["points"],
        serde_json::json!([[120.0, 110.0], [120.0, 200.0]])
    );
    assert_eq!(nodes[1]["outline"]["color"], "default");
    assert_eq!(g["edges"][2]["legend_hint"], "Messages");
    assert_eq!(g["edges"][2]["label"], "");
    let md = fs::read_to_string(folder.join("frames.md")).unwrap();
    assert!(md.contains("配置から推定") && md.contains("凡例候補"));
    assert!(md.contains("Amazon ECS Service [N2?] → Amazon EC2 [N1]"));
    assert_eq!(md.matches("不明 → 不明").count(), 1);
    fs::remove_dir_all(folder).unwrap();
}
