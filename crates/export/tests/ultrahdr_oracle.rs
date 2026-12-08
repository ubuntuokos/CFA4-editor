//! "JPEG + gain map (Ultra HDR)" stills read back by FFmpeg (an external test oracle, F2g-2): its
//! `jpeg_mpf` demuxer must find our two pictures byte for byte, group them as a gain map, decode both,
//! and report the gain map parameters we wrote.

use std::process::Command;

use cfa4_export::still::{StillFormat, encode};
use cfa4_media::still::gainmap::{iso, jpeg};
use cfa4_render::Image;

fn frame(w: usize, h: usize, peak: f32) -> Image {
    let mut px = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        for x in 0..w {
            let v = peak * (x as f32 / (w - 1) as f32).powi(2);
            px.extend([v, v * (0.3 + 0.7 * y as f32 / h as f32), v * 0.4, 1.0]);
        }
    }
    Image { w, h, px }
}

#[test]
fn ffmpeg_reads_our_ultra_hdr_stills() {
    let ff = cfa4_testkit::require_ffmpeg!();
    let fp = cfa4_testkit::require_ffprobe!();
    if !cfa4_testkit::ffmpeg_supports_format(&ff, "jpeg_mpf") {
        cfa4_testkit::skip("ultrahdr_oracle", "ffmpeg has no jpeg_mpf demuxer (the release pinned in packaging/ffmpeg-version.env has it)");
        return;
    }
    let (w, h) = (128, 48);
    let bytes = encode(&frame(w, h, 5.0), StillFormat::UltraHdr, 8).unwrap();
    let path = cfa4_testkit::fixtures_dir("export/ultrahdr").join("ours.jpg");
    std::fs::write(&path, &bytes).unwrap();

    // the two pictures, as FFmpeg's demuxer splits them
    let s = jpeg::segments(&bytes);
    let (base_at, mpf) = s.mpf.expect("an MPF segment");
    let entries = jpeg::mp_entries(base_at, mpf, bytes.len()).unwrap();
    assert_eq!(entries.len(), 2);
    for (k, e) in entries.iter().enumerate() {
        let o = Command::new(&ff).args(["-v", "error", "-i"]).arg(&path).args(["-map", &format!("0:{k}"), "-c", "copy", "-f", "mjpeg", "-"]).output().unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        assert_eq!(&bytes[e.offset..e.offset + e.size], &o.stdout[..], "picture {k}");
        let o = Command::new(&ff)
            .args(["-v", "error", "-i"])
            .arg(&path)
            .args(["-map", &format!("0:{k}"), "-frames:v", "1", "-f", "rawvideo", "-pix_fmt", "rgb24", "-"])
            .output()
            .unwrap();
        assert!(o.status.success() && o.stdout.len() == w * h * 3, "FFmpeg decodes picture {k}: {}", String::from_utf8_lossy(&o.stderr));
    }

    // a gain map group, with the parameters we wrote
    let o = Command::new(&fp).args(["-v", "error", "-show_stream_groups", "-show_frames", "-of", "json"]).arg(&path).output().unwrap();
    assert!(o.status.success());
    let text = String::from_utf8_lossy(&o.stdout);
    assert!(text.contains("Gain Map"), "no gain map stream group: {text}");
    let values = |key: &str| -> Vec<f64> {
        text.match_indices(&format!("\"{key}\": "))
            .map(|(i, m)| {
                let v = text[i + m.len()..].trim_start_matches('"');
                let v = &v[..v.find(['"', ',', '\n']).unwrap()];
                match v.split_once('/') {
                    Some((n, d)) => n.parse::<f64>().unwrap() / d.parse::<f64>().unwrap(),
                    None => v.parse().unwrap(),
                }
            })
            .collect()
    };
    let map_pic = &bytes[entries[1].offset..entries[1].offset + entries[1].size];
    let Ok(iso::Block::Params(ours)) = iso::parse(jpeg::segments(map_pic).iso.unwrap()) else { panic!("our ISO block") };
    assert!((values("alternate_hdr_headroom")[0] - f64::from(ours.alternate_headroom)).abs() < 1e-6);
    assert!((ours.alternate_headroom - 5f32.log2()).abs() < 0.01, "{ours:?}");
    let (mins, maxs) = (values("gain_map_min"), values("gain_map_max"));
    assert_eq!(mins.len(), 3, "three channels: {text}");
    for (c, ch) in ours.channels.iter().enumerate() {
        assert!((mins[c] - f64::from(ch.min)).abs() < 1e-6 && (maxs[c] - f64::from(ch.max)).abs() < 1e-6, "channel {c}: {text}");
    }
}
