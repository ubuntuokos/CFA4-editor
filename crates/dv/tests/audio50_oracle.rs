//! DVCPRO 50 and DVCPRO HD sound (DV-5f) against ffmpeg: its `dv` muxer writes up to two audio
//! streams (a channel pair per DIF channel) and its demuxer reads each pair back, so the
//! reference is exact PCM both ways: ffmpeg's files through our decoder, and our encoder's files
//! through ffmpeg's decoder.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use cfa4_dv::{Aspect, Encoder, EncoderConfig, EncoderInput, Format, HdLayout, System};

struct Spec {
    name: &'static str,
    /// picture size, ffmpeg frame rate, ffmpeg bit rate
    size: &'static str,
    rate: &'static str,
    bitrate: &'static str,
    cfg: EncoderConfig,
}

fn specs() -> [Spec; 4] {
    let cfg = |system, format, hd| EncoderConfig { system, format, aspect: Aspect::Ratio16x9, hd };
    [
        Spec { name: "dvcpro50_525", size: "720x480", rate: "30000/1001", bitrate: "50M", cfg: cfg(System::Lines525, Format::Dvcpro50, HdLayout::default()) },
        Spec { name: "dvcpro50_625", size: "720x576", rate: "25", bitrate: "50M", cfg: cfg(System::Lines625, Format::Dvcpro50, HdLayout::default()) },
        Spec {
            name: "hd1080i60",
            size: "1280x1080",
            rate: "30000/1001",
            bitrate: "100M",
            cfg: cfg(System::Lines525, Format::DvcproHd, HdLayout::Interlaced1080),
        },
        Spec { name: "hd1080i50", size: "1440x1080", rate: "25", bitrate: "100M", cfg: cfg(System::Lines625, Format::DvcproHd, HdLayout::Interlaced1080) },
    ]
}

const FRAMES: usize = 6;

