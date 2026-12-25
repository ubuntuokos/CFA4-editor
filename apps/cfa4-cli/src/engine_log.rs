//! The engine's log file for `cfa4-cli serve` (CFA4-SETTINGS-PAGES-001 §8, P7).
//!
//! The Qt editor starts the engine as `cfa4-cli serve`, and without a logger every `log::` record
//! of the workspace (why an export runs on the CPU, which fallback backend opened a file, a panicked
//! job) vanished. Records go to `<data dir>/Logs/engine-<day>.log`, one file per UTC day, never to
//! standard error: the editor shows the engine's standard error as failures.
//!
//! The level comes from Settings ▸ Logs and Diagnostics (`diagnostics.logLevel`, applied with every
//! preferences change through `cfa4_engine::settings::set_log_level_from_prefs`). `RUST_LOG`, when it
//! holds a level (`debug`, `info`, `warn`, `error`, `trace`), wins and the setting is then ignored.
//! CFA4's own crates log at the chosen level, every other crate at warnings at most.
//!
//! Bounds (R2.4): a day's file stops growing at [`MAX_FILE_BYTES`] (one closing line says so),
//! files older than [`KEEP_DAYS`] days are deleted at start, and a file that cannot be created or
//! written silences the logger without failing anything (R2.1).

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, SystemTime};

use log::{LevelFilter, Log, Metadata, Record};

/// The log directory inside the data directory (shared with the crash logs).
pub const LOG_DIR: &str = "Logs";
/// A day's file stops growing past this size.
pub const MAX_FILE_BYTES: u64 = 10 * 1024 * 1024;
/// Logs older than this many days are deleted at start.
pub const KEEP_DAYS: u64 = 14;

/// What the logger needs to open today's file.
struct Sink {
    dir: PathBuf,
    day: String,
    file: Option<File>,
    written: u64,
    /// Set once the file is full or could not be written: nothing more is tried that day.
    closed: bool,
}

pub struct EngineLog {
    sink: Mutex<Sink>,
    /// The level the user (or `RUST_LOG`) chose; read by `enabled`.
    level: Mutex<LevelFilter>,
}

fn is_cfa4(target: &str) -> bool {
    target.starts_with("cfa4")
}

/// The file name for a UTC day, `engine-2026-12-19.log`.
pub fn file_name(day: &str) -> String {
    format!("engine-{day}.log")
}

/// The current time as chrono's UTC date-time (the `clock` feature is not part of the workspace
/// build, so the system clock is read by hand).
fn now_utc() -> chrono::DateTime<chrono::Utc> {
    let since = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default();
    i64::try_from(since.as_secs()).ok().and_then(|s| chrono::DateTime::from_timestamp(s, since.subsec_nanos())).unwrap_or_default()
}

#[cfg(test)]
fn today() -> String {
    now_utc().format("%Y-%m-%d").to_string()
}

fn parse_level(spec: &str) -> Option<LevelFilter> {
    match spec.trim().to_ascii_lowercase().as_str() {
        "error" => Some(LevelFilter::Error),
        "warn" => Some(LevelFilter::Warn),
        "info" => Some(LevelFilter::Info),
        "debug" => Some(LevelFilter::Debug),
        "trace" => Some(LevelFilter::Trace),
        _ => None,
    }
}

/// Deletes `engine-*.log` files in `dir` last changed more than `keep_days` days before `now`.
/// Returns how many it removed. Other files (the crash logs, the app's `cfa4.log`) stay.
pub fn prune(dir: &Path, now: SystemTime, keep_days: u64) -> usize {
    let Ok(entries) = std::fs::read_dir(dir) else { return 0 };
    let limit = Duration::from_secs(keep_days.saturating_mul(86_400));
    let mut removed = 0;
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        if !(name.starts_with("engine-") && name.ends_with(".log")) {
            continue;
        }
        let old = entry.metadata().and_then(|m| m.modified()).ok().and_then(|t| now.duration_since(t).ok()).is_some_and(|age| age > limit);
        if old && std::fs::remove_file(entry.path()).is_ok() {
            removed += 1;
        }
    }
    removed
}

