use std::fs::File;
use std::io::{self, Read};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use sha2::Digest;

use crate::profile::Algorithm;

/// Streaming hash of a file. `Ok(None)` means cancelled.
pub(crate) fn file_hash(path: &Path, algorithm: Algorithm, cancel: &AtomicBool) -> io::Result<Option<String>> {
    let mut f = File::open(path)?;
    let mut buf = vec![0u8; 1 << 20];
    let mut b3 = blake3::Hasher::new();
    let mut s2 = sha2::Sha256::new();
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Ok(None);
        }
        let n = match f.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        if let Some(chunk) = buf.get(..n) {
            match algorithm {
                Algorithm::Blake3 => {
                    b3.update(chunk);
                }
                Algorithm::Sha256 => s2.update(chunk),
            }
        }
    }
    Ok(Some(match algorithm {
        Algorithm::Blake3 => b3.finalize().to_hex().to_string(),
        Algorithm::Sha256 => s2.finalize().iter().map(|b| format!("{b:02x}")).collect(),
    }))
}
