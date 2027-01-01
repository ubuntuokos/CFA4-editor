use serde_json::json;

use crate::Session;
use cfa4_project::ClipId;
use cfa4_time::{TICKS_PER_SECOND, Tick};

fn demo() -> Session {
    let mut s = Session::default();
    s.execute("file.openDemoProject", json!({})).unwrap();
    s
}

#[test]
fn captions_import_edit_export_and_burn_in() {
    let dir = std::env::temp_dir().join(format!("fc-cap-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let srt = dir.join("talk.srt");
    std::fs::write(
        &srt,
        "\u{feff}1\r\n00:00:00,500 --> 00:00:02,000\r\nHello there\r\n\r\n2\r\n00:00:02,500 --> 00:00:04,000\r\nSecond line\r\nwith two rows\r\n",
    )
    .unwrap();
    let mut s = demo();
    let r = s.execute("file.import", json!({"paths": [srt.to_string_lossy()]})).unwrap();
    assert_eq!(r["documents"][0]["captions"], 2, "{r}");
    let q = s.active_sequence().unwrap();
    let rate = q.settings.frame_rate;
    let tr = q.caption_tracks[0].clone();
    assert_eq!(tr.name, "talk");
    assert_eq!(tr.captions[0].start, rate.snap_nearest(Tick(TICKS_PER_SECOND / 2)), "snapped to frames");
    let first = tr.captions[0].id;
    let second = tr.captions[1].id;

    // edit text, split, merge, trim, move, add at playhead, delete — each one undoable
    s.execute("captions.setText", json!({"caption": first.0, "text": "Hi!", "speaker": "Ann"})).unwrap();
    let split_at = rate.tick_of(rate.frame_at(tr.captions[1].start) + 10);
    let r = s.execute("captions.split", json!({"caption": second.0, "time": split_at.0})).unwrap();
    let right = ClipId(r["captions"][0].as_u64().unwrap());
    assert_eq!(s.active_sequence().unwrap().caption_tracks[0].captions.len(), 3);
    s.execute("captions.merge", json!({"captions": [second.0, right.0]})).unwrap();
    assert_eq!(s.active_sequence().unwrap().caption_tracks[0].captions.len(), 2);
    s.execute("captions.trim", json!({"caption": second.0, "edge": "out", "deltaFrames": 12})).unwrap();
    s.execute("captions.move", json!({"captions": [second.0], "deltaFrames": 24})).unwrap();
    s.execute("playhead.set", json!({"seconds": 8.0})).unwrap();
    let r = s.execute("captions.add", json!({"text": "Added"})).unwrap();
    let added = ClipId(r["caption"].as_u64().unwrap());
    assert_eq!(s.state.caption_selection, vec![added]);
    s.execute("edit.clear", json!({})).unwrap();
    assert!(s.active_sequence().unwrap().find_caption(added).is_none(), "Clear deletes selected captions");
    s.execute("edit.undo", json!({})).unwrap();
    assert!(s.active_sequence().unwrap().find_caption(added).is_some());
    let list = s.execute("captions.list", json!({})).unwrap();
    assert_eq!(list["tracks"][0]["captions"][0]["text"], "Hi!");
    assert_eq!(list["tracks"][0]["captions"][0]["speaker"], "Ann");
    s.active_sequence().unwrap().check().unwrap();

    // export in all three formats and read back: same texts
    for ext in ["srt", "vtt", "scc", "ass"] {
        let path = dir.join(format!("out.{ext}")).to_string_lossy().to_string();
        let r = s.execute("captions.export", json!({"path": path})).unwrap();
        assert_eq!(r["captions"], 3, "{ext}: {r}");
        let back = cfa4_captions::parse(&std::fs::read(&path).unwrap(), cfa4_captions::Format::from_name(ext).unwrap()).unwrap();
        let texts: Vec<String> = back.cues.iter().map(|c| cfa4_project::plain_text(&c.text)).collect();
        assert_eq!(texts.len(), 3, "{ext}");
        assert_eq!(texts[0], "Hi!", "{ext}");
    }

    // the program renders captions; hiding the track removes them
    s.execute("playhead.set", json!({"seconds": 1.0})).unwrap();
    let with = s.render_program(0.25).unwrap();
    s.execute("captions.hideAll", json!({})).unwrap();
    let without = s.render_program(0.25).unwrap();
    let diff = with.px.iter().zip(&without.px).filter(|(a, b)| (*a - *b).abs() > 0.05).count();
    assert!(diff > 200, "captions change the picture ({diff} samples)");
    let half = with.w * 4 * (with.h / 2);
    let top_diff = with.px[..half].iter().zip(&without.px[..half]).filter(|(a, b)| (*a - *b).abs() > 0.05).count();
    assert_eq!(top_diff, 0, "bottom-anchored captions stay in the lower half");
    s.execute("captions.showAll", json!({})).unwrap();
    let plan = cfa4_render::plan::plan_frame(
        &s.project,
        s.state.active_sequence.unwrap(),
        s.playhead(),
        cfa4_render::RenderOptions { scale: 0.25, captions: true, ..Default::default() },
        &s.media.provider(s.project.clone(), s.services.clone()),
    );
    let cpu = cfa4_render::plan::execute_cpu(&plan);
    let pd = cpu.px.iter().zip(&with.px).filter(|(a, b)| (*a - *b).abs() > 0.02).count();
    assert!(pd < cpu.px.len() / 200, "the GPU plan matches the CPU render ({pd})");

    // save/open keeps caption tracks
    let proj = dir.join("cap.fcproj").to_string_lossy().to_string();
    s.execute("file.saveAs", json!({"path": proj})).unwrap();
    let before = s.active_sequence().unwrap().caption_tracks.clone();
    s.execute("file.open", json!({"path": proj})).unwrap();
    assert_eq!(s.active_sequence().unwrap().caption_tracks, before);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn caption_track_follows_sync_locked_insert() {
    let mut s = demo();
    s.execute("captions.newTrack", json!({"format": "CEA-608"})).unwrap();
    s.execute("playhead.set", json!({"seconds": 4.0})).unwrap();
    s.execute("captions.add", json!({"text": "later"})).unwrap();
    let start = s.active_sequence().unwrap().caption_tracks[0].captions[0].start;
    let item = s.project.items.values().find(|i| i.as_media().is_some_and(|m| m.info.has_video())).unwrap().id;
    s.execute("source.open", json!({"item": item.0})).unwrap();
    s.execute("playhead.set", json!({"seconds": 0.0})).unwrap();
    s.execute("source.insert", json!({})).unwrap();
    let after = s.active_sequence().unwrap().caption_tracks[0].captions[0].start;
    assert!(after > start, "caption moved right with the insert");
    s.active_sequence().unwrap().check().unwrap();
}

#[test]
fn caption_commands_need_tracks_and_navigate() {
    let mut s = demo();
    assert!(s.execute("captions.split", json!({})).is_err(), "disabled without captions");
    for (sec, text) in [(1.0, "one"), (3.0, "two"), (6.0, "three")] {
        s.execute("playhead.set", json!({"seconds": sec})).unwrap();
        s.execute("captions.add", json!({"text": text, "durationSeconds": 1.0})).unwrap();
    }
    s.execute("playhead.set", json!({"seconds": 0.0})).unwrap();
    s.execute("captions.next", json!({})).unwrap();
    s.execute("captions.next", json!({})).unwrap();
    let id = s.state.caption_selection[0];
    assert_eq!(s.active_sequence().unwrap().find_caption(id).unwrap().1.text, "two");
    s.execute("captions.previous", json!({})).unwrap();
    let id = s.state.caption_selection[0];
    assert_eq!(s.active_sequence().unwrap().find_caption(id).unwrap().1.text, "one");
    s.execute("captions.setStyle", json!({"color": "#ffff00", "anchor": "top", "size": 40})).unwrap();
    let st = &s.active_sequence().unwrap().caption_tracks[0].style;
    assert_eq!(st.color, [255, 255, 0, 255]);
    assert!(s.execute("captions.setStyle", json!({"anchor": "sideways"})).is_err());
    s.execute("captions.setTimes", json!({"caption": id.0, "startSeconds": 0.5, "endSeconds": 2.5})).unwrap();
    assert!(s.execute("captions.setTimes", json!({"caption": id.0, "endSeconds": 3.5})).is_err(), "would overlap `two`");
    s.execute("captions.deleteTrack", json!({"track": "C1"})).unwrap();
    assert!(s.active_sequence().unwrap().caption_tracks.is_empty());
}

#[test]
fn caption_list_track_filter_never_falls_back_to_every_track() {
    let mut s = demo();
    s.execute("captions.newTrack", json!({})).unwrap();
    s.execute("captions.newTrack", json!({})).unwrap();
    let all = s.execute("captions.list", json!({})).unwrap();
    let ids: Vec<u64> = all["tracks"].as_array().unwrap().iter().map(|t| t["id"].as_u64().unwrap()).collect();
    assert_eq!(ids.len(), 2, "{all}");
    for (i, id) in ids.iter().enumerate() {
        for sel in [json!(id), json!(format!("C{}", i + 1))] {
            let r = s.execute("captions.list", json!({"track": sel})).unwrap();
            let got: Vec<u64> = r["tracks"].as_array().unwrap().iter().map(|t| t["id"].as_u64().unwrap()).collect();
            assert_eq!(got, vec![*id], "{sel}");
        }
    }
    let missing = ids.iter().max().unwrap() + 999;
    for sel in [json!(missing), json!("C3"), json!("C0"), json!("nope")] {
        assert!(s.execute("captions.list", json!({"track": sel})).is_err(), "{sel} names no caption track");
    }
}

fn caption_spans(s: &Session) -> Vec<(f64, f64, String)> {
    let secs = |t: Tick| (t.seconds() * 10.0).round() / 10.0; // the demo sequence snaps to 23.976 fps frames
    s.active_sequence().unwrap().caption_tracks[0].captions.iter().map(|c| (secs(c.start), secs(c.end()), c.text.clone())).collect()
}

#[test]
fn captions_duplicate_copies_and_overwrites() {
    let mut s = demo();
    for (sec, text) in [(1.0, "one"), (3.0, "two")] {
        s.execute("playhead.set", json!({"seconds": sec})).unwrap();
        s.execute("captions.add", json!({"text": text, "durationSeconds": 1.0})).unwrap();
    }
    let one = s.active_sequence().unwrap().caption_tracks[0].captions[0].id;
    // Option-drag: a copy 5 s later, the original stays; the copy is selected
    let r = s.execute("captions.duplicate", json!({"captions": [one.0], "delta": 5 * TICKS_PER_SECOND})).unwrap();
    assert_eq!(caption_spans(&s), vec![(1.0, 2.0, "one".into()), (3.0, 4.0, "two".into()), (6.0, 7.0, "one".into())]);
    assert_eq!(s.state.caption_selection.len(), 1);
    assert_eq!(r["captions"][0].as_u64(), Some(s.state.caption_selection[0].0));
    // a copy dropped half over `two` overwrites that half
    s.execute("captions.duplicate", json!({"captions": [one.0], "delta": TICKS_PER_SECOND * 3 / 2})).unwrap();
    assert_eq!(caption_spans(&s)[1..3], [(2.5, 3.5, "one".into()), (3.5, 4.0, "two".into())]);
    // never before zero; zero delta is nothing
    s.execute("captions.duplicate", json!({"captions": [one.0], "delta": -100 * TICKS_PER_SECOND})).unwrap();
    assert_eq!(caption_spans(&s)[0], (0.0, 1.0, "one".into()));
    assert!(s.execute("captions.duplicate", json!({"captions": [one.0], "delta": 0})).is_err());
    assert!(s.execute("captions.duplicate", json!({"captions": [one.0]})).is_err(), "needs a delta");
    assert!(s.execute("captions.duplicate", json!({"captions": [], "delta": TICKS_PER_SECOND})).is_err(), "needs a caption");
    let before = s.active_sequence().unwrap().caption_tracks[0].captions.len();
    s.execute("captions.duplicate", json!({"captions": [one.0, one.0], "delta": 20 * TICKS_PER_SECOND})).unwrap();
    assert_eq!(s.active_sequence().unwrap().caption_tracks[0].captions.len(), before + 1, "a caption named twice is copied once");
    s.active_sequence().unwrap().check().unwrap();
}

#[test]
fn captions_copy_cut_and_paste() {
    let mut s = demo();
    // Copy / Paste with only captions selected copies captions, pasted at the playhead
    s.execute("playhead.set", json!({"seconds": 1.0})).unwrap();
    s.execute("captions.add", json!({"text": "hi", "durationSeconds": 1.0})).unwrap();
    assert!(s.state.selection.is_empty());
    assert_eq!(s.execute("edit.copy", json!({})).unwrap()["copied"], 1);
    s.execute("playhead.set", json!({"seconds": 10.0})).unwrap();
    s.execute("edit.paste", json!({})).unwrap();
    assert_eq!(caption_spans(&s), vec![(1.0, 2.0, "hi".into()), (10.0, 11.0, "hi".into())]);
    assert!((s.playhead().seconds() - 11.0).abs() < 0.05, "the playhead moves past the paste");
    // Cut takes it away and Paste puts it back
    s.execute("edit.cut", json!({})).unwrap();
    assert_eq!(caption_spans(&s), vec![(1.0, 2.0, "hi".into())]);
    s.execute("playhead.set", json!({"seconds": 4.0})).unwrap();
    s.execute("edit.paste", json!({})).unwrap();
    assert_eq!(caption_spans(&s)[1], (4.0, 5.0, "hi".into()));
    // copying clips afterwards makes Paste place clips again, not captions
    let clip = s.active_sequence().unwrap().video_tracks[0].items[0].id;
    s.execute("timeline.select", json!({"clips": [clip.0]})).unwrap();
    s.execute("edit.copy", json!({})).unwrap();
    assert!(s.state.caption_clipboard.is_empty() && !s.state.clipboard.is_empty());
    // undo takes back a caption paste as one step
    let mut s = demo();
    s.execute("captions.add", json!({"text": "x", "durationSeconds": 1.0})).unwrap();
    s.execute("edit.copy", json!({})).unwrap();
    s.execute("playhead.set", json!({"seconds": 5.0})).unwrap();
    s.execute("edit.paste", json!({})).unwrap();
    s.execute("edit.undo", json!({})).unwrap();
    assert_eq!(caption_spans(&s).len(), 1);
}

#[test]
fn set_style_font_style() {
    let mut s = demo();
    s.execute("captions.add", json!({"text": "Styled", "seconds": 1.0})).unwrap();
    assert_eq!(s.active_sequence().unwrap().caption_tracks[0].style.font_style, "SemiBold");
    s.execute("captions.setStyle", json!({"fontStyle": " Medium "})).unwrap();
    assert_eq!(s.active_sequence().unwrap().caption_tracks[0].style.font_style, "Medium");
    assert_eq!(s.execute("captions.list", json!({})).unwrap()["tracks"][0]["style"]["fontStyle"], "Medium");
    s.execute("captions.setStyle", json!({"reset": true})).unwrap();
    assert_eq!(s.active_sequence().unwrap().caption_tracks[0].style.font_style, "SemiBold");
}

const DCP_REEL: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<SubtitleReel xmlns="http://www.smpte-ra.org/schemas/428-7/2010/DCST">
  <Id>urn:uuid:7c5bd5b8-3b0f-4a3b-9b1e-1c2d3e4f5a6b</Id>
  <ContentTitleText>Reel</ContentTitleText>
  <Language>hu</Language>
  <EditRate>24 1</EditRate>
  <TimeCodeRate>24</TimeCodeRate>
  <StartTime>01:00:00:00</StartTime>
  <SubtitleList>
    <Font Italic="no">
      <Subtitle SpotNumber="1" TimeIn="01:00:01:00" TimeOut="01:00:03:00"><Text Valign="bottom" Vposition="10">Jó estét!</Text></Subtitle>
      <Subtitle SpotNumber="2" TimeIn="01:00:04:00" TimeOut="01:00:06:00"><Text Valign="bottom" Vposition="10"><Font Italic="yes">Második</Font></Text></Subtitle>
    </Font>
  </SubtitleList>
</SubtitleReel>
"#;

#[test]
fn dcp_timed_text_mxf_and_dcst_xml_import_as_caption_tracks() {
    let dir = std::env::temp_dir().join(format!("fc-dcst-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mxf = dir.join("sub_reel1.mxf");
    std::fs::write(&mxf, cfa4_mxf::testing::build_timed_text(DCP_REEL.as_bytes(), &[("application/x-font-opentype", b"font")])).unwrap();
    let xml = dir.join("reel2.xml");
    std::fs::write(&xml, DCP_REEL).unwrap();
    let mut s = demo();
    let r = s.execute("file.import", json!({"paths": [mxf.to_string_lossy()]})).unwrap();
    assert_eq!(r["documents"][0]["captions"], 2, "{r}");
    assert_eq!(r["documents"][0]["format"], "D-Cinema subtitles (ST 428-7)");
    let q = s.active_sequence().unwrap();
    let tr = &q.caption_tracks[0];
    assert_eq!(tr.name, "sub_reel1 (hu)");
    assert_eq!(tr.captions[0].start, q.settings.frame_rate.snap_nearest(Tick(TICKS_PER_SECOND)), "one second after StartTime");
    assert_eq!(tr.captions[0].text, "Jó estét!");
    assert_eq!(tr.captions[1].text, "<i>Második</i>");
    let r = s.execute("file.import", json!({"paths": [xml.to_string_lossy()]})).unwrap();
    assert_eq!(r["documents"][0]["captions"], 2, "{r}");
    assert_eq!(s.active_sequence().unwrap().caption_tracks[0].name, "reel2");
    // a damaged timed text file is an error, not a crash or a media item
    let mut bad = std::fs::read(&mxf).unwrap();
    let at = bad.windows(9).position(|w| w == b"<Subtitle").unwrap();
    bad[at + 1] = b'!';
    let broken = dir.join("broken.mxf");
    std::fs::write(&broken, bad).unwrap();
    assert!(s.execute("file.import", json!({"paths": [broken.to_string_lossy()]})).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

/// #929: closed captions in an MXF file's ANC data (ST 436-1 elements carrying ST 334-2 CDPs)
/// import as a caption track with the same cues as the MCC file of those CDPs.
#[test]
fn mxf_anc_closed_captions_import_as_a_caption_track() {
    let doc = cfa4_captions::Document {
        cues: vec![
            cfa4_captions::Cue { start: Tick(TICKS_PER_SECOND), end: Tick(3 * TICKS_PER_SECOND), text: "Hello ANC".into(), ..Default::default() },
            cfa4_captions::Cue { start: Tick(4 * TICKS_PER_SECOND), end: Tick(6 * TICKS_PER_SECOND), text: "Second line".into(), ..Default::default() },
        ],
        ..Default::default()
    };
    let mcc = cfa4_captions::mcc::write_with(&doc, false, true, true);
    let expected = cfa4_captions::mcc::parse(&mcc).unwrap();
    // the MCC file's CDPs, frame by frame (non-drop 30 fps labels on the 29.97 grid)
    let mut frames: Vec<Vec<u8>> = Vec::new();
    for l in mcc.lines().filter(|l| !l.starts_with("//") && !l.contains('=')) {
        let Some((tc, data)) = l.split_once('\t') else { continue };
        let p: Vec<usize> = tc.split([':', ';']).map(|x| x.parse().unwrap()).collect();
        let frame = ((p[0] * 60 + p[1]) * 60 + p[2]) * 30 + p[3];
        frames.resize(frame + 1, cfa4_mxf::testing::anc_element(&[], false));
        frames[frame] = cfa4_mxf::testing::anc_element(&[cfa4_captions::mcc::expand(data).unwrap()], false);
    }
    assert!(frames.len() > 150, "{} frames", frames.len());
    let dir = std::env::temp_dir().join(format!("fc-anc-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mxf = dir.join("xdcam_cc.mxf");
    std::fs::write(&mxf, cfa4_mxf::testing::build_anc((30000, 1001), &frames)).unwrap();
    let mut s = demo();
    let r = s.execute("file.import", json!({"paths": [mxf.to_string_lossy()]}));
    let r = match r {
        Ok(r) => r,
        Err(e) => panic!("{e}"),
    };
    assert_eq!(r["documents"][0]["format"], "MXF ANC captions", "{r}");
    assert_eq!(r["documents"][0]["captions"], 2, "{r}");
    // #1068: CEA-608 CC1 and CEA-708 service 1 each become a track
    let q = s.active_sequence().unwrap();
    let mut names: Vec<&str> = q.caption_tracks.iter().map(|t| t.name.as_str()).collect();
    names.sort_unstable();
    assert_eq!(names, ["xdcam_cc (CC1)", "xdcam_cc (SERVICE1)"]);
    for tr in &q.caption_tracks {
        assert_eq!(tr.captions.len(), expected.cues.len());
        for (c, e) in tr.captions.iter().zip(&expected.cues) {
            assert_eq!(c.text, e.text);
            assert!((c.start.0 - q.settings.frame_rate.snap_nearest(e.start).0).abs() <= q.settings.frame_rate.tick_of(1).0, "{}", tr.name);
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// An MXF file without caption distribution packets: CC1 in digitised line 21 VI lines (10-bit,
/// luma and colour difference), CC3 in ST 334-1 CEA-608 packets on field 2. Each channel
/// becomes its own caption track with the right texts and times.
#[test]
fn mxf_line21_and_cea608_packets_import_per_channel() {
    use cfa4_captions::cea608::{line21_samples, with_parity};
    use cfa4_mxf::testing::{anc_element, build_anc, build_vi, vi_element};
    let cue = |a: i64, b: i64, t: &str| cfa4_captions::Cue {
        start: Tick(a * TICKS_PER_SECOND),
        end: Tick(b * TICKS_PER_SECOND),
        text: t.into(),
        ..Default::default()
    };
    let cc1 = cfa4_captions::Document { cues: vec![cue(1, 3, "From line 21"), cue(4, 6, "Second one")], ..Default::default() };
    let cc3 = cfa4_captions::Document { cues: vec![cue(2, 4, "Field two")], ..Default::default() };
    let rate = cfa4_time::FrameRate::new(30000, 1001);
    let expect = |d: &cfa4_captions::Document| {
        let s = cfa4_captions::scc::schedule(d);
        cfa4_captions::scc::decode_pairs(s.into_iter().map(|(f, (a, b))| (f, a, b)), rate)
    };
    let s1 = cfa4_captions::scc::schedule(&cc1);
    // field 2 carries CC3 with the misc control codes 15h instead of 14h
    let s3: std::collections::BTreeMap<i64, (u8, u8)> =
        cfa4_captions::scc::schedule(&cc3).into_iter().map(|(f, (a, b))| (f, (if a == 0x14 { 0x15 } else { a }, b))).collect();
    let frames = s1.keys().chain(s3.keys()).max().map_or(0, |&f| f as usize + 2);
    let dir = std::env::temp_dir().join(format!("fc-l21-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    // line 21 as 4:2:2 Cb Y Cr Y samples (coding 9), chroma at 512
    let vi: Vec<Vec<u8>> = (0..frames as i64)
        .map(|f| {
            let (a, b) = s1.get(&f).copied().unwrap_or((0, 0));
            let luma = line21_samples(with_parity(a), with_parity(b), 720, 20.0);
            let both: Vec<u16> = luma.iter().flat_map(|&y| [512, y]).collect();
            vi_element(&[(21, 2, 9, both), (284, 3, 7, vec![64; 720])])
        })
        .collect();
    let anc: Vec<Vec<u8>> = (0..frames as i64)
        .map(|f| match s3.get(&f) {
            Some(&(a, b)) => anc_element(&[vec![0x61, 0x02, 3, 0x09, with_parity(a), with_parity(b)]], false),
            None => anc_element(&[], false),
        })
        .collect();
    let mut s = demo();
    for (name, bytes, want) in [
        ("vbi_cc.mxf", build_vi((30000, 1001), &vi), vec![("vbi_cc (CC1)", expect(&cc1))]),
        ("anc608.mxf", build_anc((30000, 1001), &anc), vec![("anc608 (CC3)", expect(&cc3))]),
    ] {
        let mxf = dir.join(name);
        std::fs::write(&mxf, bytes).unwrap();
        let r = match s.execute("file.import", json!({"paths": [mxf.to_string_lossy()]})) {
            Ok(r) => r,
            Err(e) => panic!("{e}"),
        };
        assert_eq!(r["documents"][0]["format"], "MXF line 21 captions", "{r}");
        let q = s.active_sequence().unwrap();
        for (track, cues) in want {
            assert!(!cues.is_empty());
            let tr = q.caption_tracks.iter().find(|t| t.name == track).unwrap_or_else(|| panic!("no {track}: {r}"));
            assert_eq!(tr.format, cfa4_project::CaptionFormat::Cea608);
            assert_eq!(tr.captions.len(), cues.len(), "{track}");
            for (c, e) in tr.captions.iter().zip(&cues) {
                assert_eq!(c.text, e.text);
                assert_eq!(c.start, q.settings.frame_rate.snap_nearest(e.start));
            }
        }
    }
    // #1068: CDPs with CC1 next to ST 334-1 packets with CC3: both channels come in, CC3 from
    // the 334-1 packets
    let both: Vec<Vec<u8>> = (0..frames as i64)
        .map(|f| {
            let (a, b) = s1.get(&f).copied().unwrap_or((0x80, 0x80));
            let cc = [0xfc, with_parity(a), with_parity(b)];
            let mut cdp = vec![0x96, 0x69, 16, 0x4f, 0x43, 0, f as u8, 0x72, 0xe1];
            cdp.extend_from_slice(&cc);
            cdp.extend_from_slice(&[0x74, 0, f as u8, 0]);
            let mut packets = vec![[vec![0x61, 0x01, cdp.len() as u8], cdp].concat()];
            if let Some(&(a, b)) = s3.get(&f) {
                packets.push(vec![0x61, 0x02, 3, 0x09, with_parity(a), with_parity(b)]);
            }
            anc_element(&packets, false)
        })
        .collect();
    let mxf = dir.join("mixed.mxf");
    std::fs::write(&mxf, build_anc((30000, 1001), &both)).unwrap();
    let r = s.execute("file.import", json!({"paths": [mxf.to_string_lossy()]})).unwrap();
    let formats: Vec<&str> = r["documents"].as_array().unwrap().iter().filter_map(|d| d["format"].as_str()).collect();
    assert_eq!(formats, ["MXF ANC captions", "MXF line 21 captions"], "{r}");
    let q = s.active_sequence().unwrap();
    for (track, cues) in [("mixed (CC1)", expect(&cc1)), ("mixed (CC3)", expect(&cc3))] {
        let tr = q.caption_tracks.iter().find(|t| t.name == track).unwrap_or_else(|| panic!("no {track}: {r}"));
        let got: Vec<&str> = tr.captions.iter().map(|c| c.text.as_str()).collect();
        assert_eq!(got, cues.iter().map(|c| c.text.as_str()).collect::<Vec<_>>(), "{track}");
    }
    assert!(!q.caption_tracks.iter().any(|t| t.name.starts_with("mixed (SERVICE")));
    let _ = std::fs::remove_dir_all(&dir);
}

/// #936: PNG image subtitles in a DCP timed text track file (and beside a subtitle XML) import as
/// still clips on new video tracks above the others: at their times, positioned by their
/// alignment, with their fades as Opacity keyframes; overlapping ones get a track each, a missing
/// resource is a warning, and the whole import is one undo step.
#[test]
fn dcp_image_subtitles_import_as_positioned_still_clips() {
    use cfa4_project::ParamValue;
    const IMAGE_REEL: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<SubtitleReel xmlns="http://www.smpte-ra.org/schemas/428-7/2010/DCST">
  <Language>hu</Language>
  <EditRate>24 1</EditRate>
  <TimeCodeRate>24</TimeCodeRate>
  <StartTime>00:00:00:00</StartTime>
  <SubtitleList>
    <Subtitle SpotNumber="1" TimeIn="00:00:01:00" TimeOut="00:00:03:00">
      <Image Valign="bottom" Vposition="10">urn:uuid:20202020-2020-2020-2020-202020202020</Image>
    </Subtitle>
    <Subtitle SpotNumber="2" TimeIn="00:00:02:00" TimeOut="00:00:04:00" FadeUpTime="00:00:00:00" FadeDownTime="00:00:00:00">
      <Image Valign="top" Vposition="5" Halign="left" Hposition="10">urn:uuid:20202020-2020-2020-2020-202020202020</Image>
    </Subtitle>
    <Subtitle SpotNumber="3" TimeIn="00:00:05:00" TimeOut="00:00:06:00">
      <Image>urn:uuid:99999999-9999-9999-9999-999999999999</Image>
    </Subtitle>
  </SubtitleList>
</SubtitleReel>
"#;
    let mut png = Vec::new();
    image::RgbaImage::from_pixel(200, 50, image::Rgba([255, 255, 255, 200])).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
    let dir = std::env::temp_dir().join(format!("fc-dcst-png-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mxf = dir.join("sub_img.mxf");
    std::fs::write(&mxf, cfa4_mxf::testing::build_timed_text(IMAGE_REEL.as_bytes(), &[("image/png", &png)])).unwrap();
    let mut s = demo();
    let tracks_before = s.active_sequence().unwrap().video_tracks.len();
    let captions_before = s.active_sequence().unwrap().caption_tracks.len();
    let r = s.execute("file.import", json!({"paths": [mxf.to_string_lossy()]})).unwrap();
    let doc = &r["documents"][0];
    assert_eq!(doc["images"], 2, "{r}");
    assert_eq!(doc["imageTracks"], 2, "overlapping subtitles take a track each: {r}");
    assert!(doc["warnings"].as_array().unwrap().iter().any(|w| w.as_str().unwrap().contains("99999999")), "{r}");
    let extracted = dir.join("sub_img_20202020-2020-2020-2020-202020202020.png");
    assert_eq!(std::fs::read(&extracted).unwrap(), png, "the PNG is written beside the MXF");
    let q = s.active_sequence().unwrap();
    assert_eq!(q.caption_tracks.len(), captions_before, "no text, no caption track");
    assert_eq!(q.video_tracks.len(), tracks_before + 2);
    let (w, h) = (f64::from(q.settings.width), f64::from(q.settings.height));
    let first = &q.video_tracks[tracks_before];
    assert_eq!(first.name, "sub_img (hu)");
    let clip = &first.items[0];
    assert_eq!(clip.start, q.settings.frame_rate.snap_nearest(Tick(TICKS_PER_SECOND)));
    assert_eq!(clip.duration, q.settings.frame_rate.snap_nearest(Tick(2 * TICKS_PER_SECOND)));
    let motion = clip.effects.iter().find(|e| e.effect == "motion").unwrap();
    let ParamValue::Vec2(pos) = motion.param("position").unwrap().value else { panic!() };
    // centred, bottom edge 10 % above the bottom
    assert_eq!((pos.x, pos.y), (w / 2.0, h - h * 0.1 - 25.0));
    let ParamValue::Vec2(anchor) = motion.param("anchor").unwrap().value else { panic!() };
    assert_eq!((anchor.x, anchor.y), (100.0, 25.0));
    // the default two-unit fades
    let fades = &clip.effects.iter().find(|e| e.effect == "opacity").unwrap().param("opacity").unwrap().keyframes;
    let k: Vec<f64> = fades.iter().map(|k| if let ParamValue::Float(v) = k.value { v } else { -1.0 }).collect();
    assert_eq!(k, vec![0.0, 100.0, 100.0, 0.0]);
    assert_eq!(fades[1].time, q.settings.frame_rate.snap_nearest(Tick::from_rational(2, 1, 24)));
    let second = &q.video_tracks[tracks_before + 1].items[0];
    let ParamValue::Vec2(pos) = second.effects.iter().find(|e| e.effect == "motion").unwrap().param("position").unwrap().value else { panic!() };
    assert_eq!((pos.x, pos.y), (w * 0.1 + 100.0, h * 0.05 + 25.0));
    assert!(second.effects.iter().find(|e| e.effect == "opacity").unwrap().param("opacity").unwrap().keyframes.is_empty(), "no fades");
    // one undo step takes it all back
    s.execute("edit.undo", json!({})).unwrap();
    assert_eq!(s.active_sequence().unwrap().video_tracks.len(), tracks_before);
    // importing again uses the PNG already written
    s.execute("file.import", json!({"paths": [mxf.to_string_lossy()]})).unwrap();
    assert!(!dir.join("sub_img_20202020-2020-2020-2020-202020202020 (2).png").exists());
    // a subtitle XML finds its PNGs by UUID beside it
    std::fs::write(dir.join("reel.xml"), IMAGE_REEL).unwrap();
    std::fs::write(dir.join("20202020-2020-2020-2020-202020202020.png"), &png).unwrap();
    let r = s.execute("file.import", json!({"paths": [dir.join("reel.xml").to_string_lossy()]})).unwrap();
    assert_eq!(r["documents"][0]["images"], 2, "{r}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn fade_keyframes_share_a_short_clip() {
    use super::fade_keyframes;
    let t = |n: i64| Tick(n);
    assert_eq!(fade_keyframes(t(100), t(0), t(0)), vec![]);
    assert_eq!(fade_keyframes(t(100), t(10), t(0)), vec![(t(0), 0.0), (t(10), 100.0)]);
    assert_eq!(fade_keyframes(t(100), t(0), t(10)), vec![(t(0), 100.0), (t(90), 100.0), (t(100), 0.0)]);
    // 60 + 60 in 100: 50 each, no plateau
    assert_eq!(fade_keyframes(t(100), t(60), t(60)), vec![(t(0), 0.0), (t(50), 100.0), (t(100), 0.0)]);
    assert_eq!(fade_keyframes(t(100), t(i64::MAX), t(-5)), vec![(t(0), 0.0), (t(100), 100.0)]);
}

/// AC-16: a caption command with a stale `expectedRevision` is refused and writes nothing; the
/// revision goes up with every change, also through undo and redo, and never repeats for
/// different content.
#[test]
fn caption_revisions_refuse_stale_writers_and_never_repeat() {
    let mut s = demo();
    s.execute("captions.newTrack", json!({})).unwrap();
    let rev = |s: &Session| s.active_sequence().unwrap().caption_tracks[0].revision;
    assert_eq!(rev(&s), 0);
    s.execute("playhead.set", json!({"seconds": 1.0})).unwrap();
    let r = s.execute("captions.add", json!({"text": "One"})).unwrap();
    let one = r["caption"].as_u64().unwrap();
    assert_eq!(rev(&s), 1, "the add changed the track");

    // a writer that read revision 1 edits; a second one with the same stale revision is refused
    s.execute("captions.setText", json!({"caption": one, "text": "A", "expectedRevision": 1})).unwrap();
    assert_eq!(rev(&s), 2);
    let before = s.active_sequence().unwrap().caption_tracks[0].clone();
    let err = s.execute("captions.setText", json!({"caption": one, "text": "B", "expectedRevision": 1})).unwrap_err();
    assert!(matches!(err, crate::EngineError::StaleRevision { expected: 1, current: 2, .. }), "{err}");
    assert!(err.to_string().starts_with("CONFLICT_STALE_REVISION"), "{err}");
    assert_eq!(s.active_sequence().unwrap().caption_tracks[0], before, "a refused command writes nothing");
    let err = s.execute("captions.delete", json!({"captions": [one], "expectedRevision": 0})).unwrap_err();
    assert!(matches!(err, crate::EngineError::StaleRevision { .. }), "{err}");
    assert!(matches!(
        s.execute("captions.setText", json!({"caption": one, "text": "x", "expectedRevision": -1})).unwrap_err(),
        crate::EngineError::BadParams { .. }
    ));
    // no expectedRevision: as before
    s.execute("captions.setText", json!({"caption": one, "text": "C"})).unwrap();
    assert_eq!(rev(&s), 3);

    // a command that changes nothing leaves the revision alone
    s.execute("captions.list", json!({})).unwrap();
    assert_eq!(rev(&s), 3);

    // undo/redo: the revision keeps rising and the state it shows never reuses an old number
    let text = |s: &Session| s.active_sequence().unwrap().caption_tracks[0].captions[0].text.clone();
    let mut seen = std::collections::HashMap::new();
    seen.insert(rev(&s), text(&s));
    for step in ["edit.undo", "edit.undo", "edit.redo", "edit.redo"] {
        s.execute(step, json!({})).unwrap();
        let (r, t) = (rev(&s), text(&s));
        if let Some(prev) = seen.insert(r, t.clone()) {
            assert_eq!(prev, t, "revision {r} was shown for different text after {step}");
        }
    }
    // after undo the next edit gets a number no earlier state had
    s.execute("edit.undo", json!({})).unwrap();
    let after_undo = rev(&s);
    s.execute("captions.setText", json!({"caption": one, "text": "D", "expectedRevision": after_undo})).unwrap();
    assert!(rev(&s) > after_undo);
    assert!(!seen.contains_key(&rev(&s)), "fresh number");

    // the revision is part of captions.list
    let r = s.execute("captions.list", json!({})).unwrap();
    assert_eq!(r["tracks"][0]["revision"], rev(&s));
}

#[test]
fn ass_import_keeps_styles_and_export_writes_them_back() {
    let dir = std::env::temp_dir().join(format!("fc-ass-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let src = dir.join("sign.ass");
    let text = "[Script Info]\nTitle: T\nPlayResX: 1280\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Arial,40,&H00FFFFFF,&H000000FF,&H00112233,&H80000000,-1,0,0,0,100,100,0,0,1,2,1,8,10,10,30,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 1,0:00:01.00,0:00:02.50,Default,Bob,0,0,0,,Hello\\Nworld\n";
    std::fs::write(&src, text).unwrap();
    let mut s = demo();
    let r = s.execute("file.import", json!({"paths": [src.to_string_lossy()]})).unwrap();
    assert_eq!(r["documents"][0]["captions"], 1, "{r}");
    let tr = s.active_sequence().unwrap().caption_tracks[0].clone();
    assert_eq!(tr.styles.len(), 1);
    assert_eq!(tr.captions[0].ext.layer, 1);
    assert!(tr.extra.ass_script_info.iter().any(|(k, v)| k == "PlayResX" && v == "1280"));
    let out = dir.join("out.ass").to_string_lossy().to_string();
    s.execute("captions.export", json!({"path": out})).unwrap();
    let back = cfa4_captions::ass::parse(&std::fs::read_to_string(&out).unwrap()).unwrap();
    assert_eq!(back.info("PlayResX"), Some("1280"));
    assert_eq!(back.styles.len(), 1);
    assert_eq!(back.styles[0].values[7], "-1", "bold survives the round trip");
    assert_eq!(back.events[0].layer, 1);
    assert_eq!(back.events[0].text, "Hello\\Nworld");
}

/// F3.6 prerequisite: every imported cue gets a stable `cue_uuid` (ASS and the other formats), and
/// ASS karaoke tags become word times (offsets from the cue start).
#[test]
fn imported_cues_get_uuids_and_ass_karaoke_becomes_word_times() {
    let dir = std::env::temp_dir().join(format!("fc-uuid-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let ass = dir.join("k.ass");
    let text = "[Script Info]\nPlayResX: 1280\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Arial,40,&H00FFFFFF,&H000000FF,&H00112233,&H80000000,-1,0,0,0,100,100,0,0,1,2,1,8,10,10,30,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:01.00,0:00:03.00,Default,,0,0,0,,{\\k50}Ka{\\k150}ra\nDialogue: 0,0:00:04.00,0:00:05.00,Default,,0,0,0,,plain\n";
    std::fs::write(&ass, text).unwrap();
    let srt = dir.join("a.srt");
    std::fs::write(&srt, "1\n00:00:01,000 --> 00:00:02,000\none\n\n2\n00:00:03,000 --> 00:00:04,000\ntwo\n").unwrap();
    let mut s = demo();
    s.execute("captions.import", json!({"path": ass.to_string_lossy()})).unwrap();
    s.execute("captions.import", json!({"path": srt.to_string_lossy()})).unwrap();
    let q = s.active_sequence().unwrap();
    let mut all = std::collections::HashSet::new();
    for t in &q.caption_tracks {
        for c in &t.captions {
            assert!(!c.ext.cue_uuid.is_empty());
            assert!(all.insert(c.ext.cue_uuid.clone()), "uuids are distinct across tracks");
        }
    }
    assert_eq!(all.len(), 4);
    let karaoke = q.caption_tracks.iter().flat_map(|t| t.captions.iter()).find(|c| c.text.contains("Ka")).unwrap();
    let cs = cfa4_time::TICKS_PER_SECOND / 100;
    let w: Vec<(i64, i64)> = karaoke.ext.word_times.iter().map(|w| (w.start.0, w.end.0)).collect();
    assert_eq!(w, vec![(0, 50 * cs), (50 * cs, 200 * cs)].into_iter().map(|(a, b)| (a, b.min(karaoke.duration.0))).collect::<Vec<_>>());
}

/// F2.5: a stale-revision error says what changed since the caller's revision, and
/// `captions.changes` returns the logged steps with a UUIDv7 `opId`.
#[test]
fn stale_revision_error_lists_the_changed_cues() {
    let mut s = demo();
    s.execute("captions.newTrack", json!({})).unwrap();
    s.execute("playhead.set", json!({"seconds": 1.0})).unwrap();
    let one = s.execute("captions.add", json!({"text": "One"})).unwrap()["caption"].as_u64().unwrap();
    let rev = |s: &Session| s.active_sequence().unwrap().caption_tracks[0].revision;
    let seen = rev(&s);
    s.execute("captions.setText", json!({"caption": one, "text": "Uno"})).unwrap();
    s.execute("captions.setTimes", json!({"caption": one, "startSeconds": 1.5, "endSeconds": 3.0})).ok();
    let err = s.execute("captions.setText", json!({"caption": one, "text": "late", "expectedRevision": seen})).unwrap_err();
    let msg = err.to_string();
    assert!(msg.starts_with("CONFLICT_STALE_REVISION"), "{msg}");
    assert!(msg.contains("changed (text"), "the error names the changed field: {msg}");

    let r = s.execute("captions.changes", json!({"sinceRevision": seen})).unwrap();
    assert_eq!(r["complete"], true, "{r}");
    let entries = r["entries"].as_array().unwrap();
    assert!(!entries.is_empty());
    assert_eq!(entries[0]["command"], "captions.setText");
    assert_eq!(entries[0]["baseRevision"], seen);
    let op = entries[0]["opId"].as_str().unwrap();
    assert_eq!(op.len(), 36);
    assert_eq!(op.as_bytes()[14], b'7', "UUIDv7: {op}");
    assert_eq!(entries[0]["changes"][0]["kind"], "changed");
    assert_eq!(entries[0]["changes"][0]["fields"][0], "text");

    // since 0 also shows the add; a deleted cue is logged as removed
    let all = s.execute("captions.changes", json!({"sinceRevision": 0})).unwrap();
    assert_eq!(all["entries"][0]["changes"][0]["kind"], "added", "{all}");
    s.execute("captions.delete", json!({"captions": [one]})).unwrap();
    let last = s.execute("captions.changes", json!({"sinceRevision": rev(&s) - 1})).unwrap();
    assert_eq!(last["entries"][0]["changes"][0]["kind"], "removed", "{last}");
    assert!(s.execute("captions.changes", json!({"track": 999_999})).is_err());
}

#[test]
fn change_log_is_bounded() {
    use crate::caption_revision::{ChangeEntry, ChangeLog, CueChange, MAX_LOGGED_CUES};
    let mut log = ChangeLog::default();
    for i in 0..(MAX_LOGGED_CUES as u64 / 100 + 50) {
        log.push_for_test(ChangeEntry {
            op_id: String::new(),
            track: 1,
            command: "x".into(),
            base_revision: i,
            revision: i + 1,
            track_changed: false,
            changes: (0..100).map(|c| CueChange { caption: c, cue_uuid: String::new(), kind: "changed", fields: vec!["text"] }).collect(),
            truncated: false,
        });
    }
    let (entries, complete) = log.since(1, 0);
    assert!(entries.len() * 100 <= MAX_LOGGED_CUES + 100, "{} entries kept", entries.len());
    assert!(!complete, "dropped entries are reported as an incomplete list");
}

/// F3.1: `captions.setCue` edits style/layer/review/lock, listing exposes them, a locked cue
/// refuses text edits, and the command is revision-guarded.
#[test]
fn set_cue_edits_properties_and_edit_lock_refuses_edits() {
    let dir = std::env::temp_dir().join(format!("fc-cue-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let src = dir.join("cue.ass");
    let text = "[Script Info]\nPlayResX: 1280\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Arial,40,&H00FFFFFF,&H000000FF,&H00112233,&H80000000,0,0,0,0,100,100,0,0,1,2,1,2,10,10,30,1\nStyle: Sign,Arial,30,&H00FFFFFF,&H000000FF,&H00112233,&H80000000,0,0,0,0,100,100,0,0,1,2,1,8,10,10,30,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:01.00,0:00:02.50,Default,,0,0,0,,Hello\n";
    std::fs::write(&src, text).unwrap();
    let mut s = demo();
    s.execute("file.import", json!({"paths": [src.to_string_lossy()]})).unwrap();
    let list = s.execute("captions.list", json!({})).unwrap();
    let cue = list["tracks"][0]["captions"][0]["id"].as_u64().unwrap();
    assert_eq!(list["tracks"][0]["styles"], json!(["Default", "Sign"]));
    assert_eq!(list["tracks"][0]["captions"][0]["review"], "draft");
    let rev = list["tracks"][0]["revision"].as_u64().unwrap();

    s.execute("captions.setCue", json!({"caption": cue, "style": "Sign", "layer": 2, "review": "approved", "expectedRevision": rev})).unwrap();
    let c = &s.execute("captions.list", json!({})).unwrap()["tracks"][0]["captions"][0].clone();
    assert_eq!((c["style"].as_str(), c["layer"].as_i64(), c["review"].as_str()), (Some("Sign"), Some(2), Some("approved")));
    // stale revision is refused
    let err = s.execute("captions.setCue", json!({"caption": cue, "layer": 5, "expectedRevision": rev})).unwrap_err();
    assert!(err.to_string().starts_with("CONFLICT_STALE_REVISION"));
    // unknown style, review and bad types are refused
    assert!(s.execute("captions.setCue", json!({"caption": cue, "style": "Nope"})).is_err());
    assert!(s.execute("captions.setCue", json!({"caption": cue, "review": "x"})).is_err());
    assert!(s.execute("captions.setCue", json!({"caption": cue})).is_err());

    s.execute("captions.setCue", json!({"caption": cue, "editLock": true})).unwrap();
    assert!(s.execute("captions.setText", json!({"caption": cue, "text": "changed"})).is_err());
    s.execute("captions.setCue", json!({"caption": cue, "editLock": false})).unwrap();
    s.execute("captions.setText", json!({"caption": cue, "text": "changed"})).unwrap();
}

/// (clip id, start) of the clips on V1, and every caption's start.
fn v1_and_caption_starts(s: &Session) -> (Vec<(u64, Tick)>, Vec<Tick>) {
    let q = s.active_sequence().unwrap();
    (q.video_tracks[0].items.iter().map(|i| (i.id.0, i.start)).collect(), q.caption_tracks[0].captions.iter().map(|c| c.start).collect())
}

#[test]
fn timeline_move_takes_the_listed_captions_along_in_one_undo_step() {
    let mut s = demo();
    for (sec, text) in [(1.0, "early"), (9.0, "late one"), (12.0, "late two")] {
        s.execute("playhead.set", json!({"seconds": sec})).unwrap();
        s.execute("captions.add", json!({"text": text, "durationSeconds": 1.0})).unwrap();
    }
    let q = s.active_sequence().unwrap();
    let ids: Vec<u64> = q.caption_tracks[0].captions.iter().map(|c| c.id.0).collect();
    let (clip, start) = (q.video_tracks[0].items[2].id, q.video_tracks[0].items[2].start);
    let (clips_before, caps_before) = v1_and_caption_starts(&s);
    let undo_before = s.history.undo.len();
    let shift = 2 * TICKS_PER_SECOND;

    // the captions named move by the clip's own offset; `early` is not named and stays
    let r = s
        .execute(
            "timeline.move",
            json!({"moves": [{"clip": clip.0, "track": "V1", "time": (start + Tick(shift)).0}], "linked": false, "captions": [ids[1], ids[2], ids[1]]}),
        )
        .unwrap();
    assert_eq!(r["captions"], json!([ids[1], ids[2]]), "each caption once");
    let (clips_after, caps_after) = v1_and_caption_starts(&s);
    assert_eq!(clips_after.iter().find(|c| c.0 == clip.0).unwrap().1, start + Tick(shift));
    assert_eq!(caps_after, vec![caps_before[0], caps_before[1] + Tick(shift), caps_before[2] + Tick(shift)]);
    assert_eq!(s.history.undo.len(), undo_before + 1, "clips and captions are one undo step");
    s.active_sequence().unwrap().check().unwrap();

    s.execute("edit.undo", json!({})).unwrap();
    assert_eq!(v1_and_caption_starts(&s), (clips_before, caps_before), "undo restores both");
}

#[test]
fn timeline_move_with_captions_that_cannot_follow_changes_nothing() {
    let mut s = demo();
    for (sec, text) in [(2.0, "stays"), (5.0, "moves")] {
        s.execute("playhead.set", json!({"seconds": sec})).unwrap();
        s.execute("captions.add", json!({"text": text, "durationSeconds": 1.0})).unwrap();
    }
    let q = s.active_sequence().unwrap();
    let moving = q.caption_tracks[0].captions[1].id.0;
    let (clip, start) = (q.video_tracks[0].items[1].id, q.video_tracks[0].items[1].start);
    let before = v1_and_caption_starts(&s);
    let undo_before = s.history.undo.len();

    // 4 s earlier would put `moves` on top of `stays`: the clip does not move either
    let back = Tick(start.0 - 4 * TICKS_PER_SECOND).max(Tick::ZERO);
    let r = s.execute("timeline.move", json!({"moves": [{"clip": clip.0, "track": "V1", "time": back.0}], "linked": false, "captions": [moving]}));
    assert!(r.is_err(), "the captions cannot follow: {r:?}");
    assert_eq!(v1_and_caption_starts(&s), before);
    assert_eq!(s.history.undo.len(), undo_before, "a refused move leaves no undo step");

    // a copy leaves the originals where they are, so there is nothing for captions to follow
    let r = s.execute("timeline.move", json!({"moves": [{"clip": clip.0, "track": "V2", "time": start.0}], "copy": true, "captions": [moving]}));
    assert!(r.is_err());
    assert_eq!(v1_and_caption_starts(&s), before);

    // a caption that does not exist, or sits on a locked track, refuses the move as well
    let missing = s.execute(
        "timeline.move",
        json!({"moves": [{"clip": clip.0, "track": "V1", "time": (start + Tick(TICKS_PER_SECOND)).0}], "captions": [987_654_321u64]}),
    );
    assert!(missing.is_err());
    assert_eq!(v1_and_caption_starts(&s), before, "the clip did not move either");
    s.execute("captions.setTrack", json!({"track": "C1", "locked": true})).unwrap();
    let locked =
        s.execute("timeline.move", json!({"moves": [{"clip": clip.0, "track": "V1", "time": (start + Tick(TICKS_PER_SECOND)).0}], "captions": [moving]}));
    assert!(locked.is_err());
    assert_eq!(v1_and_caption_starts(&s), before);
    assert_eq!(s.history.undo.len(), undo_before + 1, "only the lock itself was recorded");
    s.active_sequence().unwrap().check().unwrap();
}

/// One caption at 5 s, and the second clip of V1 (its id and start).
fn caption_and_second_clip(s: &mut Session) -> (u64, cfa4_project::ClipId, Tick) {
    s.execute("playhead.set", json!({"seconds": 5.0})).unwrap();
    s.execute("captions.add", json!({"text": "one", "durationSeconds": 1.0})).unwrap();
    let q = s.active_sequence().unwrap();
    (q.caption_tracks[0].captions[0].id.0, q.video_tracks[0].items[1].id, q.video_tracks[0].items[1].start)
}

#[test]
fn timeline_move_refuses_a_malformed_captions_list() {
    let mut s = demo();
    let (cap, clip, start) = caption_and_second_clip(&mut s);
    let before = v1_and_caption_starts(&s);
    let undo_before = s.history.undo.len();
    let later = (start + Tick(TICKS_PER_SECOND)).0;
    // an absent `captions` is an empty list; anything but an array of caption ids is refused
    for captions in [json!("x"), json!(5), json!(null), json!({"id": cap}), json!([cap, "oops"]), json!([cap, null]), json!([cap, -1]), json!([cap, 1.5])] {
        let r = s.execute("timeline.move", json!({"moves": [{"clip": clip.0, "track": "V1", "time": later}], "linked": false, "captions": captions}));
        assert!(r.is_err(), "{captions} should be refused");
        assert_eq!(v1_and_caption_starts(&s), before, "{captions}: nothing moved, the clip included");
    }
    assert_eq!(s.history.undo.len(), undo_before, "refused moves leave no undo step");
    s.execute("timeline.move", json!({"moves": [{"clip": clip.0, "track": "V1", "time": later}], "linked": false})).unwrap();
}

#[test]
fn timeline_move_checks_the_captions_even_when_the_clips_keep_their_time() {
    let mut s = demo();
    let (cap, clip, start) = caption_and_second_clip(&mut s);
    let before = v1_and_caption_starts(&s);
    let same_time =
        |track: &str, captions: serde_json::Value| json!({"moves": [{"clip": clip.0, "track": track, "time": start.0}], "linked": false, "captions": captions});

    // a clip that only changes track gives the captions an offset of zero, but an unknown id is still refused
    assert!(s.execute("timeline.move", same_time("V2", json!([987_654_321u64]))).is_err());
    assert_eq!(v1_and_caption_starts(&s), before);
    // a real caption is accepted, and is not reported as moved: it did not
    let r = s.execute("timeline.move", same_time("V2", json!([cap]))).unwrap();
    assert!(r.get("captions").is_none(), "no caption moved: {r}");
    assert_eq!(s.active_sequence().unwrap().caption_tracks[0].captions[0].start, before.1[0]);
    // a locked caption track is refused at an offset of zero too
    s.execute("captions.setTrack", json!({"track": "C1", "locked": true})).unwrap();
    assert!(s.execute("timeline.move", same_time("V1", json!([cap]))).is_err());
    assert_eq!(s.active_sequence().unwrap().video_tracks[1].items.iter().filter(|i| i.id == clip).count(), 1, "the clip stayed on V2");
    // when they do move, the reply lists them
    s.execute("captions.setTrack", json!({"track": "C1", "locked": false})).unwrap();
    let later = (start + Tick(TICKS_PER_SECOND)).0;
    let r = s.execute("timeline.move", json!({"moves": [{"clip": clip.0, "track": "V2", "time": later}], "linked": false, "captions": [cap]})).unwrap();
    assert_eq!(r["captions"], json!([cap]), "{r}");
}

/// An insert already carries the unlocked, sync-locked caption tracks (once), so naming captions as
/// well would shift them a second time: the combination is refused.
#[test]
fn timeline_move_with_insert_leaves_sync_locked_captions_to_the_insert() {
    let mut s = demo();
    let (cap, clip, _) = caption_and_second_clip(&mut s);
    let before = v1_and_caption_starts(&s);
    let undo_before = s.history.undo.len();
    // inserted at the start, the clip lands before the caption, which the insert pushes later
    let to = 0;
    let r = s.execute("timeline.move", json!({"moves": [{"clip": clip.0, "track": "V1", "time": to}], "linked": false, "insert": true, "captions": [cap]}));
    assert!(r.is_err(), "insert and captions together are refused");
    assert_eq!(v1_and_caption_starts(&s), before);
    assert_eq!(s.history.undo.len(), undo_before);
    // the insert alone is unchanged, and still moves the sync-locked caption itself
    s.execute("timeline.move", json!({"moves": [{"clip": clip.0, "track": "V1", "time": to}], "linked": false, "insert": true})).unwrap();
    assert_ne!(s.active_sequence().unwrap().caption_tracks[0].captions[0].start, before.1[0], "the insert shifted the caption on its own");
}

#[test]
fn smpte_tt_imports_and_exports_through_the_caption_commands() {
    let dir = std::env::temp_dir().join(format!("fc-smptett-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let srt = dir.join("talk.srt");
    std::fs::write(&srt, "1\n00:00:00,500 --> 00:00:02,000\nHello there\n\n2\n00:00:02,500 --> 00:00:04,000\nSecond line\n").unwrap();
    let mut s = demo();
    s.execute("captions.import", json!({"path": srt.to_string_lossy()})).unwrap();
    // export by extension and by name, in SMPTE-TT
    for (file, params) in [("out.smptett", json!({})), ("out.xml", json!({"format": "smptett"}))] {
        let path = dir.join(file).to_string_lossy().to_string();
        let mut p = params;
        p["path"] = json!(path);
        let r = s.execute("captions.export", p).unwrap();
        assert_eq!(r["captions"], 2, "{r}");
        assert_eq!(r["format"], "SMPTE-TT (ST 2052-1)", "{r}");
        let bytes = std::fs::read(&path).unwrap();
        assert!(String::from_utf8_lossy(&bytes).contains("smpte"), "{file}: the SMPTE namespace is written");
        assert_eq!(cfa4_captions::detect(&bytes, Some("xml")), Some(cfa4_captions::Format::SmpteTt));
    }
    // a SMPTE-TT file imports as a caption track with the same texts
    let mut t = demo();
    let path = dir.join("out.smptett").to_string_lossy().to_string();
    let r = t.execute("captions.import", json!({"path": path})).unwrap();
    assert_eq!(r["captions"], 2, "{r}");
    let list = t.execute("captions.list", json!({})).unwrap();
    assert_eq!(list["tracks"][0]["captions"][0]["text"], "Hello there");
    // an import of a file that only carries the CEA-608 tunnel gives a caption track too
    let (p1, p2) = cfa4_captions::cea608::encode_pac(14, 0);
    let stream: Vec<[u8; 2]> = [[0x14, 0x20], [0x14, 0x20], [p1, p2], [0x48, 0x49], [0x14, 0x2f], [0x14, 0x2f], [0, 0], [0x14, 0x2c], [0x14, 0x2c]]
        .iter()
        .flat_map(|p| [*p, [0, 0]])
        .collect();
    let ext = cfa4_captions::smpte_tt::SmpteTt {
        information: Some(cfa4_captions::smpte_tt::SmpteInformation {
            origin: None,
            threshold: None,
            mode: cfa4_captions::smpte_tt::ConversionMode::Preserved,
            cea608: Some(cfa4_captions::smpte_tt::Cea608Info {
                channel: Some(cfa4_captions::smpte_tt::Cea608Channel::Cc1),
                field_start: Some(1),
                ..Default::default()
            }),
        }),
        data: vec![cfa4_captions::smpte_tt::cea608_tunnel(&stream)],
        ..Default::default()
    };
    let xml = cfa4_captions::smpte_tt::write(&cfa4_captions::Document::default(), None, "en", &ext).unwrap();
    let tunnel = dir.join("tunnel.smptett");
    std::fs::write(&tunnel, xml).unwrap();
    let mut u = demo();
    let r = u.execute("captions.import", json!({"path": tunnel.to_string_lossy()})).unwrap();
    assert_eq!(r["captions"], 1, "{r}");
    let list = u.execute("captions.list", json!({})).unwrap();
    assert!(list["tracks"][0]["captions"][0]["text"].as_str().unwrap().contains("HI"), "{list}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The caption track language reaches TTML, and import can set it (#4025).
#[test]
fn caption_track_language_survives_import_and_ttml_export() {
    let dir = std::env::temp_dir().join(format!("fc-cap-lang-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let srt = dir.join("pt.srt");
    std::fs::write(&srt, "1\n00:00:01,000 --> 00:00:02,000\nOlá\n").unwrap();
    let ttml = dir.join("out.ttml").to_string_lossy().to_string();
    let mut s = demo();
    let r = s.execute("captions.import", json!({"path": srt.to_string_lossy()})).unwrap();
    s.execute("captions.setTrack", json!({"track": "C1", "language": "pt-BR"})).unwrap();
    s.execute("captions.export", json!({"path": ttml, "track": "C1"})).unwrap();
    let xml = std::fs::read_to_string(&ttml).unwrap();
    assert!(xml.contains(r#"xml:lang="pt-BR""#), "{xml}");
    assert_eq!(r["language"], "en", "an SRT says nothing of its language: {r}");
    // import takes a language, and a TTML file brings its own
    let r = s.execute("captions.import", json!({"path": srt.to_string_lossy(), "language": "es-419"})).unwrap();
    assert_eq!(r["language"], "es-419");
    let r = s.execute("captions.import", json!({"path": ttml})).unwrap();
    assert_eq!(r["language"], "pt-BR");
    let list = s.execute("captions.list", json!({})).unwrap();
    let langs: Vec<&str> = list["tracks"].as_array().unwrap().iter().map(|t| t["language"].as_str().unwrap()).collect();
    assert_eq!(langs, ["pt-BR", "es-419", "pt-BR"], "new tracks go on top: {list}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// F3.3: named styles are listed with their values and edited through commands only: add, edit
/// and rename (cues follow), delete (cues fall back); each is revision-guarded and undoable.
#[test]
fn named_styles_are_added_edited_renamed_and_deleted() {
    let dir = std::env::temp_dir().join(format!("fc-nstyle-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let src = dir.join("ns.ass");
    let text = "[Script Info]\nPlayResX: 1280\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Arial,40,&H00FFFFFF,&H000000FF,&H00112233,&H80000000,0,0,0,0,100,100,0,0,1,2,1,2,10,10,30,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:01.00,0:00:02.50,Default,,0,0,0,,Hello\n";
    std::fs::write(&src, text).unwrap();
    let mut s = demo();
    s.execute("file.import", json!({"paths": [src.to_string_lossy()]})).unwrap();
    let list = s.execute("captions.list", json!({})).unwrap();
    let cue = list["tracks"][0]["captions"][0]["id"].as_u64().unwrap();
    assert_eq!(list["tracks"][0]["namedStyles"][0]["name"], "Default");
    assert_eq!(list["tracks"][0]["namedStyles"][0]["font"], "Arial");
    let rev = list["tracks"][0]["revision"].as_u64().unwrap();

    s.execute(
        "captions.addStyle",
        json!({"name": "Sign", "from": "Default", "size": 30, "color": "#ff0000", "align": "left", "anchor": "top", "expectedRevision": rev}),
    )
    .unwrap();
    let ns = s.execute("captions.list", json!({})).unwrap()["tracks"][0]["namedStyles"].clone();
    assert_eq!(
        (ns[1]["name"].as_str(), ns[1]["size"].as_f64(), ns[1]["color"].as_str(), ns[1]["align"].as_str()),
        (Some("Sign"), Some(30.0), Some("#ff0000ff"), Some("left"))
    );
    assert_eq!(ns[1]["font"], "Arial", "copied from Default");
    assert!(s.execute("captions.addStyle", json!({"name": "Sign"})).is_err(), "duplicate");
    assert!(s.execute("captions.addStyle", json!({"name": "a,b"})).is_err(), "comma");
    assert!(s.execute("captions.addStyle", json!({"name": "X", "from": "Nope"})).is_err());
    assert!(s.execute("captions.addStyle", json!({"name": "Y", "align": "sideways"})).is_err());
    // a stale revision is refused
    let err = s.execute("captions.addStyle", json!({"name": "Z", "expectedRevision": rev})).unwrap_err();
    assert!(err.to_string().starts_with("CONFLICT_STALE_REVISION"));

    s.execute("captions.setCue", json!({"caption": cue, "style": "Sign"})).unwrap();
    s.execute("captions.setNamedStyle", json!({"name": "Sign", "rename": "Top", "size": 22, "outline": 3})).unwrap();
    let l = s.execute("captions.list", json!({})).unwrap();
    assert_eq!(l["tracks"][0]["captions"][0]["style"], "Top", "the cue follows the rename");
    assert_eq!((l["tracks"][0]["namedStyles"][1]["size"].as_f64(), l["tracks"][0]["namedStyles"][1]["outline"].as_f64()), (Some(22.0), Some(3.0)));
    assert!(s.execute("captions.setNamedStyle", json!({"name": "Nope", "size": 10})).is_err());
    assert!(s.execute("captions.setNamedStyle", json!({"name": "Top", "rename": "Default"})).is_err());

    let r = s.execute("captions.deleteStyle", json!({"name": "Top"})).unwrap();
    assert_eq!(r["reassigned"], 1);
    let l = s.execute("captions.list", json!({})).unwrap();
    assert!(l["tracks"][0]["captions"][0]["style"].is_null());
    assert_eq!(l["tracks"][0]["styles"], json!(["Default"]));
    s.execute("edit.undo", json!({})).unwrap();
    let l = s.execute("captions.list", json!({})).unwrap();
    assert_eq!(l["tracks"][0]["captions"][0]["style"], "Top", "undo restores the style and the cue's reference");
}

/// F3.4 (AC-16): the external entries (CLI, control channel, MCP) must name the revision they edit;
/// `"any"` overwrites knowingly, a read-only command needs nothing.
#[test]
fn external_entries_must_name_the_caption_revision() {
    use crate::caption_revision::{is_guarded, require_expected};
    let mut s = demo();
    s.execute("captions.newTrack", json!({})).unwrap();
    s.execute("playhead.set", json!({"seconds": 1.0})).unwrap();
    let one = s.execute("captions.add", json!({"text": "One"})).unwrap()["caption"].as_u64().unwrap();

    let err = require_expected("captions.setText", &json!({"caption": one, "text": "x"})).unwrap_err();
    assert!(matches!(err, crate::EngineError::ExpectedRevisionRequired(_)), "{err}");
    assert!(err.to_string().starts_with("EXPECTED_REVISION_REQUIRED"), "{err}");
    assert!(require_expected("captions.setText", &json!({"caption": one, "text": "x", "expectedRevision": 1})).is_ok());
    assert!(require_expected("captions.setText", &json!({"caption": one, "text": "x", "expectedRevision": "any"})).is_ok());
    assert!(!is_guarded("captions.list") && !is_guarded("captions.changes") && !is_guarded("captions.select"));
    assert!(require_expected("captions.list", &json!({})).is_ok());
    assert!(require_expected("clip.razor", &json!({})).is_ok());

    // "any" runs without a revision check, even when the track moved on
    s.execute("captions.setText", json!({"caption": one, "text": "A"})).unwrap();
    s.execute("captions.setText", json!({"caption": one, "text": "B", "expectedRevision": "any"})).unwrap();
    assert!(matches!(
        s.execute("captions.setText", json!({"caption": one, "text": "C", "expectedRevision": "x"})).unwrap_err(),
        crate::EngineError::BadParams { .. }
    ));
}
