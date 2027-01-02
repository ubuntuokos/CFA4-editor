use std::path::Path;

use super::*;

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("cfa4-models-root-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn models_go_under_the_root() {
    let root = scratch("ok");
    assert_eq!(download_dir(Some(&root)).unwrap(), root.join("speech"));
    // the probe file is gone again
    assert_eq!(std::fs::read_dir(&root).unwrap().count(), 0);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn an_unusable_root_is_an_error_not_a_fallback() {
    let dir = scratch("bad");
    let file = dir.join("file");
    std::fs::write(&file, b"x").unwrap();
    let missing = dir.join("missing");
    for bad in [Path::new("relative/models"), missing.as_path(), file.as_path()] {
        assert!(download_dir(Some(bad)).is_err(), "{}", bad.display());
    }
    assert!(!missing.exists(), "the root is never created");
    std::fs::remove_dir_all(dir).unwrap();
}
