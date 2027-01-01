//! CAR-TEST-003: the inputs of a build are fixed (plan 6.1, build reproducibility). Two builds are
//! compared by hand, so this is never a `PASS`.

use crate::collect::{Recorder, not_applicable, not_tested};
use crate::repo::Clone;
use crate::{AssuranceError, Outcome, Reason};

/// Whether a toolchain channel names one release, such as `1.97.1` or `nightly-2026-01-01`.
fn fixed_channel(channel: &str) -> bool {
    let exact = channel.split('.').count() == 3 && channel.split('.').all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()));
    exact || channel.starts_with("nightly-") || channel.starts_with("beta-")
}

pub fn pinned_inputs(clone: &Clone, rec: Recorder<'_>) -> Result<Outcome, AssuranceError> {
    let rust = clone.has("Cargo.toml");
    let python = crate::collect::license::has_python_dependencies(clone);
    if !rust && !python {
        return Ok(not_applicable("nothing is built from dependencies"));
    }
    let mut problems: Vec<String> = Vec::new();
    if rust {
        if !clone.has("Cargo.lock") {
            problems.push("Cargo.lock is not committed".into());
        }
        let channel = clone
            .text("rust-toolchain.toml")
            .and_then(|t| t.lines().find_map(|l| l.trim().strip_prefix("channel").and_then(|r| r.split('"').nth(1)).map(str::to_owned)));
        match channel {
            Some(c) if fixed_channel(&c) => {}
            Some(c) => problems.push(format!("rust-toolchain.toml: channel `{c}` moves")),
            None => problems.push("rust-toolchain.toml names no toolchain channel".into()),
        }
    }
    if python && !clone.files().any(|f| f.ends_with("uv.lock") || (f.contains("requirements") && clone.text(f).is_some_and(|t| t.contains("--hash=")))) {
        problems.push("the Python dependencies have no lock with hashes".into());
    }
    if problems.is_empty() {
        return Ok(not_tested(Reason::Partial, "the toolchain and the locks are fixed; two builds have not been compared"));
    }
    rec.verdict("report", &clone.source(), "toolchain and lock files", &problems, "build inputs")
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_one_release_is_a_fixed_channel() {
        assert!(super::fixed_channel("1.97.1"));
        assert!(!super::fixed_channel("stable"));
        assert!(!super::fixed_channel("1.97"));
    }
}