fn dir() -> PathBuf {
    let d = std::env::temp_dir().join(format!("cfa4-dv-audio50-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn run(ff: &Path, args: &[&str]) -> Vec<u8> {
    let o = Command::new(ff).args(["-hide_banner", "-loglevel", "error", "-y"]).args(args).stdin(Stdio::null()).output().expect("run ffmpeg");
    assert!(o.status.success(), "ffmpeg {args:?}: {}", String::from_utf8_lossy(&o.stderr));
    o.stdout
}

/// The PCM of audio stream `n` of `file`, as interleaved 16-bit samples of two channels.
fn ffmpeg_pcm(ff: &Path, file: &Path, n: usize) -> Vec<i16> {
    let map = format!("0:a:{n}");
    let o = run(ff, &["-i", file.to_str().unwrap(), "-map", &map, "-f", "s16le", "-acodec", "pcm_s16le", "-"]);
    o.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect()
}

#[test]
fn ffmpegs_two_pairs_decode_to_our_four_channels() {
    let ff = cfa4_testkit::require_ffmpeg!();
    for s in specs() {
        let file = dir().join(format!("{}_ffmpeg.dv", s.name));
        // a different tone per channel pair
        let tone = |f: u32| format!("aevalsrc=0.5*sin(2*PI*{f}*t)|0.4*sin(2*PI*{}*t):s=48000", f * 3);
        let (a, b) = (tone(440), tone(700));
        let video = format!("testsrc2=size={}:rate={}", s.size, s.rate);
        let frames = FRAMES.to_string();
        run(
            &ff,
            &[
                "-f",
                "lavfi",
                "-i",
                &video,
                "-f",
                "lavfi",
                "-i",
                &a,
                "-f",
                "lavfi",
                "-i",
                &b,
                "-map",
                "0",
                "-map",
                "1",
                "-map",
                "2",
                "-frames:v",
                &frames,
                "-pix_fmt",
                "yuv422p",
                "-c:v",
                "dvvideo",
                "-b:v",
                s.bitrate,
                "-c:a",
                "pcm_s16le",
                "-ar",
                "48000",
                "-ac",
                "2",
                "-f",
                "dv",
                file.to_str().unwrap(),
            ],
        );
        let data = std::fs::read(&file).unwrap();
        let (mut ours, mut want) = ([Vec::new(), Vec::new()], [ffmpeg_pcm(&ff, &file, 0), ffmpeg_pcm(&ff, &file, 1)]);
        for r in cfa4_dv::frames(&data).unwrap() {
            let au = cfa4_dv::decode_audio(&data[r]).unwrap_or_else(|| panic!("{}: no audio", s.name));
            assert_eq!((au.format.channels, au.errors), (4, 0), "{}", s.name);
            for k in 0..au.format.samples {
                for (p, o) in ours.iter_mut().enumerate() {
                    o.extend([au.channels[2 * p][k], au.channels[2 * p + 1][k]]);
                }
            }
        }
        for p in 0..2 {
            let n = ours[p].len().min(want[p].len());
            assert!(n > 0 && n + 4096 >= want[p].len(), "{}: pair {p} sample count {} vs {}", s.name, ours[p].len(), want[p].len());
            want[p].truncate(n);
            let bad = ours[p][..n].iter().zip(&want[p]).filter(|(x, y)| x != y).count();
            assert_eq!(bad, 0, "{}: pair {p}: {bad} samples differ", s.name);
            assert!(want[p].iter().any(|&v| v.unsigned_abs() > 8000), "{}: pair {p} silent", s.name);
        }
    }
}

#[test]
fn our_four_channels_decode_in_ffmpeg() {
    let ff = cfa4_testkit::require_ffmpeg!();
    for s in specs() {
        let (w, h) = s.cfg.size();
        let (ys, cs) = ((w * h) as usize, (w / 2 * h) as usize);
        let src = run(
            &ff,
            &[
                "-f",
                "lavfi",
                "-i",
                &format!("testsrc2=size={}:rate={}", s.size, s.rate),
                "-frames:v",
                &FRAMES.to_string(),
                "-f",
                "rawvideo",
                "-pix_fmt",
                "yuv422p",
                "-",
            ],
        );
        assert_eq!(src.len(), (ys + 2 * cs) * FRAMES, "{}", s.name);
        let mut enc = Encoder::new(s.cfg).unwrap();
        let (mut dv, mut want, mut t) = (Vec::new(), [Vec::new(), Vec::new()], 0usize);
        for i in 0..FRAMES {
            let f = &src[i * (ys + 2 * cs)..(i + 1) * (ys + 2 * cs)];
            let n = s.cfg.audio_samples(i as u64);
            let pcm: Vec<Vec<i16>> = (0..4).map(|c| (t..t + n).map(|k| ((k as f32 * 0.0173 * (c + 1) as f32).sin() * 9000.0) as i16).collect()).collect();
            t += n;
            for (p, w) in want.iter_mut().enumerate() {
                for k in 0..n {
                    w.extend([pcm[2 * p][k], pcm[2 * p + 1][k]]);
                }
            }
            let pairs = [[&pcm[0][..], &pcm[1][..]], [&pcm[2][..], &pcm[3][..]]];
            let input = EncoderInput { y: &f[..ys], cb: &f[ys..ys + cs], cr: &f[ys + cs..], audio: Some(pairs[0]), more_audio: &pairs[1..], timecode: None };
            dv.extend_from_slice(&enc.encode(&input).unwrap());
        }
        let file = dir().join(format!("{}_ours.dv", s.name));
        std::fs::write(&file, &dv).unwrap();
        let probe = Command::new(ff.with_file_name("ffprobe"))
            .args(["-v", "error", "-select_streams", "a", "-show_entries", "stream=channels,sample_rate", "-of", "csv=p=0"])
            .arg(&file)
            .output()
            .unwrap();
        let txt = String::from_utf8_lossy(&probe.stdout).to_string();
        assert!(txt.lines().filter(|l| l.starts_with("48000,2")).count() >= 2, "{}: ffprobe says {txt}", s.name);
        for p in 0..2 {
            let got = ffmpeg_pcm(&ff, &file, p);
            let n = got.len().min(want[p].len());
            assert!(n > 0 && n + 4096 >= want[p].len(), "{}: pair {p}: {} vs {}", s.name, got.len(), want[p].len());
            assert!(got[..n] == want[p][..n], "{}: pair {p} differs", s.name);
        }
    }
}
