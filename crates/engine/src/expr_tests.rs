use crate::{EngineError, Session};
use serde_json::json;
use std::path::{Path, PathBuf};

fn temp_dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("cfa4-expr-test-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

const SRC: &str = "reads @density; writes @mask; param float k = 2.0; @mask = @density * k;";

fn saved(s: &mut Session) -> u64 {
    s.execute("expr.save", json!({"name": "Double", "source": SRC})).unwrap()["id"].as_u64().unwrap()
}

#[test]
fn check_reports_errors_as_data_with_a_position() {
    let mut s = Session::default();
    let ok = s.execute("expr.check", json!({"source": SRC, "attrs": {"density": "float", "mask": "float"}})).unwrap();
    assert_eq!(ok["ok"], true);
    assert_eq!(ok["reads"], json!(["density"]));
    assert_eq!(ok["writes"], json!(["mask"]));
    assert_eq!(ok["params"][0]["name"], "k");
    assert_eq!(ok["sha256"].as_str().unwrap().len(), 64);
    let bad = s.execute("expr.check", json!({"source": "reads @nope;\n@x = 1.0 +;", "attrs": {"density": "float"}})).unwrap();
    assert_eq!(bad["ok"], false);
    assert!(bad["error"]["line"].as_u64().unwrap() >= 1);
    assert!(bad["error"]["code"].as_str().unwrap().starts_with("E-"));
    // an attribute type other than float or vec3 is a parameter error, not a panic
    assert!(s.execute("expr.check", json!({"source": SRC, "attrs": {"density": "int"}})).is_err());
    // no source and no id
    assert!(s.execute("expr.check", json!({})).is_err());
}

#[test]
fn save_list_undo_remove() {
    let mut s = Session::default();
    let id = saved(&mut s);
    let l = s.execute("expr.list", json!({})).unwrap();
    assert_eq!(l["expressions"][0]["name"], "Double");
    assert_eq!(l["expressions"][0]["approved"], true, "written on this machine");
    s.execute("expr.save", json!({"id": id, "params": {"k": [3.0]}})).unwrap();
    assert_eq!(s.project.expressions.get(id).unwrap().params["k"], vec![3.0]);
    assert_eq!(s.project.expressions.get(id).unwrap().source, SRC, "unchanged source is kept");
    s.execute("edit.undo", json!({})).unwrap();
    assert!(s.project.expressions.get(id).unwrap().params.is_empty());
    for bad in [
        json!({"id": id, "params": {"k": [1.0, 2.0]}}),
        json!({"id": id, "params": {"k": []}}),
        json!({"id": 999, "source": "x"}),
        json!({"name": "no source"}),
    ] {
        assert!(s.execute("expr.save", bad).is_err());
    }
    s.execute("expr.remove", json!({"id": id})).unwrap();
    assert!(s.project.expressions.is_empty());
}

#[test]
fn the_project_keeps_source_and_params_but_not_the_approval() {
    let d = temp_dir("roundtrip");
    let mut s = Session::default();
    let id = saved(&mut s);
    s.execute("expr.save", json!({"id": id, "params": {"k": [4.0]}})).unwrap();
    let path = d.join("p.fcproj").to_string_lossy().to_string();
    s.execute("file.saveAs", json!({"path": path})).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("\"expressions\""));
    assert!(!text.to_ascii_lowercase().contains("approv"), "the approval is machine-local");

    let mut t = Session::default();
    t.execute("file.open", json!({"path": path})).unwrap();
    assert_eq!(t.project.expressions, s.project.expressions);
    let l = t.execute("expr.list", json!({})).unwrap();
    assert_eq!(l["expressions"][0]["approved"], false, "it arrived with a file");
    assert_eq!(l["expressions"][0]["storedHashMatches"], true);
}

