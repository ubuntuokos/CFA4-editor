//! Password-encrypted export (`ExportSettings::encryption`, plan CFA4-NYILT-TITKOSITAS-001 E1).
//!
//! The finished file is encrypted into `<path>.cfa4enc` (CFA4ENC1, `cfa4-crypt`) through a staged
//! temp file, so a failed run leaves no half-written encrypted file, and then the unencrypted file
//! is overwritten with zeros and removed. Overwriting does not defeat journaling file systems,
//! snapshots or SSD wear levelling; it only keeps the plain file from lingering as an ordinary
//! file. A lost password cannot be recovered.

use std::fs::{File, OpenOptions};
use std::io::{BufReader, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use crate::atomic::{AtomicOutput, Overwrite};
use crate::{Encryption, ExportError, Result};

/// The extension added to an encrypted export.
pub const EXTENSION: &str = "cfa4enc";

/// `<path>.cfa4enc`.
pub fn encrypted_path(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".");
    name.push(EXTENSION);
    PathBuf::from(name)
}

fn io(e: impl std::fmt::Display) -> ExportError {
    ExportError::Io(e.to_string())
}

/// Encrypt `path` into [`encrypted_path`] and securely remove `path`; returns the new path and its size.
pub fn encrypt_file(path: &Path, enc: &Encryption) -> Result<(PathBuf, u64)> {
    let out_path = encrypted_path(path);
    let input = File::open(path).map_err(io)?;
    let staged = AtomicOutput::create(&out_path, Overwrite::Replace).map_err(io)?;
    {
        let mut w = std::io::BufWriter::new(staged.file());
        cfa4_crypt::encrypt(BufReader::new(input), &mut w, enc.bytes(), cfa4_crypt::Params::default()).map_err(io)?;
        w.flush().map_err(io)?;
    }
    let size = staged.commit().map_err(io)?;
    wipe(path).map_err(io)?;
    Ok((out_path, size))
}

/// Overwrite a file with zeros, sync, and remove it.
fn wipe(path: &Path) -> std::io::Result<()> {
    let len = std::fs::metadata(path)?.len();
    {
        let mut f = OpenOptions::new().write(true).open(path)?;
        f.seek(SeekFrom::Start(0))?;
        let zeros = [0u8; 64 * 1024];
        let mut left = len;
        while left > 0 {
            let n = left.min(zeros.len() as u64) as usize;
            f.write_all(zeros.get(..n).unwrap_or(&zeros))?;
            left -= n as u64;
        }
        f.sync_all()?;
    }
    std::fs::remove_file(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_is_encrypted_the_plain_file_is_gone_and_the_password_opens_it() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("out.mp4");
        let data: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
        std::fs::write(&path, &data).unwrap();
        let enc = Encryption::new(b"correct horse").unwrap();
        let (out, size) = encrypt_file(&path, &enc).unwrap();
        assert_eq!(out, dir.path().join("out.mp4.cfa4enc"));
        assert!(!path.exists(), "the unencrypted file must be removed");
        let blob = std::fs::read(&out).unwrap();
        assert_eq!(blob.len() as u64, size);
        assert!(cfa4_crypt::is_encrypted(&blob));
        let mut back = Vec::new();
        cfa4_crypt::decrypt(&blob[..], &mut back, b"correct horse").unwrap();
        assert_eq!(back, data);
        assert!(cfa4_crypt::decrypt(&blob[..], &mut Vec::new(), b"wrong").is_err());
    }

    #[test]
    fn the_password_is_not_in_debug_output_and_an_empty_one_is_refused() {
        let enc = Encryption::new(b"s3cret-pass").unwrap();
        assert!(!format!("{enc:?}").contains("s3cret"));
        assert!(Encryption::new(b"").is_none());
    }

    #[test]
    fn settings_never_serialise_the_password() {
        let s = crate::ExportSettings { encryption: Encryption::new(b"s3cret-pass"), ..Default::default() };
        let json = serde_json::to_string(&s).unwrap();
        assert!(!json.contains("s3cret") && !json.to_lowercase().contains("encryption"));
        assert!(!format!("{s:?}").contains("s3cret"));
    }
}
