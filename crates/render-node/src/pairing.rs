//! The pairing code and the proofs made with it (D-19).
//!
//! A node shows a one-time pairing code (80 random bits, so 16 characters). The first connection proves
//! it knows the code with an HMAC over the node's certificate fingerprint and both nonces; the node
//! proves it back, so the editor knows it talks to the node that showed the code, and the editor pins
//! the node's certificate fingerprint. Later connections use the long-term token the node handed out
//! over the protected channel. The code is single use, expires, and a few wrong tries burn it.

use hmac::{Hmac, KeyInit, Mac};
use sha2::{Digest, Sha256};
use std::time::{Duration, Instant};

type HmacSha256 = Hmac<Sha256>;

/// Crockford base32 without I, L, O, U: no look-alike characters.
const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
pub const CODE_CHARS: usize = 16;
/// Wrong tries before a code is burned.
pub const MAX_FAILURES: u32 = 5;
pub const CODE_LIFETIME: Duration = Duration::from_secs(600);

/// A fresh pairing code as `XXXX-XXXX-XXXX-XXXX`.
pub fn new_code() -> Result<String, String> {
    let mut bytes = [0_u8; CODE_CHARS];
    getrandom::fill(&mut bytes).map_err(|e| e.to_string())?;
    let mut out = String::with_capacity(CODE_CHARS + 3);
    for (i, b) in bytes.iter().enumerate() {
        if i > 0 && i % 4 == 0 {
            out.push('-');
        }
        out.push(char::from(ALPHABET[usize::from(*b & 31)]));
    }
    Ok(out)
}

/// The code as typed: upper case, dashes and spaces dropped. `None` if it is not a code.
pub fn normalise(typed: &str) -> Option<String> {
    let clean: String = typed.chars().filter(|c| *c != '-' && !c.is_whitespace()).map(|c| c.to_ascii_uppercase()).collect();
    (clean.len() == CODE_CHARS && clean.bytes().all(|b| ALPHABET.contains(&b))).then_some(clean)
}

pub fn random_hex(bytes: usize) -> Result<String, String> {
    let mut buf = vec![0_u8; bytes.min(64)];
    getrandom::fill(&mut buf).map_err(|e| e.to_string())?;
    Ok(buf.iter().map(|b| format!("{b:02x}")).collect())
}

pub fn fingerprint(cert_der: &[u8]) -> String {
    Sha256::digest(cert_der).iter().map(|b| format!("{b:02x}")).collect()
}

/// `purpose` keeps a proof for one step from being used in another ("pair", "pair-node", "auth", "auth-node").
pub fn proof(secret: &[u8], purpose: &str, fingerprint: &str, server_nonce: &str, client_nonce: &str) -> String {
    let mut mac = match HmacSha256::new_from_slice(secret) {
        Ok(mac) => mac,
        Err(_) => return String::new(),
    };
    for part in [purpose, fingerprint, server_nonce, client_nonce] {
        mac.update(&u32::try_from(part.len()).unwrap_or(u32::MAX).to_be_bytes());
        mac.update(part.as_bytes());
    }
    mac.finalize().into_bytes().iter().map(|b| format!("{b:02x}")).collect()
}

/// Constant-time comparison of two proofs.
pub fn same(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() || a.is_empty() {
        return false;
    }
    a.iter().zip(b).fold(0_u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// The one open pairing offer of a node.
pub struct Offer {
    code: String,
    made: Instant,
    failures: u32,
}

impl Offer {
    pub fn new() -> Result<Self, String> {
        Ok(Self { code: new_code()?, made: Instant::now(), failures: 0 })
    }

    /// The code to show the user.
    pub fn code(&self) -> &str {
        &self.code
    }

    pub fn usable(&self) -> bool {
        self.failures < MAX_FAILURES && self.made.elapsed() < CODE_LIFETIME
    }

    pub fn note_failure(&mut self) {
        self.failures = self.failures.saturating_add(1);
    }

    /// The secret the proofs are keyed with (the normalised code).
    pub fn secret(&self) -> Vec<u8> {
        normalise(&self.code).unwrap_or_default().into_bytes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_code_has_the_shape_and_differs_each_time() {
        let a = new_code().unwrap();
        let b = new_code().unwrap();
        assert_eq!(a.len(), CODE_CHARS + 3);
        assert_ne!(a, b);
        assert_eq!(normalise(&a).unwrap().len(), CODE_CHARS);
        assert_eq!(normalise(&a.to_lowercase()), normalise(&a));
    }

    #[test]
    fn a_typed_code_must_be_a_code() {
        assert!(normalise("1234").is_none());
        assert!(normalise("IIII-IIII-IIII-IIII").is_none());
        assert!(normalise("0000-0000-0000-0000").is_some());
    }

    #[test]
    fn proofs_depend_on_every_input() {
        let base = proof(b"k", "pair", "fp", "s", "c");
        assert!(same(&base, &proof(b"k", "pair", "fp", "s", "c")));
        for other in [
            proof(b"k2", "pair", "fp", "s", "c"),
            proof(b"k", "auth", "fp", "s", "c"),
            proof(b"k", "pair", "fp2", "s", "c"),
            proof(b"k", "pair", "fp", "s2", "c"),
            proof(b"k", "pair", "fp", "s", "c2"),
            proof(b"k", "pair", "fp", "sc", ""),
        ] {
            assert!(!same(&base, &other));
        }
        assert!(!same("", ""));
    }

    #[test]
    fn a_code_burns_after_a_few_failures() {
        let mut offer = Offer::new().unwrap();
        for _ in 0..MAX_FAILURES {
            assert!(offer.usable());
            offer.note_failure();
        }
        assert!(!offer.usable());
    }
}
