//! Password-protected files, format `CFA4ENC1` (CFA4-NYILT-TITKOSITAS-001, E1). The format is
//! specified in `docs/formats/cfa4enc.md`.
//!
//! A file is a 48-byte header followed by chunks: the plaintext is cut into 64 KiB pieces, each
//! sealed with AES-256-GCM under a key from Argon2id. The nonce of a chunk is the file's 7-byte
//! prefix, the chunk number (4 bytes, big-endian) and a final-chunk flag (1 byte); the whole header
//! is the associated data of every chunk. So a wrong password, a changed byte, a swapped or removed
//! chunk, a cut-off end and a header changed to other parameters all fail to open, and nothing
//! of a chunk is released before its tag is checked. Both directions stream: memory use is one chunk.
//!
//! Only audited RustCrypto primitives are used; nothing here is a cipher of our own. A forgotten
//! password cannot be recovered.

mod cenc_key;
pub use cenc_key::CencKey;

use std::io::{self, Read, Write};

use aes_gcm::Aes256Gcm;
use aes_gcm::aead::{Aead, KeyInit, Nonce, Payload};
use argon2::{Algorithm, Argon2, Params as ArgonParams, Version};
use zeroize::Zeroizing;

/// The first eight bytes of a file.
pub const MAGIC: [u8; 8] = *b"CFA4ENC1";
/// Plaintext bytes in a chunk (2^16).
pub const CHUNK: usize = 1 << 16;
const TAG: usize = 16;
const HEADER: usize = 48;
const VERSION: u8 = 1;
const KDF_ARGON2ID: u8 = 1;
const CHUNK_LOG2: u8 = 16;
/// What a file may ask the KDF for: memory (KiB), passes and lanes. A hostile header cannot make
/// us allocate more than this.
const MAX_M_KIB: u32 = 1 << 20;
const MAX_T: u32 = 16;
const MAX_P: u32 = 16;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("I/O: {0}")]
    Io(#[from] io::Error),
    #[error("not a CFA4 password-protected file")]
    NotEncrypted,
    #[error("unsupported password-protected file: {0}")]
    Unsupported(String),
    #[error("the password is empty")]
    EmptyPassword,
    #[error("wrong password, or the file is damaged or has been changed")]
    WrongPasswordOrDamaged,
    #[error("key derivation failed: {0}")]
    Kdf(String),
}

pub type Result<T> = std::result::Result<T, Error>;

/// Argon2id cost. [`Params::default`] asks for 64 MiB, 3 passes, 1 lane (about a tenth of a second).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Params {
    pub m_cost_kib: u32,
    pub t_cost: u32,
    pub p_cost: u32,
}

impl Default for Params {
    fn default() -> Self {
        Self { m_cost_kib: 64 * 1024, t_cost: 3, p_cost: 1 }
    }
}

impl Params {
    fn check(self) -> Result<Self> {
        if !(8..=MAX_M_KIB).contains(&self.m_cost_kib)
            || !(1..=MAX_T).contains(&self.t_cost)
            || !(1..=MAX_P).contains(&self.p_cost)
            || self.m_cost_kib < 8 * self.p_cost
        {
            return Err(Error::Unsupported(format!("key derivation cost {} KiB / {} passes / {} lanes", self.m_cost_kib, self.t_cost, self.p_cost)));
        }
        Ok(self)
    }
}

/// The 48-byte header.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Header {
    params: Params,
    salt: [u8; 16],
    prefix: [u8; 7],
}

impl Header {
    fn to_bytes(&self) -> [u8; HEADER] {
        let mut b = [0u8; HEADER];
        b[..8].copy_from_slice(&MAGIC);
        b[8] = VERSION;
        b[9] = KDF_ARGON2ID;
        b[10] = CHUNK_LOG2;
        b[12..16].copy_from_slice(&self.params.m_cost_kib.to_le_bytes());
        b[16..20].copy_from_slice(&self.params.t_cost.to_le_bytes());
        b[20..24].copy_from_slice(&self.params.p_cost.to_le_bytes());
        b[24..40].copy_from_slice(&self.salt);
        b[40..47].copy_from_slice(&self.prefix);
        b
    }