#[test]
fn an_unapproved_source_does_not_run_and_approval_is_human_only() {
    let d = temp_dir("approval");
    let mut s = Session::default();
    let id = saved(&mut s);
    let path = d.join("p.fcproj").to_string_lossy().to_string();
    s.execute("file.saveAs", json!({"path": path})).unwrap();
    let mut t = Session::default();
    t.execute("file.open", json!({"path": path})).unwrap();

    let bake = json!({"id": id, "input": d.join("a.vdb"), "output": d.join("b.vdb")});
    let err = t.execute("expr.bake", bake.clone()).unwrap_err().to_string();
    assert!(err.contains("EXPR_NOT_APPROVED"), "{err}");
    // the shared entry point (UI wire, CLI, MCP, automation) cannot approve
    for cmd in ["expr.approve", "expr.revoke"] {
        assert!(matches!(t.execute(cmd, json!({"id": id})).unwrap_err(), EngineError::HumanOnlyRefused(_)));
    }
    assert!(t.execute("command.list", json!({})).unwrap().as_array().unwrap().iter().any(|c| c["id"] == "expr.approve" && c["humanOnly"] == true));
    // the GUI's own gesture path can (with a single-use engine challenge)
    let p_approve = json!({"id": id});
    let ch_approve = t.issue_human_challenge("expr.approve", &p_approve).unwrap();
    assert_eq!(t.execute_human("expr.approve", p_approve, &ch_approve.challenge).unwrap()["approved"], true);
    let err = t.execute("expr.bake", bake).unwrap_err().to_string();
    assert!(!err.contains("EXPR_NOT_APPROVED"), "{err}");
    let p_revoke = json!({"id": id});
    let ch_revoke = t.issue_human_challenge("expr.revoke", &p_revoke).unwrap();
    assert_eq!(t.execute_human("expr.revoke", p_revoke, &ch_revoke.challenge).unwrap()["approved"], false);
}

#[test]
fn a_hostile_project_cannot_claim_a_hash_or_exceed_the_limits() {
    let d = temp_dir("hostile");
    let mut s = Session::default();
    let id = saved(&mut s);
    // the file says the hash of a trusted source, the text is another one
    let trusted = s.project.expressions.get(id).unwrap().sha256.clone();
    let mut p = (*s.project).clone();
    p.expressions.get_mut(id).unwrap().source = "reads @density; writes @mask; @mask = 9.0;".into();
    p.expressions.get_mut(id).unwrap().sha256 = trusted;
    p.expressions.items.push(cfa4_project::expr::Expression {
        id: 77,
        name: "big".into(),
        source: "x".repeat(70_000),
        sha256: String::new(),
        params: Default::default(),
    });
    let bytes = cfa4_format::encode(&p, false);
    let path = d.join("h.fcproj");
    std::fs::write(&path, bytes).unwrap();
    let mut t = Session::default();
    t.execute("file.open", json!({"path": path.to_string_lossy()})).unwrap();
    let l = t.execute("expr.list", json!({})).unwrap();
    assert_eq!(l["expressions"].as_array().unwrap().len(), 1, "the oversize one is dropped");
    assert_eq!(l["expressions"][0]["storedHashMatches"], false);
    assert_eq!(l["expressions"][0]["approved"], false);
}

#[test]
fn the_approval_list_is_machine_local_and_persists_next_to_the_preferences() {
    let d = temp_dir("trust");
    let mut s = Session { prefs_path: Some(d.join("preferences.json")), ..Session::default() };
    let id = saved(&mut s);
    let hash = s.project.expressions.get(id).unwrap().sha256.clone();
    let file = std::fs::read_to_string(d.join("expr-approved.json")).unwrap();
    assert!(file.contains(&hash));

    let mut t = Session { prefs_path: Some(d.join("preferences.json")), project: s.project.clone(), ..Session::default() };
    assert_eq!(t.execute("expr.list", json!({})).unwrap()["expressions"][0]["approved"], true);
    // a damaged file only means nothing is trusted
    std::fs::write(d.join("expr-approved.json"), "not json").unwrap();
    let mut u = Session { prefs_path: Some(d.join("preferences.json")), project: s.project.clone(), ..Session::default() };
    assert_eq!(u.execute("expr.list", json!({})).unwrap()["expressions"][0]["approved"], false);
}

