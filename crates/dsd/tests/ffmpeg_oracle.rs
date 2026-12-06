//! FFmpeg as an external oracle for our DSD files: it must read the DSF and DSDIFF files we
//! write (codec, rate, channels), and its decode and ours must both carry the test tones with an
//! in-band SNR of at least 90 dB. FFmpeg's DSD decoder outputs half our level (it does not apply
//! the SACD 50 % modulation convention), so the level ratio must be 2. Skipped without ffmpeg
//! unless `CFA4_REQUIRE_ORACLES=1`.

use std::path::Path;
use std::process::Command;

use cfa4_dsd::{DSD64, DSD128, analysis, decimate, dff, dsf, modulate};
use cfa4_testkit::{fixtures, oracle};

const CTX: &str = "dsd oracle";
const FREQS: [f64; 2] = [997.0, 1994.0];
const AMP: f64 = 0.5;

fn pcm(seconds: f64) -> Vec<Vec<f32>> {
    let n = (88_200.0 * seconds) as usize;
    FREQS.iter().map(|f| (0..n).map(|i| (AMP * (2.0 * std::f64::consts::PI * f * i as f64 / 88_200.0).sin()) as f32).collect()).collect()
}

/// `ffprobe` fields of the first audio stream: codec name, sample rate, channels.
fn probe(ffprobe: &Path, file: &Path) -> (String, u32, usize) {
    let out = Command::new(ffprobe)
        .args(["-v", "error", "-select_streams", "a:0", "-show_entries", "stream=codec_name,sample_rate,channels", "-of", "csv=p=0"])
        .arg(file)
        .output()
        .expect("run ffprobe");
    let text = String::from_utf8_lossy(&out.stdout);
    let f: Vec<&str> = text.trim().split(',').collect();
    assert_eq!(f.len(), 3, "ffprobe output for {}: {text:?}", file.display());
    (f[0].to_string(), f[1].parse().expect("rate"), f[2].parse().expect("channels"))
}

/// FFmpeg's decode as planar f32 at its native rate.
fn ffmpeg_decode(ffmpeg: &Path, file: &Path, channels: usize) -> Vec<Vec<f32>> {
    let out = Command::new(ffmpeg).args(["-v", "error", "-i"]).arg(file).args(["-f", "f32le", "-c:a", "pcm_f32le", "-"]).output().expect("run ffmpeg");
    assert!(out.status.success(), "ffmpeg failed on {}: {}", file.display(), String::from_utf8_lossy(&out.stderr));
    let samples: Vec<f32> = out.stdout.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
    (0..channels).map(|c| samples.iter().skip(c).step_by(channels).copied().collect()).collect()
}

#[test]
fn ffmpeg_reads_our_dsf_and_dsdiff_files() {
    let (Some(ffmpeg), Some(ffprobe)) = (oracle::ffmpeg_or_skip(CTX), oracle::ffprobe_or_skip(CTX)) else { return };
    let dir = fixtures::fixtures_dir("dsd");
    let source = pcm(0.6);
    for rate in [DSD64, DSD128] {
        let (dsd, stats) = modulate::encode(&source, 88_200, rate).expect("encode");
        assert_eq!(stats.resets, 0);
        let (_, ours) = decimate::to_pcm(&dsd).expect("decimate");
        for (ext, codec, bytes) in [("dsf", "dsd_lsbf_planar", dsf::write(&dsd)), ("dff", "dsd_msbf", dff::write(&dsd))] {
            // a per-run path: parallel runs never read a file another one is writing
            let file = fixtures::temp_path(&dir.join(format!("sine_{}.{ext}", rate / 44_100)));
            std::fs::write(&file, bytes.expect("write")).expect("save fixture");
            let (name, ff_rate, channels) = probe(&ffprobe, &file);
            assert_eq!((name.as_str(), ff_rate, channels), (codec, rate / 8, 2), "{}", file.display());
            let theirs = ffmpeg_decode(&ffmpeg, &file, channels);
            for (c, &freq) in FREQS.iter().enumerate() {
                let snr_theirs = analysis::inband_snr(&theirs[c], ff_rate, freq, ff_rate as usize / 20);
                let snr_ours = analysis::inband_snr(&ours[c], decimate::OUT_RATE, freq, 4000);
                let ratio = analysis::sine_amplitude(&ours[c], decimate::OUT_RATE, freq, 4000)
                    / analysis::sine_amplitude(&theirs[c], ff_rate, freq, ff_rate as usize / 20);
                eprintln!("{}: ch{c} {freq} Hz, SNR ffmpeg {snr_theirs:.1} dB, ours {snr_ours:.1} dB, level ours/ffmpeg {ratio:.4}", file.display());
                assert!(snr_theirs > 90.0, "ffmpeg decode SNR {snr_theirs}");
                assert!(snr_ours > 90.0, "our decode SNR {snr_ours}");
                assert!((ratio - 2.0).abs() < 0.01, "level ratio {ratio}");
            }
            let _ = std::fs::remove_file(&file);
        }
    }
}