    fn parse(b: &[u8; HEADER]) -> Result<Self> {
        if b[..8] != MAGIC {
            return Err(Error::NotEncrypted);
        }
        if b[8] != VERSION || b[9] != KDF_ARGON2ID || b[10] != CHUNK_LOG2 || b[11] != 0 || b[47] != 0 {
            return Err(Error::Unsupported(format!("version {}, key derivation {}, chunk size 2^{}", b[8], b[9], b[10])));
        }
        let le = |at: usize| u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]);
        let params = Params { m_cost_kib: le(12), t_cost: le(16), p_cost: le(20) }.check()?;
        let (mut salt, mut prefix) = ([0u8; 16], [0u8; 7]);
        salt.copy_from_slice(&b[24..40]);
        prefix.copy_from_slice(&b[40..47]);
        Ok(Self { params, salt, prefix })
    }
}

fn derive(password: &[u8], h: &Header) -> Result<Zeroizing<[u8; 32]>> {
    if password.is_empty() {
        return Err(Error::EmptyPassword);
    }
    let p = ArgonParams::new(h.params.m_cost_kib, h.params.t_cost, h.params.p_cost, Some(32)).map_err(|e| Error::Kdf(e.to_string()))?;
    let mut key = Zeroizing::new([0u8; 32]);
    Argon2::new(Algorithm::Argon2id, Version::V0x13, p).hash_password_into(password, &h.salt, key.as_mut_slice()).map_err(|e| Error::Kdf(e.to_string()))?;
    Ok(key)
}

fn cipher(key: &[u8; 32]) -> Result<Aes256Gcm> {
    Aes256Gcm::new_from_slice(key).map_err(|e| Error::Kdf(e.to_string()))
}

fn nonce(prefix: &[u8; 7], counter: u32, last: bool) -> Nonce<Aes256Gcm> {
    let mut n = [0u8; 12];
    n[..7].copy_from_slice(prefix);
    n[7..11].copy_from_slice(&counter.to_be_bytes());
    n[11] = u8::from(last);
    Nonce::<Aes256Gcm>::from(n)
}

