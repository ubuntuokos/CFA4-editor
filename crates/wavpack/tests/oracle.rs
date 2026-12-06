//! Bit-exactness against ffmpeg's WavPack decoder on files from ffmpeg's WavPack encoder (an
//! external oracle only): 8-, 16- and 32-bit integer and float audio, mono and stereo, several
//! compression levels and rates; damaged files never panic. Skips without ffmpeg unless
//! `CFA4_REQUIRE_ORACLES=1`.

use std::path::{Path, PathBuf};
use std::process::Command;

use cfa4_testkit::{fixtures, oracle};
use cfa4_wavpack::Samples;

const SOURCE: &str = "aevalsrc=exprs='if(lt(t,0.7),0.5*sin(2*PI*440*t),if(lt(t,1.4),0.9*sin(2*PI*(100+3000*t)*t),if(lt(t,2.1),(random(0)-0.5)*1.6,if(lt(t,2.4),0,if(lt(t,2.6),0.25,1.2*sin(2*PI*1500*t))))))|0.3*sin(2*PI*220*t)+0.3*(random(1)-0.5)|0.2*sin(2*PI*3*t)|0.7*sin(2*PI*50*t)*sin(2*PI*1000*t)|(random(2)-0.5)*0.01|0.5*sin(2*PI*60*t)':s=RATE:d=DUR";

fn run(cmd: &mut Command) -> bool {
    cmd.status().is_ok_and(|s| s.success())
}

fn encode(name: &str, rate: u32, channels: u32, fmt: &str, dur: &str, extra: &[&str]) -> Option<PathBuf> {
    let ffmpeg = oracle::ffmpeg().or_else(|| {
        oracle::skip("wavpack oracle", "ffmpeg not found");
        None
    })?;
    let out = fixtures::fixtures_dir("wavpack").join(name);
    let src = SOURCE.replace("RATE", &rate.to_string()).replace("DUR", dur);
    let pan = format!("pan={}c|{}", channels, (0..channels).map(|c| format!("c{c}=c{}", c % 6)).collect::<Vec<_>>().join("|"));
    let af = format!("{pan},aformat=sample_fmts={fmt}");
    fixtures::generate(&out, |tmp| {
        run(Command::new(&ffmpeg).args(["-v", "error", "-y", "-f", "lavfi", "-i", &src, "-af", &af, "-c:a", "wavpack"]).args(extra).args(["-f", "wv"]).arg(tmp))
    })
}

/// ffmpeg's decode of `file` in its native sample type, interleaved, as raw bytes.
fn ffmpeg_decode(file: &Path, codec: &str, fmt: &str) -> Option<Vec<u8>> {
    let ffmpeg = oracle::ffmpeg()?;
    let out = file.with_extension(format!("ff.{fmt}"));
    let out = fixtures::generate(&out, |tmp| run(Command::new(&ffmpeg).args(["-v", "error", "-y", "-i"]).arg(file).args(["-f", fmt, "-c:a", codec]).arg(tmp)))?;
    std::fs::read(out).ok()
}

fn ours(s: &Samples) -> Vec<u8> {
    let n = s.len();
    let mut v = Vec::new();
    match s {
        Samples::I16(p) => (0..n).for_each(|i| p.iter().for_each(|c| v.extend_from_slice(&c[i].to_le_bytes()))),
        Samples::I32(p) => (0..n).for_each(|i| p.iter().for_each(|c| v.extend_from_slice(&c[i].to_le_bytes()))),
        Samples::F32(p) => (0..n).for_each(|i| p.iter().for_each(|c| v.extend_from_slice(&c[i].to_le_bytes()))),
    }
    v
}

#[test]
fn ffmpeg_encoded_files_match_ffmpeg() {
    // (file, rate, channels, sample format, seconds, encoder options, decoder codec, raw format)
    let cases: &[(&str, u32, u32, &str, &str, &[&str], &str, &str)] = &[
        ("s16_stereo_l1.wv", 44_100, 2, "s16", "3.1", &["-compression_level", "1"], "pcm_s16le", "s16le"),
        ("s16_stereo_l3_joint.wv", 48_000, 2, "s16", "2.6", &["-compression_level", "3", "-joint_stereo", "1"], "pcm_s16le", "s16le"),
        ("s16_stereo_l0.wv", 22_050, 2, "s16", "2.6", &["-compression_level", "0"], "pcm_s16le", "s16le"),
        ("s16_mono.wv", 32_000, 1, "s16", "2.6", &["-compression_level", "2"], "pcm_s16le", "s16le"),
        ("s16_51.wv", 48_000, 6, "s16", "2.3", &["-compression_level", "1"], "pcm_s16le", "s16le"),
        ("s16_3ch.wv", 44_100, 3, "s16", "2.0", &[], "pcm_s16le", "s16le"),
        ("u8_stereo.wv", 11_025, 2, "u8", "2.6", &["-compression_level", "1"], "pcm_s16le", "s16le"),
        ("s32_stereo.wv", 96_000, 2, "s32", "2.6", &["-compression_level", "2"], "pcm_s32le", "s32le"),
        ("s32_mono.wv", 44_100, 1, "s32", "2.6", &[], "pcm_s32le", "s32le"),
        ("flt_stereo.wv", 44_100, 2, "fltp", "2.6", &["-compression_level", "2"], "pcm_f32le", "f32le"),
        ("s16_short.wv", 8_000, 2, "s16", "0.05", &[], "pcm_s16le", "s16le"),
    ];
    let mut tested = 0;
    for &(name, rate, ch, fmt, dur, extra, codec, raw) in cases {
        let Some(file) = encode(name, rate, ch, fmt, dur, extra) else { continue };
        let Some(want) = ffmpeg_decode(&file, codec, raw) else { continue };
        let data = std::fs::read(&file).expect("read fixture");
        let (info, planes) = cfa4_wavpack::decode_file(&data).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(info.channels as u32, ch, "{name}: channels");
        assert_eq!(info.sample_rate, rate, "{name}: rate");
        let got = ours(&planes);
        assert_eq!(got.len(), want.len(), "{name}: length");
        if let Some(i) = got.iter().zip(&want).position(|(a, b)| a != b) {
            panic!("{name}: first mismatch at byte {i}");
        }
        tested += 1;
    }
    if tested == 0 {
        oracle::skip("wavpack oracle", "no fixtures");
    }
}

/// Flipped bits, cuts and noise: an error or garbage samples, never a panic.
#[test]
fn damaged_files_never_panic() {
    let Some(file) = encode("s16_stereo_damage.wv", 44_100, 2, "s16", "2.5", &[]) else { return };
    let src = std::fs::read(&file).expect("read fixture");
    let mut seed = 0x7A7A_0001u32;
    let mut rnd = move || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed
    };
    for round in 0..400 {
        let mut d = src.clone();
        match round % 3 {
            0 => {
                let at = rnd() as usize % d.len();
                d[at] ^= 1 << (rnd() % 8);
            }
            1 => d.truncate(rnd() as usize % d.len()),
            _ => {
                let start = rnd() as usize % d.len();
                for b in d.iter_mut().skip(start).take(1 + rnd() as usize % 200) {
                    *b = rnd() as u8;
                }
            }
        }
        let _ = cfa4_wavpack::decode_file(&d);
    }
}
