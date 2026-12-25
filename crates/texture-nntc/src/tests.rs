use super::*;
use std::os::unix::fs::PermissionsExt;

fn hex_of(bytes: &[u8]) -> String {
    hex(bytes)
}

/// A DX10 DDS file: header, then every mip level zero-filled to the exact size.
fn dds(w: u32, h: u32, dxgi: u32, mips: u32) -> Vec<u8> {
    let mut b = vec![0u8; 148];
    let put = |b: &mut Vec<u8>, at: usize, v: u32| b[at..at + 4].copy_from_slice(&v.to_le_bytes());
    put(&mut b, 0, 0x2053_4444);
    put(&mut b, 4, 124);
    put(&mut b, 12, h);
    put(&mut b, 16, w);
    put(&mut b, 28, mips);
    put(&mut b, 84, 0x3031_5844);
    put(&mut b, 128, dxgi);
    put(&mut b, 132, 3);
    put(&mut b, 140, 1);
    let (mut lw, mut lh) = (u64::from(w), u64::from(h));
    for _ in 0..mips {
        let bytes = match dxgi {
            83 => lw.div_ceil(4) * lh.div_ceil(4) * 16,
            80 => lw.div_ceil(4) * lh.div_ceil(4) * 8,
            _ => lw * lh * 4,
        };
        b.extend(std::iter::repeat_n(0xa5u8, usize::try_from(bytes).unwrap()));
        lw = (lw / 2).max(1);
        lh = (lh / 2).max(1);
    }
    b
}

fn descriptor(w: u32, h: u32, out: u32, extra: &str) -> String {
    let (w1, h1) = ((w / 4).max(1), (h / 4).max(1));
    format!(
        r#"{{"format":"nntc-dds-1","decode":{{"width":{w},"height":{h},"textures_out":{out}}},"block":4,"lod_bias_level1":2,
"textures":[{{"file":"nntc_lat0.dds","level":0,"width":{w},"height":{h},"dxgi_format_id":83,"mip_count":3}},
{{"file":"nntc_lat1.dds","level":1,"width":{w1},"height":{h1},"dxgi_format_id":28,"mip_count":3}}],
"decoder":{{"type":"bilinear","output":"identity","hidden":[]}}{extra}}}"#
    )
}

struct Fixture {
    root: PathBuf,
    sources: Vec<PathBuf>,
    manifest: Manifest,
    staging: PathBuf,
}

