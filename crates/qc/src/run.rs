//! Run a QC: hash the file, gather the facts, judge them by the profile, assemble the report.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use cfa4_media::SharedReader;

use crate::checkpoint::Checkpoint;
use crate::crosscheck::{CrossCheck, Foreign};
use crate::expect::Expectation;
use crate::profile::QcProfile;
use crate::report::{FileRef, Links, Parts, QcReport, RenderOutcome, RunInfo, Tools};
use crate::{Error, checks, hash, inspect};

/// Checks measured on the full decode: a cancelled run reports them NOT_RUN.
const DECODED: &[&str] = &["integrity.", "audio.", "video.", "crosscheck."];

/// What the caller knows about the run besides the file.
#[derive(Debug, Clone)]
pub struct Options {
    /// Decode every sample (the integrity checks). Off: only what the file says about itself.
    pub decode: bool,
    pub links: Links,
    pub render: Option<RenderOutcome>,
    pub input: Option<FileRef>,
    /// Start time, duration, executable, CPU/GPU: filled in by the caller (this crate reads no
    /// clock, so it runs the same everywhere).
    pub run: RunInfo,
    /// The second engine for the `crosscheck.*` checks. `None`: the one registered with
    /// [`crate::crosscheck::register`], if any.
    pub crosscheck: Option<Arc<dyn CrossCheck>>,
    /// The caption file for the `captions.*` checks. `None`: they are NOT_RUN.
    pub captions: Option<CaptionInput>,
}

/// A parsed caption file and the limits its rules use.
#[derive(Debug, Clone)]
pub struct CaptionInput {
    pub document: cfa4_captions::Document,
    pub limits: crate::captions::CaptionLimits,
}

impl Default for Options {
    fn default() -> Self {
        Options { decode: true, links: Links::default(), render: None, input: None, run: RunInfo::default(), crosscheck: None, captions: None }
    }
}

/// A report and the files made along with it.
#[derive(Debug, Clone)]
pub struct Checked {
    pub report: QcReport,
    /// The contact sheet (PNG) of `video.contactSheet`; its SHA-256 is in that result's detail.
    pub contact_sheet: Option<Vec<u8>>,
}

/// Check the media `reader` holds. `path` is what the report shows as the file's path.
/// A cancelled run still returns a report: its verdict is INCOMPLETE, never PASS.
pub fn check(path: &str, reader: SharedReader, profile: &QcProfile, expect: &Expectation, opts: Options, cancel: &AtomicBool) -> Result<QcReport, Error> {
    check_with_outputs(path, reader, profile, expect, opts, cancel).map(|c| c.report)
}

/// [`check`], also returning the contact sheet.
pub fn check_with_outputs(
    path: &str,
    reader: SharedReader,
    profile: &QcProfile,
    expect: &Expectation,
    opts: Options,
    cancel: &AtomicBool,
) -> Result<Checked, Error> {
    check_resumable(path, reader, profile, expect, opts, cancel, None, &mut |_| {})
}

