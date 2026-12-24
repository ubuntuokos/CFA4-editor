use super::*;
use cfa4_mpegts::{MuxCodec, Muxer};

fn be32(b: &[u8], at: usize) -> u32 {
    u32::from_be_bytes(b[at..at + 4].try_into().unwrap())
}
fn be16(b: &[u8], at: usize) -> u16 {
    u16::from_be_bytes(b[at..at + 2].try_into().unwrap())
}

fn mpeg2_frame(coding_type: u8, tref: u16, filler: usize) -> Vec<u8> {
    let mut v = Vec::new();
    if coding_type == 1 {
        v.extend([0, 0, 1, 0xB3, 0x14, 0x00, 0xF0, 0x13, 0xFF, 0xFF, 0xE0, 0x18]);
        v.extend([0, 0, 1, 0xB8, 0, 8, 0, 0x40]);
    }
    v.extend([0, 0, 1, 0x00, (tref >> 2) as u8, ((tref & 3) << 6) as u8 | coding_type << 3, 0xFF, 0xF8]);
    v.extend([0, 0, 1, 0xB5, 0x8F, 0xFF, 0xF3, 0x80, 0x80]);
    v.extend([0, 0, 1, 0x01]);
    v.extend((0..filler).map(|i| (i % 200) as u8 | 0x10));
    v
}

fn ac3_frame(k: u8) -> Vec<u8> {
    let mut v = vec![0x0B, 0x77, 0, 0, 30, 0x40];
    v.extend(std::iter::repeat_n(k, 1792 - 6));
    v
}

fn spec() -> BdSpec {
    BdSpec {
        video: VideoSpec { coding: VideoCoding::Mpeg2, format: VideoFormat::I1080, rate: FrameRate::F25, aspect: Aspect::W16x9 },
        audio: vec![AudioSpec { layout: AudioLayout::Stereo, rate: SampleRate::Hz48, language: *b"eng" }],
        subtitles: vec![],
        chapters: vec![0, 90_000, 200_000, 900_000_000],
    }
}

/// `n` 25 fps pictures (an I picture every 5) and AC-3 frames (32 ms) alongside.
fn clip(n: u16) -> Vec<u8> {
    let mut m = Muxer::new_bd(Vec::new(), &[MuxCodec::Mpeg2Video, MuxCodec::Ac3], 20_000_000).unwrap();
    let mut a = 0i64;
    for k in 0..n {
        m.write(0, &mpeg2_frame(if k % 5 == 0 { 1 } else { 2 }, k % 5, 600 + 997 * usize::from(k % 7)), i64::from(k) * 3600, None, k % 5 == 0).unwrap();
        while a * 2880 < (i64::from(k) + 1) * 3600 {
            m.write(1, &ac3_frame(a as u8), a * 2880, None, true).unwrap();
            a += 1;
        }
    }
    m.finish().unwrap()
}

#[test]
fn the_bd_mux_has_bd_pids_and_whole_aligned_units() {
    let d = clip(40);
    assert_eq!(d.len() % ALIGNED_UNIT, 0);
    let mut pids = std::collections::BTreeSet::new();
    for sp in d.chunks_exact(SOURCE_PACKET) {
        assert_eq!(sp[4], 0x47);
        pids.insert(u16::from(sp[5] & 0x1F) << 8 | u16::from(sp[6]));
    }
    assert!(pids.contains(&0) && pids.contains(&PMT_PID) && pids.contains(&VIDEO_PID) && pids.contains(&AUDIO_PID), "{pids:x?}");
    assert!(pids.iter().all(|p| [0, PMT_PID, VIDEO_PID, AUDIO_PID, 0x1FFF].contains(p)), "{pids:x?}");
    // the PMT registers HDMV
    assert!(d.windows(6).any(|w| w == [0x05, 4, b'H', b'D', b'M', b'V']));
    assert!(Muxer::new_bd(Vec::new(), &[MuxCodec::Mpeg2Video], 49_000_000).is_err());
    assert!(Muxer::new_bd(Vec::new(), &[MuxCodec::Ac3], 20_000_000).is_err());
    // presentation graphics belong to a Blu-ray clip: a program stream refuses them
    assert!(Muxer::new(Vec::new(), cfa4_mpegts::MuxFormat::Ps, &[MuxCodec::Mpeg2Video, MuxCodec::BdPresentationGraphics], 10_000_000).is_err());
}

