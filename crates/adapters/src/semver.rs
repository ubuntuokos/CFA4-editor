// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 the CFA4 contributors

//! SemVer 2.0.0 check without an extra crate (`semver` is not a workspace dependency).

/// True when `s` is a SemVer 2.0.0 version (`MAJOR.MINOR.PATCH` with optional pre-release and build).
pub fn is_semver(s: &str) -> bool {
    if s.is_empty() || s.len() > 128 {
        return false;
    }
    let (core_and_pre, build) = match s.split_once('+') {
        Some((left, right)) => {
            if right.is_empty() || s.matches('+').count() != 1 {
                return false;
            }
            (left, Some(right))
        }
        None => (s, None),
    };
    if let Some(build) = build
        && !idents_ok(build, false)
    {
        return false;
    }
    let (core, pre) = match core_and_pre.split_once('-') {
        Some((left, right)) => (left, Some(right)),
        None => (core_and_pre, None),
    };
    if let Some(pre) = pre
        && !idents_ok(pre, true)
    {
        return false;
    }
    let mut parts = core.split('.');
    let (Some(major), Some(minor), Some(patch), None) = (parts.next(), parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    numeric_ident(major) && numeric_ident(minor) && numeric_ident(patch)
}

fn numeric_ident(s: &str) -> bool {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    s == "0" || !s.starts_with('0')
}

fn idents_ok(s: &str, pre_release: bool) -> bool {
    if s.is_empty() {
        return false;
    }
    s.split('.').all(|part| {
        if part.is_empty() {
            return false;
        }
        if !part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
            return false;
        }
        if pre_release && part.bytes().all(|b| b.is_ascii_digit()) {
            return numeric_ident(part);
        }
        true
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_release_prerelease_and_build() {
        assert!(is_semver("0.10.0"));
        assert!(is_semver("9.1.0"));
        assert!(is_semver("1.0.0-alpha.1"));
        assert!(is_semver("1.0.0+build.5"));
        assert!(is_semver("1.0.0-rc.1+exp.sha"));
    }

    #[test]
    fn rejects_garbage() {
        assert!(!is_semver(""));
        assert!(!is_semver("1.0"));
        assert!(!is_semver("01.0.0"));
        assert!(!is_semver("1.0.0-"));
        assert!(!is_semver("v1.0.0"));
        assert!(!is_semver("1.0.0+"));
    }
}
