//! Strict Stream Copy of Matroska / WebM sources (SCE-001 P6.1), against files made by ffmpeg.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use cfa4_matroska::{Demuxer, ReadSeekSource};

use super::*;
use crate::Progress;

fn dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("cfa4-copy-mkv-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// A 2 s file: `video` (ffmpeg encoder arguments) and `audio` (encoder arguments), either may be empty.
/// `false` when this ffmpeg lacks a named encoder (the test is skipped, as with the CI oracle build).
fn make(ffmpeg: &Path, out: &Path, video: &[&str], audio: &[&str]) -> bool {
    let all: Vec<&str> = video.iter().chain(audio).copied().collect();
    if !cfa4_testkit::fixture_encoders_or_skip("Matroska Stream Copy", ffmpeg, &all) {
        return false;
    }
    let mut c = Command::new(ffmpeg);
    c.args(["-y", "-v", "error", "-f", "lavfi", "-i", "testsrc2=size=128x96:rate=25", "-f", "lavfi", "-i", "sine=frequency=440:sample_rate=48000", "-t", "2"]);
    if video.is_empty() {
        c.arg("-vn");
    } else {
        c.args(["-map", "0:v"]).args(video).args(["-pix_fmt", "yuv420p"]);
    }
    if audio.is_empty() {
        c.arg("-an");
    } else {
        c.args(["-map", "1:a"]).args(audio);
    }
    let st = c.arg(out).stdin(Stdio::null()).status().unwrap();
    assert!(st.success(), "ffmpeg failed for {}", out.display());
    true
}

/// ffmpeg decodes the whole file without an error.
fn decodes(ffmpeg: &Path, p: &Path) {
    let o = Command::new(ffmpeg).args(["-v", "error", "-xerror", "-i"]).arg(p).args(["-f", "null", "-"]).output().unwrap();
    assert!(o.status.success() && o.stderr.is_empty(), "{}", String::from_utf8_lossy(&o.stderr));
}

fn packets(p: &Path) -> Vec<(usize, i64, bool, Vec<u8>)> {
    let f = std::fs::File::open(p).unwrap();
    let mut d = Demuxer::new(ReadSeekSource::new(&f).unwrap()).unwrap();
    let mut v = Vec::new();
    while let Some(pk) = d.next_packet().unwrap() {
        v.push((pk.track, pk.pts_ns, pk.keyframe, pk.data));
    }
    v
}

fn copy(src: &Path, out: &Path, c: CopyContainer) -> Result<CopyReport, CopyError> {
    stream_copy_strict(&StrictCopyRequest::new(src, out, c), &Progress::default())
}

const H264: &[&str] = &["-c:v", "libx264", "-preset", "ultrafast", "-g", "25"];
const AAC: &[&str] = &["-c:a", "aac", "-b:a", "64k"];
const OPUS: &[&str] = &["-c:a", "libopus", "-b:a", "48k"];
const FLAC: &[&str] = &["-c:a", "flac"];

fn check(ffmpeg: &Path, src: &Path, out: &Path, container: CopyContainer, tracks: usize) -> CopyReport {
    let r = copy(src, out, container).unwrap();
    assert_eq!(r.validation.result, "PAYLOAD_BIT_EXACT: PASS");
    assert_eq!(r.tracks.len(), tracks);
    assert_eq!(packets(src), packets(out), "frames, times and key flags are those of the source");
    decodes(ffmpeg, out);
    r
}

#[test]
fn h264_aac_matroska_copies_bit_exact() {
    let Some(ffmpeg) = cfa4_testkit::ffmpeg_or_skip("Matroska Stream Copy") else { return };
    let d = dir("h264-aac");
    let (src, out) = (d.join("src.mkv"), d.join("out.mkv"));
    if !make(&ffmpeg, &src, H264, AAC) {
        return;
    }
    let r = check(&ffmpeg, &src, &out, CopyContainer::Matroska, 2);
    assert_eq!(r.container, CopyContainer::Matroska);
    assert_eq!(r.tracks.iter().map(|t| t.kind.as_str()).collect::<Vec<_>>(), ["video", "audio"]);
    assert!(r.skipped.is_empty() && r.transformations.is_empty());
}

#[test]
fn hevc_flac_matroska_copies_bit_exact() {
    let Some(ffmpeg) = cfa4_testkit::ffmpeg_or_skip("Matroska Stream Copy") else { return };
    let d = dir("hevc-flac");
    let (src, out) = (d.join("src.mkv"), d.join("out.mkv"));
    if !make(&ffmpeg, &src, &["-c:v", "libx265", "-preset", "ultrafast", "-x265-params", "log-level=error"], FLAC) {
        return;
    }
    check(&ffmpeg, &src, &out, CopyContainer::Matroska, 2);
}

#[test]
fn av1_opus_webm_copies_bit_exact_and_keeps_the_opus_trim() {
    let Some(ffmpeg) = cfa4_testkit::ffmpeg_or_skip("WebM Stream Copy") else { return };
    let enc = ["libsvtav1", "libaom-av1"].into_iter().find(|e| cfa4_testkit::ffmpeg_has_encoder(&ffmpeg, e));
    let Some(enc) = enc else { return };
    let d = dir("av1-opus");
    let (src, out, mkv) = (d.join("src.webm"), d.join("out.webm"), d.join("out.mkv"));
    let args: &[&str] =
        if enc == "libsvtav1" { &["-c:v", "libsvtav1", "-preset", "12", "-g", "25"] } else { &["-c:v", "libaom-av1", "-cpu-used", "8", "-g", "25"] };
    if !make(&ffmpeg, &src, args, OPUS) {
        return;
    }
    check(&ffmpeg, &src, &out, CopyContainer::WebM, 2);
    // the last Opus frame carries a DiscardPadding in the source, and it is still there
    let f = std::fs::File::open(&out).unwrap();
    let mut d2 = Demuxer::new(ReadSeekSource::new(&f).unwrap()).unwrap();
    let mut pad = None;
    while let Some(p) = d2.next_packet().unwrap() {
        if p.discard_padding_ns.is_some() {
            pad = p.discard_padding_ns;
        }
    }
    let f = std::fs::File::open(&src).unwrap();
    let mut d1 = Demuxer::new(ReadSeekSource::new(&f).unwrap()).unwrap();
    let mut pad_src = None;
    while let Some(p) = d1.next_packet().unwrap() {
        if p.discard_padding_ns.is_some() {
            pad_src = p.discard_padding_ns;
        }
    }
    assert_eq!(pad, pad_src);
    // WebM into Matroska is a copy too
    check(&ffmpeg, &src, &mkv, CopyContainer::Matroska, 2);
}

#[test]
fn a_track_selection_copies_only_those_tracks() {
    let Some(ffmpeg) = cfa4_testkit::ffmpeg_or_skip("Matroska Stream Copy") else { return };
    let d = dir("select");
    let (src, out) = (d.join("src.mkv"), d.join("audio.mkv"));
    if !make(&ffmpeg, &src, H264, AAC) {
        return;
    }
    let mut req = StrictCopyRequest::new(&src, &out, CopyContainer::Matroska);
    req.tracks = Some(vec![1]);
    let r = stream_copy_strict(&req, &Progress::default()).unwrap();
    assert_eq!(r.tracks.len(), 1);
    assert_eq!(r.tracks[0].kind, "audio");
    let all = packets(&src);
    let audio: Vec<_> = all.iter().filter(|p| p.0 == 1).map(|p| (p.1, p.3.clone())).collect();
    let copied: Vec<_> = packets(&out).iter().map(|p| (p.1, p.3.clone())).collect();
    assert_eq!(audio, copied);
}

#[test]
fn refusals_name_a_code_and_publish_nothing() {
    let Some(ffmpeg) = cfa4_testkit::ffmpeg_or_skip("Matroska Stream Copy") else { return };
    let d = dir("refuse");
    let src = d.join("src.mkv");
    if !make(&ffmpeg, &src, H264, AAC) {
        return;
    }
    // H.264 and AAC are not WebM codecs
    let out = d.join("out.webm");
    let e = copy(&src, &out, CopyContainer::WebM).unwrap_err();
    assert_eq!(e.code, CopyErrorCode::ContainerUnsupported, "{e}");
    assert!(!out.exists());
    // the cross-container copy belongs to Smart Cut R2
    let out = d.join("out.mp4");
    let e = copy(&src, &out, CopyContainer::Mp4).unwrap_err();
    assert_eq!(e.code, CopyErrorCode::ContainerUnsupported, "{e}");
    assert!(e.message.contains("Smart Cut"), "{e}");
    assert!(!out.exists());
    // a codec outside the first round
    let asp = d.join("asp.mkv");
    if !make(&ffmpeg, &asp, &["-c:v", "mpeg4", "-g", "25"], AAC) {
        return;
    }
    let e = copy(&asp, &d.join("o.mkv"), CopyContainer::Matroska).unwrap_err();
    assert_eq!(e.code, CopyErrorCode::CodecUnsupported, "{e}");
    // a track that does not exist, and the same track twice
    let mut req = StrictCopyRequest::new(&src, d.join("o.mkv"), CopyContainer::Matroska);
    req.tracks = Some(vec![7]);
    assert_eq!(stream_copy_strict(&req, &Progress::default()).unwrap_err().code, CopyErrorCode::ContainerUnsupported);
    req.tracks = Some(vec![0, 0]);
    assert_eq!(stream_copy_strict(&req, &Progress::default()).unwrap_err().code, CopyErrorCode::ContainerUnsupported);
    // never over the source
    let e = copy(&src, &src, CopyContainer::Matroska).unwrap_err();
    assert_eq!(e.code, CopyErrorCode::ContainerUnsupported);
    assert!(std::fs::metadata(&src).unwrap().len() > 1000);
    assert!(!std::fs::read_dir(&d).unwrap().any(|e| e.unwrap().file_name().to_string_lossy().contains(".tmp")));
}

#[test]
fn colour_tags_an_encoder_wrote_are_carried_not_dropped() {
    let Some(ffmpeg) = cfa4_testkit::ffmpeg_or_skip("Matroska Stream Copy") else { return };
    let d = dir("colour-tags");
    let (src, out) = (d.join("src.mkv"), d.join("out.mkv"));
    let tagged = &["-c:v", "libx264", "-preset", "ultrafast", "-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709", "-color_range", "tv"];
    if !make(&ffmpeg, &src, tagged, AAC) {
        return;
    }
    let colour = |p: &Path| {
        let f = std::fs::File::open(p).unwrap();
        cfa4_matroska::open(ReadSeekSource::new(&f).unwrap()).unwrap().tracks[0].video.as_ref().and_then(|v| v.colour.clone())
    };
    let before = colour(&src);
    assert!(before.is_some(), "the fixture must carry a Colour element");
    let r = copy(&src, &out, CopyContainer::Matroska).unwrap();
    assert_eq!(r.validation.result, "PAYLOAD_BIT_EXACT: PASS");
    assert_eq!(colour(&out), before, "the Colour element is kept");
    decodes(&ffmpeg, &out);
}

#[test]
fn a_cancelled_copy_publishes_nothing() {
    let Some(ffmpeg) = cfa4_testkit::ffmpeg_or_skip("Matroska Stream Copy") else { return };
    let d = dir("cancel");
    let (src, out) = (d.join("src.mkv"), d.join("out.mkv"));
    if !make(&ffmpeg, &src, H264, AAC) {
        return;
    }
    let progress = Progress::default();
    progress.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
    let e = stream_copy_strict(&StrictCopyRequest::new(&src, &out, CopyContainer::Matroska), &progress).unwrap_err();
    assert_eq!(e.code, CopyErrorCode::Cancelled);
    assert!(!out.exists());
}

#[test]
fn a_copy_is_validated_against_the_requested_container() {
    let Some(ffmpeg) = cfa4_testkit::ffmpeg_or_skip("WebM Stream Copy") else { return };
    let enc = ["libsvtav1", "libaom-av1"].into_iter().find(|e| cfa4_testkit::ffmpeg_has_encoder(&ffmpeg, e));
    let Some(enc) = enc else { return };
    let d = dir("doctype");
    let (src, mkv) = (d.join("src.webm"), d.join("out.mkv"));
    let args: &[&str] =
        if enc == "libsvtav1" { &["-c:v", "libsvtav1", "-preset", "12", "-g", "25"] } else { &["-c:v", "libaom-av1", "-cpu-used", "8", "-g", "25"] };
    if !make(&ffmpeg, &src, args, OPUS) {
        return;
    }
    copy(&src, &mkv, CopyContainer::Matroska).unwrap();
    // the Matroska copy is right for Matroska, and is not a WebM file
    let ok = StrictCopyRequest::new(&src, &mkv, CopyContainer::Matroska);
    assert_eq!(validate_copy(&ok, &Progress::default()).unwrap().result, "PAYLOAD_BIT_EXACT: PASS");
    let wrong = StrictCopyRequest::new(&src, &mkv, CopyContainer::WebM);
    let e = validate_copy(&wrong, &Progress::default()).unwrap_err();
    assert_eq!(e.code, CopyErrorCode::StrictValidationFailed, "{e}");
}

#[test]
fn preflight_and_copy_agree_on_what_is_allowed() {
    let Some(ffmpeg) = cfa4_testkit::ffmpeg_or_skip("Matroska Stream Copy") else { return };
    let d = dir("preflight");
    let src = d.join("src.mkv");
    if !make(&ffmpeg, &src, H264, AAC) {
        return;
    }
    assert_eq!(matroska_copy_tracks(&src, CopyContainer::Matroska, None).unwrap(), vec![0, 1]);
    assert_eq!(matroska_copy_tracks(&src, CopyContainer::Matroska, Some(&[1])).unwrap(), vec![1]);
    assert_eq!(matroska_copy_tracks(&src, CopyContainer::WebM, None).unwrap_err().code, CopyErrorCode::ContainerUnsupported);
    assert_eq!(matroska_copy_tracks(&src, CopyContainer::Mp4, None).unwrap_err().code, CopyErrorCode::ContainerUnsupported);
}

#[test]
fn a_damaged_source_is_refused_not_copied_with_frames_missing() {
    let Some(ffmpeg) = cfa4_testkit::ffmpeg_or_skip("Matroska Stream Copy") else { return };
    let d = dir("damaged");
    let src = d.join("src.mkv");
    if !make(&ffmpeg, &src, H264, AAC) {
        return;
    }
    // cut the tail off: the parser recovers with a warning and fewer frames
    let bytes = std::fs::read(&src).unwrap();
    let cut = d.join("cut.mkv");
    std::fs::write(&cut, &bytes[..bytes.len() * 2 / 3]).unwrap();
    let out = d.join("out.mkv");
    let e = copy(&cut, &out, CopyContainer::Matroska).unwrap_err();
    assert_eq!(e.code, CopyErrorCode::ContainerUnsupported, "{e}");
    assert!(e.message.contains("damaged"), "{e}");
    assert!(!out.exists(), "nothing is published");
    // the preflight says the same
    assert!(matroska_copy_tracks(&cut, CopyContainer::Matroska, None).is_err());
    // an intact copy still passes
    copy(&src, &out, CopyContainer::Matroska).unwrap();
}

/// A source whose video track carries `Colour` (an encoder writes it for most real AV1 and HEVC
/// files) is copied with it, and the validator compares it. No encoder is needed: the source is
/// written by the Matroska writer itself.
#[test]
fn a_source_with_colour_is_copied_with_its_colour() {
    use cfa4_matroska::{Colour, MkvWriter, MuxOptions, TrackKind, TrackSpec};
    let d = dir("colour-writer");
    let (src, out) = (d.join("src.mkv"), d.join("out.mkv"));
    let colour = Colour {
        range: Some(1),
        primaries: Some(9),
        transfer_characteristics: Some(16),
        matrix_coefficients: Some(9),
        max_cll: Some(1000),
        ..Default::default()
    };
    let mut spec = TrackSpec::new(TrackKind::Video, "V_AV1");
    spec.video_size = Some((64, 48));
    spec.default_duration_ns = Some(40_000_000);
    spec.colour = Some(colour.clone());
    let mut w = MkvWriter::new(std::io::Cursor::new(Vec::new()), vec![spec], MuxOptions::default()).unwrap();
    for i in 0..5u64 {
        w.write_frame(0, (i * 40_000_000) as i64, i == 0, &[0x12, 0x00, i as u8, 7], None).unwrap();
    }
    std::fs::write(&src, w.finish().unwrap().into_inner()).unwrap();
    let r = copy(&src, &out, CopyContainer::Matroska).unwrap();
    assert_eq!(r.validation.result, "PAYLOAD_BIT_EXACT: PASS");
    assert_eq!(packets(&src), packets(&out));
    let f = std::fs::File::open(&out).unwrap();
    let got = cfa4_matroska::open(ReadSeekSource::new(&f).unwrap()).unwrap();
    assert_eq!(got.tracks[0].video.as_ref().and_then(|v| v.colour.clone()), Some(colour));
}

/// The validator compares every display property of a video track, not only its size: an output
/// that carries a crop, a display size, a stereo mode or a projection is not the source.
#[test]
fn the_validator_key_of_a_video_track_sees_every_display_property() {
    use super::matroska::video_key;
    use cfa4_matroska::VideoInfo;
    let base = VideoInfo { pixel_width: 64, pixel_height: 48, ..Default::default() };
    let same = base.clone();
    assert_eq!(video_key(&base), video_key(&same));
    let changed: Vec<VideoInfo> = vec![
        VideoInfo { crop: (1, 0, 0, 0), ..base.clone() },
        VideoInfo { display_width: Some(32), ..base.clone() },
        VideoInfo { display_height: Some(24), ..base.clone() },
        VideoInfo { display_unit: 3, ..base.clone() },
        VideoInfo { stereo_mode: Some(1), ..base.clone() },
        VideoInfo { alpha_mode: 1, ..base.clone() },
        VideoInfo { colour_space: Some(*b"I420"), ..base.clone() },
        VideoInfo { projection: Some(Default::default()), ..base.clone() },
        VideoInfo { colour: Some(Default::default()), ..base.clone() },
    ];
    for c in &changed {
        assert_ne!(video_key(&base), video_key(c), "{c:?}");
    }
}

/// A non-zero `DisplayUnit` is refused in the preflight (the writer does not write it, so the copy
/// would otherwise fail late, in the validator, with the wrong code).
#[test]
fn a_display_unit_the_writer_cannot_carry_is_refused_up_front() {
    use super::matroska::video_extras;
    use cfa4_matroska::VideoInfo;
    let base = VideoInfo { pixel_width: 64, pixel_height: 48, ..Default::default() };
    assert!(video_extras(&base).is_empty());
    let unit = VideoInfo { display_unit: 3, ..base };
    assert_eq!(video_extras(&unit), vec!["display unit"]);
}

/// SCE-001 P6.2: `STREAM_COPY_VP9_E2E`. VP9 + Opus in WebM and Matroska, bit exact, and ffmpeg decodes the copy.
#[test]
fn vp9_opus_webm_copies_bit_exact() {
    let Some(ffmpeg) = cfa4_testkit::ffmpeg_or_skip("Matroska Stream Copy") else { return };
    let d = dir("vp9-opus");
    let src = d.join("src.webm");
    if !make(&ffmpeg, &src, &["-c:v", "libvpx-vp9", "-deadline", "realtime", "-cpu-used", "8", "-g", "25"], OPUS) {
        return;
    }
    check(&ffmpeg, &src, &d.join("out.webm"), CopyContainer::WebM, 2);
    check(&ffmpeg, &src, &d.join("out.mkv"), CopyContainer::Matroska, 2);
}
