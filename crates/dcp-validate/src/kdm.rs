//! ISDCF-08: the KDMs lying in the package folder (`DCP.KDM.TYPE`, `FM`, `CA`, `PAYLOAD`).
//!
//! A KDM is not part of a DCP (the asset map does not list it), so the rules look at the XML
//! files of the package root whose root element is `DCinemaSecurityMessage`. The checks are the
//! ones of [`cfa4_dcp::kdm_check`] that need no private key; the opened key blocks are not
//! checked here. `DCP.KDM.CA` needs the signer chain of the KDM's composition playlist and is
//! `UNCHECKED` for a KDM whose playlist is not in the package or is not signed.

use std::path::Path;

use cfa4_dcp::Composition;
use cfa4_dcp::kdm_check::{KdmFinding, Severity, check_content_authenticator, check_public};
use cfa4_dcp::kdm_form::{KdmFormError, KdmInfo, read_kdm_info};
use cfa4_dcp::xmldsig::{self, DSIG_NS};
use chrono::{DateTime, Utc};

use crate::integrity::Files;
use crate::rules::{KDM_CA, KDM_FM, KDM_PAYLOAD, KDM_TYPE};
use crate::{Finding, Location, Status};

/// The thumbprints of the certificates of the signer chain of the composition playlist `file`.
fn signer_chain(file: &Path, limits: cfa4_dcp::Limits, at: DateTime<Utc>) -> Option<Vec<[u8; 20]>> {
    let len = std::fs::metadata(file).ok()?.len();
    if len > limits.max_bytes {
        return None;
    }
    let text = String::from_utf8(std::fs::read(file).ok()?).ok()?;
    let opts = roxmltree::ParsingOptions { allow_dtd: false, nodes_limit: limits.max_nodes, ..roxmltree::ParsingOptions::default() };
    let doc = roxmltree::Document::parse_with_options(text.trim_start_matches('\u{feff}'), opts).ok()?;
    let root = doc.root_element();
    let sig = root.children().find(|c| c.is_element() && c.tag_name().name() == "Signature" && c.tag_name().namespace() == Some(DSIG_NS))?;
    let serial = crate::signatures::signer_serial(root);
    // the chain at the time the playlist was issued, as DCP.SIG.002 reads it (ISDCF Doc 5 Annex A)
    let v = xmldsig::verify(&doc, sig, serial.as_deref(), at).ok()?;
    Some(v.chain.iter().map(cfa4_dcp::x509::Certificate::thumbprint).collect())
}

fn status(s: Severity) -> Option<Status> {
    match s {
        Severity::Info => None,
        Severity::Warning => Some(Status::Warning),
        Severity::Fail => Some(Status::Fail),
    }
}

pub(crate) fn check(root: &Path, files: &Files, cpls: &[(String, Composition)], limits: cfa4_dcp::Limits) -> Vec<(&'static str, (Vec<Finding>, String))> {
    let rules = [KDM_TYPE, KDM_FM, KDM_CA, KDM_PAYLOAD];
    let mut found: Vec<(&'static str, Vec<Finding>)> = rules.iter().map(|r| (*r, Vec::new())).collect();
    let mut notes: Vec<String> = Vec::new();
    let mut read = 0usize;
    let mut names: Vec<String> = std::fs::read_dir(root)
        .map(|d| d.flatten().filter_map(|e| e.file_name().into_string().ok()).filter(|n| n.to_ascii_lowercase().ends_with(".xml")).collect())
        .unwrap_or_default();
    names.sort();
    let listed: Vec<&std::path::PathBuf> = files.values().map(|(_, f)| f).collect();
    for name in names {
        let path = root.join(&name);
        if listed.iter().any(|f| **f == path) || name.to_ascii_uppercase().starts_with("ASSETMAP") {
            continue;
        }
        let Ok(meta) = std::fs::metadata(&path) else { continue };
        if meta.len() > limits.max_bytes {
            continue;
        }
        let Ok(text) = std::fs::read(&path).map(String::from_utf8) else { continue };
        let Ok(text) = text else { continue };
        let info: KdmInfo = match read_kdm_info(&text) {
            Ok(i) => i,
            Err(KdmFormError::NotKdm(_)) => continue,
            Err(e) => {
                found[3].1.push(Finding::new(KDM_PAYLOAD, Status::Warning, format!("KDM '{name}' cannot be read: {e}")).at(Location::file(name.as_str())));
                continue;
            }
        };
        read += 1;
        let mut all: Vec<KdmFinding> = check_public(&info);
        // the signer chain of the composition the KDM is for
        let cpl_file = info.cpl_id.and_then(|id| files.get(&id)).map(|(_, f)| f.clone());
        let issued = info
            .cpl_id
            .and_then(|id| cpls.iter().find(|(_, c)| c.id == Some(id)))
            .and_then(|(_, c)| c.issue_date.as_deref())
            .and_then(|d| DateTime::parse_from_rfc3339(d.trim()).ok())
            .map(|d| d.with_timezone(&Utc));
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .ok()
            .and_then(|d| i64::try_from(d.as_secs()).ok())
            .and_then(|s| DateTime::from_timestamp(s, 0))
            .unwrap_or_default();
        let chain = cpl_file.as_deref().and_then(|f| signer_chain(f, limits, issued.unwrap_or(now)));
        let in_package = info.cpl_id.is_some_and(|id| cpls.iter().any(|(_, c)| c.id == Some(id)));
        match (&chain, info.content_authenticator.is_some()) {
            (Some(chain), _) => all.extend(check_content_authenticator(&info, chain)),
            (None, true) => {
                let why = if in_package { "the composition playlist is not signed" } else { "the composition playlist of the KDM is not in the package" };
                found[2].1.push(
                    Finding::new(KDM_CA, Status::Unchecked, format!("KDM '{name}': the ContentAuthenticator cannot be matched, {why}"))
                        .at(Location::file(name.as_str())),
                );
            }
            (None, false) => {}
        }
        for f in all {
            match status(f.severity) {
                Some(st) => {
                    if let Some(slot) = found.iter_mut().find(|(r, _)| *r == f.rule) {
                        slot.1.push(Finding::new(f.rule, st, format!("KDM '{name}': {}", f.message)).at(Location::file(name.as_str())));
                    }
                }
                None => notes.push(format!("{name}: {}", f.message)),
            }
        }
    }
    let summary = if read == 0 {
        "no KDM in the package folder".to_string()
    } else if notes.is_empty() {
        format!("{read} KDMs read")
    } else {
        format!("{read} KDMs read; notes: {}", notes.join("; "))
    };
    found
        .into_iter()
        .map(|(rule, mut f)| {
            if read == 0 {
                f.push(Finding::new(rule, Status::NotApplicable, "no KDM in the package folder"));
            }
            (rule, (f, summary.clone()))
        })
        .collect()
}
