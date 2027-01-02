# cfa4-sandbox

CFA4's run-time security layer ([CFA4-SECURITY-001](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-SECURITY-001.md), phase B1).
This crate is the sandbox API and the profile of every CFA4 process kind, so that a process can
confine itself at start-up and a bug in a parser, decoder, plug-in or browser stays inside that one
process. Phase B3: `cfa4-cli serve` applies the engine profile at start-up. Phase B4: `cfa4-media-host`
runs FFmpeg and GStreamer in a separate process with the `mediaHost` profile.

- **Landlock** (unprivileged, in the kernel): which files and directories the process may read or
  write, which programs it may start, which TCP ports it may bind or connect (ABI ≥ 4), and that it
  cannot signal processes outside its domain (ABI ≥ 6).
- **seccomp-bpf**: a deny list (`EPERM`) of system calls no CFA4 process needs (`ptrace`,
  `process_vm_*`, kernel modules, mounts, namespaces, keyrings, clocks, `io_uring`, `bpf`), plus
  `execve` where the profile starts no program and IPv4/IPv6/packet sockets where it has no network.

Both go through their safe Rust crates (`landlock` 0.4.7, MIT OR Apache-2.0; `seccompiler` 0.5.0,
Apache-2.0 OR BSD-3-Clause); this crate has no `unsafe`. Layer L1: it depends on no CFA4 crate.

## Process kinds (plan IV.2)

| Kind | Reads (besides the system) | Writes | Network | Starts programs |
|---|---|---|---|---|
| `qtGui` | app dirs, project, fonts | settings, runtime dir | loopback TCP ports | the engine |
| `engine` | added media, fonts | project, cache, settings, the export files (only the files) | loopback TCP ports | its helpers |
| `mediaHost` | the one opened file | nothing | none | none |
| `studioHost` | scene sources, fonts | the recording file | any | its Chromium helper |
| `ioHost` | – | the recording directory (`Context::recording_dir`) | none | none |
| `browserSource` | – | – | any | confined by Chromium's sandbox + AppArmor (B6), not here |
| `fetch` | – | download target | connect to 443 (and UDP for DNS) | none |
| `pluginHost` | plug-in files | nothing | none | none |
| `modelConverter` | source model | output file | none | none |
| `account` | TLS roots outside the system ones | the secret store's socket (`Context::secret_socket`) | connect to 443 (the sign-in's loopback listener is bound before it confines itself) | none |
| `mediaOps` | the approved inputs, the skill and FFmpeg directories | the work directory (`Context::media_ops_work_dir`) | none | only `python3`, `ffmpeg`, `ffprobe` (`Context::helper_exes`) |
| `agentHost` | app dirs, project, media, fonts | cache, runtime dir | none | none |
| `providerHost` | app dirs | socket directory | TCP on the configured loopback ports | none |
| `modelScanner` | the one model file (`Context::model_source`) | at most a report directory (`Context::scan_report_dir`) | none | only its fixed runner (`Context::helper_exes`) |
| `aiWorker` | the job's input directories and hash-checked model files (`Context::ai_input_dirs`, `ai_model_files`) | the job's output directory (`Context::ai_output_dir`) | none | none (GPU only when `Context::ai_gpu`) |

`security.status` marks every kind with `applied`: whether code confines the process with its profile
today (`ProcessKind::applied_in_code`). `profileNotApplied` lists the kinds whose profile exists and is
tested but that no code applies yet (plan IV.4); such a process runs without protection and is unsupported (D4).

"The system" is `SYSTEM_READ` (`/usr`, `/lib*`, `/etc`, `/opt/cfa4`, `/sys`, this process's own
`/proc` entries, a few `/proc` summaries, the fontconfig cache), never `$HOME` or other processes'
`/proc`. `Profile::devices` (from `Context::capture_devices`) names character devices opened
read-write with device ioctls, like `gpu` but only those nodes (a capture card, a V4L2 node); the `ioHost`
uses it. GPU processes also get `/dev/dri` and the NVIDIA nodes with device ioctls.

## Use

```rust
use cfa4_sandbox::{Context, Mode, ProcessKind, Profile, apply};

let ctx = Context { media_file: Some(path.into()), ..Context::default() };
match apply(&Profile::for_process(ProcessKind::MediaHost, &ctx), Mode::Strict) {
    Ok(enforced) => log::info!("confined: {enforced:?}"),
    // D4: do not open the file; tell the user what is missing (Settings ▸ Security)
    Err(e) => return Err(e.into()),
}
```

Call `apply` once, before starting threads and before reading untrusted input. `Mode::Strict` is the
default (plan D4): a missing protection is an error and the risky part does not start.
`Mode::Unprotected` is the user's explicit opt-in, and `status()` then marks the process unsupported.

`status(&Context)` is the JSON behind the engine's `security.status` command: kernel support
(`landlockAbi`, `seccomp`, `apparmor`, `usernsRestricted`), each kind's profile with `canStart` and
`missing`, and this process's own confinement.

## Tests

`tests/confinement.rs` is the B1 acceptance test: each case re-runs the test binary as a child,
confines it, and checks that `~/.ssh` and the rest of a fake home are unreadable, no program starts,
no IPv4/IPv6 socket opens and only the granted ports bind, while the granted files stay usable. On a
kernel without Landlock or seccomp the child prints `SKIP` with the reason. A profile violation is
`PermissionDenied` (`EPERM` / `EACCES`).

## Overhead (`examples/overhead.rs`)

`cargo run -p cfa4-sandbox --example overhead -- [files] [rounds]` starts a fresh child per case
(`none`, `pluginHost`, `mediaHost`, `engine`), times `apply`, then a syscall-heavy open/read/stat
loop. Landlock checks paths on open and seccomp runs on every syscall, so this is the kernel-mechanism
cost at its worst; decode and render make far fewer calls per second.

Measured on the cloud VM of this change (kernel `6.12.120+`, Landlock ABI 6, seccomp yes; **debug**
build, 200 files, 5 rounds, not the reference machine, not `--release`):

| case | apply (µs, median) | ns/file (median) | vs unconfined |
|---|---|---|---|
| none | 0.15 | 2625 | 0% |
| mediaHost | 485 | 3590 | +37% (one granted file, not the directory loop) |
| engine | 478 | 4814 | +83% |
| pluginHost | 492 | 5119 | +95% |

The D2 gate (playback/export through `cfa4-media-host` at most 5% slower) is a reference-machine
measurement (`docs/development/reference-machine.md`, `scripts/dev/security-overhead.sh`); this VM
run documents that confinement applies and what the syscall loop costs here.

## Next (plan V.)

B3 confines the engine itself (`cfa4-cli serve`). Paths known at start-up (project, data directory,
media already in the project) are granted; a later file-chooser portal grant is the remaining Qt
step. If the kernel lacks Landlock or seccomp, serve falls back, keeps running, and `security.status`
reports the gap. B4 starts `cfa4-media-host`. B6 adds the studio host and its AppArmor profile; B8
checks the profiles against the packaged application (fonts, GPU drivers, PipeWire).
