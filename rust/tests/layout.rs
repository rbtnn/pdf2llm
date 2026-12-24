use std::{fs, path::PathBuf, process::Command};

fn cli() -> Command {
    Command::new(env!("CARGO_BIN_EXE_pdf2llm-rs"))
}
fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures")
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
    assert!(md.contains("• First bullet item"));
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
fn scans_are_not_reported_as_successful_ocr() {
    let out = cli()
        .args(["-o", "-"])
        .arg(fixtures().join("scanned-sample.pdf"))
        .output()
        .unwrap();
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("no text layer"));
    assert!(String::from_utf8_lossy(&out.stdout).contains("OCR 未実施"));
}
#[test]
fn duplicate_destinations_fail_before_conversion() {
    let input = fixtures().join("sample.pdf");
    let out = cli().arg(&input).arg(&input).output().unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("duplicate output"));
}
