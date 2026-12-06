//! QDMC against the local ffmpeg. The FFmpeg sample archive has no QDMC file and there is no
//! QDMC encoder, so the streams are built here: a block is a valid label, a checksum and a
//! pseudo-random payload (accepted by the decoder's own parser, which does not depend on the
//! float maths), wrapped in a hand-written QuickTime `.mov`. The test skips without ffmpeg.

use cfa4_qdmc::Decoder;
use cfa4_qdmc::data::{CODE_PREFIX, HUFFTAB};
use std::path::PathBuf;
use std::process::Command;

fn atom(tag: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut v = ((body.len() + 8) as u32).to_be_bytes().to_vec();
    v.extend_from_slice(tag);
    v.extend_from_slice(body);
    v
}

fn be32(v: u32) -> [u8; 4] {
    v.to_be_bytes()
}

/// The `QDCA` configuration the decoder reads, inside a `frma` / `wave` pair.
fn extradata(channels: u32, rate: u32, bit_rate: u32, fft_size: u32, block: u32) -> Vec<u8> {
    let mut qdca = Vec::new();
    for v in [0, channels, rate, bit_rate, 0, fft_size, block] {
        qdca.extend_from_slice(&be32(v));
    }
    let mut v = atom(b"frma", b"QDMC");
    v.extend(atom(b"QDCA", &qdca));
    v.extend(atom(&[0; 4], &[])); // the QuickTime terminator atom
    v
}

fn mov(extra: &[u8], channels: u16, rate: u32, frame: u32, packets: &[Vec<u8>]) -> Vec<u8> {
    let mut entry = vec![0u8; 6];
    entry.extend_from_slice(&1u16.to_be_bytes());
    entry.extend_from_slice(&1u16.to_be_bytes()); // version 1
    entry.extend_from_slice(&[0; 6]);
    entry.extend_from_slice(&channels.to_be_bytes());
    entry.extend_from_slice(&16u16.to_be_bytes());
    entry.extend_from_slice(&[0; 4]);
    entry.extend_from_slice(&(rate << 16).to_be_bytes());
    for v in [frame, packets[0].len() as u32, packets[0].len() as u32, 2 * u32::from(channels)] {
        entry.extend_from_slice(&be32(v));
    }
    entry.extend(atom(b"wave", extra));
    let sample_entry = atom(b"QDMC", &entry);
    let mut stsd = vec![0u8; 4];
    stsd.extend_from_slice(&be32(1));
    stsd.extend(sample_entry);
    let stsd = atom(b"stsd", &stsd);

    let n = packets.len() as u32;
    let mut stts = vec![0u8; 4];
    for v in [1, n, frame] {
        stts.extend_from_slice(&be32(v));
    }
    let mut stsc = vec![0u8; 4];
    for v in [1, 1, 1, 1] {
        stsc.extend_from_slice(&be32(v));
    }
    let mut stsz = vec![0u8; 4];
    stsz.extend_from_slice(&be32(0));
    stsz.extend_from_slice(&be32(n));
    for p in packets {
        stsz.extend_from_slice(&be32(p.len() as u32));
    }
    let head = 8u32; // the `free` atom before the mdat header; moov goes after the data
    let mut offs = Vec::new();
    let mut at = head + 8;
    for p in packets {
        offs.push(at);
        at += p.len() as u32;
    }
    let mut stco = vec![0u8; 4];
    stco.extend_from_slice(&be32(n));
    for o in offs {
        stco.extend_from_slice(&be32(o));
    }
    let mut stbl = stsd;
    stbl.extend(atom(b"stts", &stts));
    stbl.extend(atom(b"stsc", &stsc));
    stbl.extend(atom(b"stsz", &stsz));
    stbl.extend(atom(b"stco", &stco));
    let stbl = atom(b"stbl", &stbl);
    let minf = atom(b"minf", &stbl);
    let mut mdhd = vec![0u8; 4];
    for v in [0, 0, rate, n * frame, 0x55c4_0000] {
        mdhd.extend_from_slice(&be32(v));
    }
    let mut hdlr = vec![0u8; 8];
    hdlr.extend_from_slice(b"soun");
    hdlr.extend_from_slice(&[0; 13]);
    let mut mdia = atom(b"mdhd", &mdhd);
    mdia.extend(atom(b"hdlr", &hdlr));
    mdia.extend(minf);
    let mut tkhd = vec![0, 0, 0, 7];
    tkhd.extend_from_slice(&[0; 8]);
    tkhd.extend_from_slice(&be32(1));
    tkhd.extend_from_slice(&[0; 4]);
    tkhd.extend_from_slice(&be32(n * frame));
    tkhd.extend_from_slice(&[0; 60]);
    let mut trak = atom(b"tkhd", &tkhd);
    trak.extend(atom(b"mdia", &mdia));
    let moov = atom(b"moov", &atom(b"trak", &trak));

    let data: Vec<u8> = packets.concat();
    let mut out = atom(b"free", &[0; 0]);
    out.extend(atom(b"mdat", &data));
    out.extend(moov);
    out
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u32 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) as u32
    }
    fn below(&mut self, n: u32) -> u32 {
        self.next() % n.max(1)
    }
}

