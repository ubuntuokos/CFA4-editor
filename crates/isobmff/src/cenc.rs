//! Common Encryption, scheme `cenc` (ISO/IEC 23001-7: AES-128 in counter mode) for the
//! progressive MP4 writer (plan CFA4-NYILT-TITKOSITAS-001, E2a).
//!
//! The key and the key id are the user's; no DRM system is involved and no `pssh` box is written.
//! Audio samples are encrypted whole. AVC and HEVC samples use subsample encryption: the length
//! prefix and the NAL header of every slice NAL unit stay clear, the rest of the slice is
//! encrypted, and every other NAL unit stays clear. Each sample has its own 8-byte IV (a random
//! seed plus the sample number), carried in `senc` and indexed by `saiz` / `saio`.

use zeroize::Zeroize;

use crate::bytes::BoxBuf;
use crate::codec::{CodecConfig, SampleEntry};
use crate::error::{Error, Result};
use aes::Aes128;
use ctr::Ctr64BE;
use ctr::cipher::{KeyIvInit, StreamCipher};

/// Key, key id and the IV seed of one encrypted track.
#[derive(Clone)]
pub struct CencConfig {
    /// AES-128 content key.
    pub key: [u8; 16],
    /// Key id written to `tenc`.
    pub kid: [u8; 16],
    /// First per-sample IV; sample `n` uses `iv_seed + n` (wrapping). Random per file and key
    /// ([`CencConfig::new`]); never set by the caller, so it cannot be reused by mistake.
    iv_seed: u64,
}

impl CencConfig {
    /// A configuration with a fresh random IV seed from the operating system.
    pub fn new(key: [u8; 16], kid: [u8; 16]) -> Result<Self> {
        let mut b = [0u8; 8];
        getrandom::fill(&mut b).map_err(|e| Error::Mux(format!("no random numbers: {e}")))?;
        Ok(Self { key, kid, iv_seed: u64::from_be_bytes(b) })
    }

    /// A configuration with a chosen IV seed. Only for tests that compare against a reference
    /// encoder; reusing a seed with the same key repeats the key stream.
    #[doc(hidden)]
    pub fn with_iv_seed(key: [u8; 16], kid: [u8; 16], iv_seed: u64) -> Self {
        Self { key, kid, iv_seed }
    }
}

impl std::fmt::Debug for CencConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("CencConfig(<hidden>)")
    }
}

impl Drop for CencConfig {
    fn drop(&mut self) {
        self.key.zeroize();
        self.iv_seed.zeroize();
    }
}

/// Subsample ranges and IV of one encrypted sample.
#[derive(Clone, Debug, Default)]
struct Aux {
    iv: [u8; 8],
    subs: Vec<(u16, u32)>,
}

/// How NAL units are laid out in a video sample: length-prefix size and codec.
#[derive(Clone, Copy, Debug)]
struct Nals {
    length_size: usize,
    hevc: bool,
}

pub(crate) struct TrackEnc {
    cfg: CencConfig,
    original: [u8; 4],
    nals: Option<Nals>,
    n: u64,
    aux: Vec<Aux>,
}

fn bad(s: &str) -> Error {
    Error::Mux(s.into())
}

impl TrackEnc {
    /// Check that the entry can be encrypted and prepare the state.
    pub(crate) fn new(cfg: &CencConfig, entry: &SampleEntry) -> Result<Self> {
        let nals = match &entry.codec {
            CodecConfig::Avc(c) => Some(Nals { length_size: usize::from(c.length_size.clamp(1, 4)), hevc: false }),
            CodecConfig::Hevc(c) => Some(Nals { length_size: usize::from(c.length_size.clamp(1, 4)), hevc: true }),
            CodecConfig::Unknown { .. } | CodecConfig::Timecode(_) | CodecConfig::Pcm(_) => {
                return Err(bad("this codec cannot be encrypted (cenc covers AVC, HEVC and compressed audio)"));
            }
            _ if entry.video.is_some() => return Err(bad("cenc is written for AVC and HEVC video only")),
            _ if entry.audio.is_some() => None,
            _ => return Err(bad("only video and audio tracks can be encrypted")),
        };
        Ok(TrackEnc { cfg: cfg.clone(), original: entry.format.0, nals, n: 0, aux: Vec::new() })
    }