/// Decode an EP map the way a reader does: (pts with the low 9 bits dropped, source packet).
fn read_ep_map(b: &[u8], at: usize) -> Vec<(u64, u32)> {
    let ep = at + 4 + 2; // after the CPI length and type
    assert_eq!(b[ep + 1], 1, "one stream PID");
    let word = u64::from_be_bytes([0, 0, b[ep + 4], b[ep + 5], b[ep + 6], b[ep + 7], b[ep + 8], b[ep + 9]]);
    assert_eq!(word >> 34 & 0xF, 1, "video");
    let n_coarse = (word >> 18 & 0xFFFF) as usize;
    let n_fine = (word & 0x3FFFF) as usize;
    let map = ep + usize::try_from(be32(b, ep + 10)).unwrap();
    let fine_at = map + usize::try_from(be32(b, map)).unwrap();
    let coarse: Vec<(usize, u64, u32)> = (0..n_coarse)
        .map(|i| {
            let w = be32(b, map + 4 + 8 * i);
            ((w >> 14) as usize, u64::from(w & 0x3FFF), be32(b, map + 8 + 8 * i))
        })
        .collect();
    (0..n_fine)
        .map(|j| {
            let c = coarse.iter().rev().find(|c| c.0 <= j).unwrap();
            let w = be32(b, fine_at + 4 * j);
            let pts = c.1 << 19 | u64::from(w >> 17 & 0x7FF) << 9;
            let spn = (c.2 & !0x1FFFF) | (w & 0x1FFFF);
            (pts, spn)
        })
        .collect()
}

#[test]
fn clipinfo_describes_the_clip_and_its_entry_points() {
    let d = clip(60);
    let s = spec();
    let a = author(&d, &s).unwrap();
    let c = &a.clipinfo;
    assert_eq!(&c[..8], b"HDMV0200");
    let (seq, prog, cpi, mark, ext) = (be32(c, 8) as usize, be32(c, 12) as usize, be32(c, 16) as usize, be32(c, 20) as usize, be32(c, 24));
    assert_eq!(ext, 0);
    // ClipInfo
    assert_eq!(be32(c, 40) as usize + 44, seq);
    assert_eq!((c[46], c[47]), (1, 1));
    let rate = be32(c, 52);
    assert!((1..=6_000_000).contains(&rate), "{rate}");
    assert_eq!(be32(c, 56) as usize * SOURCE_PACKET, d.len());
    assert_eq!(&c[63..67], b"HDMV");
    // SequenceInfo: one ATC and one STC sequence with the clip's times in 45 kHz
    assert_eq!(c[seq + 5], 1);
    assert_eq!(be32(c, seq + 6), 0);
    assert_eq!(c[seq + 10], 1);
    assert_eq!(be16(c, seq + 12), VIDEO_PID);
    assert_eq!(i64::from(be32(c, seq + 18)), a.start_pts >> 1);
    assert_eq!(i64::from(be32(c, seq + 22)), a.end_pts >> 1);
    assert_eq!(a.start_pts, Muxer::<Vec<u8>>::DELAY);
    assert_eq!(a.end_pts, Muxer::<Vec<u8>>::DELAY + 60 * 3600);
    // ProgramInfo: PMT PID, the video and the audio stream
    assert_eq!(c[prog + 5], 1);
    assert_eq!(be16(c, prog + 10), PMT_PID);
    assert_eq!(c[prog + 12], 2);
    let v = prog + 14;
    assert_eq!(be16(c, v), VIDEO_PID);
    assert_eq!((c[v + 2], c[v + 3], c[v + 4], c[v + 5]), (21, 0x02, 0x43, 0x30));
    let au = v + 2 + 1 + 21;
    assert_eq!(be16(c, au), AUDIO_PID);
    assert_eq!((c[au + 3], c[au + 4]), (0x81, 0x31));
    assert_eq!(&c[au + 5..au + 8], b"eng");
    assert_eq!(be32(c, prog) as usize + prog + 4, cpi);
    // entry points: one per I picture, each at a source packet that starts a video PES with the
    // random access indicator, at the PTS (to 9 bits)
    let eps = read_ep_map(c, cpi);
    assert_eq!(eps.len(), 12);
    assert_eq!(a.entry_points, 12);
    for (k, &(pts, spn)) in eps.iter().enumerate() {
        let sp = &d[spn as usize * SOURCE_PACKET..][..SOURCE_PACKET];
        assert_eq!(u16::from(sp[5] & 0x1F) << 8 | u16::from(sp[6]), VIDEO_PID);
        assert!(sp[5] & 0x40 != 0 && sp[7] & 0x20 != 0 && sp[9] & 0x40 != 0, "packet {spn}");
        let want = Muxer::<Vec<u8>>::DELAY as u64 + k as u64 * 5 * 3600;
        assert_eq!(pts, want & !0x1FF, "entry {k}");
    }
    assert_eq!(mark + 4, c.len());
    assert_eq!(be32(c, mark), 0);
}

