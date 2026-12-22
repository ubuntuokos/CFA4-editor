//! Hostile bags (plan ch.8 item 8, CC-8a): forged or damaged manifests and tag files must produce
//! findings or an error, never a panic and never a read outside the bag.

use std::fs;
use std::panic::catch_unwind;
use std::path::{Path, PathBuf};

use cfa4_cinema_pkg::archive::{self, Provenance, Tool};
use chrono::NaiveDate;

fn scratch(tag: &str) -> PathBuf {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("archive-hostile-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn provenance() -> Provenance {
    Provenance {
        package: "Demo".into(),
        created: "2026-12-12T10:00:00Z".into(),
        producer: Tool { name: "cfa4".into(), version: "0.10.0".into() },
        profile: "test".into(),
        transcoders: vec![],
        sources: vec![],
        checks: vec![],
    }
}

/// A valid bag of a two-file package.
fn bag(root: &Path) -> PathBuf {
    let pkg = root.join("src").join("Demo");
    fs::create_dir_all(&pkg).unwrap();
    fs::write(pkg.join("ASSETMAP.xml"), b"<AssetMap/>").unwrap();
    fs::write(pkg.join("a.mxf"), vec![3u8; 4096]).unwrap();
    let bag = root.join("bag");
    let date = NaiveDate::from_ymd_opt(2026, 12, 12).unwrap();
    archive::make_bag(&pkg, &bag, date, &provenance(), "hostile test").unwrap();
    assert!(archive::validate_bag(&bag).unwrap().is_empty());
    bag
}

fn first_line(bag: &Path, file: &str) -> String {
    fs::read_to_string(bag.join(file)).unwrap().lines().next().unwrap().to_string()
}

#[test]
fn forged_manifest_paths_are_findings() {
    let root = scratch("paths");
    let bag = bag(&root);
    let hash = "0".repeat(64);
    for evil in ["../outside", "/etc/passwd", "data/../../etc/passwd", "data/a/./b", "data//a", "data\\a", "data/a\0b", "", "data/", "data/.."] {
        let m = format!("{}\n{hash}  {evil}\n", first_line(&bag, "manifest-sha256.txt"));
        fs::write(bag.join("manifest-sha256.txt"), m).unwrap();
        let r = catch_unwind(|| archive::validate_bag(&bag)).unwrap_or_else(|_| panic!("panic on {evil:?}"));
        // A refusal (Err) is as good as a finding.
        if let Ok(problems) = r {
            assert!(!problems.is_empty(), "{evil:?} must not validate");
        }
    }
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn symlinks_are_not_followed_out_of_the_bag() {
    let root = scratch("symlink");
    let bag = bag(&root);
    let outside = root.join("secret.txt");
    fs::write(&outside, b"secret").unwrap();
    std::os::unix::fs::symlink(&outside, bag.join("data/link")).unwrap();
    let hash = archive_hash(&outside);
    let m = format!("{}{hash}  data/link\n", fs::read_to_string(bag.join("manifest-sha256.txt")).unwrap());
    fs::write(bag.join("manifest-sha256.txt"), m).unwrap();
    match archive::validate_bag(&bag) {
        Ok(problems) => assert!(!problems.is_empty(), "a symlink to a file outside the bag must not validate"),
        Err(e) => assert!(e.to_string().contains("symbolic link"), "{e}"),
    }
    fs::remove_dir_all(&root).unwrap();
}

fn archive_hash(p: &Path) -> String {
    cfa4_cinema_pkg::delivery::sha256_file(p).unwrap()
}

#[test]
fn duplicate_manifest_lines_are_refused() {
    let root = scratch("dup");
    let bag = bag(&root);
    // The same path twice: the first line wrong, the second right. The last line must not hide the first.
    let all = fs::read_to_string(bag.join("manifest-sha256.txt")).unwrap();
    let path = first_line(&bag, "manifest-sha256.txt").split_once("  ").unwrap().1.to_string();
    fs::write(bag.join("manifest-sha256.txt"), format!("{}  {path}\n{all}", "f".repeat(64))).unwrap();
    // Keep the tag manifest consistent, so only the duplicate is wrong.
    let tags = fs::read_to_string(bag.join("tagmanifest-sha256.txt")).unwrap();
    let new_hash = archive_hash(&bag.join("manifest-sha256.txt"));
    let tags: String =
        tags.lines().map(|l| if l.ends_with("  manifest-sha256.txt") { format!("{new_hash}  manifest-sha256.txt\n") } else { format!("{l}\n") }).collect();
    fs::write(bag.join("tagmanifest-sha256.txt"), tags).unwrap();
    let e = archive::validate_bag(&bag).expect_err("a path listed twice is refused");
    assert!(e.to_string().contains("listed twice"), "{e}");
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn damaged_tag_files_never_panic() {
    let root = scratch("mutate");
    let bag = bag(&root);
    for file in ["bagit.txt", "bag-info.txt", "manifest-sha256.txt", "tagmanifest-sha256.txt"] {
        let original = fs::read(bag.join(file)).unwrap();
        let step = (original.len() / 40).max(1);
        for cut in (0..original.len()).step_by(step) {
            fs::write(bag.join(file), &original[..cut]).unwrap();
            assert!(catch_unwind(|| archive::validate_bag(&bag)).is_ok(), "{file} cut at {cut}");
        }
        for at in (0..original.len()).step_by(step) {
            let mut d = original.clone();
            d[at] = d[at].wrapping_add(0x80); // also breaks UTF-8
            fs::write(bag.join(file), &d).unwrap();
            assert!(catch_unwind(|| archive::validate_bag(&bag)).is_ok(), "{file} byte {at}");
        }
        fs::write(bag.join(file), &original).unwrap();
    }
    assert!(archive::validate_bag(&bag).unwrap().is_empty());
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn missing_and_oversized_bag_info() {
    let root = scratch("info");
    let bag = bag(&root);
    fs::remove_file(bag.join("bag-info.txt")).unwrap();
    assert!(archive::validate_bag(&bag).is_err(), "no bag-info.txt is an error, not a panic");
    // 8 MiB of Payload-Oxum lines: still an answer, in reasonable time.
    fs::write(bag.join("bag-info.txt"), "Payload-Oxum: 1.1\n".repeat(480_000)).unwrap();
    let r = catch_unwind(|| archive::validate_bag(&bag));
    assert!(r.is_ok());
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn make_bag_refuses_hostile_descriptions_and_provenance() {
    let root = scratch("make");
    let pkg = root.join("src").join("Demo");
    fs::create_dir_all(&pkg).unwrap();
    fs::write(pkg.join("a.txt"), b"x").unwrap();
    let date = NaiveDate::from_ymd_opt(2026, 12, 12).unwrap();
    for (i, d) in ["a\nPayload-Oxum: 0.0", "a\rb", "a\r\nb"].iter().enumerate() {
        let target = root.join(format!("bag{i}"));
        assert!(archive::make_bag(&pkg, &target, date, &provenance(), d).is_err(), "{d:?}");
        assert!(!target.exists() && !root.join(format!("bag{i}.INCOMPLETE")).exists(), "nothing left behind");
    }
    let mut p = provenance();
    p.created = "yesterday".into();
    assert!(archive::make_bag(&pkg, &root.join("bagx"), date, &p, "x").is_err());
    fs::remove_dir_all(&root).unwrap();
}
