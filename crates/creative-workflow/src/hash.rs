//! Content hashes for versioned creative objects. No floats.

use sha2::{Digest, Sha256};

use crate::ids::is_hash;

/// Lower-case hex SHA-256 of `bytes`.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut s = String::with_capacity(64);
    for b in digest {
        s.push(char::from_digit(u32::from(b >> 4), 16).unwrap_or('0'));
        s.push(char::from_digit(u32::from(b & 15), 16).unwrap_or('0'));
    }
    s
}

/// Hash of a UTF-8 payload.
pub fn hash_text(text: &str) -> String {
    sha256_hex(text.as_bytes())
}

/// True when `hash` is a well-formed digest of `text`.
pub fn matches_text(hash: &str, text: &str) -> bool {
    is_hash(hash) && hash_text(text) == hash
}
