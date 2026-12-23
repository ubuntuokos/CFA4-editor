//! Write-time integrity (plan IN-3): a BLAKE3 digest computed while the recording is written,
//! handed to File Services as `digestSource: "writer"`, and recomputed by `ingest.verify`.
//!
//! The digest is only ever *read* back; a mismatch is reported, never repaired.

use std::fs::File;
use std::io::{self, Read, Write};
use std::path::Path;

use serde::{Deserialize, Serialize};

/// Who computed the digest: the writer while recording, or a later verification pass.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DigestSource {
    Writer,
    Verify,
}

/// A finished digest and the number of bytes it covers.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Digest {
    pub algorithm: String,
    pub hex: String,
    pub bytes: u64,
    #[serde(rename = "digestSource")]
    pub source: DigestSource,
}

/// A `Write` adapter that hashes everything passing through it.
pub struct HashingWriter<W: Write> {
    inner: W,
    hasher: blake3::Hasher,
    bytes: u64,
}

impl<W: Write> HashingWriter<W> {
    pub fn new(inner: W) -> Self {
        Self { inner, hasher: blake3::Hasher::new(), bytes: 0 }
    }

    /// Flush and return the inner writer with the writer-side digest.
    pub fn finish(mut self) -> io::Result<(W, Digest)> {
        self.inner.flush()?;
        let digest = Digest { algorithm: "blake3".into(), hex: self.hasher.finalize().to_hex().to_string(), bytes: self.bytes, source: DigestSource::Writer };
        Ok((self.inner, digest))
    }
}

impl<W: Write> Write for HashingWriter<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let n = self.inner.write(buf)?;
        if let Some(done) = buf.get(..n) {
            self.hasher.update(done);
            self.bytes = self.bytes.saturating_add(n as u64);
        }
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

/// Hash a reader to the end.
pub fn hash_reader<R: Read>(mut r: R) -> io::Result<Digest> {
    let mut hasher = blake3::Hasher::new();
    let mut buf = vec![0u8; 1 << 20];
    let mut bytes = 0u64;
    loop {
        let n = match r.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        if let Some(chunk) = buf.get(..n) {
            hasher.update(chunk);
        }
        bytes = bytes.saturating_add(n as u64);
    }
    Ok(Digest { algorithm: "blake3".into(), hex: hasher.finalize().to_hex().to_string(), bytes, source: DigestSource::Verify })
}

/// Outcome of `ingest.verify`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Verdict {
    Match,
    /// Same length, different content.
    Mismatch,
    /// The file has a different length than the digest covers.
    LengthDiffers {
        expected: u64,
        actual: u64,
    },
}

/// `ingest.verify`: recompute the digest of `path` and compare it with the writer's.
pub fn verify(path: &Path, expected: &Digest) -> io::Result<(Verdict, Digest)> {
    let actual = hash_reader(File::open(path)?)?;
    Ok((compare(expected, &actual), actual))
}

/// The same check over a random-access reader (`read(offset, len)` returns up to `len` bytes
/// from `offset`, fewer at the end). Hosts without plain files (engine services) use this.
pub fn verify_ranges(size: u64, mut read: impl FnMut(u64, usize) -> io::Result<Vec<u8>>, expected: &Digest) -> io::Result<(Verdict, Digest)> {
    const CHUNK: usize = 1 << 20;
    let mut hasher = blake3::Hasher::new();
    let mut offset = 0u64;
    while offset < size {
        let want = usize::try_from((size - offset).min(CHUNK as u64)).unwrap_or(CHUNK);
        let chunk = read(offset, want)?;
        if chunk.is_empty() {
            break; // the file ended earlier than `size` said
        }
        hasher.update(&chunk);
        offset = offset.saturating_add(chunk.len() as u64);
    }
    let actual = Digest { algorithm: "blake3".into(), hex: hasher.finalize().to_hex().to_string(), bytes: offset, source: DigestSource::Verify };
    Ok((compare(expected, &actual), actual))
}

fn compare(expected: &Digest, actual: &Digest) -> Verdict {
    if actual.bytes != expected.bytes {
        Verdict::LengthDiffers { expected: expected.bytes, actual: actual.bytes }
    } else if actual.hex.eq_ignore_ascii_case(&expected.hex) {
        Verdict::Match
    } else {
        Verdict::Mismatch
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writer_and_verify_agree() {
        let dir = std::env::temp_dir().join(format!("cfa4-ingest-int-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("a.bin");
        let mut w = HashingWriter::new(File::create(&path).unwrap());
        for i in 0..5000u32 {
            w.write_all(&i.to_le_bytes()).unwrap();
        }
        let (_f, d) = w.finish().unwrap();
        assert_eq!(d.bytes, 20_000);
        assert_eq!(d.source, DigestSource::Writer);
        let (v, _) = verify(&path, &d).unwrap();
        assert_eq!(v, Verdict::Match);
        // flip one byte: same length, different digest
        let mut data = std::fs::read(&path).unwrap();
        data[100] ^= 1;
        std::fs::write(&path, &data).unwrap();
        assert_eq!(verify(&path, &d).unwrap().0, Verdict::Mismatch);
        data.pop();
        std::fs::write(&path, &data).unwrap();
        assert!(matches!(verify(&path, &d).unwrap().0, Verdict::LengthDiffers { .. }));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn range_verify_matches_and_detects_short_reads() {
        let data: Vec<u8> = (0..3_000_000u32).map(|i| (i % 251) as u8).collect();
        let mut w = HashingWriter::new(Vec::new());
        w.write_all(&data).unwrap();
        let (_v, d) = w.finish().unwrap();
        let rd = |off: u64, len: usize| -> io::Result<Vec<u8>> {
            let a = (off as usize).min(data.len());
            Ok(data[a..(a + len).min(data.len())].to_vec())
        };
        assert_eq!(verify_ranges(data.len() as u64, rd, &d).unwrap().0, Verdict::Match);
        // the file is shorter than the size that was announced
        let short = |off: u64, len: usize| -> io::Result<Vec<u8>> {
            let a = (off as usize).min(1_000_000);
            Ok(data[a..(a + len).min(1_000_000)].to_vec())
        };
        assert!(matches!(verify_ranges(data.len() as u64, short, &d).unwrap().0, Verdict::LengthDiffers { actual: 1_000_000, .. }));
        // a zero-sized file
        let empty = |_: u64, _: usize| -> io::Result<Vec<u8>> { Ok(Vec::new()) };
        assert!(matches!(verify_ranges(0, empty, &d).unwrap().0, Verdict::LengthDiffers { .. }));
    }
}
