//! CFA4-IMAGE-INTELLIGENCE-001 K1.7: layered stills through `file.import`. The files are built here.

use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};

use cfa4_project::{ItemId, TrackItem};
use cfa4_time::Tick;
use serde_json::{Value, json};

use crate::Session;

fn png(w: u32, h: u32, pixel: impl Fn(u32, u32) -> [u8; 4]) -> Vec<u8> {
    let img = image::RgbaImage::from_fn(w, h, |x, y| image::Rgba(pixel(x, y)));
    let mut out = Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

/// An 8 × 6 OpenRaster picture: a background, a group holding a half-transparent Multiply layer,
/// a layer clipped to the background and a hidden layer on top.
fn ora(path: &Path, with_dot: bool) {
    let dot = if with_dot { r#"<layer name="dot" src="data/dot.png" x="1" y="1" composite-op="svg:multiply" opacity="0.5"/>"# } else { "" };
    let stack = format!(
        r#"<image w="8" h="6"><stack>
<layer name="hidden" src="data/bg.png" visibility="hidden"/>
<stack name="group" opacity="0.8" isolation="isolate">{dot}<layer name="keep" src="data/dot.png" x="5" y="3"/></stack>
<layer name="clip" src="data/dot.png" x="6" y="-1" composite-op="svg:src-atop"/>
<layer name="bg" src="data/bg.png"/>
</stack></image>"#
    );
    let mut zip = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
    let options = zip::write::SimpleFileOptions::default();
    for (name, data) in [
        ("mimetype", b"image/openraster".to_vec()),
        ("stack.xml", stack.into_bytes()),
        ("data/bg.png", png(8, 6, |x, _| [40 + 20 * x as u8, 100, 200, 255])),
        ("data/dot.png", png(3, 3, |x, y| [250, 30 * y as u8, 60, 255 - 40 * x as u8])),
        ("mergedimage.png", png(8, 6, |x, y| [x as u8, y as u8, 7, 255])),
    ] {
        zip.start_file(name, options).unwrap();
        zip.write_all(&data).unwrap();
    }
    zip.finish().unwrap();
}

fn dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("cfa4-layered-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn import(s: &mut Session, file: &Path, layered: &str) -> Value {
    s.execute("file.import", json!({"paths": [file.to_string_lossy()], "layered": layered})).unwrap()
}

fn clips(s: &Session, seq: ItemId) -> Vec<TrackItem> {
    let q = s.project.item(seq).unwrap().as_sequence().unwrap();
    q.video_tracks.iter().flat_map(|t| t.items.iter().map(|i| (**i).clone())).collect()
}

fn frame(s: &Session, seq: ItemId) -> Vec<u8> {
    let provider = s.media.full_res_provider(s.project.clone(), s.services.clone());
    cfa4_render::render_sequence(&s.project, seq, Tick::ZERO, Default::default(), &provider).to_rgba8()
}

fn close(a: &[u8], b: &[u8]) {
    assert_eq!(a.len(), b.len());
    let worst = a.iter().zip(b).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
    assert!(worst <= 1, "differs by {worst}");
}

#[test]
fn merged_import_is_the_stored_picture() {
    let dir = dir("merged");
    let file = dir.join("art.ora");
    ora(&file, true);
    let mut s = Session::default();
    let id = ItemId(import(&mut s, &file, "merged")["items"][0].as_u64().unwrap());
    let src = s.media.source_for(&s.project, id, &*s.services).unwrap();
    let f = src.video_frame(cfa4_media::FrameRequest::full(Tick::ZERO)).unwrap();
    let cfa4_frame::PixelData::Rgba8(p) = &f.data else { panic!("rgba") };
    let stored: Vec<u8> = (0..6u8).flat_map(|y| (0..8u8).flat_map(move |x| [x, y, 7, 255])).collect();
    assert_eq!(p.to_vec(), stored);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn layers_import_builds_sequences_that_look_like_the_file_and_reopen() {
    let dir = dir("layers");
    let file = dir.join("art.ora");
    ora(&file, true);
    let mut s = Session::default();
    let out = import(&mut s, &file, "layers");
    let seq = ItemId(out["sequences"][0].as_u64().unwrap());
    let top = clips(&s, seq);
    assert_eq!(top.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["bg", "clip", "group", "hidden"], "bottom layer on V1");
    assert!(top[..3].iter().all(|c| c.enabled) && !top[3].enabled);
    assert!(out["documents"][0]["reportEntries"].as_array().unwrap().iter().any(|e| e["location"] == "clip"));

    let reference = {
        let bytes = std::fs::read(&file).unwrap();
        let mut doc = cfa4_media::layered::Document::open(&bytes).unwrap();
        crate::layered_import::build_merged(&mut doc).unwrap().data
    };
    close(&frame(&s, seq), &reference);

    let project = dir.join("layers.fcproj");
    s.execute("file.saveAs", json!({"path": project.to_string_lossy()})).unwrap();
    let mut t = Session::default();
    t.execute("file.open", json!({"path": project.to_string_lossy()})).unwrap();
    close(&frame(&t, seq), &reference);

    // the file is saved again without one layer: that layer's item goes offline, the others stay
    ora(&file, false);
    let mut u = Session::default();
    u.execute("file.open", json!({"path": project.to_string_lossy()})).unwrap();
    frame(&u, seq);
    let offline: Vec<String> = u
        .project
        .items
        .values()
        .filter(|i| u.media.full_res_source(&u.project, i.id, &*u.services).is_some() && u.media.offline_status(i.id).is_some())
        .map(|i| i.name.clone())
        .collect();
    // nested layers are only opened when asked for
    assert_eq!(offline, ["dot"]);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn layered_info_counts_layers_of_layered_files_only() {
    let dir = dir("info");
    let file = dir.join("art.ora");
    ora(&file, true);
    let mut s = Session::default();
    let out = s.execute("file.layeredInfo", json!({"paths": [file.to_string_lossy(), "a.png", "missing.psd"]})).unwrap();
    assert_eq!(out, json!({"files": [{"path": file.to_string_lossy(), "layers": 5}, {"path": "missing.psd", "layers": 0}]}));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn an_unknown_layered_value_is_refused() {
    let mut s = Session::default();
    assert!(s.execute("file.import", json!({"paths": ["a.ora"], "layered": "all"})).is_err());
}
