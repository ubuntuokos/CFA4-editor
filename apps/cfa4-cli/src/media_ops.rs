// SPDX-License-Identifier: GPL-3.0-or-later
//! `cfa4-cli media-ops`: the allow-listed ffmpeg-skill operations (CFA4-FFMPEG-SKILL-PLAN-001).
//!
//! Exit code: 0 done, 1 failed (rolled back), 2 rejected (nothing ran). `run` needs the confining launcher
//! (`CFA4_MEDIA_OPS_LAUNCHER`); `--unconfined` is for development only.
//! A Ctrl-C ends this process but not the skill's process group. The Qt6 Media Operations window (phase F4)
//! starts `run --cancel-on-stdin` and cancels by writing a line `cancel` to its standard input; the end of the
//! input (the window is gone) cancels too, so the skill never outlives the app. The runner then stops the
//! whole process group (AC-10).

use cfa4_media_ops::plan;
use cfa4_media_ops::request::Request;
use cfa4_media_ops::run::RunOptions;
use cfa4_media_ops::runtime::{self, Runtime};
use serde_json::{Value, json};
use std::io::BufRead as _;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::args::Args;

const USAGE: &str = "media-ops list | doctor | plan '<request json>' | run [--unconfined] [--cancel-on-stdin] '<request json>'";

/// The confining launcher: `CFA4_MEDIA_OPS_LAUNCHER`, else `cfa4-media-ops-launch` beside this program.
fn launcher() -> Option<std::path::PathBuf> {
    if let Some(p) = std::env::var_os("CFA4_MEDIA_OPS_LAUNCHER") {
        return Some(p.into());
    }
    let beside = std::env::current_exe().ok()?.parent()?.join("cfa4-media-ops-launch");
    beside.is_file().then_some(beside)
}

fn runtime() -> Runtime {
    Runtime::discover(cfa4_ffmpeg::MIN_VERSION)
}

/// A fresh name part for staging files: the process id and the clock, in hex.
fn run_tag() -> String {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    format!("{:x}{:x}", std::process::id(), nanos)
}

/// The JSON of a refusal: the stable kind, the English message and, where the refusal names them, the operation and key.
fn rejected_json(e: &cfa4_media_ops::Reject) -> Value {
    let mut error = json!({"kind": e.kind(), "message": e.to_string()});
    let (op, key) = e.subject();
    if let Some(op) = op {
        error["op"] = json!(op);
    }
    if let Some(key) = key {
        error["key"] = json!(key);
    }
    json!({"status": "rejected", "error": error})
}

fn rejected(e: &cfa4_media_ops::Reject) -> ! {
    let v = rejected_json(e);
    println!("{}", serde_json::to_string_pretty(&v).unwrap_or_default());
    std::process::exit(2)
}

/// A flag that turns `true` when `input` says `cancel` on a line or ends (the window that started the run is gone).
fn watch_cancel(input: impl std::io::Read + Send + 'static) -> Arc<AtomicBool> {
    let flag = Arc::new(AtomicBool::new(false));
    let setter = flag.clone();
    let spawned = std::thread::Builder::new().name("cfa4-media-ops-cancel".into()).spawn(move || {
        for line in std::io::BufReader::new(input).lines() {
            if line.map(|l| l.trim() == "cancel").unwrap_or(true) {
                break;
            }
        }
        setter.store(true, Ordering::Relaxed);
    });
    if spawned.is_err() {
        // no watcher thread: the safe answer is not to run unwatched
        flag.store(true, Ordering::Relaxed);
    }
    flag
}

pub fn run(a: &Args) {
    let print = |v: &Value| println!("{}", serde_json::to_string_pretty(v).unwrap_or_default());
    match a.pos(1) {
        Some("list") => print(&cfa4_media_ops::catalog::to_json()),
        Some("doctor") => {
            let d = runtime::doctor(&runtime());
            print(&serde_json::to_value(&d).unwrap_or_default());
            if !d.ok {
                std::process::exit(1);
            }
        }
        Some(sub @ ("plan" | "run")) => {
            let Some(text) = a.pos(2) else { crate::usage(USAGE) };
            let built = Request::parse(text).and_then(|req| plan::build(&req, &runtime(), &run_tag()));
            let p = match built {
                Ok(p) => p,
                Err(e) => rejected(&e),
            };
            if sub == "plan" {
                print(&json!({"status": "planned", "plan": p}));
                return;
            }
            let rt = runtime();
            let cancel = a.flag("--cancel-on-stdin").then(|| watch_cancel(std::io::stdin()));
            let opts = RunOptions { launcher: launcher(), allow_unconfined: a.flag("--unconfined"), cancel, ..RunOptions::default() };
            match cfa4_media_ops::run::run(&p, &rt, &opts) {
                Err(e) => rejected(&e),
                Ok(report) => {
                    let done = report.outcome.completed;
                    print(&json!({"status": if done { "done" } else { "failed" }, "report": report}));
                    if !done {
                        std::process::exit(1);
                    }
                }
            }
        }
        _ => crate::usage(USAGE),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn wait_for(flag: &AtomicBool) -> bool {
        for _ in 0..100 {
            if flag.load(Ordering::Relaxed) {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        false
    }

    #[test]
    fn a_cancel_line_or_the_end_of_the_input_cancels() {
        assert!(wait_for(&watch_cancel(Cursor::new(b"cancel\n".to_vec()))));
        assert!(wait_for(&watch_cancel(Cursor::new(b"  cancel  \r\n".to_vec()))));
        assert!(wait_for(&watch_cancel(Cursor::new(Vec::new()))), "the end of the input means the window is gone");
    }

    #[test]
    fn other_lines_do_not_cancel_while_the_input_stays_open() {
        let (reader, mut writer) = std::io::pipe().expect("a pipe");
        let flag = watch_cancel(reader);
        std::io::Write::write_all(&mut writer, b"hello\nprogress\n").expect("write");
        std::thread::sleep(std::time::Duration::from_millis(150));
        assert!(!flag.load(Ordering::Relaxed));
        std::io::Write::write_all(&mut writer, b"cancel\n").expect("write");
        assert!(wait_for(&flag));
    }

    #[test]
    fn a_refusal_names_the_kind_and_where_it_has_them_the_operation_and_the_key() {
        let v = rejected_json(&cfa4_media_ops::Reject::UnknownParam { op: "cut", key: "codec".into() });
        assert_eq!(v["status"], "rejected");
        assert_eq!(v["error"]["kind"], "unknown_param");
        assert_eq!((v["error"]["op"].as_str(), v["error"]["key"].as_str()), (Some("cut"), Some("codec")));
        let v = rejected_json(&cfa4_media_ops::Reject::Limit("x".into()));
        assert!(v["error"].get("op").is_none() && v["error"].get("key").is_none());
    }
}
