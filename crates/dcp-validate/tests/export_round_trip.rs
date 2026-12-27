//! A package written by CFA4's own DCP export (`cfa4-export`, `dcp_out.rs`) passes the native Quick
//! Scan and Full Integrity, and every check the native backend implements passes on it.

use std::sync::Arc;

use cfa4_dcp_validate::rules::{AM_PRESENT, AUD_PCM, MARK_MARKERS, MXF_TRACK_FILES, PIC_FORMAT, PKL_HASH, STD_CONSISTENT};
use cfa4_dcp_validate::{DcpValidator, NativeValidator, Profile, Status, ValidationControl, ValidationReport, ValidationRequest, Verdict};
use cfa4_export::{ExportSettings, Format, Progress, export};
use cfa4_media::generators::GeneratorSource;
use cfa4_media::{Generator, MediaSource};
use cfa4_project::{ItemId, ItemKind, Label, MediaClip, MediaRef, Project, SequenceSettings, TrackKind};
use cfa4_render::SourceMap;
use cfa4_time::{FrameRate, TICKS_PER_SECOND, Tick, TimeRange};

/// 320×180 at 25 fps: a white matte on V1, a 440 Hz tone on A1 (as in the export's own DCP tests).
fn project() -> (Arc<Project>, ItemId, SourceMap) {
    project_at(25)
}

fn project24() -> (Arc<Project>, ItemId, SourceMap) {
    project_at(24)
}

fn project_at(fps: i64) -> (Arc<Project>, ItemId, SourceMap) {
    let mut p = Project::new("dcp-validate");
    let r = FrameRate::new(fps, 1);
    let white = GeneratorSource::new(Generator::ColorMatte { color: [1.0, 1.0, 1.0, 1.0] }, 320, 180, r, Tick(2 * TICKS_PER_SECOND));
    let tone = GeneratorSource::new(Generator::Tone { hz: 440.0, db: -6.0 }, 320, 180, r, Tick(2 * TICKS_PER_SECOND));
    let add = |p: &mut Project, g: &GeneratorSource| {
        let info = g.info().clone();
        p.add_item(
            &info.name.clone(),
            Label::Iris,
            ItemKind::Media(MediaClip {
                media: MediaRef::Generator(g.generator.clone()),
                info,
                interpret: Default::default(),
                mark_in: None,
                mark_out: None,
                markers: vec![],
                offline: false,
                proxy: None,
                proxy_source: None,
                identity: None,
            }),
            None,
        )
    };
    let v = add(&mut p, &white);
    let a = add(&mut p, &tone);
    let seq = p.new_sequence("Round <Trip> & Co", SequenceSettings { width: 320, height: 180, frame_rate: r, ..Default::default() }, 1, 1, None);
    let vi = p.make_track_item(v, TrackKind::Video, Tick::ZERO, TimeRange::new(Tick::ZERO, r.tick_of(50)), r).unwrap();
    let ai = p.make_track_item(a, TrackKind::Audio, Tick::ZERO, TimeRange::new(Tick::ZERO, r.tick_of(50)), r).unwrap();
    let q = p.sequence_mut(seq).unwrap();
    q.video_tracks[0].items.push(vi.into());
    q.audio_tracks[0].items.push(ai.into());
    let mut m = SourceMap::default();
    m.0.insert(v, Arc::new(white));
    m.0.insert(a, Arc::new(tone));
    (Arc::new(p), seq, m)
}

