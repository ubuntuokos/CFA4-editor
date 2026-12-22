//! The Export window's DCP-o-matic engine (plan CFA4-DCPOMATIC-001 phase 4): parameters, the
//! request DCP-o-matic gets, the space check and the refusals. A whole run through the queue with
//! fake DCP-o-matic tools is in the Qt test (`python/tests/test_qt_dcpomatic.py`), which starts
//! the engine with `CFA4_DCPOMATIC_BIN_DIR`; the real DCP-o-matic run is in `dcpomatic.yml`.

use serde_json::json;

use super::*;

fn demo() -> Session {
    let mut s = Session::default();
    s.execute("file.openDemoProject", json!({})).unwrap();
    s
}

fn dcp(aspect: &str) -> ExportSettings {
    ExportSettings { format: Format::Dcp, dcp_aspect: aspect.into(), path: "/out/My Film".into(), ..Default::default() }
}

#[test]
fn cfa4_is_the_default_engine() {
    let cmd = "export.queue.add";
    assert_eq!(param(cmd, &json!({}), &dcp("flat")).unwrap(), None);
    assert_eq!(param(cmd, &json!({"dcpEngine": "cfa4", "dcpomatic": {"standard": "interop"}}), &dcp("flat")).unwrap(), None);
}

#[test]
fn dcpomatic_params_are_read() {
    let o = param(
        "export.queue.add",
        &json!({"dcpEngine": "dcpomatic", "dcpomatic": {"standard": "interop", "encrypt": true, "audioChannels": 8, "videoBitRateMbps": 200}}),
        &dcp("scope"),
    )
    .unwrap()
    .unwrap();
    assert_eq!(o, QueueDcpomatic { standard: Standard::Interop, encrypt: true, audio_channels: Some(8), video_bit_rate_mbps: Some(200) });
    let min = param("export.queue.add", &json!({"dcpEngine": "dcpomatic"}), &dcp("flat")).unwrap().unwrap();
    assert_eq!(min, QueueDcpomatic { standard: Standard::Smpte, encrypt: false, audio_channels: None, video_bit_rate_mbps: None });
}

#[test]
fn what_dcpomatic_cannot_do_is_refused() {
    let cmd = "export.queue.add";
    let mut stereo = dcp("flat");
    stereo.dcp_stereo = "side-by-side".into();
    let mut iab = dcp("flat");
    iab.dcp_immersive = "bed".into();
    let mov = ExportSettings { format: Format::ProRes, ..Default::default() };
    let on = json!({"dcpEngine": "dcpomatic"});
    for (p, st, want) in [
        (json!({"dcpEngine": "resolve"}), dcp("flat"), "dcpEngine"),
        (json!({"dcpEngine": 1}), dcp("flat"), "dcpEngine"),
        (on.clone(), mov, "DCPs only"),
        (on.clone(), stereo, "two eye files"),
        (on.clone(), iab, "immersive"),
        (on.clone(), dcp("full"), "1.90"),
        (json!({"dcpEngine": "dcpomatic", "dcpomatic": "interop"}), dcp("flat"), "an object"),
        (json!({"dcpEngine": "dcpomatic", "dcpomatic": {"standard": "dci"}}), dcp("flat"), "standard"),
        (json!({"dcpEngine": "dcpomatic", "dcpomatic": {"encrypt": "yes"}}), dcp("flat"), "encrypt"),
        (json!({"dcpEngine": "dcpomatic", "dcpomatic": {"audioChannels": 5}}), dcp("flat"), "audioChannels"),
        (json!({"dcpEngine": "dcpomatic", "dcpomatic": {"audioChannels": 18}}), dcp("flat"), "audioChannels"),
        (json!({"dcpEngine": "dcpomatic", "dcpomatic": {"audioChannels": -2}}), dcp("flat"), "audioChannels"),
        (json!({"dcpEngine": "dcpomatic", "dcpomatic": {"videoBitRateMbps": 251}}), dcp("flat"), "videoBitRateMbps"),
        (json!({"dcpEngine": "dcpomatic", "dcpomatic": {"videoBitRateMbps": 9}}), dcp("flat"), "videoBitRateMbps"),
        (json!({"dcpEngine": "dcpomatic", "dcpomatic": {"videoBitRateMbps": 1e30}}), dcp("flat"), "videoBitRateMbps"),
    ] {
        let e = param(cmd, &p, &st).unwrap_err().to_string();
        assert!(e.contains(want), "{p}: {e}");
    }
}

