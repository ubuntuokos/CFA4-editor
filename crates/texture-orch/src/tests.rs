use super::*;
use cfa4_texture_host::Worker;
use std::cell::{Cell, RefCell};
use std::os::unix::fs::PermissionsExt;
use std::time::Duration;

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("cfa4-texture-orch-test-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn hex_of(b: &[u8]) -> String {
    hex(&Sha256::digest(b))
}

const OK: &str = r#"echo '{"valid":true,"messages":[]}'"#;

/// A fake `ktx` that counts its `create` calls in `creates.log` and serves `decoded-texture-<i>.png` on `extract`.
fn fake(dir: &Path) -> Worker {
    let p = dir.join("ktx.sh");
    let body = format!(
        "#!/bin/sh\ncase \"$1\" in\ncreate) for last; do :; done\necho x >> \"$(dirname \"$0\")/creates.log\"\nprintf 'KTX2:%s' \"$last\" > \"$last\";;\nvalidate) {OK};;\nextract) for last; do :; done; cp \"$(dirname \"$0\")/decoded-$(basename \"$2\" .ktx2).png\" \"$last\";;\n*) echo 'ktx version: v4.4.2';;\nesac\n"
    );
    fs::write(&p, body).unwrap();
    fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
    Worker::at(p).with_timeout(Duration::from_secs(10))
}

fn creates(dir: &Path) -> usize {
    fs::read_to_string(dir.join("creates.log")).map_or(0, |t| t.lines().count())
}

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

