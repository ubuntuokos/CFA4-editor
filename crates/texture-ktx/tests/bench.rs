//! The P3c measuring tool (plan CFA4-TECH-INTEL-TSNC-001, chapter 14, P3-M4): encodes one synthetic PBR set (colour,
//! normal, roughness) per codec and size with a real `ktx` and prints one JSON line per run: encode time, the size of
//! the KTX2 files, the quality step's time and the per-channel PSNR/SSIM/CIEDE2000. Ignored by default, because it
//! takes minutes at 4 K; the numbers that count come from the reference machine (R8.5), run like this:
//!
//! ```text
//! CFA4_KTX=/path/to/ktx CFA4_TEXTURE_LAUNCHER=target/release/cfa4-texture-launch \
//!   /usr/bin/time -v cargo test -p cfa4-texture-ktx --release --test bench -- --ignored --nocapture
//! ```
//!
//! `CFA4_BENCH_SIZES` (default `1024,2048,4096`) lists the edge lengths. The peak memory of the worker is read from the
//! `time -v` summary (this test cannot read a child's high-water mark without `unsafe`). Upload time and VRAM are
//! measured by the GPU tests of `cfa4-gpu` on the same machine.

#![allow(clippy::unwrap_used, clippy::cast_possible_truncation)]

use cfa4_texture_backend::{CompressionBackend, EncodeRequest};
use cfa4_texture_host::Worker;
use cfa4_texture_ktx::KtxBackend;
use cfa4_texture_model::Manifest;
use sha2::{Digest, Sha256};
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

