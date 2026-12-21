//! `mxf.as11` and `mxf.mca` on MXF files written by CFA4's own writer: metadata the shim accepts
//! PASSes, metadata it does not, a missing framework, and a file that is not MXF at all FAIL.

mod common;

use std::io::Cursor;
use std::sync::atomic::AtomicBool;

use cfa4_mxf::as11::{As11, Segment};
use cfa4_mxf::{FrameInfo, McaLabel, MxfWriter, PackageIds, Pattern, PictureCoding, PictureDesc, Rational, SoundDesc, StartTimecode, WriterConfig};
use cfa4_qc::{Expectation, Options, QcProfile, Status};

const PROFILE: &str = "schema = \"cfa4-qc-profile/1\"\nid = \"mxf-test\"\nversion = 1\ntitle = \"t\"\n\
    [checks.\"probe.open\"]\n[checks.\"mxf.as11\"]\n[checks.\"mxf.mca\"]\n";

fn kv(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

fn core(shim: &str) -> Vec<(String, String)> {
    kv(&[
        ("SeriesTitle", "Holby City Series 5"),
        ("ProgrammeTitle", "Holby City Series 5, Episode 10: Depths of Devotion"),
        ("EpisodeTitleNumber", "Depths of Devotion"),
        ("ShimName", shim),
        ("ShimVersion", "1.1"),
        ("AudioTrackLayout", "3"),
        ("PrimaryAudioLanguage", "eng"),
        ("ClosedCaptionsPresent", "false"),
    ])
}

fn ukdpp() -> Vec<(String, String)> {
    kv(&[
        ("ProductionNumber", "LDXA123B/71"),
        ("Synopsis", "Doctors, nurses, patients etc."),
        ("Originator", "Maverick Productions"),
        ("CopyrightYear", "2011"),
        ("Distributor", "Rick Distributors"),
        ("PictureRatio", "16/9"),
        ("ThreeD", "false"),
        ("ProductPlacement", "true"),
        ("PSEPass", "1"),
        ("PSEManufacturer", "Harding"),
        ("PSEVersion", "1.0 alpha"),
        ("SecondaryAudioLanguage", "zxx"),
        ("TertiaryAudioLanguage", "zxx"),
        ("AudioLoudnessStandard", "0"),
        ("LineUpStart", "01:00:00:01"),
        ("IdentClockStart", "2"),
        ("AudioDescriptionPresent", "false"),
        ("OpenCaptionsPresent", "false"),
        ("SigningPresent", "1"),
        ("CompletionDate", "2011-08-01"),
        ("ContactEmail", "eric@maverick.co.uk"),
        ("ContactTelephoneNumber", "02074079302"),
    ])
}

fn label(channel: Option<u32>, link: u8, group: Option<[u8; 16]>) -> McaLabel {
    McaLabel {
        dictionary: [0x06, 0x0E, 0x2B, 0x34, 0x04, 0x01, 0x01, 0x0D, 0x03, 0x02, if channel.is_some() { 1 } else { 2 }, 0x01, 0, 0, 0, 0],
        link: [link; 16],
        symbol: "ch".into(),
        name: "ch".into(),
        channel,
        language: Some("en-GB".into()),
        group,
        titles: None,
    }
}

fn mxf(as11: Option<As11>, mca: Vec<McaLabel>) -> Vec<u8> {
    let rate = Rational::new(25, 1);
    let mut cfg = WriterConfig::new(Pattern::Op1a, rate, PackageIds::from_seed("qc", "QC Test"));
    cfg.picture = Some(PictureDesc::new(PictureCoding::ProRes { profile: 3 }, 64, 36));
    cfg.sound = vec![SoundDesc { sample_rate: 48_000, channels: 2, bits: 16 }];
    cfg.timecode = Some(StartTimecode { frames: 90_000, rate, drop_frame: false });
    cfg.as11 = as11;
    cfg.mca = mca;
    let mut w = MxfWriter::new(Cursor::new(Vec::new()), cfg).unwrap();
    for i in 0..10usize {
        let mut pic = vec![0, 0, 0, 40];
        pic.extend_from_slice(b"icpf");
        pic.extend(std::iter::repeat_n(i as u8, 32));
        w.push_picture(&pic, FrameInfo::intra()).unwrap();
        w.push_sound(0, &vec![0u8; 1920 * 4]).unwrap();
    }
    w.finish().unwrap().into_inner()
}

fn run(bytes: Vec<u8>) -> cfa4_qc::Checked {
    let p = QcProfile::from_toml(PROFILE).unwrap();
    cfa4_qc::check_with_outputs(
        "/exports/a.mxf",
        common::reader(bytes),
        &p,
        &Expectation::default(),
        Options { decode: false, ..Options::default() },
        &AtomicBool::new(false),
    )
    .unwrap()
}

fn result<'a>(c: &'a cfa4_qc::Checked, id: &str) -> &'a cfa4_qc::CheckResult {
    c.report.checks.iter().find(|r| r.id == id).expect("result")
}

fn group_and_channels() -> Vec<McaLabel> {
    let g = [0x51; 16];
    vec![label(None, 0x51, None), label(Some(1), 1, Some(g)), label(Some(2), 2, Some(g))]
}

#[test]
fn good_metadata_and_labels_pass() {
    let a = As11 {
        core: core("UK DPP HD"),
        ukdpp: ukdpp(),
        segments: vec![Segment { start: 2, duration: 5, part_number: 1, part_total: 1 }],
        ..Default::default()
    };
    let c = run(mxf(Some(a), group_and_channels()));
    let r = result(&c, "mxf.as11");
    assert_eq!(r.status, Status::Pass, "{r:?}");
    assert_eq!(r.detail["shim"], "UK DPP HD");
    let r = result(&c, "mxf.mca");
    assert_eq!(r.status, Status::Pass, "{r:?}");
    assert_eq!(r.detail["channelLabels"], 2);
}

#[test]
fn no_framework_and_no_labels_are_reported() {
    let c = run(mxf(None, vec![]));
    let r = result(&c, "mxf.as11");
    assert_eq!(r.status, Status::Fail, "{r:?}");
    assert!(r.events[0].message.contains("no AS-11"), "{:?}", r.events);
    let r = result(&c, "mxf.mca");
    assert_eq!(r.status, Status::Warn, "{r:?}");
}

#[test]
fn a_label_for_a_missing_group_fails() {
    let c = run(mxf(None, vec![label(Some(1), 1, Some([0x77; 16])), label(Some(2), 2, None)]));
    let r = result(&c, "mxf.mca");
    assert_eq!(r.status, Status::Fail, "{r:?}");
    assert!(r.events.iter().any(|e| e.message.contains("soundfield group")), "{:?}", r.events);
}

#[test]
fn a_file_that_is_not_mxf_fails_both() {
    // a WAV file opens, but carries neither AS-11 nor MCA labels
    let mut wav = b"RIFF".to_vec();
    wav.extend_from_slice(&(36u32 + 9600).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    for part in [
        &16u32.to_le_bytes()[..],
        &1u16.to_le_bytes(),
        &1u16.to_le_bytes(),
        &48_000u32.to_le_bytes(),
        &96_000u32.to_le_bytes(),
        &2u16.to_le_bytes(),
        &16u16.to_le_bytes(),
    ] {
        wav.extend_from_slice(part);
    }
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&9600u32.to_le_bytes());
    wav.extend(std::iter::repeat_n(0u8, 9600));
    let c = run(wav);
    assert_eq!(result(&c, "mxf.as11").status, Status::Fail);
    assert_eq!(result(&c, "mxf.mca").status, Status::Fail);
}
