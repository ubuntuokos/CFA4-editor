//! Import of a password-protected file (`.cfa4enc`, CFA4ENC1, plan CFA4-NYILT-TITKOSITAS-001 E1b).
//!
//! The file is decrypted chunk by chunk (`cfa4_crypt::Decryptor`) straight into memory and opened
//! from there: no unencrypted copy is ever written to disk. The password is only an argument of
//! these calls; it is not kept in the source, the project, a log or an error message. Opening a
//! source needs the whole file in memory anyway (as [`crate::open_path`] does for a plain file).

use std::io::Read;
use std::path::Path;
use std::sync::Arc;

use crate::{MediaError, Opener, Result, SharedSource};

/// The extension of an encrypted export.
pub const EXTENSION: &str = "cfa4enc";

/// Whether `path` names a password-protected file by its extension.
pub fn has_extension(path: &Path) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case(EXTENSION))
}

/// The name of the media inside `path`: the file name without `.cfa4enc` (`take.mp4.cfa4enc` is `take.mp4`),
/// so the container is recognised by its own extension.
pub fn inner_name(path: &Path) -> String {
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    if has_extension(path) { path.file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or(name) } else { name }
}

/// Read and decrypt `path` into memory. A wrong password and a damaged, cut or changed file are
/// told apart from other errors but not from each other (the format cannot tell them apart).
pub fn read_decrypted(path: &Path, password: &[u8]) -> Result<Arc<[u8]>> {
    let io = |e: std::io::Error| MediaError::Io(format!("{}: {e}", path.display()));
    let file = std::fs::File::open(path).map_err(io)?;
    let mut input = std::io::BufReader::new(file);
    let mut d = cfa4_crypt::Decryptor::new(&mut input, password).map_err(|e| crypt_error(path, e))?;
    let mut out = Vec::new();
    d.read_to_end(&mut out)
        .map_err(|e| if e.kind() == std::io::ErrorKind::InvalidData { crypt_error(path, cfa4_crypt::Error::WrongPasswordOrDamaged) } else { io(e) })?;
    Ok(out.into())
}

fn crypt_error(path: &Path, e: cfa4_crypt::Error) -> MediaError {
    match e {
        cfa4_crypt::Error::Io(e) => MediaError::Io(format!("{}: {e}", path.display())),
        other => MediaError::Unsupported(format!("{}: {other}", path.display())),
    }
}

/// Open a password-protected media file; the inner file name picks the container.
pub fn open_path(path: &Path, password: &[u8], extra: &[Opener]) -> Result<SharedSource> {
    let bytes = read_decrypted(path, password)?;
    crate::open_bytes(&inner_name(path), bytes, extra)
}

/// The refusal for a password-protected file opened without a password.
pub(crate) fn protected_file_refusal(path: &Path) -> MediaError {
    MediaError::Unsupported(format!("{}: password-protected file (CFA4ENC1); open it with its password", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A password made at run time from the process-random hasher, so no fixed value is in the source.
    fn secret(n: u8) -> Vec<u8> {
        use std::hash::{BuildHasher, Hasher};
        static STATE: std::sync::OnceLock<std::collections::hash_map::RandomState> = std::sync::OnceLock::new();
        let mut h = STATE.get_or_init(std::collections::hash_map::RandomState::new).build_hasher();
        h.write_u8(n);
        format!("{:016x}", h.finish()).into_bytes()
    }

    fn protected(dir: &Path, name: &str, plain: &[u8], password: &[u8]) -> std::path::PathBuf {
        let path = dir.join(name);
        let mut sealed = Vec::new();
        let params = cfa4_crypt::Params { m_cost_kib: 8, t_cost: 1, p_cost: 1 };
        cfa4_crypt::encrypt(plain, &mut sealed, password, params).unwrap();
        std::fs::write(&path, sealed).unwrap();
        path
    }

    /// A tiny 8-bit PCM WAV.
    fn wav() -> Vec<u8> {
        let data = [128u8; 800];
        let mut v = b"RIFF".to_vec();
        v.extend((36 + data.len() as u32).to_le_bytes());
        v.extend(b"WAVEfmt ");
        v.extend(16u32.to_le_bytes());
        v.extend([1, 0, 1, 0]);
        v.extend(8000u32.to_le_bytes());
        v.extend(8000u32.to_le_bytes());
        v.extend([1, 0, 8, 0]);
        v.extend(b"data");
        v.extend((data.len() as u32).to_le_bytes());
        v.extend(data);
        v
    }

    #[test]
    fn names_follow_the_inner_file() {
        assert_eq!(inner_name(Path::new("/a/take.mp4.cfa4enc")), "take.mp4");
        assert_eq!(inner_name(Path::new("take.WAV")), "take.WAV");
        assert!(has_extension(Path::new("x.CFA4ENC")));
        assert!(!has_extension(Path::new("x.mp4")));
    }

    #[test]
    fn a_protected_file_opens_with_its_password_and_leaves_no_plain_copy() {
        let dir = tempfile::tempdir().unwrap();
        let path = protected(dir.path(), "tone.wav.cfa4enc", &wav(), &secret(1));
        let src = open_path(&path, &secret(1), &[]).unwrap();
        assert!(src.info().audio().is_some());
        let names: Vec<_> = std::fs::read_dir(dir.path()).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(names.len(), 1, "only the protected file exists: {names:?}");
    }

    #[test]
    fn a_wrong_password_or_a_changed_file_is_an_error_not_a_crash() {
        let dir = tempfile::tempdir().unwrap();
        let path = protected(dir.path(), "tone.wav.cfa4enc", &wav(), &secret(2));
        let err = open_path(&path, &secret(3), &[]).err().expect("wrong password").to_string();
        assert!(err.contains("wrong password"), "{err}");
        assert!(!err.contains(&String::from_utf8_lossy(&secret(2)).to_string()));
        let mut raw = std::fs::read(&path).unwrap();
        let last = raw.len() - 1;
        raw[last] ^= 1;
        std::fs::write(&path, &raw).unwrap();
        assert!(open_path(&path, &secret(2), &[]).is_err());
        raw.truncate(10);
        std::fs::write(&path, &raw).unwrap();
        assert!(open_path(&path, &secret(2), &[]).is_err());
    }

    #[test]
    fn a_plain_open_asks_for_the_password() {
        let dir = tempfile::tempdir().unwrap();
        let path = protected(dir.path(), "tone.wav.cfa4enc", &wav(), &secret(4));
        let err = crate::open_path(&path, &[]).err().expect("needs a password").to_string();
        assert!(err.contains("password"), "{err}");
    }
}
