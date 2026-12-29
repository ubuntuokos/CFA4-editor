//! The form of a KDM, read from its public part alone (ISDCF Doc 5, section 1): which of the five
//! formulations it is, which forensic marking flags it carries and when it was issued. Nothing is
//! decrypted, so it works for a KDM made for someone else's certificate, and it is the base of the
//! "Authoritative KDM" choice (Doc 5 section 4).

use chrono::{DateTime, Utc};
use roxmltree::Node;

use crate::{Limits, Uuid};

/// The thumbprint of the DCI "assume trust" entry: the Base-64 SHA-1 digest of zero bytes.
pub const ASSUME_TRUST: &str = "2jmj7l5rSw0yVb/vlWAYkK/YBwk=";
/// Largest KDM read.
const MAX_KDM: u64 = 4 << 20;

/// The five formulations of an ST 430-1 KDM (Doc 5, section 1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KdmForm {
    /// No `ContentAuthenticator`, the DeviceList names only the recipient (deprecated, Interop only).
    Transitional1,
    /// No `ContentAuthenticator`, the DeviceList holds only the DCI assume-trust thumbprint.
    ModifiedTransitional1,
    /// No `ContentAuthenticator`, two or more device thumbprints.
    MultipleModifiedTransitional1,
    /// `ContentAuthenticator` and only the assume-trust thumbprint: one remote or projector SPB.
    DciAny,
    /// `ContentAuthenticator` and one or more device thumbprints.
    DciSpecific,
}

impl KdmForm {
    /// The DCI forms carry a `ContentAuthenticator`, so a player checks the DCP strictly: SMPTE only.
    pub fn is_dci(self) -> bool {
        matches!(self, KdmForm::DciAny | KdmForm::DciSpecific)
    }

    /// Whether the form works with an Interop composition (Doc 5 1 a-c).
    pub fn allows_interop(self) -> bool {
        !self.is_dci()
    }

    /// The forms that name several devices, and so the only ones for several remote or projector
    /// SPBs; `DciAny` and `ModifiedTransitional1` do not allow playback there.
    pub fn allows_multiple_spb(self) -> bool {
        matches!(self, KdmForm::MultipleModifiedTransitional1 | KdmForm::DciSpecific)
    }

    /// Deprecated by Doc 5 (it does not work on most DCI-compliant systems).
    pub fn is_deprecated(self) -> bool {
        self == KdmForm::Transitional1
    }
}

/// What the public part of a KDM says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KdmInfo {
    pub message_id: Option<Uuid>,
    pub cpl_id: Option<Uuid>,
    pub issue_date: Option<DateTime<Utc>>,
    pub not_before: Option<DateTime<Utc>>,
    pub not_after: Option<DateTime<Utc>>,
    pub form: KdmForm,
    /// The DeviceList thumbprints, in file order.
    pub devices: Vec<String>,
    /// The `ContentAuthenticator` thumbprint, when present.
    pub content_authenticator: Option<String>,
    /// The `ForensicMarkFlag` URIs, in file order.
    pub forensic_flags: Vec<String>,
    /// The `TypedKeyId` entries of the `KeyIdList`: key type, its `scope` attribute and key id text.
    pub typed_keys: Vec<TypedKey>,
    /// The `DigestMethod` `Algorithm` of every `EncryptedKey` (`None` when it has none).
    pub digest_methods: Vec<Option<String>>,
    /// `TKR`: the KDM names `x-TKR` as the issuer language (ISDCF Doc 8, informative).
    pub theater_key_retrieval: bool,
}

/// One `TypedKeyId` of the KDM's `KeyIdList` (ST 430-1 6.3.9).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TypedKey {
    pub key_type: String,
    pub scope: Option<String>,
    pub key_id: Option<Uuid>,
}

/// Why a KDM could not be read.
#[derive(Debug, thiserror::Error)]
pub enum KdmFormError {
    #[error("not a KDM: {0}")]
    NotKdm(String),
    #[error("{0}")]
    Invalid(String),
}

fn child<'a, 'i>(n: Node<'a, 'i>, name: &str) -> Option<Node<'a, 'i>> {
    n.children().find(|c| c.is_element() && c.tag_name().name() == name)
}

fn text(n: Node<'_, '_>) -> Option<String> {
    n.text().map(|t| t.trim().to_string()).filter(|t| !t.is_empty())
}

fn date(n: Option<Node<'_, '_>>) -> Option<DateTime<Utc>> {
    n.and_then(text).and_then(|t| DateTime::parse_from_rfc3339(&t).ok()).map(|t| t.with_timezone(&Utc))
}

/// Classifies the devices and the authenticator into one of the five forms.
pub fn classify(devices: &[String], content_authenticator: bool) -> Result<KdmForm, KdmFormError> {
    if devices.is_empty() {
        return Err(KdmFormError::Invalid("the DeviceList names no device".into()));
    }
    let only_assume_trust = devices.iter().all(|d| d == ASSUME_TRUST);
    Ok(match (content_authenticator, only_assume_trust, devices.len()) {
        (true, true, _) => KdmForm::DciAny,
        (true, false, _) => KdmForm::DciSpecific,
        (false, true, _) => KdmForm::ModifiedTransitional1,
        (false, false, 1) => KdmForm::Transitional1,
        (false, false, _) => KdmForm::MultipleModifiedTransitional1,
    })
}