#[test]
fn the_request_follows_the_export_rows() {
    let mut st = dcp("scope");
    st.dcp_resolution = "4k".into();
    st.dcp_content_kind = "trailer".into();
    st.dcp_language = "hu-HU".into();
    st.dcp_subtitle_language = "en-GB".into();
    let o = QueueDcpomatic { standard: Standard::Interop, encrypt: true, audio_channels: Some(8), video_bit_rate_mbps: Some(200) };
    let r = request(&st, &o, Path::new("/w/master.mov"), Some(PathBuf::from("/w/subtitles.srt")));
    assert_eq!(r.film_dir, PathBuf::from("/out/My Film"));
    assert_eq!(r.name, "My Film");
    assert_eq!(r.content, [Content::new("/w/master.mov")]);
    assert_eq!(
        (r.content_kind, r.standard, r.resolution, r.container),
        (ContentKind::Trailer, Standard::Interop, Some(Resolution::FourK), Some(Container::Scope))
    );
    assert_eq!((r.audio_channels, r.video_bit_rate_mbps, r.encrypt, r.three_d), (Some(8), Some(200), true, false));
    assert_eq!(r.subtitles, [PathBuf::from("/w/subtitles.srt")]);
    // CFA4-DCPOMATIC-002 K3: the package and subtitle languages of the DCP rows
    assert_eq!((r.audio_language.as_deref(), r.subtitle_language.as_deref()), (Some("hu-HU"), Some("en-GB")));
    // CFA4's default content kind (`feature`) and 2K
    let r = request(
        &dcp("flat"),
        &QueueDcpomatic { standard: Standard::Smpte, encrypt: false, audio_channels: None, video_bit_rate_mbps: None },
        Path::new("/m.mov"),
        None,
    );
    assert_eq!((r.content_kind, r.resolution, r.container), (ContentKind::Feature, Some(Resolution::TwoK), Some(Container::Flat)));
    assert!(r.subtitles.is_empty());
    assert_eq!((r.audio_language, r.subtitle_language), (None, None), "no package language: the request is refused when it runs");
    // the subtitle language falls back to the package language, as in CFA4's own DCP export
    let mut st = dcp("flat");
    st.dcp_language = "hu-HU".into();
    let r =
        request(&st, &QueueDcpomatic { standard: Standard::Smpte, encrypt: false, audio_channels: None, video_bit_rate_mbps: None }, Path::new("/m.mov"), None);
    assert_eq!((r.audio_language.as_deref(), r.subtitle_language.as_deref()), (Some("hu-HU"), Some("hu-HU")));
}

#[test]
fn the_master_is_prores_4444_with_sound_in_the_working_folder() {
    let mut st = dcp("flat");
    st.include_audio = false;
    st.caption_sidecar = Some("srt".into());
    st.audio.binaural = Some(cfa4_export::BinauralOut::default());
    let m = master_settings(&st, Path::new("/w/master.mov"));
    assert_eq!(
        (m.format, m.prores_profile.as_str(), m.path.as_str(), m.include_audio, m.caption_sidecar),
        (Format::ProRes, "4444", "/w/master.mov", true, None)
    );
    assert_eq!(m.audio.binaural, None, "the DCP gets the speaker mix, never the headphone rendering (DCPOMATIC-002 K1)");
    let w = work_dir(Path::new("/out/My Film"), 7);
    assert_eq!(w.parent(), Some(Path::new("/out")), "beside the film folder, on the same disk");
    let name = w.file_name().unwrap().to_string_lossy().into_owned();
    assert!(name.starts_with(".My Film.cfa4-dcpomatic-") && name.ends_with("-7"), "{name}");
}

