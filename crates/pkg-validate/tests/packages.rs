//! Generated package fixtures (nothing committed): every rule gets a PASS and a FAIL case, and
//! the verdict never says PASS for a package that failed or was not fully checked.

use std::fs;
use std::path::{Path, PathBuf};

use cfa4_pkg_validate::rules::*;
use cfa4_pkg_validate::{PackageProfile, Status, ValidationControl, ValidationReport, ValidationRequest, Verdict, validate};

struct Pkg(PathBuf);

impl Pkg {
    fn new(tag: &str) -> Pkg {
        let d = std::env::temp_dir().join(format!("cfa4-pkgv-{}-{tag}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        Pkg(d)
    }
    fn put(&self, rel: &str, data: &[u8]) {
        let p = self.0.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, data).unwrap();
    }
    fn manifest(&self, name: &str, sha: bool, files: &[&str]) {
        let mut t = String::from("# manifest\n");
        for f in files {
            let data = fs::read(self.0.join(f)).unwrap();
            let h = if sha { sha256(&data) } else { blake3::hash(&data).to_hex().to_string() };
            t.push_str(&format!("{h}  {f}\n"));
        }
        fs::write(self.0.join(name), t).unwrap();
    }
    fn run(&self, profile: PackageProfile) -> ValidationReport {
        validate(&ValidationRequest::new(&self.0, profile), &ValidationControl::new()).unwrap()
    }
}

impl Drop for Pkg {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn sha256(d: &[u8]) -> String {
    use sha2::Digest;
    sha2::Sha256::digest(d).iter().map(|b| format!("{b:02x}")).collect()
}

fn basic() -> PackageProfile {
    PackageProfile::builtin("broadcast-delivery-basic").unwrap()
}

fn status_of(r: &ValidationReport, rule: &str) -> Status {
    r.findings.iter().filter(|f| f.rule == rule).map(|f| f.status).max().unwrap_or(Status::Unchecked)
}

fn good() -> Pkg {
    let p = Pkg::new(&format!("good{:?}", std::thread::current().id()).replace(['(', ')'], ""));
    p.put("master.mxf", b"master essence");
    p.put("meta/info.json", b"{}");
    p.manifest("MANIFEST.blake3", false, &["master.mxf", "meta/info.json"]);
    p
}

#[test]
fn good_package_passes_every_rule() {
    let p = good();
    let r = p.run(basic());
    assert_eq!(r.verdict, Verdict::Pass, "{:#?}", r.findings);
    assert_eq!(r.files, 3);
    for (id, _) in RULES {
        if let Some(f) = r.findings.iter().find(|f| f.rule == *id) {
            assert!(matches!(f.status, Status::Pass | Status::NotApplicable), "{id}: {f:?}");
        }
    }
}

#[test]
fn missing_required_file_fails() {
    let p = Pkg::new("noreq");
    p.put("a.txt", b"x");
    p.manifest("MANIFEST.sha256", true, &["a.txt"]);
    let r = p.run(PackageProfile::builtin("broadcast-master-archive").unwrap());
    assert_eq!(status_of(&r, STRUCT_REQUIRED), Status::Fail);
    assert_eq!(r.verdict, Verdict::Fail);
}

#[test]
fn unexpected_empty_and_incomplete_files_fail() {
    let p = good();
    p.put("extra.tmp", b"junk");
    p.put("empty.bin", b"");
    p.put("copy.INCOMPLETE/x.mxf", b"half");
    let mut prof = basic();
    prof.allowed_files = vec!["*.mxf".into(), "*.json".into()];
    let r = p.run(prof);
    assert_eq!(status_of(&r, STRUCT_UNEXPECTED), Status::Fail);
    assert_eq!(status_of(&r, STRUCT_EMPTY), Status::Fail);
    assert_eq!(status_of(&r, INTEG_INCOMPLETE), Status::Fail);
    assert_eq!(status_of(&r, INTEG_LISTED), Status::Fail);
    assert_eq!(r.verdict, Verdict::Fail);
}

#[test]
fn names_are_checked() {
    let p = good();
    p.put("bad name!.mxf", b"x");
    p.put("Dup.mxf", b"x");
    p.put("dup.mxf", b"x");
    let mut prof = basic();
    prof.name_pattern = Some("*.mxf".into());
    prof.max_name_len = 8;
    let r = p.run(prof);
    assert_eq!(status_of(&r, NAME_CHARS), Status::Fail);
    assert_eq!(status_of(&r, NAME_PATTERN), Status::Fail); // info.json, MANIFEST.blake3
    assert_eq!(status_of(&r, NAME_LENGTH), Status::Warning);
    assert_eq!(status_of(&r, NAME_COLLISION), Status::Fail);
}

#[test]
fn changed_missing_and_unlisted_files_break_integrity() {
    let p = good();
    fs::write(p.0.join("master.mxf"), b"tampered!").unwrap();
    let r = p.run(basic());
    assert_eq!(status_of(&r, INTEG_HASH), Status::Fail);
    assert_eq!(r.verdict, Verdict::Fail);
    // a listed file that is gone
    fs::remove_file(p.0.join("meta/info.json")).unwrap();
    let r = p.run(basic());
    assert_eq!(status_of(&r, INTEG_STALE), Status::Fail);
}

#[test]
fn missing_or_broken_manifest_is_never_pass() {
    let p = Pkg::new("nomanifest");
    p.put("master.mxf", b"x");
    let r = p.run(basic());
    assert_eq!(status_of(&r, INTEG_MANIFEST), Status::Fail);
    assert_eq!(status_of(&r, INTEG_HASH), Status::Unchecked);
    assert_ne!(r.verdict, Verdict::Pass);
    // malformed lines
    p.put("MANIFEST.blake3", b"not a hash  master.mxf\n../../etc/passwd\n");
    let r = p.run(basic());
    assert_eq!(status_of(&r, INTEG_MANIFEST), Status::Fail);
    assert_ne!(r.verdict, Verdict::Pass);
}

#[test]
fn unknown_rule_is_unchecked_and_keeps_verdict_from_pass() {
    let p = good();
    let mut prof = basic();
    prof.rules.push(cfa4_pkg_validate::ProfileRule { rule: "PKG.FUTURE.001".into(), required: true });
    let r = p.run(prof);
    assert_eq!(status_of(&r, "PKG.FUTURE.001"), Status::Unchecked);
    assert_eq!(r.verdict, Verdict::Incomplete);
}

#[test]
fn required_rule_without_finding_is_incomplete() {
    // a required rule that produced no finding at all is Unchecked, never PASS
    assert_eq!(Verdict::of(&basic(), &[]), Verdict::Incomplete);
}

#[cfg(unix)]
#[test]
fn symlinks_are_reported_and_never_followed() {
    let p = good();
    std::os::unix::fs::symlink("/etc", p.0.join("etc-link")).unwrap();
    std::os::unix::fs::symlink(p.0.join("master.mxf"), p.0.join("alias.mxf")).unwrap();
    let r = p.run(basic());
    assert_eq!(status_of(&r, STRUCT_NOT_REGULAR), Status::Fail);
    assert_eq!(r.files, 3, "link targets were not walked");
    assert_eq!(r.verdict, Verdict::Fail);
}

#[test]
fn limits_are_enforced_without_panic() {
    let p = good();
    for i in 0..20 {
        p.put(&format!("many/f{i}.bin"), b"x");
    }
    let mut req = ValidationRequest::new(&p.0, basic());
    req.limits.max_files = 5;
    let r = validate(&req, &ValidationControl::new()).unwrap();
    assert_eq!(status_of(&r, STRUCT_LIMITS), Status::Fail);
    assert_eq!(r.verdict, Verdict::Fail);
    let mut req = ValidationRequest::new(&p.0, basic());
    req.limits.max_depth = 0;
    let r = validate(&req, &ValidationControl::new()).unwrap();
    assert_eq!(status_of(&r, STRUCT_LIMITS), Status::Fail);
    let mut req = ValidationRequest::new(&p.0, basic());
    req.limits.max_findings_per_rule = 2;
    for i in 0..10 {
        p.put(&format!("z{i}.empty"), b"");
    }
    let r = validate(&req, &ValidationControl::new()).unwrap();
    assert!(r.findings.iter().filter(|f| f.rule == STRUCT_EMPTY).count() <= 3);
}

#[test]
fn cancellation_gives_interrupted_never_pass() {
    let p = good();
    let c = ValidationControl::new();
    c.cancel();
    let r = validate(&ValidationRequest::new(&p.0, basic()), &c).unwrap();
    assert_eq!(r.verdict, Verdict::Interrupted);
}

#[test]
fn root_must_be_a_directory() {
    let p = good();
    let file = p.0.join("master.mxf");
    assert!(validate(&ValidationRequest::new(&file, basic()), &ValidationControl::new()).is_err());
    assert!(validate(&ValidationRequest::new(Path::new("/nonexistent-cfa4-pkg"), basic()), &ValidationControl::new()).is_err());
}

#[test]
fn package_is_not_modified() {
    let p = good();
    let before = tree(&p.0);
    let _ = p.run(basic());
    assert_eq!(tree(&p.0), before);
}

fn tree(root: &Path) -> Vec<(String, Vec<u8>)> {
    let mut v = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in fs::read_dir(d).unwrap() {
            let e = e.unwrap();
            if e.file_type().unwrap().is_dir() {
                stack.push(e.path());
            } else {
                v.push((e.path().strip_prefix(root).unwrap().display().to_string(), fs::read(e.path()).unwrap()));
            }
        }
    }
    v.sort();
    v
}

#[test]
fn profile_round_trips_and_rejects_unknown_rules() {
    let p = basic();
    let back = PackageProfile::from_json(&p.to_json()).unwrap();
    assert_eq!(back, p);
    let bad = p.to_json().replace("PKG.NAME.002", "PKG.NOPE.999");
    assert!(PackageProfile::from_json(&bad).is_err());
    assert!(PackageProfile::from_json(&p.to_json().replace("cfa4-pkg-profile/1", "other/1")).is_err());
}

#[test]
fn report_json_has_schema_and_verdict() {
    let p = good();
    let r = p.run(basic());
    let v: serde_json::Value = serde_json::from_str(&r.to_json()).unwrap();
    assert_eq!(v["schema"], "cfa4-pkg-report/1");
    assert_eq!(v["verdict"], "PASS");
}

#[test]
fn overall_maps_to_the_exit_codes_of_the_plan() {
    use cfa4_pkg_validate::{Counts, Overall};
    let w = Counts { warning: 1, ..Counts::default() };
    assert_eq!(Overall::of(Verdict::Pass, &Counts::default()).exit_code(), 0);
    assert_eq!(Overall::of(Verdict::Pass, &w).exit_code(), 1);
    // a failed, incomplete or interrupted validation is never success
    for v in [Verdict::Fail, Verdict::Incomplete, Verdict::Interrupted] {
        assert_eq!(Overall::of(v, &Counts::default()).exit_code(), 2, "{v:?}");
        assert_eq!(Overall::of(v, &w).exit_code(), 2, "{v:?}");
    }
    assert_eq!(Overall::default().exit_code(), 2, "the default is the strict one");
}

#[test]
fn every_rule_id_is_documented() {
    let doc = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/pkg-validate.md")).unwrap();
    for (id, _) in cfa4_pkg_validate::rules::RULES {
        assert!(doc.contains(id), "{id} is not in docs/pkg-validate.md");
    }
}

#[test]
fn one_folder_with_more_entries_than_the_limit_is_cut_and_fails() {
    let p = Pkg::new("flat");
    for i in 0..200 {
        p.put(&format!("f{i:03}.bin"), b"x");
    }
    let mut req = ValidationRequest::new(&p.0, basic());
    req.limits.max_files = 10;
    let r = validate(&req, &ValidationControl::new()).unwrap();
    assert_eq!(status_of(&r, STRUCT_LIMITS), Status::Fail);
    assert!(r.files <= 10, "{} files listed", r.files);
    assert_eq!(r.verdict, Verdict::Fail);
}

#[test]
fn a_manifest_of_thousands_of_files_is_compared_correctly() {
    let p = Pkg::new("many");
    let names: Vec<String> = (0..3000).map(|i| format!("f{i:04}.bin")).collect();
    for n in &names {
        p.put(n, n.as_bytes());
    }
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    p.manifest("MANIFEST.blake3", false, &refs);
    let r = p.run(basic());
    assert_eq!(
        r.verdict,
        Verdict::Pass,
        "{:#?}",
        r.findings.iter().filter(|f| f.status != Status::Pass && f.status != Status::NotApplicable).collect::<Vec<_>>()
    );
    // one changed, one removed, one new: each rule names exactly its own deviation
    p.put("f0007.bin", b"changed");
    fs::remove_file(p.0.join("f0008.bin")).unwrap();
    p.put("extra.bin", b"not in the manifest");
    let r = p.run(basic());
    assert_eq!(status_of(&r, INTEG_HASH), Status::Fail);
    assert_eq!(status_of(&r, INTEG_STALE), Status::Fail);
    assert_eq!(status_of(&r, INTEG_LISTED), Status::Fail);
    let listed: Vec<&str> =
        r.findings.iter().filter(|f| f.rule == INTEG_STALE && f.status == Status::Fail).map(|f| f.location.file.as_deref().unwrap_or("")).collect();
    assert_eq!(listed, ["f0008.bin"]);
}

#[test]
fn the_report_carries_the_sha256_of_the_manifest() {
    let p = good();
    let r = p.run(basic());
    let want = sha256(&fs::read(p.0.join("MANIFEST.blake3")).unwrap());
    assert_eq!(r.manifest_sha256.as_deref(), Some(want.as_str()));
    assert!(r.to_json().contains("manifest_sha256"));
    // a changed manifest is another package identity
    p.put("MANIFEST.blake3", b"# changed\n");
    assert_ne!(p.run(basic()).manifest_sha256.as_deref(), Some(want.as_str()));
    // no manifest file, or a profile without one: no hash, and the key is not written
    fs::remove_file(p.0.join("MANIFEST.blake3")).unwrap();
    let r = p.run(basic());
    assert_eq!(r.manifest_sha256, None);
    assert!(!r.to_json().contains("manifest_sha256"));
    let mut prof = basic();
    prof.manifest = None;
    assert_eq!(p.run(prof).manifest_sha256, None);
}
