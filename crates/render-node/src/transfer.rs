//! Moving a file over the secure channel (KDN-14 S5b, D-22): the media goes to the node, the slice comes back.
//!
//! A file is announced with its size and SHA-256, then sent in bounded chunks (hex inside the JSON frames, so the
//! framing stays one simple rule; the 2x size cost is a known price, not yet measured). The receiver writes to a
//! temporary file, checks the size and the checksum, syncs and only then renames it to the wanted name, so a broken
//! transfer never leaves a half file under the real name (R2.1).

use crate::wire::{self, MAX_FRAME, Message, WireError};
use sha2::{Digest, Sha256};
use std::fmt;
use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;

/// Bytes of file in one chunk; the frame holds twice as many hex characters and stays under [`MAX_FRAME`].
pub const CHUNK_BYTES: usize = 256 * 1024;

#[derive(Debug)]
pub enum TransferError {
    Wire(WireError),
    Io(std::io::Error),
    /// The other side sent something else than a chunk, or more than it announced.
    Unexpected(&'static str),
    /// The bytes arrived but their SHA-256 is not the announced one.
    Mismatch,
    /// The local file is shorter than the announced size.
    Short,
}

impl fmt::Display for TransferError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Wire(e) => write!(f, "{e}"),
            Self::Io(e) => write!(f, "file: {e}"),
            Self::Unexpected(what) => write!(f, "unexpected {what}"),
            Self::Mismatch => f.write_str("the checksum of the received file does not match"),
            Self::Short => f.write_str("the file is shorter than announced"),
        }
    }
}

impl std::error::Error for TransferError {}

impl From<WireError> for TransferError {
    fn from(e: WireError) -> Self {
        Self::Wire(e)
    }
}

impl From<std::io::Error> for TransferError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

pub fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push(char::from(DIGITS[usize::from(b >> 4)]));
        out.push(char::from(DIGITS[usize::from(b & 15)]));
    }
    out
}

pub fn unhex(text: &str) -> Option<Vec<u8>> {
    let raw = text.as_bytes();
    if !raw.len().is_multiple_of(2) {
        return None;
    }
    let digit = |c: u8| match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        _ => None,
    };
    raw.chunks(2).map(|pair| Some(digit(*pair.first()?)? << 4 | digit(*pair.get(1)?)?)).collect()
}

/// `true` for 64 lowercase hex characters, the only shape of a checksum the protocol takes.
pub fn is_sha256(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

/// Size and SHA-256 (hex) of a file.
pub fn digest(path: &Path) -> Result<(u64, String), std::io::Error> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0_u8; CHUNK_BYTES];
    let mut size = 0_u64;
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(buf.get(..n).unwrap_or_default());
        size = size.saturating_add(n as u64);
    }
    Ok((size, hex(&hasher.finalize())))
}

/// Send `size` bytes of `path` as chunks.
pub fn send_body<W: Write>(w: &mut W, path: &Path, size: u64) -> Result<(), TransferError> {
    let mut file = File::open(path)?;
    let mut buf = vec![0_u8; CHUNK_BYTES];
    let mut left = size;
    while left > 0 {
        let want = usize::try_from(left.min(CHUNK_BYTES as u64)).unwrap_or(CHUNK_BYTES);
        let slice = buf.get_mut(..want).ok_or(TransferError::Short)?;
        file.read_exact(slice).map_err(|e| if e.kind() == std::io::ErrorKind::UnexpectedEof { TransferError::Short } else { e.into() })?;
        wire::write_frame(w, &Message::Chunk { hex: hex(slice) })?;
        left -= want as u64;
    }
    Ok(())
}

/// Receive exactly `size` bytes into `dest` (created, owner only), check the checksum and sync. On any error the caller
/// removes `dest`.
pub fn receive_body<R: Read>(r: &mut R, dest: &Path, size: u64, sha256: &str) -> Result<(), TransferError> {
    use std::os::unix::fs::OpenOptionsExt;
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(dest)?;
    let mut hasher = Sha256::new();
    let mut got = 0_u64;
    while got < size {
        let Message::Chunk { hex: text } = wire::read_frame(r, MAX_FRAME)? else {
            return Err(TransferError::Unexpected("message inside a file"));
        };
        let bytes = unhex(&text).ok_or(TransferError::Unexpected("chunk"))?;
        let n = bytes.len() as u64;
        if n == 0 || got.saturating_add(n) > size {
            return Err(TransferError::Unexpected("chunk size"));
        }
        hasher.update(&bytes);
        file.write_all(&bytes)?;
        got += n;
    }
    file.sync_all()?;
    if !crate::pairing::same(&hex(&hasher.finalize()), sha256) {
        return Err(TransferError::Mismatch);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_round_trips_and_refuses_bad_text() {
        let bytes = [0_u8, 1, 0xab, 0xff];
        assert_eq!(unhex(&hex(&bytes)).unwrap(), bytes);
        assert!(unhex("abc").is_none());
        assert!(unhex("zz").is_none());
        assert!(unhex("AB").is_none(), "uppercase is not the wire shape");
    }

    #[test]
    fn a_checksum_has_one_shape() {
        assert!(is_sha256(&"a".repeat(64)));
        assert!(!is_sha256(&"a".repeat(63)));
        assert!(!is_sha256(&"A".repeat(64)));
    }

    #[test]
    fn a_body_goes_through_frames_and_is_verified() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("src.bin");
        let data: Vec<u8> = (0..(CHUNK_BYTES * 2 + 17)).map(|i| (i % 251) as u8).collect();
        std::fs::write(&src, &data).unwrap();
        let (size, sha) = digest(&src).unwrap();
        assert_eq!(size, data.len() as u64);
        let mut wire_bytes = Vec::new();
        send_body(&mut wire_bytes, &src, size).unwrap();
        let dest = dir.path().join("dest.bin");
        receive_body(&mut wire_bytes.as_slice(), &dest, size, &sha).unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), data);
        let bad = dir.path().join("bad.bin");
        let wrong = "0".repeat(64);
        assert!(matches!(receive_body(&mut wire_bytes.as_slice(), &bad, size, &wrong), Err(TransferError::Mismatch)));
    }

    #[test]
    fn more_bytes_than_announced_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("src.bin");
        std::fs::write(&src, vec![7_u8; 100]).unwrap();
        let mut wire_bytes = Vec::new();
        send_body(&mut wire_bytes, &src, 100).unwrap();
        let dest = dir.path().join("dest.bin");
        assert!(matches!(receive_body(&mut wire_bytes.as_slice(), &dest, 10, &"0".repeat(64)), Err(TransferError::Unexpected(_))));
    }
}
