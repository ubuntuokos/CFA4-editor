//! `security.status` (CFA4-SECURITY-001 B1) and engine self-confinement (phase B3).
//!
//! `cfa4-cli serve` calls [`confine_engine`] at start-up, after the project is loaded and before
//! the serve loop starts threads. When the kernel lacks Landlock or seccomp the engine keeps
//! running and [`status`] reports what is missing (never crash). A profile violation is `EPERM`.

use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::Session;

/// What start-up confinement did, for logs and `security.status`.
#[derive(Clone, Debug)]
pub struct ConfineReport {
    /// The engine profile was applied (strictly, or best-effort after a missing protection).
    pub applied: bool,
    /// Strict mode was used.
    pub strict: bool,
    /// Why confinement fell back, if it did.
    pub fallback: Option<String>,
}

/// The paths of this session that the process profiles are built from.
pub fn context(s: &Session) -> cfa4_sandbox::Context {
    context_with(s, None)
}

/// Like [`context`], with the data directory `serve` uses for preferences, logs and auto-save.
pub fn context_with(s: &Session, data_dir: Option<&Path>) -> cfa4_sandbox::Context {
    let parent = |p: &Path| p.parent().filter(|d| !d.as_os_str().is_empty()).map(PathBuf::from);
    let mut project_dirs: Vec<PathBuf> = s.path.as_deref().map(Path::new).and_then(parent).into_iter().collect();
    let mut media = Vec::new();
    for item in s.project.items.values() {
        let Some(clip) = item.as_media() else { continue };
        let cfa4_project::MediaRef::File { path } = &clip.media else { continue };
        let p = PathBuf::from(path);
        if let Some(dir) = parent(&p)
            && !media.contains(&dir)
        {
            media.push(dir);
        }
        if !media.contains(&p) {
            media.push(p);
        }
    }
    let data = data_dir.map(PathBuf::from).or_else(|| s.prefs_path.as_deref().and_then(parent));
    if let Some(d) = &data
        && !project_dirs.contains(d)
    {
        // preferences and logs live next to the data directory
        project_dirs.push(d.clone());
    }
    let mut helper_exes = Vec::new();
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        for name in ["cfa4-media-host", "cfa4-fetch"] {
            let p = dir.join(name);
            if p.is_file() {
                helper_exes.push(p);
            }
        }
        helper_exes.push(exe);
    }
    let mut font_dirs = Vec::new();
    if let Some(v) = std::env::var_os("CFA4_FONTS_DIR").filter(|v| !v.is_empty()) {
        font_dirs.extend(std::env::split_paths(&v));
    }
    let runtime_dir =
        std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).filter(|p| p.is_absolute()).or_else(|| Some(PathBuf::from("/dev/shm")).filter(|p| p.is_dir()));
    let config_dir = s.prefs_path.as_deref().and_then(parent).or_else(|| data.clone());
    // frame rings, a private temp dir, the PostgreSQL Unix socket — never all of `/tmp`
    let private_tmp = std::env::temp_dir().join("cfa4");
    let _ = std::fs::create_dir_all(&private_tmp);
    for extra in [private_tmp, PathBuf::from("/dev/shm"), PathBuf::from("/var/run/postgresql")] {
        if extra.is_dir() && !project_dirs.contains(&extra) {
            project_dirs.push(extra);
        }
    }
    cfa4_sandbox::Context {
        project_dirs,
        media,
        cache_dir: data.clone().or_else(|| Some(std::env::temp_dir())),
        config_dir,
        font_dirs,
        runtime_dir,
        helper_exes,
        app_dirs: data.into_iter().collect(),
        ..cfa4_sandbox::Context::default()
    }
}

/// The engine's `security.status`.
pub fn status(s: &Session) -> Value {
    cfa4_sandbox::status(&context(s))
}

/// Apply the engine profile (B3). Strict when the kernel offers Landlock ABI ≥ 3 and seccomp;
/// otherwise apply what the kernel has (`Mode::Unprotected`) and report the fallback. Never panics.
pub fn confine_engine(s: &Session, data_dir: Option<&Path>) -> ConfineReport {
    let ctx = context_with(s, data_dir);
    let profile = cfa4_sandbox::Profile::for_process(cfa4_sandbox::ProcessKind::Engine, &ctx);
    let support = cfa4_sandbox::probe();
    let gaps = cfa4_sandbox::missing(&profile, &support);
    if gaps.is_empty() {
        match cfa4_sandbox::apply(&profile, cfa4_sandbox::Mode::Strict) {
            Ok(_) => ConfineReport { applied: true, strict: true, fallback: None },
            Err(cfa4_sandbox::SandboxError::AlreadyApplied(_)) => ConfineReport { applied: true, strict: true, fallback: None },
            Err(e) => fallback_apply(&profile, format!("strict confinement failed: {e}")),
        }
    } else {
        fallback_apply(&profile, format!("kernel lacks {}", gaps.join(", ")))
    }
}

