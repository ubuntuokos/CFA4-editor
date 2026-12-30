//! `pack.extract`: unpack a content-pack archive (a zip of recipes, styles or sound-effect files)
//! into a new folder, with the checks of `cfa4-pack` (plain relative names, no link, count and size
//! limits, optional SHA-256). The folder is then loaded with the ordinary commands
//! (`recipe.loadDir`, `style.loadDir`, `sfx.loadDir`), which check each file's licence and content
//! hash; nothing in the archive is ever run.

use std::path::Path;

use serde_json::{Value, json};

use crate::commands::{CommandSpec, always, bad, str_p};
use crate::{EngineError, Result, Session};

const CMD: &str = "pack.extract";

fn extract(_s: &mut Session, p: &Value) -> Result<Value> {
    let archive = str_p(p, "archive").ok_or_else(|| bad(CMD, "need `archive` (a .zip file)"))?;
    let dest = str_p(p, "dest").ok_or_else(|| bad(CMD, "need `dest` (a folder that does not exist yet)"))?;
    let meta = std::fs::symlink_metadata(archive).map_err(|e| bad(CMD, format!("{archive}: {e}")))?;
    if !meta.is_file() {
        return Err(bad(CMD, format!("{archive} is not a regular file (a symbolic link is refused)")));
    }
    let limits = cfa4_pack::Limits::default();
    // read at most the limit (+1 to tell "too large" from "exactly the limit")
    let bytes = {
        use std::io::Read;
        let mut v = Vec::new();
        std::fs::File::open(archive)
            .and_then(|f| f.take(limits.max_archive.saturating_add(1)).read_to_end(&mut v))
            .map_err(|e| bad(CMD, format!("{archive}: {e}")))?;
        v
    };
    let out =
        cfa4_pack::extract(&bytes, Path::new(dest), str_p(p, "sha256"), limits).map_err(|e| EngineError::BadParams { cmd: CMD.into(), msg: e.to_string() })?;
    Ok(json!({ "dest": dest, "files": out.files, "bytes": out.bytes, "sha256": out.sha256 }))
}

pub fn commands() -> Vec<CommandSpec> {
    vec![CommandSpec {
        id: "pack.extract",
        label: "Unpack Content Pack",
        menu: &[],
        shortcut: None,
        params: r#"{"archive":str (a .zip file; no symbolic link),"dest":str (a new folder; refused if it exists),"sha256":str? (the archive's expected hash)}"#,
        enabled: always,
        run: extract,
        journal: false,
        named: crate::commands::NamedKeys::NONE,
    }]
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use serde_json::json;

    use crate::Session;

    fn zip_with(name: &str, data: &[u8]) -> Vec<u8> {
        let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        w.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        w.write_all(data).unwrap();
        w.finish().unwrap().into_inner()
    }

    #[test]
    fn extract_unpacks_checks_the_hash_and_refuses_escapes() {
        let base = std::env::temp_dir().join(format!("cfa4-pack-engine-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let good = base.join("good.zip");
        let bytes = zip_with("r/a.json", b"{}");
        std::fs::write(&good, &bytes).unwrap();
        let mut s = Session::default();
        let out = s.execute("pack.extract", json!({"archive": good, "dest": base.join("out"), "sha256": cfa4_pack::sha256_hex(&bytes)})).unwrap();
        assert_eq!(out["files"], json!(["r/a.json"]));
        assert_eq!(std::fs::read(base.join("out/r/a.json")).unwrap(), b"{}");
        // a wrong hash and an escaping name change nothing
        assert!(s.execute("pack.extract", json!({"archive": good, "dest": base.join("o2"), "sha256": "00"})).is_err());
        assert!(!base.join("o2").exists());
        let evil = base.join("evil.zip");
        std::fs::write(&evil, zip_with("../escape.json", b"x")).unwrap();
        assert!(s.execute("pack.extract", json!({"archive": evil, "dest": base.join("o3")})).is_err());
        assert!(!base.join("o3").exists() && !base.join("escape.json").exists());
        // a symbolic link as the archive is refused
        #[cfg(unix)]
        {
            let link = base.join("link.zip");
            std::os::unix::fs::symlink(&good, &link).unwrap();
            assert!(s.execute("pack.extract", json!({"archive": link, "dest": base.join("o4")})).is_err());
        }
        let _ = std::fs::remove_dir_all(&base);
    }
}
