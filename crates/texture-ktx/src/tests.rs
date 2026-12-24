use super::*;
use std::os::unix::fs::PermissionsExt;
use std::time::Duration;

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("cfa4-texture-ktx-test-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

/// A fake `ktx`: `create` writes a file whose text names the file, `validate` answers from `validate_body`.
fn fake(dir: &Path, create_extra: &str, validate_body: &str) -> Worker {
    let p = dir.join("ktx.sh");
    let body = format!(
        "#!/bin/sh\ncase \"$1\" in\ncreate) for last; do :; done\n{create_extra}\nprintf 'KTX2:%s' \"$last\" > \"$last\";;\nvalidate) {validate_body};;\nextract) for last; do :; done; cp \"$(dirname \"$0\")/decoded-$(basename \"$2\" .ktx2).png\" \"$last\";;\n*) echo 'ktx version: v4.4.2';;\nesac\n"
    );
    fs::write(&p, body).unwrap();
    fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
    Worker::at(p).with_timeout(Duration::from_secs(5))
}

const OK: &str = r#"echo '{"valid":true,"messages":[]}'"#;

fn hex(b: &[u8]) -> String {
    Sha256::digest(b).iter().map(|x| format!("{x:02x}")).collect()
}

/// A small 8-bit PNG (grey or RGB); the CRCs are zero because only the fake worker and the crate's own reader see it.
fn tiny_png(w: u32, h: u32, channels: u32, seed: u8) -> Vec<u8> {
    let mut raw = Vec::new();
    for y in 0..h {
        raw.push(0);
        for x in 0..w {
            for c in 0..channels {
                raw.push(u8::try_from((x * 3 + y * 5 + c * 11 + u32::from(seed) * 17) % 256).unwrap());
            }
        }
    }
    let chunk = |kind: &[u8; 4], body: &[u8]| {
        let mut v = u32::try_from(body.len()).unwrap().to_be_bytes().to_vec();
        v.extend_from_slice(kind);
        v.extend_from_slice(body);
        v.extend_from_slice(&[0; 4]);
        v
    };
    let mut ihdr = w.to_be_bytes().to_vec();
    ihdr.extend_from_slice(&h.to_be_bytes());
    ihdr.extend_from_slice(&[8, if channels == 1 { 0 } else { 2 }, 0, 0, 0]);
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    out.extend(chunk(b"IHDR", &ihdr));
    out.extend(chunk(b"IDAT", &miniz_oxide::deflate::compress_to_vec_zlib(&raw, 1)));
    out.extend(chunk(b"IEND", &[]));
    out
}

/// Three source files (colour, DirectX normal, roughness) and the template manifest that describes them.
fn set(dir: &Path, params: &str) -> (Vec<PathBuf>, Manifest) {
    let names = ["color", "normal", "rough"];
    let mut files = Vec::new();
    let mut assets = Vec::new();
    for (i, n) in names.iter().enumerate() {
        let p = dir.join(format!("{n}.png"));
        let bytes = tiny_png(64, 64, if i == 2 { 1 } else { 3 }, u8::try_from(i).unwrap());
        fs::write(&p, &bytes).unwrap();
        assets.push(format!(r#"{{"asset_id":"{n}","sha256":"{}","width":64,"height":64}}"#, hex(&bytes)));
        files.push(p);
        let _ = i;
    }
    let json = format!(
        r#"{{
  "schema_version": 2, "material_id": "paving", "texture_set_id": "paving:1k",
  "source_assets": [{}],
  "channel_semantics": [
    {{"semantic":"base_color","source_index":0,"source_channel":0,"color_space":"srgb"}},
    {{"semantic":"normal","source_index":1,"source_channel":0,"color_space":"linear"}},
    {{"semantic":"roughness","source_index":2,"source_channel":0,"color_space":"linear"}}],
  "dimensions": {{"width":64,"height":64}}, "mip_policy": {{"mode":"full"}},
  "alpha_mode": "none", "normal_map_convention": "direct_x",
  "backend_id": "placeholder", "backend_kind": "conventional", "backend_version": "0",
  "encoder_parameters": {params},
  "payload_uri": "p/0.ktx2", "payload_hash": "{a}",
  "textures": [
    {{"source_index":0,"format":"x","payload_uri":"p/0.ktx2","payload_hash":"{a}"}},
    {{"source_index":1,"format":"x","payload_uri":"p/1.ktx2","payload_hash":"{a}"}},
    {{"source_index":2,"format":"x","payload_uri":"p/2.ktx2","payload_hash":"{a}"}}],
  "runtime_requirements": {{"decode_mode":"load_time","gpu_features":[]}},
  "provenance": {{"tool":"template","created_unix_s":1797800000}}
}}"#,
        assets.join(","),
        a = "a".repeat(64)
    );
    (files, Manifest::from_json(json.as_bytes()).unwrap())
}

fn staging(dir: &Path) -> PathBuf {
    let s = dir.join("staging");
    fs::create_dir_all(&s).unwrap();
    s
}

fn request(files: Vec<PathBuf>, manifest: Manifest, staging: &Path) -> EncodeRequest {
    EncodeRequest { sources: files, staging_dir: staging.to_path_buf(), manifest }
}

fn staged(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    v.sort();
    v
}

#[test]
fn the_descriptor_is_conventional_experimental_and_unverified_on_any_vendor() {
    let d = tmp("desc");
    let b = KtxBackend::probe(fake(&d, "", OK), &staging(&d)).unwrap();
    let desc = b.descriptor();
    assert_eq!((desc.id.as_str(), desc.kind, desc.maturity), ("ktx2", BackendKind::Conventional, Maturity::Experimental));
    assert!(desc.version.contains("v4.4.2") && desc.verified_on.is_empty());
    assert_eq!(desc.channels.len(), 8);
}

#[test]
fn encode_writes_one_ktx2_per_source_and_returns_a_valid_v2_manifest() {
    let d = tmp("ok");
    let b = KtxBackend::new(fake(&d, "", OK), "ktx version: v4.4.2");
    let (files, template) = set(&d, "{}");
    let out = b.encode(&request(files, template, &staging(&d))).unwrap();
    let m = &out.manifest;
    assert_eq!(staged(&d.join("staging")), ["texture-0.ktx2", "texture-1.ktx2", "texture-2.ktx2"]);
    assert_eq!(m.textures.len(), 3);
    assert_eq!(m.backend_id, "ktx2-uastc");
    for (i, t) in m.textures.iter().enumerate() {
        assert_eq!(t.source_index, u32::try_from(i).ok());
        assert_eq!(t.payload_uri, format!("paving_1k/texture-{i}.ktx2"));
        let bytes = fs::read(d.join("staging").join(format!("texture-{i}.ktx2"))).unwrap();
        assert_eq!(t.payload_hash, hex(&bytes));
    }
    assert_eq!((m.payload_uri.as_str(), m.payload_hash.as_str()), (m.textures[0].payload_uri.as_str(), m.textures[0].payload_hash.as_str()));
    assert!(m.quality_metrics.payload_bytes.is_some_and(|n| n > 0));
    assert_eq!(m.provenance.created_unix_s, 1_797_800_000);
    assert!(m.provenance.tool.starts_with("cfa4-texture-ktx "));
    assert!(m.validate().is_ok());
    assert_eq!(out.payload, d.join("staging").join("texture-0.ktx2"));
}

#[test]
fn the_codec_comes_from_the_encoder_parameters_and_unknown_ones_are_refused() {
    let d = tmp("codec");
    let b = KtxBackend::new(fake(&d, "", OK), "v");
    for (params, format) in [
        (r#"{"encode":"etc1s","clevel":2,"qlevel":100}"#, "ktx2-etc1s"),
        (r#"{"encode":"astc","block":"6x6","quality":"fast"}"#, "ktx2-astc-6x6"),
        (r#"{"encode":"uastc","quality":3,"zstd":9}"#, "ktx2-uastc"),
    ] {
        let dd = tmp(&format!("codec-{format}"));
        let (files, template) = set(&dd, params);
        let out = b.encode(&request(files, template, &staging(&dd))).unwrap();
        assert_eq!(out.manifest.backend_id, format, "{params}");
    }
    for bad in [
        r#"{"encode":"zip"}"#,
        r#"{"encode":"uastc","clevel":1}"#,
        r#"{"encode":"uastc","quality":9}"#,
        r#"{"encode":"astc","block":"12x12"}"#,
        r#"{"encode":"astc","quality":"best"}"#,
        r#"{"encode":3}"#,
    ] {
        let dd = tmp("codec-bad");
        let (files, template) = set(&dd, bad);
        let e = b.encode(&request(files, template, &staging(&dd))).unwrap_err();
        assert_eq!(e.code, BackendErrorCode::InvalidInput, "{bad}: {e}");
        assert!(staged(&dd.join("staging")).is_empty(), "{bad}");
    }
}

#[test]
fn a_source_that_does_not_match_its_hash_is_refused_before_anything_is_encoded() {
    let d = tmp("swapped");
    let b = KtxBackend::new(fake(&d, "", OK), "v");
    let (files, template) = set(&d, "{}");
    fs::write(&files[1], b"someone edited this").unwrap();
    let e = b.encode(&request(files, template, &staging(&d))).unwrap_err();
    assert_eq!(e.code, BackendErrorCode::InvalidInput);
    assert!(staged(&d.join("staging")).is_empty());
}

#[test]
fn the_number_of_sources_must_match_the_manifest() {
    let d = tmp("count");
    let b = KtxBackend::new(fake(&d, "", OK), "v");
    let (mut files, template) = set(&d, "{}");
    files.pop();
    assert_eq!(b.encode(&request(files, template, &staging(&d))).unwrap_err().code, BackendErrorCode::InvalidInput);
}

#[test]
fn a_failure_on_a_later_texture_removes_the_files_written_before() {
    let d = tmp("fail-late");
    // the fake worker dies when it is asked for texture-2
    let b = KtxBackend::new(fake(&d, r#"case "$last" in *texture-2*) echo boom >&2; exit 4;; esac"#, OK), "v");
    let (files, template) = set(&d, "{}");
    let e = b.encode(&request(files, template, &staging(&d))).unwrap_err();
    assert_eq!(e.code, BackendErrorCode::ToolFailed, "{e}");
    assert!(staged(&d.join("staging")).is_empty(), "left over: {:?}", staged(&d.join("staging")));
}

#[test]
fn a_texture_the_worker_calls_invalid_is_not_returned_and_leaves_nothing() {
    let d = tmp("invalid");
    let b = KtxBackend::new(fake(&d, "", r#"echo '{"valid":false,"messages":["bad header"]}'; exit 3"#), "v");
    let (files, template) = set(&d, "{}");
    let e = b.encode(&request(files, template, &staging(&d))).unwrap_err();
    assert_eq!(e.code, BackendErrorCode::ToolFailed, "{e}");
    assert!(staged(&d.join("staging")).is_empty());
}

#[test]
fn a_missing_worker_is_a_blocked_runtime_not_a_crash() {
    let d = tmp("missing");
    let b = KtxBackend::new(Worker::at("/nonexistent/ktx"), "v");
    let (files, template) = set(&d, "{}");
    assert_eq!(b.encode(&request(files, template, &staging(&d))).unwrap_err().code, BackendErrorCode::RuntimeBlocked);
}

#[test]
fn decode_is_not_offered() {
    let d = tmp("decode");
    let b = KtxBackend::new(fake(&d, "", OK), "v");
    let (_, template) = set(&d, "{}");
    let e = b.decode(&DecodeRequest { manifest: template, payload: d.join("x"), staging_dir: d.clone() }).unwrap_err();
    assert_eq!(e.code, BackendErrorCode::Unsupported);
}

#[test]
fn validate_checks_the_hash_of_the_named_payload_and_asks_the_worker() {
    let d = tmp("validate");
    let b = KtxBackend::new(fake(&d, "", OK), "v");
    let (files, template) = set(&d, "{}");
    let out = b.encode(&request(files, template, &staging(&d))).unwrap();
    let report = b.validate(&out.manifest, &d.join("staging").join("texture-1.ktx2")).unwrap();
    assert!(report.payload_hash_ok && report.decodes);
    fs::write(d.join("staging").join("texture-1.ktx2"), b"tampered").unwrap();
    let report = b.validate(&out.manifest, &d.join("staging").join("texture-1.ktx2")).unwrap();
    assert!(!report.payload_hash_ok);
    assert_eq!(b.validate(&out.manifest, &d.join("staging").join("other.ktx2")).unwrap_err().code, BackendErrorCode::InvalidInput);
}

fn encoded(d: &Path) -> (KtxBackend, Manifest) {
    let b = KtxBackend::new(fake(d, "", OK), "v");
    let (files, template) = set(d, "{}");
    let out = b.encode(&request(files, template, &staging(d))).unwrap();
    (b, out.manifest)
}

#[test]
fn publish_moves_the_files_and_writes_the_manifest_and_never_overwrites() {
    let d = tmp("publish");
    let (_, m) = encoded(&d);
    let fin = d.join("final");
    fs::create_dir_all(&fin).unwrap();
    publish(&m, &d.join("staging"), &fin).unwrap();
    assert!(staged(&d.join("staging")).is_empty());
    assert_eq!(staged(&fin.join("paving_1k")), ["manifest.json", "texture-0.ktx2", "texture-1.ktx2", "texture-2.ktx2"]);
    let back = Manifest::from_json(&fs::read(fin.join("paving_1k").join("manifest.json")).unwrap()).unwrap();
    assert_eq!(&back, &m);
    // a second publish of the same set finds the destinations taken and changes nothing
    let (_, m2) = encoded(&tmp("publish-again"));
    let before = staged(&fin.join("paving_1k"));
    let e = publish(&m2, &d.join("staging"), &fin).unwrap_err();
    assert_eq!(e.code, BackendErrorCode::InvalidInput);
    assert_eq!(staged(&fin.join("paving_1k")), before);
}

#[test]
fn publish_refuses_a_staged_file_that_changed_and_moves_nothing() {
    let d = tmp("publish-tamper");
    let (_, m) = encoded(&d);
    fs::write(d.join("staging").join("texture-2.ktx2"), b"changed after validation").unwrap();
    let fin = d.join("final");
    fs::create_dir_all(&fin).unwrap();
    assert_eq!(publish(&m, &d.join("staging"), &fin).unwrap_err().code, BackendErrorCode::InvalidInput);
    assert_eq!(staged(&d.join("staging")).len(), 3);
    assert!(staged(&fin).is_empty());
}

#[test]
fn a_failure_after_the_files_moved_puts_them_back() {
    let d = tmp("publish-rollback");
    let (_, m) = encoded(&d);
    let fin = d.join("final");
    // the temporary manifest name is a directory, so the last step fails after every payload has moved
    fs::create_dir_all(fin.join("paving_1k").join("manifest.json.part")).unwrap();
    let e = publish(&m, &d.join("staging"), &fin).unwrap_err();
    assert_eq!(e.code, BackendErrorCode::Internal, "{e}");
    assert_eq!(staged(&d.join("staging")), ["texture-0.ktx2", "texture-1.ktx2", "texture-2.ktx2"]);
    assert_eq!(staged(&fin.join("paving_1k")), ["manifest.json.part"]);
}

#[test]
fn a_manifest_that_does_not_validate_is_never_published() {
    let d = tmp("publish-invalid");
    let (_, mut m) = encoded(&d);
    m.payload_hash = "b".repeat(64);
    let fin = d.join("final");
    fs::create_dir_all(&fin).unwrap();
    assert_eq!(publish(&m, &d.join("staging"), &fin).unwrap_err().code, BackendErrorCode::InvalidInput);
    assert_eq!(staged(&d.join("staging")).len(), 3);
}

/// Encodes the fake set and returns what the quality step needs; `decoded` are the images the fake `extract` serves for
/// `texture-0`, `texture-1`, `texture-2` (`None`: it serves nothing).
fn encoded_set(name: &str, decoded: Option<[Vec<u8>; 3]>) -> (PathBuf, KtxBackend, Vec<PathBuf>, Manifest) {
    let d = tmp(name);
    let b = KtxBackend::new(fake(&d, "", OK), "ktx version: v4.4.2");
    let (files, template) = set(&d, "{}");
    let out = b.encode(&request(files.clone(), template, &staging(&d))).unwrap();
    if let Some(images) = decoded {
        for (i, bytes) in images.iter().enumerate() {
            fs::write(d.join(format!("decoded-texture-{i}.png")), bytes).unwrap();
        }
    }
    (d, b, files, out.manifest)
}

fn sources_as_decoded(files: &[PathBuf]) -> [Vec<u8>; 3] {
    [0, 1, 2].map(|i| fs::read(&files[i]).unwrap())
}

/// `encoded_set` whose fake `extract` serves the sources themselves (a perfect decode).
fn perfect(name: &str) -> (PathBuf, KtxBackend, Vec<PathBuf>, Manifest) {
    let d = tmp(&format!("{name}-probe"));
    let (files, _) = set(&d, "{}");
    let images = sources_as_decoded(&files);
    let _ = fs::remove_dir_all(&d);
    encoded_set(name, Some(images))
}

#[test]
fn quality_fills_one_entry_per_channel_binding_and_leaves_nothing_behind() {
    let (d, b, files, manifest) = perfect("q-ok");
    let before = staged(&d.join("staging"));
    let measured = b.measure_quality(&manifest, &files, &d.join("staging")).unwrap();
    let channels = &measured.quality_metrics.channels;
    assert_eq!(channels.len(), 3);
    let colour = channels.get(&ChannelSemantic::BaseColor).unwrap();
    assert_eq!((colour.psnr_db, colour.delta_e), (Some(100.0), Some(0.0)));
    assert!(colour.ssim.is_some_and(|s| (s - 1.0).abs() < 1e-6));
    assert!(channels.get(&ChannelSemantic::Normal).is_some_and(|m| m.psnr_db == Some(100.0) && m.delta_e.is_none()));
    assert!(channels.get(&ChannelSemantic::Roughness).is_some_and(|m| m.psnr_db == Some(100.0) && m.delta_e.is_none()));
    assert_eq!(staged(&d.join("staging")), before, "the decoded PNG must be removed");
    let mut cleared = measured.clone();
    cleared.quality_metrics.channels.clear();
    assert_eq!(cleared, manifest, "nothing but the channel metrics changes");
}

#[test]
fn quality_failures_are_error_values_and_never_leave_a_temporary_file() {
    // the worker produces no file
    let (d, b, files, manifest) = encoded_set("q-nofile", None);
    let before = staged(&d.join("staging"));
    assert!(b.measure_quality(&manifest, &files, &d.join("staging")).is_err());
    assert_eq!(staged(&d.join("staging")), before);
    // the worker answers something that is not a PNG
    let (d, b, files, manifest) = encoded_set("q-junk", Some([0, 1, 2].map(|_| b"definitely not a png".to_vec())));
    let before = staged(&d.join("staging"));
    let e = b.measure_quality(&manifest, &files, &d.join("staging")).unwrap_err();
    assert_eq!(e.code, BackendErrorCode::InvalidInput, "{e}");
    assert_eq!(staged(&d.join("staging")), before);
    // a decoded image of another size
    let (d, b, files, manifest) = encoded_set("q-size", Some([0, 1, 2].map(|_| tiny_png(32, 32, 3, 0))));
    let before = staged(&d.join("staging"));
    let e = b.measure_quality(&manifest, &files, &d.join("staging")).unwrap_err();
    assert_eq!(e.code, BackendErrorCode::InvalidInput, "{e}");
    assert_eq!(staged(&d.join("staging")), before);
}

#[test]
fn quality_refuses_a_changed_source_a_changed_payload_and_a_wrong_number_of_sources() {
    let (d, b, files, manifest) = perfect("q-guard");
    let staging = d.join("staging");
    assert!(b.measure_quality(&manifest, &files[..2], &staging).is_err());
    let mut edited = fs::read(&files[0]).unwrap();
    edited.push(0);
    fs::write(&files[0], &edited).unwrap();
    assert_eq!(b.measure_quality(&manifest, &files, &staging).unwrap_err().code, BackendErrorCode::InvalidInput);
    let (d, b, files, manifest) = perfect("q-payload");
    fs::write(d.join("staging").join("texture-0.ktx2"), b"changed after the encode").unwrap();
    assert_eq!(b.measure_quality(&manifest, &files, &d.join("staging")).unwrap_err().code, BackendErrorCode::InvalidInput);
    // a whole-set payload has no per-texture source to compare with
    let (d, b, files, mut manifest) = perfect("q-whole");
    for t in &mut manifest.textures {
        t.source_index = None;
        t.covers_all_sources = true;
    }
    manifest.textures.truncate(1);
    assert!(b.measure_quality(&manifest, &files, &d.join("staging")).is_err());
}