#[test]
fn the_entry_point_map_splits_into_coarse_and_fine_entries() {
    // spans several coarse groups by PTS (2^19 ticks) and by packet number (2^17)
    let eps: Vec<(u64, u32)> = (0..40u64).map(|k| (1_000 + k * 400_000, (k * 70_000) as u32)).collect();
    let mut w = bits::W::default();
    w.u32(0);
    w.u16(1);
    clpi_ep_map(&mut w, &eps);
    let got = read_ep_map(&w.0, 0);
    assert_eq!(got.len(), eps.len());
    for (g, e) in got.iter().zip(&eps) {
        assert_eq!(g.0, e.0 & !0x1FF);
        assert_eq!(g.1, e.1);
    }
}

fn clpi_ep_map(w: &mut bits::W, eps: &[(u64, u32)]) {
    clpi::ep_map_for_test(w, eps).unwrap();
}

#[test]
fn index_and_movie_object_start_the_playlist() {
    let a = author(&clip(20), &spec()).unwrap();
    let i = &a.index;
    assert_eq!(&i[..8], b"INDX0200");
    assert_eq!(be32(i, 8), 78);
    assert_eq!(be32(i, 12), 0);
    assert_eq!(be32(i, 40), 34);
    assert_eq!(i[45], 0x43, "1080i, 25 Hz");
    let ix = be32(i, 8) as usize;
    assert_eq!(be32(i, ix) as usize + ix + 4, i.len());
    // first playback → object 0, top menu → none, one title → object 0
    assert_eq!((i[ix + 4], be16(i, ix + 10)), (0x40, 0));
    assert_eq!((i[ix + 16], be16(i, ix + 22)), (0x40, 0xFFFF));
    assert_eq!(be16(i, ix + 28), 1);
    assert_eq!((i[ix + 30], be16(i, ix + 36)), (0x40, 0));
    assert_eq!(ix + 4 + 12 + 12 + 2 + 12, i.len());
    let m = &a.movie_object;
    assert_eq!(&m[..8], b"MOBJ0200");
    assert_eq!(be32(m, 8), 0);
    assert_eq!(be32(m, 40) as usize + 44, m.len());
    assert_eq!(be16(m, 48), 1);
    assert_eq!(be16(m, 52), 1);
    assert_eq!(&m[54..58], [0x22, 0x80, 0, 0]);
    assert_eq!(&m[58..66], [0; 8]);
}

