//! The asset registry's editable record (CFA4-THREEJS-PLAN-001 G3, §5.3): where a 3D asset came
//! from and under which licence. The version and the earlier SHA-256 values are kept by
//! `scene3d.relink`; `scene3d.list` reports all of it. The records are part of the project.

use cfa4_project::scene3d::MAX_LICENCE;
use serde_json::{Value, json};

use crate::commands::{CommandSpec, always, bad, str_p, u64_p};
use crate::scene3d::{bump_scene, check_revision};
use crate::{Result, Session};

/// Longest origin note in bytes.
const MAX_ORIGIN: usize = 4096;

pub(crate) fn commands() -> Vec<CommandSpec> {
    vec![CommandSpec {
        id: "scene3d.setAssetRecord",
        label: "Set 3D Asset Details",
        menu: &[],
        shortcut: None,
        params: r#"{"id":n,"origin":str?,"licence":str?,"revision":n?}"#,
        enabled: always,
        run: set_asset_record,
        journal: true,
    }]
}

fn set_asset_record(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "scene3d.setAssetRecord";
    check_revision(s, C, p)?;
    let id = u64_p(p, "id").ok_or_else(|| bad(C, "need `id`"))?;
    let mut record = s.project.scene3d.get(id).ok_or_else(|| bad(C, format!("no 3D asset {id}")))?.record.clone();
    for (key, slot, max) in [("origin", &mut record.origin, MAX_ORIGIN), ("licence", &mut record.licence, MAX_LICENCE)] {
        let Some(text) = str_p(p, key).map(str::trim) else { continue };
        if text.len() > max {
            return Err(bad(C, format!("`{key}` is longer than {max} bytes")));
        }
        *slot = text.to_string();
    }
    s.edit("Set 3D Asset Details", |proj, _| {
        if let Some(a) = proj.scene3d.get_mut(id) {
            a.record = record;
        }
        bump_scene(proj);
        Ok(())
    })?;
    Ok(json!({"id": id, "revision": s.project.scene3d.revision}))
}

#[cfg(test)]
mod tests {
    use crate::Session;
    use serde_json::{Value, json};

    const TRI: &str = "v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n";

    fn asset(s: &mut Session) -> Value {
        s.execute("scene3d.list", json!({})).expect("list")["assets"][0].clone()
    }

    #[test]
    fn an_asset_keeps_its_record_and_counts_its_versions() {
        let dir = std::env::temp_dir().join(format!("cfa4-scene3d-registry-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("dir");
        let (first, second) = (dir.join("a.obj"), dir.join("b.obj"));
        std::fs::write(&first, TRI).expect("write");
        std::fs::write(&second, TRI.replace("1 0 0", "2 0 0")).expect("write");

        let mut s = Session::default();
        let id = s.execute("scene3d.import", json!({"path": first.to_string_lossy()})).expect("import")["id"].clone();
        assert_eq!((asset(&mut s)["version"].as_u64(), asset(&mut s)["licence"].as_str()), (Some(1), Some("")));

        s.execute("scene3d.setAssetRecord", json!({"id": id, "origin": " own scan ", "licence": "CC0-1.0"})).expect("record");
        assert_eq!((asset(&mut s)["origin"].as_str(), asset(&mut s)["licence"].as_str()), (Some("own scan"), Some("CC0-1.0")));
        assert!(s.execute("scene3d.setAssetRecord", json!({"id": id, "licence": "x".repeat(1000)})).is_err());
        assert!(s.execute("scene3d.setAssetRecord", json!({"id": 999_999})).is_err());

        let hash = asset(&mut s)["sha256"].clone();
        s.execute("scene3d.relink", json!({"id": id, "path": second.to_string_lossy(), "accept": true})).expect("relink");
        let now = asset(&mut s);
        assert_eq!(now["version"].as_u64(), Some(2));
        assert_eq!(now["earlier"], json!([hash]));
        assert_eq!(now["licence"].as_str(), Some("CC0-1.0"));

        // another project has its own registry
        let mut other = Session::default();
        other.execute("scene3d.import", json!({"path": first.to_string_lossy()})).expect("import");
        assert_eq!(asset(&mut other)["origin"].as_str(), Some(""));

        s.execute("edit.undo", json!({})).expect("undo relink");
        assert_eq!(asset(&mut s)["version"].as_u64(), Some(1));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
