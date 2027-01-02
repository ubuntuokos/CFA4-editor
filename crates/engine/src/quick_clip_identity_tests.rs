//! QC-A3 (CFA4-CFA3-CREATIVE-001 1.1, A-8): the quick clip is a sequence of the project, so nothing
//! the quick mode does may change the project's identity (`project_uuid`, ADR 0024). Only Save As
//! gives a new one, and the quick clip mark goes with it.

use serde_json::json;

use crate::Session;
use crate::quick_clip::{QUICK_CLIP_KEY, marked};
use crate::quick_clip_dub_tests::tmp;

fn demo() -> Session {
    let mut s = Session::default();
    s.execute("file.openDemoProject", json!({})).unwrap();
    s
}

fn id(s: &Session) -> String {
    let id = s.project.project_uuid.clone();
    assert!(!id.is_empty(), "the project has an identity");
    id
}

#[test]
fn switching_modes_aspects_and_variants_keep_the_project_identity() {
    let mut s = demo();
    let first = id(&s);
    s.execute("quickClip.open", json!({})).unwrap();
    assert_eq!(id(&s), first, "into quick mode");
    s.execute("quickClip.openInEditor", json!({})).unwrap();
    assert_eq!(id(&s), first, "to the full editor");
    s.execute("quickClip.open", json!({})).unwrap();
    assert_eq!(id(&s), first, "and back");

    let original = marked(&s).unwrap();
    s.execute("quickClip.open", json!({"aspect": "1:1"})).unwrap();
    assert_ne!(marked(&s), Some(original), "the aspect switch made a copy of the sequence");
    assert_eq!(id(&s), first, "the aspect copy stays in the same project");

    let r = s.execute("quickClip.variants", json!({"variants": [{"hook": "Watch this"}, {"aspect": "9:16"}]})).unwrap();
    assert_eq!(r["made"].as_array().map(Vec::len), Some(2));
    assert_eq!(id(&s), first, "variants are sequences of the same project");

    s.execute("edit.undo", json!({})).unwrap();
    assert_eq!(id(&s), first, "undo");
    s.execute("edit.redo", json!({})).unwrap();
    assert_eq!(id(&s), first, "redo");
}

#[test]
fn saving_and_reopening_keep_the_identity_and_save_as_gives_a_new_one() {
    let dir = tmp("identity");
    std::fs::create_dir_all(&dir).unwrap();
    let path = |name: &str| std::path::Path::new(&dir).join(name).to_string_lossy().into_owned();
    let (one, two) = (path("one.fcproj"), path("two.fcproj"));

    let mut s = demo();
    s.execute("quickClip.open", json!({"aspect": "1:1"})).unwrap();
    let clip = marked(&s).unwrap();
    s.execute("file.saveAs", json!({"path": one})).unwrap();
    let first = id(&s);
    s.execute("quickClip.openInEditor", json!({})).unwrap();
    s.execute("file.save", json!({})).unwrap();
    assert_eq!(id(&s), first, "saving");

    let mut t = Session::default();
    t.execute("file.open", json!({"path": one})).unwrap();
    assert_eq!(id(&t), first, "reopening");
    assert_eq!(marked(&t), Some(clip), "the mark is in the file");
    t.execute("quickClip.open", json!({})).unwrap();
    assert_eq!((id(&t), marked(&t)), (first.clone(), Some(clip)), "the quick mode of the reopened project");

    t.execute("file.saveAs", json!({"path": two})).unwrap();
    let second = id(&t);
    assert_ne!(second, first, "Save As is a new project");
    assert_eq!(marked(&t), Some(clip), "with the quick clip mark kept");

    for (file, uuid) in [(&one, &first), (&two, &second)] {
        let mut r = Session::default();
        r.execute("file.open", json!({"path": file})).unwrap();
        assert_eq!(&id(&r), uuid, "{file}");
        let m = marked(&r).unwrap();
        assert!(r.project.item(m).unwrap().metadata.contains_key(QUICK_CLIP_KEY), "{file}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
