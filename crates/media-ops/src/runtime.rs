// SPDX-License-Identifier: GPL-3.0-or-later
//! Where the pinned skill, CFA4's FFmpeg and Python are, and the `doctor` report.
//!
//! The FFmpeg version is not written here: the caller passes the lowest accepted version (the CLI uses
//! `cfa4_ffmpeg::MIN_VERSION`, set by `packaging/ffmpeg-version.env`).

use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Serialize;

use crate::catalog::OPERATIONS;

/// The pinned ffmpeg-skill release (plan "Verziókezelés"); changed only by the quarterly review PR.
pub const PINNED_VERSION: &str = "2.22.1";
pub const PINNED_COMMIT: &str = "8b6c30528d70b262d8211c6ad0cf88b0de93d8c2";
/// The first review is due on this day (plan: 2027-01-30), then every 3 months.
pub const PIN_REVIEW_DUE: (i32, u32, u32) = (2027, 1, 30);
/// Python at least this (pyproject `requires-python`).
pub const MIN_PYTHON: (u32, u32) = (3, 12);

/// Directories that hold the system's FFmpeg: never CFA4's own.
const SYSTEM_BIN_DIRS: &[&str] = &["/usr/bin", "/bin", "/usr/local/bin", "/usr/sbin", "/sbin"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Runtime {
    pub skill_dir: PathBuf,
    /// The directory with CFA4's `ffmpeg` and `ffprobe`; the first element of the child's `PATH`.
    pub ffmpeg_bin: PathBuf,
    pub python: PathBuf,
    pub min_ffmpeg: (u32, u32, u32),
}

fn env_path(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from)
}

impl Runtime {
    /// `true` when the FFmpeg directory is one of the system's, never CFA4's own (plan AC-12 d).
    pub fn ffmpeg_is_system(&self) -> bool {
        SYSTEM_BIN_DIRS.iter().any(|d| Path::new(d) == self.ffmpeg_bin)
    }

    /// Find the parts. Order: an override variable (`CFA4_FFMPEG_SKILL_DIR`, `CFA4_FFMPEG_BIN`,
    /// `CFA4_MEDIA_OPS_PYTHON`), then next to the program (`../share/cfa4/ffmpeg-skill/<version>`,
    /// `../lib/cfa4/ffmpeg/bin`), then the developer install (`scripts/dev/install-ffmpeg-skill.sh`:
    /// `$XDG_DATA_HOME/cfa4/ffmpeg-skill/<version>`; FFmpeg in `/opt/cfa4/ffmpeg-*/bin`).
    pub fn discover(min_ffmpeg: (u32, u32, u32)) -> Runtime {
        let exe_root = std::env::current_exe().ok().and_then(|e| e.parent().and_then(Path::parent).map(Path::to_path_buf));
        let skill_dir = env_path("CFA4_FFMPEG_SKILL_DIR")
            .or_else(|| exe_root.as_ref().map(|r| r.join("share/cfa4/ffmpeg-skill").join(PINNED_VERSION)).filter(|p| p.is_dir()))
            .or_else(|| user_data_dir().map(|d| d.join("cfa4/ffmpeg-skill").join(PINNED_VERSION)))
            .unwrap_or_else(|| PathBuf::from("/usr/share/cfa4/ffmpeg-skill").join(PINNED_VERSION));
        let ffmpeg_bin = env_path("CFA4_FFMPEG_BIN")
            .or_else(|| exe_root.as_ref().map(|r| r.join("lib/cfa4/ffmpeg/bin")).filter(|p| p.is_dir()))
            .or_else(opt_ffmpeg_bin)
            .unwrap_or_else(|| PathBuf::from("/opt/cfa4/ffmpeg/bin"));
        let python = env_path("CFA4_MEDIA_OPS_PYTHON").unwrap_or_else(|| PathBuf::from("/usr/bin/python3"));
        Runtime { skill_dir, ffmpeg_bin, python, min_ffmpeg }
    }

    pub fn script(&self, relative: &str) -> PathBuf {
        self.skill_dir.join(relative)
    }
}

