//! `cfa4-cli qc`: check a media file with a QC profile and print or save the report.
//!
//! The report is written atomically (`--out`), so an interrupted run never leaves a half-written
//! report behind. The exit code says the verdict: 0 PASS, 3 WARN, 4 FAIL, 5 INCOMPLETE (1 is an
//! error, 2 a usage error, as for every subcommand).

use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use cfa4_qc::report::{ComputeMode, RunInfo};
use cfa4_qc::{Expectation, Options, QcProfile, QcReport, Verdict};

/// Exit code for a verdict.
pub fn exit_code(v: Verdict) -> i32 {
    match v {
        Verdict::Pass => 0,
        Verdict::Warn => 3,
        Verdict::Fail => 4,
        Verdict::Incomplete => 5,
    }
}

/// A built-in profile id, or a profile file (`.toml`).
fn profile(arg: Option<&str>) -> Result<QcProfile, String> {
    let arg = arg.unwrap_or("delivery-web");
    if arg.ends_with(".toml") {
        let text = std::fs::read_to_string(arg).map_err(|e| format!("{arg}: {e}"))?;
        return QcProfile::from_toml(&text).map_err(|e| format!("{arg}: {e}"));
    }
    if let Ok(p) = QcProfile::builtin(arg) {
        return Ok(p);
    }
    if let Some(dir) = cfa4_qc::userdir::user_dir()
        && cfa4_qc::userdir::check_user_id(arg).is_ok()
        && let Ok(p) = cfa4_qc::userdir::load(&dir, arg)
    {
        return Ok(p);
    }
    let ids: Vec<&str> = cfa4_qc::profile::BUILTIN.iter().map(|(id, _)| *id).collect();
    Err(format!(
        "unknown QC profile `{}` (built-in: {}; your own: `qc profiles list`; or a .toml file)",
        arg.chars().take(64).collect::<String>(),
        ids.join(", ")
    ))
}

fn profile_row(p: &QcProfile, source: &str) -> serde_json::Value {
    serde_json::json!({"id": p.id, "version": p.version, "sha256": p.sha256, "title": p.title, "source": source, "checks": p.checks.len()})
}

/// `qc profiles list | show <id|file.toml> | check <file.toml>`.
pub fn profiles(sub: Option<&str>, arg: Option<&str>) -> Result<serde_json::Value, String> {
    match sub {
        Some("list") => {
            let mut rows: Vec<serde_json::Value> =
                cfa4_qc::profile::BUILTIN.iter().filter_map(|(id, _)| QcProfile::builtin(id).ok()).map(|p| profile_row(&p, "builtin")).collect();
            let mut unusable = Vec::new();
            if let Some(dir) = cfa4_qc::userdir::user_dir() {
                for (id, r) in cfa4_qc::userdir::list(&dir) {
                    match r {
                        Ok(p) => rows.push(profile_row(&p, "user")),
                        Err(e) => unusable.push(serde_json::json!({"id": id, "error": e})),
                    }
                }
            }
            Ok(serde_json::json!({"profiles": rows, "unusable": unusable}))
        }
        Some("show") => {
            let a = arg.ok_or("profiles show <id|file.toml>")?;
            let p = profile(Some(a))?;
            let mut v = profile_row(&p, if a.ends_with(".toml") { "file" } else { "profile" });
            v["checks"] = serde_json::to_value(&p.checks).unwrap_or_default();
            Ok(v)
        }
        Some("check") => {
            let a = arg.ok_or("profiles check <file.toml>")?;
            let text = std::fs::read_to_string(a).map_err(|e| format!("{a}: {e}"))?;
            let p = QcProfile::from_toml(&text).map_err(|e| format!("{a}: {e}"))?;
            let saveable = cfa4_qc::userdir::check_user_id(&p.id).err().map(|e| e.to_string());
            Ok(
                serde_json::json!({"valid": true, "id": p.id, "version": p.version, "sha256": p.sha256, "saveable": saveable.is_none(), "saveProblem": saveable}),
            )
        }
        _ => Err("profiles list | show <id|file.toml> | check <file.toml>".into()),
    }
}

fn expectation(arg: Option<&str>) -> Result<Expectation, String> {
    let Some(path) = arg else { return Ok(Expectation::default()) };
    let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    Expectation::from_json(&text).map_err(|e| format!("{path}: {e}"))
}