/// Reads the public part of the KDM `xml` (no key, no decryption).
pub fn read_kdm_info(xml: &str) -> Result<KdmInfo, KdmFormError> {
    let doc = crate::xml::parse(xml, Limits { max_bytes: MAX_KDM, max_nodes: 200_000 }).map_err(|e| KdmFormError::NotKdm(e.to_string()))?;
    let root = doc.root_element();
    if root.tag_name().name() != "DCinemaSecurityMessage" {
        return Err(KdmFormError::NotKdm(format!("root element {}", root.tag_name().name())));
    }
    let public = child(root, "AuthenticatedPublic").ok_or_else(|| KdmFormError::NotKdm("no AuthenticatedPublic".into()))?;
    let ext = public
        .descendants()
        .find(|n| n.is_element() && n.tag_name().name() == "KDMRequiredExtensions")
        .ok_or_else(|| KdmFormError::NotKdm("no KDMRequiredExtensions".into()))?;
    let devices: Vec<String> = child(ext, "AuthorizedDeviceInfo")
        .and_then(|a| child(a, "DeviceList"))
        .map(|l| l.children().filter(|c| c.is_element() && c.tag_name().name() == "CertificateThumbprint").filter_map(text).collect())
        .unwrap_or_default();
    let content_authenticator = child(ext, "ContentAuthenticator").and_then(text);
    let forensic_flags = child(ext, "ForensicMarkFlagList")
        .map(|l| l.children().filter(|c| c.is_element() && c.tag_name().name() == "ForensicMarkFlag").filter_map(text).collect())
        .unwrap_or_default();
    let typed_keys = child(ext, "KeyIdList")
        .map(|l| {
            l.children()
                .filter(|c| c.is_element() && c.tag_name().name() == "TypedKeyId")
                .map(|t| {
                    let kt = child(t, "KeyType");
                    TypedKey {
                        key_type: kt.and_then(text).unwrap_or_default(),
                        scope: kt.and_then(|k| k.attribute("scope")).map(str::to_string),
                        key_id: child(t, "KeyId").and_then(text).and_then(|t| Uuid::parse_lenient(&t)),
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    let digest_methods = root
        .descendants()
        .filter(|n| n.is_element() && n.tag_name().name() == "EncryptedKey")
        .map(|k| k.descendants().find(|n| n.is_element() && n.tag_name().name() == "DigestMethod").and_then(|d| d.attribute("Algorithm")).map(str::to_string))
        .collect();
    let form = classify(&devices, content_authenticator.is_some())?;
    let theater_key_retrieval = public.descendants().any(|n| n.is_element() && n.tag_name().name() == "Issuer" && n.attribute("language") == Some("x-TKR"));
    Ok(KdmInfo {
        message_id: child(public, "MessageId").and_then(text).and_then(|t| Uuid::parse_lenient(&t)),
        cpl_id: child(ext, "CompositionPlaylistId").and_then(text).and_then(|t| Uuid::parse_lenient(&t)),
        issue_date: date(child(public, "IssueDate")),
        not_before: date(child(ext, "ContentKeysNotValidBefore")),
        not_after: date(child(ext, "ContentKeysNotValidAfter")),
        form,
        devices,
        content_authenticator,
        forensic_flags,
        typed_keys,
        digest_methods,
        theater_key_retrieval,
    })
}

/// The pairing check of Doc 5 section 1 (a-c): an Interop composition with a DCI-form KDM is an error.
pub fn pairing_problem(form: KdmForm, interop_composition: bool) -> Option<&'static str> {
    (interop_composition && form.is_dci()).then_some("a DCI-form KDM (with ContentAuthenticator) is only for SMPTE ST 429-2 content, an Interop composition needs Modified Transitional 1 or Multiple Modified Transitional 1")
}

/// The outcome of picking the Authoritative KDM (Doc 5 section 4).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Authoritative {
    /// No KDM is valid now.
    None,
    /// This index is the one Authoritative KDM.
    One(usize),
    /// Several valid KDMs share the latest issue date: the behaviour is undefined (Doc 5 note).
    Tie(Vec<usize>),
}

/// Picks the Authoritative KDM for one CPL at `now` from the KDMs already known to pass the
/// section 3.1 checks (the caller decides that): among those whose key window holds `now`, the
/// latest `IssueDate`. A KDM without a readable issue date never wins over one that has it.
pub fn authoritative(kdms: &[KdmInfo], now: DateTime<Utc>) -> Authoritative {
    let in_window = |k: &KdmInfo| k.not_before.is_none_or(|b| b <= now) && k.not_after.is_none_or(|a| now <= a);
    let valid: Vec<usize> = (0..kdms.len()).filter(|&i| in_window(&kdms[i])).collect();
    let Some(latest) = valid.iter().map(|&i| kdms[i].issue_date).max() else {
        return Authoritative::None;
    };
    let best: Vec<usize> = valid.into_iter().filter(|&i| kdms[i].issue_date == latest).collect();
    match best.as_slice() {
        [one] => Authoritative::One(*one),
        _ => Authoritative::Tie(best),
    }
}

#[cfg(test)]
mod tests;
