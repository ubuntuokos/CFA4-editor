//! `cfa4-system-helper`: see the library documentation (`src/lib.rs`) and ADR-0018.

#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable))]

use std::process::ExitCode;

use cfa4_system_helper::{FakeRootRunner, NoRunner, Runner, SystemRunner, parse_args, real_root, run};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("--version") {
        println!("cfa4-system-helper {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }
    let options = match parse_args(&args) {
        Ok(o) => o,
        Err(e) => {
            println!("{}", serde_json::json!({"ok": false, "error": e}));
            return ExitCode::from(2);
        }
    };
    let pkexec_uid = std::env::var("PKEXEC_UID").ok();
    let euid = cfa4_system_helper::sys::effective_uid();
    // a fake root never touches the real system: no external command is started
    let mut system = SystemRunner;
    let mut fake = FakeRootRunner::new(&options.root);
    let mut none = NoRunner;
    let runner: &mut dyn Runner = if options.dry_run {
        &mut none
    } else if real_root(&options.root) {
        &mut system
    } else {
        &mut fake
    };
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(&options, pkexec_uid.as_deref(), euid, runner)));
    let (code, value) = outcome.unwrap_or_else(|_| (1, serde_json::json!({"ok": false, "error": "internal error"})));
    println!("{value}");
    ExitCode::from(code)
}
