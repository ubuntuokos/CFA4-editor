//! P4-2: the real pinned `nntc_encode` (CPU backend), built by `workers/texture-nntc/build-nntc.cmake`. Skipped (with a
//! message) unless `CFA4_NNTC` names the worker. The confined run needs `CFA4_TEXTURE_LAUNCHER` too and skips on a kernel
//! without Landlock or seccomp.

use std::fs;
use std::path::{Path, PathBuf};

use cfa4_texture_backend::{CompressionBackend, DecodeRequest, EncodeRequest};
use cfa4_texture_host::Worker;
use cfa4_texture_model::Manifest;
use cfa4_texture_nntc::NntcBackend;
use sha2::{Digest, Sha256};

fn crc32(data: &[u8]) -> u32 {
    let mut c = 0xffff_ffffu32;
    for &b in data {
        c ^= u32::from(b);
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xedb8_8320 ^ (c >> 1) } else { c >> 1 };
        }
    }
    !c
}

fn adler(data: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for &x in data {
        a = (a + u32::from(x)) % 65521;
        b = (b + a) % 65521;
    }
    (b << 16) | a
}

/// An 8-bit RGB PNG with stored (uncompressed) deflate blocks.
fn png(w: u32, h: u32, f: impl Fn(u32, u32) -> [u8; 3]) -> Vec<u8> {
    let mut raw = Vec::new();
    for y in 0..h {
        raw.push(0);
        for x in 0..w {
            raw.extend(f(x, y));
        }
    }
    let mut z = vec![0x78, 0x01];
    let mut chunks = raw.chunks(65535).peekable();
    while let Some(c) = chunks.next() {
        z.push(u8::from(chunks.peek().is_none()));
        z.extend((c.len() as u16).to_le_bytes());
        z.extend((!(c.len() as u16)).to_le_bytes());
        z.extend(c);
    }
    z.extend(adler(&raw).to_be_bytes());
    let chunk = |t: &[u8; 4], d: &[u8]| {
        let mut o = (d.len() as u32).to_be_bytes().to_vec();
        o.extend(t);
        o.extend(d);
        let mut crc = t.to_vec();
        crc.extend(d);
        o.extend(crc32(&crc).to_be_bytes());
        o
    };
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut ihdr = w.to_be_bytes().to_vec();
    ihdr.extend(h.to_be_bytes());
    ihdr.extend([8, 2, 0, 0, 0]);
    out.extend(chunk(b"IHDR", &ihdr));
    out.extend(chunk(b"IDAT", &z));
    out.extend(chunk(b"IEND", &[]));
    out
}

fn hex(b: &[u8]) -> String {
    Sha256::digest(b).iter().map(|x| format!("{x:02x}")).collect()
}