/// Little-endian bit writer (the first bit lands in bit 0 of byte 0).
struct Writer {
    bytes: Vec<u8>,
    pos: usize,
}

impl Writer {
    fn bit(&mut self, b: u32) {
        if self.pos / 8 >= self.bytes.len() {
            self.bytes.push(0);
        }
        self.bytes[self.pos / 8] |= ((b & 1) as u8) << (self.pos % 8);
        self.pos += 1;
    }
    fn put(&mut self, v: u32, n: u32) {
        for i in 0..n {
            self.bit(v >> i);
        }
    }
    /// A symbol of VLC table `t` (0..6); an unlisted symbol goes through the escape code.
    fn vlc(&mut self, t: usize, sym: u32) {
        const SIZES: [usize; 6] = [27, 12, 28, 47, 9, 9];
        let first: usize = SIZES[..t].iter().sum();
        let table = &HUFFTAB[first..first + SIZES[t]];
        let mut code = 0u64;
        let (mut hit, mut esc) = (None, None);
        for &[s, len] in table {
            let c = (code >> (32 - u32::from(len))) as u32;
            if u32::from(s) == sym + 1 {
                hit = Some((c, len));
            }
            if s == 0 {
                esc = Some((c, len));
            }
            code += 1u64 << (32 - u32::from(len));
        }
        if let Some((c, len)) = hit {
            for i in (0..len).rev() {
                self.bit(c >> i);
            }
        } else {
            let (c, len) = esc.expect("every table has an escape");
            for i in (0..len).rev() {
                self.bit(c >> i);
            }
            let n = (32 - sym.leading_zeros()).max(1);
            self.put(n - 1, 3);
            self.put(sym, n);
        }
    }
    /// A value written as a prefix-table symbol plus extra bits (`qdmc_get_vlc` with `flag`).
    fn prefixed(&mut self, t: usize, x: u32) {
        let idx = CODE_PREFIX.iter().rposition(|&c| c <= x).unwrap();
        let extra = x - CODE_PREFIX[idx];
        assert!(idx < 4 || extra < 1 << (idx >> 2), "value too large");
        self.vlc(t, idx as u32);
        if idx >> 2 > 0 {
            self.put(extra, (idx >> 2) as u32);
        }
    }
}

/// A well-formed block: noise envelope, then a few tones per group, with a valid checksum.
fn block(rng: &mut Rng, size: usize, channels: usize, frame_bits: u32) -> Vec<u8> {
    let mut w = Writer { bytes: vec![0; 6], pos: 48 };
    let bands = 19; // the decoder reads only as many as its band layout needs; extra bits are ignored
    for _ in 0..channels * bands {
        w.vlc(0, 6 + rng.below(14));
        let mut j = 0;
        while j < 15 {
            let len = 1 + rng.below((15 - j).min(5));
            w.prefixed(1, len - 1);
            w.vlc(0, 4 + rng.below(18));
            j += len;
        }
    }
    let fs = 1u32 << frame_bits;
    for group in 0..5u32 {
        let gs = 1u32 << (frame_bits - group - 1);
        let gb = 4 - group;
        let mut freq_end = 1u32;
        for _ in 0..4 + rng.below(6) {
            let v = rng.below(gs / 3 + 1);
            if freq_end + v + 8 >= gs - 1 {
                break;
            }
            w.prefixed(3, v);
            freq_end += v + 1;
            let mode = if channels > 1 { rng.below(4) } else { 0 };
            if channels > 1 {
                w.put(mode, 2);
            }
            w.vlc(2, 8 + rng.below(8));
            w.put(rng.below(8), 3);
            if mode > 1 {
                w.vlc(4, rng.below(4));
                w.vlc(5, rng.below(4));
            }
            let _ = gb;
        }
        w.prefixed(3, 2 * fs);
    }
    assert!(w.bytes.len() <= size, "payload {} bytes exceeds the block", w.bytes.len());
    let mut b = w.bytes;
    b.resize(size, 0);
    b[..4].copy_from_slice(b"QMC\x01");
    let sum = b[6..].iter().fold(226u16, |s, &x| s.wrapping_add(u16::from(x)));
    b[4..6].copy_from_slice(&sum.to_le_bytes());
    b
}