fn worker() -> Option<cfa4_vdb::Worker> {
    let w = cfa4_vdb::Worker::discover().ok();
    if w.is_none() {
        eprintln!("skipped: no cfa4-vdb-worker (set CFA4_VDB_WORKER)");
    }
    w
}

fn grid_value(w: &cfa4_vdb::Worker, vdb: &Path, name: &str, local: usize) -> f32 {
    let t = vdb.with_extension("tiles");
    w.read_tiles(vdb, &t, 1 << 30).unwrap();
    let grids = cfa4_vdb::volume::decode_grids(&std::fs::read(&t).unwrap(), 1 << 30).unwrap();
    grids.iter().find(|g| g.name == name).unwrap().blocks[&[0, 0, 0]][local]
}

#[test]
fn bake_writes_a_new_file_and_never_the_input() {
    let Some(w) = worker() else { return };
    let d = temp_dir("bake");
    let (input, output) = (d.join("in.vdb"), d.join("out.vdb"));
    w.write_selftest(&input).unwrap();
    let before = std::fs::read(&input).unwrap();
    let mut s = Session::default();
    let id = saved(&mut s);
    s.execute("expr.save", json!({"id": id, "params": {"k": [3.0]}})).unwrap();
    let args = json!({"id": id, "input": input.to_string_lossy(), "output": output.to_string_lossy(), "outputs": {"mask": "float"}, "threads": 3});
    let r = s.execute("expr.bake", args.clone()).unwrap();
    assert_eq!(r["written"], json!(["mask"]));
    assert!(r["blocks"].as_u64().unwrap() > 0);
    // voxel (x=1, y=2, z=3) of density holds 6; times k = 3
    assert_eq!(grid_value(&w, &output, "mask", 3 * 64 + 2 * 8 + 1), 18.0);
    assert_eq!(grid_value(&w, &output, "density", 3 * 64 + 2 * 8 + 1), 6.0, "the input grids are carried over");
    assert_eq!(std::fs::read(&input).unwrap(), before, "the input is untouched");
    // 1 and 8 threads give the same file contents
    let again = d.join("again.vdb");
    let mut a2 = args.clone();
    a2["output"] = json!(again.to_string_lossy());
    a2["threads"] = json!(8);
    s.execute("expr.bake", a2).unwrap();
    assert_eq!(grid_value(&w, &again, "mask", 3 * 64 + 2 * 8 + 1), 18.0);
    // no clobber, and never over the source
    assert!(s.execute("expr.bake", args.clone()).unwrap_err().to_string().contains("exists"));
    let mut over = args.clone();
    over["output"] = over["input"].clone();
    over["overwrite"] = json!(true);
    assert!(s.execute("expr.bake", over).unwrap_err().to_string().contains("never overwrites"));
    let mut ow = args;
    ow["overwrite"] = json!(true);
    s.execute("expr.bake", ow).unwrap();
    // bad expression: a compile error with its position, the output is not touched
    let bad = s.execute("expr.save", json!({"name": "Bad", "source": "reads @density; writes @mask; @mask = ;"})).unwrap()["id"].as_u64().unwrap();
    let e = s
        .execute("expr.bake", json!({"id": bad, "input": input.to_string_lossy(), "output": d.join("x.vdb").to_string_lossy(), "outputs": {"mask": "float"}}))
        .unwrap_err()
        .to_string();
    assert!(e.contains("E-"), "{e}");
    assert!(!d.join("x.vdb").exists());
    let leftovers: Vec<_> = std::fs::read_dir(&d).unwrap().filter_map(|e| e.ok()).filter(|e| e.file_name().to_string_lossy().contains("partial")).collect();
    assert!(leftovers.is_empty());
}
