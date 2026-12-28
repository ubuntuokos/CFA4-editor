//! The BC oracle of P3b-4b (plan CFA4-TECH-INTEL-TSNC-001, chapter 15): a real `ktx` (set `CFA4_KTX`) encodes UASTC and
//! transcodes it to BC1, BC3 and BC4; the blocks are decoded by CFA4's own clean-room decoders (`cfa4-hap`, through its public Hap frame decoder), a second,
//! independent reader, and must come out close to the source. Without the worker the test prints SKIP and passes.

#![allow(clippy::unwrap_used, clippy::cast_possible_truncation, clippy::cast_precision_loss)]

use cfa4_hap::Decoder;
use cfa4_texture_host::{BcTarget, Codec, ColorSpace, EncodeParams, Staging, Worker};
use std::fs;
use std::path::PathBuf;
use std::time::Duration;

fn real() -> Option<Worker> {
    let exe = std::env::var_os("CFA4_KTX").map(PathBuf::from).filter(|p| p.is_file());
    let Some(exe) = exe else {
        eprintln!("SKIP: CFA4_KTX does not name a ktx executable");
        return None;
    };
    let mut w = Worker::at(&exe).with_timeout(Duration::from_secs(300));
    if let Some(l) = std::env::var_os("CFA4_TEXTURE_LAUNCHER").map(PathBuf::from).filter(|p| p.is_file()) {
        w = w.with_launcher(l);
    }
    Some(w)
}

fn crc32(data: &[u8]) -> u32 {
    let mut c = 0xffff_ffffu32;
    for &b in data {
        c ^= u32::from(b);
        for _ in 0..8 {
            c = if c & 1 == 1 { 0xedb8_8320 ^ (c >> 1) } else { c >> 1 };
        }
    }
    !c
}

fn chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut v = (data.len() as u32).to_be_bytes().to_vec();
    let body: Vec<u8> = kind.iter().chain(data).copied().collect();
    v.extend(&body);
    v.extend(crc32(&body).to_be_bytes());
    v
}

