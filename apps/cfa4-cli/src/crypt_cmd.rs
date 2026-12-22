//! `cfa4-cli decrypt` and `cfa4-cli encrypt`: password-protected files (`.cfa4enc`, CFA4ENC1,
//! plan CFA4-NYILT-TITKOSITAS-001 E1b).
//!
//! The password comes from a file (`--password-file`, its first line), never from the command line,
//! so it stays out of the shell history, process list and logs. It lives in memory only while
//! the command runs and is wiped afterwards. A lost password cannot be recovered.

use std::fs::{File, OpenOptions};
use std::io::{BufReader, BufWriter, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use zeroize::Zeroizing;

use crate::args::Args;

const EXT: &str = "cfa4enc";

/// A user mistake (exit code 2) or a failure of the work itself (exit code 1).
pub enum Refusal {
    Usage(String),
    Failed(String),
}

fn usage(m: impl Into<String>) -> Refusal {
    Refusal::Usage(m.into())
}

fn failed(m: impl Into<String>) -> Refusal {
    Refusal::Failed(m.into())
}

/// The password the file `--password-file` names (its first line).
pub fn read_password(path: &str) -> Result<Zeroizing<Vec<u8>>, String> {
    let raw = Zeroizing::new(std::fs::read(path).map_err(|e| format!("--password-file {path}: {e}"))?);
    let line = cfa4_crypt::password_line(&raw);
    if line.is_empty() {
        return Err(format!("--password-file {path}: the file holds an empty password"));
    }
    Ok(Zeroizing::new(line.to_vec()))
}

fn password(a: &Args, what: &str) -> Result<Zeroizing<Vec<u8>>, Refusal> {
    let f = a.opt("--password-file").ok_or_else(|| usage(format!("{what}: give --password-file <file> (the password is its first line)")))?;
    read_password(f).map_err(failed)
}

fn with_suffix(path: &Path) -> PathBuf {
    let mut n = path.as_os_str().to_owned();
    n.push(".");
    n.push(EXT);
    PathBuf::from(n)
}

fn is_enc(path: &Path) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case(EXT))
}

/// Write through a staged file next to `out` (private, mode 0600), then rename it into place; a
/// failed run leaves nothing behind. An existing `out` is only replaced with `force`.
fn staged(out: &Path, force: bool, fill: impl FnOnce(&mut BufWriter<File>) -> Result<(), Refusal>) -> Result<u64, Refusal> {
    if !force && out.exists() {
        return Err(failed(format!("{}: exists (use --force to replace it)", out.display())));
    }
    let mut tmp = out.as_os_str().to_owned();
    tmp.push(".part");
    let tmp = PathBuf::from(tmp);
    let file = OpenOptions::new().write(true).create_new(true).mode(0o600).open(&tmp).map_err(|e| failed(format!("{}: {e}", tmp.display())))?;
    let mut w = BufWriter::new(file);
    let r = fill(&mut w).and_then(|()| w.flush().map_err(|e| failed(e.to_string()))).and_then(|()| w.get_ref().sync_all().map_err(|e| failed(e.to_string())));
    drop(w);
    match r.and_then(|()| std::fs::metadata(&tmp).map_err(|e| failed(e.to_string()))) {
        Ok(m) => {
            if let Err(e) = std::fs::rename(&tmp, out) {
                let _ = std::fs::remove_file(&tmp);
                return Err(failed(format!("{}: {e}", out.display())));
            }
            Ok(m.len())
        }
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            Err(e)
        }
    }
}

/// `decrypt <in.cfa4enc> [--out file] --password-file f [--force]`.
pub fn decrypt(a: &Args) -> Result<Value, Refusal> {
    let input = a.pos(1).ok_or_else(|| usage("decrypt <in.cfa4enc> --password-file <file> [--out <file>] [--force]"))?;
    let input = Path::new(input);
    let out = match a.opt("--out") {
        Some(o) => PathBuf::from(o),
        None if is_enc(input) => input.with_extension(""),
        None => return Err(usage("decrypt: the input has no .cfa4enc extension; give --out <file>")),
    };
    if out == input {
        return Err(usage("decrypt: --out is the input file"));
    }
    let pw = password(a, "decrypt")?;
    let src = File::open(input).map_err(|e| failed(format!("{}: {e}", input.display())))?;
    let bytes = staged(&out, a.flag("--force"), |w| {
        cfa4_crypt::decrypt(BufReader::new(src), w, &pw).map(|_| ()).map_err(|e| failed(format!("{}: {e}", input.display())))
    })?;
    Ok(json!({"path": out.to_string_lossy(), "bytes": bytes}))
}

