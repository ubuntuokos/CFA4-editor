//! Checks of a KDM against SMPTE ST 430-1:2023 and ST 430-3 (CFA4-ST430-001, the `DCP.KDM.*` rules):
//! key types, forensic marking flags, the digest method, the `ContentAuthenticator` against the
//! CPL signer chain, and the decrypted key blocks against the public part.
//!
//! The functions return findings; they never refuse a KDM. The public checks need only the XML
//! ([`crate::kdm_form::read_kdm_info`]); [`check_payload`] also needs the opened keys.

use crate::Uuid;
use crate::kdm::KdmKey;
use crate::kdm_form::KdmInfo;

pub const KDM_TYPE: &str = "DCP.KDM.TYPE";
pub const KDM_FM: &str = "DCP.KDM.FM";
pub const KDM_CA: &str = "DCP.KDM.CA";
pub const KDM_PAYLOAD: &str = "DCP.KDM.PAYLOAD";

/// The SHA-1 digest method ST 430-3 names for the RSA-OAEP key wrapping.
const SHA1_DIGEST: &str = "http://www.w3.org/2000/09/xmldsig#sha1";
const SMPTE_FM: &str = "http://www.smpte-ra.org/430-1/2006/KDM#mrkflg-";
const SMPTE_FM_2017: &str = "http://www.smpte-ra.org/430-1/2017/KDM#mrkflg-";
const SMPTE_FM_2019: &str = "http://www.smpte-ra.org/430-1/2019/KDM#mrkflg-";
const DCI_AUDIO_ABOVE: &str = "http://www.dcimovies.com/430-1/2006/KDM#mrkflg-audio-disable-above-channel-";
const MIC_SCOPE: &str = "http://www.smpte-ra.org/430-1/2017/KDM#mic-key-type-";
const KNOWN_KEY_TYPES: [&str; 9] = ["MDIK", "MDAK", "MDSK", "FMIK", "FMAK", "MDX1", "MDX2", "MDMK", "MDEK"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    Info,
    Warning,
    Fail,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KdmFinding {
    pub rule: &'static str,
    pub severity: Severity,
    pub message: String,
}

fn finding(rule: &'static str, severity: Severity, message: impl Into<String>) -> KdmFinding {
    KdmFinding { rule, severity, message: message.into() }
}

/// What a forensic marking flag URI means.
enum Flag {
    PictureDisable,
    AudioDisable,
    /// `mdx1` or `mdx2` with the key id text.
    Aux(&'static str, String),
    EnhancedAudio,
    DciAudioAbove,
    Unknown,
}

fn flag(uri: &str) -> Flag {
    if let Some(rest) = uri.strip_prefix(SMPTE_FM) {
        return match rest {
            "picture-disable" => Flag::PictureDisable,
            "audio-disable" => Flag::AudioDisable,
            _ => Flag::Unknown,
        };
    }
    if let Some(rest) = uri.strip_prefix(SMPTE_FM_2017) {
        for (tag, name) in [("mdx1-", "MDX1"), ("mdx2-", "MDX2")] {
            if let Some(id) = rest.strip_prefix(tag).and_then(|r| r.strip_suffix("-disable")) {
                return Flag::Aux(name, id.to_string());
            }
        }
        return Flag::Unknown;
    }
    if uri.strip_prefix(SMPTE_FM_2019) == Some("enh-audio-disable") {
        return Flag::EnhancedAudio;
    }
    match uri.strip_prefix(DCI_AUDIO_ABOVE) {
        Some(n) if !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()) => Flag::DciAudioAbove,
        _ => Flag::Unknown,
    }
}

/// `DCP.KDM.TYPE`, `DCP.KDM.FM` and the `DigestMethod` of `DCP.KDM.PAYLOAD`, from the public part.
pub fn check_public(info: &KdmInfo) -> Vec<KdmFinding> {
    let mut out = Vec::new();
    // key types
    for k in &info.typed_keys {
        let four_ascii = k.key_type.len() == 4 && k.key_type.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit());
        if !four_ascii {
            out.push(finding(KDM_TYPE, Severity::Fail, format!("KeyType {:?} is not four ASCII letters or digits", k.key_type)));
        } else if !KNOWN_KEY_TYPES.contains(&k.key_type.as_str()) {
            out.push(finding(KDM_TYPE, Severity::Info, format!("KeyType {} is not one this tool knows", k.key_type)));
        }
        if k.key_type == "MDMK" {
            let target = k.scope.as_deref().and_then(|s| s.strip_prefix(MIC_SCOPE)).and_then(Uuid::parse_lenient);
            match target {
                None => out.push(finding(KDM_TYPE, Severity::Fail, "an MDMK key has no valid mic-key-type scope naming the key it protects")),
                Some(t) if !info.typed_keys.iter().any(|o| o.key_id == Some(t) && o.key_type != "MDMK") => {
                    out.push(finding(KDM_TYPE, Severity::Fail, format!("the MDMK scope names {t}, which is not another key of this KDM")));
                }
                Some(_) => {}
            }
        }
    }
    // forensic marking flags
    for (i, uri) in info.forensic_flags.iter().enumerate() {
        if info.forensic_flags[..i].contains(uri) {
            out.push(finding(KDM_FM, Severity::Fail, format!("the forensic marking flag {uri} is listed twice")));
        }
        match flag(uri) {
            Flag::Unknown => out.push(finding(KDM_FM, Severity::Info, format!("unknown forensic marking flag {uri}"))),
            Flag::PictureDisable | Flag::AudioDisable | Flag::DciAudioAbove => {}
            Flag::Aux(kind, id) => {
                let found = Uuid::parse_lenient(&id).is_some_and(|u| info.typed_keys.iter().any(|k| k.key_type == kind && k.key_id == Some(u)));
                if !found {
                    out.push(finding(KDM_FM, Severity::Fail, format!("{uri} names no {kind} key of this KDM")));
                }
            }
            Flag::EnhancedAudio => {
                if !info.typed_keys.iter().any(|k| k.key_type == "MDEK") {
                    out.push(finding(KDM_FM, Severity::Fail, format!("{uri} needs an MDEK key in this KDM")));
                }
            }
        }
    }
    // ST 430-3: the OAEP digest is SHA-1 and must be named
    for (i, d) in info.digest_methods.iter().enumerate() {
        match d.as_deref() {
            None => out.push(finding(KDM_PAYLOAD, Severity::Fail, format!("EncryptedKey {} has no DigestMethod", i + 1))),
            Some(SHA1_DIGEST) => {}
            Some(other) => out.push(finding(KDM_PAYLOAD, Severity::Fail, format!("EncryptedKey {} uses the digest {other}, ST 430-3 requires SHA-1", i + 1))),
        }
    }
    out
}

