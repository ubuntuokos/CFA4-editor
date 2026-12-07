//! The import job: render an R3D clip to frames with REDline.
//!
//! One REDline process per job, in its own process group, with a cleared environment (only
//! `PATH` and `LD_LIBRARY_PATH`), stdin closed and its output discarded. Progress is the number of
//! frame files REDline has written (its own progress text is not parsed, so the job does not depend
//! on a text format that can change between builds). Cancel and timeout kill the whole group.

use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use rustix::process::{Pid, Signal, kill_process_group};

use crate::RedlineError;
use crate::locate::Redline;
use crate::meta::ClipMeta;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// Uncompressed OpenEXR (the reference-render setting).
    Exr,
    Dpx,
}

impl Format {
    fn code(self) -> &'static str {
        match self {
            Format::Exr => "2",
            Format::Dpx => "0",
        }
    }
    pub fn extension(self) -> &'static str {
        match self {
            Format::Exr => "exr",
            Format::Dpx => "dpx",
        }
    }
}

/// What to render.
#[derive(Clone, Debug)]
pub struct ImportJob {
    pub clip: PathBuf,
    pub out_dir: PathBuf,
    pub format: Format,
    /// REDline `--res`: 1 full, 2 half high, 3 half, 4 quarter, 8 eighth.
    pub res: u8,
    /// First frame, and how many (`None`: to the end).
    pub start: u64,
    pub frames: Option<u64>,
    /// Apply the clip's look metadata (`--useMeta`); the default is the ungraded REDWideGamutRGB /
    /// Log3G10 of `--primaryDev`.
    pub use_look: bool,
    /// CPU only, as in the reference renders (vendor-neutral and reproducible).
    pub cpu_only: bool,
    pub timeout: Option<Duration>,
}

impl ImportJob {
    pub fn new(clip: impl Into<PathBuf>, out_dir: impl Into<PathBuf>) -> Self {
        Self { clip: clip.into(), out_dir: out_dir.into(), format: Format::Exr, res: 1, start: 0, frames: None, use_look: false, cpu_only: true, timeout: None }
    }

    /// The REDline arguments (the fixed settings of `scripts/dev/r3d-reference.sh`, with the job's
    /// range, resolution and format).
    pub fn args(&self) -> Result<Vec<String>, RedlineError> {
        if !matches!(self.res, 1..=4 | 8) {
            return Err(RedlineError::Invalid(format!("resolution {} (1, 2, 3, 4 or 8)", self.res)));
        }
        if self.frames == Some(0) {
            return Err(RedlineError::Invalid("zero frames".into()));
        }
        let s = |x: &dyn ToString| x.to_string();
        let mut a: Vec<String> = vec![
            "--i".into(),
            self.clip.to_string_lossy().into_owned(),
            "--outDir".into(),
            self.out_dir.to_string_lossy().into_owned(),
            "--o".into(),
            "frame".into(),
            "--format".into(),
            self.format.code().into(),
            "--res".into(),
            s(&self.res),
            "--pad".into(),
            "6".into(),
            "--noAudio".into(),
            "--start".into(),
            s(&self.start),
        ];
        if self.format == Format::Exr {
            a.extend(["--exrCompression".into(), "0".into()]);
        }
        if let Some(n) = self.frames {
            a.extend(["--frameCount".into(), s(&n)]);
        }
        if self.cpu_only {
            a.extend(["--gpuPlatform".into(), "0".into()]);
        }
        a.extend(["--colorSciVersion".into(), "3".into()]);
        a.push(if self.use_look { "--useMeta" } else { "--primaryDev" }.into());
        Ok(a)
    }
}

/// How far a job is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Progress {
    pub done: u64,
    pub total: Option<u64>,
}

fn signal_group(child: &Child, sig: Signal) {
    if let Some(pid) = Pid::from_raw(child.id().cast_signed()) {
        let _ = kill_process_group(pid, sig);
    }
}

fn spawn(redline: &Redline, args: &[String]) -> Result<Child, RedlineError> {
    let mut cmd = Command::new(&redline.path);
    cmd.args(args).env_clear().stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).process_group(0);
    for key in ["PATH", "LD_LIBRARY_PATH"] {
        if let Some(v) = std::env::var_os(key) {
            cmd.env(key, v);
        }
    }
    for attempt in 0..50 {
        match cmd.spawn() {
            Ok(c) => return Ok(c),
            Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy && attempt < 49 => std::thread::sleep(Duration::from_millis(20)),
            Err(e) => return Err(RedlineError::Spawn(format!("{}: {e}", redline.path.display()))),
        }
    }
    Err(RedlineError::Spawn("could not start".into()))
}

/// The frame files (`extension`) in `dir`, sorted by name.
pub fn frame_files(dir: &Path, extension: &str) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case(extension)))
        .collect();
    v.sort();
    v
}