fn hex(b: &[u8]) -> String {
    Sha256::digest(b).iter().map(|x| format!("{x:02x}")).collect()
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

fn png(w: u32, h: u32, channels: u32) -> Vec<u8> {
    let mut raw = Vec::new();
    for y in 0..h {
        raw.push(0);
        for x in 0..w {
            // a smooth ramp plus a deterministic per-pixel hash, so the encoders meet real detail, not a flat gradient
            let n = (x.wrapping_mul(0x9e37_79b1) ^ y.wrapping_mul(0x85eb_ca6b)).wrapping_mul(0xc2b2_ae35) >> 27;
            let px = [((x >> 4) as u8).wrapping_add(n as u8), ((y >> 4) as u8).wrapping_add(n as u8), (((x ^ y) >> 3) as u8).wrapping_add(n as u8)];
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

fn template(files: &[(&str, Vec<u8>)], size: u32, params: &str) -> Manifest {
    let assets: Vec<String> = files.iter().map(|(n, b)| format!(r#"{{"asset_id":"{n}","sha256":"{}","width":{size},"height":{size}}}"#, hex(b))).collect();
    let a = "a".repeat(64);
    let json = format!(
        r#"{{"schema_version":2,"material_id":"paving","texture_set_id":"bench","source_assets":[{}],
"channel_semantics":[
 {{"semantic":"base_color","source_index":0,"source_channel":0,"color_space":"srgb"}},
 {{"semantic":"normal","source_index":1,"source_channel":0,"color_space":"linear"}},
 {{"semantic":"roughness","source_index":2,"source_channel":0,"color_space":"linear"}}],
"dimensions":{{"width":{size},"height":{size}}},"mip_policy":{{"mode":"full"}},"alpha_mode":"none","normal_map_convention":"direct_x",
"backend_id":"placeholder","backend_kind":"conventional","backend_version":"0","encoder_parameters":{params},
"payload_uri":"p/0.ktx2","payload_hash":"{a}",
"textures":[{{"source_index":0,"format":"x","payload_uri":"p/0.ktx2","payload_hash":"{a}"}},
 {{"source_index":1,"format":"x","payload_uri":"p/1.ktx2","payload_hash":"{a}"}},
 {{"source_index":2,"format":"x","payload_uri":"p/2.ktx2","payload_hash":"{a}"}}],
"runtime_requirements":{{"decode_mode":"load_time","gpu_features":[]}},"provenance":{{"tool":"t","created_unix_s":1797800000}}}}"#,
        assets.join(",")
    );
    Manifest::from_json(json.as_bytes()).unwrap()
}

/// A JSON number, or `null` for a metric that does not apply to the channel.
fn json(v: Option<f64>) -> String {
    v.map_or_else(|| "null".into(), |x| format!("{x:.6}"))
}

#[test]
#[ignore = "a measurement, not a check: run it on the reference machine (see the module documentation)"]
fn measure_encode_and_quality_per_codec_and_size() {
    let Some(exe) = std::env::var_os("CFA4_KTX").map(PathBuf::from).filter(|p| p.is_file()) else {
        eprintln!("SKIP: CFA4_KTX does not name a ktx executable");
        return;
    };
    let mut worker = Worker::at(&exe).with_timeout(Duration::from_secs(3600));
    if let Some(l) = std::env::var_os("CFA4_TEXTURE_LAUNCHER").map(PathBuf::from).filter(|p| p.is_file()) {
        worker = worker.with_launcher(l);
    }
    let sizes: Vec<u32> = std::env::var("CFA4_BENCH_SIZES")
        .unwrap_or_else(|_| "1024,2048,4096".into())
        .split(',')
        .filter_map(|s| s.trim().parse().ok())
        .filter(|&s| s >= 16 && s % 4 == 0 && s <= 8192)
        .collect();
    let codecs = [("uastc", r#"{"encode":"uastc"}"#), ("etc1s", r#"{"encode":"etc1s"}"#), ("astc4x4", r#"{"encode":"astc","block":"4x4","quality":"medium"}"#)];
    let root = std::env::temp_dir().join(format!("cfa4-texture-bench-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    for size in sizes {
        let dir = root.join(size.to_string());
        let staging = dir.join("staging");
        fs::create_dir_all(&staging).unwrap();
        let data = [("color", png(size, size, 3)), ("normal", png(size, size, 3)), ("rough", png(size, size, 1))];
        let mut paths = Vec::new();
        for (n, b) in &data {
            let p = dir.join(format!("{n}.png"));
            fs::write(&p, b).unwrap();
            paths.push(p);
        }
        let source_bytes: usize = data.iter().map(|(_, b)| b.len()).sum();
        let backend = KtxBackend::probe(worker.clone(), &staging).unwrap();
        for (name, params) in codecs {
            let started = Instant::now();
            let out = backend.encode(&EncodeRequest { sources: paths.clone(), staging_dir: staging.clone(), manifest: template(&data, size, params) });
            let encode_s = started.elapsed().as_secs_f64();
            let out = match out {
                Ok(o) => o,
                Err(e) => {
                    println!(r#"{{"size":{size},"codec":"{name}","error":"{e}"}}"#);
                    continue;
                }
            };
            let ktx2_bytes: u64 =
                out.manifest.textures.iter().filter_map(|t| fs::metadata(staging.join(t.payload_uri.rsplit('/').next()?)).ok()).map(|m| m.len()).sum();
            let started = Instant::now();
            let measured = backend.measure_quality(&out.manifest, &paths, &staging);
            let quality_s = started.elapsed().as_secs_f64();
            let channels = match &measured {
                Ok(m) => m
                    .quality_metrics
                    .channels
                    .iter()
                    .map(|(k, v)| format!(r#""{k:?}":{{"psnr_db":{},"ssim":{},"delta_e":{}}}"#, json(v.psnr_db), json(v.ssim), json(v.delta_e)))
                    .collect::<Vec<_>>()
                    .join(","),
                Err(e) => format!(r#""error":"{e}""#),
            };
            println!(
                r#"{{"size":{size},"codec":"{name}","source_png_bytes":{source_bytes},"ktx2_bytes":{ktx2_bytes},"encode_s":{encode_s:.3},"quality_s":{quality_s:.3},"channels":{{{channels}}}}}"#
            );
            // the next run starts from an empty staging directory
            for e in fs::read_dir(&staging).unwrap().flatten() {
                let _ = fs::remove_file(e.path());
            }
        }
    }
    let _ = fs::remove_dir_all(&root);
}