/// `DCP.KDM.CA`: the `ContentAuthenticator` against the thumbprints of the CPL signer's chain
/// (ST 430-1 6.3.5: any certificate of the chain matches; none: a media block may refuse the KDM).
pub fn check_content_authenticator(info: &KdmInfo, cpl_chain: &[[u8; 20]]) -> Vec<KdmFinding> {
    let Some(ca) = &info.content_authenticator else { return Vec::new() };
    let Some(want) = crate::decode_sha1(ca) else {
        return vec![finding(KDM_CA, Severity::Fail, "the ContentAuthenticator is not a Base-64 SHA-1 thumbprint")];
    };
    if cpl_chain.contains(&want) {
        Vec::new()
    } else {
        vec![finding(
            KDM_CA,
            Severity::Warning,
            "the ContentAuthenticator matches no certificate of the CPL signer chain; a media block may refuse the composition",
        )]
    }
}

/// `DCP.KDM.PAYLOAD`: the opened key blocks against the public part. The checks of ST 430-1 7.2.3
/// are informative, so the findings are warnings except for a malformed date.
pub fn check_payload(info: &KdmInfo, keys: &[KdmKey]) -> Vec<KdmFinding> {
    let mut out = Vec::new();
    for k in keys {
        let date_ok = |d: &str| d.len() == 25 && d.ends_with("+00:00") && chrono::DateTime::parse_from_rfc3339(d).is_ok();
        if !date_ok(&k.not_before) || !date_ok(&k.not_after) {
            out.push(finding(KDM_PAYLOAD, Severity::Fail, format!("key {}: the validity dates are not 25-character UTC date-times (+00:00)", k.key_id)));
        }
        if info.cpl_id.is_some_and(|c| c != k.cpl_id) {
            out.push(finding(KDM_PAYLOAD, Severity::Warning, format!("key {} names another composition than the KDM", k.key_id)));
        }
        match info.typed_keys.iter().find(|t| t.key_id == Some(k.key_id)) {
            None => out.push(finding(KDM_PAYLOAD, Severity::Warning, format!("key {} is not in the KeyIdList", k.key_id))),
            Some(t) if t.key_type != k.key_type => {
                out.push(finding(
                    KDM_PAYLOAD,
                    Severity::Warning,
                    format!("key {}: the KeyIdList says {}, the encrypted block {}", k.key_id, t.key_type, k.key_type),
                ));
            }
            Some(_) => {}
        }
    }
    for t in &info.typed_keys {
        if t.key_id.is_some_and(|id| !keys.iter().any(|k| k.key_id == id)) {
            out.push(finding(KDM_PAYLOAD, Severity::Warning, format!("the KeyIdList names a {} key that no encrypted block carries", t.key_type)));
        }
    }
    out
}

#[cfg(test)]
mod tests;