#[test]
fn the_playlist_has_one_item_and_the_chapter_marks() {
    let d = clip(100);
    let a = author(&d, &spec()).unwrap();
    let p = &a.playlist;
    assert_eq!(&p[..8], b"MPLS0200");
    let (pl, marks, ext) = (be32(p, 8) as usize, be32(p, 12) as usize, be32(p, 16));
    assert_eq!((pl, ext), (58, 0));
    assert_eq!(be32(p, 40) + 44, 58);
    assert_eq!(p[45], 1, "sequential playback");
    assert_eq!(be32(p, pl) as usize + pl + 4, marks);
    assert_eq!((be16(p, pl + 6), be16(p, pl + 8)), (1, 0));
    let it = pl + 10;
    assert_eq!(&p[it + 2..it + 11], b"00000M2TS");
    assert_eq!(be16(p, it + 11), 1, "connection condition");
    assert_eq!(p[it + 13], 0, "STC id");
    assert_eq!(i64::from(be32(p, it + 14)), a.start_pts >> 1);
    assert_eq!(i64::from(be32(p, it + 18)), a.end_pts >> 1);
    let stn = it + 34;
    assert_eq!(be16(p, it) as usize + it + 2, stn + 2 + be16(p, stn) as usize);
    assert_eq!(&p[stn + 4..stn + 11], [1, 1, 0, 0, 0, 0, 0]);
    assert_eq!((p[stn + 16], p[stn + 17], be16(p, stn + 18)), (9, 1, VIDEO_PID));
    assert_eq!((p[stn + 26], p[stn + 27], p[stn + 28]), (5, 0x02, 0x43));
    assert_eq!((p[stn + 32], p[stn + 33], be16(p, stn + 34)), (9, 1, AUDIO_PID));
    assert_eq!((p[stn + 42], p[stn + 43], p[stn + 44]), (5, 0x81, 0x31));
    assert_eq!(&p[stn + 45..stn + 48], b"eng");
    // marks: the start, 1 s and 2.22 s in; the offset past the end and the repeated 0 are dropped
    assert_eq!(be32(p, marks) as usize + marks + 4, p.len());
    assert_eq!(be16(p, marks + 4), 3);
    assert_eq!(a.chapters, 3);
    for (k, off) in [0i64, 90_000, 200_000].iter().enumerate() {
        let m = marks + 6 + 14 * k;
        assert_eq!((p[m + 1], be16(p, m + 2)), (1, 0));
        assert_eq!(i64::from(be32(p, m + 4)), (a.start_pts + off) >> 1);
        assert_eq!(be16(p, m + 8), 0xFFFF);
    }
}

#[test]
fn a_clip_that_is_not_a_bd_clip_is_rejected() {
    let d = clip(20);
    assert!(matches!(author(&d[..d.len() - SOURCE_PACKET], &spec()), Err(Error::Clip(_))));
    assert!(matches!(author(&[], &spec()), Err(Error::Clip(_))));
    let mut two = spec();
    two.audio.push(two.audio[0]);
    assert!(matches!(author(&d, &two), Err(Error::Spec(_))));
    let mut none = spec();
    none.audio.clear();
    assert!(matches!(author(&d, &none), Err(Error::Spec(_))));
    // a clip of null packets
    let mut nulls = Vec::new();
    for _ in 0..32 {
        nulls.extend([0, 0, 0, 0, 0x47, 0x1F, 0xFF, 0x10]);
        nulls.resize(nulls.len() + 184, 0xFF);
    }
    assert!(matches!(author(&nulls, &spec()), Err(Error::Clip(_))));
    let mut junk = d.clone();
    junk[SOURCE_PACKET + 4] = 0;
    assert!(matches!(author(&junk, &spec()), Err(Error::Clip(_))));
}