fn run(channels: u32, rate: u32, bit_rate: u32, blocks: usize, size: usize, seed: u64) {
    let frame_bits = if rate >= 32000 {
        13
    } else if rate >= 16000 {
        12
    } else {
        11
    };
    let sub = (1u32 << frame_bits) >> 5;
    let extra = extradata(channels, rate, bit_rate, sub, size as u32);
    let mut rng = Rng(seed);
    let mut packets = Vec::new();
    while packets.len() < blocks {
        packets.push(block(&mut rng, size, channels as usize, frame_bits));
        let mut probe = Decoder::new(&extra).expect("decoder accepts its own extradata");
        probe.decode(&packets[packets.len() - 1]).expect("well-formed block");
    }
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/fixtures/qdmc");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("c{channels}_r{rate}_b{bit_rate}.mov"));
    std::fs::write(&path, mov(&extra, channels as u16, rate, sub << 5, &packets)).unwrap();
    let ffmpeg = |cpuflags: Option<&str>| -> Option<Vec<i16>> {
        let mut cmd = Command::new("ffmpeg");
        cmd.args(["-v", "error"]);
        if let Some(f) = cpuflags {
            cmd.args(["-cpuflags", f]);
        }
        let out = cmd.arg("-i").arg(&path).args(["-f", "s16le", "-"]).output().ok()?;
        assert!(out.status.success(), "ffmpeg failed: {}", String::from_utf8_lossy(&out.stderr));
        Some(out.stdout.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect())
    };
    let Some(want) = ffmpeg(Some("0")) else {
        eprintln!("skipped: no ffmpeg");
        return;
    };
    let mut dec = Decoder::new(&extra).unwrap();
    let mut got = Vec::new();
    for p in &packets {
        got.extend(dec.decode(p).unwrap());
    }
    assert_eq!(got.len(), want.len(), "sample count");
    let live = want.iter().filter(|&&b| b != 0 && b.unsigned_abs() < 32767).count();
    assert!(live > got.len() / 10, "stream is mostly silent or clipped");
    // bit-exact against ffmpeg's portable C FFT; its SIMD FFT rounds differently by a few LSB
    let first_bad = got.iter().zip(&want).position(|(a, b)| a != b);
    assert!(first_bad.is_none(), "first mismatch at {first_bad:?}");
    if let Some(simd) = ffmpeg(None) {
        let max = got.iter().zip(&simd).map(|(a, b)| (i32::from(*a) - i32::from(*b)).abs()).max().unwrap_or(0);
        eprintln!("ch={channels} rate={rate} br={bit_rate}: {} samples, {live} unclipped, bit-exact; max {max} vs SIMD", got.len());
        assert!(max <= 8, "SIMD ffmpeg differs by {max}");
    }
}

#[test]
fn mono_44100() {
    run(1, 44100, 48000, 6, 1500, 1);
}

#[test]
fn stereo_44100() {
    run(2, 44100, 96000, 6, 1500, 2);
}

#[test]
fn mono_22050_all_band_layouts() {
    for br in [12000, 24000, 36000, 48000, 70000, 200000] {
        run(1, 22050, br, 4, 1500, 3 + u64::from(br));
    }
}

#[test]
fn stereo_11025() {
    run(2, 11025, 32000, 5, 1500, 9);
}