#[test]
fn cfa4_dcp_export_passes_the_native_quick_scan() {
    let (p, seq, m) = project();
    let dir = std::env::temp_dir().join(format!("cfa4-dcp-validate-export-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let s = ExportSettings {
        format: Format::Dcp,
        path: dir.to_string_lossy().into_owned(),
        range: Some(TimeRange::new(Tick::ZERO, FrameRate::new(25, 1).tick_of(5))),
        dcp_content_kind: "test".into(),
        ..Default::default()
    };
    export(&p, seq, &s, &m, &Progress::default()).unwrap();

    let run = |profile: &str| NativeValidator.validate(&ValidationRequest::new(&dir, Profile::builtin(profile).unwrap()), &ValidationControl::new()).unwrap();
    let quick = run("quick-scan");
    assert_eq!(quick.verdict, Verdict::Pass, "{:?}", outcome(&quick));
    assert_eq!(quick.standard, Some(cfa4_dcp::Standard::Smpte));
    assert_eq!(quick.documents.packing_lists.len(), 1);
    assert_eq!(quick.documents.compositions.len(), 1);
    assert!(quick.documents.asset_map.is_some());
    // picture, sound, CPL, PKL
    assert!(quick.assets_checked >= 4, "{}", quick.assets_checked);
    assert!(quick.findings.iter().all(|f| f.status == Status::Pass), "{:?}", outcome(&quick));

    // DCP-05: sizes, SHA-1 hashes, the packing list and composition consistency, the markers
    let full = run("full-integrity");
    assert_eq!(full.verdict, Verdict::Pass, "{:?}", outcome(&full));
    assert!(full.findings.iter().any(|f| f.rule == PKL_HASH && f.status == Status::Pass));

    let smpte = run("smpte-cinema");
    assert!(smpte.findings.iter().any(|f| f.rule == STD_CONSISTENT && f.status == Status::Pass));
    assert!(smpte.findings.iter().any(|f| f.rule == AM_PRESENT && f.status == Status::Pass));
    assert!(smpte.findings.iter().any(|f| f.rule == MARK_MARKERS && f.status == Status::Pass));
    // DCP-06: the track files match the composition; the 5 frames at 25 fps are SMPTE, but
    // not every server plays 25
    let status = |rule: &str| smpte.findings.iter().filter(|f| f.rule == rule).map(|f| f.status).collect::<Vec<_>>();
    assert_eq!(status(MXF_TRACK_FILES), [Status::Pass], "{:?}", outcome(&smpte));
    assert_eq!(status(PIC_FORMAT), [Status::Warning], "{:?}", outcome(&smpte));
    // DCP-07: 6 channels of 24-bit PCM at 48 kHz
    assert_eq!(status(AUD_PCM), [Status::Pass], "{:?}", outcome(&smpte));
    // Every profile requirement holds, the 2K guard bits included (cfa4-j2k writes 1 since plan
    // CFA4-DCPVAL-LIBDCP-001 v1.1 phase 6)
    let fails: Vec<&str> = smpte.findings.iter().filter(|f| f.status == Status::Fail).map(|f| f.message.as_str()).collect();
    assert!(fails.is_empty(), "{fails:?}");

    let _ = std::fs::remove_dir_all(&dir);
}

/// #938: with subtitles the package holds a timed text track file (ST 429-5) and the CPL a
/// `MainSubtitle`; the native checks still pass and the subtitle track file is one of the track
/// files checked against the composition.
#[test]
fn cfa4_dcp_export_with_subtitles_passes() {
    let (p, seq, m) = project();
    let mut p = Arc::unwrap_or_clone(p);
    let r = FrameRate::new(25, 1);
    let tid = cfa4_project::TrackId(p.alloc_id());
    let mut ct = cfa4_project::CaptionTrack::new(tid, "Feliratok".into(), cfa4_project::CaptionFormat::Subtitle);
    for (k, (from, to, text)) in [(1, 3, "Első"), (3, 6, "Második\n<i>sor</i>")].into_iter().enumerate() {
        ct.captions.push(cfa4_project::Caption {
            id: cfa4_project::ClipId(1_000 + k as u64),
            start: r.tick_of(from),
            duration: r.tick_of(to - from),
            text: text.into(),
            speaker: None,
            cue_id: None,
            settings: String::new(),
            ext: Default::default(),
        });
    }
    p.sequence_mut(seq).unwrap().caption_tracks.push(ct);
    let p = Arc::new(p);
    let dir = std::env::temp_dir().join(format!("cfa4-dcp-validate-subtitles-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let s = ExportSettings {
        format: Format::Dcp,
        path: dir.to_string_lossy().into_owned(),
        range: Some(TimeRange::new(Tick::ZERO, r.tick_of(5))),
        dcp_content_kind: "test".into(),
        dcp_language: "hu-HU".into(),
        dcp_subtitles: true,
        ..Default::default()
    };
    export(&p, seq, &s, &m, &Progress::default()).unwrap();
    let run = |profile: &str| NativeValidator.validate(&ValidationRequest::new(&dir, Profile::builtin(profile).unwrap()), &ValidationControl::new()).unwrap();
    let quick = run("quick-scan");
    assert_eq!(quick.verdict, Verdict::Pass, "{:?}", outcome(&quick));
    // picture, sound, subtitles, CPL, PKL
    assert!(quick.assets_checked >= 5, "{}", quick.assets_checked);
    let full = run("full-integrity");
    assert_eq!(full.verdict, Verdict::Pass, "{:?}", outcome(&full));
    let smpte = run("smpte-cinema");
    let status = |rule: &str| smpte.findings.iter().filter(|f| f.rule == rule).map(|f| f.status).collect::<Vec<_>>();
    assert_eq!(status(MXF_TRACK_FILES), [Status::Pass], "{:?}", outcome(&smpte));
    let fails: Vec<&str> = smpte.findings.iter().filter(|f| f.status == Status::Fail).map(|f| f.message.as_str()).collect();
    assert!(fails.iter().all(|m| m.ends_with("2 guard bits; the 2K profile has 1 (5 frames)")), "{fails:?}");
    // ISDCF-06: the timed text track file follows the RDD 52 timed text rules too
    assert_eq!(bv21_fails(&dir), Vec::<String>::new());
    let _ = std::fs::remove_dir_all(&dir);
}

/// ISDCF-13: a three-language package (a primary subtitle track and two language versions) from
/// the export: every subtitle track file is checked against the composition, the native profiles
/// and the CFA4 `rdd52-bv21` profile have no FAIL finding, and the CPL lists all the languages.
#[test]
fn cfa4_dcp_export_with_language_versions_passes() {
    let (p, seq, m) = project24();
    let mut p = Arc::unwrap_or_clone(p);
    let r = FrameRate::new(24, 1);
    for (k, (name, language, text)) in [("Felirat", "", "Első"), ("Untertitel", "de", "Hallo"), ("Sous-titres", "fr-FR", "Bonjour")].into_iter().enumerate() {
        let tid = cfa4_project::TrackId(p.alloc_id());
        let mut ct = cfa4_project::CaptionTrack::new(tid, name.into(), cfa4_project::CaptionFormat::Subtitle);
        ct.language = language.into();
        ct.captions.push(cfa4_project::Caption {
            id: cfa4_project::ClipId(2_000 + k as u64),
            start: r.tick_of(1),
            duration: r.tick_of(3),
            text: text.into(),
            speaker: None,
            cue_id: None,
            settings: String::new(),
            ext: Default::default(),
        });
        p.sequence_mut(seq).unwrap().caption_tracks.push(ct);
    }
    let p = Arc::new(p);
    let dir = std::env::temp_dir().join(format!("cfa4-dcp-validate-languages-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let s = ExportSettings {
        format: Format::Dcp,
        path: dir.to_string_lossy().into_owned(),
        range: Some(TimeRange::new(Tick::ZERO, r.tick_of(5))),
        dcp_content_kind: "test".into(),
        dcp_language: "hu-HU".into(),
        dcp_subtitles: true,
        dcp_extra_subtitle_languages: vec!["de".into(), "fr-FR".into()],
        ..Default::default()
    };
    export(&p, seq, &s, &m, &Progress::default()).unwrap();
    let run = |profile: &str| NativeValidator.validate(&ValidationRequest::new(&dir, Profile::builtin(profile).unwrap()), &ValidationControl::new()).unwrap();
    let quick = run("quick-scan");
    assert_eq!(quick.verdict, Verdict::Pass, "{:?}", outcome(&quick));
    // picture, sound, three subtitles, CPL, PKL
    assert!(quick.assets_checked >= 7, "{}", quick.assets_checked);
    let full = run("full-integrity");
    assert_eq!(full.verdict, Verdict::Pass, "{:?}", outcome(&full));
    let smpte = run("smpte-cinema");
    let status = |rule: &str| smpte.findings.iter().filter(|f| f.rule == rule).map(|f| f.status).collect::<Vec<_>>();
    assert_eq!(status(MXF_TRACK_FILES), [Status::Pass], "{:?}", outcome(&smpte));
    assert_eq!(bv21_fails(&dir), Vec::<String>::new());
    let cpl = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(|e| std::fs::read_to_string(e.ok()?.path()).ok())
        .find(|t| t.contains("CompositionPlaylist"))
        .expect("a CPL in the package");
    assert_eq!(cpl.matches("<MainSubtitle>").count(), 3);
    assert!(cpl.contains("<meta:MainSubtitleLanguageList>hu-HU de fr-FR</meta:MainSubtitleLanguageList>"), "language list");
    let _ = std::fs::remove_dir_all(&dir);
}

/// SD-04: a stereoscopic DCP (ST 429-10) from a side-by-side sequence: the native checks pass,
/// the picture track file has two frames per edit unit, the CPL frame rate is twice the edit
/// rate and the DCNC name says 3D.
#[test]
fn cfa4_stereoscopic_dcp_export_passes() {
    let (p, seq, m) = project();
    let mut p = Arc::unwrap_or_clone(p);
    // the 320×180 sequence becomes a 640×180 side-by-side frame at 24 fps
    {
        let q = p.sequence_mut(seq).unwrap();
        q.settings.width = 640;
        q.settings.frame_rate = FrameRate::new(24, 1);
    }
    let p = Arc::new(p);
    let dir = std::env::temp_dir().join(format!("cfa4-dcp-validate-3d-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let s = ExportSettings {
        format: Format::Dcp,
        path: dir.to_string_lossy().into_owned(),
        range: Some(TimeRange::new(Tick::ZERO, FrameRate::new(24, 1).tick_of(4))),
        dcp_content_kind: "test".into(),
        dcp_stereo: "side-by-side".into(),
        ..Default::default()
    };
    export(&p, seq, &s, &m, &Progress::default()).unwrap();
    // the package folder's DCNC name (what the export dialog proposes)
    let name = cfa4_export::dcp_isdcf_name(&s, "Round Trip", "20261129");
    assert!(name.contains("_TST-1-3D_"), "{name}");
    let run = |profile: &str| NativeValidator.validate(&ValidationRequest::new(&dir, Profile::builtin(profile).unwrap()), &ValidationControl::new()).unwrap();
    let quick = run("quick-scan");
    assert_eq!(quick.verdict, Verdict::Pass, "{:?}", outcome(&quick));
    let full = run("full-integrity");
    assert_eq!(full.verdict, Verdict::Pass, "{:?}", outcome(&full));
    let smpte = run("smpte-cinema");
    let status = |rule: &str| smpte.findings.iter().filter(|f| f.rule == rule).map(|f| f.status).collect::<Vec<_>>();
    assert_eq!(status(MXF_TRACK_FILES), [Status::Pass], "{:?}", outcome(&smpte));
    assert_eq!(status(AUD_PCM), [Status::Pass], "{:?}", outcome(&smpte));
    let fails: Vec<&str> = smpte.findings.iter().filter(|f| f.status == Status::Fail).map(|f| f.message.as_str()).collect();
    assert!(fails.is_empty(), "{fails:?}");
    // the CPL itself says stereoscopic (a mono CPL would also pass the rules above)
    let cpl = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(|e| std::fs::read_to_string(e.ok()?.path()).ok())
        .find(|t| t.contains("CompositionPlaylist"))
        .expect("a CPL in the package");
    assert!(cpl.contains("MainStereoscopicPicture"), "CPL is not stereoscopic");
    assert!(cpl.contains("429-10/2008/Main-Stereo-Picture-CPL"), "stereoscopic CPL namespace");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Rule and status of every finding, for assertion messages. The report text is not printed: it
/// holds the package's ids, and test logs are not the place for them.
fn outcome(r: &ValidationReport) -> Vec<(&str, Status)> {
    r.findings.iter().map(|f| (f.rule.as_str(), f.status)).collect()
}

/// ISDCF-06: an export at 24 fps meets the CFA4 `rdd52-bv21` profile with no FAIL finding.
#[test]
fn cfa4_dcp_export_meets_the_rdd52_bv21_profile() {
    let (p, seq, m) = project24();
    let dir = std::env::temp_dir().join(format!("cfa4-dcp-validate-bv21-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let s = ExportSettings {
        format: Format::Dcp,
        path: dir.to_string_lossy().into_owned(),
        range: Some(TimeRange::new(Tick::ZERO, FrameRate::new(24, 1).tick_of(5))),
        dcp_content_kind: "test".into(),
        ..Default::default()
    };
    export(&p, seq, &s, &m, &Progress::default()).unwrap();
    let r = NativeValidator.validate(&ValidationRequest::new(&dir, Profile::builtin("rdd52-bv21").unwrap()), &ValidationControl::new()).unwrap();
    let bad: Vec<String> = r.findings.iter().filter(|f| f.status == Status::Fail).map(|f| format!("{}: {}", f.rule, f.message)).collect();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(bad.is_empty(), "{bad:#?}");
    // every RDD 52 rule ran on the package (none skipped)
    assert_eq!(r.findings.iter().filter(|f| f.rule.starts_with("DCP.RDD52.")).count(), 13, "{:?}", outcome(&r));
}

/// The failures of the CFA4 `rdd52-bv21` profile on a package folder.
fn bv21_fails(dir: &std::path::Path) -> Vec<String> {
    let r = NativeValidator.validate(&ValidationRequest::new(dir, Profile::builtin("rdd52-bv21").unwrap()), &ValidationControl::new()).unwrap();
    r.findings.iter().filter(|f| f.status == Status::Fail).map(|f| format!("{}: {}", f.rule, f.message)).collect()
}

/// ISDCF-06: the Full container is not allowed by RDD 52; the export can write it, and the
/// `rdd52-bv21` profile catches it (a Bv2.1 export mode that refuses it is a separate decision).
#[test]
fn rdd52_bv21_profile_rejects_an_exported_full_container() {
    let (p, seq, m) = project24();
    let dir = std::env::temp_dir().join(format!("cfa4-dcp-validate-bv21-full-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let s = ExportSettings {
        format: Format::Dcp,
        path: dir.to_string_lossy().into_owned(),
        range: Some(TimeRange::new(Tick::ZERO, FrameRate::new(24, 1).tick_of(5))),
        dcp_content_kind: "test".into(),
        dcp_aspect: "full".into(),
        ..Default::default()
    };
    export(&p, seq, &s, &m, &Progress::default()).unwrap();
    let fails = bv21_fails(&dir);
    let _ = std::fs::remove_dir_all(&dir);
    assert!(fails.iter().any(|f| f.starts_with("DCP.RDD52.001")), "{fails:?}");
}
