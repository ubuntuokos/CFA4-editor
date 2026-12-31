use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::*;
use crate::rules::*;

const AM_NS: &str = "http://www.smpte-ra.org/schemas/429-9/2007/AM";
const H: &str = "2jmj7l5rSw0yVb/vlWAYkK/YBwk=";

fn dir(name: &str) -> PathBuf {
    // a counter keeps tests that ask for the same name from clearing each other's package while they run in parallel
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let d = std::env::temp_dir().join(format!("cfa4-dcp-validate-{}", std::process::id())).join(format!("{name}-{n}"));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn uuid(n: u32) -> String {
    format!("urn:uuid:{n:08x}-2222-4333-8444-555555555555")
}

/// A small SMPTE package: an asset map, a packing list, a playlist and a picture file. `paths`
/// replaces the chunk paths (asset 1 PKL, 2 CPL, 3 picture).
fn package(root: &Path, paths: [&str; 3]) {
    package_with(root, paths, Edit::default());
}

/// Text replacements applied to the documents before they are written; the packing list's hash
/// and size of the CPL are of the edited CPL.
#[derive(Default)]
struct Edit {
    am: Vec<(&'static str, String)>,
    pkl: Vec<(&'static str, String)>,
    cpl: Vec<(&'static str, String)>,
    /// The picture file (`MXF!` when `None`).
    picture: Option<Vec<u8>>,
}

fn edit(mut text: String, edits: &[(&'static str, String)]) -> String {
    for (from, to) in edits {
        assert!(text.contains(from), "{from} is not in the document");
        text = text.replacen(from, to, 1);
    }
    text
}

fn package_with(root: &Path, paths: [&str; 3], e: Edit) {
    let am = format!(
        r#"<AssetMap xmlns="{AM_NS}"><Id>{}</Id><Creator>t</Creator><VolumeCount>1</VolumeCount><IssueDate>2026-11-09T00:00:00Z</IssueDate><Issuer>t</Issuer><AssetList>
<Asset><Id>{}</Id><PackingList>true</PackingList><ChunkList><Chunk><Path>{}</Path></Chunk></ChunkList></Asset>
<Asset><Id>{}</Id><ChunkList><Chunk><Path>{}</Path></Chunk></ChunkList></Asset>
<Asset><Id>{}</Id><ChunkList><Chunk><Path>{}</Path></Chunk></ChunkList></Asset>
</AssetList></AssetMap>"#,
        uuid(9),
        uuid(1),
        paths[0],
        uuid(2),
        paths[1],
        uuid(3),
        paths[2]
    );
    let am = edit(am, &e.am);
    let cpl = format!(
        r#"<CompositionPlaylist xmlns="http://www.smpte-ra.org/schemas/429-7/2006/CPL"><Id>{}</Id><IssueDate>2026-11-09T00:00:00Z</IssueDate><ContentTitleText>T</ContentTitleText><ContentKind>test</ContentKind><ContentVersion><Id>urn:uuid:00000005-2222-4333-8444-555555555555</Id><LabelText>T</LabelText></ContentVersion><ReelList><Reel><Id>{}</Id><AssetList>
<MainMarkers><Id>{}</Id><EditRate>24 1</EditRate><IntrinsicDuration>1</IntrinsicDuration><MarkerList><Marker><Label>FFOC</Label><Offset>0</Offset></Marker><Marker><Label>LFOC</Label><Offset>0</Offset></Marker></MarkerList></MainMarkers>
<MainPicture><Id>{}</Id><EditRate>24 1</EditRate><IntrinsicDuration>1</IntrinsicDuration><Duration>1</Duration><FrameRate>24 1</FrameRate><ScreenAspectRatio>1998 1080</ScreenAspectRatio></MainPicture>
</AssetList></Reel></ReelList></CompositionPlaylist>"#,
        uuid(2),
        uuid(4),
        uuid(6),
        uuid(3)
    );
    let cpl = edit(cpl, &e.cpl);
    let picture: &[u8] = e.picture.as_deref().unwrap_or(b"MXF!");
    let digest = |b: &[u8]| cfa4_dcp::sha1::base64(&cfa4_dcp::sha1::sha1(b));
    let pkl = format!(
        r#"<PackingList xmlns="http://www.smpte-ra.org/schemas/429-8/2007/PKL"><Id>{}</Id><IssueDate>2026-11-09T00:00:00Z</IssueDate><Issuer>t</Issuer><Creator>t</Creator><AssetList>
<Asset><Id>{}</Id><Hash>{}</Hash><Size>{}</Size><Type>text/xml</Type></Asset>
<Asset><Id>{}</Id><Hash>{}</Hash><Size>{}</Size><Type>application/mxf</Type></Asset>
</AssetList></PackingList>"#,
        uuid(1),
        uuid(2),
        digest(cpl.as_bytes()),
        cpl.len(),
        uuid(3),
        digest(picture),
        picture.len()
    );
    let pkl = edit(pkl, &e.pkl);
    std::fs::write(root.join("ASSETMAP.xml"), am).unwrap();
    std::fs::write(root.join("pkl.xml"), pkl).unwrap();
    std::fs::write(root.join("cpl.xml"), cpl).unwrap();
    std::fs::write(root.join("picture.mxf"), picture).unwrap();
}

const GOOD: [&str; 3] = ["pkl.xml", "cpl.xml", "picture.mxf"];

fn validate(root: &Path, profile: &str) -> ValidationReport {
    let req = ValidationRequest::new(root, Profile::builtin(profile).unwrap());
    NativeValidator.validate(&req, &ValidationControl::new()).unwrap()
}

fn statuses(r: &ValidationReport, rule: &str) -> Vec<Status> {
    r.findings.iter().filter(|f| f.rule == rule).map(|f| f.status).collect()
}

#[test]
fn quick_scan_of_a_good_package_passes() {
    let d = dir("good");
    package(&d, GOOD);
    let r = validate(&d, "quick-scan");
    assert_eq!(r.verdict, Verdict::Pass, "{:?}", outcome(&r));
    assert_eq!(r.standard, Some(cfa4_dcp::Standard::Smpte));
    assert_eq!(r.documents.packing_lists, [cfa4_dcp::Uuid::parse(&uuid(1)).unwrap()]);
    assert_eq!(r.documents.compositions, [cfa4_dcp::Uuid::parse(&uuid(2)).unwrap()]);
    assert_eq!(r.assets_checked, 3);
    assert_eq!(r.counts.pass, 6);
    assert!(r.findings.iter().all(|f| f.status == Status::Pass));
}

#[test]
fn incomplete_checks_never_pass() {
    let d = dir("incomplete");
    package_with(&d, GOOD, Edit { picture: Some(good_track_file()), ..Edit::default() });
    // DCP.REF.001 is a reference-engine rule the native backend never implements
    let mut p = Profile::builtin("quick-scan").unwrap();
    p.rules.push(ProfileRule { rule: REF_ENGINE.into(), required: true });
    let r = NativeValidator.validate(&ValidationRequest::new(&d, p), &ValidationControl::new()).unwrap();
    assert_eq!(r.verdict, Verdict::Incomplete, "{:?}", outcome(&r));
    assert_eq!(statuses(&r, REF_ENGINE), [Status::Unchecked]);
    assert!(r.findings.iter().any(|f| f.rule == REF_ENGINE && f.message.contains("not implemented")));
    // every profile rule is reported
    let r = validate(&d, "smpte-cinema");
    let p = Profile::builtin("smpte-cinema").unwrap();
    for pr in &p.rules {
        assert!(r.findings.iter().any(|f| f.rule == pr.rule), "{} missing", pr.rule);
    }
}

#[test]
fn standard_of_the_profile() {
    let d = dir("standard");
    package(&d, GOOD);
    assert_eq!(statuses(&validate(&d, "smpte-cinema"), STD_CONSISTENT), [Status::Pass]);
    let r = validate(&d, "interop-cinema");
    assert_eq!(statuses(&r, STD_CONSISTENT), [Status::Fail; 3]);
    assert_eq!(r.verdict, Verdict::Fail);
}

#[test]
fn missing_asset_map() {
    let d = dir("no-am");
    let r = validate(&d, "quick-scan");
    assert_eq!(r.verdict, Verdict::Fail);
    assert_eq!(statuses(&r, AM_PRESENT), [Status::Fail]);
    assert_eq!(statuses(&r, PKL_DOCUMENT), [Status::Unchecked]);
}

#[test]
fn interop_asset_map_name_and_both_names() {
    let d = dir("both");
    package(&d, GOOD);
    std::fs::copy(d.join("ASSETMAP.xml"), d.join("ASSETMAP")).unwrap();
    let r = validate(&d, "quick-scan");
    assert_eq!(statuses(&r, AM_PRESENT), [Status::Warning]);
    assert_eq!(r.verdict, Verdict::Pass, "a warning does not fail");
    // a SMPTE asset map under the Interop name
    std::fs::remove_file(d.join("ASSETMAP.xml")).unwrap();
    let r = validate(&d, "quick-scan");
    assert_eq!(statuses(&r, AM_PRESENT), [Status::Fail]);
    assert_eq!(r.verdict, Verdict::Fail);
    // an Interop asset map under ASSETMAP passes; under ASSETMAP.xml it is a warning
    let am = std::fs::read_to_string(d.join("ASSETMAP"))
        .unwrap()
        .replace(AM_NS, cfa4_dcp::ns::INTEROP_AM)
        .replace("<PackingList>true</PackingList>", "<PackingList/>");
    std::fs::write(d.join("ASSETMAP"), &am).unwrap();
    assert_eq!(statuses(&validate(&d, "quick-scan"), AM_PRESENT), [Status::Pass]);
    std::fs::rename(d.join("ASSETMAP"), d.join("ASSETMAP.xml")).unwrap();
    assert_eq!(statuses(&validate(&d, "quick-scan"), AM_PRESENT), [Status::Warning]);
}

#[test]
fn unsafe_and_missing_paths() {
    let d = dir("paths");
    package(&d, ["pkl.xml", "../cpl.xml", "/etc/hostname"]);
    let r = validate(&d, "quick-scan");
    assert_eq!(r.verdict, Verdict::Fail);
    assert_eq!(statuses(&r, AM_PATH_SAFE), [Status::Fail, Status::Fail]);
    let f = r.findings.iter().find(|f| f.rule == AM_PATH_SAFE).unwrap();
    assert_eq!(f.location.file.as_deref(), Some("ASSETMAP.xml"));
    assert_eq!(f.location.line, Some(3));
    assert_eq!(f.location.asset, cfa4_dcp::Uuid::parse(&uuid(2)));
    // the CPL was refused, so it could not be opened
    assert_eq!(statuses(&r, CPL_DOCUMENT), [Status::Unchecked]);

    let d = dir("missing");
    package(&d, ["pkl.xml", "cpl.xml", "gone.mxf"]);
    let r = validate(&d, "quick-scan");
    assert_eq!(statuses(&r, AM_FILE_EXISTS), [Status::Fail]);
    assert_eq!(statuses(&r, AM_PATH_SAFE), [Status::Pass]);

    let d = dir("dir");
    package(&d, ["pkl.xml", "cpl.xml", "sub"]);
    std::fs::create_dir(d.join("sub")).unwrap();
    assert_eq!(statuses(&validate(&d, "quick-scan"), AM_FILE_EXISTS), [Status::Fail]);
}

#[cfg(unix)]
#[test]
fn symbolic_links_stay_inside() {
    let outside = dir("outside");
    std::fs::write(outside.join("secret.mxf"), b"x").unwrap();
    let d = dir("links");
    package(&d, ["pkl.xml", "cpl.xml", "out.mxf"]);
    std::os::unix::fs::symlink(outside.join("secret.mxf"), d.join("out.mxf")).unwrap();
    let r = validate(&d, "quick-scan");
    assert_eq!(statuses(&r, AM_PATH_SAFE), [Status::Fail]);
    // a link inside the package is fine
    let d = dir("links-in");
    package(&d, ["pkl.xml", "cpl.xml", "link.mxf"]);
    std::os::unix::fs::symlink(d.join("picture.mxf"), d.join("link.mxf")).unwrap();
    assert_eq!(validate(&d, "quick-scan").verdict, Verdict::Pass);
}

#[test]
fn broken_documents_are_findings() {
    let d = dir("broken");
    package(&d, GOOD);
    let pkl = std::fs::read_to_string(d.join("pkl.xml")).unwrap();
    std::fs::write(d.join("pkl.xml"), pkl.replace("<Size>4</Size>", "<Size>four</Size><Extra/>")).unwrap();
    std::fs::write(d.join("cpl.xml"), "<CompositionPlaylist").unwrap();
    let r = validate(&d, "quick-scan");
    assert_eq!(statuses(&r, PKL_DOCUMENT), [Status::Fail, Status::Warning]);
    let f = r.findings.iter().find(|f| f.rule == PKL_DOCUMENT).unwrap();
    assert_eq!(f.location.element.as_deref(), Some("PackingList/AssetList/Asset[2]/Size"));
    assert!(f.location.line.is_some());
    assert!(statuses(&r, CPL_DOCUMENT).iter().all(|s| *s == Status::Fail));
    assert_eq!(r.verdict, Verdict::Fail);
}

#[test]
fn no_packing_list() {
    let d = dir("no-pkl");
    package(&d, GOOD);
    let am = std::fs::read_to_string(d.join("ASSETMAP.xml")).unwrap();
    std::fs::write(d.join("ASSETMAP.xml"), am.replace("<PackingList>true</PackingList>", "")).unwrap();
    let r = validate(&d, "quick-scan");
    assert_eq!(statuses(&r, PKL_DOCUMENT), [Status::Fail]);
}

#[test]
fn cancellation_interrupts() {
    let d = dir("cancel");
    package(&d, GOOD);
    let c = ValidationControl::new();
    c.cancel();
    let r = NativeValidator.validate(&ValidationRequest::new(&d, Profile::builtin("quick-scan").unwrap()), &c).unwrap();
    assert_eq!(r.verdict, Verdict::Interrupted);
    assert!(r.counts.interrupted > 0);
    // a cancel is reported even when discovery stops early
    let r = NativeValidator.validate(&ValidationRequest::new(dir("cancel-no-am"), Profile::builtin("quick-scan").unwrap()), &c).unwrap();
    assert_eq!(r.verdict, Verdict::Interrupted);
    assert_eq!(statuses(&r, PKL_DOCUMENT), [Status::Interrupted]);
}

#[test]
fn progress_is_reported() {
    let d = dir("progress");
    package(&d, GOOD);
    let n = std::sync::Arc::new(AtomicUsize::new(0));
    let stages = std::sync::Arc::new(Mutex::new(Vec::new()));
    let (n2, s2) = (n.clone(), stages.clone());
    let c = ValidationControl::new().with_progress(move |p| {
        n2.fetch_add(1, Ordering::Relaxed);
        s2.lock().unwrap().push(p.stage);
    });
    NativeValidator.validate(&ValidationRequest::new(&d, Profile::builtin("quick-scan").unwrap()), &c).unwrap();
    assert!(n.load(Ordering::Relaxed) >= 2);
    assert!(stages.lock().unwrap().iter().any(|s| s == "documents"));
}

#[test]
fn root_must_be_a_directory() {
    let d = dir("file-root");
    std::fs::write(d.join("f"), b"").unwrap();
    for root in [d.join("f"), d.join("nothing")] {
        let req = ValidationRequest::new(root, Profile::builtin("quick-scan").unwrap());
        assert!(matches!(NativeValidator.validate(&req, &ValidationControl::new()), Err(ValidationError::NotADirectory(_))));
    }
}

#[test]
fn verdict_rules() {
    let p = Profile {
        id: "t".into(),
        version: 1,
        title: "t".into(),
        standard: None,
        rules: vec![ProfileRule { rule: "A".into(), required: true }, ProfileRule { rule: "B".into(), required: false }],
    };
    let f = |rule: &str, s| Finding::new(rule, s, "");
    assert_eq!(Verdict::of(&p, &[f("A", Status::Pass)]), Verdict::Pass);
    assert_eq!(Verdict::of(&p, &[f("A", Status::NotApplicable), f("B", Status::Fail)]), Verdict::Pass, "optional rules never decide");
    assert_eq!(Verdict::of(&p, &[f("A", Status::Pass), f("A", Status::Fail)]), Verdict::Fail);
    assert_eq!(Verdict::of(&p, &[f("A", Status::Unchecked)]), Verdict::Incomplete);
    assert_eq!(Verdict::of(&p, &[f("A", Status::Skipped)]), Verdict::Incomplete);
    assert_eq!(Verdict::of(&p, &[]), Verdict::Incomplete, "a required rule without a finding is unchecked");
    assert_eq!(Verdict::of(&p, &[f("A", Status::Fail), f("B", Status::Interrupted)]), Verdict::Interrupted);
}

#[test]
fn qc_mapping() {
    assert_eq!(Status::Pass.qc(), Some(QcStatus::Pass));
    assert_eq!(Status::Warning.qc(), Some(QcStatus::Warn));
    assert_eq!(Status::Fail.qc(), Some(QcStatus::Fail));
    for s in [Status::Skipped, Status::Unchecked, Status::Interrupted] {
        assert_eq!(s.qc(), Some(QcStatus::NotRun));
    }
    assert_eq!(Status::NotApplicable.qc(), None);
}

#[test]
fn builtin_profiles() {
    let all = Profile::all();
    assert_eq!(all.len(), 10);
    for p in &all {
        let mut ids: Vec<&str> = p.rules.iter().map(|r| r.rule.as_str()).collect();
        for id in &ids {
            assert!(rules::find(id).is_some(), "{}: unknown rule {id}", p.id);
        }
        let n = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), n, "{}: a rule twice", p.id);
        assert!(p.rules.iter().any(|r| r.rule == AM_PRESENT && r.required));
    }
    assert!(Profile::builtin("nope").is_none());
    let quick = Profile::builtin("quick-scan").unwrap();
    assert!(!quick.contains(PKL_HASH), "Quick Scan never claims full integrity");
    let mut ids: Vec<&str> = rules::RULES.iter().map(|r| r.id).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), rules::RULES.len());
}

#[test]
fn report_json_and_markdown() {
    let d = dir("report");
    package(&d, ["pkl.xml", "cpl.xml", "a|b.mxf"]);
    let r = validate(&d, "full-integrity");
    let json = r.to_json();
    assert!(json.contains("\"schema\": \"cfa4-dcp-report/1\""));
    assert!(json.contains("\"verdict\": \"FAIL\""));
    assert!(json.contains("\"status\": \"UNCHECKED\""));
    assert_eq!(ValidationReport::from_json(&json), Some(r.clone()));
    assert_eq!(ValidationReport::from_json(&json.replace("cfa4-dcp-report/1", "other/1")), None);
    let md = r.to_markdown();
    assert!(md.starts_with("# DCP validation: Fail"));
    assert!(md.contains("a\\|b.mxf"));
    let first = md.lines().position(|l| l.starts_with("| Fail")).unwrap();
    let pass = md.lines().position(|l| l.starts_with("| Pass")).unwrap();
    assert!(first < pass, "failures first");
    assert!(r.by_rule().contains_key(AM_FILE_EXISTS));
}

#[test]
fn report_html_is_escaped_and_self_contained() {
    let d = dir("report-html");
    package(&d, ["pkl.xml", "cpl.xml", "a.mxf"]);
    let mut r = validate(&d, "full-integrity");
    r.findings[0].message = "a<b>&\"x\".mxf".into();
    r.findings[0].status = Status::Fail;
    let html = r.to_html();
    assert!(html.starts_with("<!doctype html>") && html.trim_end().ends_with("</html>"));
    assert!(html.contains("a&lt;b&gt;&amp;&quot;x&quot;.mxf"), "the message is escaped");
    assert!(!html.contains("a<b>"), "no raw markup from the package");
    assert!(!html.contains("<script") && !html.contains("http://") && !html.contains("https://"), "no scripts, no external files");
    assert!(html.contains("class=\"verdict FAIL\">FAIL"));
    let fail = html.find("<tr class=\"FAIL\">").unwrap();
    let pass = html.find("<tr class=\"PASS\">").unwrap();
    assert!(fail < pass, "failures first");
}

#[test]
fn timestamps() {
    assert_eq!(report::rfc3339(0), "1970-01-01T00:00:00Z");
    assert_eq!(report::rfc3339(951_782_400), "2000-02-29T00:00:00Z");
    assert_eq!(report::rfc3339(1_794_258_022), "2026-11-09T21:00:22Z");
    assert_eq!(report::now().len(), 20);
}

#[test]
fn capabilities() {
    let c = NativeValidator.capabilities();
    assert_eq!(c.id, "native");
    assert!(c.rules.iter().all(|r| rules::find(r).is_some()));
}

#[test]
fn documents_over_the_limit_are_unchecked_not_passed() {
    let d = dir("doc-limit");
    package(&d, GOOD);
    let run = |max_documents| {
        let mut req = ValidationRequest::new(&d, Profile::builtin("quick-scan").unwrap());
        req.limits.max_documents = max_documents;
        NativeValidator.validate(&req, &ValidationControl::new()).unwrap()
    };
    let r = run(1);
    assert_eq!(statuses(&r, PKL_DOCUMENT), [Status::Pass]);
    assert_eq!(statuses(&r, CPL_DOCUMENT), [Status::Unchecked]);
    assert_eq!(r.verdict, Verdict::Incomplete);
    let r = run(0);
    assert_eq!(statuses(&r, PKL_DOCUMENT), [Status::Unchecked]);
    assert_eq!(r.verdict, Verdict::Incomplete);
}

#[test]
fn limits_and_unopened_documents_are_unchecked() {
    let d = dir("asset-limit");
    package(&d, GOOD);
    let mut req = ValidationRequest::new(&d, Profile::builtin("quick-scan").unwrap());
    req.limits.max_assets = 2;
    let r = NativeValidator.validate(&req, &ValidationControl::new()).unwrap();
    assert_eq!(statuses(&r, AM_PATH_SAFE), [Status::Unchecked]);
    assert_eq!(statuses(&r, AM_FILE_EXISTS), [Status::Unchecked]);
    assert_ne!(r.verdict, Verdict::Pass);

    let d = dir("pkl-gone");
    package(&d, ["gone.xml", "cpl.xml", "picture.mxf"]);
    std::fs::remove_file(d.join("pkl.xml")).unwrap();
    let r = validate(&d, "quick-scan");
    assert_eq!(statuses(&r, AM_FILE_EXISTS), [Status::Fail]);
    assert_eq!(statuses(&r, PKL_DOCUMENT), [Status::Unchecked]);
    assert_eq!(r.verdict, Verdict::Fail);
}

/// Rule and status of every finding, for assertion messages. The report text is not printed: it
/// holds the package's ids, and test logs are not the place for them.
fn outcome(r: &ValidationReport) -> Vec<(&str, Status)> {
    r.findings.iter().map(|f| (f.rule.as_str(), f.status)).collect()
}

#[test]
fn duplicate_chunk_paths_fail() {
    let d = dir("dup-path");
    package(&d, ["pkl.xml", "cpl.xml", "cpl.xml"]);
    let r = validate(&d, "quick-scan");
    assert_eq!(statuses(&r, AM_DOCUMENT), [Status::Fail]);
    assert_eq!(r.verdict, Verdict::Fail);
}

#[test]
fn xml_media_type_is_case_insensitive() {
    let d = dir("mime-case");
    package(&d, GOOD);
    let pkl = std::fs::read_to_string(d.join("pkl.xml")).unwrap();
    std::fs::write(d.join("pkl.xml"), pkl.replace("text/xml", "Text/XML;charset=UTF-8")).unwrap();
    let r = validate(&d, "quick-scan");
    assert_eq!(r.verdict, Verdict::Pass, "{:?}", outcome(&r));
    assert_eq!(r.documents.compositions, [cfa4_dcp::Uuid::parse(&uuid(2)).unwrap()]);
}

fn edited(name: &str, e: Edit, profile: &str) -> ValidationReport {
    let d = dir(name);
    package_with(&d, GOOD, e);
    validate(&d, profile)
}

#[test]
fn full_integrity_of_a_good_package_passes() {
    let r = edited("integrity-good", Edit::default(), "full-integrity");
    assert_eq!(r.verdict, Verdict::Pass, "{:?}", outcome(&r));
    for rule in [AM_UNIQUE_IDS, AM_HAS_PKL, PKL_IN_ASSETMAP, PKL_SIZE, PKL_HASH, CPL_IN_PKL, CPL_ASSETS_IN_PKL, CPL_DURATIONS, CPL_REEL_SYNC] {
        assert_eq!(statuses(&r, rule), [Status::Pass], "{rule}");
    }
    assert!(r.findings.iter().any(|f| f.rule == PKL_HASH && f.message.starts_with("2 files")));
    // Quick Scan does not hash
    let quick = edited("integrity-quick", Edit::default(), "quick-scan");
    assert!(statuses(&quick, PKL_HASH).is_empty());
}

#[test]
fn size_and_hash_mismatches_fail() {
    let d = dir("hash");
    package(&d, GOOD);
    std::fs::write(d.join("picture.mxf"), b"MXF?").unwrap();
    let r = validate(&d, "full-integrity");
    assert_eq!(statuses(&r, PKL_SIZE), [Status::Pass]);
    assert_eq!(statuses(&r, PKL_HASH), [Status::Fail]);
    assert_eq!(r.verdict, Verdict::Fail);
    let f = r.findings.iter().find(|f| f.rule == PKL_HASH).unwrap();
    assert_eq!(f.location.file.as_deref(), Some("picture.mxf"));
    assert_eq!(f.location.asset, cfa4_dcp::Uuid::parse(&uuid(3)));
    std::fs::write(d.join("picture.mxf"), b"MXF!!").unwrap();
    let r = validate(&d, "full-integrity");
    assert_eq!(statuses(&r, PKL_SIZE), [Status::Fail]);
    assert_eq!(statuses(&r, PKL_HASH), [Status::Fail]);
}

#[test]
fn asset_map_and_packing_list_consistency() {
    // the same id twice in the asset map, and a packing list asset the asset map lacks
    let dup = format!("<Asset><Id>{}</Id><ChunkList><Chunk><Path>cpl.xml</Path></Chunk></ChunkList></Asset>\n</AssetList>", uuid(2));
    let extra = format!("<Asset><Id>{}</Id><Hash>{H}</Hash><Size>1</Size><Type>application/mxf</Type></Asset>\n</AssetList>", uuid(7));
    let r = edited("consistency", Edit { am: vec![("</AssetList>", dup)], pkl: vec![("</AssetList>", extra)], ..Edit::default() }, "full-integrity");
    assert_eq!(statuses(&r, AM_UNIQUE_IDS), [Status::Fail]);
    assert_eq!(statuses(&r, PKL_IN_ASSETMAP), [Status::Fail]);
    // its size and hash cannot be checked without a file
    assert_eq!(statuses(&r, PKL_SIZE), [Status::Unchecked]);
    assert_eq!(statuses(&r, PKL_HASH), [Status::Unchecked]);
    assert_eq!(r.verdict, Verdict::Fail);

    // no packing list at all
    let r = edited("no-pkl-flag", Edit { am: vec![("<PackingList>true</PackingList>", String::new())], ..Edit::default() }, "full-integrity");
    assert_eq!(statuses(&r, AM_HAS_PKL), [Status::Fail]);
    assert!(statuses(&r, PKL_HASH).contains(&Status::Unchecked));
}

#[test]
fn composition_assets_and_packing_lists() {
    // the picture is in the asset map but no packing list names it
    let r = edited(
        "cpl-assets",
        Edit {
            pkl: vec![("application/mxf", "application/mxf".into()), ("<Asset><Id>urn:uuid:00000003", "<Asset><Id>urn:uuid:00000008".into())],
            ..Edit::default()
        },
        "full-integrity",
    );
    assert_eq!(statuses(&r, CPL_ASSETS_IN_PKL), [Status::Fail], "{:?}", outcome(&r));
    // a reel asset that is not in the package at all: a version file
    let sound = format!("<MainSound><Id>{}</Id><EditRate>24 1</EditRate><IntrinsicDuration>1</IntrinsicDuration></MainSound>\n</AssetList>", uuid(10));
    let r = edited("cpl-vf", Edit { cpl: vec![("</AssetList>", sound)], ..Edit::default() }, "full-integrity");
    assert_eq!(statuses(&r, CPL_ASSETS_IN_PKL), [Status::Warning]);
    assert_eq!(statuses(&r, CPL_REEL_SYNC), [Status::Pass]);
    assert_eq!(r.verdict, Verdict::Pass, "a version file is not a failure: {:?}", outcome(&r));
}

#[test]
fn composition_outside_the_packing_lists_fails() {
    let d = dir("cpl-outside");
    let extra = format!("<Asset><Id>{}</Id><ChunkList><Chunk><Path>cpl2.xml</Path></Chunk></ChunkList></Asset>\n</AssetList>", uuid(8));
    package_with(&d, GOOD, Edit { am: vec![("</AssetList>", extra)], ..Edit::default() });
    std::fs::copy(d.join("cpl.xml"), d.join("cpl2.xml")).unwrap();
    let r = validate(&d, "full-integrity");
    assert_eq!(statuses(&r, CPL_IN_PKL), [Status::Fail]);
    assert_eq!(r.findings.iter().find(|f| f.rule == CPL_IN_PKL).unwrap().location.file.as_deref(), Some("cpl2.xml"));
}

#[test]
fn durations_and_reel_sync() {
    let r = edited(
        "entry",
        Edit { cpl: vec![("<Duration>1</Duration>", "<EntryPoint>1</EntryPoint><Duration>1</Duration>".into())], ..Edit::default() },
        "full-integrity",
    );
    assert_eq!(statuses(&r, CPL_DURATIONS), [Status::Fail]);
    let f = r.findings.iter().find(|f| f.rule == CPL_DURATIONS).unwrap();
    assert_eq!(f.location.element.as_deref(), Some("ReelList/Reel[1]/AssetList/MainPicture"));
    assert!(f.location.line.is_some());

    // a sound track two edit units long next to a one-unit picture
    let sound = format!("<MainSound><Id>{}</Id><EditRate>24 1</EditRate><IntrinsicDuration>2</IntrinsicDuration></MainSound>\n</AssetList>", uuid(10));
    let r = edited("sync", Edit { cpl: vec![("</AssetList>", sound)], ..Edit::default() }, "full-integrity");
    assert_eq!(statuses(&r, CPL_REEL_SYNC), [Status::Fail]);
    // another edit rate
    let sound = format!("<MainSound><Id>{}</Id><EditRate>48 1</EditRate><IntrinsicDuration>2</IntrinsicDuration></MainSound>\n</AssetList>", uuid(10));
    let r = edited("rate", Edit { cpl: vec![("</AssetList>", sound)], ..Edit::default() }, "full-integrity");
    assert!(r.findings.iter().any(|f| f.rule == CPL_REEL_SYNC && f.status == Status::Fail && f.message.contains("EditRate")));
}

#[test]
fn composition_markers() {
    let markers = |m: &str| Edit {
        cpl: vec![
            ("<IntrinsicDuration>1</IntrinsicDuration><MarkerList>", "<IntrinsicDuration>3</IntrinsicDuration><MarkerList>".to_string()),
            ("<Marker><Label>FFOC</Label><Offset>0</Offset></Marker><Marker><Label>LFOC</Label><Offset>0</Offset></Marker>", m.to_string()),
            ("<IntrinsicDuration>1</IntrinsicDuration><Duration>1</Duration>", "<IntrinsicDuration>3</IntrinsicDuration><Duration>3</Duration>".into()),
        ],
        ..Edit::default()
    };
    let m = |l: &str, o: u32| format!("<Marker><Label>{l}</Label><Offset>{o}</Offset></Marker>");
    let run = |name: &str, list: String| edited(name, markers(&list), "smpte-cinema");
    let good = run("mark-good", format!("{}{}{}", m("FFOC", 0), m("FFEC", 1), m("LFOC", 2)));
    assert_eq!(statuses(&good, MARK_MARKERS), [Status::Pass], "{:?}", outcome(&good));
    let r = run("mark-range", format!("{}{}", m("FFOC", 0), m("LFOC", 3)));
    assert!(r.findings.iter().any(|f| f.rule == MARK_MARKERS && f.status == Status::Fail && f.message.contains("outside the reel")));
    let r = run("mark-dup", format!("{}{}{}", m("FFOC", 0), m("FFOC", 1), m("LFOC", 2)));
    assert!(statuses(&r, MARK_MARKERS).contains(&Status::Fail));
    let r = run("mark-order", format!("{}{}{}{}", m("FFOC", 0), m("LFEC", 1), m("FFEC", 2), m("LFOC", 2)));
    assert!(r.findings.iter().any(|f| f.rule == MARK_MARKERS && f.status == Status::Fail && f.message.contains("FFEC")));
    let r = run("mark-label", format!("{}{}{}", m("FFOC", 0), m("XXXX", 1), m("LFOC", 2)));
    assert_eq!(statuses(&r, MARK_MARKERS), [Status::Warning]);
    let r = run("mark-outside", format!("{}{}{}", m("FFTC", 0), m("FFOC", 1), m("LFOC", 2)));
    assert!(r.findings.iter().any(|f| f.rule == MARK_MARKERS && f.message.contains("outside FFOC")));
    let r = run("mark-last", format!("{}{}", m("FFOC", 1), m("LFOC", 1)));
    assert_eq!(statuses(&r, MARK_MARKERS), [Status::Warning], "FFOC at 1 is accepted, LFOC before the last frame is not: {:?}", outcome(&r));
    assert!(r.findings.iter().any(|f| f.message.contains("not at the last frame")));
    // EntryPoint and Duration in MainMarkers (as CFA4's export wrote them before plan v1.1 D6):
    // allowed by ST 429-7, rejected by libdcp, so a warning and not a failure
    let mut e = markers(&format!("{}{}{}", m("FFOC", 0), m("FFEC", 1), m("LFOC", 2)));
    e.cpl.push((
        "<IntrinsicDuration>3</IntrinsicDuration><MarkerList>",
        "<IntrinsicDuration>3</IntrinsicDuration><EntryPoint>0</EntryPoint><Duration>3</Duration><MarkerList>".into(),
    ));
    let r = edited("mark-entry", e, "smpte-cinema");
    assert_eq!(statuses(&r, MARK_MARKERS), [Status::Warning], "{:?}", outcome(&r));
    assert!(r.findings.iter().any(|f| f.rule == MARK_MARKERS && f.message.contains("EntryPoint and Duration")));
}

#[test]
fn cancel_while_hashing_interrupts() {
    let d = dir("cancel-hash");
    package(&d, GOOD);
    let c = ValidationControl::new();
    let flag = c.cancel_flag();
    let c = c.with_progress(move |p| {
        if p.stage == "hash" {
            flag.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    });
    let r = NativeValidator.validate(&ValidationRequest::new(&d, Profile::builtin("full-integrity").unwrap()), &c).unwrap();
    assert_eq!(r.verdict, Verdict::Interrupted);
    assert_eq!(statuses(&r, PKL_HASH), [Status::Interrupted]);
    assert_eq!(statuses(&r, PKL_SIZE), [Status::Pass], "rules finished before the cancel keep their result");
}

#[test]
fn chunk_length_is_the_file_length() {
    let e =
        |l: u32| Edit { am: vec![("<Path>picture.mxf</Path></Chunk>", format!("<Path>picture.mxf</Path><Length>{l}</Length></Chunk>"))], ..Edit::default() };
    let r = edited("chunk-length", e(5), "quick-scan");
    assert_eq!(statuses(&r, AM_FILE_EXISTS), [Status::Fail]);
    let r = edited("chunk-length-ok", e(4), "quick-scan");
    assert_eq!(statuses(&r, AM_FILE_EXISTS), [Status::Pass]);
}

/// One 1998 × 1080 frame of the 2K DCI profile, as `cfa4-j2k` writes it (1 guard bit, the
/// multiple component transform; plan CFA4-DCPVAL-LIBDCP-001 phases 4 and 6).
fn frame_2k() -> Vec<u8> {
    static FRAME: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    FRAME.get_or_init(encoded_2k).clone()
}

/// The frame as `cfa4-j2k` writes it.
fn encoded_2k() -> Vec<u8> {
    let (w, h) = (1998, 1080);
    let plane = cfa4_j2k::Plane { width: w, height: h, precision: 12, signed: false, dx: 1, dy: 1, data: vec![2048; (w * h) as usize] };
    let image = cfa4_j2k::Image { width: w, height: h, components: vec![plane.clone(), plane.clone(), plane], mct: false };
    cfa4_j2k::encode(&image, &cfa4_j2k::EncodeOptions::cinema_2k(24)).unwrap()
}

/// Sets byte `at` of the segment of the first main-header marker `m` (SIZ: 0 is Rsiz's high byte).
fn set_marker_byte(cs: &mut [u8], m: u16, at: usize, value: u8) {
    let mut p = 2;
    loop {
        let marker = u16::from_be_bytes([cs[p], cs[p + 1]]);
        assert_ne!(marker, 0xFF90, "marker {m:04X} not in the main header");
        let len = usize::from(u16::from_be_bytes([cs[p + 2], cs[p + 3]]));
        if marker == m {
            cs[p + 4 + at] = value;
            return;
        }
        p += 2 + len;
    }
}

/// A D-Cinema picture track file (ST 429-3) for the asset `uuid(id)` with `frames`.
fn track_file(id: u32, frames: &[Vec<u8>], rate: i32, size: (u32, u32)) -> Vec<u8> {
    use cfa4_mxf::{FrameInfo, MxfWriter, PackageIds, Pattern, PictureDesc, Rational, Umid, WriterConfig};
    let asset = cfa4_dcp::Uuid::parse(&uuid(id)).unwrap().0;
    let ids = PackageIds { material: Umid::dcinema([7; 16]), file: Umid::dcinema(asset), material_name: "T".into(), file_name: "T picture".into() };
    let mut c = WriterConfig::new(Pattern::DCinema, Rational::new(rate, 1), ids);
    c.picture = Some(PictureDesc::dcinema(3, size.0, size.1));
    let mut w = MxfWriter::new(std::io::Cursor::new(Vec::new()), c).unwrap();
    for f in frames {
        w.push_picture(f, FrameInfo::intra()).unwrap();
    }
    w.finish().unwrap().into_inner()
}

fn good_track_file() -> Vec<u8> {
    track_file(3, &[frame_2k()], 24, (1998, 1080))
}

fn media(name: &str, picture: Vec<u8>, cpl: Vec<(&'static str, String)>) -> ValidationReport {
    edited(name, Edit { picture: Some(picture), cpl, ..Edit::default() }, "smpte-cinema")
}

fn messages(r: &ValidationReport, rule: &str, status: Status) -> Vec<String> {
    r.findings.iter().filter(|f| f.rule == rule && f.status == status).map(|f| f.message.clone()).collect()
}

/// The picture's EditRate, IntrinsicDuration and Duration (the markers have no Duration).
const PICTURE_TIMING: &str = "<EditRate>24 1</EditRate><IntrinsicDuration>1</IntrinsicDuration><Duration>1</Duration>";

#[test]
fn a_dci_track_file_passes() {
    let r = media("media-good", good_track_file(), vec![]);
    for rule in [MXF_TRACK_FILES, J2K_CODESTREAM, PIC_FORMAT] {
        assert_eq!(statuses(&r, rule), [Status::Pass], "{rule}: {:?}", outcome(&r));
    }
    assert!(messages(&r, J2K_CODESTREAM, Status::Pass)[0].starts_with("1 frames in 1 picture track files"));
    // Quick Scan and Full Integrity do not open the track files
    let quick = edited("media-quick", Edit { picture: Some(good_track_file()), ..Edit::default() }, "full-integrity");
    assert!(statuses(&quick, MXF_TRACK_FILES).is_empty());
}

#[test]
fn track_files_must_match_their_reel_assets() {
    // not MXF: the codestreams and the format cannot be checked
    let r = media("media-not-mxf", b"MXF!".to_vec(), vec![]);
    assert_eq!(messages(&r, MXF_TRACK_FILES, Status::Fail), ["'picture.mxf' is not an MXF file"]);
    assert_eq!(statuses(&r, J2K_CODESTREAM), [Status::Unchecked]);
    assert_eq!(statuses(&r, PIC_FORMAT), [Status::Unchecked]);

    // another asset's file
    let r = media("media-id", track_file(8, &[frame_2k()], 24, (1998, 1080)), vec![]);
    let m = messages(&r, MXF_TRACK_FILES, Status::Fail);
    assert!(m.len() == 1 && m[0].contains("is the track file urn:uuid:00000008"), "{m:?}");

    // edit rate and duration
    let r = media("media-rate", track_file(3, &[frame_2k()], 25, (1998, 1080)), vec![]);
    assert!(messages(&r, MXF_TRACK_FILES, Status::Fail).iter().any(|m| m.contains("has the edit rate 25 1, the reel asset 24 1")));
    let r = media("media-duration", track_file(3, &[frame_2k(), frame_2k()], 24, (1998, 1080)), vec![]);
    assert!(messages(&r, MXF_TRACK_FILES, Status::Fail).iter().any(|m| m.contains("is 2 edit units long, the IntrinsicDuration is 1")));

    // a mono file as stereoscopic pictures (ST 429-10: two frames per edit unit)
    let stereo = vec![
        ("<MainPicture>", "<MainStereoscopicPicture>".to_string()),
        ("<FrameRate>24 1</FrameRate>", "<FrameRate>48 1</FrameRate>".to_string()),
        ("</MainPicture>", "</MainStereoscopicPicture>".to_string()),
    ];
    let r = media("media-stereo", good_track_file(), stereo);
    assert!(messages(&r, MXF_TRACK_FILES, Status::Fail).iter().any(|m| m.contains("has 1 frames for 1 edit units")), "{:?}", outcome(&r));
    assert_eq!(statuses(&r, PIC_FORMAT), [Status::Pass], "48 is twice the edit rate");

    // a KeyId for a file in the clear
    let key = vec![(PICTURE_TIMING, format!("{PICTURE_TIMING}<KeyId>{}</KeyId>", uuid(11)))];
    let r = media("media-key", good_track_file(), key);
    assert!(messages(&r, MXF_TRACK_FILES, Status::Fail).iter().any(|m| m.contains("is not encrypted")));
    assert_eq!(r.verdict, Verdict::Fail);
}

#[test]
fn codestreams_follow_the_dci_profile() {
    // as cfa4-j2k writes it: the profile holds
    let r = media("j2k-cfa4", track_file(3, &[encoded_2k()], 24, (1998, 1080)), vec![]);
    assert!(messages(&r, J2K_CODESTREAM, Status::Fail).is_empty(), "{:?}", outcome(&r));
    // 2 guard bits (cfa4-j2k before plan CFA4-DCPVAL-LIBDCP-001 v1.1 phase 6)
    let mut two = frame_2k();
    set_marker_byte(&mut two, 0xFF5C, 0, 2 << 5 | 2);
    let r = media("j2k-guard", track_file(3, &[two], 24, (1998, 1080)), vec![]);
    assert_eq!(messages(&r, J2K_CODESTREAM, Status::Fail), ["'picture.mxf' frame 0: 2 guard bits; the 2K profile has 1"]);
    assert_eq!(statuses(&r, MXF_TRACK_FILES), [Status::Pass]);

    // without the multiple component transform: a warning, not a failure (plan CFA4-DCPVAL-LIBDCP-001, D2)
    let mut no_mct = frame_2k();
    set_marker_byte(&mut no_mct, 0xFF52, 4, 0);
    let r = media("j2k-no-mct", track_file(3, &[no_mct], 24, (1998, 1080)), vec![]);
    assert!(messages(&r, J2K_CODESTREAM, Status::Fail).is_empty(), "{:?}", outcome(&r));
    let w = messages(&r, J2K_CODESTREAM, Status::Warning);
    assert!(w.len() == 1 && w[0].contains("no multiple component transform"), "{w:?}");

    // not the cinema profile, in both frames
    let mut part1 = frame_2k();
    set_marker_byte(&mut part1, 0xFF51, 1, 0);
    let r = media("j2k-rsiz", track_file(3, &[part1.clone(), part1], 24, (1998, 1080)), vec![(PICTURE_TIMING, PICTURE_TIMING.replace(">1<", ">2<"))]);
    assert_eq!(messages(&r, J2K_CODESTREAM, Status::Fail), ["'picture.mxf' frame 0: Rsiz is 0, the 2K digital cinema profile is 3 (2 frames)"]);

    // the descriptor says another size
    let r = media("j2k-size", track_file(3, &[frame_2k()], 24, (2048, 1080)), vec![]);
    assert!(messages(&r, J2K_CODESTREAM, Status::Fail).iter().any(|m| m.contains("the codestream is 1998 × 1080, the MXF picture descriptor 2048 × 1080")));

    // not a codestream at all
    let r = media("j2k-none", track_file(3, &[vec![0; 64]], 24, (1998, 1080)), vec![]);
    assert!(messages(&r, J2K_CODESTREAM, Status::Fail)[0].contains("no SOC marker"));
}

#[test]
fn picture_formats() {
    let r = media("pic-sar", good_track_file(), vec![("1998 1080", "2048 858".into())]);
    assert_eq!(messages(&r, PIC_FORMAT, Status::Warning), ["the ScreenAspectRatio 2048 858 is not the 1998 × 1080 of 'picture.mxf'"]);
    let r = media("pic-frame-rate", good_track_file(), vec![("<FrameRate>24 1</FrameRate>", "<FrameRate>48 1</FrameRate>".into())]);
    assert_eq!(messages(&r, PIC_FORMAT, Status::Fail), ["the FrameRate 48 1 is not the edit rate (24 1)"]);
    // 25 fps is SMPTE but not everywhere; 30000/1001 is not a cinema rate
    let rate = |n: &str| {
        vec![
            (PICTURE_TIMING, PICTURE_TIMING.replace("24 1", n)),
            ("<FrameRate>24 1</FrameRate>", format!("<FrameRate>{n}</FrameRate>")),
            (
                "<EditRate>24 1</EditRate><IntrinsicDuration>1</IntrinsicDuration><MarkerList>",
                format!("<EditRate>{n}</EditRate><IntrinsicDuration>1</IntrinsicDuration><MarkerList>"),
            ),
        ]
    };
    let r = media("pic-25", track_file(3, &[frame_2k()], 25, (1998, 1080)), rate("25 1"));
    assert_eq!(messages(&r, PIC_FORMAT, Status::Warning), ["25 fps 2K is in the Smpte standard but not every cinema server plays it"]);
    let r = media("pic-ntsc", track_file(3, &[frame_2k()], 24, (1998, 1080)), rate("30000 1001"));
    assert!(
        messages(&r, PIC_FORMAT, Status::Fail).contains(&"the edit rate 30000 1001 is not a Smpte cinema frame rate for 2K".to_string()),
        "{:?}",
        outcome(&r)
    );
    // a size outside the DCI containers
    let r = media("pic-size", track_file(3, &[frame_2k()], 24, (1920, 1080)), vec![]);
    assert!(messages(&r, PIC_FORMAT, Status::Warning).iter().any(|m| m.contains("1920 × 1080, not a DCI image size")));
}

#[test]
fn codestream_structure() {
    use crate::codestream::{component_bytes, main_header, tile_parts};
    let cs = frame_2k();
    let main = main_header(&cs).unwrap().unwrap();
    let parts = tile_parts(cs.len() as u64, main.end as u64, |at, n| Ok(cs[at as usize..at as usize + n].to_vec())).unwrap();
    assert_eq!(parts.lengths.len(), 3, "one tile-part per component");
    assert!(parts.problems.is_empty() && !parts.no_eoc, "{parts:?}");
    assert_eq!(main.end as u64 + parts.lengths.iter().sum::<u64>() + 2, cs.len() as u64);
    assert_eq!(component_bytes(&[1, 2, 3, 4, 5, 6], true), Some([5, 7, 9]));
    assert_eq!(component_bytes(&[1, 2], false), None);
    // cut short: no SOT yet
    assert!(main_header(&cs[..main.end]).unwrap().is_none());
    // DCI limits at 24 fps, and for stereoscopic pictures at 24 per eye
    let r = |n| cfa4_dcp::Rational { num: n, den: 1 };
    assert_eq!(crate::media::dci_budget(r(24), false), Some((1_302_083, 1_041_666)));
    assert_eq!(crate::media::dci_budget(r(24), true), Some((651_041, 520_833)));
    assert_eq!(crate::media::dci_budget(r(0), false), None);
}

#[test]
fn cancel_while_reading_frames_interrupts() {
    let d = dir("cancel-media");
    package_with(&d, GOOD, Edit { picture: Some(good_track_file()), ..Edit::default() });
    let c = ValidationControl::new();
    let flag = c.cancel_flag();
    let c = c.with_progress(move |p| {
        if p.stage == "media" {
            flag.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    });
    let r = NativeValidator.validate(&ValidationRequest::new(&d, Profile::builtin("smpte-cinema").unwrap()), &c).unwrap();
    assert_eq!(r.verdict, Verdict::Interrupted);
    assert_eq!(statuses(&r, MXF_TRACK_FILES), [Status::Interrupted]);
}

/// A D-Cinema track file for the asset `uuid(3)` at 24 fps, made by `cfg` and filled by `fill`.
fn dcinema_file(cfg: impl FnOnce(&mut cfa4_mxf::WriterConfig), fill: impl FnOnce(&mut cfa4_mxf::MxfWriter<std::io::Cursor<Vec<u8>>>)) -> Vec<u8> {
    use cfa4_mxf::{MxfWriter, PackageIds, Pattern, Rational, Umid, WriterConfig};
    let asset = cfa4_dcp::Uuid::parse(&uuid(3)).unwrap().0;
    let ids = PackageIds { material: Umid::dcinema([7; 16]), file: Umid::dcinema(asset), material_name: "T".into(), file_name: "T".into() };
    let mut c = WriterConfig::new(Pattern::DCinema, Rational::new(24, 1), ids);
    cfg(&mut c);
    let mut w = MxfWriter::new(std::io::Cursor::new(Vec::new()), c).unwrap();
    fill(&mut w);
    w.finish().unwrap().into_inner()
}

/// `units` edit units of `channels`-channel PCM at 48 kHz and `bits`: a 1 kHz sine of amplitude
/// `level` on the first channel, silence on the others.
fn sound_file(units: usize, channels: u32, bits: u32, level: f32) -> Vec<u8> {
    let n = units * 2000;
    let mut planar = vec![vec![0f32; n]; channels as usize];
    for (i, s) in planar[0].iter_mut().enumerate() {
        *s = level * (2.0 * std::f32::consts::PI * 1000.0 * i as f32 / 48_000.0).sin();
    }
    let pcm = cfa4_mxf::encode_pcm(&planar, bits);
    dcinema_file(|c| c.sound = vec![cfa4_mxf::SoundDesc { sample_rate: 48_000, channels, bits }], |w| w.push_sound(0, &pcm).unwrap())
}

/// The CPL's picture as a `units`-long main sound.
fn as_sound(units: usize) -> Vec<(&'static str, String)> {
    vec![
        ("<MainPicture>", "<MainSound>".into()),
        (PICTURE_TIMING, format!("<EditRate>24 1</EditRate><IntrinsicDuration>{units}</IntrinsicDuration><Duration>{units}</Duration>")),
        ("<FrameRate>24 1</FrameRate><ScreenAspectRatio>1998 1080</ScreenAspectRatio></MainPicture>", "</MainSound>".into()),
    ]
}

fn sound(name: &str, file: Vec<u8>, units: usize) -> ValidationReport {
    edited(name, Edit { picture: Some(file), cpl: as_sound(units), ..Edit::default() }, "delivery-preflight")
}

#[test]
fn sound_track_files() {
    let r = sound("aud-good", sound_file(48, 6, 24, 0.1), 48);
    assert_eq!(statuses(&r, MXF_TRACK_FILES), [Status::Pass], "{:?}", outcome(&r));
    assert_eq!(statuses(&r, AUD_PCM), [Status::Pass]);
    assert_eq!(statuses(&r, IAB_TRACK), [Status::NotApplicable]);
    // the reel has no picture now, so the picture rules have nothing to check
    assert_eq!(statuses(&r, J2K_CODESTREAM), [Status::Pass]);

    let r = sound("aud-16", sound_file(1, 6, 16, 0.1), 1);
    assert_eq!(messages(&r, AUD_PCM, Status::Fail), ["'picture.mxf' has 16 bits a sample; D-Cinema sound has 24"]);
    let r = sound("aud-4ch", sound_file(1, 4, 24, 0.1), 1);
    assert_eq!(messages(&r, AUD_PCM, Status::Warning), ["'picture.mxf' has 4 channels, not one of the ST 429-2 configurations (6, 8, 16)"]);
    // a picture where the composition expects sound
    // a composition without sound
    let r = edited("aud-silent", Edit { picture: Some(good_track_file()), ..Edit::default() }, "smpte-cinema");
    assert_eq!(statuses(&r, AUD_PCM), [Status::NotApplicable]);
    let r = sound("aud-picture", good_track_file(), 1);
    assert_eq!(statuses(&r, AUD_PCM), [Status::Unchecked]);
    assert!(statuses(&r, MXF_TRACK_FILES).contains(&Status::Fail));
}

#[test]
fn loudness_is_measured() {
    // BS.1770: a 1 kHz sine at -20 dBFS peak on one front channel is -23.0 LUFS
    let r = sound("aud-loud", sound_file(48, 6, 24, 0.1), 48);
    let f = r.findings.iter().find(|f| f.rule == AUD_LOUDNESS).unwrap();
    assert_eq!(f.status, Status::Pass, "{f:?}");
    let lufs: f64 = f.message.strip_prefix("integrated ").and_then(|m| m.split(' ').next()).unwrap().parse().unwrap();
    assert!((lufs + 23.0).abs() < 0.2, "{lufs}");
    assert!(f.evidence.as_deref().unwrap().contains("2.0 s, 6 channels at 48000 Hz"));
    // the LFE does not count
    assert_eq!(crate::audio::weights(8), [1.0, 1.0, 1.0, 0.0, 1.41, 1.41, 0.0, 0.0]);
    // a composition without sound
    let r = edited("aud-none", Edit { picture: Some(good_track_file()), ..Edit::default() }, "delivery-preflight");
    assert_eq!(statuses(&r, AUD_LOUDNESS), [Status::NotApplicable]);
}

#[test]
fn immersive_audio_frames() {
    use cfa4_iab::{Frame, FrameRate};
    let frame = |rate| Frame {
        version: 1,
        sample_rate: 48_000,
        bit_depth: 24,
        frame_rate: rate,
        frame_index: 0,
        max_rendered: 0,
        beds: vec![],
        objects: vec![],
        audio: vec![],
        authoring_tool: None,
        user_data: vec![],
    };
    let file = |frames: Vec<Vec<u8>>| {
        dcinema_file(
            |c| c.iab = Some(cfa4_mxf::IabDesc { version: 1, max_channels: 0, max_objects: 0, first_frame: 0, sample_rate: 48_000 }),
            |w| {
                for f in &frames {
                    w.push_data(f).unwrap();
                }
            },
        )
    };
    let aux = vec![
        ("<MainPicture>", "<AuxData>".into()),
        ("<FrameRate>24 1</FrameRate><ScreenAspectRatio>1998 1080</ScreenAspectRatio></MainPicture>", "</AuxData>".into()),
    ];
    let good = cfa4_iab::write(&frame(FrameRate::R24)).unwrap();
    let r = edited("iab-good", Edit { picture: Some(file(vec![good])), cpl: aux.clone(), ..Edit::default() }, "delivery-preflight");
    assert_eq!(statuses(&r, IAB_TRACK), [Status::Pass], "{:?}", outcome(&r));
    let wrong = cfa4_iab::write(&frame(FrameRate::R25)).unwrap();
    let r = edited("iab-rate", Edit { picture: Some(file(vec![wrong])), cpl: aux.clone(), ..Edit::default() }, "delivery-preflight");
    assert_eq!(messages(&r, IAB_TRACK, Status::Fail), ["'picture.mxf' frame 0: the IAFrame rate is 25/1, the track's edit rate 24 1"]);
    let r = edited("iab-junk", Edit { picture: Some(file(vec![vec![0; 32]])), cpl: aux, ..Edit::default() }, "delivery-preflight");
    assert!(messages(&r, IAB_TRACK, Status::Fail)[0].contains("is not an IABitstream frame"));
}

#[test]
fn auxiliary_data_of_an_unknown_type_is_reported_not_failed() {
    use cfa4_mxf::IabDesc;
    let aux = |ty: &str| {
        vec![
            ("<MainPicture>", format!("<AuxData><DataType>{ty}</DataType>")),
            ("<FrameRate>24 1</FrameRate><ScreenAspectRatio>1998 1080</ScreenAspectRatio></MainPicture>", "</AuxData>".into()),
        ]
    };
    // an unrecognised data file (ST 429-14 generic data): valid MXF, frames not read
    let generic = {
        let mut f = dcinema_file(
            |c| c.iab = Some(IabDesc { version: 1, max_channels: 0, max_objects: 0, first_frame: 0, sample_rate: 48_000 }),
            |w| w.push_data(&[0; 4]).unwrap(),
        );
        // the immersive audio labels (ST 429-18) turned into ones nobody defined
        for key in
            [[0x06, 0x0E, 0x2B, 0x34, 0x01, 0x02, 0x01, 0x05, 0x0E, 0x09, 0x06, 0x01], [0x06, 0x0E, 0x2B, 0x34, 0x02, 0x53, 0x01, 0x05, 0x0E, 0x09, 0x06, 0x03]]
        {
            while let Some(at) = f.windows(12).position(|w| w == key) {
                f[at + 11] = 0x7F;
            }
        }
        f
    };
    let r = edited(
        "aux-unknown",
        Edit { picture: Some(generic), cpl: aux("urn:smpte:ul:060e2b34.04010105.0e090604.00000000"), ..Edit::default() },
        "delivery-preflight",
    );
    assert_eq!(statuses(&r, AUX_DATA), [Status::Unchecked], "{:?}", outcome(&r));
    assert!(messages(&r, AUX_DATA, Status::Unchecked)[0].contains("urn:smpte:ul:060e2b34"));
    assert!(messages(&r, AUX_DATA, Status::Fail).is_empty());
    // immersive audio is DCP.IAB.001's: nothing to say here
    let iab = dcinema_file(
        |c| c.iab = Some(IabDesc { version: 1, max_channels: 0, max_objects: 0, first_frame: 0, sample_rate: 48_000 }),
        |w| w.push_data(&[0; 4]).unwrap(),
    );
    let r = edited("aux-iab", Edit { picture: Some(iab), cpl: aux("x"), ..Edit::default() }, "delivery-preflight");
    assert_eq!(statuses(&r, AUX_DATA), [Status::Pass], "{:?}", outcome(&r));
    // not MXF at all
    let r = edited("aux-junk", Edit { picture: Some(vec![0; 64]), cpl: aux("x"), ..Edit::default() }, "delivery-preflight");
    assert_eq!(statuses(&r, AUX_DATA), [Status::Fail], "{:?}", outcome(&r));
    assert!(messages(&r, AUX_DATA, Status::Fail)[0].starts_with("'picture.mxf' cannot be read as an MXF file"));
    // a missing DataType is a warning
    let r = edited("aux-notype", Edit { picture: Some(vec![0; 64]), cpl: aux(""), ..Edit::default() }, "delivery-preflight");
    assert_eq!(messages(&r, AUX_DATA, Status::Warning).len(), 1, "{:?}", outcome(&r));
    // a package without auxiliary data
    let r = edited("aux-none", Edit { picture: Some(good_track_file()), ..Edit::default() }, "delivery-preflight");
    assert_eq!(statuses(&r, AUX_DATA), [Status::NotApplicable]);
}

/// ISDCF-01: the `rdd52-bv21` profile.
fn rdd52(name: &str, picture: Vec<u8>, cpl: Vec<(&'static str, String)>) -> ValidationReport {
    edited(name, Edit { picture: Some(picture), cpl, ..Edit::default() }, "rdd52-bv21")
}

#[test]
fn rdd52_profile_passes_a_table_1_picture() {
    let r = rdd52("rdd52-good", good_track_file(), vec![]);
    for rule in [RDD52_PICTURE, RDD52_TLM] {
        assert_eq!(statuses(&r, rule), [Status::Pass], "{rule}: {:?}", outcome(&r));
    }
    // 25 fps is in Table 1 (the SMPTE profile only warns about it)
    let rate = |n: &str| {
        vec![
            (PICTURE_TIMING, PICTURE_TIMING.replace("24 1", n)),
            ("<FrameRate>24 1</FrameRate>", format!("<FrameRate>{n}</FrameRate>")),
            (
                "<EditRate>24 1</EditRate><IntrinsicDuration>1</IntrinsicDuration><MarkerList>",
                format!("<EditRate>{n}</EditRate><IntrinsicDuration>1</IntrinsicDuration><MarkerList>"),
            ),
        ]
    };
    let r = rdd52("rdd52-25", track_file(3, &[frame_2k()], 25, (1998, 1080)), rate("25 1"));
    assert_eq!(statuses(&r, RDD52_PICTURE), [Status::Pass], "{:?}", outcome(&r));
    // 30 fps is not
    let r = rdd52("rdd52-30", track_file(3, &[frame_2k()], 30, (1998, 1080)), rate("30 1"));
    assert!(messages(&r, RDD52_PICTURE, Status::Fail)[0].contains("not an RDD 52 Table 1 frame rate for 2K"), "{:?}", outcome(&r));
}

#[test]
fn rdd52_profile_forbids_the_full_container_and_other_sizes() {
    let r = rdd52("rdd52-full", track_file(3, &[frame_2k()], 24, (2048, 1080)), vec![]);
    assert!(messages(&r, RDD52_PICTURE, Status::Fail)[0].contains("2048 × 1080 Full container"), "{:?}", outcome(&r));
    let r = rdd52("rdd52-hd", track_file(3, &[frame_2k()], 24, (1920, 1080)), vec![]);
    assert!(messages(&r, RDD52_PICTURE, Status::Fail)[0].contains("1920 × 1080, not an RDD 52 Table 1 pixel array"), "{:?}", outcome(&r));
    // the SMPTE cinema profile accepts the Full container and does not know the RDD 52 rules
    let r = media("rdd52-full-smpte", track_file(3, &[frame_2k()], 24, (2048, 1080)), vec![]);
    assert!(statuses(&r, RDD52_PICTURE).is_empty());
    assert!(messages(&r, PIC_FORMAT, Status::Fail).is_empty());
}

#[test]
fn rdd52_profile_requires_tlm_in_every_frame() {
    // the frame without its TLM marker: change the marker code (0xFF55) to a comment (0xFF64)
    let mut cs = frame_2k();
    let at = cs.windows(2).position(|w| w == [0xFF, 0x55]).expect("the encoder writes a TLM marker");
    cs[at + 1] = 0x64;
    let r = rdd52("rdd52-no-tlm", track_file(3, &[cs], 24, (1998, 1080)), vec![]);
    let m = messages(&r, RDD52_TLM, Status::Fail);
    assert_eq!(m.len(), 1, "{:?}", outcome(&r));
    assert!(m[0].starts_with("1 frames of 'picture.mxf' have no TLM marker") && m[0].ends_with("the first is frame 0"), "{m:?}");
}

#[test]
fn rdd52_profile_is_built_in_and_extends_the_smpte_cinema_rules() {
    let p = Profile::builtin("rdd52-bv21").unwrap();
    assert_eq!(p.standard, Some(cfa4_dcp::Standard::Smpte));
    let has = |id: &str| p.rules.iter().any(|r| r.rule == id && r.required);
    for id in [PIC_FORMAT, J2K_CODESTREAM, RDD52_PICTURE, RDD52_TLM, RDD52_SOUND] {
        assert!(has(id), "{id}");
    }
    assert_eq!(rules::find(RDD52_SOUND).map(|r| r.task), Some("ISDCF-01"));
}

fn track(kind: &str, n: u32) -> String {
    format!(
        "<{kind}><Id>{}</Id><EditRate>24 1</EditRate><IntrinsicDuration>1</IntrinsicDuration><EntryPoint>0</EntryPoint><Duration>1</Duration></{kind}>",
        uuid(n)
    )
}

#[test]
fn rdd52_track_kinds_and_tracks_of_every_reel() {
    let end = "</AssetList></Reel></ReelList>";
    // MainCaption and ClosedSubtitle are forbidden
    let cpl = vec![(end, format!("{}{}{end}", track("MainCaption", 40), track("ClosedSubtitle", 41)))];
    let r = rdd52_docs("rdd52-forbidden-kinds", cpl, vec![]);
    let m = messages(&r, RDD52_TRACKS, Status::Fail);
    assert!(m.iter().any(|m| m.contains("MainCaption is not allowed") || m.contains("a MainCaption is not allowed")), "{m:?}");
    assert!(m.iter().any(|m| m.contains("ClosedSubtitle is not allowed")), "{m:?}");
    // a subtitle on the first reel only, and a different number of closed captions
    let reel2 = format!("</AssetList></Reel><Reel><Id>{}</Id><AssetList>{}</AssetList></Reel></ReelList>", uuid(42), track("MainPicture", 43));
    let cpl = vec![(end, format!("{}{reel2}", track("MainSubtitle", 44)))];
    let r = rdd52_docs("rdd52-subtitle-one-reel", cpl, vec![]);
    let m = messages(&r, RDD52_TRACKS, Status::Fail);
    assert!(m.iter().any(|m| m.starts_with("reel 2 has 0 MainSubtitle track(s) where RDD 52 8.3.2 requires 1")), "{m:?}");
    let cpl = vec![(end, format!("{}{reel2}", track("MainClosedCaption", 45)))];
    let r = rdd52_docs("rdd52-cc-count", cpl, vec![]);
    let m = messages(&r, RDD52_TRACKS, Status::Fail);
    assert!(m.iter().any(|m| m.starts_with("reel 2 has 0 ClosedCaption track(s) where RDD 52 8.3.2 requires 1")), "{m:?}");
    // the plain package is clean
    assert_eq!(statuses(&rdd52_plain(), RDD52_TRACKS), [Status::Pass]);
}

#[test]
fn rdd52_tracks_rule_arrived_with_profile_version_3() {
    assert!(Profile::builtin("rdd52-bv21").unwrap().contains(RDD52_TRACKS));
    assert!(!Profile::builtin_version("rdd52-bv21", 2).unwrap().contains(RDD52_TRACKS));
    assert_eq!(rules::find(RDD52_TRACKS).map(|r| r.task), Some("ISDCF-02"));
}

/// A `CompositionMetadataAsset` with the `Application` property `props` and `config`.
fn meta_asset(n: u32, props: &[(&str, &str)], config: Option<&str>) -> String {
    let list: String = props.iter().map(|(k, v)| format!("<m:Property><m:Name>{k}</m:Name><m:Value>{v}</m:Value></m:Property>")).collect();
    let config = config.map(|c| format!("<m:MainSoundConfiguration>{c}</m:MainSoundConfiguration>")).unwrap_or_default();
    format!(
        "<m:CompositionMetadataAsset xmlns:m=\"http://www.smpte-ra.org/schemas/429-16/2014/CPL-Metadata\"><Id>{}</Id><EditRate>24 1</EditRate><IntrinsicDuration>1</IntrinsicDuration>{config}\
         <m:ExtensionMetadataList><m:ExtensionMetadata scope=\"http://isdcf.com/ns/cplmd/app\"><m:Name>Application</m:Name><m:PropertyList>{list}</m:PropertyList></m:ExtensionMetadata></m:ExtensionMetadataList></m:CompositionMetadataAsset>",
        uuid(n)
    )
}

#[test]
fn rdd52_composition_metadata_names_the_profile_and_a_valid_sound_configuration() {
    let end = "</AssetList></Reel></ReelList>";
    let run = |name: &str, asset: String| {
        let r = rdd52_docs(name, vec![(end, format!("{asset}{end}"))], vec![]);
        (messages(&r, RDD52_METADATA_FIELDS, Status::Fail), messages(&r, RDD52_METADATA_FIELDS, Status::Warning))
    };
    let good = [("DCP Constraints Profile", "SMPTE-RDD-52:2020-Bv2.1")];
    let (f, w) = run("rdd52-meta-good", meta_asset(50, &good, Some("51/L,R,C,LFE,Ls,Rs")));
    assert!(f.is_empty() && w.is_empty(), "{f:?} {w:?}");
    let (f, _) = run("rdd52-meta-wrong-profile", meta_asset(51, &[("DCP Constraints Profile", "SMPTE-RDD-52:2020-Bv1")], None));
    assert!(f.iter().any(|m| m.contains("is 'SMPTE-RDD-52:2020-Bv1'")), "{f:?}");
    let (f, _) = run("rdd52-meta-no-profile", meta_asset(52, &[], None));
    assert!(f.iter().any(|m| m.contains("has no DCP Constraints Profile")), "{f:?}");
    let (f, w) = run("rdd52-meta-iab", meta_asset(53, &[("IAB Profile", "SMPTE-ST-2098-2:2019-P1")], None));
    assert!(f.is_empty() && w.iter().any(|m| m.contains("IAB Profile")), "{f:?} {w:?}");
    let (f, w) = run("rdd52-meta-bad-config", meta_asset(54, &good, Some("61/L,R,C,LFE")));
    assert!(f.is_empty() && w.iter().any(|m| m.contains("soundfield '61'")), "{f:?} {w:?}");
    let (f, _) = run("rdd52-meta-twice", meta_asset(55, &good, Some("51/L,R,C,L")));
    assert!(f.iter().any(|m| m.contains("'L' twice")), "{f:?}");
}

#[test]
fn rdd52_picture_areas_and_mca_sub_descriptors_of_the_composition_metadata() {
    let end = "</AssetList></Reel></ReelList>";
    let m = "xmlns:m=\"http://www.smpte-ra.org/schemas/429-16/2014/CPL-Metadata\"";
    let asset = |n: u32, body: &str| {
        format!(
            "<m:CompositionMetadataAsset {m}><Id>{}</Id><EditRate>24 1</EditRate><IntrinsicDuration>1</IntrinsicDuration>{body}</m:CompositionMetadataAsset>{end}",
            uuid(n)
        )
    };
    let area = |name: &str, w: u32, h: u32| format!("<m:{name}><m:Width>{w}</m:Width><m:Height>{h}</m:Height></m:{name}>");
    let run = |name: &str, body: String| {
        let r = rdd52_docs(name, vec![(end, body)], vec![]);
        (messages(&r, RDD52_AREAS, Status::Fail), messages(&r, RDD52_AREAS, Status::Warning))
    };
    // nothing given: the stored area is required, the active area and the MCA list are not
    let (f, w) = run("rdd52-areas-none", asset(60, ""));
    assert!(f.iter().any(|m| m.contains("no MainPictureStoredArea")), "{f:?}");
    assert!(w.iter().any(|m| m.contains("no MainPictureActiveArea")), "{w:?}");
    // an active area larger than the stored one
    let body = format!("{}{}", area("MainPictureStoredArea", 1998, 1080), area("MainPictureActiveArea", 2048, 1080));
    let (f, _) = run("rdd52-areas-active-larger", asset(61, &body));
    assert!(f.iter().any(|m| m.contains("is larger than the MainPictureStoredArea 1998×1080")), "{f:?}");
    // two MCASubDescriptors elements, and none
    let mca = "<mca:MCASubDescriptors xmlns:mca=\"http://isdcf.com/ns/cplmd/mca\"/>";
    let sound = format!("<MainSound><Id>{}</Id><EditRate>24 1</EditRate><IntrinsicDuration>1</IntrinsicDuration><Duration>1</Duration></MainSound>", uuid(63));
    let r = rdd52_docs("rdd52-areas-two-mca", vec![(end, format!("{sound}{}", asset(62, &format!("{mca}{mca}"))))], vec![]);
    assert!(messages(&r, RDD52_AREAS, Status::Fail).iter().any(|m| m.contains("has 2 MCASubDescriptors elements")), "{:?}", outcome(&r));
    let r = rdd52_docs("rdd52-areas-no-mca", vec![(end, format!("{sound}{}", asset(64, "")))], vec![]);
    assert!(messages(&r, RDD52_AREAS, Status::Warning).iter().any(|m| m.contains("no MCASubDescriptors element")), "{:?}", outcome(&r));
}

#[test]
fn rdd52_areas_rule_arrived_with_profile_version_7() {
    assert!(Profile::builtin("rdd52-bv21").unwrap().contains(RDD52_AREAS));
    assert!(!Profile::builtin_version("rdd52-bv21", 6).unwrap().contains(RDD52_AREAS));
    assert_eq!(rules::find(RDD52_AREAS).map(|r| r.task), Some("ISDCF-04"));
}

#[test]
fn rdd52_metadata_fields_rule_arrived_with_profile_version_6() {
    assert!(Profile::builtin("rdd52-bv21").unwrap().contains(RDD52_METADATA_FIELDS));
    assert!(!Profile::builtin_version("rdd52-bv21", 5).unwrap().contains(RDD52_METADATA_FIELDS));
    assert_eq!(rules::find(RDD52_METADATA_FIELDS).map(|r| r.task), Some("ISDCF-04"));
}

/// A 16-channel sound track file with `assignment` and the MCA `labels` (symbol, channel).
fn mca_sound(assignment: Option<[u8; 16]>, labels: &[(&str, Option<u32>)]) -> Vec<u8> {
    const GROUP: [u8; 16] = [0x51; 16];
    let pcm = vec![0u8; 2000 * 16 * 3];
    dcinema_file(
        |c| {
            c.sound = vec![cfa4_mxf::SoundDesc { sample_rate: 48_000, channels: 16, bits: 24 }];
            c.channel_assignment = assignment;
            c.mca = labels
                .iter()
                .enumerate()
                .map(|(i, (sym, ch))| cfa4_mxf::McaLabel {
                    dictionary: [0x06, 0x0E, 0x2B, 0x34, 0x04, 0x01, 0x01, 0x0D, 0x03, 0x02, if ch.is_some() { 1 } else { 2 }, 0x01, 0, 0, 0, 0],
                    link: [0x60 + i as u8; 16],
                    symbol: (*sym).into(),
                    name: (*sym).into(),
                    channel: *ch,
                    language: None,
                    group: ch.map(|_| GROUP),
                    titles: None,
                })
                .collect();
            if let Some(first) = c.mca.first_mut() {
                first.link = GROUP;
            }
        },
        |w| w.push_sound(0, &pcm).unwrap(),
    )
}

fn mca_report(name: &str, file: Vec<u8>) -> ValidationReport {
    edited(name, Edit { picture: Some(file), cpl: as_sound(1), ..Edit::default() }, "rdd52-bv21")
}

#[test]
fn rdd52_channel_assignment_and_mca_labels() {
    const CFG4: [u8; 16] = [0x06, 0x0E, 0x2B, 0x34, 0x04, 0x01, 0x01, 0x0B, 0x04, 0x02, 0x02, 0x10, 0x03, 0x01, 0x04, 0x00];
    const CFG1: [u8; 16] = [0x06, 0x0E, 0x2B, 0x34, 0x04, 0x01, 0x01, 0x0B, 0x04, 0x02, 0x02, 0x10, 0x03, 0x01, 0x01, 0x00];
    let good = [("sg51", None), ("chL", Some(1)), ("chC", Some(3))];
    let r = mca_report("mca-good", mca_sound(Some(CFG4), &good));
    assert_eq!(statuses(&r, RDD52_MCA), [Status::Pass], "{:?}", outcome(&r));
    // no assignment and no labels
    let r = mca_report("mca-none", mca_sound(None, &[]));
    let m = messages(&r, RDD52_MCA, Status::Fail);
    assert!(m.iter().any(|m| m.contains("has no ChannelAssignment")), "{m:?}");
    assert!(m.iter().any(|m| m.contains("has no MCA label sub-descriptors")), "{m:?}");
    // Configuration 1, a label on channel 9, a label twice
    let bad = [("sg51", None), ("chL", Some(1)), ("chL", Some(1)), ("chX", Some(9))];
    let r = mca_report("mca-bad", mca_sound(Some(CFG1), &bad));
    let m = messages(&r, RDD52_MCA, Status::Fail);
    assert!(m.iter().any(|m| m.contains("not ST 429-2 Channel Configuration 4")), "{m:?}");
    assert!(m.iter().any(|m| m.contains("labels channel 9; RDD 52 10.3.1 leaves channels 9, 10 and 16 unused")), "{m:?}");
    assert!(m.iter().any(|m| m.contains("labels channel 1 twice")), "{m:?}");
    // no soundfield group
    let r = mca_report("mca-nogroup", mca_sound(Some(CFG4), &[("chL", Some(1))]));
    let m = messages(&r, RDD52_MCA, Status::Fail);
    assert!(m.iter().any(|m| m.contains("has no soundfield group label")), "{m:?}");
    // older profile versions have no such rule
    assert!(!Profile::builtin_version("rdd52-bv21", 4).unwrap().contains(RDD52_MCA));
    assert_eq!(rules::find(RDD52_MCA).map(|r| r.task), Some("ISDCF-05"));
}

const ANNOTATION: &str = "<IssueDate>2026-11-09T00:00:00Z</IssueDate><ContentTitleText>T</ContentTitleText>";

#[test]
fn rdd52_composition_rules() {
    // the plain test package lacks the annotation, the hash and the marker positions
    let r = rdd52_plain();
    let m = messages(&r, RDD52_COMPOSITION, Status::Fail);
    assert!(m.iter().any(|m| m.contains("no AnnotationText (RDD 52 8.1)")), "{m:?}");
    assert!(m.iter().any(|m| m.contains("has no Hash (RDD 52 8.4)")), "{m:?}");
    let w = messages(&r, RDD52_COMPOSITION, Status::Warning);
    assert!(w.iter().any(|m| m.contains("FFOC is at 0; RDD 52 8.5 says the first frame, 1")), "{w:?}");
    // a feature needs FFEC and FFMC; the annotation should be the title
    let cpl = vec![
        ("<ContentKind>test</ContentKind>", "<ContentKind>feature</ContentKind><AnnotationText>Other</AnnotationText>".to_string()),
        (ANNOTATION, ANNOTATION.to_string()),
    ];
    let r = rdd52_docs("rdd52-feature", cpl, vec![]);
    let m = messages(&r, RDD52_COMPOSITION, Status::Fail);
    assert!(m.iter().any(|m| m.contains("a feature has no FFEC marker")) && m.iter().any(|m| m.contains("a feature has no FFMC marker")), "{m:?}");
    assert!(messages(&r, RDD52_COMPOSITION, Status::Warning).iter().any(|m| m.contains("'Other' is not the ContentTitleText 'T'")));
}

fn rdd52_plain() -> ValidationReport {
    let d = dir("rdd52-plain");
    package(&d, GOOD);
    validate(&d, "rdd52-bv21")
}

fn rdd52_docs(name: &str, cpl: Vec<(&'static str, String)>, pkl: Vec<(&'static str, String)>) -> ValidationReport {
    let d = dir(name);
    package_with(&d, GOOD, Edit { cpl, pkl, ..Edit::default() });
    validate(&d, "rdd52-bv21")
}

#[test]
fn rdd52_packing_list_and_encryption_rules() {
    // the packing list needs an annotation, equal to the only composition's title
    let r = rdd52_plain();
    assert!(messages(&r, RDD52_PACKING_LIST, Status::Fail)[0].contains("no AnnotationText (RDD 52 9.1)"));
    let pkl = vec![("<IssueDate>", "<AnnotationText>Wrong</AnnotationText><IssueDate>".to_string())];
    let r = rdd52_docs("rdd52-pkl", vec![], pkl);
    assert!(messages(&r, RDD52_PACKING_LIST, Status::Fail)[0].contains("'Wrong' is not the ContentTitleText 'T' of its only composition"), "{:?}", outcome(&r));
    let pkl = vec![("<IssueDate>", "<AnnotationText>T</AnnotationText><IssueDate>".to_string())];
    let r = rdd52_docs("rdd52-pkl-ok", vec![], pkl);
    assert_eq!(statuses(&r, RDD52_PACKING_LIST), [Status::Pass], "{:?}", outcome(&r));
    // one encrypted track file and one not: all or none
    let key = "<KeyId>urn:uuid:00000009-2222-4333-8444-555555555555</KeyId>";
    let sound = format!(
        "<MainSound><Id>{}</Id><EditRate>24 1</EditRate><IntrinsicDuration>1</IntrinsicDuration><Duration>1</Duration></MainSound></AssetList>",
        uuid(7)
    );
    let cpl = vec![("</FrameRate>", format!("</FrameRate>{key}")), ("</AssetList>", sound)];
    let r = rdd52_docs("rdd52-mixed", cpl, vec![]);
    let m = messages(&r, RDD52_ENCRYPTION, Status::Fail);
    assert_eq!(m.len(), 1, "{:?}", outcome(&r));
    assert!(m[0].contains("a MainSound is not encrypted, but other track files of the composition are (RDD 52 10.1)"));
    // an encrypted composition is signed (CPL and packing list)
    assert!(messages(&r, RDD52_COMPOSITION, Status::Fail).iter().any(|m| m.contains("is not signed (RDD 52 8.7)")));
    assert!(messages(&r, RDD52_PACKING_LIST, Status::Fail).iter().any(|m| m.contains("is not signed (RDD 52 9.2)")));
}

#[test]
fn rdd52_metadata_asset_is_required() {
    let r = rdd52_plain();
    assert!(messages(&r, RDD52_METADATA, Status::Fail)[0].contains("no CompositionMetadataAsset"), "{:?}", outcome(&r));
    let cma = format!(
        "<meta:CompositionMetadataAsset xmlns:meta=\"http://www.smpte-ra.org/schemas/429-16/2014/CPL-Metadata\"><Id>{}</Id><EditRate>24 1</EditRate><IntrinsicDuration>1</IntrinsicDuration></meta:CompositionMetadataAsset></AssetList>",
        uuid(8)
    );
    let r = rdd52_docs("rdd52-cma", vec![("</AssetList>", cma)], vec![]);
    assert_eq!(statuses(&r, RDD52_METADATA), [Status::Pass], "{:?}", outcome(&r));
}

#[test]
fn rdd52_profile_has_the_metadata_and_mic_rules() {
    let p = Profile::builtin("rdd52-bv21").unwrap();
    assert!(p.contains(RDD52_METADATA) && p.contains(RDD52_MIC));
    // an unencrypted package has nothing to complain about
    let r = rdd52("rdd52-nomic", good_track_file(), vec![]);
    assert_eq!(statuses(&r, RDD52_MIC), [Status::Pass], "{:?}", outcome(&r));
}

/// The interface catalogues translate the English rule titles and profile names (DCP-28): every one
/// must be a key of `i18n/required/CFA4-DCP-VALIDATION-001.keys`, (with the other `CFA4-DCP-VALIDATION-001*.keys` files), which the Python completeness gate
/// then demands in all 32 full catalogues. A new or reworded rule title fails here until it is listed.
#[test]
fn every_rule_title_and_profile_name_is_a_required_translation_key() {
    // every `CFA4-DCP-VALIDATION-001*.keys` file: a later work package of the project (DCP-29) lists
    // the title of its own rule in a file of its own, so that the packages do not touch one file
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../i18n/required");
    let mut text = String::new();
    for entry in std::fs::read_dir(&dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display())).flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with("CFA4-DCP-VALIDATION-001") && name.ends_with(".keys") {
            text.push_str(&std::fs::read_to_string(entry.path()).unwrap_or_default());
            text.push('\n');
        }
    }
    assert!(!text.trim().is_empty(), "no CFA4-DCP-VALIDATION-001*.keys file in {}", dir.display());
    let keys: std::collections::HashSet<&str> = text.lines().filter(|l| !l.is_empty() && !l.starts_with('#')).collect();
    for rule in rules::RULES {
        assert!(keys.contains(rule.title), "{}: the title {:?} is not in the required keys", rule.id, rule.title);
    }
    // `Security` is an existing interface word; the RDD 52 name is a standard's name that no language changes
    let kept = ["Security", "SMPTE RDD 52 (Bv2.1)"];
    for id in profile::BUILTIN {
        let p = Profile::builtin(id).expect("a built-in profile");
        assert!(kept.contains(&p.title.as_str()) || keys.contains(p.title.as_str()), "{id}: the name {:?} is not in the required keys", p.title);
    }
}

// ---- DCP-32: DCP.KDM.001 to 007 (plan 20) ----

const KDM_KEY: &str = "00000011-2222-4333-8444-555555555555";
/// Stands for key material in a KDM's private part: it must never come out in a report.
const KDM_SECRET: &str = "U0VDUkVULUtFWS1NQVRFUklBTC1ET05PVC1MRUFL";

/// A KDM (unsigned) for composition `cpl` carrying `keys` in its key list.
fn kdm_text(cpl: &str, keys: &[&str], from: &str, to: &str) -> String {
    let typed: String = keys.iter().map(|k| format!("<TypedKeyId><KeyType>MDIK</KeyType><KeyId>urn:uuid:{k}</KeyId></TypedKeyId>")).collect();
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<DCinemaSecurityMessage xmlns="http://www.smpte-ra.org/schemas/430-3/2006/ETM" xmlns:dsig="http://www.w3.org/2000/09/xmldsig#">
<AuthenticatedPublic Id="ID_AuthenticatedPublic"><MessageId>urn:uuid:22222222-2222-2222-2222-222222222222</MessageId><RequiredExtensions>
<KDMRequiredExtensions xmlns="http://www.smpte-ra.org/schemas/430-1/2006/KDM">
<Recipient><X509IssuerSerial><dsig:X509IssuerName>O=test,CN=SM.server</dsig:X509IssuerName><dsig:X509SerialNumber>7</dsig:X509SerialNumber></X509IssuerSerial><X509SubjectName>CN=SM.server,O=test</X509SubjectName></Recipient>
<CompositionPlaylistId>{cpl}</CompositionPlaylistId><ContentTitleText>T</ContentTitleText>
<ContentKeysNotValidBefore>{from}</ContentKeysNotValidBefore><ContentKeysNotValidAfter>{to}</ContentKeysNotValidAfter>
<KeyIdList>{typed}</KeyIdList></KDMRequiredExtensions></RequiredExtensions></AuthenticatedPublic>
<AuthenticatedPrivate Id="ID_AuthenticatedPrivate"><enc:EncryptedKey xmlns:enc="http://www.w3.org/2001/04/xmlenc#"><enc:CipherData><enc:CipherValue>{KDM_SECRET}</enc:CipherValue></enc:CipherData></enc:EncryptedKey></AuthenticatedPrivate>
</DCinemaSecurityMessage>"#
    )
}

fn kdm_at() -> chrono::DateTime<chrono::Utc> {
    chrono::DateTime::parse_from_rfc3339("2026-11-12T08:00:00Z").unwrap().with_timezone(&chrono::Utc)
}

/// A package whose picture is encrypted with `KDM_KEY`, validated with `kdm-delivery` against `kdms`.
fn kdm_run(name: &str, kdms: &[String], recipient: Option<&Path>) -> ValidationReport {
    let d = dir(name);
    let key = format!("<Duration>1</Duration><KeyId>urn:uuid:{KDM_KEY}</KeyId><FrameRate>");
    package_with(&d, GOOD, Edit { cpl: vec![("<Duration>1</Duration><FrameRate>", key)], ..Edit::default() });
    let paths: Vec<PathBuf> = kdms
        .iter()
        .enumerate()
        .map(|(i, text)| {
            let p = d.join(format!("../kdm-{name}-{i}.xml"));
            std::fs::write(&p, text).unwrap();
            p
        })
        .collect();
    let mut req = ValidationRequest::new(&d, Profile::builtin("kdm-delivery").unwrap());
    req.kdms = paths;
    req.recipient_certificate = recipient.map(Path::to_path_buf);
    req.at = Some(kdm_at());
    NativeValidator.validate(&req, &ValidationControl::new()).unwrap()
}

fn good_kdm() -> String {
    kdm_text(&uuid(2), &[KDM_KEY], "2026-11-01T00:00:00Z", "2026-12-01T00:00:00Z")
}

#[test]
fn kdm_rules_are_skipped_without_a_kdm() {
    let r = kdm_run("kdm-none", &[], None);
    for rule in [KDM_DOCUMENT, KDM_SIGNATURE, KDM_WINDOW, KDM_COMPOSITION, KDM_KEYS, KDM_RECIPIENT, KDM_UNUSED_KEYS] {
        assert_eq!(statuses(&r, rule), [Status::Skipped], "{rule}");
    }
    assert_eq!(r.verdict, Verdict::Incomplete, "{:?}", outcome(&r));
}

#[test]
fn a_matching_unsigned_kdm_fails_only_on_the_signature() {
    let r = kdm_run("kdm-good", &[good_kdm()], None);
    assert_eq!(statuses(&r, KDM_DOCUMENT), [Status::Pass], "{:?}", outcome(&r));
    assert_eq!(statuses(&r, KDM_SIGNATURE), [Status::Fail]);
    assert_eq!(statuses(&r, KDM_WINDOW), [Status::Pass]);
    assert_eq!(statuses(&r, KDM_COMPOSITION), [Status::Pass]);
    assert_eq!(statuses(&r, KDM_KEYS), [Status::Pass]);
    assert_eq!(statuses(&r, KDM_RECIPIENT), [Status::Skipped]);
    assert_eq!(statuses(&r, KDM_UNUSED_KEYS), [Status::Pass]);
    assert!(messages(&r, KDM_SIGNATURE, Status::Fail)[0].contains("not signed"));
    assert_eq!(r.verdict, Verdict::Fail);
    // the report names the KDM by file name, SHA-256 and the time of the check, never a key
    let json = serde_json::to_string(&r).unwrap();
    assert!(json.contains("SHA-256") && json.contains("2026-11-12T08:00:00Z"));
    assert!(!json.contains(KDM_SECRET), "key material in the report");
}

#[test]
fn a_kdm_for_another_composition_or_without_the_key_fails() {
    let other = kdm_text(&uuid(77), &[KDM_KEY], "2026-11-01T00:00:00Z", "2026-12-01T00:00:00Z");
    let r = kdm_run("kdm-other-cpl", &[other], None);
    assert_eq!(statuses(&r, KDM_COMPOSITION), [Status::Fail]);
    assert_eq!(statuses(&r, KDM_KEYS), [Status::Unchecked]);
    assert_eq!(statuses(&r, KDM_UNUSED_KEYS), [Status::Unchecked]);
    let nokey = kdm_text(&uuid(2), &["00000099-2222-4333-8444-555555555555"], "2026-11-01T00:00:00Z", "2026-12-01T00:00:00Z");
    let r = kdm_run("kdm-no-key", &[nokey], None);
    assert_eq!(statuses(&r, KDM_KEYS), [Status::Fail], "{:?}", outcome(&r));
    assert!(messages(&r, KDM_KEYS, Status::Fail)[0].contains(KDM_KEY), "the missing key is named");
    // a key the composition does not use is reported, informationally
    assert!(messages(&r, KDM_UNUSED_KEYS, Status::Pass)[0].contains("00000099"));
}

#[test]
fn the_validity_window_is_checked_at_the_given_time() {
    let expired = kdm_text(&uuid(2), &[KDM_KEY], "2026-10-01T00:00:00Z", "2026-11-01T00:00:00Z");
    assert_eq!(statuses(&kdm_run("kdm-expired", &[expired], None), KDM_WINDOW), [Status::Warning]);
    let early = kdm_text(&uuid(2), &[KDM_KEY], "2026-12-01T00:00:00Z", "2026-12-31T00:00:00Z");
    let r = kdm_run("kdm-early", &[early], None);
    assert_eq!(statuses(&r, KDM_WINDOW), [Status::Warning]);
    assert!(messages(&r, KDM_WINDOW, Status::Warning)[0].contains("not valid yet"));
    let unreadable = good_kdm().replace("2026-11-01T00:00:00Z", "yesterday");
    let r = kdm_run("kdm-bad-date", &[unreadable], None);
    assert_eq!(statuses(&r, KDM_DOCUMENT), [Status::Fail]);
    assert_eq!(statuses(&r, KDM_WINDOW), [Status::Unchecked]);
}

#[test]
fn an_unreadable_kdm_fails_001_and_leaves_the_rest_unchecked() {
    for (name, text) in [("kdm-junk", "this is not a KDM".to_string()), ("kdm-empty", String::new()), ("kdm-wrong-root", "<a/>".to_string())] {
        let r = kdm_run(name, &[text], None);
        assert_eq!(statuses(&r, KDM_DOCUMENT), [Status::Fail], "{name}: {:?}", outcome(&r));
        for rule in [KDM_SIGNATURE, KDM_WINDOW, KDM_COMPOSITION, KDM_KEYS, KDM_UNUSED_KEYS] {
            assert_eq!(statuses(&r, rule), [Status::Unchecked], "{name} {rule}");
        }
    }
    // a missing file
    let d = dir("kdm-missing");
    package(&d, GOOD);
    let mut req = ValidationRequest::new(&d, Profile::builtin("kdm-delivery").unwrap());
    req.kdms = vec![d.join("nope.xml")];
    let r = NativeValidator.validate(&req, &ValidationControl::new()).unwrap();
    assert_eq!(statuses(&r, KDM_DOCUMENT), [Status::Fail]);
}

#[test]
fn the_recipient_is_compared_by_issuer_and_serial() {
    let dir_ = dir("kdm-cert");
    let (key, pem) = (dir_.join("k.pem"), dir_.join("c.pem"));
    let made = std::process::Command::new("openssl")
        .args(["req", "-x509", "-newkey", "rsa:2048", "-nodes", "-subj", "/O=test/CN=SM.server", "-set_serial", "7", "-days", "30", "-keyout"])
        .arg(&key)
        .arg("-out")
        .arg(&pem)
        .output();
    let Ok(made) = made else { return };
    if !made.status.success() {
        return;
    }
    let r = kdm_run("kdm-recipient-ok", &[good_kdm()], Some(&pem));
    assert_eq!(statuses(&r, KDM_RECIPIENT), [Status::Pass], "{:?}", outcome(&r));
    let r = kdm_run("kdm-recipient-serial", &[good_kdm().replace(">7<", ">8<")], Some(&pem));
    assert_eq!(statuses(&r, KDM_RECIPIENT), [Status::Warning]);
    assert!(messages(&r, KDM_RECIPIENT, Status::Warning)[0].contains("serial"));
    let r = kdm_run("kdm-recipient-issuer", &[good_kdm().replace("O=test,CN=SM.server", "O=other,CN=SM.server")], Some(&pem));
    assert_eq!(statuses(&r, KDM_RECIPIENT), [Status::Warning]);
    // a certificate that is no certificate leaves the rule unchecked
    std::fs::write(dir_.join("bad.pem"), "nonsense").unwrap();
    let r = kdm_run("kdm-recipient-bad", &[good_kdm()], Some(&dir_.join("bad.pem")));
    assert_eq!(statuses(&r, KDM_RECIPIENT), [Status::Unchecked]);
}

#[test]
fn distinguished_names_compare_without_regard_to_attribute_order() {
    assert_eq!(crate::kdm::name_values("CN=a,O=b"), crate::kdm::name_values("O=B , CN=A"));
    assert_eq!(crate::kdm::name_values(r"CN=a\,b,O=c"), ["a,b", "c"]);
    assert_ne!(crate::kdm::name_values("CN=a"), crate::kdm::name_values("CN=b"));
}

#[test]
fn only_the_kdm_profile_has_the_kdm_rules() {
    let p = Profile::builtin("kdm-delivery").unwrap();
    assert!(p.rules.iter().filter(|r| r.rule.starts_with("DCP.KDM.")).count() == 7);
    assert!(p.rules.iter().any(|r| r.rule == KDM_SIGNATURE && r.required));
    assert!(p.rules.iter().any(|r| r.rule == KDM_RECIPIENT && !r.required));
    for id in profile::BUILTIN.iter().filter(|i| **i != "kdm-delivery") {
        assert!(!Profile::builtin(id).unwrap().contains(KDM_DOCUMENT), "{id}");
    }
}

/// ISDCF-11: a picture track file with `label` as the value of the descriptor property `tag`.
fn with_label(mut bytes: Vec<u8>, tag: u16, label: [u8; 16]) -> Vec<u8> {
    let key = [(tag >> 8) as u8, (tag & 0xFF) as u8, 0x00, 0x10];
    let mut n = 0;
    let mut i = 0;
    while i + 20 <= bytes.len() {
        if bytes[i..i + 4] == key {
            bytes[i + 4..i + 20].copy_from_slice(&label);
            n += 1;
            i += 20;
        } else {
            i += 1;
        }
    }
    assert!(n > 0, "the descriptor has no property {tag:04x}");
    bytes
}

/// A composition metadata asset with the `Image Encoding Parameters` ExtensionMetadata of the DCI HDR Addendum.
fn hdr_asset(n: u32, eotf: Option<&str>) -> String {
    // `None`: the metadata has a property, but not the EOTF
    let (name, value) = eotf.map_or(("Gamut", "P3"), |v| ("EOTF", v));
    let prop = format!("<m:Property><m:Name>{name}</m:Name><m:Value>{value}</m:Value></m:Property>");
    format!(
        "<m:CompositionMetadataAsset xmlns:m=\"http://www.smpte-ra.org/schemas/429-16/2014/CPL-Metadata\"><Id>{}</Id><EditRate>24 1</EditRate><IntrinsicDuration>1</IntrinsicDuration>\
         <m:ExtensionMetadataList><m:ExtensionMetadata scope=\"http://www.dcimovies.com/schemas/2018/HDR-Metadata\"><m:Name>Image Encoding Parameters</m:Name><m:PropertyList>{prop}</m:PropertyList></m:ExtensionMetadata></m:ExtensionMetadataList></m:CompositionMetadataAsset>",
        uuid(n)
    )
}

fn hdr_run(name: &str, picture: Vec<u8>, eotf: Option<Option<&str>>) -> ValidationReport {
    let end = "</AssetList></Reel></ReelList>";
    let cpl = eotf.map(|e| vec![(end, format!("{}{end}", hdr_asset(60, e)))]).unwrap_or_default();
    edited(name, Edit { picture: Some(picture), cpl, ..Edit::default() }, "smpte-cinema")
}

#[test]
fn hdr_signalling_must_agree_between_the_track_file_and_the_composition() {
    use cfa4_dcp::hdr::TRANSFER_ST2084;
    let hdr_file = || with_label(good_track_file(), 0x3210, TRANSFER_ST2084);
    // both signal HDR
    let r = hdr_run("hdr-good", hdr_file(), Some(Some("ST 2084")));
    assert_eq!(statuses(&r, HDR_SIGNAL), [Status::Pass], "{:?}", outcome(&r));
    assert_eq!(statuses(&r, HDR_LIMITS), [Status::Pass], "{:?}", outcome(&r));
    // neither does: not HDR, nothing to say
    let r = hdr_run("hdr-sdr", good_track_file(), None);
    assert_eq!(
        (statuses(&r, HDR_SIGNAL), statuses(&r, HDR_LIMITS), statuses(&r, HDR_PHFR)),
        (vec![Status::Pass], vec![Status::Pass], vec![Status::Pass]),
        "{:?}",
        outcome(&r)
    );
    // the label without the composition flag
    let r = hdr_run("hdr-no-flag", hdr_file(), None);
    assert!(messages(&r, HDR_SIGNAL, Status::Fail)[0].contains("composition has no \"Image Encoding Parameters\""), "{:?}", outcome(&r));
    // the flag without the label
    let r = hdr_run("hdr-no-label", good_track_file(), Some(Some("ST 2084")));
    assert!(messages(&r, HDR_SIGNAL, Status::Fail)[0].contains("does not carry the ST 2084 TransferCharacteristic"), "{:?}", outcome(&r));
    // another transfer function, and a metadata without the property
    let r = hdr_run("hdr-other-eotf", hdr_file(), Some(Some("HLG")));
    assert!(messages(&r, HDR_SIGNAL, Status::Fail)[0].contains("EOTF = \"HLG\""), "{:?}", outcome(&r));
    let r = hdr_run("hdr-no-eotf", hdr_file(), Some(None));
    assert!(messages(&r, HDR_SIGNAL, Status::Fail)[0].contains("no EOTF property"), "{:?}", outcome(&r));
}

#[test]
fn hdr_pictures_keep_the_size_of_table_3() {
    use cfa4_dcp::hdr::TRANSFER_ST2084;
    let big = with_label(track_file(3, &[frame_2k()], 24, (4500, 2200)), 0x3210, TRANSFER_ST2084);
    let r = hdr_run("hdr-big", big, Some(Some("ST 2084")));
    assert!(messages(&r, HDR_LIMITS, Status::Fail)[0].contains("larger than the 4096 × 2160"), "{:?}", outcome(&r));
}

#[test]
fn a_phfr_picture_is_recognised_and_never_written() {
    use cfa4_dcp::hdr::PHFR_2K;
    let r = hdr_run("phfr", with_label(good_track_file(), 0x3201, PHFR_2K), None);
    let w = messages(&r, HDR_PHFR, Status::Warning);
    assert!(w[0].contains("2K P-HFR picture") && w[0].contains("neither writes nor plays"), "{w:?}");
    // 24 is not a P-HFR edit rate (48, 50 or 60)
    assert!(messages(&r, HDR_PHFR, Status::Fail)[0].contains("not 48, 50 or 60"), "{:?}", outcome(&r));
}

#[test]
fn the_hdr_rules_arrived_with_profile_versions_6_7_and_8() {
    for (id, v) in [("smpte-cinema", 6), ("delivery-preflight", 7), ("rdd52-bv21", 8)] {
        for rule in [HDR_SIGNAL, HDR_LIMITS, HDR_PHFR] {
            let (now, before) = (Profile::builtin_version(id, v).unwrap(), Profile::builtin_version(id, v - 1).unwrap());
            assert!(now.contains(rule) && !before.contains(rule), "{id} {rule}");
            assert!(now.rules.iter().any(|r| r.rule == rule && !r.required), "{id} {rule} is optional");
        }
    }
    assert_eq!(rules::find(HDR_SIGNAL).map(|r| r.task), Some("ISDCF-11"));
}

/// ISDCF-10: a 16-channel sound track file whose channel 15 starts with a sign language block header
/// (`header`: the lengths of the VP9 segment, the block and the EBML header, and the EBML magic) and
/// which has an SLVS channel label on `label_channel`.
fn slv_sound(label_channel: Option<u32>, header: Option<(u32, u32, u32, bool)>) -> Vec<u8> {
    let mut stream: Vec<u8> = Vec::new();
    if let Some((vp9, block, ebml, magic)) = header {
        stream.extend_from_slice(&[0xFF; 4]);
        for v in [vp9, block, ebml] {
            stream.extend_from_slice(&v.to_be_bytes());
        }
        stream.extend_from_slice(&[0xFF; 4]);
        stream.extend_from_slice(if magic { &[0x1A, 0x45, 0xDF, 0xA3] } else { &[0, 0, 0, 0] });
    }
    let mut pcm = vec![0u8; 2000 * 16 * 3];
    for (j, b) in stream.iter().enumerate() {
        pcm[(j / 3) * 48 + 14 * 3 + j % 3] = *b;
    }
    dcinema_file(
        |c| {
            c.sound = vec![cfa4_mxf::SoundDesc { sample_rate: 48_000, channels: 16, bits: 24 }];
            c.mca = label_channel
                .map(|ch| cfa4_mxf::McaLabel {
                    dictionary: [0x06, 0x0E, 0x2B, 0x34, 0x04, 0x01, 0x01, 0x0D, 0x0D, 0x0F, 0x03, 0x02, 0x01, 0x01, 0x00, 0x00],
                    link: [0x61; 16],
                    symbol: "SLVS".into(),
                    name: "Sign Language Video Stream".into(),
                    channel: Some(ch),
                    language: None,
                    group: None,
                    titles: None,
                })
                .into_iter()
                .collect();
        },
        |w| w.push_sound(0, &pcm).unwrap(),
    )
}

/// The `Sign Language Video` metadata asset of RDD 52 Annex A.4 with the tag `tag` (`None`: no property).
fn slv_meta(n: u32, tag: Option<&str>) -> String {
    let prop = tag
        .map(|v| format!("<m:Property><m:Name>Language Tag</m:Name><m:Value>{v}</m:Value></m:Property>"))
        .unwrap_or_else(|| "<m:Property><m:Name>Other</m:Name><m:Value>x</m:Value></m:Property>".into());
    format!(
        "<m:CompositionMetadataAsset xmlns:m=\"http://www.smpte-ra.org/schemas/429-16/2014/CPL-Metadata\"><Id>{}</Id><EditRate>24 1</EditRate><IntrinsicDuration>1</IntrinsicDuration>\
         <m:ExtensionMetadataList><m:ExtensionMetadata scope=\"http://isdcf.com/2017/10/SignLanguageVideo\"><m:Name>Sign Language Video</m:Name><m:PropertyList>{prop}</m:PropertyList></m:ExtensionMetadata></m:ExtensionMetadataList></m:CompositionMetadataAsset>",
        uuid(n)
    )
}

fn slv_run(name: &str, file: Vec<u8>, tag: Option<Option<&str>>) -> ValidationReport {
    let end = "</AssetList></Reel></ReelList>";
    let mut cpl = as_sound(1);
    if let Some(t) = tag {
        // the sound asset is rewritten by `as_sound`; the metadata asset goes before the end of the reel
        cpl.push((end, format!("{}{end}", slv_meta(61, t))));
    }
    edited(name, Edit { picture: Some(file), cpl, ..Edit::default() }, "delivery-preflight")
}

#[test]
fn sign_language_video_carriage_is_checked() {
    let good = (1000, 288_000, 100, true);
    // labelled, with a valid header and the composition metadata
    let r = slv_run("slv-good", slv_sound(Some(15), Some(good)), Some(Some("ase")));
    assert_eq!(statuses(&r, SLV_CARRIAGE), [Status::Pass], "{:?}", outcome(&r));
    // no sign language at all
    let r = slv_run("slv-none", slv_sound(None, None), None);
    assert_eq!(statuses(&r, SLV_CARRIAGE), [Status::NotApplicable], "{:?}", outcome(&r));
    // carried but the composition does not say so
    let r = slv_run("slv-no-meta", slv_sound(Some(15), Some(good)), None);
    assert!(messages(&r, SLV_CARRIAGE, Status::Fail)[0].contains("has no \"Sign Language Video\" ExtensionMetadata"), "{:?}", outcome(&r));
    // announced but not carried
    let r = slv_run("slv-announced", slv_sound(None, None), Some(Some("ase")));
    assert!(messages(&r, SLV_CARRIAGE, Status::Warning)[0].contains("announces sign language video"), "{:?}", outcome(&r));
    // the tag is not well formed, or missing
    let r = slv_run("slv-bad-tag", slv_sound(Some(15), Some(good)), Some(Some("a-")));
    assert!(messages(&r, SLV_CARRIAGE, Status::Fail)[0].contains("not a well-formed RFC 5646 tag"), "{:?}", outcome(&r));
    let r = slv_run("slv-no-tag", slv_sound(Some(15), Some(good)), Some(None));
    assert!(messages(&r, SLV_CARRIAGE, Status::Fail)[0].contains("has no Language Tag property"), "{:?}", outcome(&r));
    // on the wrong channel
    let r = slv_run("slv-ch14", slv_sound(Some(14), Some(good)), Some(Some("ase")));
    assert!(messages(&r, SLV_CARRIAGE, Status::Fail).iter().any(|m| m.contains("labels channel 14")), "{:?}", outcome(&r));
    // a label without any block on channel 15
    let r = slv_run("slv-label-only", slv_sound(Some(15), None), Some(Some("ase")));
    assert!(messages(&r, SLV_CARRIAGE, Status::Fail)[0].contains("hold no block header"), "{:?}", outcome(&r));
    // a block without the label
    let r = slv_run("slv-block-only", slv_sound(None, Some(good)), Some(Some("ase")));
    assert!(messages(&r, SLV_CARRIAGE, Status::Warning)[0].contains("no SLVS channel label"), "{:?}", outcome(&r));
    // wrong block length, no EBML magic
    let r = slv_run("slv-bad-header", slv_sound(Some(15), Some((1000, 96_000, 100, false))), Some(Some("ase")));
    let m = messages(&r, SLV_CARRIAGE, Status::Fail);
    assert!(m.iter().any(|m| m.contains("the block length is 96000 bytes, not 288000")), "{m:?}");
    assert!(m.iter().any(|m| m.contains("EBML magic")), "{m:?}");
}

#[test]
fn the_sign_language_rule_arrived_with_profile_versions_7_8_and_9() {
    for (id, v) in [("smpte-cinema", 7), ("delivery-preflight", 8), ("rdd52-bv21", 9)] {
        let (now, before) = (Profile::builtin_version(id, v).unwrap(), Profile::builtin_version(id, v - 1).unwrap());
        assert!(now.contains(SLV_CARRIAGE) && !before.contains(SLV_CARRIAGE), "{id}");
        assert!(now.rules.iter().any(|r| r.rule == SLV_CARRIAGE && !r.required), "{id} is optional");
    }
    assert_eq!(rules::find(SLV_CARRIAGE).map(|r| r.task), Some("ISDCF-10"));
}

#[test]
fn the_playout_check_decodes_the_picture() {
    // a good frame decodes
    let r = edited("play-good", Edit { picture: Some(good_track_file()), ..Edit::default() }, "delivery-preflight");
    assert_eq!(statuses(&r, PLAY_DECODE), [Status::Pass], "{:?}", outcome(&r));
    // a frame whose main header is damaged after the size segment: readable as a track file, but it does not decode
    let mut cut = frame_2k();
    let n = cut.len();
    for b in cut[n / 2..n - 2].iter_mut() {
        *b = 0xFF;
    }
    let r = edited("play-cut", Edit { picture: Some(track_file(3, &[cut], 24, (1998, 1080))), ..Edit::default() }, "delivery-preflight");
    let m = messages(&r, PLAY_DECODE, Status::Fail);
    assert!(m.len() == 1 && m[0].contains("frame 0") && m[0].contains("does not decode"), "{m:?}");
    // a descriptor that says another size than the codestream
    let r = edited("play-size", Edit { picture: Some(track_file(3, &[frame_2k()], 24, (1920, 1080))), ..Edit::default() }, "delivery-preflight");
    let m = messages(&r, PLAY_DECODE, Status::Fail);
    assert!(m.iter().any(|m| m.contains("decodes to 1998 × 1080, the picture descriptor says 1920 × 1080")), "{m:?}");
}

#[test]
fn the_playout_check_samples_or_reads_every_frame() {
    assert_eq!(crate::playout::frames_to_decode(100, true).len(), 100);
    assert_eq!(crate::playout::frames_to_decode(100, false), [0, 24, 48, 72, 96, 99]);
    assert_eq!(crate::playout::frames_to_decode(1, false), [0]);
    assert!(crate::playout::frames_to_decode(0, false).is_empty());
    let ok = [(12, 1998, 1080); 3];
    assert!(crate::playout::image_problems(1998, 1080, &ok, (1998, 1080)).is_empty());
    let p = crate::playout::image_problems(1998, 1080, &[(12, 1998, 1080), (10, 999, 1080)], (1998, 1080));
    assert!(p.iter().any(|m| m.contains("2 components")) && p.iter().any(|m| m.contains("component 2 has 10 bits")), "{p:?}");
}

#[test]
fn the_playout_rule_arrived_with_profile_versions_8_9_and_10() {
    for (id, v) in [("smpte-cinema", 8), ("delivery-preflight", 9), ("rdd52-bv21", 10)] {
        let (now, before) = (Profile::builtin_version(id, v).unwrap(), Profile::builtin_version(id, v - 1).unwrap());
        assert!(now.contains(PLAY_DECODE) && !before.contains(PLAY_DECODE), "{id}");
        assert!(now.rules.iter().any(|r| r.rule == PLAY_DECODE && !r.required), "{id} is optional");
    }
    assert_eq!(rules::find(PLAY_DECODE).map(|r| r.task), Some("ISDCF-12"));
}
