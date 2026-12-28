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
            61 => lw * lh,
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
    let rows = 3 * out;
    let zeros = vec!["0"; (rows * 14) as usize].join(",");
    let bias = vec!["0.5"; rows as usize].join(",");
    format!(
        r#"{{"format":"nntc-dds-1","decode":{{"width":{w},"height":{h},"textures_out":{out}}},"block":4,"lod_bias_level1":2,
"textures":[{{"file":"nntc_lat0.dds","level":0,"width":{w},"height":{h},"dxgi_format_id":83,"mip_count":3,"channels_used":2,
"dequantise":{{"kind":"range","lo":[0,0],"hi":[1,1],"levels":255}}}},
{{"file":"nntc_lat1.dds","level":1,"width":{w1},"height":{h1},"dxgi_format_id":28,"mip_count":3,"channels_used":4,
"dequantise":{{"kind":"range","lo":[0,0,0,0],"hi":[1,1,1,1],"levels":255}}}}],
"decoder":{{"type":"bilinear","terms":"a b sc","C0":2,"C1":4,"nin":14,"nout":{rows},"output":"identity","hidden":[],
"layers":[{{"rows":{rows},"cols":14,"weights":[{zeros}],"bias":[{bias}]}}]}}{extra}}}"#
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
fn a_missing_worker_is_runtime_blocked_and_decode_of_nothing_is_an_error() {
    let (f, _) = good("missing");
    let backend = NntcBackend::new(Worker::at(f.root.join("no-such-tool")));
    assert_eq!(backend.encode(&request(&f)).unwrap_err().code, BackendErrorCode::RuntimeBlocked);
    let d = backend.decode(&DecodeRequest { manifest: f.manifest.clone(), payload: f.staging.join(LAT0), staging_dir: f.staging.clone() });
    assert_eq!(d.unwrap_err().code, BackendErrorCode::InvalidInput);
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

/// A 4x4, one-channel-per-level payload whose decode is worked out by hand: level 0 is the BC4 block r0=255, all selectors 0
/// (every texel 255, so s = 1), level 1 is one R8 texel of 0 (c = 0); phi = [c, s, s*c] = [0, 1, 0] and the layer is
/// out0 = 0.5 s, out1 = s + 1 (clamped), out2 = -s: (128, 255, 0) at every texel.
fn tiny_payload() -> (String, Vec<u8>, Vec<u8>) {
    let desc = r#"{"format":"nntc-dds-1","decode":{"width":4,"height":4,"textures_out":1},"block":4,"lod_bias_level1":2,
"textures":[{"file":"nntc_lat0.dds","level":0,"width":4,"height":4,"dxgi_format_id":80,"mip_count":1,"channels_used":1,
"dequantise":{"kind":"range","lo":[0],"hi":[1],"levels":255}},
{"file":"nntc_lat1.dds","level":1,"width":1,"height":1,"dxgi_format_id":61,"mip_count":1,"channels_used":1,
"dequantise":{"kind":"range","lo":[0],"hi":[1],"levels":255}}],
"decoder":{"type":"bilinear","terms":"a b sc","C0":1,"C1":1,"nin":3,"nout":3,"output":"identity","hidden":[],
"layers":[{"rows":3,"cols":3,"weights":[0,0.5,0, 0,1,0, 0,-1,0],"bias":[0,1,0]}]}}"#;
    let mut l0 = dds(4, 4, 80, 1);
    l0[148..].copy_from_slice(&[255, 0, 0, 0, 0, 0, 0, 0]);
    let mut l1 = dds(1, 1, 61, 1);
    l1[148] = 0;
    (desc.to_owned(), l0, l1)
}

#[test]
fn the_reference_decoder_matches_a_hand_computed_payload() {
    let (desc, l0, l1) = tiny_payload();
    let d = decode::decode_mip0(desc.as_bytes(), &l0, &l1).unwrap();
    assert_eq!((d.width, d.height, d.textures.len()), (4, 4, 1));
    assert!(d.textures[0].chunks(3).all(|px| px == [128, 255, 0]));
}

#[test]
fn the_bc4_palette_is_evaluated_in_float_in_both_modes() {
    // r0 > r1: eight values; selector 2 is (6 r0 + r1) / 7, never rounded to a byte first.
    let block = [200u8, 100, 0b0000_0010, 0, 0, 0, 0, 0];
    let v = decode::bc4_value_for_tests(&block, 0).unwrap();
    assert!((v - (6.0 * 200.0 + 100.0) / 7.0).abs() < 1e-12);
    // r0 <= r1: six values, then 0 and 255 at selectors 6 and 7.
    let narrow = [10u8, 20, 0b0011_1110, 0, 0, 0, 0, 0];
    assert_eq!(decode::bc4_value_for_tests(&narrow, 0), Some(0.0));
    assert_eq!(decode::bc4_value_for_tests(&narrow, 1), Some(255.0));
    assert_eq!(decode::bc4_value_for_tests(&narrow, 16), None);
}

#[test]
fn the_reference_decoder_refuses_a_damaged_payload_without_panicking() {
    let (desc, l0, l1) = tiny_payload();
    for cut in [0, 100, 148, l0.len() - 1] {
        assert!(decode::decode_mip0(desc.as_bytes(), &l0[..cut], &l1).is_err(), "level 0 cut at {cut}");
    }
    assert!(decode::decode_mip0(desc.as_bytes(), &l0, &l1[..149 - 1]).is_err());
    for (from, to) in [
        ("\"a b sc\"", "\"b a sc\""),
        ("\"nin\":3", "\"nin\":4"),
        ("\"levels\":255", "\"levels\":7"),
        ("[0,0.5,0,", "[0,0.5,"),
        ("\"bias\":[0,1,0]", "\"bias\":[0,1,1e999]"),
    ] {
        assert!(decode::decode_mip0(desc.replace(from, to).as_bytes(), &l0, &l1).is_err(), "{from} -> {to}");
    }
    // A decoded extent beyond the bound is refused before anything is allocated.
    let huge = desc.replace("\"width\":4,\"height\":4,\"textures_out\"", "\"width\":65536,\"height\":65536,\"textures_out\"");
    assert!(decode::decode_mip0(huge.as_bytes(), &l0, &l1).is_err());
}

#[test]
fn the_backend_decode_writes_one_ppm_per_texture_and_never_overwrites() {
    let (desc, l0, l1) = tiny_payload();
    let root = std::env::temp_dir().join(format!("cfa4-texture-nntc-{}-decode", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let (pay, out) = (root.join("payload"), root.join("out"));
    fs::create_dir_all(&pay).unwrap();
    fs::create_dir_all(&out).unwrap();
    fs::write(pay.join(LAT0), &l0).unwrap();
    fs::write(pay.join(LAT1), &l1).unwrap();
    fs::write(pay.join(DESCRIPTOR), desc).unwrap();
    let (_, backend) = good("decode-unused");
    let manifest = good("decode-m").0.manifest;
    let req = DecodeRequest { manifest, payload: pay.join(LAT0), staging_dir: out.clone() };
    backend.decode(&req).unwrap();
    let ppm = fs::read(out.join("nntc_decoded_t0.ppm")).unwrap();
    assert!(ppm.starts_with(b"P6\n4 4\n255\n") && ppm.len() == 11 + 48);
    assert!(backend.decode(&req).is_err(), "a second decode must not overwrite the first");
    assert_eq!(fs::read(out.join("nntc_decoded_t0.ppm")).unwrap(), ppm);
    let _ = fs::remove_dir_all(&root);
}
