//! Every brush shipped in `assets/brushes` (K2.3) passes the import check and paints.

use std::path::{Path, PathBuf};

use cfa4_brush::{Brush, Point, Stroke};

fn myb_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).expect("brush folder") {
        let path = entry.expect("entry").path();
        if path.is_dir() {
            myb_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "myb") {
            out.push(path);
        }
    }
}

#[test]
fn every_bundled_brush_loads_and_paints_a_stroke() {
    let mut files = Vec::new();
    myb_files(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/brushes"), &mut files);
    assert!(!files.is_empty());
    let mut refused = Vec::new();
    for path in files {
        let painted = Brush::from_myb(&std::fs::read(&path).expect("read")).and_then(|brush| {
            let mut stroke = Stroke::new(brush, 512, 256)?;
            for i in 0..20u8 {
                stroke.push(Point { x: 40.0 + f32::from(i) * 20.0, y: 128.0, pressure: 0.8, tilt: [0.0, 0.0], dt: 0.01 })?;
            }
            stroke.finish().map(drop)
        });
        if let Err(e) = painted {
            refused.push(format!("{}: {e}", path.display()));
        }
    }
    assert!(refused.is_empty(), "{}", refused.join("\n"));
}
