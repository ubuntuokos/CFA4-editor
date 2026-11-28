use std::path::PathBuf;
use std::process::Command;

use super::*;
use cfa4_mpegts::{MuxCodec, Muxer};

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("cfa4-bluray-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn tool(name: &str) -> bool {
    Command::new(name).arg("--help").output().is_ok() || Command::new(name).arg("-version").output().is_ok()
}

fn spec(chapters: Vec<u64>) -> DiscSpec {
    DiscSpec {
        video: Video { codec: VideoCodec::H264, format: VideoFormat::P1080p, rate: FrameRate::F24, widescreen: true },
        audio: vec![Audio { codec: AudioCodec::Ac3, channels: 6, language: *b"eng" }],
        chapters,
    }
}

/// A BDAV clip of `frames` pictures at 24 fps (a keyframe every `gop`) and AC-3 frames, written by
/// the Blu-ray muxer with placeholder payloads.
fn clip(frames: usize, gop: usize) -> Vec<u8> {
    let mut m = Muxer::new_bluray(Vec::new(), &[MuxCodec::H264, MuxCodec::Ac3], 20_000_000).unwrap();
    assert_eq!(m.stream_pid(0), Some(0x1011));
    assert_eq!(m.stream_pid(1), Some(0x1100));
    for i in 0..frames {
        let key = i % gop == 0;
        let mut au = vec![0, 0, 0, 1, 0x09, 0xF0];
        au.resize(if key { 20_000 } else { 3_000 }, 0x55);
        m.write(0, &au, i as i64 * 3750, None, key).unwrap();
    }
    for k in 0..(frames * 3750 / 2880) {
        let mut f = vec![0x0B, 0x77];
        f.resize(1280, 0xAA);
        m.write(1, &f, k as i64 * 2880, None, true).unwrap();
    }
    m.finish().unwrap()
}

fn be32(b: &[u8], at: usize) -> usize {
    u32::from_be_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]) as usize
}

fn be16(b: &[u8], at: usize) -> usize {
    u16::from_be_bytes([b[at], b[at + 1]]) as usize
}

#[test]
fn the_clip_is_a_whole_number_of_aligned_units_and_scans() {
    let c = clip(120, 12);
    assert_eq!(c.len() % ALIGNED_UNIT, 0, "6144-byte aligned units");
    let scan = scan::scan(&mut c.as_slice(), VideoCodec::H264).unwrap();
    assert_eq!(scan.source_packets as usize * 192, c.len());
    assert_eq!((scan.pmt_pid, scan.pcr_pid, scan.video_pid), (0x0100, 0x1011, 0x1011));
    assert_eq!(scan.others, vec![(0x1100, 0x81)]);
    assert_eq!(scan.entries.len(), 10);
    assert!(scan.entries.windows(2).all(|w| w[0].0 < w[1].0 && w[0].1 < w[1].1));
    // 120 pictures of 3750 ticks; the muxer adds its 63000-tick delay
    assert_eq!(scan.first_pts, 63_000);
    assert_eq!(scan.last_pts, 63_000 + 119 * 3750);
}

#[test]
fn the_files_have_the_layout_libbluray_reads() {
    let c = clip(240, 12);
    let a = author(&mut c.as_slice(), &spec(vec![0, 8 * 90_000, 5 * 90_000, 10 * 90_000, 1_000 * 90_000])).unwrap();
    // index.bdmv
    assert_eq!(&a.index[..8], b"INDX0200");
    let idx = be32(&a.index, 8);
    assert_eq!(idx, 78);
    assert_eq!(be32(&a.index, 40), 34);
    assert_eq!(a.index[45], 0x62, "1080p at 24 fps");
    assert_eq!(be32(&a.index, idx) + idx + 4, a.index.len());
    assert_eq!(be16(&a.index, idx + 4 + 24), 1, "one title");
    // MovieObject.bdmv
    assert_eq!(&a.movie_object[..8], b"MOBJ0200");
    assert_eq!(be32(&a.movie_object, 40) + 44, a.movie_object.len());
    assert_eq!(&a.movie_object[44 + 4 + 2 + 4..][..4], &[0x22, 0x80, 0, 0]);
    // MPLS: the list and mark tables end exactly at the file's end
    let p = &a.playlist;
    assert_eq!(&p[..8], b"MPLS0200");
    let (list, mark) = (be32(p, 8), be32(p, 12));
    assert_eq!(list + 4 + be32(p, list), mark);
    assert_eq!(mark + 4 + be32(p, mark), p.len());
    assert_eq!(be16(p, list + 6), 1, "one play item");
    let item = list + 10;
    assert_eq!(&p[item + 2..item + 11], b"00000M2TS");
    let (in_time, out_time) = (be32(p, item + 2 + 9 + 3), be32(p, item + 2 + 9 + 7));
    assert_eq!(in_time, 63_000 / 2);
    assert_eq!(out_time, (63_000 + 239 * 3750 + 3750) / 2);
    // chapters at 0 (the start), 5 s and 8 s; 10 s is the clip's end and 1000 s beyond it
    assert_eq!(a.marks, 3);
    assert_eq!(be16(p, mark + 4), 3);
    let t = |k: usize| be32(p, mark + 6 + 14 * k + 4);
    assert_eq!((t(0), t(1), t(2)), (in_time, in_time + 225_000, in_time + 360_000));
    // CLPI
    let l = &a.clip_info;
    assert_eq!(&l[..8], b"HDMV0200");
    let (seq, prog, cpi) = (be32(l, 8), be32(l, 12), be32(l, 16));
    assert_eq!(40 + 4 + be32(l, 40), seq);
    assert_eq!(seq + 4 + be32(l, seq), prog);
    assert_eq!(prog + 4 + be32(l, prog), cpi);
    assert_eq!(cpi + 4 + be32(l, cpi), l.len());
    assert_eq!(be32(l, 40 + 4 + 2 + 2 + 4 + 4), a.scan.source_packets as usize);
    // the EP_map reads back as the scan's entry points
    let map = cpi + 4 + 2;
    assert_eq!((l[map + 1], be16(l, map + 2)), (1, 0x1011));
    let n_coarse = be16(l, map + 6) as usize;
    let n_fine = (be32(l, map + 6) & 0x3_FFFF) as usize;
    assert_eq!(l[map + 5] >> 2 & 0x0F, 5, "AVC");
    assert_eq!(n_fine, a.scan.entries.len());
    let block = map + be32(l, map + 10);
    let fine_at = block + be32(l, block);
    for (k, &(spn, pts)) in a.scan.entries.iter().enumerate() {
        let f = be32(l, fine_at + 4 * k);
        let (f_pts, f_spn) = (f >> 17 & 0x7FF, f & 0x1_FFFF);
        // the coarse row the fine row belongs to
        let c = (0..n_coarse).rev().find(|&c| (be32(l, block + 4 + 8 * c) >> 14) <= k).unwrap();
        let (c_pts, c_spn) = (be32(l, block + 4 + 8 * c) & 0x3FFF, be32(l, block + 8 + 8 * c));
        assert_eq!(((c_pts & !1) << 18) + (f_pts << 8), ((pts / 2) as usize) & !0xFF, "entry {k} PTS");
        assert_eq!((c_spn & !0x1_FFFF) + f_spn, spn as usize, "entry {k} SPN");
    }
    // id.bdmv
    assert_eq!(&a.id[..8], b"BDID0100");
}

