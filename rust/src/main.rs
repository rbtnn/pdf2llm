//! Offline Markdown converter. No child processes or model downloads at runtime.
mod bitmap;
mod document;
mod drawio;
mod graph;
mod layout;
mod linework;
#[cfg(test)]
mod linework_tests;
mod ocr;
mod strips;
mod tables;
#[cfg(test)]
mod tests;
mod variants;
mod wires;

use document::{Config, Kind};
use std::{
    collections::HashSet,
    env, fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::ExitCode,
    sync::atomic::{AtomicUsize, Ordering},
    thread,
    time::Instant,
};
type Result<T> = std::result::Result<T, String>;

const HELP: &str = "pdf2llm — convert local PDF documents, PNG/JPEG and draw.io to Markdown
Usage: pdf2llm [options] <file or directory> ...
  -o, --out DIR       Destination directory. Use - for a single file on stdout
  --body              No file and page headings or supplemental diagrams
  --json              Save structured data alongside the Markdown
  --jobs N            Concurrent documents, 1 to 32 (default 1)
  --pages 1-3,5       Pages or draw.io sheets, numbered from 1
  --password-file F   Read the PDF password from a UTF-8 file
  --ocr auto|never|always   Embedded Japanese/English OCR (default auto)
  --no-images         Skip PDF image processing
  --no-diagrams       Skip inferred diagrams and embedded draw.io data
  --with-drawio FILE  Attach a separate editable diagram to one PDF (all pages)
  --no-tables         Disable PDF table reconstruction
  --remove-margins    Ask the PDF engine to omit running headers/footers
  --max-ocr-images N  Limit the number of embedded images per PDF (default 40)
  --licenses          Print bundled third-party notices
  --version           Show version
Existing output files are overwritten. No network or external programs are required.";

fn write_output(path: &Path, data: &[u8]) -> Result<()> {
    fs::write(path, data).map_err(|e| format!("{}: {e}", path.display()))
}
fn convert(input: &Path, dest: Option<&Path>, cfg: &Config) -> Result<()> {
    let report = document::read(input, cfg)?;
    for message in &report.warnings {
        eprintln!("{}: {message}", input.display());
    }
    let markdown = report.markdown(cfg.body);
    if let Some(path) = dest {
        if cfg.json {
            let data = serde_json::to_vec_pretty(&report).map_err(|e| e.to_string())?;
            write_output(&path.with_extension("json"), &data)?;
        }
        write_output(path, markdown.as_bytes())
    } else {
        io::stdout()
            .lock()
            .write_all(markdown.as_bytes())
            .map_err(|e| e.to_string())
    }
}
fn run() -> Result<()> {
    let mut args = env::args_os().skip(1);
    let mut cfg = Config::default();
    let mut dir = None;
    let mut jobs = 1usize;
    let mut files = Vec::new();
    while let Some(arg) = args.next() {
        let mut value = || {
            args.next()
                .ok_or_else(|| format!("missing value for {}", arg.to_string_lossy()))
        };
        match arg.to_str() {
            Some("--help" | "-h") => {
                println!("{HELP}");
                return Ok(());
            }
            Some("--licenses") => {
                return io::stdout()
                    .lock()
                    .write_all(include_bytes!("../THIRD_PARTY_NOTICES.txt"))
                    .map_err(|e| e.to_string());
            }
            Some("--version" | "-V") => {
                println!("pdf2llm {}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            Some("-o" | "--out") => dir = Some(PathBuf::from(value()?)),
            Some("--jobs") => {
                jobs = value()?
                    .to_string_lossy()
                    .parse()
                    .ok()
                    .filter(|n| (1..=32).contains(n))
                    .ok_or("--jobs must be 1..32")?
            }
            Some("--body") => cfg.body = true,
            Some("--json") => cfg.json = true,
            Some("--no-images") => cfg.images = false,
            Some("--no-diagrams") => cfg.diagrams = false,
            Some("--with-drawio") => cfg.companion = Some(PathBuf::from(value()?)),
            Some("--no-tables") => cfg.tables = false,
            Some("--remove-margins") => cfg.remove_margins = true,
            Some("--pages") => cfg.range = Some(value()?.to_string_lossy().into_owned()),
            Some("--max-ocr-images") => {
                cfg.image_limit = value()?
                    .to_string_lossy()
                    .parse()
                    .map_err(|_| "invalid image limit")?
            }
            Some("--password-file") => {
                cfg.password = Some(
                    fs::read_to_string(value()?)
                        .map_err(|e| format!("password file: {e}"))?
                        .trim_end_matches(['\r', '\n'])
                        .to_owned(),
                )
            }
            Some("--ocr") => {
                cfg.ocr = match value()?.to_str() {
                    Some("never") => document::Ocr::Never,
                    Some("auto") => document::Ocr::Auto,
                    Some("always") => document::Ocr::Always,
                    _ => return Err("--ocr must be auto, never or always".into()),
                }
            }
            Some(s) if s.starts_with('-') => return Err(format!("unknown option: {s}")),
            _ => {
                let path = PathBuf::from(arg);
                if path.is_dir() {
                    for entry in fs::read_dir(path).map_err(|e| e.to_string())? {
                        let p = entry.map_err(|e| e.to_string())?.path();
                        if p.is_file() && Kind::of(&p).is_some() {
                            files.push(p);
                        }
                    }
                } else if path.is_file() && Kind::of(&path).is_some() {
                    files.push(path);
                } else {
                    return Err(format!("unsupported or missing file: {}", path.display()));
                }
            }
        }
    }
    if files.is_empty() {
        return Err(HELP.into());
    }
    if cfg.companion.is_some()
        && (files.len() != 1
            || Kind::of(&files[0]) != Some(Kind::Pdf)
            || cfg.range.is_some()
            || !cfg.diagrams
            || cfg.body)
    {
        return Err("--with-drawio requires one PDF and cannot be combined with --pages, --body or --no-diagrams".into());
    }
    files.sort();
    let stdout = dir.as_deref() == Some(Path::new("-"));
    if stdout && (files.len() != 1 || cfg.json) {
        return Err("stdout needs one input and no --json".into());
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
            let mut base = PathBuf::from(file.file_stem().ok_or("missing file name")?);
            if base
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("drawio"))
            {
                base.set_extension("");
            }
            let mut name = base.into_os_string();
            name.push(".md");
            let out = fs::canonicalize(if d.as_os_str().is_empty() {
                Path::new(".")
            } else {
                d
            })
            .map_err(|e| e.to_string())?
            .join(name);
            let key = if cfg!(windows) {
                out.to_string_lossy().to_lowercase()
            } else {
                out.to_string_lossy().into_owned()
            };
            if !outputs.insert(key) {
                return Err(format!("duplicate output: {}", out.display()));
            }
            Some(out)
        };
        work.push((file, dest));
    }
    let start = Instant::now();
    let next = AtomicUsize::new(0);
    let failed = AtomicUsize::new(0);
    thread::scope(|scope| -> Result<()> {
        for _ in 0..jobs.min(work.len()) {
            thread::Builder::new()
                .stack_size(16 * 1024 * 1024)
                .spawn_scoped(scope, || {
                    while let Some((input, dest)) = work.get(next.fetch_add(1, Ordering::Relaxed)) {
                        let result =
                            std::panic::catch_unwind(|| convert(input, dest.as_deref(), &cfg))
                                .unwrap_or_else(|_| Err("converter failed for this input".into()));
                        if let Err(err) = result {
                            eprintln!("{}: {err}", input.display());
                            failed.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                })
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    })?;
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
