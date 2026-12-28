//! Determinism (plan ch.8 item 14, CC-8d): the same package, date and provenance give a bit-identical
//! delivery and bag, whatever the clock, the directory or the order the files were written in.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use cfa4_cinema_pkg::archive::{self, Check, FileHash, Provenance, Tool};
use cfa4_cinema_pkg::delivery;
use chrono::NaiveDate;

fn scratch(tag: &str) -> PathBuf {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("determinism-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

/// The files of `pkg` written in the order given.
fn package(root: &Path, order: &[&str]) -> PathBuf {
    let pkg = root.join("Demo_TST-1_F_EN-XX_INT-TL_51_2K_NULL_20261212_NUL_SMPTE_OV");
    fs::create_dir_all(pkg.join("sub")).unwrap();
    for name in order {
        let data: Vec<u8> = name.bytes().cycle().take(100_000 + name.len()).collect();
        fs::write(pkg.join(name), data).unwrap();
    }
    pkg
}

fn provenance() -> Provenance {
    Provenance {
        package: "Demo".into(),
        created: "2026-12-12T10:00:00Z".into(),
        producer: Tool { name: "cfa4".into(), version: "0.10.0".into() },
        profile: "DCP SMPTE 2K".into(),
        transcoders: vec![Tool { name: "cfa4-j2k".into(), version: "0.10.0".into() }],
        sources: vec![FileHash { path: "master.mov".into(), sha256: "cd".repeat(32) }],
        checks: vec![Check {
            tool: Tool { name: "asdcplib".into(), version: "2.13.2".into() },
            profile: "asdcp-info".into(),
            result: "pass".into(),
            at: "2026-12-12T10:05:00Z".into(),
            summary: String::new(),
        }],
    }
}

/// Every file under `dir` with its bytes, by relative path.
fn tree(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in fs::read_dir(&d).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                stack.push(p);
            } else {
                out.insert(p.strip_prefix(dir).unwrap().to_string_lossy().into_owned(), fs::read(&p).unwrap());
            }
        }
    }
    out
}

const A: [&str; 4] = ["ASSETMAP.xml", "CPL.xml", "sub/z.mxf", "sub/a.mxf"];
const B: [&str; 4] = ["sub/a.mxf", "sub/z.mxf", "CPL.xml", "ASSETMAP.xml"];

#[test]
fn bags_of_the_same_package_are_bit_identical() {
    let date = NaiveDate::from_ymd_opt(2026, 12, 12).unwrap();
    let mut bags = Vec::new();
    for (i, order) in [A, B, A].iter().enumerate() {
        let root = scratch(&format!("bag{i}"));
        let pkg = package(&root.join("src"), order);
        let bag = root.join(format!("out{i}")).join("bag");
        fs::create_dir_all(bag.parent().unwrap()).unwrap();
        archive::make_bag(&pkg, &bag, date, &provenance(), "determinism").unwrap();
        assert!(archive::validate_bag(&bag).unwrap().is_empty());
        bags.push((root, tree(&bag)));
    }
    assert!(!bags[0].1.is_empty());
    assert_eq!(bags[0].1, bags[1].1, "written in another order");
    assert_eq!(bags[0].1, bags[2].1, "built again");
    for (root, _) in bags {
        fs::remove_dir_all(root).unwrap();
    }
}

#[test]
fn deliveries_of_the_same_package_have_one_manifest() {
    let mut manifests = Vec::new();
    for (i, order) in [A, B].iter().enumerate() {
        let root = scratch(&format!("deliver{i}"));
        let pkg = package(&root.join("src"), order);
        let target = root.join("drive");
        fs::create_dir_all(&target).unwrap();
        delivery::deliver(&pkg, &target).unwrap();
        let name = pkg.file_name().unwrap().to_string_lossy().into_owned();
        manifests.push(fs::read(target.join(format!("{name}.sha256"))).unwrap());
        assert_eq!(tree(&target.join(&name)), tree(&pkg), "bit identical");
        fs::remove_dir_all(root).unwrap();
    }
    assert!(!manifests[0].is_empty());
    assert_eq!(manifests[0], manifests[1]);
}

#[test]
fn the_provenance_text_does_not_depend_on_the_run() {
    let a = provenance().to_json().unwrap();
    assert_eq!(a, provenance().to_json().unwrap());
    let back: Provenance = serde_json::from_str(&a).unwrap();
    assert_eq!(back.to_json().unwrap(), a, "a round trip keeps the text");
}

// ---- CC-L2 (plan ch.18.6 item 3, C-6): the output does not depend on the interface language ----

/// Child half of [`bag_and_delivery_manifest_do_not_depend_on_the_interface_language`]: builds the
/// bag and the delivery into `CFA4_CCL2_OUT` and does nothing in a normal test run.
#[test]
fn language_child_builds_into_the_given_directory() {
    let Some(out) = std::env::var_os("CFA4_CCL2_OUT") else { return };
    let out = PathBuf::from(out);
    let date = NaiveDate::from_ymd_opt(2026, 12, 12).unwrap();
    let pkg = package(&out.join("src"), &A);
    let bag = out.join("bag");
    archive::make_bag(&pkg, &bag, date, &provenance(), "determinism").unwrap();
    assert!(archive::validate_bag(&bag).unwrap().is_empty());
    let drive = out.join("drive");
    fs::create_dir_all(&drive).unwrap();
    delivery::deliver(&pkg, &drive).unwrap();
}

/// The same input built under a Hungarian and an English interface language (the locale variables
/// the language choice comes from) gives a bit-identical bag and delivery. The crate takes no
/// language input at all (L1, below the interface), so this guards against one creeping in.
#[test]
fn bag_and_delivery_manifest_do_not_depend_on_the_interface_language() {
    let exe = std::env::current_exe().unwrap();
    let mut trees = Vec::new();
    for (tag, loc) in [("hu", "hu_HU.UTF-8"), ("en", "en_US.UTF-8")] {
        let root = scratch(&format!("lang-{tag}"));
        let status = std::process::Command::new(&exe)
            .args(["--exact", "language_child_builds_into_the_given_directory", "--nocapture"])
            .env("CFA4_CCL2_OUT", &root)
            .env("LANG", loc)
            .env("LC_ALL", loc)
            .env("LANGUAGE", &loc[..2])
            .status()
            .unwrap();
        assert!(status.success(), "child under {loc}");
        let mut t = tree(&root.join("bag"));
        t.extend(tree(&root.join("drive")).into_iter().map(|(k, v)| (format!("drive/{k}"), v)));
        trees.push((root, t));
    }
    assert!(trees[0].1.keys().any(|k| k.ends_with(".sha256")), "the delivery manifest is part of the comparison");
    assert_eq!(trees[0].1, trees[1].1, "hu and en builds differ");
    for (root, _) in trees {
        fs::remove_dir_all(root).unwrap();
    }
}