/// A small RGB PNG written with stored (uncompressed) deflate blocks: no compression library needed.
fn png(w: u32, h: u32, channels: u32) -> Vec<u8> {
    let mut raw = Vec::new();
    for y in 0..h {
        raw.push(0);
        for x in 0..w {
            let px = [(x * 16) as u8, (y * 16) as u8, ((x ^ y) * 8) as u8];
            raw.extend(px.iter().take(channels as usize));
        }
    }
    let mut z = vec![0x78, 0x01];
    let mut chunks = raw.chunks(60_000).peekable();
    while let Some(c) = chunks.next() {
        z.push(u8::from(chunks.peek().is_none()));
        z.extend((c.len() as u16).to_le_bytes());
        z.extend((!(c.len() as u16)).to_le_bytes());
        z.extend(c);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &x in &raw {
        a = (a + u32::from(x)) % 65521;
        b = (b + a) % 65521;
    }
    z.extend(((b << 16) | a).to_be_bytes());
    let mut ihdr = w.to_be_bytes().to_vec();
    ihdr.extend(h.to_be_bytes());
    ihdr.extend([8, if channels == 1 { 0 } else { 2 }, 0, 0, 0]);
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    out.extend(chunk(b"IHDR", &ihdr));
    out.extend(chunk(b"IDAT", &z));
    out.extend(chunk(b"IEND", &[]));
    out
}

/// Level 0 of an uncompressed-supercompression KTX2 file: `(width, height, bytes)`.
fn level0(file: &[u8]) -> (u32, u32, Vec<u8>) {
    let u32_at = |o: usize| u32::from_le_bytes(file[o..o + 4].try_into().unwrap());
    let u64_at = |o: usize| u64::from_le_bytes(file[o..o + 8].try_into().unwrap()) as usize;
    assert_eq!(&file[..12], b"\xABKTX 20\xBB\r\n\x1A\n");
    assert_eq!(u32_at(44), 0, "a transcoded file carries no supercompression");
    let (offset, length) = (u64_at(80), u64_at(88));
    (u32_at(20), u32_at(24), file[offset..offset + length].to_vec())
}

fn psnr(a: &[u8], b: &[u8]) -> f64 {
    assert_eq!(a.len(), b.len());
    let mse = a.iter().zip(b).map(|(x, y)| (f64::from(*x) - f64::from(*y)).powi(2)).sum::<f64>() / a.len() as f64;
    if mse == 0.0 { 100.0 } else { 10.0 * (255.0f64 * 255.0 / mse).log10() }
}

#[test]
fn transcoded_bc1_bc3_and_bc4_decode_with_the_clean_room_decoders_close_to_the_source() {
    let Some(w) = real() else { return };
    let d = std::env::temp_dir().join(format!("cfa4-texture-ktx-bc-oracle-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    let stage = d.join("staging");
    fs::create_dir_all(&stage).unwrap();
    let st = Staging::new(&stage).unwrap();
    for (name, channels, target, floor) in [("bc1", 3u32, BcTarget::Bc1, 18.0), ("bc3", 3, BcTarget::Bc3, 18.0), ("bc4", 1, BcTarget::Bc4, 30.0)] {
        let img = png(16, 16, channels);
        let src = d.join(format!("{name}.png"));
        fs::write(&src, &img).unwrap();
        let params = EncodeParams {
            channels: u8::try_from(channels).unwrap(),
            color_space: ColorSpace::Linear,
            codec: Codec::Uastc { quality: 1, zstd: None },
            mipmaps: false,
        };
        let uastc = w.encode(&src, &st, &format!("{name}-u.ktx2"), &params).unwrap();
        let out = w.transcode(&uastc.path, &st, &format!("{name}-b.ktx2"), target).unwrap();
        let (width, height, blocks) = level0(&fs::read(&out.path).unwrap());
        assert_eq!((width, height), (16, 16));
        let expect = match target {
            BcTarget::Bc1 | BcTarget::Bc4 => 128,
            _ => 256,
        };
        assert_eq!(blocks.len(), expect, "{name}");

        // an uncompressed Hap frame around the blocks: BC1 is Hap1 (0xAB), BC3 is Hap5 (0xAE), BC4 is HapA (0xA1)
        let (fourcc, kind) = match target {
            BcTarget::Bc1 => (*b"Hap1", 0xABu8),
            BcTarget::Bc3 => (*b"Hap5", 0xAE),
            _ => (*b"HapA", 0xA1),
        };
        let len = u32::try_from(blocks.len()).unwrap().to_le_bytes();
        let mut frame = vec![len[0], len[1], len[2], kind];
        frame.extend(&blocks);
        let pic = Decoder::new(fourcc, 16, 16).unwrap().decode(&frame).unwrap();
        assert_eq!(pic.rgba.len(), 16 * 16 * 4);

        let raw = |x: usize, y: usize, c: usize| -> u8 {
            match c {
                0 => (x * 16) as u8,
                1 => (y * 16) as u8,
                _ => ((x ^ y) * 8) as u8,
            }
        };
        let n = channels as usize;
        let mut decoded = vec![0u8; 16 * 16 * n];
        let mut source = vec![0u8; decoded.len()];
        for y in 0..16 {
            for x in 0..16 {
                for c in 0..n {
                    // BC4 carries one channel (HapA decodes it to a grey matte, the value in every colour channel)
                    decoded[(y * 16 + x) * n + c] = pic.rgba[(y * 16 + x) * 4 + c];
                    source[(y * 16 + x) * n + c] = raw(x, y, c);
                }
            }
        }
        let p = psnr(&source, &decoded);
        eprintln!("{name}: PSNR {p:.2} dB");
        assert!(p >= floor, "{name}: PSNR {p:.2} dB is below {floor} dB");
    }
}
