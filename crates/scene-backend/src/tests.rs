use std::os::unix::fs::PermissionsExt;

use cfa4_render_contracts::ResourceLimits;
use cfa4_scene_job::{Backend as Kind, Rate, SceneFormat};

use super::*;

const SHA: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Dir {
        let d = std::env::temp_dir().join(format!("cfa4-scene-backend-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("out")).unwrap();
        Dir(d)
    }
    fn s(&self, rel: &str) -> String {
        self.0.join(rel).to_string_lossy().into_owned()
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn req(d: &Dir, timeout_ms: u64) -> JobRequest {
    JobRequest {
        version: cfa4_scene_job::JOB_VERSION,
        job: "j".into(),
        backend: Kind::Blender,
        scene: d.s("scene.usd"),
        format: SceneFormat::Usd,
        camera: None,
        first_frame: 1,
        frame_count: 2,
        rate: Rate { num: 24, den: 1 },
        width: 16,
        height: 8,
        aovs: vec![],
        output_dir: d.s("out"),
        limits: ResourceLimits { timeout_ms, max_memory_bytes: 1 << 30, max_threads: 1 },
    }
}

fn paths(d: &Dir) -> PathPolicy {
    PathPolicy { allowed_roots: vec![d.0.to_string_lossy().into_owned()] }
}

fn frame_file(r: &JobRequest, n: u64, w: u32, h: u32) -> String {
    let p = r.frame_path(n).unwrap();
    std::fs::write(&p, exr::header_bytes(w, h)).unwrap();
    p
}

fn script(d: &Dir, body: &str) -> Backend {
    let p = d.0.join("backend.sh");
    std::fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    Backend::new(p, vec![])
}

fn report_line() -> String {
    format!(r#"echo '{{"type":"report","backend":"blender","version":"4.2.0","sha256":"{SHA}"}}'"#)
}

fn frame_line(n: u64, path: &str) -> String {
    format!(r#"echo '{{"type":"frameDone","frame":{n},"path":"{path}"}}'"#)
}

#[test]
fn a_good_backend_gives_checked_frames() {
    let d = Dir::new("good");
    let r = req(&d, 20_000);
    let (p0, p1) = (frame_file(&r, 0, 16, 8), frame_file(&r, 1, 16, 8));
    let b = script(&d, &[report_line(), frame_line(0, &p0), frame_line(1, &p1), r#"echo '{"type":"finished","frames":2}'"#.into()].join("\n"));
    let out = b.run(&r, &paths(&d)).unwrap();
    assert_eq!(out.frames, vec![PathBuf::from(p0), PathBuf::from(p1)]);
    assert_eq!(out.report.version, "4.2.0");
}

#[test]
fn a_wrong_sized_or_fake_frame_is_refused() {
    let d = Dir::new("size");
    let r = req(&d, 20_000);
    let p0 = frame_file(&r, 0, 32, 8);
    let b = script(&d, &[report_line(), frame_line(0, &p0)].join("\n"));
    assert_eq!(b.run(&r, &paths(&d)), Err(JobError::Size { width: 32, height: 8 }));
    // not an EXR at all
    let d = Dir::new("fake");
    let r = req(&d, 20_000);
    let p0 = r.frame_path(0).unwrap();
    std::fs::write(&p0, b"not an exr").unwrap();
    let b = script(&d, &[report_line(), frame_line(0, &p0)].join("\n"));
    assert_eq!(b.run(&r, &paths(&d)), Err(JobError::Protocol));
}

#[test]
fn a_symlink_frame_is_refused() {
    let d = Dir::new("link");
    let r = req(&d, 20_000);
    let target = d.s("secret.exr");
    std::fs::write(&target, exr::header_bytes(16, 8)).unwrap();
    let p0 = r.frame_path(0).unwrap();
    std::os::unix::fs::symlink(&target, &p0).unwrap();
    let b = script(&d, &[report_line(), frame_line(0, &p0)].join("\n"));
    assert_eq!(b.run(&r, &paths(&d)), Err(JobError::Protocol));
}

#[test]
fn a_missing_backend_is_unavailable_and_a_bad_request_never_starts_it() {
    let d = Dir::new("missing");
    let r = req(&d, 1000);
    assert_eq!(Backend::new(d.s("nope"), vec![]).run(&r, &paths(&d)), Err(JobError::Unavailable));
    let mut bad = req(&d, 1000);
    bad.scene = "/etc/passwd".into();
    let b = script(&d, &format!("touch {}", d.s("started")));
    assert_eq!(b.run(&bad, &paths(&d)).map_err(|e| e.code()), Err("VFX-E803"));
    assert!(!d.0.join("started").exists());
}

#[test]
fn a_hanging_backend_times_out_and_is_killed() {
    let d = Dir::new("hang");
    let r = req(&d, 300);
    let b = script(&d, "sleep 30");
    let t = Instant::now();
    assert_eq!(b.run(&r, &paths(&d)), Err(JobError::Timeout));
    assert!(t.elapsed() < Duration::from_secs(10));
}

#[test]
fn crashes_garbage_and_failures_are_errors() {
    let d = Dir::new("bad");
    let r = req(&d, 20_000);
    // exits without a word
    assert_eq!(script(&d, "exit 3").run(&r, &paths(&d)), Err(JobError::Protocol));
    // garbage that looks like JSON
    assert_eq!(script(&d, "echo '{oops'").run(&r, &paths(&d)), Err(JobError::Protocol));
    // a reported failure
    let b = script(&d, &[report_line(), r#"echo '{"type":"failed","message":"render crashed"}'"#.into()].join("\n"));
    assert_eq!(b.run(&r, &paths(&d)), Err(JobError::Backend("render crashed".into())));
    // finished too early
    let b = script(&d, &[report_line(), r#"echo '{"type":"finished","frames":2}'"#.into()].join("\n"));
    assert_eq!(b.run(&r, &paths(&d)), Err(JobError::Protocol));
}

#[test]
fn an_endless_line_is_cut_off() {
    let d = Dir::new("long");
    let r = req(&d, 20_000);
    let b = script(&d, "printf '{'; head -c 200000 /dev/zero | tr '\\0' 'x'; echo");
    assert_eq!(b.run(&r, &paths(&d)), Err(JobError::Protocol));
}

#[test]
fn the_exr_header_check_is_strict() {
    assert_eq!(exr::probe(&exr::header_bytes(16, 8)), Ok(exr::ExrInfo { width: 16, height: 8 }));
    assert_eq!(exr::probe(b"short"), Err(exr::ExrError::Magic));
    let mut deep = exr::header_bytes(4, 4);
    deep[5] |= 0x08; // bit 11: deep
    assert_eq!(exr::probe(&deep), Err(exr::ExrError::Layout));
    let mut multi = exr::header_bytes(4, 4);
    multi[5] |= 0x10; // bit 12: multi-part
    assert_eq!(exr::probe(&multi), Err(exr::ExrError::Layout));
    // truncated header, no data window, inverted window, hostile attribute size
    let full = exr::header_bytes(4, 4);
    assert!(exr::probe(&full[..full.len() - 3]).is_err());
    let mut none = full[..8].to_vec();
    none.push(0);
    assert_eq!(exr::probe(&none), Err(exr::ExrError::Window));
    let mut inv = exr::header_bytes(4, 4);
    let at = inv.len() - 1 - 8;
    inv[at..at + 4].copy_from_slice(&(-5i32).to_le_bytes());
    assert_eq!(exr::probe(&inv), Err(exr::ExrError::Window));
    let mut huge = full[..8].to_vec();
    huge.extend_from_slice(b"x\0y\0");
    huge.extend_from_slice(&i32::MAX.to_le_bytes());
    assert_eq!(exr::probe(&huge), Err(exr::ExrError::Header));
    let mut neg = full[..8].to_vec();
    neg.extend_from_slice(b"x\0y\0");
    neg.extend_from_slice(&(-1i32).to_le_bytes());
    assert_eq!(exr::probe(&neg), Err(exr::ExrError::Header));
    // never a panic on every prefix and on noise
    for n in 0..full.len() {
        let _ = exr::probe(&full[..n]);
    }
    let noise: Vec<u8> = (0..4096u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8).collect();
    let _ = exr::probe(&noise);
}