#[test]
fn write_disc_makes_the_bdmv_tree_with_backups() {
    let dir = std::env::temp_dir().join(format!("cfa4-bluray-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let d = clip(30);
    let a = write_disc(&dir, &d, &spec()).unwrap();
    let b = dir.join("BDMV");
    assert_eq!(std::fs::read(b.join("STREAM/00000.m2ts")).unwrap(), d);
    for (rel, data) in
        [("index.bdmv", &a.index), ("MovieObject.bdmv", &a.movie_object), ("PLAYLIST/00000.mpls", &a.playlist), ("CLIPINF/00000.clpi", &a.clipinfo)]
    {
        assert_eq!(&std::fs::read(b.join(rel)).unwrap(), data, "{rel}");
        assert_eq!(&std::fs::read(b.join("BACKUP").join(rel)).unwrap(), data, "backup {rel}");
    }
    // the file variant moves the clip and writes the same tables
    let dir2 = dir.with_extension("file");
    let _ = std::fs::remove_dir_all(&dir2);
    std::fs::create_dir_all(&dir2).unwrap();
    let staged = dir2.join("stage.m2ts");
    std::fs::write(&staged, &d).unwrap();
    let a2 = write_disc_file(&dir2, &staged, &spec()).unwrap();
    assert_eq!(a2, a);
    assert!(!staged.exists());
    assert_eq!(std::fs::read(dir2.join("BDMV/STREAM/00000.m2ts")).unwrap(), d);
    assert_eq!(std::fs::read(dir2.join("BDMV/BACKUP/CLIPINF/00000.clpi")).unwrap(), a.clipinfo);
    let _ = std::fs::remove_dir_all(&dir2);
    assert!(b.join("AUXDATA").is_dir() && dir.join("CERTIFICATE/BACKUP").is_dir());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn h264_and_other_frame_rates_are_described() {
    let mut s = spec();
    s.video = VideoSpec { coding: VideoCoding::H264, format: VideoFormat::P720, rate: FrameRate::F59_94, aspect: Aspect::W16x9 };
    let i = index::index(&s);
    assert_eq!(i[45], 0x57);
    let p = mpls::playlist(&s, 0, 90_000, &[0]);
    assert_eq!(p[102 + 27], 0x1B, "the STN video attributes name H.264");
    assert_eq!(FrameRate::F23_976.picture_ticks(), 3754);
}

/// The clip of [`clip`] with two subtitle streams: the first carries `subs`, the second one subtitle.
fn clip_with_subtitles(n: u16) -> (Vec<u8>, Vec<pgs::Segment>) {
    let mk = |start: i64, end: i64, v: u8| pgs::Subtitle {
        start,
        end,
        x: 200,
        y: 900,
        bitmap: pgs::Bitmap { width: 8, height: 4, rgba: (0..32).flat_map(|i| [v, i as u8 * 8, 255 - v, 255]).collect() },
    };
    let a = pgs::encode(&[mk(45_000, 90_000, 200), mk(120_000, 160_000, 20)], 1920, 1080, VideoFormat::I1080, FrameRate::F25).unwrap();
    let mut m =
        Muxer::new_bd(Vec::new(), &[MuxCodec::Mpeg2Video, MuxCodec::Ac3, MuxCodec::BdPresentationGraphics, MuxCodec::BdPresentationGraphics], 20_000_000)
            .unwrap();
    let b = pgs::encode(&[mk(60_000, 100_000, 90)], 1920, 1080, VideoFormat::I1080, FrameRate::F25).unwrap();
    let mut queue: Vec<(usize, &pgs::Segment)> = a.iter().map(|s| (2, s)).chain(b.iter().map(|s| (3, s))).collect();
    queue.sort_by_key(|(_, s)| s.dts);
    let mut q = queue.into_iter().peekable();
    let mut audio = 0i64;
    for k in 0..n {
        let now = i64::from(k) * 3600;
        while let Some((i, s)) = q.next_if(|(_, s)| s.dts <= now) {
            m.write(i, &s.data, s.pts, Some(s.dts), false).unwrap();
        }
        m.write(0, &mpeg2_frame(if k % 5 == 0 { 1 } else { 2 }, k % 5, 600), now, None, k % 5 == 0).unwrap();
        while audio * 2880 < (i64::from(k) + 1) * 3600 {
            m.write(1, &ac3_frame(audio as u8), audio * 2880, None, true).unwrap();
            audio += 1;
        }
    }
    for (i, s) in q {
        m.write(i, &s.data, s.pts, Some(s.dts), false).unwrap();
    }
    (m.finish().unwrap(), a)
}

#[test]
fn subtitle_streams_get_pids_from_0x1200_and_entries_in_the_tables() {
    let (d, _) = clip_with_subtitles(60);
    assert_eq!(d.len() % ALIGNED_UNIT, 0);
    let mut pids = std::collections::BTreeSet::new();
    for sp in d.chunks_exact(SOURCE_PACKET) {
        pids.insert(u16::from(sp[5] & 0x1F) << 8 | u16::from(sp[6]));
    }
    assert!(pids.contains(&GRAPHICS_PID) && pids.contains(&(GRAPHICS_PID + 1)), "{pids:x?}");
    let mut s = spec();
    s.subtitles = vec![SubtitleSpec { language: *b"eng" }, SubtitleSpec { language: *b"hun" }];
    let a = author(&d, &s).unwrap();
    // PMT stream type 0x90 twice; the playlist STN table counts 2 subtitle streams with their
    // PIDs and languages; the clip info lists both with their language
    let pmt = d.chunks_exact(SOURCE_PACKET).find(|sp| (u16::from(sp[5] & 0x1F) << 8 | u16::from(sp[6])) == PMT_PID).unwrap();
    assert_eq!(pmt.windows(5).filter(|w| w[0] == 0x90 && w[1] == 0xF2 && w[3] == 0xF0).count(), 2);
    assert!(a.playlist.windows(6).any(|w| w == [1, 0x12, 0, 0, 0, 0]) || a.playlist.windows(2).any(|w| w == [0x12, 0x00]));
    assert!(a.playlist.windows(5).any(|w| w == [0x90, b'h', b'u', b'n', 0]) || a.playlist.windows(4).any(|w| w == [0x90, b'h', b'u', b'n']));
    assert!(a.clipinfo.windows(4).any(|w| w == [0x90, b'h', b'u', b'n']));
    // a spec that lists the wrong number of subtitle streams is rejected
    assert!(author(&d, &spec()).is_err());
}

/// FFmpeg reads the `.sup` and the stream in the clip back, and decodes the picture.
#[test]
fn ffmpeg_decodes_the_subtitles_in_the_clip_and_the_sup() {
    let Ok(ver) = std::process::Command::new("ffmpeg").arg("-version").output() else { return };
    if !ver.status.success() {
        return;
    }
    let dir = std::env::temp_dir().join(format!("cfa4-pgs-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (d, segs) = clip_with_subtitles(100);
    let m2ts = dir.join("c.m2ts");
    std::fs::write(&m2ts, &d).unwrap();
    let sup = dir.join("a.sup");
    std::fs::write(&sup, pgs::sup_bytes(&segs)).unwrap();
    // the .sup: both subtitles decode to a picture of the right size
    let out = std::process::Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(&sup)
        .args(["-filter_complex", "color=c=black:s=1920x1080:d=6,format=rgba[bg];[bg][0:s]overlay", "-f", "null", "-"])
        .output()
        .unwrap();
    assert!(out.status.success() && out.stderr.is_empty(), "{}", String::from_utf8_lossy(&out.stderr));
    // both the .sup and the clip draw the first stream's two subtitles: two runs of frames with
    // pixels in the corner of the picture (FFmpeg starts the subtitle clock at the first packet,
    // so only the pattern is compared, not the absolute times)
    for input in [&sup, &m2ts] {
        let frames = std::process::Command::new("ffmpeg")
            .args(["-v", "error", "-f", "lavfi", "-i", "color=c=black:s=1920x1080:r=25:d=3,format=rgba", "-i"])
            .arg(input)
            .args(["-filter_complex", "[0:v][1:s:0]overlay,crop=16:8:196:898,format=gray", "-fps_mode", "passthrough", "-f", "rawvideo", "-"])
            .output()
            .unwrap();
        assert!(frames.status.success(), "{}", String::from_utf8_lossy(&frames.stderr));
        let lit: Vec<bool> = frames.stdout.chunks_exact(16 * 8).map(|f| f.iter().any(|&p| p > 24)).collect();
        let runs: Vec<usize> = lit.chunk_by(|a, b| a == b).filter(|r| r.first() == Some(&true)).map(<[bool]>::len).collect();
        assert_eq!(runs.len(), 2, "{input:?}: runs of lit frames {runs:?}");
        // 0.5 s and 0.4 s at 25 frames per second
        assert!(runs[0].abs_diff(12) <= 2 && runs[1].abs_diff(10) <= 2, "{input:?}: {runs:?}");
    }
    // the clip: the subtitle streams are found as hdmv_pgs_subtitle
    let probe = std::process::Command::new("ffprobe")
        .args(["-v", "error", "-select_streams", "s", "-show_entries", "stream=index,codec_name", "-of", "csv=p=0"])
        .arg(&m2ts)
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&probe.stdout);
    let found: std::collections::BTreeSet<&str> = text.lines().filter(|l| l.ends_with("hdmv_pgs_subtitle")).collect();
    assert_eq!(found.len(), 2, "{text}");
    std::fs::remove_dir_all(&dir).ok();
}
