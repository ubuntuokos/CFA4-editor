//! DCP-32 (plan 20, F15 phase 2): `DCP.KDM.001` to `007`, the Key Delivery Messages given with the
//! request checked against the package.
//!
//! Only the public part of a KDM and its signature are read (`cfa4_dcp::kdm_public`): no private
//! key is given, needed or touched, so no key material can reach a finding, the report or a log.
//! A KDM is named by its file name, its SHA-256 and the time of the check in the messages; the
//! check time is the request's `at` or the time of the run, so a fixed `at` makes the report
//! reproducible. Nothing here says whether the signer's root is trusted (plan F14): a chain that
//! does not keep ST 430-2 is a warning, an intact signature is what `DCP.KDM.002` establishes.
//!
//! Without a KDM in the request every rule is `Skipped` ("no KDM was given"), never `Pass`.

use std::collections::BTreeSet;
use std::io::Read as _;
use std::path::{Path, PathBuf};

use cfa4_dcp::kdm::Signature;
use cfa4_dcp::kdm_public::{KdmPublic, Recipient, read_public};
use cfa4_dcp::x509::Certificate;
use cfa4_dcp::{Composition, Uuid};
use chrono::{DateTime, Utc};
use sha2::{Digest as _, Sha256};

use crate::integrity::{asset_element, at as location};
use crate::rules::*;
use crate::{Finding, Location, Status, ValidationControl};

/// Largest KDM or certificate file read.
const MAX_FILE: u64 = 4 << 20;

