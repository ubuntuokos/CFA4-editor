//! H.266/VVC clips in the editor (CFA4-VVC-001 VVC-04): frame stepping on the playhead and
//! proxies (VVC-TEST-006, VVC-TEST-008). The decoder is the `cfa4-vvc-decode` helper; without it
//! (`scripts/dev/vvc-decoder.py build` and `fixtures`) the tests report SKIPPED, a failure under
//! `CFA4_REQUIRE_VVC_ORACLE=1`.

use std::path::{Path, PathBuf};

use serde_json::json;

use crate::media_test_util::{frame_rgba, psnr, session_with, tmp_dir};

fn skip(ctx: &str, reason: &str) {
    if std::env::var("CFA4_REQUIRE_VVC_ORACLE").is_ok_and(|v| matches!(v.trim(), "1" | "true" | "yes" | "on")) {
        panic!("{ctx}: {reason}, and CFA4_REQUIRE_VVC_ORACLE=1 forbids skipping VVC tests");
    }
    eprintln!("SKIPPED ({ctx}): {reason}");
}

/// The helper and the 330x202 fixture, if both are there.
fn inputs() -> Option<(PathBuf, PathBuf)> {
    let root = cfa4_testkit::workspace_root();
    let helper = cfa4_codecs::vvc_external::configured_helper().unwrap_or_else(|| root.join("target/vvc-decoder/bin/cfa4-vvc-decode"));
    let fixture = root.join("target/fixtures/vvc/testsrc-330x202-24f-ip8.266");
    (helper.is_file() && fixture.is_file()).then_some((helper, fixture))
}

/// An MP4 (`vvc1`) with the access units of an Annex B stream: composition offsets from the
/// picture order counts, parameter sets in `vvcC`.
fn write_mp4(annexb: &Path, out: &Path) {
    use cfa4_isobmff::{Brand, Mp4Writer, SampleEntry, TrackConfig, WriteSample, WriterOptions};
    let data = std::fs::read(annexb).unwrap();
    let aus = cfa4_vvc::annexb_access_units(&data);
    let order = cfa4_vvc::poc::presentation_order(&aus).unwrap();
    let mut rank = vec![0usize; aus.len()];
    for (r, &i) in order.iter().enumerate() {
        rank[i] = r;
    }
    let is_param = |n: &[u8]| cfa4_vvc::NalHeader::parse(n).is_ok_and(|h| matches!(h.nal_type, cfa4_vvc::NalType::Sps | cfa4_vvc::NalType::Pps));
    let params: Vec<Vec<u8>> = aus[0].nals.iter().filter(|n| is_param(n)).map(|n| n.to_vec()).collect();
    let sps = aus[0].nals.iter().find_map(|n| cfa4_vvc::Sps::parse(n).ok()).unwrap();
    let (w, h) = sps.cropped_size().unwrap();
    let mut vvcc = vec![0u8; 4];
    vvcc.extend(cfa4_vvc::VvcConfig::build(4, &params).unwrap());
    let mut mux = Mp4Writer::new(std::io::Cursor::new(Vec::new()), WriterOptions::new(Brand::Mp4)).unwrap();
    let t = mux.add_track(TrackConfig::new(SampleEntry::vvc(vvcc, w as u16, h as u16), 24_000)).unwrap();
    for (i, au) in aus.iter().enumerate() {
        let d: Vec<u8> = au.nals.iter().filter(|n| !is_param(n)).flat_map(|n| (n.len() as u32).to_be_bytes().into_iter().chain(n.iter().copied())).collect();
        let s = WriteSample { data: &d, duration: 1000, composition_offset: (rank[i] as i32 - i as i32) * 1000, is_sync: au.is_random_access() };
        mux.write_sample(t, s).unwrap();
    }
    std::fs::write(out, mux.finish().unwrap().into_inner()).unwrap();
}