impl EngineLog {
    fn new(dir: PathBuf, level: LevelFilter) -> EngineLog {
        EngineLog { sink: Mutex::new(Sink { dir, day: String::new(), file: None, written: 0, closed: false }), level: Mutex::new(level) }
    }

    fn level(&self) -> LevelFilter {
        *self.level.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn write_line(&self, day: &str, line: &str) {
        let mut sink = self.sink.lock().unwrap_or_else(PoisonError::into_inner);
        if sink.day != day {
            sink.day = day.to_string();
            sink.file = None;
            sink.written = 0;
            sink.closed = false;
        }
        if sink.closed {
            return;
        }
        if sink.file.is_none() {
            let _ = std::fs::create_dir_all(&sink.dir);
            let path = sink.dir.join(file_name(day));
            match OpenOptions::new().create(true).append(true).open(&path) {
                Ok(f) => {
                    sink.written = f.metadata().map(|m| m.len()).unwrap_or(0);
                    sink.file = Some(f);
                }
                Err(_) => {
                    sink.closed = true;
                    return;
                }
            }
        }
        let bytes = line.len() as u64;
        if sink.written.saturating_add(bytes) > MAX_FILE_BYTES {
            sink.closed = true;
            if let Some(f) = sink.file.as_mut() {
                let _ = f.write_all(b"-- log file full: nothing more is written today --\n");
            }
            return;
        }
        let ok = sink.file.as_mut().is_some_and(|f| f.write_all(line.as_bytes()).is_ok());
        if ok {
            sink.written = sink.written.saturating_add(bytes);
        } else {
            sink.closed = true;
        }
    }
}

/// Escapes control characters, so message text (a project's `format` field, say) stays in its own
/// record and cannot start a fake one.
fn one_line(message: &str) -> String {
    message.chars().flat_map(|c| if c.is_control() { c.escape_default().collect::<Vec<_>>() } else { vec![c] }).collect()
}

impl Log for EngineLog {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        let level = self.level();
        if is_cfa4(metadata.target()) { metadata.level() <= level } else { metadata.level() <= level.min(LevelFilter::Warn) }
    }

    fn log(&self, record: &Record<'_>) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let now = now_utc();
        let message = one_line(&record.args().to_string());
        let line = format!("{} {:5} {} {}\n", now.format("%Y-%m-%dT%H:%M:%S%.3fZ"), record.level(), record.target(), message);
        self.write_line(&now.format("%Y-%m-%d").to_string(), &line);
    }

    fn flush(&self) {}
}

static LOGGER: OnceLock<EngineLog> = OnceLock::new();