/// Read until `buf` is full or the input ends; returns how many bytes it got.
fn read_full<R: Read>(r: &mut R, buf: &mut [u8]) -> io::Result<usize> {
    let mut n = 0;
    while n < buf.len() {
        match r.read(&mut buf[n..]) {
            Ok(0) => break,
            Ok(k) => n += k,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(n)
}

fn random<const N: usize>() -> Result<[u8; N]> {
    let mut b = [0u8; N];
    getrandom::fill(&mut b).map_err(|e| Error::Kdf(format!("no random numbers: {e}")))?;
    Ok(b)
}

/// Encrypt everything `input` yields into `output` under `password`. Returns the bytes written.
pub fn encrypt<R: Read, W: Write>(input: R, output: W, password: &[u8], params: Params) -> Result<u64> {
    let header = Header { params: params.check()?, salt: random()?, prefix: random()? };
    seal(input, output, password, &header)
}

fn seal<R: Read, W: Write>(mut input: R, mut output: W, password: &[u8], header: &Header) -> Result<u64> {
    let key = derive(password, header)?;
    let aead = cipher(&key)?;
    let aad = header.to_bytes();
    output.write_all(&aad)?;
    let mut written = HEADER as u64;
    // one byte more than a chunk: it tells whether this chunk is the last
    let mut buf = vec![0u8; CHUNK + 1];
    let mut have = read_full(&mut input, &mut buf)?;
    let mut counter = 0u32;
    loop {
        let last = have <= CHUNK;
        let take = have.min(CHUNK);
        let sealed = aead
            .encrypt(&nonce(&header.prefix, counter, last), Payload { msg: &buf[..take], aad: &aad })
            .map_err(|_| Error::Kdf("sealing a chunk failed".into()))?;
        output.write_all(&sealed)?;
        written += sealed.len() as u64;
        if last {
            break;
        }
        counter = counter.checked_add(1).ok_or_else(|| Error::Unsupported("more than 2^32 chunks".into()))?;
        buf.copy_within(CHUNK..have, 0);
        let carried = have - CHUNK;
        have = carried + read_full(&mut input, &mut buf[carried..])?;
    }
    output.flush()?;
    Ok(written)
}

/// A reader of the plaintext of an encrypted file. A chunk is checked before any of it is read;
/// reading fails with [`io::ErrorKind::InvalidData`] when it does not open.
pub struct Decryptor<R: Read> {
    input: R,
    aead: Aes256Gcm,
    header: Header,
    aad: [u8; HEADER],
    counter: u32,
    /// Ciphertext read ahead (a chunk and one byte).
    pending: Vec<u8>,
    plain: Vec<u8>,
    at: usize,
    done: bool,
}

impl<R: Read> Decryptor<R> {
    /// Read the header and derive the key; the password is checked with the first chunk.
    pub fn new(mut input: R, password: &[u8]) -> Result<Self> {
        let mut aad = [0u8; HEADER];
        if read_full(&mut input, &mut aad)? < HEADER {
            return Err(Error::NotEncrypted);
        }
        let header = Header::parse(&aad)?;
        let key = derive(password, &header)?;
        Ok(Self { input, aead: cipher(&key)?, header, aad, counter: 0, pending: Vec::new(), plain: Vec::new(), at: 0, done: false })
    }

    fn next_chunk(&mut self) -> Result<()> {
        let sealed = CHUNK + TAG;
        let mut buf = std::mem::take(&mut self.pending);
        let carried = buf.len();
        buf.resize(sealed + 1, 0);
        let have = carried + read_full(&mut self.input, &mut buf[carried..])?;
        let last = have <= sealed;
        let take = have.min(sealed);
        if take < TAG {
            return Err(Error::WrongPasswordOrDamaged);
        }
        let plain = self
            .aead
            .decrypt(&nonce(&self.header.prefix, self.counter, last), Payload { msg: &buf[..take], aad: &self.aad })
            .map_err(|_| Error::WrongPasswordOrDamaged)?;
        if last {
            self.done = true;
        } else {
            self.counter = self.counter.checked_add(1).ok_or_else(|| Error::Unsupported("more than 2^32 chunks".into()))?;
            self.pending = buf[sealed..have].to_vec();
        }
        self.plain = plain;
        self.at = 0;
        Ok(())
    }
}

impl<R: Read> Read for Decryptor<R> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        while self.at >= self.plain.len() {
            if self.done {
                return Ok(0);
            }
            self.next_chunk().map_err(|e| match e {
                Error::Io(e) => e,
                other => io::Error::new(io::ErrorKind::InvalidData, other),
            })?;
        }
        let n = out.len().min(self.plain.len() - self.at);
        out[..n].copy_from_slice(&self.plain[self.at..self.at + n]);
        self.at += n;
        Ok(n)
    }
}

/// Decrypt everything `input` holds into `output`. Returns the plaintext bytes written. Nothing of a
/// damaged chunk is written, but the chunks before it already are: write to a temporary file.
pub fn decrypt<R: Read, W: Write>(input: R, mut output: W, password: &[u8]) -> Result<u64> {
    let mut d = Decryptor::new(input, password)?;
    let mut buf = vec![0u8; 1 << 16];
    let mut total = 0u64;
    loop {
        let n = match d.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::InvalidData => return Err(Error::WrongPasswordOrDamaged),
            Err(e) => return Err(e.into()),
        };
        output.write_all(&buf[..n])?;
        total += n as u64;
    }
    output.flush()?;
    Ok(total)
}

/// The password held by the contents of a password file: the first line, without its line end
/// (`\n` or `\r\n`). Empty when the file holds no password. Passwords are never taken inline, so they
/// stay out of command logs and automation state.
pub fn password_line(raw: &[u8]) -> &[u8] {
    let line = raw.split(|&b| b == b'\n').next().unwrap_or(&[]);
    line.strip_suffix(b"\r").unwrap_or(line)
}

/// Whether `head` (the first bytes of a file) starts like an encrypted file.
pub fn is_encrypted(head: &[u8]) -> bool {
    head.get(..8) == Some(&MAGIC)
}

#[cfg(test)]
mod tests;