fn user_data_dir() -> Option<PathBuf> {
    env_path("XDG_DATA_HOME").or_else(|| env_path("HOME").map(|h| h.join(".local/share")))
}

/// The newest `/opt/cfa4/ffmpeg-*/bin` that holds an `ffmpeg`.
fn opt_ffmpeg_bin() -> Option<PathBuf> {
    let mut found: Vec<(Vec<u32>, PathBuf)> = std::fs::read_dir("/opt/cfa4")
        .ok()?
        .filter_map(Result::ok)
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let version = name.strip_prefix("ffmpeg-")?;
            let key: Vec<u32> = version.split('.').map(|p| p.parse().unwrap_or(0)).collect();
            let bin = e.path().join("bin");
            bin.join("ffmpeg").is_file().then_some((key, bin))
        })
        .collect();
    found.sort();
    found.pop().map(|(_, bin)| bin)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Ok,
    Warn,
    Fail,
}

#[derive(Debug, Clone, Serialize)]
pub struct Check {
    pub id: &'static str,
    pub status: Status,
    /// A stable machine code for a warning or failure (`None` when the check is `ok`). The Qt6 panel maps
    /// it to one translated text; `detail` is free English text that is only shown as "Details" (plan
    /// "Nyelvi támogatás: i18n/l10n", L3/L4).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<&'static str>,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Doctor {
    pub ok: bool,
    pub skill_dir: String,
    pub ffmpeg_bin: String,
    pub python: String,
    pub pin_version: &'static str,
    pub pin_commit: &'static str,
    /// The quarterly review of the pin is overdue.
    pub pin_review_due: bool,
    pub checks: Vec<Check>,
}

/// The first `MAJOR.MINOR[.PATCH]` in `text` after `marker` (`ffmpeg version 4.2 …`, `Python 3.13.1`).
pub fn parse_version(text: &str, marker: &str) -> Option<(u32, u32, u32)> {
    let rest = text.split_once(marker)?.1.trim_start().trim_start_matches('n');
    let number: String = rest.chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
    let mut parts = number.split('.').map(|p| p.parse::<u32>().ok());
    let major = parts.next()??;
    let minor = parts.next().flatten().unwrap_or(0);
    let patch = parts.next().flatten().unwrap_or(0);
    Some((major, minor, patch))
}

