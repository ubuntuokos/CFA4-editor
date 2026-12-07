//! The VobSub decoder against ffmpeg (the external oracle) on a FATE sample (a Matroska file with
//! `S_VOBSUB`): ffmpeg's `sub2video` canvases are compared with our sub-pictures drawn on a
//! transparent canvas. The sample lives in `target/fixtures/fate/` (never committed; the test
//! skips without it or without ffmpeg).

use std::path::{Path, PathBuf};
use std::process::Command;

fn fate(name: &str) -> Option<PathBuf> {
    let p = cfa4_testkit::fixtures::fixtures_root().join("fate").join(name);
    p.exists().then_some(p)
}

fn ffmpeg_canvases(file: &Path, w: usize, h: usize) -> Option<Vec<Vec<u8>>> {
    let out = Command::new("ffmpeg")
        .args(["-v", "error", "-canvas_size", &format!("{w}x{h}"), "-i"])
        .arg(file)
        .args(["-filter_complex", "[0:s:0]format=rgba[o]", "-map", "[o]", "-f", "rawvideo", "-pix_fmt", "rgba", "-fps_mode", "passthrough", "-"])
        .output()
        .ok()?;
    Some(out.stdout.chunks_exact(w * h * 4).map(<[u8]>::to_vec).collect())
}

fn same(a: &[u8], b: &[u8]) -> (usize, usize) {
    let (mut bad, mut seen) = (0, 0);
    for (p, q) in a.chunks_exact(4).zip(b.chunks_exact(4)) {
        if p[3] == 0 && q[3] == 0 {
            continue;
        }
        seen += 1;
        if p.iter().zip(q).any(|(x, y)| x.abs_diff(*y) > 1) {
            bad += 1;
        }
    }
    (bad, seen)
}

#[test]
fn matroska_vobsub_matches_ffmpeg() {
    let name = "matroska+h264+mp3+dvdsub+reddwarf-vobsub.mkv";
    let Some(file) = fate(name) else {
        eprintln!("skipped: {name} missing");
        return;
    };
    let Some(theirs) = ffmpeg_canvases(&file, 720, 576) else {
        eprintln!("skipped: no ffmpeg");
        return;
    };
    let bytes = std::fs::read(&file).expect("read");
    let mut d = cfa4_matroska::Demuxer::from_slice(&bytes).expect("open");
    let track = d.tracks().iter().position(|t| matches!(t.codec, cfa4_matroska::Codec::VobSub { .. })).expect("S_VOBSUB track");
    let cfa4_matroska::Codec::VobSub { idx } = d.tracks()[track].codec.clone() else { return };
    let idx = cfa4_vobsub::Idx::parse(&idx);
    assert_eq!(idx.size, Some((720, 576)));
    assert!(idx.has_palette);
    let compressed = d.tracks()[track].encodings.iter().any(|e| matches!(e, cfa4_matroska::ContentEncoding::Compression { algo: 0, .. }));
    assert!(compressed, "this sample is zlib-compressed");
    let mut ours = Vec::new();
    while let Some(p) = d.next_packet().expect("packet") {
        if p.track == track {
            let unit = cfa4_vobsub::inflate_block(&p.data).expect("inflate");
            let pic = cfa4_vobsub::decode_spu(&unit).expect("decode");
            let rgba = pic.to_rgba(&idx.palette);
            let mut c = vec![0u8; 720 * 576 * 4];
            for y in 0..pic.h as usize {
                for x in 0..pic.w as usize {
                    let (cx, cy) = (pic.x as usize + x, pic.y as usize + y);
                    if cx < 720 && cy < 576 {
                        c[(cy * 720 + cx) * 4..][..4].copy_from_slice(&rgba[(y * pic.w as usize + x) * 4..][..4]);
                    }
                }
            }
            ours.push(c);
        }
    }
    assert!(ours.len() > 3, "{} sub-pictures", ours.len());
    let mut visible = 0;
    for (k, c) in ours.iter().enumerate() {
        let found = theirs.iter().map(|t| same(c, t)).find(|&(bad, _)| bad == 0);
        eprintln!("sub-picture {k}: {found:?}");
        visible += found.expect("no ffmpeg canvas equals our sub-picture").1;
    }
    assert!(visible > 0);
}
