//! `dcp.package.info` on a package written by CFA4's own DCP export, and on things that are no DCP.

use std::path::PathBuf;

use serde_json::{Value, json};

use crate::Session;

fn scratch(name: &str) -> PathBuf {
    let d = cfa4_testkit::workspace_root().join("target").join("export-tests").join(format!("dcp-package-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn exported(dir: &std::path::Path) -> (Session, PathBuf) {
    let mut s = Session::default();
    s.execute("file.openDemoProject", json!({})).unwrap();
    let path = dir.join("Pkg");
    s.execute(
        "export.queue.add",
        json!({"format": "dcp", "path": path.to_string_lossy(), "range": "custom", "startSeconds": 1.0, "endSeconds": 1.25,
               "dcpValidate": false, "start": true, "wait": true}),
    )
    .unwrap();
    (s, path)
}

fn files(root: &std::path::Path) -> Vec<(String, u64, std::time::SystemTime)> {
    let mut v: Vec<_> = std::fs::read_dir(root)
        .unwrap()
        .flatten()
        .map(|e| {
            let m = e.metadata().unwrap();
            (e.file_name().to_string_lossy().into_owned(), m.len(), m.modified().unwrap())
        })
        .collect();
    v.sort();
    v
}

#[test]
fn exported_package_shows_its_structure_and_stays_unchanged() {
    let dir = scratch("ok");
    let (mut s, path) = exported(&dir);
    let before = files(&path);
    let r = s.execute("dcp.package.info", json!({"root": path.to_string_lossy()})).unwrap();
    let r = r.get("result").cloned().unwrap_or(r);
    assert_eq!(r["schema"], "cfa4-dcp-package/1", "{r}");
    assert_eq!(r["standard"], "Smpte");
    assert_eq!(r["assetMap"]["file"], "ASSETMAP.xml");
    let list = r["files"].as_array().unwrap();
    assert!(list.len() >= 4 && list.iter().all(|f| f["state"] == "file" && f["size"].as_u64().unwrap() > 0), "{r}");
    assert_eq!(r["packingLists"].as_array().unwrap().len(), 1);
    assert!(r["packingLists"][0]["assets"].as_array().unwrap().iter().all(|a| a["inAssetMap"] == true));
    let cpls = r["compositions"].as_array().unwrap();
    assert_eq!(cpls.len(), 1, "{r}");
    let reel = &cpls[0]["document"]["reels"][0];
    assert!(reel["assets"].as_array().unwrap().iter().any(|a| a["track"] == true && a["file"].is_string()), "{reel}");
    assert!(r["security"]["encryptedAssets"].as_array().unwrap().is_empty());
    assert_eq!(before, files(&path), "reading the structure must not change the package");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_lost_track_file_is_marked_missing() {
    let dir = scratch("missing");
    let (mut s, path) = exported(&dir);
    let victim = std::fs::read_dir(&path).unwrap().flatten().find(|e| e.file_name().to_string_lossy().starts_with("pcm_")).unwrap().path();
    std::fs::remove_file(&victim).unwrap();
    let r = s.execute("dcp.package.info", json!({"root": path.to_string_lossy()})).unwrap();
    let r = r.get("result").cloned().unwrap_or(r);
    let missing: Vec<&Value> = r["files"].as_array().unwrap().iter().filter(|f| f["state"] == "missing").collect();
    assert_eq!(missing.len(), 1, "{r}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn things_that_are_no_dcp_are_refused_with_a_message() {
    let dir = scratch("bad");
    let mut s = Session::default();
    let e = s.execute("dcp.package.info", json!({"root": dir.to_string_lossy()})).unwrap_err().to_string();
    assert!(e.contains("not a DCP folder"), "{e}");
    assert!(s.execute("dcp.package.info", json!({"root": dir.join("nope").to_string_lossy()})).is_err());
    assert!(s.execute("dcp.package.info", json!({})).is_err());
    std::fs::write(dir.join("ASSETMAP.xml"), "<not xml").unwrap();
    assert!(s.execute("dcp.package.info", json!({"root": dir.to_string_lossy()})).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

/// A self-signed certificate (serial 4242) as one `X509Certificate` body, made by the openssl
/// command line (an oracle only: `None`, with a note, when it is missing).
fn self_signed_certificate(dir: &std::path::Path) -> Option<String> {
    use std::process::Command;
    let ok = |c: &mut Command| c.output().is_ok_and(|o| o.status.success());
    let (key, pem, der) = (dir.join("k.pem"), dir.join("c.pem"), dir.join("c.der"));
    let made = ok(Command::new("openssl")
        .args(["req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "30", "-set_serial", "4242", "-subj", "/O=test/CN=CS.test"])
        .arg("-keyout")
        .arg(&key)
        .arg("-out")
        .arg(&pem))
        && ok(Command::new("openssl").args(["x509", "-outform", "DER"]).arg("-in").arg(&pem).arg("-out").arg(&der));
    if !made {
        eprintln!("SKIPPED: openssl not found");
        return None;
    }
    use base64::Engine as _;
    Some(base64::engine::general_purpose::STANDARD.encode(std::fs::read(der).ok()?))
}

#[test]
fn a_signed_composition_shows_its_certificate_chain_without_changing_the_package() {
    let dir = scratch("chain");
    let (mut s, path) = exported(&dir);
    let Some(cert) = self_signed_certificate(&dir) else {
        let _ = std::fs::remove_dir_all(&dir);
        return;
    };
    // sign nothing for real: the digest is wrong, so the signature does not verify, but the chain of KeyInfo is shown
    let cpl_path = std::fs::read_dir(&path)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .find(|p| std::fs::read_to_string(p).is_ok_and(|t| t.contains("<CompositionPlaylist")))
        .unwrap();
    let xml = std::fs::read_to_string(&cpl_path).unwrap();
    let signature = format!(
        "<Signer xmlns:ds=\"http://www.w3.org/2000/09/xmldsig#\"><ds:X509IssuerName>CN=CS.test,O=test</ds:X509IssuerName><ds:X509SerialNumber>4242</ds:X509SerialNumber></Signer>\
         <ds:Signature xmlns:ds=\"http://www.w3.org/2000/09/xmldsig#\"><ds:SignedInfo><ds:CanonicalizationMethod Algorithm=\"http://www.w3.org/TR/2001/REC-xml-c14n-20010315\"/>\
         <ds:SignatureMethod Algorithm=\"http://www.w3.org/2001/04/xmldsig-more#rsa-sha256\"/><ds:Reference URI=\"\"><ds:DigestMethod Algorithm=\"http://www.w3.org/2001/04/xmlenc#sha256\"/><ds:DigestValue>AAAA</ds:DigestValue></ds:Reference></ds:SignedInfo>\
         <ds:SignatureValue>AAAA</ds:SignatureValue><ds:KeyInfo><ds:X509Data><ds:X509Certificate>{cert}</ds:X509Certificate></ds:X509Data></ds:KeyInfo></ds:Signature>"
    );
    let end = xml.rfind("</CompositionPlaylist>").unwrap();
    std::fs::write(&cpl_path, format!("{}{signature}{}", &xml[..end], &xml[end..])).unwrap();
    let before = files(&path);
    let r = s.execute("dcp.package.info", json!({"root": path.to_string_lossy()})).unwrap();
    let r = r.get("result").cloned().unwrap_or(r);
    let chains = r["security"]["certificateChains"].as_array().unwrap();
    assert_eq!(chains.len(), 1, "{r}");
    let c = &chains[0];
    assert_eq!(c["kind"], "composition");
    assert_eq!(c["signatureVerifies"], false, "the digest is made up: {c}");
    assert!(c["signatureProblem"].as_str().is_some_and(|m| !m.is_empty()));
    let cert = &c["chain"][0];
    assert_eq!(cert["subject"], "CS.test");
    assert_eq!(cert["role"], "root");
    assert_eq!(cert["serial"], "4242");
    assert_eq!(cert["selfSigned"], true);
    assert_eq!(cert["validNow"], true);
    assert_eq!(cert["thumbprint"].as_str().unwrap().len(), 40);
    assert_eq!(before, files(&path), "reading the chain must not change the package");
    // an unsigned package has no chains
    let dir2 = scratch("chain-none");
    let (mut s2, path2) = exported(&dir2);
    let r2 = s2.execute("dcp.package.info", json!({"root": path2.to_string_lossy()})).unwrap();
    let r2 = r2.get("result").cloned().unwrap_or(r2);
    assert!(r2["security"]["certificateChains"].as_array().unwrap().is_empty());
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&dir2);
}