fn run(program: &Path, args: &[&str]) -> Result<String, String> {
    // A program that was written a moment ago can still be open for writing in a forked child of
    // another thread, and starting it then fails with ETXTBSY ("Text file busy"); that clears within
    // milliseconds, so try a few times before reporting it.
    let mut attempt = 0;
    let out = loop {
        match Command::new(program).args(args).env_clear().env("LC_ALL", "C").output() {
            Ok(out) => break out,
            Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy && attempt < 20 => {
                attempt += 1;
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            Err(e) => return Err(format!("{}: {e}", program.display())),
        }
    };
    Ok(format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
}

/// `code` is the stable code reported when the check does not pass.
fn check(id: &'static str, ok: bool, code: &'static str, detail: impl Into<String>) -> Check {
    Check { id, status: if ok { Status::Ok } else { Status::Fail }, code: (!ok).then_some(code), detail: detail.into() }
}

/// Every code a [`Check`] can carry: the list the Qt6 panel and the `i18n/required` key file are tested against.
pub const CHECK_CODES: &[&str] = &[
    "skill_dir_missing",
    "skill_pin_mismatch",
    "skill_scripts_missing",
    "ffmpeg_is_system",
    "ffprobe_missing",
    "ffmpeg_too_old",
    "ffmpeg_unreadable",
    "ffmpeg_license_invalid",
    "python_too_old",
    "python_unreadable",
    "pin_review_due",
];

/// Inspect the installation. Starts only `ffmpeg -version` and `python3 --version` (clean environment);
/// the skill itself is not started (that is phase F2).
pub fn doctor(rt: &Runtime) -> Doctor {
    let mut checks = Vec::new();

    // skill: directory, pin file, scripts
    checks.push(check("skill.dir", rt.skill_dir.is_dir(), "skill_dir_missing", rt.skill_dir.display().to_string()));
    let pin = std::fs::read_to_string(rt.skill_dir.join("CFA4-PIN")).unwrap_or_default();
    let pin_ok = pin.lines().any(|l| l.trim() == format!("version={PINNED_VERSION}")) && pin.lines().any(|l| l.trim() == format!("commit={PINNED_COMMIT}"));
    checks.push(check("skill.pin", pin_ok, "skill_pin_mismatch", format!("CFA4-PIN must name ffmpeg-skill {PINNED_VERSION} at {PINNED_COMMIT}")));
    let missing: Vec<&str> = OPERATIONS.iter().filter(|o| !rt.script(o.script).is_file()).map(|o| o.script).collect();
    checks.push(check(
        "skill.scripts",
        missing.is_empty(),
        "skill_scripts_missing",
        if missing.is_empty() { "all allowed scripts present".into() } else { format!("missing: {}", missing.join(", ")) },
    ));

    // ffmpeg: CFA4's own, never the system's
    let ffmpeg = rt.ffmpeg_bin.join("ffmpeg");
    checks.push(check("ffmpeg.own", !rt.ffmpeg_is_system(), "ffmpeg_is_system", format!("{} must not be a system directory", rt.ffmpeg_bin.display())));
    checks.push(check("ffprobe.present", rt.ffmpeg_bin.join("ffprobe").is_file(), "ffprobe_missing", "ffprobe next to ffmpeg"));
    match run(&ffmpeg, &["-version"]) {
        Ok(text) => match parse_version(&text, "ffmpeg version") {
            Some(v) => {
                checks.push(check(
                    "ffmpeg.version",
                    v >= rt.min_ffmpeg,
                    "ffmpeg_too_old",
                    format!("found {}.{}.{}, at least {}.{}.{} needed", v.0, v.1, v.2, rt.min_ffmpeg.0, rt.min_ffmpeg.1, rt.min_ffmpeg.2),
                ));
                let gpl = text.contains("--enable-gpl") && !text.contains("--enable-nonfree");
                checks.push(check("ffmpeg.license", gpl, "ffmpeg_license_invalid", "a GPL build without --enable-nonfree"));
            }
            None => checks.push(check("ffmpeg.version", false, "ffmpeg_unreadable", "could not read the version")),
        },
        Err(e) => checks.push(check("ffmpeg.version", false, "ffmpeg_unreadable", e)),
    }

    // python
    match run(&rt.python, &["--version"]) {
        Ok(text) => match parse_version(&text, "Python") {
            Some((a, b, _)) => checks.push(check(
                "python.version",
                (a, b) >= MIN_PYTHON,
                "python_too_old",
                format!("found {a}.{b}, at least {}.{} needed", MIN_PYTHON.0, MIN_PYTHON.1),
            )),
            None => checks.push(check("python.version", false, "python_unreadable", "could not read the version")),
        },
        Err(e) => checks.push(check("python.version", false, "python_unreadable", e)),
    }

    let (y, m, d) = PIN_REVIEW_DUE;
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok().and_then(|t| i64::try_from(t.as_secs()).ok());
    let today = now.and_then(|secs| chrono::DateTime::from_timestamp(secs, 0)).map(|t| t.date_naive());
    let due = matches!((today, chrono::NaiveDate::from_ymd_opt(y, m, d)), (Some(today), Some(due)) if today >= due);
    if due {
        checks.push(Check {
            id: "skill.review",
            status: Status::Warn,
            code: Some("pin_review_due"),
            detail: "the quarterly review of the pinned skill version is overdue".into(),
        });
    }
    Doctor {
        ok: checks.iter().all(|c| c.status != Status::Fail),
        skill_dir: rt.skill_dir.display().to_string(),
        ffmpeg_bin: rt.ffmpeg_bin.display().to_string(),
        python: rt.python.display().to_string(),
        pin_version: PINNED_VERSION,
        pin_commit: PINNED_COMMIT,
        pin_review_due: due,
        checks,
    }
}
