//! MP3 writing through the linked FFmpeg, checked by decoding the file with CFA4's own decoder.

#![cfg(feature = "ffmpeg")]

#[test]
fn a_tone_written_as_mp3_decodes_with_cfa4() {
    if !cfa4_ffmpeg::mp3::available() {
        eprintln!("skipped: this FFmpeg has no usable libmp3lame");
        return;
    }
    let path = std::env::temp_dir().join(format!("cfa4-mp3-{}.mp3", std::process::id()));
    let pcm: Vec<f32> = (0..48_000u32).flat_map(|i| [(i as f32 * 2.0 * std::f32::consts::PI * 440.0 / 48_000.0).sin() * 0.5; 2]).collect();
    cfa4_ffmpeg::mp3::write(&pcm, 2, 48_000, 192, &path).unwrap();
    let src = cfa4_media::open_path(&path, &cfa4_codecs::openers()).unwrap();
    let stream = src.info().audio_streams[0].clone();
    assert_eq!((stream.sample_rate, stream.channels), (48_000, 2));
    let audio = src.audio(0, 24_000, 48_000).unwrap();
    let left = &audio.channels[0][4_000..20_000];
    let rms = (left.iter().map(|v| v * v).sum::<f32>() / left.len() as f32).sqrt();
    assert!((rms - 0.354).abs() < 0.03, "rms {rms}");
    assert!(cfa4_ffmpeg::mp3::write(&pcm, 6, 48_000, 192, &path).is_err());
    let _ = std::fs::remove_file(&path);
}