#[test]
fn the_disc_folder_is_complete() {
    let d = dir("folder");
    std::fs::create_dir_all(d.join("BDMV/STREAM")).unwrap();
    std::fs::write(d.join("BDMV/STREAM/00000.m2ts"), clip(120, 12)).unwrap();
    let a = write_disc(&d, &spec(vec![2 * 90_000, 4 * 90_000])).unwrap();
    for f in [
        "BDMV/index.bdmv",
        "BDMV/MovieObject.bdmv",
        "BDMV/PLAYLIST/00000.mpls",
        "BDMV/CLIPINF/00000.clpi",
        "BDMV/BACKUP/index.bdmv",
        "BDMV/BACKUP/MovieObject.bdmv",
        "BDMV/BACKUP/PLAYLIST/00000.mpls",
        "BDMV/BACKUP/CLIPINF/00000.clpi",
        "CERTIFICATE/id.bdmv",
    ] {
        assert!(d.join(f).is_file(), "{f}");
    }
    assert!(d.join("BDMV/AUXDATA").is_dir());
    assert_eq!(std::fs::read(d.join("BDMV/BACKUP/CLIPINF/00000.clpi")).unwrap(), a.clip_info);
    // libbluray (when installed) finds one title of the clip's length
    if tool("bd_list_titles") {
        let out = Command::new("bd_list_titles").arg(&d).output().unwrap();
        let text = String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr);
        assert!(text.contains("Main title: 1"), "bd_list_titles: {text}");
        assert!(text.contains("duration: 00:00:05 chapters:   3 angles:  1 clips:   1"), "bd_list_titles: {text}");
        assert!(text.contains("V:1 A:1  PG:0  IG:0"), "bd_list_titles: {text}");
    }
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn bad_clips_and_specs_are_refused() {
    let c = clip(60, 12);
    // not a whole number of aligned units
    let short = &c[..c.len() - 192];
    assert!(matches!(author(&mut &short[..], &spec(vec![])), Err(Error::Clip(_))));
    // cut inside a source packet
    assert!(matches!(author(&mut &c[..c.len() - 5], &spec(vec![])), Err(Error::Clip(_))));
    // no sync byte
    let mut bad = c.clone();
    bad[4] = 0;
    assert!(matches!(author(&mut bad.as_slice(), &spec(vec![])), Err(Error::Clip(_))));
    // the clip has no MPEG-2 video
    let mut s = spec(vec![]);
    s.video.codec = VideoCodec::Mpeg2;
    assert!(matches!(author(&mut c.as_slice(), &s), Err(Error::Clip(_))));
    // two audio streams described, one in the clip
    let mut s = spec(vec![]);
    s.audio.push(s.audio[0]);
    assert!(matches!(author(&mut c.as_slice(), &s), Err(Error::Spec(_))));
    let mut s = spec(vec![]);
    s.audio[0].channels = 3;
    assert!(matches!(author(&mut c.as_slice(), &s), Err(Error::Spec(_))));
    // no keyframe flags
    let mut m = Muxer::new_bluray(Vec::new(), &[MuxCodec::H264], 10_000_000).unwrap();
    let mut au = vec![0, 0, 0, 1, 0x09, 0xF0];
    au.resize(2000, 1);
    for i in 0..4 {
        m.write(0, &au, i * 3750, None, false).unwrap();
    }
    let none = m.finish().unwrap();
    let mut s = spec(vec![]);
    s.audio.clear();
    assert!(matches!(author(&mut none.as_slice(), &s), Err(Error::Clip(_))));
}