/// Installs the engine logger writing to `<data_dir>/Logs`. `None` when another logger was
/// installed first. Old logs are pruned. The level starts at warnings; `RUST_LOG` (a level) wins
/// over Settings, which otherwise moves it with every preferences change.
pub fn install(data_dir: &Path) -> Option<&'static EngineLog> {
    let dir = data_dir.join(LOG_DIR);
    prune(&dir, SystemTime::now(), KEEP_DAYS);
    let from_env = std::env::var("RUST_LOG").ok().and_then(|s| parse_level(&s));
    let level = from_env.unwrap_or(LevelFilter::Warn);
    let logger = LOGGER.get_or_init(|| EngineLog::new(dir, level));
    log::set_logger(logger).ok()?;
    log::set_max_level(level);
    if from_env.is_none() {
        cfa4_engine::settings::set_log_level_from_prefs(true);
    }
    Some(logger)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn control_characters_cannot_start_a_fake_record() {
        assert_eq!(one_line("a\r\n2026 INFO fake"), "a\\r\\n2026 INFO fake");
        assert_eq!(one_line("plain ü"), "plain ü");
    }
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn temp_dir(tag: &str) -> PathBuf {
        static N: AtomicUsize = AtomicUsize::new(0);
        let d = std::env::temp_dir().join(format!("cfa4-enginelog-{tag}-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    fn record(log: &EngineLog, level: log::Level, target: &str, msg: &str) {
        log.log(&Record::builder().level(level).target(target).args(format_args!("{msg}")).build());
    }

    #[test]
    fn records_land_in_todays_file_with_time_level_and_target() {
        let dir = temp_dir("write");
        let l = EngineLog::new(dir.clone(), LevelFilter::Debug);
        record(&l, log::Level::Debug, "cfa4_codecs", "mine-debug");
        record(&l, log::Level::Debug, "wgpu_core", "theirs-debug");
        record(&l, log::Level::Warn, "wgpu_core", "theirs-warn");
        let text = std::fs::read_to_string(dir.join(file_name(&today()))).expect("log file");
        assert!(text.contains(" DEBUG cfa4_codecs mine-debug\n"), "{text}");
        assert!(text.contains(" WARN  wgpu_core theirs-warn\n"), "{text}");
        assert!(!text.contains("theirs-debug"), "{text}");
        assert!(text.starts_with("20"), "an ISO timestamp first: {text}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_level_can_change_while_running() {
        let dir = temp_dir("level");
        let l = EngineLog::new(dir.clone(), LevelFilter::Warn);
        record(&l, log::Level::Info, "cfa4_x", "before");
        *l.level.lock().unwrap() = LevelFilter::Info;
        record(&l, log::Level::Info, "cfa4_x", "after");
        let text = std::fs::read_to_string(dir.join(file_name(&today()))).expect("log file");
        assert!(!text.contains("before") && text.contains("after"), "{text}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_full_file_stops_growing_with_one_closing_line() {
        let dir = temp_dir("full");
        let l = EngineLog::new(dir.clone(), LevelFilter::Info);
        let big = "x".repeat(1_000_000);
        for _ in 0..13 {
            record(&l, log::Level::Info, "cfa4_x", &big);
        }
        let path = dir.join(file_name(&today()));
        let size = std::fs::metadata(&path).expect("log file").len();
        assert!(size <= MAX_FILE_BYTES + 100, "{size}");
        let text = std::fs::read_to_string(&path).expect("read");
        assert_eq!(text.matches("log file full").count(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_unwritable_folder_silences_the_logger_without_failing() {
        let dir = temp_dir("blocked");
        std::fs::create_dir_all(&dir).expect("dir");
        // a regular file where the log folder should be: the file cannot be created
        let blocker = dir.join("Logs");
        std::fs::write(&blocker, b"x").expect("blocker");
        let l = EngineLog::new(blocker, LevelFilter::Info);
        record(&l, log::Level::Warn, "cfa4_x", "nowhere to go");
        record(&l, log::Level::Warn, "cfa4_x", "still fine");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn old_engine_logs_are_pruned_and_other_files_stay() {
        let dir = temp_dir("prune");
        std::fs::create_dir_all(&dir).expect("dir");
        for name in ["engine-2026-01-01.log", "crash-1.log", "cfa4.log"] {
            std::fs::write(dir.join(name), b"x").expect("file");
        }
        // 30 days later every file is older than the 14 days kept
        let later = SystemTime::now() + Duration::from_secs(30 * 86_400);
        assert_eq!(prune(&dir, later, KEEP_DAYS), 1);
        assert!(!dir.join("engine-2026-01-01.log").exists());
        assert!(dir.join("crash-1.log").exists() && dir.join("cfa4.log").exists());
        // and a fresh one stays
        std::fs::write(dir.join("engine-2026-12-19.log"), b"x").expect("file");
        assert_eq!(prune(&dir, SystemTime::now(), KEEP_DAYS), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rust_log_levels_parse() {
        assert_eq!(parse_level("DEBUG"), Some(LevelFilter::Debug));
        assert_eq!(parse_level(" warn "), Some(LevelFilter::Warn));
        assert_eq!(parse_level("warn,cfa4_codecs=trace"), None);
    }
}
