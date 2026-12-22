//! Files made by `cfa4_avi::Writer` (skipped without ffmpeg): ffmpeg reads every one without an
//! error, finds the packets we wrote, and decodes the sound to exactly the PCM we put in.

use std::io::Cursor;
use std::process::Command;

use cfa4_avi::{BitmapInfo, MainConfig, StreamConfig, WaveFormat, Writer};

fn pcm(i: usize) -> Vec<u8> {
    (0..1920u32).flat_map(|n| (((n as i32 * 37 + i as i32 * 1000) % 20_000 - 10_000) as i16).to_le_bytes()).collect()
}

#[test]
fn ffmpeg_reads_what_the_writer_wrote() {
    let Some(ffmpeg) = cfa4_testkit::ffmpeg_or_skip("avi writer oracle") else { return };
    let ffprobe = cfa4_testkit::ffprobe().expect("ffprobe next to ffmpeg");
    let (w, h) = (16u32, 16u32);
    let video = StreamConfig::video(
        [0; 4],
        25,
        1,
        &BitmapInfo { width: w as i32, height: -(h as i32), bit_count: 24, compression: [0; 4], size_image: w * h * 3, extra: Vec::new() },
    );
    let audio = StreamConfig::audio(&WaveFormat {
        format_tag: 1,
        channels: 2,
        sample_rate: 48_000,
        avg_bytes_per_sec: 192_000,
        block_align: 4,
        bits_per_sample: 16,
        extra: Vec::new(),
    });
    let mut writer = Writer::new(Cursor::new(Vec::new()), MainConfig { micro_sec_per_frame: 40_000, width: w, height: h }, vec![video, audio]).unwrap();
    // 50 frames in one RIFF; `writer_past_1_gb` covers the AVIX extensions
    let mut sound = Vec::new();
    for i in 0..50usize {
        let frame: Vec<u8> = (0..(w * h * 3) as usize).map(|k| (k + i) as u8).collect();
        writer.write_chunk(0, &frame, true).unwrap();
        let a = pcm(i);
        writer.write_chunk(1, &a, true).unwrap();
        sound.extend_from_slice(&a);
    }
    let bytes = writer.finish().unwrap().into_inner();
    let dir = cfa4_testkit::fixtures_dir("avi_writer");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("written.avi");
    std::fs::write(&path, &bytes).unwrap();

    let decode = Command::new(&ffmpeg).args(["-v", "error", "-i"]).arg(&path).args(["-map", "0:a:0", "-f", "s16le", "-"]).output().unwrap();
    assert!(decode.status.success() && decode.stderr.is_empty(), "ffmpeg: {}", String::from_utf8_lossy(&decode.stderr));
    assert_eq!(decode.stdout, sound, "decoded sound differs");

    let count = |stream: &str| -> usize {
        let out = Command::new(&ffprobe)
            .args(["-v", "error", "-select_streams", stream, "-count_packets", "-show_entries", "stream=nb_read_packets", "-of", "csv=p=0"])
            .arg(&path)
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout).trim().parse().unwrap_or(0)
    };
    assert_eq!(count("v:0"), 50);
    assert_eq!(count("a:0"), 50);
    let video_out = Command::new(&ffmpeg).args(["-v", "error", "-i"]).arg(&path).args(["-map", "0:v:0", "-f", "null", "-"]).output().unwrap();
    assert!(video_out.status.success() && video_out.stderr.is_empty());
}

/// A file past 1 GB: the second RIFF is an `AVIX` extension, and ffmpeg and our reader both find
/// every frame in it. Ignored by default (writes 1.2 GB to the fixtures directory).
#[test]
#[ignore = "writes a 1.2 GB file"]
fn writer_past_1_gb() {
    let Some(ffmpeg) = cfa4_testkit::ffmpeg_or_skip("avi writer 1 GB") else { return };
    let dir = cfa4_testkit::fixtures_dir("avi_writer");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("past_1_gb.avi");
    let file = std::io::BufWriter::new(std::fs::File::create(&path).unwrap());
    let (w, h) = (640u32, 480u32);
    let video = StreamConfig::video(
        [0; 4],
        25,
        1,
        &BitmapInfo { width: w as i32, height: -(h as i32), bit_count: 24, compression: [0; 4], size_image: w * h * 3, extra: Vec::new() },
    );
    let mut writer = Writer::new(file, MainConfig { micro_sec_per_frame: 40_000, width: w, height: h }, vec![video]).unwrap();
    let frames = 1400usize; // 1400 x 921 600 bytes = 1.29 GB
    for i in 0..frames {
        let frame: Vec<u8> = (0..(w * h * 3) as usize).map(|k| (k.wrapping_mul(7) + i) as u8).collect();
        writer.write_chunk(0, &frame, true).unwrap();
    }
    drop(writer.finish().unwrap());
    let bytes = std::fs::read(&path).unwrap();
    assert!(bytes.len() as u64 > 1 << 30);
    let avi = cfa4_avi::open(&bytes).unwrap();
    assert_eq!(avi.index, cfa4_avi::IndexSource::OpenDml);
    assert_eq!(avi.streams[0].chunks.len(), frames);
    let out = Command::new(&ffmpeg).args(["-v", "error", "-i"]).arg(&path).args(["-f", "null", "-"]).output().unwrap();
    assert!(out.status.success() && out.stderr.is_empty(), "ffmpeg: {}", String::from_utf8_lossy(&out.stderr));
    let _ = std::fs::remove_file(&path);
}
