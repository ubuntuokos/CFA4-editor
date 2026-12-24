//! The P3b exit test (plan CFA4-TECH-INTEL-TSNC-001, chapter 15): a real `ktx` (set `CFA4_KTX`) takes one full PBR set
//! (colour, DirectX normal, roughness) through encode, validation, manifest, publication and read-back. Without the
//! worker the tests print SKIP and pass, like the host crate's.

#![allow(clippy::unwrap_used, clippy::cast_possible_truncation)]

use cfa4_texture_backend::{BackendErrorCode, CompressionBackend, EncodeRequest};
use cfa4_texture_host::Worker;
use cfa4_texture_ktx::{KtxBackend, publish};
use cfa4_texture_model::{ChannelSemantic, Manifest};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

fn real() -> Option<(Worker, PathBuf)> {
    let exe = std::env::var_os("CFA4_KTX").map(PathBuf::from).filter(|p| p.is_file());
    let Some(exe) = exe else {
        eprintln!("SKIP: CFA4_KTX does not name a ktx executable");
        return None;
    };
    let mut w = Worker::at(&exe).with_timeout(Duration::from_secs(300));
    if let Some(l) = std::env::var_os("CFA4_TEXTURE_LAUNCHER").map(PathBuf::from).filter(|p| p.is_file()) {
        w = w.with_launcher(l);
    }
    Some((w, exe))
}

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("cfa4-texture-ktx-real-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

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

fn template(files: &[(&str, Vec<u8>)], size: u32, params: &str) -> Manifest {
    let assets: Vec<String> = files.iter().map(|(n, b)| format!(r#"{{"asset_id":"{n}","sha256":"{}","width":{size},"height":{size}}}"#, hex(b))).collect();
    let a = "a".repeat(64);
    let json = format!(
        r#"{{"schema_version":2,"material_id":"paving","texture_set_id":"paving.1k","source_assets":[{}],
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

fn write_set(dir: &Path, size: u32) -> (Vec<PathBuf>, Vec<(&'static str, Vec<u8>)>) {
    let data = [("color", png(size, size, 3)), ("normal", png(size, size, 3)), ("rough", png(size, size, 1))];
    let mut paths = Vec::new();
    for (n, b) in &data {
        let p = dir.join(format!("{n}.png"));
        fs::write(&p, b).unwrap();
        paths.push(p);
    }
    (paths, data.to_vec())
}

fn names(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    v.sort();
    v
}

#[test]
fn a_full_pbr_set_goes_through_encode_validate_manifest_publish_and_read_back() {
    let Some((worker, _)) = real() else { return };
    for params in [r#"{}"#, r#"{"encode":"etc1s"}"#, r#"{"encode":"astc","block":"4x4","quality":"fast"}"#] {
        let d = tmp("pbr");
        let staging = d.join("staging");
        fs::create_dir_all(&staging).unwrap();
        let backend = KtxBackend::probe(worker.clone(), &staging).unwrap();
        assert!(backend.descriptor().version.contains("4.4.2"), "{}", backend.descriptor().version);
        let (paths, data) = write_set(&d, 16);
        let out = backend.encode(&EncodeRequest { sources: paths.clone(), staging_dir: staging.clone(), manifest: template(&data, 16, params) }).unwrap();
        assert_eq!(out.manifest.textures.len(), 3, "{params}");
        // every texture validates and matches its hash
        for t in &out.manifest.textures {
            let file = staging.join(t.payload_uri.rsplit('/').next().unwrap());
            let r = backend.validate(&out.manifest, &file).unwrap();
            assert!(r.payload_hash_ok && r.decodes, "{params}: {:?}", r.notes);
        }
        // the sources are unchanged
        for ((n, bytes), p) in data.iter().zip(&paths) {
            assert_eq!(&fs::read(p).unwrap(), bytes, "{n} changed");
        }
        // the quality step: three channel bindings measured, no temporary file left, nothing else in the manifest changed
        let measured = backend.measure_quality(&out.manifest, &paths, &staging).unwrap();
        assert_eq!(names(&staging), ["texture-0.ktx2", "texture-1.ktx2", "texture-2.ktx2"], "{params}: the decoded PNGs must be removed");
        assert_eq!(measured.quality_metrics.channels.len(), 3, "{params}");
        let colour_psnr = measured.quality_metrics.channels.get(&ChannelSemantic::BaseColor).and_then(|m| m.psnr_db).unwrap();
        for (semantic, m) in &measured.quality_metrics.channels {
            let psnr = m.psnr_db.unwrap_or(f64::NAN);
            assert!(psnr > 10.0 && psnr <= 100.0, "{params} {semantic:?}: PSNR {psnr}");
            assert_eq!(m.delta_e.is_some(), semantic.is_colour(), "{params} {semantic:?}");
            eprintln!("{params} {semantic:?}: {m:?}");
        }
        assert!(colour_psnr.is_finite());
        let mut unchanged = measured.clone();
        unchanged.quality_metrics.channels.clear();
        assert_eq!(unchanged, out.manifest, "{params}: only the channel metrics may differ");
        let fin = d.join("final");
        fs::create_dir_all(&fin).unwrap();
        publish(&measured, &staging, &fin).unwrap();
        assert!(names(&staging).is_empty(), "{params}");
        assert_eq!(names(&fin.join("paving.1k")), ["manifest.json", "texture-0.ktx2", "texture-1.ktx2", "texture-2.ktx2"], "{params}");
        // read back: the manifest parses and every published file still has its hash and validates
        let back = Manifest::from_json(&fs::read(fin.join("paving.1k").join("manifest.json")).unwrap()).unwrap();
        assert_eq!(back, measured);
        for t in &back.textures {
            let file = fin.join(&t.payload_uri);
            assert_eq!(hex(&fs::read(&file).unwrap()), t.payload_hash);
            let r = backend.validate(&back, &file).unwrap();
            assert!(r.payload_hash_ok && r.decodes, "{params}");
        }
        eprintln!("{params}: {} bytes", back.quality_metrics.payload_bytes.unwrap_or(0));
    }
}

#[test]
fn a_hostile_source_with_the_right_hash_fails_cleanly_and_leaves_no_file() {
    let Some((worker, _)) = real() else { return };
    let d = tmp("hostile");
    let staging = d.join("staging");
    fs::create_dir_all(&staging).unwrap();
    let backend = KtxBackend::new(worker, "ktx version: v4.4.2");
    let (mut paths, mut data) = write_set(&d, 16);
    // the second source is garbage, but its hash is the one in the manifest: the worker has to refuse it
    data[1].1 = b"\x89PNG\r\n\x1a\nthis is not an image".to_vec();
    fs::write(&paths[1], &data[1].1).unwrap();
    let e =
        backend.encode(&EncodeRequest { sources: std::mem::take(&mut paths), staging_dir: staging.clone(), manifest: template(&data, 16, "{}") }).unwrap_err();
    assert!(matches!(e.code, BackendErrorCode::ToolFailed | BackendErrorCode::InvalidInput), "{e}");
    assert!(names(&staging).is_empty(), "left over: {:?}", names(&staging));
}

#[test]
fn the_quality_step_refuses_a_changed_source_or_payload_and_leaves_no_temporary_file() {
    let Some((worker, _)) = real() else { return };
    let d = tmp("quality-refuse");
    let staging = d.join("staging");
    fs::create_dir_all(&staging).unwrap();
    let backend = KtxBackend::new(worker, "ktx version: v4.4.2");
    let (paths, data) = write_set(&d, 16);
    let out = backend.encode(&EncodeRequest { sources: paths.clone(), staging_dir: staging.clone(), manifest: template(&data, 16, "{}") }).unwrap();
    // a source that is not the one the manifest describes
    let mut swapped = data[0].1.clone();
    swapped.push(0);
    fs::write(&paths[0], &swapped).unwrap();
    let e = backend.measure_quality(&out.manifest, &paths, &staging).unwrap_err();
    assert_eq!(e.code, BackendErrorCode::InvalidInput, "{e}");
    fs::write(&paths[0], &data[0].1).unwrap();
    // a payload edited after the encode
    let victim = staging.join("texture-1.ktx2");
    let mut bytes = fs::read(&victim).unwrap();
    bytes.push(0);
    fs::write(&victim, &bytes).unwrap();
    let e = backend.measure_quality(&out.manifest, &paths, &staging).unwrap_err();
    assert_eq!(e.code, BackendErrorCode::InvalidInput, "{e}");
    assert_eq!(names(&staging), ["texture-0.ktx2", "texture-1.ktx2", "texture-2.ktx2"], "no temporary PNG may stay behind");
}
