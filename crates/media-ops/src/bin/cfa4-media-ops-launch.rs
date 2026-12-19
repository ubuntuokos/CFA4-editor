//! `cfa4-media-ops-launch [--read PATH]... [--write DIR]... [--exec PROGRAM]... -- PROGRAM ARGS...`
//!
//! Confines itself with the `MediaOps` profile of `cfa4-sandbox` (Landlock + seccomp, strict mode) and then
//! replaces itself with `PROGRAM` (`python3` running a skill script). The confinement is inherited through
//! `exec`, also by the `ffmpeg` and `ffprobe` the script starts: they read the `--read` paths (and the system
//! libraries), write only the `--write` directories, open no network socket and start only the `--exec`
//! programs (CFA4-FFMPEG-SKILL-PLAN-001, decision 2). `PROGRAM` itself must be one of them. If confinement is not
//! possible, nothing starts: the error is printed as `{"error": ...}` and the exit code is 2.

use std::os::unix::process::CommandExt as _;
use std::path::PathBuf;
use std::process::{Command, ExitCode};

use cfa4_sandbox::{Context, Mode, ProcessKind, Profile, apply};

fn fail(msg: &str) -> ExitCode {
    println!("{}", serde_json::json!({ "error": msg }));
    ExitCode::from(2)
}

const USAGE: &str = "usage: cfa4-media-ops-launch [--read PATH]... [--write DIR]... [--exec PROGRAM]... -- PROGRAM ARGS...";

fn main() -> ExitCode {
    let mut args = std::env::args_os().skip(1);
    let (mut read, mut write, mut exec) = (Vec::new(), Vec::new(), Vec::new());
    loop {
        let Some(a) = args.next() else { return fail(USAGE) };
        let list = match a.to_str() {
            Some("--read") => &mut read,
            Some("--write") => &mut write,
            Some("--exec") => &mut exec,
            Some("--") => break,
            _ => return fail(USAGE),
        };
        match args.next() {
            Some(p) => list.push(PathBuf::from(p)),
            None => return fail("an option needs a path"),
        }
    }
    let Some(program) = args.next().map(PathBuf::from) else { return fail("no program given") };
    if !program.is_absolute() || !exec.contains(&program) {
        return fail("the program must be an absolute path that is also given with --exec");
    }
    // one work directory only: the profile has a single writable place
    let [work_dir] = write.as_slice() else { return fail("exactly one --write directory is needed") };
    let ctx = Context { media: read, media_ops_work_dir: Some(work_dir.clone()), helper_exes: exec, ..Context::default() };
    let profile = Profile::for_process(ProcessKind::MediaOps, &ctx);
    if let Err(e) = apply(&profile, Mode::Strict) {
        return fail(&format!("cannot confine the media operation: {e}"));
    }
    let err = Command::new(&program).args(args).exec();
    fail(&format!("cannot start {}: {err}", program.display()))
}