    /// Encrypt one sample; remembers its IV and subsamples.
    pub(crate) fn encrypt(&mut self, data: &[u8]) -> Result<Vec<u8>> {
        let seed = self.cfg.iv_seed.wrapping_add(self.n);
        self.n += 1;
        let iv = seed.to_be_bytes();
        // ISO/IEC 23001-7 9.2: with an 8-byte IV the 128-bit counter block is the IV in the high
        // 8 bytes and a block counter that starts at zero in the low 8 bytes (`Ctr64BE` counts it).
        let block = (u128::from(seed) << 64).to_be_bytes();
        let mut c = Ctr64BE::<Aes128>::new((&self.cfg.key).into(), (&block).into());
        let mut out = data.to_vec();
        let mut subs = Vec::new();
        match self.nals {
            None => c.apply_keystream(&mut out),
            Some(n) => {
                let ranges = subsamples(data, n)?;
                let mut at = 0usize;
                for &(clear, prot) in &ranges {
                    at += usize::from(clear);
                    let end = at + prot as usize;
                    c.apply_keystream(out.get_mut(at..end).ok_or_else(|| bad("subsample past the end of the sample"))?);
                    at = end;
                }
                subs = ranges;
            }
        }
        self.aux.push(Aux { iv, subs });
        Ok(out)
    }

    pub(crate) fn has_subsamples(&self) -> bool {
        self.nals.is_some()
    }

    /// `sinf` with `frma`, `schm` and `schi/tenc`.
    pub(crate) fn write_sinf(&self, b: &mut BoxBuf) {
        let sinf = b.start(b"sinf");
        b.leaf(b"frma", &self.original);
        let schm = b.start_full(b"schm", 0, 0);
        b.bytes(b"cenc");
        b.u32(0x0001_0000);
        b.end(schm);
        let schi = b.start(b"schi");
        let tenc = b.start_full(b"tenc", 0, 0);
        b.u8(0);
        b.u8(0);
        b.u8(1);
        b.u8(8);
        b.bytes(&self.cfg.kid);
        b.end(tenc);
        b.end(schi);
        b.end(sinf);
    }

    /// `senc`, `saiz` and `saio` for the `stbl`; `moov_at` is the file offset of the `moov` box
    /// (the box buffer `b` starts with it).
    pub(crate) fn write_aux(&self, b: &mut BoxBuf, moov_at: u64) {
        let subs = self.has_subsamples();
        let senc = b.start_full(b"senc", 0, if subs { 2 } else { 0 });
        b.u32(self.aux.len().min(u32::MAX as usize) as u32);
        let first = moov_at + b.len() as u64;
        let mut sizes = Vec::with_capacity(self.aux.len());
        for a in &self.aux {
            b.bytes(&a.iv);
            let mut size = 8usize;
            if subs {
                b.u16(a.subs.len().min(u16::MAX as usize) as u16);
                for &(c, p) in a.subs.iter().take(u16::MAX as usize) {
                    b.u16(c);
                    b.u32(p);
                }
                size += 2 + 6 * a.subs.len().min(u16::MAX as usize);
            }
            sizes.push(size);
        }
        b.end(senc);
        let saiz = b.start_full(b"saiz", 0, 0);
        let uniform = sizes.first().copied().filter(|&s| s <= 255 && sizes.iter().all(|&x| x == s));
        b.u8(uniform.map_or(0, |s| s as u8));
        b.u32(sizes.len().min(u32::MAX as usize) as u32);
        if uniform.is_none() {
            for &s in &sizes {
                b.u8(s.min(255) as u8);
            }
        }
        b.end(saiz);
        let saio = b.start_full(b"saio", 1, 0);
        b.u32(1);
        b.u64(first);
        b.end(saio);
    }
}

