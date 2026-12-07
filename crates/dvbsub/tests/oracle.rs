//! The DVB subtitle decoder against ffmpeg (the external oracle) on FATE samples: ffmpeg's
//! `sub2video` canvas for every subtitle event is compared with our rectangles drawn on a
//! transparent canvas. Samples live in `target/fixtures/fate/` (never committed; tests skip
//! without them or without ffmpeg).

use std::path::{Path, PathBuf};
use std::process::Command;

fn fate(name: &str) -> Option<PathBuf> {
    let p = cfa4_testkit::fixtures::fixtures_root().join("fate").join(name);
    p.exists().then_some(p)
}

fn ffmpeg() -> Option<PathBuf> {
    Command::new("ffmpeg").arg("-version").output().ok().filter(|o| o.status.success()).map(|_| PathBuf::from("ffmpeg"))
}

fn ffmpeg_canvases(ff: &Path, file: &Path, pid: u16, w: usize, h: usize) -> Vec<Vec<u8>> {
    let out = Command::new(ff)
        .args(["-v", "error", "-canvas_size", &format!("{w}x{h}"), "-i"])
        .arg(file)
        .args(["-filter_complex", &format!("[0:#{pid}]format=rgba[o]"), "-map", "[o]", "-f", "rawvideo", "-pix_fmt", "rgba", "-fps_mode", "passthrough", "-"])
        .output()
        .expect("run ffmpeg");
    out.stdout.chunks_exact(w * h * 4).map(<[u8]>::to_vec).collect()
}

fn canvas(s: &cfa4_dvbsub::Subtitle, w: usize, h: usize) -> Vec<u8> {
    let mut c = vec![0u8; w * h * 4];
    for r in &s.rects {
        for y in 0..r.h as usize {
            for x in 0..r.w as usize {
                let (cx, cy) = (r.x as usize + x, r.y as usize + y);
                if cx < w && cy < h {
                    let a = (y * r.w as usize + x) * 4;
                    c[(cy * w + cx) * 4..][..4].copy_from_slice(&r.rgba[a..a + 4]);
                }
            }
        }
    }
    c
}

