//! The public part of a Key Delivery Message (SMPTE ST 430-1), read without any key.
//!
//! [`crate::kdm::open_kdm`] decrypts the content keys and so needs the recipient's private key.
//! A validator does not: what it checks (the composition the KDM is for, the key ids it carries,
//! the validity window, the recipient, the XML signature) is all in `AuthenticatedPublic` and in
//! the signature, in the clear. [`read_public`] reads exactly that. It never touches
//! `AuthenticatedPrivate` beyond counting its `EncryptedKey` elements, so no key material can
//! reach its result, a log line or an error message (DCP-F15, plan chapter 20).
//!
//! The signature check is the one of [`crate::kdm`]: both authenticated parts must be covered
//! ([`Signature`]). Its result is reported, not enforced.

use chrono::{DateTime, Utc};
use roxmltree::Node;

use crate::kdm::{KdmError, Signature};
use crate::{Limits, Uuid};

/// Largest KDM read (a KDM with hundreds of keys stays far below).
const MAX_KDM: u64 = 4 << 20;

/// One key a KDM carries, named by its id and type; never the key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyRef {
    pub key_id: Uuid,
    /// Four-character key type: `MDIK`, `MDAK`, `MDSK`, `MDMK`, `FMIK`, `FMAK`.
    pub key_type: String,
}

/// The certificate a KDM is made for, as `Recipient` names it (ST 430-1 Table 3).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Recipient {
    pub issuer_name: Option<String>,
    pub serial_number: Option<String>,
    pub subject_name: Option<String>,
}

/// The public part of a KDM.
#[derive(Clone, Debug)]
pub struct KdmPublic {
    pub message_id: Option<Uuid>,
    pub annotation: Option<String>,
    pub content_title: Option<String>,
    /// The composition the KDM is for.
    pub cpl_id: Option<Uuid>,
    /// `ContentKeysNotValidBefore` / `ContentKeysNotValidAfter`, as written.
    pub not_before: Option<String>,
    pub not_after: Option<String>,
    /// The `KeyIdList` of the KDM.
    pub keys: Vec<KeyRef>,
    pub recipient: Option<Recipient>,
    /// How many `EncryptedKey` blocks the private part holds (their content is not read).
    pub encrypted_key_blocks: usize,
    pub signature: Signature,
}

impl KdmPublic {
    /// The validity window as instants, when both ends are present and well-formed.
    pub fn window(&self) -> Option<(DateTime<Utc>, DateTime<Utc>)> {
        Some((time(self.not_before.as_deref()?)?, time(self.not_after.as_deref()?)?))
    }
}

/// Reads the public part of KDM `xml` and checks its signature at `now`. No key is needed.
pub fn read_public(xml: &str, limits: Limits, now: DateTime<Utc>) -> Result<KdmPublic, KdmError> {
    let limits = Limits { max_bytes: limits.max_bytes.min(MAX_KDM), max_nodes: limits.max_nodes.min(200_000) };
    let doc = crate::xml::parse(xml, limits)?;
    let root = doc.root_element();
    if root.tag_name().name() != "DCinemaSecurityMessage" {
        return Err(KdmError::NotKdm(format!("root element {}", root.tag_name().name())));
    }
    let public = child(root, "AuthenticatedPublic").ok_or_else(|| KdmError::NotKdm("no AuthenticatedPublic".into()))?;
    let private = child(root, "AuthenticatedPrivate").ok_or_else(|| KdmError::NotKdm("no AuthenticatedPrivate".into()))?;
    let ext = descendants(public, "KDMRequiredExtensions").next().ok_or_else(|| KdmError::NotKdm("no KDMRequiredExtensions".into()))?;
    let keys = descendants(ext, "TypedKeyId")
        .filter_map(|t| {
            let key_id = text(child(t, "KeyId")).and_then(|v| Uuid::parse_lenient(&v))?;
            Some(KeyRef { key_id, key_type: text(child(t, "KeyType")).unwrap_or_default() })
        })
        .collect();
    let recipient = child(ext, "Recipient").map(|r| Recipient {
        issuer_name: text(descendants(r, "X509IssuerName").next()),
        serial_number: text(descendants(r, "X509SerialNumber").next()),
        subject_name: text(child(r, "X509SubjectName")),
    });
    Ok(KdmPublic {
        message_id: text(child(public, "MessageId")).and_then(|t| Uuid::parse_lenient(&t)),
        annotation: text(child(public, "AnnotationText")),
        content_title: text(child(ext, "ContentTitleText")),
        cpl_id: text(child(ext, "CompositionPlaylistId")).and_then(|t| Uuid::parse_lenient(&t)),
        not_before: text(child(ext, "ContentKeysNotValidBefore")),
        not_after: text(child(ext, "ContentKeysNotValidAfter")),
        keys,
        recipient,
        encrypted_key_blocks: descendants(private, "EncryptedKey").count(),
        signature: signature(&doc, root, public, private, now),
    })
}

/// The signature of the KDM: both authenticated parts must be among its references (ST 430-1 8).
fn signature(doc: &roxmltree::Document<'_>, root: Node<'_, '_>, public: Node<'_, '_>, private: Node<'_, '_>, now: DateTime<Utc>) -> Signature {
    let Some(sig) = root.children().find(|c| c.is_element() && c.tag_name().name() == "Signature" && c.tag_name().namespace() == Some(crate::xmldsig::DSIG_NS))
    else {
        return Signature::Missing;
    };
    let serial = descendants(public, "Signer").next().and_then(|s| text(descendants(s, "X509SerialNumber").next()));
    match crate::xmldsig::verify(doc, sig, serial.as_deref(), now) {
        Ok(v) => {
            for part in [public, private] {
                let id = part.attribute("Id").unwrap_or_default();
                if id.is_empty() || !v.references.iter().any(|r| r == id) {
                    return Signature::Invalid(format!("the signature does not cover {}", part.tag_name().name()));
                }
            }
            let chain = v.chain.iter().map(crate::xmldsig::name).collect();
            match v.chain_problem {
                None => Signature::Valid { chain },
                Some(problem) => Signature::Untrusted { chain, problem },
            }
        }
        Err(e) => Signature::Invalid(e),
    }
}

fn child<'a, 'i>(n: Node<'a, 'i>, name: &str) -> Option<Node<'a, 'i>> {
    n.children().find(|c| c.is_element() && c.tag_name().name() == name)
}

fn descendants<'a, 'i>(n: Node<'a, 'i>, name: &'a str) -> impl Iterator<Item = Node<'a, 'i>> + 'a {
    n.descendants().filter(move |c| c.is_element() && c.tag_name().name() == name)
}

fn text(n: Option<Node<'_, '_>>) -> Option<String> {
    n.and_then(|n| n.text()).map(|t| t.trim().to_string()).filter(|t| !t.is_empty())
}

fn time(s: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(s.trim()).ok().map(|t| t.with_timezone(&Utc))
}

#[cfg(test)]
mod tests;
