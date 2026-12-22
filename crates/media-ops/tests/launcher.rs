//! The confining launcher, for real: Landlock + seccomp (skipped where the kernel cannot enforce them).

use std::path::Path;
use std::process::Command;

fn launcher() -> Command {
    Command::new(env!("CARGO_BIN_EXE_cfa4-media-ops-launch"))
}

fn kernel_can_confine() -> bool {
    let s = cfa4_sandbox::probe();
    s.landlock_abi >= 4 && s.seccomp
}

/// Run `script` under the launcher with `work` writable, `read` readable and only `/bin/sh` startable.
fn run(script: &str, work: &Path, read: &Path) -> std::process::Output {
    launcher()
        .arg("--read")
        .arg(read)
        .arg("--write")
        .arg(work)
        .args(["--exec", "/bin/sh", "--", "/bin/sh", "-c", script])
        .output()
        .expect("the launcher starts")
}

#[test]
fn the_confined_program_writes_only_the_work_dir_reads_only_what_it_is_given_and_starts_nothing_else() {
    if !kernel_can_confine() {
        eprintln!("skipped: no Landlock ABI 4 / seccomp here (deferred physical test)");
        return;
    }
    let base = std::env::temp_dir().join(format!("cfa4-launch-test-{}", std::process::id()));
    let (work, media, other) = (base.join("work"), base.join("media"), base.join("other"));
    for d in [&work, &media, &other] {
        std::fs::create_dir_all(d).expect("dir");
    }
    std::fs::write(media.join("in.txt"), "in\n").expect("input");
    std::fs::write(other.join("secret.txt"), "secret\n").expect("secret");

    let script = format!(
        "read -r _ < {m}/in.txt || exit 11; echo ok > {w}/out.txt || exit 12; \
         if read -r _ < {o}/secret.txt 2>/dev/null; then exit 21; fi; \
         if echo x > {o}/new.txt 2>/dev/null; then exit 22; fi; \
         if echo x > {m}/new.txt 2>/dev/null; then exit 23; fi; \
         if /bin/true 2>/dev/null; then exit 24; fi; exit 0",
        m = media.display(),
        w = work.display(),
        o = other.display()
    );
    let out = run(&script, &work, &media);
    let code = out.status.code();
    let _ = std::fs::remove_dir_all(&base);
    assert_eq!(code, Some(0), "stdout {} stderr {}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
}

#[test]
fn nothing_starts_without_a_work_dir_or_with_a_program_that_is_not_allowed() {
    let out = launcher().args(["--exec", "/bin/sh", "--", "/bin/sh", "-c", "exit 0"]).output().expect("start");
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stdout).contains("--write"));
    let out = launcher().args(["--write", "/tmp", "--exec", "/bin/sh", "--", "/bin/true"]).output().expect("start");
    assert_eq!(out.status.code(), Some(2));
    let out = launcher().args(["--write", "/tmp", "--exec", "sh", "--", "sh"]).output().expect("start");
    assert_eq!(out.status.code(), Some(2), "a relative program is refused");
}