/// Frames are equal where both are visible; invisible pixels may carry any colour.
fn same(a: &[u8], b: &[u8]) -> (usize, usize) {
    let mut bad = 0;
    let mut seen = 0;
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

/// The PES payloads of one PID of a transport stream (188-byte packets, found by their sync bytes).
fn pes_payloads(data: &[u8], pid: u16) -> Vec<Vec<u8>> {
    // 188-byte packets, or 192 with a 4-byte time stamp in front (Topfield, BDAV)
    let (size, lead, start) = [(188usize, 0usize), (192, 4)]
        .into_iter()
        .find_map(|(size, lead)| (0..65536).find(|&s| (0..5).all(|k| data.get(s + lead + k * size) == Some(&0x47))).map(|s| (size, lead, s)))
        .expect("sync");
    let mut out: Vec<Vec<u8>> = Vec::new();
    let mut cur: Option<Vec<u8>> = None;
    let finish = |cur: &mut Option<Vec<u8>>, out: &mut Vec<Vec<u8>>| {
        if let Some(p) = cur.take()
            && p.len() > 9
            && p[..3] == [0, 0, 1]
            && let Some(body) = p.get(9 + usize::from(p[8])..)
        {
            out.push(body.to_vec());
        }
    };
    for pkt in data[start..].chunks_exact(size).map(|c| &c[lead..]) {
        if pkt.len() < 188 || pkt[0] != 0x47 || (u16::from(pkt[1] & 0x1F) << 8 | u16::from(pkt[2])) != pid {
            continue;
        }
        let pusi = pkt[1] & 0x40 != 0;
        let mut at = 4;
        if pkt[3] & 0x20 != 0 {
            at += 1 + usize::from(pkt[4]);
        }
        if pkt[3] & 0x10 == 0 || at > 188 {
            continue;
        }
        if pusi {
            finish(&mut cur, &mut out);
            cur = Some(Vec::new());
        }
        if let Some(c) = cur.as_mut() {
            c.extend_from_slice(&pkt[at..]);
        }
    }
    finish(&mut cur, &mut out);
    out
}

fn run(name: &str, pid: u16) {
    let (Some(ff), Some(file)) = (ffmpeg(), fate(name)) else {
        eprintln!("skipped: ffmpeg or {name} missing");
        return;
    };
    let data = std::fs::read(&file).expect("read");
    let packets = pes_payloads(&data, pid);
    eprintln!("{} PES packets on PID {pid:#x}", packets.len());
    let mut dec = cfa4_dvbsub::Decoder::accept_all();
    let mut ours = Vec::new();
    for unit in &packets {
        if let Ok(Some(s)) = dec.decode(unit) {
            ours.push(s);
        }
    }
    let theirs = ffmpeg_canvases(&ff, &file, pid, 720, 576);
    eprintln!("{name}: {} subtitles from us, {} canvases from ffmpeg", ours.len(), theirs.len());
    assert!(!ours.is_empty());
    // ffmpeg repeats canvases (sub2video refresh) and adds its own erase frames, so each of our
    // subtitles must equal at least one of ffmpeg's canvases
    let mut visible = 0;
    for (k, sub) in ours.iter().enumerate() {
        let c = canvas(sub, 720, 576);
        let found = theirs.iter().map(|t| same(&c, t)).find(|&(bad, _)| bad == 0);
        eprintln!("subtitle {k}: {} rects, {:?}", sub.rects.len(), found);
        let (_, seen) = found.expect("no ffmpeg canvas equals our subtitle");
        visible += seen;
    }
    assert!(visible > 0, "nothing visible in the sample");
}

#[test]
fn topfield_matches_ffmpeg() {
    run("mpegts+mpeg2video+mp2+dvbsub+topfield.rec", 0x259);
}

/// The same stream remuxed to Matroska (`S_DVBSUB`, ffmpeg `-c copy`) decodes to the same subtitles
/// as the transport stream's PES packets.
#[test]
fn matroska_dvbsub_equals_transport_stream() {
    let name = "mpegts+mpeg2video+mp2+dvbsub+topfield.rec";
    let (Some(ff), Some(file)) = (ffmpeg(), fate(name)) else {
        eprintln!("skipped: ffmpeg or {name} missing");
        return;
    };
    let mkv = std::env::temp_dir().join(format!("cfa4-dvbsub-{}.mkv", std::process::id()));
    let ok = Command::new(&ff)
        .args(["-v", "error", "-y", "-i"])
        .arg(&file)
        .args(["-map", "0:#0x259", "-c", "copy"])
        .arg(&mkv)
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if !ok {
        eprintln!("skipped: remux failed");
        return;
    }
    let bytes = std::fs::read(&mkv).expect("read mkv");
    let _ = std::fs::remove_file(&mkv);
    let mut d = cfa4_matroska::Demuxer::from_slice(&bytes).expect("open");
    let t = d.tracks().iter().position(|t| matches!(t.codec, cfa4_matroska::Codec::DvbSub { .. })).expect("S_DVBSUB track");
    let cfa4_matroska::Codec::DvbSub { private } = d.tracks()[t].codec.clone() else { return };
    let mut dec = cfa4_dvbsub::Decoder::new(&private);
    let mut from_mkv = Vec::new();
    while let Some(p) = d.next_packet().expect("packet") {
        if p.track == t
            && let Ok(Some(s)) = dec.decode(&p.data)
        {
            from_mkv.push(s);
        }
    }
    let data = std::fs::read(fate(name).expect("sample")).expect("read");
    let mut dec = cfa4_dvbsub::Decoder::accept_all();
    let from_ts: Vec<_> = pes_payloads(&data, 0x259).iter().filter_map(|u| dec.decode(u).ok().flatten()).collect();
    assert!(!from_ts.is_empty());
    assert_eq!(from_mkv, from_ts);
}
