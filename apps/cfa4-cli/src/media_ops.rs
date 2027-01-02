// SPDX-License-Identifier: GPL-3.0-or-later
//! `cfa4-cli media-ops`: the allow-listed ffmpeg-skill operations (CFA4-FFMPEG-SKILL-PLAN-001).
//!
//! Exit code: 0 done, 1 failed (rolled back), 2 rejected (nothing ran). `run` needs the confining launcher
//! (`CFA4_MEDIA_OPS_LAUNCHER`); `--unconfined` is for development only.
//! A Ctrl-C ends this process but not the skill's process group; cancelling through the app (the
//! runner's `cancel` flag) is phase F4.

use cfa4_media_ops::catalog::{Kind, OPERATIONS, Output};
use cfa4_media_ops::plan;
use cfa4_media_ops::request::Request;
use cfa4_media_ops::run::RunOptions;
use cfa4_media_ops::runtime::{self, Runtime};
use serde_json::{Value, json};

use crate::args::Args;

const USAGE: &str = "media-ops list | doctor | plan '<request json>' | run [--unconfined] '<request json>'";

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

fn kind_text(k: &Kind) -> Value {
    match k {
        Kind::Flag => json!("flag"),
        Kind::Int { min, max } => json!({"integer": [min, max]}),
        Kind::Num { min, max } => json!({"number": [min, max]}),
        Kind::Choice(list) => json!({"oneOf": list}),
        Kind::Time => json!("time"),
        Kind::Segments => json!("segments"),
        Kind::Tiles => json!("COLSxROWS"),
        Kind::Text { max_bytes } => json!({"text": max_bytes}),
        Kind::InFile => json!("existingFile"),
        Kind::OutFile { exts } => json!({"newFile": exts}),
    }
}

fn list() -> Value {
    let ops: Vec<Value> = OPERATIONS
        .iter()
        .map(|o| {
            let output = match o.output {
                Output::None => json!("none"),
                Output::Required => json!("required"),
                Output::RequiredUnless(k) => json!({"requiredUnless": k}),
            };
            let params: Vec<Value> = o.params.iter().map(|p| json!({"key": p.key, "flag": p.flag, "type": kind_text(&p.kind)})).collect();
            json!({"operation": o.name, "role": o.role, "inputs": [o.min_inputs, o.max_inputs], "output": output, "outputExtensions": o.out_exts, "params": params, "note": o.note})
        })
        .collect();
    json!({"pin": {"version": runtime::PINNED_VERSION, "commit": runtime::PINNED_COMMIT}, "operations": ops})
}

/// A fresh name part for staging files: the process id and the clock, in hex.
fn run_tag() -> String {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    format!("{:x}{:x}", std::process::id(), nanos)
}

fn rejected(e: &cfa4_media_ops::Reject) -> ! {
    let v = json!({"status": "rejected", "error": {"kind": e.kind(), "message": e.to_string()}});
    println!("{}", serde_json::to_string_pretty(&v).unwrap_or_default());
    std::process::exit(2)
}

pub fn run(a: &Args) {
    let print = |v: &Value| println!("{}", serde_json::to_string_pretty(v).unwrap_or_default());
    match a.pos(1) {
        Some("list") => print(&list()),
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
            let opts = RunOptions { launcher: launcher(), allow_unconfined: a.flag("--unconfined"), ..RunOptions::default() };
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