/// One rule's findings and the message it passes with.
pub(crate) type Outcome = (&'static str, (Vec<Finding>, String));

const RULES: [&str; 7] = [KDM_DOCUMENT, KDM_SIGNATURE, KDM_WINDOW, KDM_COMPOSITION, KDM_KEYS, KDM_RECIPIENT, KDM_UNUSED_KEYS];

struct Doc {
    name: String,
    sha256: String,
    kdm: Result<KdmPublic, String>,
}

fn read_limited(path: &Path) -> Result<Vec<u8>, String> {
    let len = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
    if len > MAX_FILE {
        return Err(format!("{len} bytes, more than the {MAX_FILE} bytes read"));
    }
    let mut out = Vec::new();
    std::fs::File::open(path).and_then(|f| f.take(MAX_FILE).read_to_end(&mut out)).map_err(|e| e.to_string())?;
    Ok(out)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn name_of(path: &Path) -> String {
    path.file_name().map_or_else(|| path.to_string_lossy().into_owned(), |n| n.to_string_lossy().into_owned())
}

fn load(path: &Path, limits: cfa4_dcp::Limits, now: DateTime<Utc>) -> Doc {
    let name = name_of(path);
    match read_limited(path) {
        Err(e) => Doc { name, sha256: String::new(), kdm: Err(format!("cannot be read: {e}")) },
        Ok(bytes) => {
            let sha256 = hex(&Sha256::digest(&bytes));
            let kdm = match std::str::from_utf8(&bytes) {
                Ok(text) => read_public(text, limits, now).map_err(|e| e.to_string()),
                Err(_) => Err("is not UTF-8 text".to_string()),
            };
            Doc { name, sha256, kdm }
        }
    }
}

/// The certificate of the target device: the first `CERTIFICATE` block of a PEM file, or DER.
fn certificate(path: &Path) -> Result<Certificate, String> {
    use base64::Engine as _;
    let bytes = read_limited(path)?;
    let der = match std::str::from_utf8(&bytes).ok().filter(|t| t.contains("-----BEGIN CERTIFICATE-----")) {
        Some(text) => {
            let body: String = text
                .split("-----BEGIN CERTIFICATE-----")
                .nth(1)
                .and_then(|r| r.split("-----END CERTIFICATE-----").next())
                .unwrap_or_default()
                .chars()
                .filter(|c| !c.is_ascii_whitespace())
                .collect();
            base64::engine::general_purpose::STANDARD.decode(body.as_bytes()).map_err(|e| format!("the PEM certificate is not valid Base64: {e}"))?
        }
        None => bytes,
    };
    Certificate::from_der(&der)
}

/// The values of a distinguished name written the way a KDM does (`CN=a,O=b`, `\,` escaping a
/// comma), lower-cased and sorted: the same name in another attribute order compares equal.
pub(crate) fn name_values(dn: &str) -> Vec<String> {
    let mut parts: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut escaped = false;
    for c in dn.chars() {
        match (escaped, c) {
            (true, c) => {
                cur.push(c);
                escaped = false;
            }
            (false, '\\') => escaped = true,
            (false, ',') => parts.push(std::mem::take(&mut cur)),
            (false, c) => cur.push(c),
        }
    }
    parts.push(cur);
    let mut values: Vec<String> =
        parts.iter().map(|p| p.split_once('=').map_or(p.as_str(), |(_, v)| v).trim().to_lowercase()).filter(|v| !v.is_empty()).collect();
    values.sort();
    values
}

/// Why the KDM's recipient is not `cert`; `None` when it is (issuer name and serial number).
fn recipient_problem(r: &Recipient, cert: &Certificate) -> Option<String> {
    let Some(serial) = r.serial_number.as_deref() else { return Some("the KDM names no recipient serial number".into()) };
    if serial.trim() != cert.serial_decimal() {
        return Some(format!("the KDM is for serial number {}, the certificate has {}", serial.trim(), cert.serial_decimal()));
    }
    let Some(issuer) = r.issuer_name.as_deref() else { return Some("the KDM names no recipient issuer".into()) };
    let mut have: Vec<String> = cert.issuer_attributes.iter().map(|(_, v)| v.trim().to_lowercase()).collect();
    have.sort();
    (name_values(issuer) != have).then(|| format!("the KDM is for issuer {issuer:?}, the certificate was issued by another name"))
}

fn at_kdm(d: &Doc) -> Location {
    Location::file(d.name.clone())
}

fn evidence(d: &Doc, at: DateTime<Utc>) -> String {
    format!("KDM {} (SHA-256 {}), checked at {}", d.name, d.sha256, at.format("%Y-%m-%dT%H:%M:%SZ"))
}

/// Checks every KDM of the request. `None` when the run was cancelled.
pub(crate) fn check(
    cpls: &[(String, Composition)],
    kdms: &[PathBuf],
    recipient: Option<&Path>,
    limits: cfa4_dcp::Limits,
    at: DateTime<Utc>,
    control: &ValidationControl,
) -> Option<Vec<Outcome>> {
    if kdms.is_empty() {
        let skipped = |rule: &'static str| (rule, (vec![Finding::new(rule, Status::Skipped, "no KDM was given")], String::new()));
        return Some(RULES.iter().map(|r| skipped(r)).collect());
    }
    let target = recipient.map(certificate);
    let mut out: [Vec<Finding>; 7] = Default::default();
    for (i, path) in kdms.iter().enumerate() {
        if control.is_cancelled() {
            return None;
        }
        control.report("kdm", i as u64, kdms.len() as u64);
        let d = load(path, limits, at);
        let ev = evidence(&d, at);
        let kdm = match &d.kdm {
            Err(e) => {
                out[0].push(Finding::new(KDM_DOCUMENT, Status::Fail, format!("the KDM {e}")).at(at_kdm(&d)).evidence(ev));
                for (n, rule) in RULES.iter().enumerate().skip(1) {
                    out[n].push(Finding::new(rule, Status::Unchecked, "the KDM was not read (see DCP.KDM.001)").at(at_kdm(&d)));
                }
                continue;
            }
            Ok(k) => k,
        };
        // 001: the parts a validator needs are there
        let mut missing: Vec<&str> = Vec::new();
        if kdm.cpl_id.is_none() {
            missing.push("a CompositionPlaylistId");
        }
        if kdm.window().is_none() {
            missing.push("a readable validity window (ContentKeysNotValidBefore and ContentKeysNotValidAfter)");
        }
        if kdm.keys.is_empty() {
            missing.push("a KeyIdList with key ids");
        }
        if kdm.encrypted_key_blocks == 0 {
            missing.push("an EncryptedKey block");
        }
        if !missing.is_empty() {
            out[0].push(Finding::new(KDM_DOCUMENT, Status::Fail, format!("the KDM lacks {}", missing.join(", "))).at(at_kdm(&d)).evidence(ev.clone()));
        }
        // 002: the signature
        let sig = match &kdm.signature {
            Signature::Valid { .. } => None,
            Signature::Untrusted { problem, .. } => {
                Some((Status::Warning, format!("the KDM signature is intact, but who signed it is not established: {problem}")))
            }
            Signature::Missing => Some((Status::Fail, "the KDM is not signed".to_string())),
            Signature::Invalid(why) => Some((Status::Fail, format!("the KDM signature does not check out: {why}"))),
        };
        if let Some((status, message)) = sig {
            out[1].push(Finding::new(KDM_SIGNATURE, status, message).at(at_kdm(&d)).evidence(ev.clone()));
        }
        // 003: the validity window
        match kdm.window() {
            None => out[2].push(Finding::new(KDM_WINDOW, Status::Unchecked, "the validity window is missing or unreadable (see DCP.KDM.001)").at(at_kdm(&d))),
            Some((from, _)) if at < from => out[2].push(
                Finding::new(KDM_WINDOW, Status::Warning, format!("the KDM is not valid yet: its keys work from {}", from.format("%Y-%m-%dT%H:%M:%SZ")))
                    .at(at_kdm(&d))
                    .evidence(ev.clone()),
            ),
            Some((_, to)) if at > to => out[2].push(
                Finding::new(KDM_WINDOW, Status::Warning, format!("the KDM has expired: its keys worked until {}", to.format("%Y-%m-%dT%H:%M:%SZ")))
                    .at(at_kdm(&d))
                    .evidence(ev.clone()),
            ),
            Some(_) => {}
        }
        // 004: the composition
        let mut cpl: Option<&(String, Composition)> = None;
        match kdm.cpl_id {
            None => out[3].push(Finding::new(KDM_COMPOSITION, Status::Unchecked, "the KDM names no composition (see DCP.KDM.001)").at(at_kdm(&d))),
            Some(_) if cpls.is_empty() => out[3].push(Finding::new(KDM_COMPOSITION, Status::Unchecked, "no composition playlist was read").at(at_kdm(&d))),
            Some(id) => match cpls.iter().find(|(_, c)| c.id == Some(id)) {
                Some(c) => cpl = Some(c),
                None => out[3].push(
                    Finding::new(KDM_COMPOSITION, Status::Fail, format!("the KDM is for composition {id}, which is not in the package"))
                        .at(at_kdm(&d))
                        .evidence(ev.clone()),
                ),
            },
        }
        // 005 and 007: the keys against the composition's encrypted assets
        match cpl {
            None => {
                for n in [4, 6] {
                    out[n].push(Finding::new(RULES[n], Status::Unchecked, "the composition of the KDM is not in the package (see DCP.KDM.004)").at(at_kdm(&d)));
                }
            }
            Some((path, c)) => {
                let kdm_keys: BTreeSet<Uuid> = kdm.keys.iter().map(|k| k.key_id).collect();
                let mut cpl_keys: BTreeSet<Uuid> = BTreeSet::new();
                for (r, reel) in c.reels.iter().enumerate() {
                    for a in &reel.assets {
                        let Some(key) = a.key_id else { continue };
                        cpl_keys.insert(key);
                        if !kdm_keys.contains(&key) {
                            out[4].push(
                                Finding::new(KDM_KEYS, Status::Fail, format!("the KDM has no key {key} for an encrypted {:?} of the composition", a.kind))
                                    .at(location(path, asset_element(r, a), Some(a.pos), c.id))
                                    .evidence(ev.clone()),
                            );
                        }
                    }
                }
                if cpl_keys.is_empty() {
                    out[4].push(Finding::new(KDM_KEYS, Status::NotApplicable, "the composition has no encrypted track file").at(at_kdm(&d)));
                }
                for key in kdm_keys.difference(&cpl_keys) {
                    out[6].push(
                        Finding::new(KDM_UNUSED_KEYS, Status::Pass, format!("the KDM carries key {key}, which no track file of the composition uses"))
                            .at(at_kdm(&d)),
                    );
                }
            }
        }
        // 006: the recipient
        match (&target, &kdm.recipient) {
            (None, _) => out[5].push(Finding::new(KDM_RECIPIENT, Status::Skipped, "no target device certificate was given").at(at_kdm(&d))),
            (Some(Err(e)), _) => {
                out[5].push(Finding::new(KDM_RECIPIENT, Status::Unchecked, format!("the target certificate cannot be read: {e}")).at(at_kdm(&d)))
            }
            (Some(Ok(_)), None) => out[5].push(Finding::new(KDM_RECIPIENT, Status::Warning, "the KDM names no recipient").at(at_kdm(&d)).evidence(ev.clone())),
            (Some(Ok(cert)), Some(r)) => {
                if let Some(problem) = recipient_problem(r, cert) {
                    out[5].push(Finding::new(KDM_RECIPIENT, Status::Warning, problem).at(at_kdm(&d)).evidence(ev.clone()));
                }
            }
        }
    }
    let n = kdms.len();
    let msgs = [
        format!("{n} KDMs are well-formed"),
        format!("{n} KDM signatures verify"),
        format!("{n} KDMs are valid at the time of the check ({})", at.format("%Y-%m-%dT%H:%M:%SZ")),
        format!("{n} KDMs are for a composition of the package"),
        format!("{n} KDMs have every key their composition needs"),
        format!("{n} KDMs are for the target certificate"),
        format!("{n} KDMs have no unused key"),
    ];
    Some(RULES.iter().zip(out).zip(msgs).map(|((rule, findings), msg)| (*rule, (findings, msg))).collect())
}
