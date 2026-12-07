//! Content hash and canonical text rules.
//!
//! The canonical text of a block is the plain text the reader sees: inline markup removed, a soft line
//! break is a space, a hard line break is `\n`. Unicode normalisation is **not** applied yet
//! (decision for F2, where anchors need it).

use sha2::{Digest, Sha256};

/// `\r\n` and lone `\r` become `\n`. The hash and every offset are taken over this form.
pub fn normalize_newlines(s: &str) -> String {
    s.replace("\r\n", "\n").replace('\r', "\n")
}

/// Lower-case hex SHA-256 of the newline-normalised content.
pub fn content_sha256(content: &str) -> String {
    let normalized = normalize_newlines(content);
    let digest = Sha256::digest(normalized.as_bytes());
    let mut out = String::with_capacity(64);
    for b in digest {
        out.push_str(&format!("{b:02x}"));
    }
    out
}