/// Runs the job: returns the written frames, in order. `progress` is called when the count of
/// finished frames changes; `cancel` is polled every 50 ms.
pub fn run(redline: &Redline, job: &ImportJob, cancel: &AtomicBool, mut progress: impl FnMut(Progress)) -> Result<Vec<PathBuf>, RedlineError> {
    let args = job.args()?;
    if !job.clip.is_file() {
        return Err(RedlineError::Invalid(format!("clip not found: {}", job.clip.display())));
    }
    std::fs::create_dir_all(&job.out_dir).map_err(|e| RedlineError::Invalid(format!("{}: {e}", job.out_dir.display())))?;
    let ext = job.format.extension();
    if !frame_files(&job.out_dir, ext).is_empty() {
        return Err(RedlineError::Invalid(format!("output directory is not empty: {}", job.out_dir.display())));
    }
    let mut child = spawn(redline, &args)?;
    let started = Instant::now();
    let mut last = 0u64;
    let stop = |child: &mut Child, err: RedlineError| -> RedlineError {
        signal_group(child, Signal::TERM);
        for _ in 0..40 {
            if matches!(child.try_wait(), Ok(Some(_))) {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        signal_group(child, Signal::KILL);
        let _ = child.wait();
        err
    };
    let status = loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(stop(&mut child, RedlineError::Cancelled));
        }
        if let Some(t) = job.timeout
            && started.elapsed() > t
        {
            return Err(stop(&mut child, RedlineError::Timeout(t)));
        }
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) => {}
            Err(e) => return Err(stop(&mut child, RedlineError::Failed(e.to_string()))),
        }
        // the newest file may still be being written: count all but it while running
        let done = (frame_files(&job.out_dir, ext).len() as u64).saturating_sub(1);
        if done != last {
            last = done;
            progress(Progress { done, total: job.frames });
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    signal_group(&child, Signal::KILL); // stragglers of the group
    if !status.success() {
        use std::os::unix::process::ExitStatusExt;
        return Err(RedlineError::Failed(match (status.code(), status.signal()) {
            (Some(c), _) => format!("exit code {c}"),
            (_, Some(s)) => format!("signal {s}"),
            _ => "unknown status".into(),
        }));
    }
    let files = frame_files(&job.out_dir, ext);
    if files.is_empty() {
        return Err(RedlineError::Failed("it wrote no frames".into()));
    }
    if let Some(n) = job.frames
        && files.len() as u64 != n
    {
        return Err(RedlineError::Failed(format!("expected {n} frames, it wrote {}", files.len())));
    }
    progress(Progress { done: files.len() as u64, total: job.frames.or(Some(files.len() as u64)) });
    Ok(files)
}

/// Reads the clip's metadata with `--printMeta 3` (header and CSV).
pub fn read_meta(redline: &Redline, clip: &Path, timeout: Duration) -> Result<ClipMeta, RedlineError> {
    if !clip.is_file() {
        return Err(RedlineError::Invalid(format!("clip not found: {}", clip.display())));
    }
    let mut cmd = Command::new(&redline.path);
    cmd.arg("--i").arg(clip).args(["--printMeta", "3"]).env_clear().stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).process_group(0);
    for key in ["PATH", "LD_LIBRARY_PATH"] {
        if let Some(v) = std::env::var_os(key) {
            cmd.env(key, v);
        }
    }
    let child = cmd.spawn().map_err(|e| RedlineError::Spawn(format!("{}: {e}", redline.path.display())))?;
    let pid = child.id();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(child.wait_with_output());
    });
    match rx.recv_timeout(timeout) {
        Ok(Ok(out)) if out.status.success() => {
            let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
            text.push('\n');
            text.push_str(&String::from_utf8_lossy(&out.stderr));
            Ok(ClipMeta::parse(&text))
        }
        Ok(Ok(out)) => Err(RedlineError::Failed(format!("exit code {}", out.status.code().map_or("none".into(), |c| c.to_string())))),
        Ok(Err(e)) => Err(RedlineError::Failed(e.to_string())),
        Err(_) => {
            if let Some(p) = Pid::from_raw(pid.cast_signed()) {
                let _ = kill_process_group(p, Signal::KILL);
            }
            Err(RedlineError::Timeout(timeout))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arguments_follow_the_reference_settings() {
        let mut j = ImportJob::new("/c/a.R3D", "/o");
        j.frames = Some(3);
        let a = j.args().unwrap().join(" ");
        assert_eq!(
            a,
            "--i /c/a.R3D --outDir /o --o frame --format 2 --res 1 --pad 6 --noAudio --start 0 --exrCompression 0 --frameCount 3 --gpuPlatform 0 --colorSciVersion 3 --primaryDev"
        );
        j.format = Format::Dpx;
        j.use_look = true;
        j.cpu_only = false;
        j.frames = None;
        let a = j.args().unwrap().join(" ");
        assert!(
            a.contains("--format 0")
                && a.contains("--useMeta")
                && !a.contains("--primaryDev")
                && !a.contains("--gpuPlatform")
                && !a.contains("--exrCompression")
        );
    }

    #[test]
    fn bad_settings_are_refused() {
        let mut j = ImportJob::new("a", "o");
        j.res = 5;
        assert!(j.args().is_err());
        j.res = 1;
        j.frames = Some(0);
        assert!(j.args().is_err());
    }
}
