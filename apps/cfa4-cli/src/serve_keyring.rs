//! The user's keyring for the portal's screen-sharing permission (CFA4-LIVE-STUDIO-001 S2d,
//! D-S2-3). The permission token the desktop portal gives a screen source lets the next start skip
//! the system's dialog; it is not a password, but it is not the project's business either (plan
//! V.5), so the engine keeps it in the Secret Service through `secret-tool` (libsecret-tools), one
//! entry per project file and source. No keyring, no `secret-tool`, a locked keyring nobody
//! unlocks: the token is simply not kept and the portal asks again at every start. That is never
//! an error.

use std::io::{Read, Write};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// How long `secret-tool` may take (an unlock prompt nobody answers must not hold the engine).
const TIMEOUT: Duration = Duration::from_secs(3);

/// The keyring attributes of one screen source.
fn attributes(project: &str, source: u64) -> Vec<String> {
    ["application", "cfa4", "kind", "screen-restore-token", "project", project, "source"].iter().map(|s| (*s).to_string()).chain([source.to_string()]).collect()
}

/// Runs `secret-tool` with `args`, `input` on its standard input; its standard output, or `None`
/// when it is missing, fails or does not finish in [`TIMEOUT`].
fn run(args: &[String], input: Option<&str>) -> Option<String> {
    let mut child = Command::new("secret-tool").args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    if let Some(mut stdin) = child.stdin.take()
        && let Some(i) = input
    {
        stdin.write_all(i.as_bytes()).ok()?;
    }
    let until = Instant::now() + TIMEOUT;
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break st,
            Ok(None) if Instant::now() < until => std::thread::sleep(Duration::from_millis(20)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    };
    if !status.success() {
        return None;
    }
    let mut out = String::new();
    child.stdout.take()?.take(4096).read_to_string(&mut out).ok()?;
    Some(out)
}

/// The kept token of `source` of the project `project` (a file path; empty for an unsaved
/// project), or an empty string.
pub fn load(project: &str, source: u64) -> String {
    let mut args = vec!["lookup".to_string()];
    args.extend(attributes(project, source));
    run(&args, None).map(|t| t.trim().to_string()).filter(|t| t.len() <= cfa4_obs::sources::MAX_TOKEN_BYTES && !t.contains('\0')).unwrap_or_default()
}

/// Keeps `token` for `source` of `project`. The token goes in on standard input, never on a command line.
pub fn store(project: &str, source: u64, token: &str) {
    if token.is_empty() || token.contains('\0') || token.len() > cfa4_obs::sources::MAX_TOKEN_BYTES {
        return;
    }
    let mut args = vec!["store".to_string(), "--label=CFA4 screen sharing permission".to_string()];
    args.extend(attributes(project, source));
    if run(&args, Some(token)).is_none() {
        log::debug!("live studio: the keyring did not keep the screen permission of source {source}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_attributes_name_the_project_and_the_source() {
        let a = attributes("/home/a/show.fcproj", 7);
        assert_eq!(
            a.iter().map(String::as_str).collect::<Vec<_>>(),
            ["application", "cfa4", "kind", "screen-restore-token", "project", "/home/a/show.fcproj", "source", "7"]
        );
        assert_eq!(attributes("", 7)[5], "");
    }

    #[test]
    fn a_missing_or_failing_secret_tool_is_not_an_error() {
        // `secret-tool` is usually not installed on a build machine, and a lookup of an entry that
        // does not exist fails: either way the answer is "no token", and storing is silent
        assert_eq!(load("/nonexistent/cfa4-test.fcproj", u64::MAX), "");
        store("/nonexistent/cfa4-test.fcproj", u64::MAX, "");
        store("/nonexistent/cfa4-test.fcproj", u64::MAX, "a\0b");
        assert!(run(&["--no-such-option".to_string()], None).is_none());
    }
}