/// VVC-TEST-006 at the command level: `playhead.step` moves one frame at a time, forward and
/// back, and the program frame at each step is the frame of the file at that time.
#[test]
fn the_playhead_steps_through_a_vvc_clip() {
    let ctx = "vvc_editing_tests::the_playhead_steps_through_a_vvc_clip";
    let Some((helper, fixture)) = inputs() else { return skip(ctx, "helper or fixtures missing") };
    cfa4_codecs::vvc_external::set_helper(Some(helper));
    let root = tmp_dir("vvc-step");
    let mp4 = root.join("clip.mp4");
    write_mp4(&fixture, &mp4);
    let (mut s, _items, _) = session_with(&[&mp4]);
    let rate = s.sequence_rate();
    let direct: Vec<_> = (0..24).map(|i| frame_rgba(&mut s, i, 1.0)).collect();
    assert!(direct.windows(2).any(|w| w[0].2 != w[1].2), "the frames of the test clip differ");
    s.set_playhead(cfa4_time::Tick::ZERO);
    for i in 1..24 {
        s.execute("playhead.step", json!({"frames": 1})).unwrap();
        assert_eq!(rate.frame_at(s.playhead()), i);
        let img = s.render_program(1.0).unwrap();
        assert!(img.over_black_rgba8() == direct[i as usize].2, "stepping forward: frame {i}");
    }
    for i in (0..23).rev() {
        s.execute("playhead.step", json!({"frames": -1})).unwrap();
        let img = s.render_program(1.0).unwrap();
        assert!(img.over_black_rgba8() == direct[i as usize].2, "stepping back: frame {i}");
    }
    let _ = std::fs::remove_dir_all(&root);
}

/// VVC-TEST-008: a proxy of a VVC clip (resolution and format chosen by preset) is made in the
/// background, attached, used while proxies are on and dropped when they are off; the original is
/// never changed.
#[test]
fn a_vvc_clip_gets_a_proxy_and_the_original_is_untouched() {
    let ctx = "vvc_editing_tests::a_vvc_clip_gets_a_proxy_and_the_original_is_untouched";
    let Some((helper, fixture)) = inputs() else { return skip(ctx, "helper or fixtures missing") };
    cfa4_codecs::vvc_external::set_helper(Some(helper));
    let root = tmp_dir("vvc-proxy");
    let mp4 = root.join("clip.mp4");
    write_mp4(&fixture, &mp4);
    let before = std::fs::read(&mp4).unwrap();
    let (mut s, items, _) = session_with(&[&mp4]);
    s.prefs.proxy.min_width = 0;
    let full = frame_rgba(&mut s, 9, 1.0);
    let r = s.execute("media.createProxies", json!({"items": [items[0].0], "preset": "h264_half", "wait": true})).unwrap();
    let out = r["outputs"][0]["path"].as_str().unwrap_or_else(|| panic!("{r}")).to_string();
    assert!(Path::new(&out).is_file(), "{out}");
    let m = s.project.item(items[0]).unwrap().as_media().unwrap().clone();
    assert_eq!(m.proxy, Some(cfa4_project::MediaRef::File { path: out.clone() }), "attached when the job finished");
    assert_eq!(frame_rgba(&mut s, 9, 1.0), full, "proxies off: the original is shown");
    s.execute("media.toggleProxies", json!({"enabled": true})).unwrap();
    let px = frame_rgba(&mut s, 9, 1.0);
    assert_ne!(px.2, full.2, "the proxy is really used");
    let q = psnr(&px.2, &full.2);
    // the test pattern is all fine detail and the proxy is half size and lossy: a loose bound that
    // still fails for a wrong or blank picture
    assert!(q > 15.0, "the proxy picture matches the original modulo resolution: {q:.1} dB");
    s.execute("media.toggleProxies", json!({"enabled": false})).unwrap();
    assert_eq!(frame_rgba(&mut s, 9, 1.0), full, "switching back shows the original again");
    assert!(std::fs::read(&mp4).unwrap() == before, "the original file is never modified");
    let _ = std::fs::remove_dir_all(&root);
}