fn fallback_apply(profile: &cfa4_sandbox::Profile, why: String) -> ConfineReport {
    match cfa4_sandbox::apply(profile, cfa4_sandbox::Mode::Unprotected) {
        Ok(_) => ConfineReport { applied: true, strict: false, fallback: Some(why) },
        Err(cfa4_sandbox::SandboxError::AlreadyApplied(_)) => ConfineReport { applied: true, strict: false, fallback: Some(why) },
        Err(e) => ConfineReport { applied: false, strict: false, fallback: Some(format!("{why}; unprotected apply: {e}")) },
    }
}

/// Download `files` into `dir` through the confined `cfa4-fetch` process (plan D5): the engine
/// opens no connection to the internet itself. `progress` gets `(bytes done, bytes total, file)`
/// and returns false to cancel. Each file is `(name, https url, SHA-256, size)`.
pub fn download(
    dir: &std::path::Path,
    files: impl IntoIterator<Item = (String, String, String, u64)>,
    progress: &mut dyn FnMut(u64, u64, &str) -> bool,
) -> std::result::Result<(), String> {
    download_with_hosts(dir, files, None, progress)
}

/// The hosts a Whisper model download may reach: the `allowed_hosts` of the validated
/// `download:hf-openai-whisper` descriptor (plan DP-10), never a second list.
pub fn whisper_allowed_hosts() -> std::result::Result<Vec<String>, String> {
    cfa4_external::speech::hf_openai_whisper().map(|d| d.allowed_hosts).map_err(|e| {
        let reasons: Vec<String> = e.iter().map(ToString::to_string).collect();
        format!("{}: {}", cfa4_external::speech::HF_OPENAI_WHISPER_ID, reasons.join("; "))
    })
}

/// [`download`] for the Whisper speech models, limited to [`whisper_allowed_hosts`] (every URL and
/// redirect is checked by `cfa4-fetch`).
pub fn download_whisper(
    dir: &std::path::Path,
    files: impl IntoIterator<Item = (String, String, String, u64)>,
    progress: &mut dyn FnMut(u64, u64, &str) -> bool,
) -> std::result::Result<(), String> {
    download_with_hosts(dir, files, Some(whisper_allowed_hosts()?), progress)
}

fn download_with_hosts(
    dir: &std::path::Path,
    files: impl IntoIterator<Item = (String, String, String, u64)>,
    allowed_hosts: Option<Vec<String>>,
    progress: &mut dyn FnMut(u64, u64, &str) -> bool,
) -> std::result::Result<(), String> {
    let req = request(dir, files, allowed_hosts)?;
    let program = cfa4_fetch_client::locate().ok_or_else(|| cfa4_fetch_client::FetchError::NotFound.to_string())?;
    cfa4_fetch_client::run(&program, &[], &req, progress).map_err(|e| e.to_string())
}