/// [`check_with_outputs`] that can continue an earlier, interrupted run: `resume` is the last
/// [`Checkpoint`] that run handed to `on_checkpoint` (one per finished stream). The checkpoint is
/// used only when it belongs to this very file (SHA-256 and size) and the run decodes, otherwise
/// the run starts afresh. The file is hashed again every time; the decode is what is saved.
#[allow(clippy::too_many_arguments)]
pub fn check_resumable(
    path: &str,
    reader: SharedReader,
    profile: &QcProfile,
    expect: &Expectation,
    opts: Options,
    cancel: &AtomicBool,
    resume: Option<Checkpoint>,
    on_checkpoint: &mut dyn FnMut(&Checkpoint),
) -> Result<Checked, Error> {
    let bytes = reader.len();
    let sha256 = match hash::sha256_reader(&*reader, cancel) {
        Ok(h) => h,
        Err(Error::Cancelled) => String::new(),
        Err(e) => return Err(e),
    };
    let name = std::path::Path::new(path).file_name().map_or_else(|| path.to_string(), |n| n.to_string_lossy().into_owned());
    let facts = if cancel.load(Ordering::Relaxed) {
        inspect::Facts { cancelled: true, ..inspect::Facts::default() }
    } else {
        let start = resume.filter(|c| opts.decode && c.matches(&sha256, bytes)).unwrap_or_else(|| Checkpoint::new(&sha256, bytes));
        inspect::inspect_resumable(&name, reader.clone(), opts.decode, cancel, start, on_checkpoint)
    };
    let foreign = second_reading(path, &reader, profile, &facts, opts.crosscheck.clone(), cancel);
    let caption_report = opts.captions.as_ref().map(|c| crate::captions::check(&c.document, &c.limits));
    let mut results = checks::evaluate_all(profile, &facts, expect, &foreign, caption_report.as_ref());
    let cancelled = facts.cancelled || cancel.load(Ordering::Relaxed);
    if cancelled {
        // results built from a partial decode would claim more than was checked
        for r in &mut results {
            if DECODED.iter().any(|p| r.id.starts_with(p)) {
                *r = crate::CheckResult::not_run(
                    &r.id,
                    &profile.checks.get(&r.id).cloned().unwrap_or_default(),
                    "the run was cancelled before this check finished",
                );
            }
        }
    }
    let contact_sheet = if cancelled { None } else { facts.decode.and_then(|d| d.picture).and_then(|p| p.sheet).map(|s| s.png) };
    let output = FileRef { path: path.to_string(), sha256, bytes };
    let mut run = opts.run;
    run.cancelled = cancelled;
    let mut tools = Tools::default();
    if let Foreign::Facts { version, .. } = &foreign {
        tools.ffmpeg = Some(version.clone());
    }
    let parts = Parts { input: opts.input, links: opts.links, render: opts.render, tools, run, checks: results, human: None };
    Ok(Checked { report: QcReport::assemble(profile, output, parts)?, contact_sheet })
}

/// The second engine's reading of the file, when the profile asks for one and the file opened.
/// A crash of the second engine is an error text, never a crash of QC.
fn second_reading(
    path: &str,
    reader: &SharedReader,
    profile: &QcProfile,
    facts: &inspect::Facts,
    given: Option<Arc<dyn CrossCheck>>,
    cancel: &AtomicBool,
) -> Foreign {
    if !profile.checks.keys().any(|id| id.starts_with("crosscheck.")) || facts.open_error.is_some() || facts.cancelled || cancel.load(Ordering::Relaxed) {
        return Foreign::none();
    }
    let Some(engine) = given.or_else(crate::crosscheck::registered) else { return Foreign::none() };
    if let Some(why) = engine.unavailable() {
        return Foreign::Absent(why);
    }
    let version = engine.version();
    let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| engine.analyse(path, reader.clone(), cancel)));
    match run {
        Ok(Ok(facts)) => Foreign::Facts { version, facts },
        Ok(Err(error)) => Foreign::Unreadable { version, error },
        Err(_) => Foreign::Unreadable { version, error: "the second engine failed unexpectedly".into() },
    }
}

/// Check a file on disk (read in place, not loaded whole).
#[cfg(any(unix, windows))]
pub fn check_file(path: &std::path::Path, profile: &QcProfile, expect: &Expectation, opts: Options, cancel: &AtomicBool) -> Result<QcReport, Error> {
    check_file_with_outputs(path, profile, expect, opts, cancel).map(|c| c.report)
}

/// [`check_file`], also returning the contact sheet.
#[cfg(any(unix, windows))]
pub fn check_file_with_outputs(
    path: &std::path::Path,
    profile: &QcProfile,
    expect: &Expectation,
    opts: Options,
    cancel: &AtomicBool,
) -> Result<Checked, Error> {
    let reader = cfa4_media::reader::FileReader::open(path).map_err(|e| Error::Io(format!("{}: {e}", path.display())))?;
    check_with_outputs(&path.to_string_lossy(), std::sync::Arc::new(reader), profile, expect, opts, cancel)
}

/// [`check_file_with_outputs`] that can continue an interrupted run (see [`check_resumable`]).
#[cfg(any(unix, windows))]
pub fn check_file_resumable(
    path: &std::path::Path,
    profile: &QcProfile,
    expect: &Expectation,
    opts: Options,
    cancel: &AtomicBool,
    resume: Option<Checkpoint>,
    on_checkpoint: &mut dyn FnMut(&Checkpoint),
) -> Result<Checked, Error> {
    let reader = cfa4_media::reader::FileReader::open(path).map_err(|e| Error::Io(format!("{}: {e}", path.display())))?;
    check_resumable(&path.to_string_lossy(), std::sync::Arc::new(reader), profile, expect, opts, cancel, resume, on_checkpoint)
}