/// `encrypt <in> [--out file.cfa4enc] --password-file f [--force]`; the input is kept.
pub fn encrypt(a: &Args) -> Result<Value, Refusal> {
    let input = a.pos(1).ok_or_else(|| usage("encrypt <in> --password-file <file> [--out <file.cfa4enc>] [--force]"))?;
    let input = Path::new(input);
    let out = a.opt("--out").map(PathBuf::from).unwrap_or_else(|| with_suffix(input));
    if out == input {
        return Err(usage("encrypt: --out is the input file"));
    }
    let pw = password(a, "encrypt")?;
    let src = File::open(input).map_err(|e| failed(format!("{}: {e}", input.display())))?;
    let bytes = staged(&out, a.flag("--force"), |w| {
        cfa4_crypt::encrypt(BufReader::new(src), w, &pw, cfa4_crypt::Params::default()).map(|_| ()).map_err(|e| failed(format!("{}: {e}", input.display())))
    })?;
    Ok(json!({"path": out.to_string_lossy(), "bytes": bytes}))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(v: &[&str]) -> Args {
        Args::parse(v.iter().map(|s| s.to_string()))
    }

    fn setup() -> (tempfile::TempDir, String, String) {
        let dir = tempfile::tempdir().unwrap();
        let pw = dir.path().join("pw.txt");
        std::fs::write(&pw, "s3cret phrase\r\nignored second line\n").unwrap();
        let plain = dir.path().join("clip.mp4");
        std::fs::write(&plain, (0..150_000u32).map(|i| (i % 253) as u8).collect::<Vec<_>>()).unwrap();
        (dir, pw.to_string_lossy().into(), plain.to_string_lossy().into())
    }

    #[test]
    fn encrypt_then_decrypt_round_trips_and_keeps_the_input() {
        let (dir, pw, plain) = setup();
        let enc = encrypt(&args(&["encrypt", &plain, "--password-file", &pw])).ok().unwrap();
        let enc_path = enc["path"].as_str().unwrap().to_string();
        assert!(enc_path.ends_with("clip.mp4.cfa4enc"));
        assert!(cfa4_crypt::is_encrypted(&std::fs::read(&enc_path).unwrap()));
        let original = std::fs::read(&plain).unwrap();
        std::fs::remove_file(&plain).unwrap();
        let dec = decrypt(&args(&["decrypt", &enc_path, "--password-file", &pw])).ok().unwrap();
        assert_eq!(dec["path"].as_str().unwrap(), plain);
        assert_eq!(std::fs::read(&plain).unwrap(), original);
        assert_eq!(dec["bytes"].as_u64().unwrap(), original.len() as u64);
        assert!(std::fs::read_dir(dir.path()).unwrap().all(|e| !e.unwrap().file_name().to_string_lossy().ends_with(".part")));
    }

    #[test]
    fn a_wrong_password_leaves_nothing_behind_and_a_second_run_needs_force() {
        let (dir, pw, plain) = setup();
        let enc = encrypt(&args(&["encrypt", &plain, "--password-file", &pw])).ok().unwrap();
        let enc_path = enc["path"].as_str().unwrap().to_string();
        let bad = dir.path().join("bad.txt");
        std::fs::write(&bad, "nope\n").unwrap();
        let out = dir.path().join("out.mp4");
        let r = decrypt(&args(&["decrypt", &enc_path, "--out", out.to_str().unwrap(), "--password-file", bad.to_str().unwrap()]));
        match r {
            Err(Refusal::Failed(m)) => assert!(m.contains("wrong password") && !m.contains("nope"), "{m}"),
            _ => panic!("must fail"),
        }
        assert!(!out.exists() && !dir.path().join("out.mp4.part").exists());
        // the plain file still exists: no --force, no overwrite
        assert!(matches!(decrypt(&args(&["decrypt", &enc_path, "--password-file", &pw])), Err(Refusal::Failed(m)) if m.contains("--force")));
        assert!(decrypt(&args(&["decrypt", &enc_path, "--password-file", &pw, "--force"])).is_ok());
    }

    #[test]
    fn usage_errors_are_refused_not_crashes() {
        let (_dir, pw, plain) = setup();
        assert!(matches!(decrypt(&args(&["decrypt"])), Err(Refusal::Usage(_))));
        assert!(matches!(decrypt(&args(&["decrypt", &plain, "--password-file", &pw])), Err(Refusal::Usage(_))));
        assert!(matches!(encrypt(&args(&["encrypt", &plain])), Err(Refusal::Usage(_))));
        assert!(matches!(encrypt(&args(&["encrypt", "/nonexistent/x", "--password-file", &pw])), Err(Refusal::Failed(_))));
        assert!(matches!(encrypt(&args(&["encrypt", &plain, "--password-file", "/nonexistent/pw"])), Err(Refusal::Failed(_))));
    }

    #[test]
    fn an_empty_password_file_is_refused() {
        let (dir, _pw, plain) = setup();
        let empty = dir.path().join("empty.txt");
        std::fs::write(&empty, "\n").unwrap();
        assert!(matches!(encrypt(&args(&["encrypt", &plain, "--password-file", empty.to_str().unwrap()])), Err(Refusal::Failed(_))));
    }
}
