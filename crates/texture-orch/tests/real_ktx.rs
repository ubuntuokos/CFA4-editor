//! The P3b-4b exit test (plan CFA4-TECH-INTEL-TSNC-001, chapter 15): a real `ktx` (set `CFA4_KTX`) takes a PBR set
//! through the orchestrator: a miss encodes, measures, publishes and records; a hit is served with no worker at all.
//! Without the worker the test prints SKIP and passes.

#![allow(clippy::unwrap_used, clippy::cast_possible_truncation)]

use cfa4_texture_host::Worker;
use cfa4_texture_ktx::KtxBackend;
use cfa4_texture_model::Manifest;
use cfa4_texture_orch::{CacheIndex, CachedEntry, OrchError, Orchestrator};
use sha2::{Digest, Sha256};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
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

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("cfa4-texture-orch-real-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn hex(b: &[u8]) -> String {
    Sha256::digest(b).iter().map(|x| format!("{x:02x}")).collect()
}

#[derive(Default)]
struct MemIndex(RefCell<BTreeMap<String, PathBuf>>);

impl CacheIndex for MemIndex {
    fn lookup(&self, key: &str) -> Result<Option<CachedEntry>, OrchError> {
        Ok(self.0.borrow().get(key).map(|p| CachedEntry { manifest_path: p.clone() }))
    }
    fn record(&self, key: &str, manifest_path: &Path, _size_bytes: u64) -> Result<(), OrchError> {
        self.0.borrow_mut().insert(key.to_owned(), manifest_path.to_path_buf());
        Ok(())
    }
    fn forget(&self, key: &str) -> Result<(), OrchError> {
        self.0.borrow_mut().remove(key);
        Ok(())
    }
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

#[test]
fn a_real_set_is_built_once_and_then_served_from_the_cache_without_a_worker() {
    let Some(worker) = real() else { return };
    let d = tmp("once");
    let (paths, data) = write_set(&d, 16);
    let job = template(&data.iter().map(|(n, b)| (*n, b.clone())).collect::<Vec<_>>(), 16, r#"{"encode":"uastc"}"#);
    let (staging, store) = (d.join("staging"), d.join("store"));
    let index = MemIndex::default();

    fs::create_dir_all(d.join("probe")).unwrap();
    let backend = KtxBackend::probe(worker, &d.join("probe")).unwrap_or_else(|e| panic!("{e}"));
    let first = Orchestrator::new(&backend, &index, &staging, &store).run(&job, &paths, &|| false).unwrap();
    assert!(!first.cached);
    assert_eq!(first.manifest.textures.len(), 3);
    assert_eq!(first.manifest.quality_metrics.channels.len(), 3);
    assert!(first.manifest.quality_metrics.channels.values().all(|c| c.psnr_db.is_some_and(|p| p > 10.0)));
    assert!(first.manifest_path.is_file());
    assert_eq!(fs::read_dir(&staging).unwrap().count(), 0);

    // the second run has a worker that does not exist: only a cache hit can succeed
    let dead = KtxBackend::new(Worker::at(d.join("no-such-ktx")), "ktx version: v4.4.2");
    let second = Orchestrator::new(&dead, &index, &staging, &store).run(&job, &paths, &|| false).unwrap();
    assert!(second.cached);
    assert_eq!(second.manifest, first.manifest);
    let _: Manifest = second.manifest;
}
