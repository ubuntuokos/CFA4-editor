//! Embedded ICC profiles of imported stills (CFA4-PROFESSIONAL-COLOR-SUITE-001 C4): the project
//! setting, Interpret Footage and `media.colorInfo`.

use cfa4_media::FrameRequest;
use cfa4_project::ItemId;
use cfa4_time::Tick;
use image::ImageEncoder;
use serde_json::{Value, json};

use crate::Session;
use crate::media_test_util::tmp_dir;

/// A 1×1 red PNG tagged with a Display P3 matrix profile.
fn write_p3_png(path: &std::path::Path) {
    let mut profile = moxcms::ColorProfile::new_display_p3();
    profile.cicp = None;
    let mut out = Vec::new();
    let mut e = image::codecs::png::PngEncoder::new(&mut out);
    e.set_icc_profile(profile.encode().expect("encode profile")).expect("set profile");
    e.write_image(&[200, 40, 40, 255], 1, 1, image::ExtendedColorType::Rgba8).expect("encode");
    std::fs::write(path, out).expect("write");
}

fn converted(s: &Session, item: ItemId) -> bool {
    let src = s.media.source_for(&s.project, item, &*s.services).expect("source");
    let f = src.video_frame(FrameRequest::full(Tick::ZERO)).expect("frame");
    matches!(f.data, cfa4_frame::PixelData::RgbaF32(_))
}

fn status(s: &mut Session, item: ItemId) -> Value {
    s.execute("media.colorInfo", json!({"item": item.0})).expect("colorInfo")["icc"]["status"].clone()
}

#[test]
fn embedded_profiles_follow_the_project_setting_and_interpret_footage() {
    let dir = tmp_dir("still-icc");
    let png = dir.join("p3.png");
    write_p3_png(&png);
    let mut s = Session::default();
    let r = s.execute("file.import", json!({"paths": [png.to_string_lossy()]})).expect("import");
    let item = ItemId(r["items"][0].as_u64().expect("item"));

    // a new project converts
    assert!(s.project.settings.still_icc);
    assert!(converted(&s, item));
    assert_eq!(status(&mut s, item), json!("applied"));

    // Interpret Footage overrides the profile
    s.execute("clip.interpretFootage", json!({"items": [item.0], "colorSpace": "rec709"})).expect("override");
    assert!(!converted(&s, item));
    s.execute("clip.interpretFootage", json!({"items": [item.0], "colorSpace": "auto"})).expect("auto");
    assert!(converted(&s, item));

    // the project setting switches it off, and a saved project keeps that
    s.execute("file.projectSettings.general", json!({"stillIcc": false})).expect("off");
    assert!(!converted(&s, item));
    assert_eq!(status(&mut s, item), json!("notUsed"));
}

#[test]
fn projects_saved_before_the_setting_keep_their_pictures() {
    let mut old = serde_json::to_value(cfa4_project::ProjectSettings::default()).expect("serialize");
    old.as_object_mut().expect("object").remove("still_icc");
    let settings: cfa4_project::ProjectSettings = serde_json::from_value(old).expect("deserialize");
    assert!(!settings.still_icc);
}