fn fixture(name: &str, w: u32, h: u32, lat0: &[u8], lat1: &[u8], desc: &str, exit: i32) -> (Fixture, NntcBackend) {
    let root = std::env::temp_dir().join(format!("cfa4-texture-nntc-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let fix = root.join("fixed");
    fs::create_dir_all(&fix).unwrap();
    fs::write(fix.join(LAT0), lat0).unwrap();
    fs::write(fix.join(LAT1), lat1).unwrap();
    fs::write(fix.join(DESCRIPTOR), desc).unwrap();
    // a stand-in for `nntc_encode`: finds `-o PATH` and copies the prepared files beside it
    let script = root.join("nntc_encode");
    fs::write(
        &script,
        format!(
            "#!/bin/sh\nwhile [ $# -gt 0 ]; do if [ \"$1\" = \"-o\" ]; then out=\"$2\"; fi; shift; done\nif [ {exit} -ne 0 ]; then echo 'boom: bad input' >&2; exit {exit}; fi\ncp {fix}/{LAT0} {fix}/{LAT1} \"$(dirname \"$out\")\"/\ncp {fix}/{DESCRIPTOR} \"$out\"\n",
            fix = fix.display()
        ),
    )
    .unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    let mut sources = Vec::new();
    let mut assets = Vec::new();
    for (i, n) in ["color", "normal", "rough"].iter().enumerate() {
        let p = root.join(format!("{n}.png"));
        let bytes = vec![u8::try_from(i).unwrap(); 32];
        fs::write(&p, &bytes).unwrap();
        assets.push(format!(r#"{{"asset_id":"{n}","sha256":"{}","width":{w},"height":{h}}}"#, hex_of(&bytes)));
        sources.push(p);
    }
    let json = format!(
        r#"{{
  "schema_version": 3, "material_id": "paving", "texture_set_id": "paving:1k",
  "source_assets": [{assets}],
  "channel_semantics": [
    {{"semantic":"base_color","source_index":0,"source_channel":0,"color_space":"srgb"}},
    {{"semantic":"normal","source_index":1,"source_channel":0,"color_space":"linear"}},
    {{"semantic":"roughness","source_index":2,"source_channel":0,"color_space":"linear"}}],
  "dimensions": {{"width":{w},"height":{h}}}, "mip_policy": {{"mode":"full"}},
  "alpha_mode": "none", "normal_map_convention": "direct_x",
  "backend_id": "placeholder", "backend_kind": "neural", "backend_version": "0",
  "encoder_parameters": {{}},
  "payload_uri": "p/a", "payload_hash": "{a}",
  "textures": [{{"covers_all_sources":true,"role":"latent0","format":"x","payload_uri":"p/a","payload_hash":"{a}"}}],
  "runtime_requirements": {{"decode_mode":"load_time","gpu_features":[]}},
  "fallback_variants": [
    {{"format":"ktx2_uastc","source_index":0,"payload_uri":"f/0.ktx2","payload_hash":"{b}"}},
    {{"format":"ktx2_uastc","source_index":1,"payload_uri":"f/1.ktx2","payload_hash":"{b}"}},
    {{"format":"ktx2_uastc","source_index":2,"payload_uri":"f/2.ktx2","payload_hash":"{b}"}}],
  "provenance": {{"tool":"template","created_unix_s":1797800000}}
}}"#,
        assets = assets.join(","),
        a = "a".repeat(64),
        b = "b".repeat(64)
    );
    let manifest = Manifest::from_json(json.as_bytes()).unwrap();
    let staging = root.join("staging");
    fs::create_dir_all(&staging).unwrap();
    (Fixture { root, sources, manifest, staging }, NntcBackend::new(Worker::at(script)))
}

fn good(name: &str) -> (Fixture, NntcBackend) {
    fixture(name, 64, 64, &dds(64, 64, 83, 3), &dds(16, 16, 28, 3), &descriptor(64, 64, 3, ""), 0)
}

fn request(f: &Fixture) -> EncodeRequest {
    EncodeRequest { sources: f.sources.clone(), staging_dir: f.staging.clone(), manifest: f.manifest.clone() }
}

fn staged(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    v.sort();
    v
}

#[test]
fn a_good_run_writes_three_files_and_a_valid_neural_manifest() {
    let (f, backend) = good("good");
    let out = backend.encode(&request(&f)).unwrap();
    assert_eq!(staged(&f.staging), vec![DESCRIPTOR, LAT0, LAT1]);
    let m = &out.manifest;
    assert_eq!((m.backend_id.as_str(), m.backend_kind, m.schema_version), ("nntc", BackendKind::Neural, SCHEMA_VERSION));
    assert_eq!(m.textures.iter().map(|t| t.role).collect::<Vec<_>>(), vec![Some(PayloadRole::Latent0), Some(PayloadRole::Latent1), Some(PayloadRole::Params)]);
    assert!(m.textures.iter().all(|t| t.covers_all_sources && t.payload_uri.starts_with("paving_1k/")));
    assert_eq!(m.payload_uri, m.textures[0].payload_uri);
    assert_eq!(m.fallback_variants.len(), 3, "the template's fallbacks are kept");
    assert_eq!(m.provenance.donor_commit.as_deref(), Some(DONOR_COMMIT));
    assert_eq!(out.payload, f.staging.join(LAT0));
    m.validate().unwrap();
    // the files on disk match the manifest, and the report says so
    let report = backend.validate(m, &out.payload).unwrap();
    assert!(report.payload_hash_ok && report.decodes, "{:?}", report.notes);
    let _ = fs::remove_dir_all(&f.root);
}

#[test]
fn a_changed_file_fails_the_hash_check_and_a_broken_one_the_structure_check() {
    let (f, backend) = good("tamper");
    let out = backend.encode(&request(&f)).unwrap();
    let mut bytes = fs::read(f.staging.join(LAT1)).unwrap();
    bytes[200] ^= 1;
    fs::write(f.staging.join(LAT1), &bytes).unwrap();
    assert!(!backend.validate(&out.manifest, &out.payload).unwrap().payload_hash_ok);
    fs::write(f.staging.join(LAT1), &bytes[..bytes.len() - 1]).unwrap();
    let report = backend.validate(&out.manifest, &out.payload).unwrap();
    assert!(!report.decodes && !report.payload_hash_ok);
    let _ = fs::remove_dir_all(&f.root);
}

#[test]
fn the_request_is_refused_before_the_worker_runs() {
    let (mut f, backend) = good("refuse");
    let ok = f.manifest.clone();
    f.manifest.fallback_variants.clear();
    // a neural manifest without a fallback does not even parse as valid, so build the refusal from the struct
    assert_eq!(backend.encode(&request(&f)).unwrap_err().code, BackendErrorCode::InvalidInput);
    f.manifest = ok.clone();
    f.manifest.encoder_parameters.insert("c0".into(), ParamValue::Int(3));
    assert_eq!(backend.encode(&request(&f)).unwrap_err().code, BackendErrorCode::Unsupported);
    f.manifest.encoder_parameters.clear();
    f.manifest.encoder_parameters.insert("bogus".into(), ParamValue::Int(1));
    assert_eq!(backend.encode(&request(&f)).unwrap_err().code, BackendErrorCode::InvalidInput);
    f.manifest.encoder_parameters.clear();
    f.manifest.encoder_parameters.insert("rounds".into(), ParamValue::Int(100_000));
    assert_eq!(backend.encode(&request(&f)).unwrap_err().code, BackendErrorCode::InvalidInput);
    f.manifest = ok.clone();
    f.manifest.channel_semantics[0].source_channel = 3;
    assert_eq!(backend.encode(&request(&f)).unwrap_err().code, BackendErrorCode::Unsupported);
    f.manifest = ok;
    fs::write(&f.sources[1], b"changed").unwrap();
    assert_eq!(backend.encode(&request(&f)).unwrap_err().code, BackendErrorCode::InvalidInput);
    assert!(staged(&f.staging).is_empty(), "nothing was written");
    let _ = fs::remove_dir_all(&f.root);
}

#[test]
fn a_failing_or_lying_worker_is_an_error_value_and_leaves_nothing_behind() {
    // exit code
    let (f, backend) = fixture("exit", 64, 64, &dds(64, 64, 83, 3), &dds(16, 16, 28, 3), &descriptor(64, 64, 3, ""), 3);
    let e = backend.encode(&request(&f)).unwrap_err();
    assert_eq!(e.code, BackendErrorCode::ToolFailed);
    assert!(e.message.contains("boom"), "{e}");
    assert!(staged(&f.staging).is_empty());
    // a truncated level-0 file, a wrong DXGI format, a wrong extent, a descriptor for another size, a hidden layer, two files
    let short = {
        let mut d = dds(64, 64, 83, 3);
        d.pop();
        d
    };
    for (name, lat0, lat1, desc, code) in [
        ("short", short, dds(16, 16, 28, 3), descriptor(64, 64, 3, ""), BackendErrorCode::ToolFailed),
        ("format", dds(64, 64, 80, 3), dds(16, 16, 28, 3), descriptor(64, 64, 3, ""), BackendErrorCode::ToolFailed),
        ("extent", dds(32, 32, 83, 3), dds(16, 16, 28, 3), descriptor(64, 64, 3, ""), BackendErrorCode::ToolFailed),
        ("size", dds(32, 32, 83, 3), dds(8, 8, 28, 3), descriptor(32, 32, 3, ""), BackendErrorCode::InvalidInput),
        ("count", dds(64, 64, 83, 3), dds(16, 16, 28, 3), descriptor(64, 64, 2, ""), BackendErrorCode::ToolFailed),
        (
            "hidden",
            dds(64, 64, 83, 3),
            dds(16, 16, 28, 3),
            descriptor(64, 64, 3, "").replace(r#""hidden":[]"#, r#""hidden":[1]"#),
            BackendErrorCode::ToolFailed,
        ),
        (
            "two",
            dds(64, 64, 83, 3),
            dds(16, 16, 28, 3),
            descriptor(64, 64, 3, "").replace(r#""level":0,"#, r#""level":0,"files":[],"#),
            BackendErrorCode::Unsupported,
        ),
        ("name", dds(64, 64, 83, 3), dds(16, 16, 28, 3), descriptor(64, 64, 3, "").replace("nntc_lat1.dds", "../x.dds"), BackendErrorCode::ToolFailed),
        ("json", dds(64, 64, 83, 3), dds(16, 16, 28, 3), "{".to_owned(), BackendErrorCode::ToolFailed),
    ] {
        let (f, backend) = fixture(name, 64, 64, &lat0, &lat1, &desc, 0);
        let e = backend.encode(&request(&f)).unwrap_err();
        assert_eq!(e.code, code, "{name}: {e}");
        assert!(staged(&f.staging).is_empty(), "{name}: leftovers {:?}", staged(&f.staging));
        let _ = fs::remove_dir_all(&f.root);
    }
}

#[test]
fn a_missing_worker_is_runtime_blocked_and_decode_is_not_offered_yet() {
    let (f, _) = good("missing");
    let backend = NntcBackend::new(Worker::at(f.root.join("no-such-tool")));
    assert_eq!(backend.encode(&request(&f)).unwrap_err().code, BackendErrorCode::RuntimeBlocked);
    let d = backend.decode(&DecodeRequest { manifest: f.manifest.clone(), payload: f.staging.join(LAT0), staging_dir: f.staging.clone() });
    assert_eq!(d.unwrap_err().code, BackendErrorCode::Unsupported);
    let _ = fs::remove_dir_all(&f.root);
}

#[test]
fn the_descriptor_reader_never_panics_on_hostile_input() {
    for bytes in [&b""[..], b"[]", b"null", b"{\"format\":5}", b"{\"format\":\"nntc-dds-1\",\"decode\":{\"width\":-1}}", &[0xff; 64]] {
        assert!(layout::read_descriptor(bytes).is_err());
    }
    let huge = descriptor(1 << 20, 4, 3, "");
    assert!(layout::read_descriptor(huge.as_bytes()).is_err());
    for cut in 0..40 {
        let d = dds(8, 8, 83, 2);
        let _ = layout::check_dds(&d[..d.len().min(cut * 8)], &serde_json::json!({}), 8, 8);
    }
}
