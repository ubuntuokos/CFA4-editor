//! The content key of a `cenc` export (CFA4-NYILT-TITKOSITAS-001, E2a): the user's own key and
//! key id, or a fresh pair the program generates and writes to a key file the user keeps.
//!
//! A key file is two lines of text, `key=<32 hex digits>` and `kid=<32 hex digits>`; lines starting
//! with `#` and blank lines are ignored. The key is never written into the exported file, a log or
//! a project; it exists only in this file and in the user's hands. `Debug` hides it.

use std::fmt::Write as _;
use std::path::Path;

use zeroize::{Zeroize, Zeroizing};

use crate::{Error, Result};

/// A 16-byte AES-128 content key and its 16-byte key id.
#[derive(Clone, PartialEq, Eq)]
pub struct CencKey {
    pub key: [u8; 16],
    pub kid: [u8; 16],
}

impl std::fmt::Debug for CencKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("CencKey(<hidden>)")
    }
}

impl Drop for CencKey {
    fn drop(&mut self) {
        self.key.zeroize();
    }
}

fn bad(s: impl Into<String>) -> Error {
    Error::Unsupported(s.into())
}

fn hex16(s: &str, what: &str) -> Result<[u8; 16]> {
    let s = s.trim();
    if s.len() != 32 || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(bad(format!("{what}: 32 hexadecimal digits expected")));
    }
    let mut out = [0u8; 16];
    for (i, o) in out.iter_mut().enumerate() {
        let pair = s.get(2 * i..2 * i + 2).ok_or_else(|| bad(format!("{what}: too short")))?;
        *o = u8::from_str_radix(pair, 16).map_err(|_| bad(format!("{what}: not hexadecimal")))?;
    }
    Ok(out)
}

impl CencKey {
    /// A key and key id from the user's hexadecimal text (32 digits each). A key of only zeros is refused.
    pub fn from_hex(key: &str, kid: &str) -> Result<Self> {
        let k = Self { key: hex16(key, "key")?, kid: hex16(kid, "key id")? };
        if k.key == [0u8; 16] {
            return Err(bad("the key is all zeros"));
        }
        Ok(k)
    }

    /// A fresh random key and key id.
    pub fn generate() -> Result<Self> {
        let mut key = [0u8; 16];
        let mut kid = [0u8; 16];
        getrandom::fill(&mut key).map_err(|e| Error::Kdf(format!("no random numbers: {e}")))?;
        getrandom::fill(&mut kid).map_err(|e| Error::Kdf(format!("no random numbers: {e}")))?;
        Ok(Self { key, kid })
    }

    /// A random IV seed for the per-sample IVs of one file.
    pub fn random_iv_seed() -> Result<u64> {
        let mut b = [0u8; 8];
        getrandom::fill(&mut b).map_err(|e| Error::Kdf(format!("no random numbers: {e}")))?;
        Ok(u64::from_be_bytes(b))
    }

    /// The text of a key file.
    pub fn to_file_text(&self) -> Zeroizing<String> {
        let mut s = Zeroizing::new(String::from("# CFA4 content key (cenc). Keep it: without it the exported file cannot be played.\n"));
        s.push_str("key=");
        for b in self.key {
            let _ = write!(s, "{b:02x}");
        }
        s.push_str("\nkid=");
        for b in self.kid {
            let _ = write!(s, "{b:02x}");
        }
        s.push('\n');
        s
    }

    /// Parse the text of a key file.
    pub fn from_file_text(text: &str) -> Result<Self> {
        let (mut key, mut kid) = (None, None);
        for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
            let (name, value) = line.split_once('=').ok_or_else(|| bad("key file: a line without `=`"))?;
            match name.trim() {
                "key" if key.is_none() => key = Some(value.to_string()),
                "kid" if kid.is_none() => kid = Some(value.to_string()),
                other => return Err(bad(format!("key file: unexpected or repeated line `{other}`"))),
            }
        }
        let value = Zeroizing::new(key.ok_or_else(|| bad("key file: no `key=` line"))?);
        Self::from_hex(&value, &kid.ok_or_else(|| bad("key file: no `kid=` line"))?)
    }

    /// Read a key file.
    pub fn read_file(path: &Path) -> Result<Self> {
        let text = Zeroizing::new(std::fs::read_to_string(path)?);
        Self::from_file_text(&text)
    }

    /// Write a key file that does not exist yet (owner-only on Unix); an existing file is never overwritten.
    pub fn write_new_file(&self, path: &Path) -> Result<()> {
        use std::io::Write;
        let mut o = std::fs::OpenOptions::new();
        o.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            o.mode(0o600);
        }
        let mut f = o.open(path)?;
        f.write_all(self.to_file_text().as_bytes())?;
        f.sync_all()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "00112233445566778899aabbccddeeff";
    const KID: &str = "ffeeddccbbaa99887766554433221100";

    #[test]
    fn hex_keys_are_parsed_and_bad_ones_refused() {
        let k = CencKey::from_hex(KEY, KID).unwrap();
        assert_eq!(k.key[0], 0x00);
        assert_eq!(k.key[15], 0xFF);
        assert_eq!(k.kid[0], 0xFF);
        assert!(CencKey::from_hex("00", KID).is_err());
        assert!(CencKey::from_hex(&KEY.replace('0', "g"), KID).is_err());
        assert!(CencKey::from_hex(&"0".repeat(32), KID).is_err(), "all-zero key");
        assert!(CencKey::from_hex(KEY, &format!("{KID}00")).is_err());
        assert!(CencKey::from_hex("ééééééééééééééééééééééééééééééé", KID).is_err(), "non-ASCII never panics");
    }

    #[test]
    fn a_key_file_round_trips_and_hostile_text_is_refused() {
        let k = CencKey::generate().unwrap();
        assert_ne!(k.key, [0u8; 16]);
        assert_eq!(CencKey::from_file_text(&k.to_file_text()).unwrap(), k);
        let t = format!("# c\n\nkey = {KEY}\nkid={KID}\n");
        assert_eq!(CencKey::from_file_text(&t).unwrap(), CencKey::from_hex(KEY, KID).unwrap());
        for t in [String::new(), format!("key={KEY}"), format!("key={KEY}\nkey={KEY}\nkid={KID}"), format!("key={KEY}\nkid={KID}\nextra=1"), "junk".into()] {
            assert!(CencKey::from_file_text(&t).is_err(), "{t:?}");
        }
    }

    #[test]
    fn the_file_is_new_owner_only_and_never_overwritten_and_debug_hides_the_key() {
        let d = std::env::temp_dir().join(format!("cfa4-cenckey-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("k.txt");
        let _ = std::fs::remove_file(&p);
        let k = CencKey::from_hex(KEY, KID).unwrap();
        k.write_new_file(&p).unwrap();
        assert_eq!(CencKey::read_file(&p).unwrap(), k);
        assert!(k.write_new_file(&p).is_err(), "an existing key file is not overwritten");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&p).unwrap().permissions().mode() & 0o077, 0);
        }
        assert!(!format!("{k:?}").contains("0011"));
        let _ = std::fs::remove_dir_all(&d);
    }
}
