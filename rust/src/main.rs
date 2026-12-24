//! Native text-layer experiment. Poppler decodes PDF objects; Rust handles layout and Markdown.
mod layout;
#[cfg(test)]
mod tests;
use std::{
    collections::HashSet,
    env, fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::{Command, ExitCode},
    sync::atomic::{AtomicUsize, Ordering},
    thread,
    time::Instant,
};

const HELP: &str = "Usage: pdf2llm-rs [--body] [--jobs N] [-o DIR|-] <PDF|directory> ...
  --body   Output just the document body without file/page labels
  --jobs N Process N independent documents concurrently (default 1)
  -o -     Write one document to stdout
Requires pdftohtml from Poppler. Text layer only; no OCR or diagram detection.";

fn is_pdf(path: &Path) -> bool {
    path.extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("pdf"))
}

fn extract(path: &Path) -> Result<String, String> {
    let file = fs::canonicalize(path).map_err(|e| e.to_string())?;
    let output = Command::new("pdftohtml")
        .args([
            "-q",
            "-xml",
            "-stdout",
            "-i",
            "-nomerge",
            "-noroundcoord",
            "-zoom",
            "1",
            "-enc",
            "UTF-8",
        ])
        .arg(file)
        .output()
        .map_err(|e| format!("pdftohtml: {e}"))?;
    if !output.status.success() {
        return Err(format!(
            "Poppler {}: {}",
            output.status,
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    String::from_utf8(output.stdout).map_err(|e| e.to_string())
}

fn convert(input: &Path, dest: Option<&Path>, body: bool) -> Result<(), String> {
    let xml = extract(input)?;
    let pages = layout::parse(&xml)?;
    let mut result = String::new();
    if !body {
        result.push_str(&format!(
            "# {}\n\n",
            input.file_name().unwrap_or_default().to_string_lossy()
        ));
    }
    for (i, page) in pages.iter().enumerate() {
        if i > 0 {
            result.push_str("\n\n");
        }
        if !body {
            result.push_str(&format!("## ページ {}\n\n", i + 1));
        }
        if page.is_empty() {
            eprintln!(
                "{} p.{}: no text layer; use the Node CLI for OCR",
                input.display(),
                i + 1
            );
            if !body {
                result.push_str("_（テキストなし・OCR 未実施）_");
            }
        } else {
            result.push_str(page);
        }
    }
    result.push('\n');
    match dest {
        None => io::stdout().lock().write_all(result.as_bytes()),
        Some(p) => fs::write(p, result),
    }
    .map_err(|e| e.to_string())
}

fn run() -> Result<(), String> {
    let mut args = env::args_os().skip(1);
    let (mut body, mut dir, mut jobs) = (false, None, 1usize);
    let mut files = Vec::new();
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--help" | "-h") => {
                println!("{HELP}");
                return Ok(());
            }
            Some("--body") => body = true,
            Some("-o" | "--out") => {
                dir = Some(PathBuf::from(
                    args.next().ok_or("missing output directory")?,
                ))
            }
            Some("--jobs") => {
                jobs = args
                    .next()
                    .and_then(|n| n.to_str()?.parse().ok())
                    .filter(|n| (1..=64).contains(n))
                    .ok_or("--jobs must be 1..64")?
            }
            Some(s) if s.starts_with('-') => return Err(format!("unknown option: {s}")),
            _ => {
                let path = PathBuf::from(arg);
                if path.is_dir() {
                    for entry in fs::read_dir(path).map_err(|e| e.to_string())? {
                        let p = entry.map_err(|e| e.to_string())?.path();
                        if p.is_file() && is_pdf(&p) {
                            files.push(p);
                        }
                    }
                } else if is_pdf(&path) && path.is_file() {
                    files.push(path)
                } else {
                    return Err(format!("not a PDF file: {}", path.display()));
                }
            }
        }
    }
    if files.is_empty() {
        return Err(HELP.into());
    }
    files.sort();
    let stdout = dir.as_deref() == Some(Path::new("-"));
    if stdout && files.len() != 1 {
        return Err("stdout requires exactly one PDF".into());
    }
    if let Some(d) = dir.as_deref().filter(|_| !stdout) {
        fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    let mut outputs = HashSet::new();
    let mut work = Vec::new();
    for file in files {
        let dest = if stdout {
            None
        } else {
            let d = dir.as_deref().unwrap_or_else(|| file.parent().unwrap());
            let out = fs::canonicalize(if d.as_os_str().is_empty() {
                Path::new(".")
            } else {
                d
            })
            .map_err(|e| e.to_string())?
            .join(file.file_name().unwrap())
            .with_extension("md");
            if !outputs.insert(out.clone()) {
                return Err(format!("duplicate output: {}", out.display()));
            }
            Some(out)
        };
        work.push((file, dest));
    }
    let start = Instant::now();
    let next = AtomicUsize::new(0);
    let failed = AtomicUsize::new(0);
    thread::scope(|scope| {
        for _ in 0..jobs.min(work.len()) {
            scope.spawn(|| {
                while let Some((input, dest)) = work.get(next.fetch_add(1, Ordering::Relaxed)) {
                    if let Err(err) = convert(input, dest.as_deref(), body) {
                        eprintln!("{}: {err}", input.display());
                        failed.fetch_add(1, Ordering::Relaxed);
                    }
                }
            });
        }
    });
    if !stdout {
        eprintln!(
            "documents={} jobs={} elapsed={:.3}s",
            work.len(),
            jobs,
            start.elapsed().as_secs_f64()
        );
    }
    if failed.into_inner() > 0 {
        Err("some conversions failed".into())
    } else {
        Ok(())
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
