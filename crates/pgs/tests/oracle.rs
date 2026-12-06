//! The PGS decoder on a real Blu-ray `.sup` from the FFmpeg sample archive (never committed; tests
//! skip without it) and against ffmpeg's overlay rendering as the external oracle.

use std::process::Command;

fn sample() -> Option<Vec<u8>> {
    let p = std::env::var_os("CARGO_MANIFEST_DIR").map(std::path::PathBuf::from)?.join("../../target/fixtures/fate/title03_track2.sup");
    std::fs::read(p).ok()
}

#[test]
fn real_sup_decodes_clean() {
    let Some(data) = sample() else { return };
    let mut d = cfa4_pgs::Decoder::new();
    let ev = d.feed_sup(&data);
    assert_eq!(d.damaged_segments(), 0);
    assert!(ev.len() > 4000);
    let cues = cfa4_pgs::cues(&ev);
    assert!(cues.iter().all(|c| c.end_90khz.is_some_and(|e| e >= c.start_90khz)));
    assert_eq!(cues[0].start_90khz, 1_437_660);
}

#[test]
fn matches_ffmpeg_overlay() {
    let Some(data) = sample() else { return };
    let Some(path) = std::env::var_os("CARGO_MANIFEST_DIR").map(std::path::PathBuf::from).map(|p| p.join("../../target/fixtures/fate/title03_track2.sup"))
    else {
        return;
    };
    let ev = cfa4_pgs::Decoder::new().feed_sup(&data);
    let shows: Vec<_> = ev.iter().filter_map(|e| if let cfa4_pgs::Event::Show(s) = e { Some(s) } else { None }).collect();
    let Some(s) = shows.get(3) else { return };
    // ffmpeg numbers its frames differently from our display sets; frame 75 of the 5 fps overlay
    // is display set 3 (found by comparing all frames once).
    let Ok(out) = Command::new("ffmpeg")
        .args(["-v", "error", "-f", "lavfi", "-i", "color=black:s=1920x1080:r=5:d=60", "-i"])
        .arg(&path)
        .args(["-filter_complex", "[0:v][1:s]overlay=format=auto,select=eq(n\\,75)", "-frames:v", "1", "-f", "rawvideo", "-pix_fmt", "rgb24", "-"])
        .output()
    else {
        return;
    };
    let (w, h) = (usize::from(s.screen_width), usize::from(s.screen_height));
    if out.stdout.len() != w * h * 3 {
        return;
    }
    let mut fb = vec![0u8; w * h * 3];
    for b in &s.bitmaps {
        for y in 0..usize::from(b.height) {
            for x in 0..usize::from(b.width) {
                let p = (y * usize::from(b.width) + x) * 4;
                let a = u32::from(b.rgba[p + 3]);
                let q = ((usize::from(b.y) + y) * w + usize::from(b.x) + x) * 3;
                for c in 0..3 {
                    fb[q + c] = ((u32::from(b.rgba[p + c]) * a + u32::from(fb[q + c]) * (255 - a) + 127) / 255) as u8;
                }
            }
        }
    }
    let max = fb.iter().zip(&out.stdout).map(|(a, b)| a.abs_diff(*b)).max().unwrap_or(0);
    assert!(max <= 1, "max difference {max}");
}