/// Split an AVC / HEVC sample into (clear, protected) byte runs. A slice NAL unit keeps its length
/// prefix and header clear; all other NAL units are clear. A clear run longer than 65535 bytes is
/// split, because the clear size is 16 bits.
fn subsamples(data: &[u8], n: Nals) -> Result<Vec<(u16, u32)>> {
    let header = if n.hevc { 2 } else { 1 };
    let mut out: Vec<(u16, u32)> = Vec::new();
    let mut clear: u64 = 0;
    let mut at = 0usize;
    let flush = |out: &mut Vec<(u16, u32)>, clear: &mut u64, prot: u32| {
        while *clear > u64::from(u16::MAX) {
            out.push((u16::MAX, 0));
            *clear -= u64::from(u16::MAX);
        }
        out.push((*clear as u16, prot));
        *clear = 0;
    };
    while at < data.len() {
        let len_bytes = data.get(at..at + n.length_size).ok_or_else(|| bad("truncated NAL length"))?;
        let len = len_bytes.iter().fold(0usize, |a, &x| (a << 8) | usize::from(x));
        let total = n.length_size.checked_add(len).ok_or_else(|| bad("NAL length overflow"))?;
        let nal = data.get(at + n.length_size..at + total).ok_or_else(|| bad("NAL unit runs past the sample"))?;
        let first = nal.first().copied().unwrap_or(0);
        let vcl = if n.hevc { (first >> 1) & 0x3F < 32 } else { matches!(first & 0x1F, 1..=5) };
        if vcl && nal.len() > header {
            clear += (n.length_size + header) as u64;
            let prot = u32::try_from(nal.len() - header).map_err(|_| bad("NAL unit larger than 4 GiB"))?;
            flush(&mut out, &mut clear, prot);
        } else {
            clear += total as u64;
        }
        at += total;
    }
    if clear > 0 {
        flush(&mut out, &mut clear, 0);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_draws_a_fresh_iv_seed_each_time() {
        let a = CencConfig::new([1; 16], [2; 16]).unwrap();
        let b = CencConfig::new([1; 16], [2; 16]).unwrap();
        assert_ne!(a.iv_seed, b.iv_seed);
    }

    #[test]
    fn a_slice_keeps_prefix_and_header_clear_and_other_nals_are_clear() {
        // AVC, 4-byte lengths: an SPS (type 7, 3 bytes) and an IDR slice (type 5, 6 bytes)
        let mut s = vec![0, 0, 0, 3, 0x67, 1, 2];
        s.extend_from_slice(&[0, 0, 0, 6, 0x65, 9, 9, 9, 9, 9]);
        let r = subsamples(&s, Nals { length_size: 4, hevc: false }).unwrap();
        assert_eq!(r, vec![(7 + 5, 5)]);
        assert!(subsamples(&[0, 0, 0, 9, 1], Nals { length_size: 4, hevc: false }).is_err(), "overrun");
        assert!(subsamples(&[0, 0], Nals { length_size: 4, hevc: false }).is_err(), "truncated length");
    }

    #[test]
    fn a_long_clear_run_is_split_at_16_bits() {
        let mut s = vec![0, 1, 0, 0, 0x67];
        s.extend(std::iter::repeat_n(0u8, 0xFFFF)); // SPS of 65536 bytes
        let r = subsamples(&s, Nals { length_size: 4, hevc: false }).unwrap();
        assert_eq!(r.iter().map(|&(c, p)| u64::from(c) + u64::from(p)).sum::<u64>(), s.len() as u64);
        assert!(r.iter().all(|&(_, p)| p == 0));
    }
}
