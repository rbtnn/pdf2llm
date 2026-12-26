use std::{fs, path::PathBuf, process::Command};

fn cli() -> Command {
    Command::new(env!("CARGO_BIN_EXE_pdf2llm"))
}
fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data")
}

#[test]
fn sample_tables_and_pages() {
    let out = cli()
        .args(["-o", "-"])
        .arg(fixtures().join("sample.pdf"))
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let md = String::from_utf8(out.stdout).unwrap();
    assert!(md.contains("## ページ 2"));
    assert!(md.contains("| Blue widget | 12 | 3.50 |"));
    assert!(md.contains("First bullet item"));
    assert!(md.contains("Quarterly Operations Note"));
}
#[test]
fn body_only_and_parallel_outputs_match() {
    let sample = fixtures().join("sample.pdf");
    let dir = std::env::temp_dir().join(format!("pdf2llm-test-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let raw = cli()
        .args(["--body", "-o", "-"])
        .arg(&sample)
        .output()
        .unwrap();
    assert!(raw.status.success());
    assert!(!String::from_utf8_lossy(&raw.stdout).contains("## ページ"));
    let status = cli()
        .args(["--jobs", "2", "--body", "-o"])
        .arg(&dir)
        .arg(&sample)
        .arg(fixtures().join("vector.pdf"))
        .status()
        .unwrap();
    assert!(status.success());
    assert_eq!(raw.stdout, fs::read(dir.join("sample.md")).unwrap());
    assert!(fs::read_to_string(dir.join("vector.md"))
        .unwrap()
        .contains("Backend"));
    fs::remove_dir_all(dir).unwrap();
}
#[test]
fn scans_report_ocr_opt_out() {
    let out = cli()
        .args(["--ocr", "never", "-o", "-"])
        .arg(fixtures().join("scanned-sample.pdf"))
        .output()
        .unwrap();
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("no text layer"));
    assert!(String::from_utf8_lossy(&out.stdout).contains("テキストなし"));
}
#[test]
fn image_and_scan_ocr_are_available_without_other_executables() {
    for (file, needle) in [
        ("direct-image.png", "throughput"),
        ("direct-camera.JPEG", "throughput"),
        ("scanned-sample.pdf", "pipeline tests"),
        ("figure-sample.pdf", "throughput"),
    ] {
        let output = cli()
            .env("PATH", "")
            .args(["-o", "-"])
            .arg(fixtures().join(file))
            .output()
            .unwrap();
        let md = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success() && md.to_lowercase().contains(needle),
            "{file}: {md} {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}
#[test]
fn filter_pages_and_recover_vector_arrow() {
    let output = cli()
        .args(["--pages", "2", "-o", "-"])
        .arg(fixtures().join("sample.pdf"))
        .output()
        .unwrap();
    let md = String::from_utf8_lossy(&output.stdout);
    assert!(md.contains("Appendix"));
    assert!(!md.contains("Blue widget"));
    let output = cli()
        .args(["-o", "-"])
        .arg(fixtures().join("vector.pdf"))
        .output()
        .unwrap();
    let md = String::from_utf8_lossy(&output.stdout);
    assert!(md.contains("N1 → N2（破線）HTTP:8080"), "{md}");
}
#[test]
fn password_and_json_page_selection() {
    let input = fixtures().join("sample-encrypted.pdf");
    let missing = cli().args(["-o", "-"]).arg(&input).output().unwrap();
    assert!(!missing.status.success());
    let dir = std::env::temp_dir().join(format!("pdf2llm-json-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let password = dir.join("test-password.txt");
    fs::write(&password, "sample-password\r\n").unwrap();
    let out = cli()
        .args(["--json", "--pages", "1", "--password-file"])
        .arg(password)
        .arg("-o")
        .arg(&dir)
        .arg(input)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let json = fs::read_to_string(dir.join("sample-encrypted.json")).unwrap();
    let report: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(report["pages"].as_array().unwrap().len(), 1);
    assert!(report["pages"][0]["markdown"]
        .as_str()
        .unwrap()
        .contains("Blue widget"));
    assert!(!json.contains("sample-password") && !json.contains("Appendix"));
    let spans = report["pages"][0]["spans"].as_array().unwrap();
    assert!(!spans.is_empty());
    for (id, span) in spans.iter().enumerate() {
        assert_eq!(span["id"].as_u64(), Some(id as u64), "{span}");
    }
    fs::remove_dir_all(dir).unwrap();
}
#[test]
fn duplicate_destinations_fail_before_conversion() {
    let input = fixtures().join("sample.pdf");
    let out = cli().arg(&input).arg(&input).output().unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("duplicate output"));
}
