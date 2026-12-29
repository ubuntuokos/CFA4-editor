use serde_json::json;

use crate::Session;

fn temp_dir(tag: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("cfa4-id-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn id(s: &Session) -> String {
    s.project.project_uuid.clone()
}

fn saved_id(path: &std::path::Path) -> String {
    cfa4_format::decode(&std::fs::read(path).unwrap()).unwrap().project.project_uuid
}

#[test]
fn save_keeps_the_id_and_save_as_and_copy_get_new_ones() {
    let dir = temp_dir("save");
    let (a, b, c) = (dir.join("a.fcproj"), dir.join("b.fcproj"), dir.join("c.fcproj"));
    let mut s = Session::default();
    s.execute("file.newProject", json!({"name": "Same"})).unwrap();
    let first = id(&s);
    assert!(uuid::Uuid::try_parse(&first).is_ok());

    // the first save of a new project keeps its id, and so does saving again
    s.execute("file.saveAs", json!({"path": a})).unwrap();
    s.execute("file.save", json!({})).unwrap();
    assert_eq!((id(&s), saved_id(&a)), (first.clone(), first.clone()));

    // Save a Copy: the copy is another project, the open one is unchanged
    s.execute("file.saveCopy", json!({"path": c})).unwrap();
    assert_ne!(saved_id(&c), first);
    assert_eq!(id(&s), first);

    // Save As over another file: a new project
    s.execute("file.saveAs", json!({"path": b})).unwrap();
    assert_ne!(id(&s), first);
    assert_eq!(saved_id(&b), id(&s));
    assert_eq!(saved_id(&a), first);

    // two projects with the same name stay two projects
    s.execute("file.newProject", json!({"name": "Same"})).unwrap();
    assert_ne!(id(&s), first);
}

#[test]
fn an_older_project_gets_an_id_at_its_first_save_and_undo_keeps_it() {
    let dir = temp_dir("old");
    let path = dir.join("old.fcproj");
    std::fs::write(&path, cfa4_format::encode(&cfa4_project::Project::new("old"), false)).unwrap();
    let mut s = Session::default();
    s.execute("file.open", json!({"path": path})).unwrap();
    assert_eq!(id(&s), "");
    s.edit("Note", |p, _| {
        p.notes = "x".into();
        Ok(())
    })
    .unwrap();
    s.execute("file.save", json!({})).unwrap();
    let assigned = id(&s);
    assert!(!assigned.is_empty());
    s.undo();
    assert_eq!((s.project.notes.as_str(), id(&s)), ("", assigned.clone()));
    s.redo();
    assert_eq!(id(&s), assigned);
}

#[test]
fn a_failed_save_as_leaves_the_id_alone() {
    let dir = temp_dir("fail");
    let mut s = Session::default();
    s.execute("file.newProject", json!({"name": "p"})).unwrap();
    s.execute("file.saveAs", json!({"path": dir.join("p.fcproj")})).unwrap();
    let before = id(&s);
    // a directory cannot be written as a file
    assert!(s.execute("file.saveAs", json!({"path": dir})).is_err());
    assert_eq!(id(&s), before);
}