#[test]
fn resolve_reports_availability_and_disk_space() {
    let mut s = demo();
    let dir = std::env::temp_dir().join(format!("cfa4-dcpom-export-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let r = s
        .execute(
            "export.resolve",
            json!({"format": "dcp", "path": dir.join("Film").display().to_string(), "dcpEngine": "dcpomatic", "dcpomatic": {"standard": "interop", "audioChannels": 6}}),
        )
        .unwrap();
    let d = &r["dcpomatic"];
    assert_eq!(d["standard"], "interop", "{d}");
    assert!(d["available"].is_boolean(), "{d}");
    let sp = &d["space"];
    let (master, dcp, needed) = (sp["masterBytes"].as_u64().unwrap(), sp["dcpBytes"].as_u64().unwrap(), sp["neededBytes"].as_u64().unwrap());
    assert!(master > 0 && dcp > 0 && needed == master + dcp, "{sp}");
    assert!(sp["freeBytes"].as_u64().is_some() && sp["enough"].is_boolean(), "{sp}");
    // CFA4-DCPOMATIC-002 K2: the DCP rate DCP-o-matic will pick; 120 fps becomes 60
    let fr = &d["frameRate"];
    assert!(fr["source"].as_f64().unwrap() > 0.0 && fr["dcp"].as_u64().is_some(), "{fr}");
    let r =
        s.execute("export.resolve", json!({"format": "dcp", "path": dir.join("Film").display().to_string(), "dcpEngine": "dcpomatic", "fps": 120})).unwrap();
    let fr = &r["dcpomatic"]["frameRate"];
    assert_eq!((fr["source"].as_f64(), fr["dcp"].as_u64()), (Some(120.0), Some(60)), "{fr}");
    // CFA4-DCPOMATIC-002 K3: a DCP-o-matic export needs the package language
    assert_eq!(r["dcpomatic"]["languageMissing"], true, "{r}");
    let r = s
        .execute("export.resolve", json!({"format": "dcp", "path": dir.join("Film").display().to_string(), "dcpEngine": "dcpomatic", "dcpLanguage": "hu-HU"}))
        .unwrap();
    assert_eq!(r["dcpomatic"]["languageMissing"], false, "{r}");
    // CFA4's own DCP export says nothing about DCP-o-matic
    let r = s.execute("export.resolve", json!({"format": "dcp", "path": dir.join("Film").display().to_string()})).unwrap();
    assert!(r["dcpomatic"].is_null(), "{r}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn queueing_refuses_an_existing_folder_and_a_missing_dcpomatic() {
    let mut s = demo();
    let dir = std::env::temp_dir().join(format!("cfa4-dcpom-queue-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("Exists")).unwrap();
    let seq = crate::export_tools::sequence_param(&s, &json!({}), "export.queue.add").unwrap();
    let st = ExportSettings { format: Format::Dcp, path: dir.join("Exists").display().to_string(), ..Default::default() };
    let o = QueueDcpomatic { standard: Standard::Smpte, encrypt: false, audio_channels: None, video_bit_rate_mbps: None };
    let project = s.project.clone();
    let e = check("export.queue.add", &s, &project, seq, &st, &o).unwrap_err().to_string();
    assert!(e.contains("exists already"), "{e}");
    // CFA4-DCPOMATIC-002 K3, D5: no package language, no DCP-o-matic export
    let mut st = st;
    st.path = dir.join("New").display().to_string();
    let e = check("export.queue.add", &s, &project, seq, &st, &o).unwrap_err().to_string();
    assert!(e.contains("dcpLanguage") && e.contains("en-US"), "{e}");
    st.dcp_language = "hu-HU".into();
    check("export.queue.add", &s, &project, seq, &st, &o).unwrap();
    // nothing is queued when DCP-o-matic is not there (the cloud test machine has none)
    if Dcpomatic::locate().is_err() {
        let before = s.export_queue.items.len();
        let e = s
            .execute("export.queue.add", json!({"format": "dcp", "path": dir.join("New").display().to_string(), "dcpEngine": "dcpomatic"}))
            .unwrap_err()
            .to_string();
        assert!(e.contains("DCP-o-matic"), "{e}");
        assert_eq!(s.export_queue.items.len(), before);
    }
    let _ = std::fs::remove_dir_all(&dir);
}