/// Sources, their decoded twins for the fake `extract` (a perfect decode) and the template manifest.
fn job(dir: &Path, params: &str) -> (Vec<PathBuf>, Manifest) {
    let names = ["color", "normal", "rough"];
    let mut files = Vec::new();
    let mut assets = Vec::new();
    for (i, n) in names.iter().enumerate() {
        let p = dir.join(format!("{n}.png"));
        let bytes = tiny_png(64, 64, if i == 2 { 1 } else { 3 }, u8::try_from(i).unwrap());
        fs::write(&p, &bytes).unwrap();
        fs::write(dir.join(format!("decoded-texture-{i}.png")), &bytes).unwrap();
        assets.push(format!(r#"{{"asset_id":"{n}","sha256":"{}","width":64,"height":64}}"#, hex_of(&bytes)));
        files.push(p);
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

#[derive(Default)]
struct MemIndex {
    entries: RefCell<BTreeMap<String, (PathBuf, u64)>>,
    fail_record: Cell<bool>,
}

impl CacheIndex for MemIndex {
    fn lookup(&self, key: &str) -> Result<Option<CachedEntry>, OrchError> {
        Ok(self.entries.borrow().get(key).map(|(p, _)| CachedEntry { manifest_path: p.clone() }))
    }
    fn record(&self, key: &str, manifest_path: &Path, size_bytes: u64) -> Result<(), OrchError> {
        if self.fail_record.get() {
            return Err(OrchError::Cache("index down".into()));
        }
        self.entries.borrow_mut().insert(key.to_owned(), (manifest_path.to_path_buf(), size_bytes));
        Ok(())
    }
    fn forget(&self, key: &str) -> Result<(), OrchError> {
        self.entries.borrow_mut().remove(key);
        Ok(())
    }
}

fn names(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(dir).map(|r| r.map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect()).unwrap_or_default();
    v.sort();
    v
}

struct Rig {
    dir: PathBuf,
    backend: KtxBackend,
    files: Vec<PathBuf>,
    template: Manifest,
    index: MemIndex,
}

impl Rig {
    fn new(name: &str) -> Self {
        let dir = tmp(name);
        let backend = KtxBackend::new(fake(&dir), "ktx version: v4.4.2");
        let (files, template) = job(&dir, "{}");
        Self { dir, backend, files, template, index: MemIndex::default() }
    }
    fn orch(&self) -> Orchestrator<'_, MemIndex> {
        Orchestrator::new(&self.backend, &self.index, self.dir.join("staging"), self.dir.join("store"))
    }
}

fn never() -> bool {
    false
}

#[test]
fn the_key_is_tex_and_64_hex_digits_and_ignores_the_creation_time() {
    let r = Rig::new("key-shape");
    let k = cache_key(&r.template).unwrap();
    assert!(k.starts_with("tex:") && key_hex(&k).is_ok());
    let mut later = r.template.clone();
    later.provenance.created_unix_s += 99;
    later.provenance.tool = "other".into();
    later.payload_hash = "b".repeat(64);
    assert_eq!(cache_key(&later).unwrap(), k, "provenance and the placeholder payload do not decide the output");
}

#[test]
fn the_key_changes_with_every_input_that_changes_the_output() {
    let r = Rig::new("key-sens");
    let base = cache_key(&r.template).unwrap();
    let mut seen = vec![base.clone()];
    let mut vary = |f: &dyn Fn(&mut Manifest)| {
        let mut m = r.template.clone();
        f(&mut m);
        let k = cache_key(&m).unwrap();
        assert!(!seen.contains(&k), "key collision");
        seen.push(k);
    };
    vary(&|m| m.backend_version = "1".into());
    vary(&|m| m.material_id = "other".into());
    vary(&|m| m.source_assets[0].sha256 = "c".repeat(64));
    vary(&|m| m.alpha_mode = AlphaMode::Straight);
    vary(&|m| m.normal_map_convention = NormalConvention::OpenGl);
    vary(&|m| m.dimensions.width = 32);
    vary(&|m| {
        m.encoder_parameters.insert("quality".into(), ParamValue::Int(3));
    });
    vary(&|m| {
        m.channel_semantics.pop();
    });
}

#[test]
fn a_bad_key_is_refused_before_it_names_a_directory() {
    for bad in
        ["", "tex:", "tex:../../etc", "tex:ABCDEF", &format!("tex:{}", "g".repeat(64)), &format!("x:{}", "a".repeat(64)), &format!("tex:{}", "a".repeat(63))]
    {
        assert!(key_hex(bad).is_err(), "{bad}");
    }
}

#[test]
fn a_miss_encodes_measures_publishes_and_records_and_a_hit_encodes_nothing() {
    let r = Rig::new("miss-hit");
    let first = r.orch().run(&r.template, &r.files, &never).unwrap();
    assert!(!first.cached);
    assert_eq!(creates(&r.dir), 3);
    assert_eq!(first.manifest.textures.len(), 3);
    assert_eq!(first.manifest.quality_metrics.channels.len(), 3, "quality is measured before the entry is recorded");
    assert!(first.manifest_path.starts_with(r.dir.join("store").join(key_hex(&first.key).unwrap())));
    assert!(first.manifest_path.is_file());
    assert_eq!(names(&r.dir.join("staging")), Vec::<String>::new(), "the staging directory is gone");
    assert_eq!(r.index.entries.borrow().len(), 1);
    assert!(r.index.entries.borrow()[&first.key].1 > 0);

    let second = r.orch().run(&r.template, &r.files, &never).unwrap();
    assert!(second.cached);
    assert_eq!(creates(&r.dir), 3, "a hit runs no worker");
    assert_eq!(second.manifest, first.manifest);
}

#[test]
fn a_damaged_cached_payload_is_forgotten_and_rebuilt() {
    let r = Rig::new("damaged");
    let first = r.orch().run(&r.template, &r.files, &never).unwrap();
    let payload = first.manifest_path.parent().unwrap().join("texture-1.ktx2");
    fs::write(&payload, b"bit rot").unwrap();
    let again = r.orch().run(&r.template, &r.files, &never).unwrap();
    assert!(!again.cached);
    assert_eq!(creates(&r.dir), 6);
    assert_eq!(fs::read(&payload).unwrap(), fs::read(again.manifest_path.parent().unwrap().join("texture-1.ktx2")).unwrap());
    assert_ne!(fs::read(&payload).unwrap(), b"bit rot");
    assert_eq!(r.index.entries.borrow().len(), 1);
}

#[test]
fn an_entry_that_points_outside_its_own_directory_is_not_trusted() {
    let r = Rig::new("outside");
    let first = r.orch().run(&r.template, &r.files, &never).unwrap();
    let elsewhere = r.dir.join("elsewhere");
    fs::create_dir_all(&elsewhere).unwrap();
    fs::copy(&first.manifest_path, elsewhere.join(MANIFEST_FILE)).unwrap();
    r.index.entries.borrow_mut().insert(first.key.clone(), (elsewhere.join(MANIFEST_FILE), 1));
    let again = r.orch().run(&r.template, &r.files, &never).unwrap();
    assert!(!again.cached);
}

#[test]
fn an_unfinished_leftover_directory_without_an_entry_is_cleared() {
    let r = Rig::new("leftover");
    let key = cache_key(&r.template).unwrap();
    let dir = r.dir.join("store").join(key_hex(&key).unwrap());
    fs::create_dir_all(dir.join("paving_1k")).unwrap();
    fs::write(dir.join("paving_1k").join("texture-0.ktx2"), b"half").unwrap();
    let out = r.orch().run(&r.template, &r.files, &never).unwrap();
    assert!(!out.cached && out.manifest_path.is_file());
}

fn assert_nothing_left(r: &Rig) {
    assert_eq!(names(&r.dir.join("staging")), Vec::<String>::new());
    assert_eq!(names(&r.dir.join("store")), Vec::<String>::new());
    assert!(r.index.entries.borrow().is_empty());
}

#[test]
fn cancelling_at_each_stage_leaves_nothing_behind() {
    for stop_at in 0..3usize {
        let r = Rig::new(&format!("cancel-{stop_at}"));
        let calls = Cell::new(0usize);
        let cancel = || {
            let n = calls.get();
            calls.set(n + 1);
            n >= stop_at
        };
        let err = r.orch().run(&r.template, &r.files, &cancel).unwrap_err();
        assert!(matches!(err, OrchError::Cancelled), "{err}");
        assert_nothing_left(&r);
    }
}

#[test]
fn a_failing_index_removes_what_was_published() {
    let r = Rig::new("record-fails");
    r.index.fail_record.set(true);
    let err = r.orch().run(&r.template, &r.files, &never).unwrap_err();
    assert!(matches!(err, OrchError::Cache(_)), "{err}");
    assert_eq!(names(&r.dir.join("staging")), Vec::<String>::new());
    let key = cache_key(&r.template).unwrap();
    assert!(!r.dir.join("store").join(key_hex(&key).unwrap()).exists());
    assert!(r.index.entries.borrow().is_empty());
}

#[test]
fn a_changed_source_is_an_error_and_leaves_nothing_behind() {
    let r = Rig::new("bad-source");
    fs::write(&r.files[0], b"not the registered source").unwrap();
    assert!(r.orch().run(&r.template, &r.files, &never).is_err());
    assert_nothing_left(&r);
}

#[test]
fn a_different_parameter_is_a_different_entry() {
    let r = Rig::new("two-entries");
    let a = r.orch().run(&r.template, &r.files, &never).unwrap();
    let mut other = r.template.clone();
    other.encoder_parameters.insert("quality".into(), ParamValue::Int(3));
    let b = r.orch().run(&other, &r.files, &never).unwrap();
    assert_ne!(a.key, b.key);
    assert_eq!(r.index.entries.borrow().len(), 2);
    assert!(!b.cached);
}

/// P4-4: a neural job end to end with the real pinned `nntc_encode` (`CFA4_NNTC`; skipped without it) and the fake KTX2 worker.
fn neural_rig(name: &str) -> Option<(Rig, NntcBackend)> {
    let exe = std::env::var_os("CFA4_NNTC").map(PathBuf::from).filter(|p| p.is_file())?;
    let mut r = Rig::new(name);
    r.template.schema_version = cfa4_texture_model::SCHEMA_VERSION;
    r.template.backend_kind = cfa4_texture_model::BackendKind::Neural;
    r.template.backend_id = "nntc".into();
    r.template.encoder_parameters.insert("fallback.encode".into(), ParamValue::Text("uastc".into()));
    r.template.encoder_parameters.insert("jobs".into(), ParamValue::Int(1));
    Some((r, NntcBackend::new(Worker::at(exe).with_timeout(Duration::from_secs(120)))))
}

#[test]
fn a_neural_job_publishes_the_nntc_payload_and_its_ktx2_fallback_together() {
    let Some((r, nntc)) = neural_rig("neural") else {
        eprintln!("skipped: CFA4_NNTC names no worker");
        return;
    };
    let orch = r.orch().with_neural(&nntc);
    let out = orch.run_neural(&r.template, &r.files, &never).unwrap();
    assert!(!out.cached && out.key.starts_with("tex:"));
    let m = &out.manifest;
    assert_eq!(m.backend_kind, cfa4_texture_model::BackendKind::Neural);
    assert_eq!((m.textures.len(), m.fallback_variants.len()), (3, 3), "three NNTC files, one KTX2 fallback per source");
    for (uri, hash) in m.textures.iter().map(|t| (&t.payload_uri, &t.payload_hash)).chain(m.fallback_variants.iter().map(|f| (&f.payload_uri, &f.payload_hash)))
    {
        let file = out.manifest_path.parent().unwrap().parent().unwrap().join(uri);
        assert_eq!(&hex_of(&fs::read(&file).unwrap()), hash, "{uri}");
    }
    // the NNTC decode is measured per channel; the fake KTX2 decode is perfect, so the fallback is at the PSNR cap
    assert_eq!(m.quality_metrics.channels.len(), 3);
    assert!(m.quality_metrics.channels.values().all(|c| c.psnr_db.is_some_and(|p| p > 10.0)));
    assert_eq!(out.fallback_channels.len(), 3);
    let (p, pkg) = (m.quality_metrics.payload_bytes.unwrap(), m.quality_metrics.package_bytes.unwrap());
    assert!(p > 0 && pkg > p);
    assert!(!names(&r.dir.join("staging")).iter().any(|n| n.starts_with("job-")), "no staging directory is left");
    // a second run is a validated hit and encodes nothing
    let encodes = creates(&r.dir);
    let again = orch.run_neural(&r.template, &r.files, &never).unwrap();
    assert!(again.cached && again.manifest == out.manifest);
    assert_eq!(creates(&r.dir), encodes);
    // a damaged fallback file makes the entry stale: it is forgotten and rebuilt
    let fb = out.manifest_path.parent().unwrap().parent().unwrap().join(&m.fallback_variants[0].payload_uri);
    fs::write(&fb, b"damaged").unwrap();
    assert!(!orch.run_neural(&r.template, &r.files, &never).unwrap().cached);
}

#[test]
fn a_cancelled_or_unprepared_neural_job_leaves_nothing_behind() {
    let Some((r, nntc)) = neural_rig("neural-cancel") else {
        eprintln!("skipped: CFA4_NNTC names no worker");
        return;
    };
    for n in 1..=5u32 {
        let calls = Cell::new(0u32);
        let cancel = || {
            calls.set(calls.get() + 1);
            calls.get() >= n
        };
        let orch = r.orch().with_neural(&nntc);
        assert!(matches!(orch.run_neural(&r.template, &r.files, &cancel), Err(OrchError::Cancelled)), "cancelled at check {n}");
        assert_nothing_left(&r);
    }
    // without `with_neural`, and with a conventional template, the job is refused before anything runs
    assert!(matches!(r.orch().run_neural(&r.template, &r.files, &never), Err(OrchError::Invalid(_))));
    let mut conventional = r.template.clone();
    conventional.backend_kind = cfa4_texture_model::BackendKind::Conventional;
    assert!(matches!(r.orch().with_neural(&nntc).run_neural(&conventional, &r.files, &never), Err(OrchError::Invalid(_))));
}