fn setup(name: &str) -> (PathBuf, Vec<PathBuf>, Manifest) {
    let root = std::env::temp_dir().join(format!("cfa4-texture-nntc-real-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("staging")).unwrap();
    let imgs = [png(64, 64, |x, y| [(x * 4) as u8, (y * 4) as u8, ((x + y) * 2) as u8]), png(64, 64, |x, y| [128 + (x % 32) as u8, 128 + (y % 32) as u8, 255])];
    let mut files = Vec::new();
    let mut assets = Vec::new();
    for (i, b) in imgs.iter().enumerate() {
        let p = root.join(format!("s{i}.png"));
        fs::write(&p, b).unwrap();
        assets.push(format!(r#"{{"asset_id":"s{i}","sha256":"{}","width":64,"height":64}}"#, hex(b)));
        files.push(p);
    }
    let json = format!(
        r#"{{"schema_version":3,"material_id":"m","texture_set_id":"m.64","source_assets":[{}],
"channel_semantics":[{{"semantic":"base_color","source_index":0,"source_channel":0,"color_space":"srgb"}},{{"semantic":"normal","source_index":1,"source_channel":0,"color_space":"linear"}}],
"dimensions":{{"width":64,"height":64}},"mip_policy":{{"mode":"full"}},"alpha_mode":"none","normal_map_convention":"direct_x",
"backend_id":"p","backend_kind":"neural","backend_version":"0","encoder_parameters":{{"rounds":2,"jobs":2}},
"payload_uri":"p/a","payload_hash":"{a}","textures":[{{"covers_all_sources":true,"role":"latent0","format":"x","payload_uri":"p/a","payload_hash":"{a}"}}],
"runtime_requirements":{{"decode_mode":"load_time"}},
"fallback_variants":[{{"format":"ktx2_uastc","source_index":0,"payload_uri":"f/0","payload_hash":"{a}"}},{{"format":"ktx2_uastc","source_index":1,"payload_uri":"f/1","payload_hash":"{a}"}}],
"provenance":{{"tool":"t","created_unix_s":1797800000}}}}"#,
        assets.join(","),
        a = "a".repeat(64)
    );
    (root, files, Manifest::from_json(json.as_bytes()).unwrap())
}

fn run(backend: &NntcBackend, name: &str) -> Option<String> {
    let (root, files, manifest) = setup(name);
    let staging = root.join("staging");
    let out = match backend.encode(&EncodeRequest { sources: files, staging_dir: staging.clone(), manifest }) {
        Ok(o) => o,
        Err(e) if e.message.contains("cannot confine") => {
            eprintln!("skipped: this kernel cannot confine ({e})");
            return None;
        }
        Err(e) => panic!("{e}"),
    };
    let report = backend.validate(&out.manifest, &out.payload).unwrap();
    assert!(report.payload_hash_ok && report.decodes, "{:?}", report.notes);
    // P4-3: the CPU reference decode of the real payload (checked against the donor's own reconstruction in the PR report)
    let decoded = root.join("decoded");
    fs::create_dir_all(&decoded).unwrap();
    backend.decode(&DecodeRequest { manifest: out.manifest.clone(), payload: out.payload.clone(), staging_dir: decoded.clone() }).unwrap();
    let mut ppm_hash = String::new();
    for n in 0..2 {
        let ppm = fs::read(decoded.join(format!("nntc_decoded_t{n}.ppm"))).unwrap();
        assert_eq!(ppm.len(), "P6\n64 64\n255\n".len() + 64 * 64 * 3);
        ppm_hash.push_str(&hex(&ppm)[..12]);
    }
    let sizes: Vec<u64> =
        out.manifest.textures.iter().map(|t| fs::metadata(staging.join(Path::new(&t.payload_uri).file_name().unwrap())).unwrap().len()).collect();
    let _ = fs::remove_dir_all(&root);
    Some(format!("{} {sizes:?} {} {ppm_hash}", out.manifest.backend_version, out.manifest.textures[0].payload_hash))
}

#[test]
fn the_real_worker_encodes_a_small_set_and_its_output_passes_the_checks() {
    let Some(exe) = std::env::var_os("CFA4_NNTC").map(PathBuf::from).filter(|p| p.is_file()) else {
        eprintln!("skipped: CFA4_NNTC names no worker (build it with workers/texture-nntc/build-nntc.cmake)");
        return;
    };
    let plain = run(&NntcBackend::new(Worker::at(&exe)), "plain").unwrap();
    eprintln!("unconfined: {plain}");
    // the same input twice gives the same bytes (the donor promises byte-identical output on the CPU backend)
    assert_eq!(run(&NntcBackend::new(Worker::at(&exe)), "again").unwrap(), plain);
    if let Some(l) = std::env::var_os("CFA4_TEXTURE_LAUNCHER").map(PathBuf::from).filter(|p| p.is_file())
        && let Some(confined) = run(&NntcBackend::new(Worker::at(&exe).with_launcher(l)), "confined")
    {
        eprintln!("confined:   {confined}");
        assert_eq!(confined, plain, "confinement must not change the output");
    }
}