/// Whether two paths name one file (resolving links and `..`; a sheet that does not exist yet is
/// compared by its folder).
fn same_file(a: &str, b: &str) -> bool {
    let canon = |p: &str| {
        let p = Path::new(p);
        p.canonicalize().ok().or_else(|| {
            let dir = p.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
            Some(dir.canonicalize().ok()?.join(p.file_name()?))
        })
    };
    match (canon(a), canon(b)) {
        (Some(x), Some(y)) => x == y,
        _ => Path::new(a) == Path::new(b),
    }
}

/// Run the QC. `decode`: false skips the full decode (integrity, audio and picture checks report
/// NOT_RUN). `sheet`: where to write the contact sheet PNG (its path goes into the report).
///
/// `checkpoint`: a file that keeps the progress of the decode (`cfa4-qc-checkpoint/1`, written
/// atomically after every finished stream). If it exists and belongs to this very file, the run
/// continues from it; when the run ends, it is removed. A cancelled or killed run leaves it.
pub fn run(
    media: &str,
    profile_arg: Option<&str>,
    expect_arg: Option<&str>,
    decode: bool,
    sheet: Option<&str>,
    checkpoint: Option<&str>,
) -> Result<QcReport, String> {
    if let Some(path) = sheet
        && same_file(path, media)
    {
        return Err(format!("{path}: the contact sheet would overwrite the file being checked; name another file"));
    }
    let profile = profile(profile_arg)?;
    let expect = expectation(expect_arg)?;
    let started = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
    let t0 = Instant::now();
    let tool_path = std::env::current_exe().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    let opts = Options { decode, run: RunInfo { started_unix_ms: started, tool_path, compute: ComputeMode::Cpu, ..RunInfo::default() }, ..Options::default() };
    // an unreadable or foreign checkpoint is not an error: the run just starts afresh
    let resume = checkpoint.and_then(|p| std::fs::read_to_string(p).ok()).and_then(|t| cfa4_qc::Checkpoint::from_json(&t).ok());
    let mut save_failed: Option<String> = None;
    let checked = cfa4_qc::check_file_resumable(Path::new(media), &profile, &expect, opts, &AtomicBool::new(false), resume, &mut |c| {
        if let (Some(path), Ok(json)) = (checkpoint, c.to_json())
            && let Err(e) = cfa4_format::atomic::atomic_write(Path::new(path), json.as_bytes())
        {
            save_failed.get_or_insert(format!("{path}: {e}"));
        }
    })
    .map_err(|e| e.to_string())?;
    if let Some(e) = save_failed {
        return Err(format!("the checkpoint could not be saved: {e}"));
    }
    if let Some(path) = checkpoint {
        // finished (not cancelled): the progress is no longer needed
        std::fs::remove_file(path).ok();
    }
    let mut report = checked.report;
    if let (Some(path), Some(png)) = (sheet, checked.contact_sheet) {
        cfa4_format::atomic::atomic_write(Path::new(path), &png).map_err(|e| format!("{path}: {e}"))?;
        if let Some(r) = report.checks.iter_mut().find(|r| r.id == "video.contactSheet") {
            r.detail.insert("file".into(), serde_json::json!(path));
        }
    }
    report.run.duration_ms = t0.elapsed().as_millis() as u64;
    Ok(report)
}

/// Write the report to `path` atomically.
pub fn save(report: &QcReport, path: &str) -> Result<(), String> {
    let json = report.to_json().map_err(|e| e.to_string())?;
    cfa4_format::atomic::atomic_write(Path::new(path), json.as_bytes()).map_err(|e| format!("{path}: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Review of #306: `--contact-sheet` naming the checked file is refused before anything is
    /// written, however the path is spelled.
    #[test]
    fn contact_sheet_cannot_overwrite_the_media() {
        let dir = std::env::temp_dir().join(format!("cfa4-qc-sheet-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        let media = dir.join("clip.mp4");
        std::fs::write(&media, b"not really a movie").unwrap();
        let m = media.to_string_lossy().into_owned();
        let other = dir.join("sub").join("..").join("clip.mp4").to_string_lossy().into_owned();
        assert!(same_file(&m, &m) && same_file(&other, &m));
        assert!(!same_file(&dir.join("clip.png").to_string_lossy(), &m));
        let err = run(&m, None, None, false, Some(&other), None).unwrap_err();
        assert!(err.contains("would overwrite"), "{err}");
        assert_eq!(std::fs::read(&media).unwrap(), b"not really a movie");
        std::fs::remove_dir_all(&dir).ok();
    }
}
