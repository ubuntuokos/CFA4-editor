use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::manifest::{self, Manifest};
use crate::profile::{Algorithm, PackageProfile};
use crate::report::{Counts, Overall, ProfileInfo, SCHEMA, ValidationReport, Verdict};
use crate::rules::*;
use crate::walk::{Walk, walk};
use crate::{Finding, Limits, Location, Status, ValidationError, glob, hashing};

pub struct ValidationRequest {
    pub root: PathBuf,
    pub profile: PackageProfile,
    pub limits: Limits,
}

impl ValidationRequest {
    pub fn new(root: impl Into<PathBuf>, profile: PackageProfile) -> ValidationRequest {
        ValidationRequest { root: root.into(), profile, limits: Limits::default() }
    }
}

#[derive(Clone, Default)]
pub struct ValidationControl {
    pub(crate) cancel: Arc<AtomicBool>,
}

impl ValidationControl {
    pub fn new() -> ValidationControl {
        ValidationControl::default()
    }
    pub fn cancel_flag(&self) -> Arc<AtomicBool> {
        self.cancel.clone()
    }
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

/// Collects findings, keeping at most `cap` per rule and one summary for the rest.
struct Out {
    findings: Vec<Finding>,
    cap: usize,
    counts: BTreeMap<String, usize>,
}

impl Out {
    fn push(&mut self, f: Finding) {
        let n = self.counts.entry(f.rule.clone()).or_insert(0);
        *n += 1;
        if f.status == Status::Pass || *n <= self.cap {
            self.findings.push(f);
        }
    }
    fn finish(mut self) -> Vec<Finding> {
        for (rule, n) in &self.counts {
            if *n > self.cap {
                let extra = n - self.cap;
                if let Some(worst) = self.findings.iter().filter(|f| &f.rule == rule).map(|f| f.status).max() {
                    self.findings.push(Finding::new(rule, worst, format!("{extra} more finding(s) of this rule not listed")));
                }
            }
        }
        self.findings
    }
}

pub fn validate(req: &ValidationRequest, control: &ValidationControl) -> Result<ValidationReport, ValidationError> {
    let meta = std::fs::symlink_metadata(&req.root)?;
    if !meta.is_dir() {
        return Err(ValidationError::NotADirectory(req.root.display().to_string()));
    }
    let w = walk(&req.root, &req.limits);
    let profile = &req.profile;
    let mut out = Out { findings: Vec::new(), cap: req.limits.max_findings_per_rule.max(1), counts: BTreeMap::new() };
    let mut manifest_cache: Option<Result<Manifest, String>> = None;
    let mut qc_cache: Option<crate::qc::QcState> = None;
    let mut meta_state: Option<crate::meta::MetaState> = None;

    for pr in &profile.rules {
        if control.cancel.load(Ordering::Relaxed) {
            out.push(Finding::new(&pr.rule, Status::Interrupted, "validation cancelled"));
            break;
        }
        match pr.rule.as_str() {
            STRUCT_REQUIRED => struct_required(profile, &w, &mut out),
            STRUCT_UNEXPECTED => struct_unexpected(profile, &w, &mut out),
            STRUCT_EMPTY => struct_empty(&w, &mut out),
            STRUCT_NOT_REGULAR => struct_irregular(&w, &mut out),
            STRUCT_LIMITS => struct_limits(&req.limits, &w, &mut out),
            NAME_PATTERN => name_pattern(profile, &w, &mut out),
            NAME_CHARS => name_chars(profile, &w, &mut out),
            NAME_LENGTH => name_length(profile, &w, &mut out),
            NAME_COLLISION => name_collision(&w, &mut out),
            INTEG_MANIFEST => {
                let m = manifest_cache.get_or_insert_with(|| load_manifest(req, &w));
                integ_manifest(profile, m, &mut out);
            }
            INTEG_LISTED | INTEG_HASH | INTEG_STALE => {
                let m = manifest_cache.get_or_insert_with(|| load_manifest(req, &w));
                integ_compare(&pr.rule, req, &w, m, control, &mut out);
            }
            INTEG_INCOMPLETE => integ_incomplete(&w, &mut out),
            QC_PRESENT | QC_VALID | QC_BOUND | QC_VERDICT | VER_SCHEMA | VER_PROFILE => {
                let st = qc_cache.get_or_insert_with(|| crate::qc::load(req, &w));
                crate::qc::check(&pr.rule, req, &w, st, control, &mut |f| out.push(f));
            }
            META_PRESENT | META_MASTER | META_DURATION | META_RESOLUTION | META_FRAME_RATE | META_AUDIO | SUB_PRESENT | SUB_FORMAT | SUB_DURATION
            | SUB_LANGUAGE => {
                let st = meta_state.get_or_insert_with(|| crate::meta::load(req, &w));
                crate::meta::check(&pr.rule, req, &w, st, control, &mut |f| out.push(f));
            }
            other => out.push(Finding::new(other, Status::Unchecked, "rule is not implemented by this validator")),
        }
    }
    let manifest_sha256 = profile.manifest.as_ref().and_then(|spec| {
        let e = w.files.iter().find(|e| e.path == spec.file)?;
        if e.size > req.limits.max_manifest_bytes {
            return None;
        }
        hashing::file_hash(&req.root.join(&e.path), Algorithm::Sha256, &control.cancel).ok().flatten()
    });
    let findings = out.finish();
    let verdict = Verdict::of(profile, &findings);
    let counts = Counts::of(&findings);
    Ok(ValidationReport {
        schema: SCHEMA.into(),
        verdict,
        overall: Overall::of(verdict, &counts),
        profile: ProfileInfo { id: profile.id.clone(), version: profile.version, title: profile.title.clone() },
        root: req.root.display().to_string(),
        files: w.files.len(),
        manifest_sha256,
        counts,
        findings,
    })
}

fn file(f: Finding, path: &str) -> Finding {
    f.at(Location::file(path))
}

fn struct_required(p: &PackageProfile, w: &Walk, out: &mut Out) {
    if p.required_files.is_empty() {
        out.push(Finding::new(STRUCT_REQUIRED, Status::NotApplicable, "the profile requires no file"));
    }
    for alt in &p.required_files {
        let hit = w.files.iter().find(|e| alt.iter().any(|pat| glob::matches(pat, &e.path)));
        let what = alt.join(" | ");
        match hit {
            Some(e) => out.push(file(Finding::new(STRUCT_REQUIRED, Status::Pass, format!("required file present ({what})")), &e.path)),
            None => out.push(Finding::new(STRUCT_REQUIRED, Status::Fail, format!("required file missing: {what}"))),
        }
    }
}

fn struct_unexpected(p: &PackageProfile, w: &Walk, out: &mut Out) {
    if p.allowed_files.is_empty() {
        out.push(Finding::new(STRUCT_UNEXPECTED, Status::NotApplicable, "the profile allows any file"));
        return;
    }
    let manifest = p.manifest.as_ref().map(|m| m.file.as_str());
    let mut bad = 0;
    for e in &w.files {
        let ok = Some(e.path.as_str()) == manifest
            || p.allowed_files.iter().any(|pat| glob::matches(pat, &e.path))
            || p.required_files.iter().flatten().any(|pat| glob::matches(pat, &e.path));
        if !ok {
            bad += 1;
            out.push(file(Finding::new(STRUCT_UNEXPECTED, Status::Fail, "file is not allowed by the profile"), &e.path));
        }
    }
    if bad == 0 {
        out.push(Finding::new(STRUCT_UNEXPECTED, Status::Pass, "every file is allowed by the profile"));
    }
}

fn struct_empty(w: &Walk, out: &mut Out) {
    let mut bad = 0;
    for e in w.files.iter().filter(|e| e.size == 0) {
        bad += 1;
        out.push(file(Finding::new(STRUCT_EMPTY, Status::Fail, "file is empty"), &e.path));
    }
    if bad == 0 {
        out.push(Finding::new(STRUCT_EMPTY, Status::Pass, "no empty file"));
    }
}

fn struct_irregular(w: &Walk, out: &mut Out) {
    for p in &w.irregular {
        out.push(file(Finding::new(STRUCT_NOT_REGULAR, Status::Fail, "symbolic link or special file (not followed)"), p));
    }
    if w.irregular.is_empty() {
        out.push(Finding::new(STRUCT_NOT_REGULAR, Status::Pass, "only regular files and directories"));
    }
}

fn struct_limits(l: &Limits, w: &Walk, out: &mut Out) {
    let mut bad = false;
    if w.over_files {
        bad = true;
        out.push(Finding::new(STRUCT_LIMITS, Status::Fail, format!("more than {} files; the rest was not read", l.max_files)));
    }
    for d in &w.over_depth {
        bad = true;
        out.push(file(Finding::new(STRUCT_LIMITS, Status::Fail, format!("directory deeper than {} levels; not read", l.max_depth)), d));
    }
    for (p, e) in &w.errors {
        bad = true;
        out.push(file(Finding::new(STRUCT_LIMITS, Status::Unchecked, "could not be read").evidence(e.clone()), p));
    }
    if !bad {
        out.push(Finding::new(STRUCT_LIMITS, Status::Pass, "package within the resource limits"));
    }
}

/// Every name in the package: files and directories, with their path.
fn names(w: &Walk) -> Vec<(&str, &str)> {
    w.files.iter().map(|e| e.path.as_str()).chain(w.dirs.iter().map(String::as_str)).map(|p| (p, p.rsplit('/').next().unwrap_or(p))).collect()
}

fn name_pattern(p: &PackageProfile, w: &Walk, out: &mut Out) {
    let Some(pat) = &p.name_pattern else {
        out.push(Finding::new(NAME_PATTERN, Status::NotApplicable, "the profile has no naming convention"));
        return;
    };
    let mut bad = 0;
    for e in &w.files {
        if !glob::matches(pat, &e.path) {
            bad += 1;
            out.push(file(Finding::new(NAME_PATTERN, Status::Fail, format!("name does not match {pat}")), &e.path));
        }
    }
    if bad == 0 {
        out.push(Finding::new(NAME_PATTERN, Status::Pass, format!("every file name matches {pat}")));
    }
}

fn name_chars(p: &PackageProfile, w: &Walk, out: &mut Out) {
    let mut bad = 0;
    for (path, name) in names(w) {
        let ok = name.chars().all(|c| c.is_ascii_alphanumeric() || p.name_extra_chars.contains(c)) && !name.is_empty() && name != "." && name != "..";
        if !ok {
            bad += 1;
            out.push(file(Finding::new(NAME_CHARS, Status::Fail, "name uses a character outside the allowed set").evidence(format!("{name:?}")), path));
        }
    }
    if bad == 0 {
        out.push(Finding::new(NAME_CHARS, Status::Pass, "all names use allowed characters only"));
    }
}

fn name_length(p: &PackageProfile, w: &Walk, out: &mut Out) {
    let mut bad = 0;
    for (path, name) in names(w) {
        if name.chars().count() > p.max_name_len {
            bad += 1;
            out.push(file(Finding::new(NAME_LENGTH, Status::Warning, format!("name is longer than {} characters", p.max_name_len)), path));
        }
    }
    if bad == 0 {
        out.push(Finding::new(NAME_LENGTH, Status::Pass, "all names are short enough"));
    }
}

fn name_collision(w: &Walk, out: &mut Out) {
    let mut seen: BTreeMap<String, &str> = BTreeMap::new();
    let mut bad = 0;
    for (path, _) in names(w) {
        if let Some(first) = seen.insert(path.to_lowercase(), path) {
            bad += 1;
            out.push(file(Finding::new(NAME_COLLISION, Status::Fail, "differs only in case from another path").evidence(first.to_string()), path));
        }
    }
    if bad == 0 {
        out.push(Finding::new(NAME_COLLISION, Status::Pass, "no two paths differ only in case"));
    }
}

fn load_manifest(req: &ValidationRequest, w: &Walk) -> Result<Manifest, String> {
    let spec = req.profile.manifest.as_ref().ok_or_else(|| "the profile has no manifest".to_string())?;
    let entry = w.files.iter().find(|e| e.path == spec.file).ok_or_else(|| format!("{} is missing", spec.file))?;
    if entry.size > req.limits.max_manifest_bytes {
        return Err(format!("{} is larger than the limit", spec.file));
    }
    let bytes = std::fs::read(req.root.join(&spec.file)).map_err(|e| e.to_string())?;
    let text = String::from_utf8(bytes).map_err(|_| format!("{} is not UTF-8", spec.file))?;
    Ok(manifest::parse(&text, spec.algorithm))
}

fn integ_manifest(p: &PackageProfile, m: &Result<Manifest, String>, out: &mut Out) {
    match (&p.manifest, m) {
        (None, _) => out.push(Finding::new(INTEG_MANIFEST, Status::NotApplicable, "the profile has no manifest")),
        (Some(s), Err(e)) => out.push(file(Finding::new(INTEG_MANIFEST, Status::Fail, e.clone()), &s.file)),
        (Some(s), Ok(m)) => {
            for (n, why) in &m.problems {
                out.push(Finding::new(INTEG_MANIFEST, Status::Fail, format!("line {n}: {why}")).at(Location {
                    file: Some(s.file.clone()),
                    line: Some(u32::try_from(*n).unwrap_or(u32::MAX)),
                    ..Location::default()
                }));
            }
            if m.entries.is_empty() {
                out.push(file(Finding::new(INTEG_MANIFEST, Status::Fail, "manifest lists no file"), &s.file));
            } else if m.problems.is_empty() {
                out.push(file(Finding::new(INTEG_MANIFEST, Status::Pass, format!("manifest lists {} file(s)", m.entries.len())), &s.file));
            }
        }
    }
}

fn integ_compare(rule: &str, req: &ValidationRequest, w: &Walk, m: &Result<Manifest, String>, control: &ValidationControl, out: &mut Out) {
    let (Some(spec), Ok(m)) = (&req.profile.manifest, m) else {
        out.push(Finding::new(rule, Status::Unchecked, "no usable manifest to compare with"));
        return;
    };
    match rule {
        INTEG_LISTED => {
            let mut bad = 0;
            for e in w.files.iter().filter(|e| e.path != spec.file) {
                if !m.entries.contains_key(&e.path) {
                    bad += 1;
                    out.push(file(Finding::new(rule, Status::Fail, "file is not listed in the manifest"), &e.path));
                }
            }
            if bad == 0 {
                out.push(Finding::new(rule, Status::Pass, "every file is listed in the manifest"));
            }
        }
        INTEG_STALE => {
            let mut bad = 0;
            // one set for the whole walk: a scan per manifest entry made 20 000 files 90 times slower than 1 000
            let present: HashSet<&str> = w.files.iter().map(|e| e.path.as_str()).collect();
            for path in m.entries.keys() {
                if !present.contains(path.as_str()) {
                    bad += 1;
                    out.push(file(Finding::new(rule, Status::Fail, "manifest entry has no file"), path));
                }
            }
            if bad == 0 {
                out.push(Finding::new(rule, Status::Pass, "every manifest entry has a file"));
            }
        }
        _ => {
            let mut bad = 0;
            let present: HashSet<&str> = w.files.iter().map(|e| e.path.as_str()).collect();
            for (path, want) in &m.entries {
                if !present.contains(path.as_str()) {
                    continue; // reported by PKG.INTEG.004
                }
                match hashing::file_hash(&req.root.join(path), spec.algorithm, &control.cancel) {
                    Ok(Some(got)) if got == *want => {}
                    Ok(Some(got)) => {
                        bad += 1;
                        out.push(file(
                            Finding::new(rule, Status::Fail, "hash differs from the manifest").evidence(format!("manifest {want}, file {got}")),
                            path,
                        ));
                    }
                    Ok(None) => {
                        out.push(Finding::new(rule, Status::Interrupted, "validation cancelled"));
                        return;
                    }
                    Err(e) => {
                        bad += 1;
                        out.push(file(Finding::new(rule, Status::Unchecked, "file could not be read").evidence(e.to_string()), path));
                    }
                }
            }
            if bad == 0 {
                out.push(Finding::new(rule, Status::Pass, format!("{} hash(es) match the manifest", m.entries.len())));
            }
        }
    }
}

fn integ_incomplete(w: &Walk, out: &mut Out) {
    let mut bad = 0;
    for (path, name) in names(w) {
        if name.to_ascii_uppercase().ends_with(".INCOMPLETE") {
            bad += 1;
            out.push(file(Finding::new(INTEG_INCOMPLETE, Status::Fail, "unfinished delivery left behind"), path));
        }
    }
    if bad == 0 {
        out.push(Finding::new(INTEG_INCOMPLETE, Status::Pass, "no unfinished delivery"));
    }
}
