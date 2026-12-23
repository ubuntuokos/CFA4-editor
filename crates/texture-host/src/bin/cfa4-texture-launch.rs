//! `cfa4-texture-launch [--read PATH]... [--exec PROGRAM]... --write DIR -- WORKER ARGS...`
//!
//! Confines itself (Landlock + seccomp, `cfa4-sandbox`, strict mode) and then replaces itself with the texture worker
//! (`ktx`). The confinement is inherited through `exec`: the worker reads only the `--read` paths (plus the system
//! libraries), writes only inside the one `--write` staging directory, opens no network socket and starts no other
//! program (CFA4-TECH-INTEL-TSNC-001, P3a). `--exec` names extra programs the worker may start (the interpreter of a
//! script worker in tests); the host never passes it. If confinement is not possible, nothing starts: the error is printed as
//! `{"error": ...}` and the exit code is 2.

use std::os::unix::process::CommandExt as _;
use std::path::PathBuf;
use std::process::{Command, ExitCode};

use cfa4_sandbox::{Context, Mode, Network, ProcessKind, Profile, apply};

const USAGE: &str = "usage: cfa4-texture-launch [--read PATH]... [--exec PROGRAM]... --write DIR -- WORKER ARGS...";

fn fail(msg: &str) -> ExitCode {
    println!("{}", serde_json::json!({ "error": msg }));
    ExitCode::from(2)
}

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
    let Some(worker) = args.next().map(PathBuf::from) else { return fail("no worker given") };
    if !worker.is_absolute() {
        return fail("the worker must be an absolute path");
    }
    // one staging directory only: the profile has a single writable place
    let [staging] = write.as_slice() else { return fail("exactly one --write directory is needed") };
    // The model-converter shape (read some sources, no network, no program start) with one writable directory
    // and the right to start exactly this worker.
    let mut profile = Profile::for_process(ProcessKind::ModelConverter, &Context::default());
    profile.read = read;
    profile.read.push(worker.clone());
    profile.write = vec![staging.clone()];
    profile.outputs = Vec::new();
    profile.exec = std::iter::once(worker.clone()).chain(exec).collect();
    profile.network = Network::None;
    if let Err(e) = apply(&profile, Mode::Strict) {
        return fail(&format!("cannot confine the texture worker: {e}"));
    }
    let err = Command::new(&worker).args(args).exec();
    fail(&format!("cannot start the texture worker: {err}"))
}