/// The download request, checked before any process starts.
fn request(
    dir: &std::path::Path,
    files: impl IntoIterator<Item = (String, String, String, u64)>,
    allowed_hosts: Option<Vec<String>>,
) -> std::result::Result<cfa4_fetch_client::Request, String> {
    use cfa4_fetch_client::{FileSpec, Request};
    let files = files.into_iter().map(|(name, url, sha256, size)| FileSpec { name, url, sha256, size }).collect();
    // a relative data directory (CFA4_DATA_DIR=./data) is taken from the working directory; the
    // downloader wants an absolute target and still refuses one with `..`
    let dir = std::path::absolute(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let req = Request { kind: cfa4_fetch_client::Kind::Download, url: None, dir, files, allowed_hosts };
    req.validate()?;
    Ok(req)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::Session;

    #[test]
    fn security_status_reports_support_and_profiles() {
        let mut s = Session::default();
        let v = s.execute("security.status", json!({})).unwrap();
        assert!(v["support"]["landlockAbi"].is_u64(), "{v}");
        assert!(v["support"]["seccomp"].is_boolean());
        let kinds: Vec<&str> = v["processes"].as_array().unwrap().iter().filter_map(|p| p["kind"].as_str()).collect();
        assert_eq!(
            kinds,
            [
                "qtGui",
                "engine",
                "mediaHost",
                "studioHost",
                "ioHost",
                "browserSource",
                "fetch",
                "pluginHost",
                "modelConverter",
                "account",
                "mediaOps",
                "agentHost"
            ]
        );
        // in-process Session tests do not confine; `cfa4-cli serve` does (phase B3)
        assert!(v["self"]["kind"].is_null());
        // hostile parameters are ignored, never a crash
        assert!(s.execute("security.status", json!({"kind": [1, 2], "x": null})).is_ok());
        assert!(s.history.undo.is_empty(), "a query changes nothing");
    }

    #[test]
    fn security_status_names_the_project_directory() {
        let mut s = Session { path: Some("/work/film/film.fcproj".into()), ..Session::default() };
        let v = s.execute("security.status", json!({})).unwrap();
        let engine = v["processes"].as_array().unwrap().iter().find(|p| p["kind"] == "engine").unwrap();
        assert_eq!(engine["write"][0], "/work/film", "{engine}");
        assert_eq!(engine["network"]["kind"], "loopback");
    }

    #[test]
    fn engine_context_lists_project_media_directories() {
        let s = Session { path: Some("/work/film/film.fcproj".into()), ..Session::default() };
        let ctx = super::context(&s);
        assert!(ctx.project_dirs.iter().any(|p| p.as_os_str() == "/work/film"), "{ctx:?}");
    }

    const CHILD: &str = "CFA4_ENGINE_SANDBOX_CHILD";

    #[cfg(target_os = "linux")]
    #[test]
    fn engine_profile_refuses_ssh_with_eperm() {
        let root = std::env::temp_dir().join(format!("cfa4-engine-b3-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("home/.ssh")).unwrap();
        std::fs::create_dir_all(root.join("project")).unwrap();
        std::fs::write(root.join("home/.ssh/id_ed25519"), b"secret").unwrap();
        std::fs::write(root.join("project/film.fcproj"), b"{}").unwrap();
        let exe = std::env::current_exe().unwrap();
        let out = std::process::Command::new(exe)
            .args(["security::tests::child_engine_confined", "--exact", "--nocapture", "--test-threads=1"])
            .env(CHILD, &root)
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&out.stdout);
        let stderr = String::from_utf8_lossy(&out.stderr);
        let _ = std::fs::remove_dir_all(&root);
        if stdout.contains("SKIP:") {
            eprintln!("engine sandbox skipped: {stdout}");
            return;
        }
        assert!(out.status.success(), "{stdout}\n{stderr}");
        assert!(stdout.contains("CHILD-OK"), "{stdout}\n{stderr}");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn child_engine_confined() {
        let Some(root) = std::env::var_os(CHILD) else { return };
        let root = std::path::PathBuf::from(root);
        let mut s = Session { path: Some(root.join("project/film.fcproj").to_string_lossy().into_owned()), ..Session::default() };
        s.prefs_path = Some(root.join("project/preferences.json"));
        let report = super::confine_engine(&s, Some(&root.join("project")));
        if !report.applied {
            println!("SKIP: {}", report.fallback.unwrap_or_default());
            return;
        }
        assert!(std::fs::read(root.join("project/film.fcproj")).is_ok(), "the project stays readable");
        let denied = std::fs::read(root.join("home/.ssh/id_ed25519")).expect_err("~/.ssh");
        assert_eq!(denied.kind(), std::io::ErrorKind::PermissionDenied, "{denied}");
        let st = super::status(&s);
        assert_eq!(st["self"]["kind"], "engine", "{st}");
        println!("CHILD-OK");
    }

    #[test]
    fn whisper_downloads_are_limited_to_the_descriptor_hosts() {
        let hosts = super::whisper_allowed_hosts().unwrap();
        assert_eq!(hosts, cfa4_external::speech::hf_openai_whisper().unwrap().allowed_hosts);
        assert!(hosts.contains(&"huggingface.co".to_string()));
        let file = |url: &str| vec![("model.safetensors".to_string(), url.to_string(), "a".repeat(64), 1)];
        let dir = std::env::temp_dir();
        let ok = super::request(&dir, file("https://huggingface.co/openai/whisper-tiny/resolve/x/model.safetensors"), Some(hosts.clone())).unwrap();
        assert_eq!(ok.allowed_hosts, Some(hosts.clone()));
        assert!(super::request(&dir, file("https://example.org/model.safetensors"), Some(hosts)).is_err(), "a foreign host is refused");
    }
}
