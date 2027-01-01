//! HDR Vivid analysis on generated footage with known cut points.

use cfa4_media::DemoScene;
use serde_json::json;

use crate::media_test_util::{session_with, tmp_dir};
use crate::scene_detect::tests::make_cut_movie;

#[test]
fn analysis_writes_statistics_and_t35_payloads_and_marks_the_cuts() {
    let dir = tmp_dir("hdrvivid-analyze");
    let movie = dir.join("cuts.mov");
    make_cut_movie(&movie, &[(DemoScene::OceanSunset, 12), (DemoScene::CityNight, 10)], 160, 90);
    let (mut s, _, _) = session_with(&[&movie]);
    assert!(!s.is_enabled("clip.hdrVividAnalyze"), "nothing selected");
    let c = s.active_sequence().unwrap().video_tracks[0].items[0].id;
    s.execute("timeline.select", json!({"clips": [c.0]})).unwrap();
    assert!(s.is_enabled("clip.hdrVividAnalyze"));
    assert!(s.execute("clip.hdrVividAnalyze", json!({})).is_err(), "path is required");
    let out = dir.join("analysis.json");
    let undo = s.history.undo.len();
    let r = s.execute("clip.hdrVividAnalyze", json!({"path": out.to_string_lossy(), "filter": 4})).unwrap();
    assert_eq!(r["frames"], 22);
    assert_eq!(s.history.undo.len(), undo, "an analysis changes nothing");
    let doc: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&out).unwrap()).unwrap();
    assert_eq!(doc["format"], "cfa4-hdrvivid-analysis");
    let frames = doc["frames"].as_array().unwrap();
    assert_eq!(frames.len(), 22);
    assert!(frames.iter().any(|f| f["sceneChange"] == true), "the cut at frame 12 is found");
    for f in frames {
        let hex = f["t35"].as_str().unwrap();
        let bytes: Vec<u8> = (0..hex.len() / 2).map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap()).collect();
        let d = cfa4_hdrvivid::Dynamic::parse(&bytes, cfa4_hdrvivid::Framing::T35).unwrap();
        let b = d.body.unwrap();
        assert_eq!(u64::from(b.maximum_maxrgb_pq), f["filtered"]["maximum"].as_u64().unwrap());
        assert!(b.minimum_maxrgb_pq <= b.maximum_maxrgb_pq);
    }
}
