use std::path::PathBuf;
use std::process::Command;

use super::*;

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("cfa4-dvd-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn tool(name: &str) -> bool {
    Command::new(name).arg("--help").output().is_ok() || Command::new(name).arg("-version").output().is_ok()
}

fn spec(chapters: Vec<u64>) -> TitleSetSpec {
    TitleSetSpec {
        timing: Timing::Pal,
        widescreen: false,
        width: 720,
        audio: vec![Audio { kind: AudioKind::Ac3, channels: 2, language: Some(*b"en"), lpcm_bits: 0, lpcm_rate: 0 }],
        subtitles: Vec::new(),
        chapters,
        region_mask: 0,
        parental_level: 0,
        parental_country: *b"XX",
    }
}

fn be32(b: &[u8], at: usize) -> u32 {
    u32::from_be_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

#[test]
fn timecodes_are_bcd_with_the_frame_rate() {
    // 1 h 2 min 3 s 4 frames at 25 fps
    let ticks = ((3600 + 120 + 3) * 25 + 4) * 3600;
    assert_eq!(Timing::Pal.timecode(ticks), 0x0102_0344);
    assert_eq!(Timing::Ntsc.timecode(3003 * 31), 0x0000_01C1);
}

/// A PAL VOB that ffmpeg's DVD muxer wrote: 8 s of video and AC-3 with a GOP of 15.
fn ffmpeg_vob(d: &std::path::Path) -> Option<PathBuf> {
    let out = d.join("in.vob");
    let ok = Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=720x576:rate=25",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:sample_rate=48000",
            "-t",
            "8",
            "-target",
            "pal-dvd",
            "-ac",
            "2",
        ])
        .arg(&out)
        .status()
        .ok()?
        .success();
    ok.then_some(out)
}

#[test]
fn an_ffmpeg_vob_gets_navigation_packs_and_ifo_files() {
    let d = dir("ffmpeg");
    let Some(vob) = ffmpeg_vob(&d) else { return };
    let disc = d.join("disc");
    let a = write_disc(&disc, &vob, &spec(vec![2 * 90_000, 5 * 90_000])).unwrap();
    assert_eq!(a.chapters, 3);
    assert!(a.vobus >= 12, "{} VOBUs", a.vobus);
    let v = std::fs::read(disc.join("VIDEO_TS/VTS_01_1.VOB")).unwrap();
    assert_eq!(v.len(), a.sectors as usize * SECTOR);
    // every navigation pack has its own sector number, a VOBU end and a first reference picture
    let mut navs = 0;
    for (n, s) in v.chunks(SECTOR).enumerate() {
        if s[0x26..0x2C] == [0, 0, 1, 0xBF, 3, 0xD4] {
            navs += 1;
            assert_eq!(be32(s, 0x2D), n as u32, "PCI lbn");
            assert_eq!(be32(s, 0x40B), n as u32, "DSI lbn");
            let ea = be32(s, 0x40F);
            assert!(ea > 0 && (n as u32 + ea) < a.sectors, "vobu_ea {ea}");
            let (r1, r2, r3) = (be32(s, 0x413), be32(s, 0x417), be32(s, 0x41B));
            assert!(0 < r1 && r1 <= r2 && r2 <= r3 && r3 <= ea, "refs {r1} {r2} {r3} of {ea}");
            assert!(be32(s, 0x3D) > be32(s, 0x39), "PCI end time after start");
            // no seamless connection, so no audio stop times or gaps (vob_a of the DSI's sml_pbi, 128 bytes)
            assert!(s[0x43B..0x4BB].iter().all(|b| *b == 0), "vob_a_stp_ptm / gap_len are zero");
        }
    }
    assert_eq!(navs, a.vobus);
    for (name, len) in
        [("VIDEO_TS.IFO", a.vmg_ifo.len()), ("VIDEO_TS.BUP", a.vmg_ifo.len()), ("VTS_01_0.IFO", a.vts_ifo.len()), ("VTS_01_0.BUP", a.vts_ifo.len())]
    {
        assert_eq!(std::fs::metadata(disc.join("VIDEO_TS").join(name)).unwrap().len() as usize, len);
        assert_eq!(len % SECTOR, 0);
    }
    if tool("lsdvd") {
        let o = Command::new("lsdvd").arg("-x").arg(&disc).output().unwrap();
        let text = String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr);
        assert!(o.status.success(), "{text}");
        assert!(text.contains("Title: 01, Length: 00:00:08"), "{text}");
        assert!(text.contains("Chapters: 03"), "{text}");
        assert!(text.contains("Audio: 1, Language: en") && text.contains("Format: ac3"), "{text}");
        assert!(text.contains("Aspect ratio: 4/3") && text.contains("Format: PAL"), "{text}");
    }
    if std::env::var_os("CFA4_DVD_KEEP").is_none() {
        let _ = std::fs::remove_dir_all(&d);
    }
}

/// The navigation fields that do not depend on how the muxer interleaved the audio.
fn nav_fields(vob: &[u8]) -> Vec<Vec<u32>> {
    let mut out = Vec::new();
    for (n, s) in vob.chunks(SECTOR).enumerate() {
        if s[0x26..0x2C] == [0, 0, 1, 0xBF, 3, 0xD4] {
            let mut f = vec![n as u32];
            f.extend([0x2D, 0x39, 0x3D, 0x45, 0x40B, 0x40F, 0x413, 0x417, 0x41B, 0x423, 0x433, 0x437, 0x4F1, 0x541, 0x545, 0x595].map(|o| be32(s, o)));
            f.extend((0..19).map(|i| be32(s, 0x4F5 + 4 * i)));
            f.extend((0..19).map(|i| be32(s, 0x549 + 4 * i)));
            f.push(u32::from(s[0x422]));
            f.push(u32::from(s[0x41F]) << 8 | u32::from(s[0x420]));
            out.push(f);
        }
    }
    out
}

#[test]
fn navigation_packs_equal_dvdauthors_for_the_same_vob() {
    if !tool("dvdauthor") {
        return;
    }
    let d = dir("dvdauthor");
    let Some(vob) = ffmpeg_vob(&d) else { return };
    let disc = d.join("disc");
    write_disc(&disc, &vob, &spec(vec![2 * 90_000, 5 * 90_000])).unwrap();
    let ok = Command::new("dvdauthor").env("VIDEO_FORMAT", "PAL").args(["-t", "-c", "0,0:02,0:05", "-o"]).arg(d.join("ref")).arg(&vob).output().unwrap();
    assert!(ok.status.success(), "{}", String::from_utf8_lossy(&ok.stderr));
    let ours = nav_fields(&std::fs::read(disc.join("VIDEO_TS/VTS_01_1.VOB")).unwrap());
    let theirs = nav_fields(&std::fs::read(d.join("ref/VIDEO_TS/VTS_01_1.VOB")).unwrap());
    assert_eq!(ours.len(), theirs.len());
    for (k, (a, b)) in ours.iter().zip(&theirs).enumerate() {
        assert_eq!(a, b, "navigation pack {k}");
    }
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_vob_from_our_muxer_authors_like_one_from_ffmpeg() {
    use cfa4_mpegts::{Codec, Kind, MuxCodec, Muxer, open};
    let d = dir("remux");
    let Some(src) = ffmpeg_vob(&d) else { return };
    let data = std::fs::read(&src).unwrap();
    let f = open(data.as_slice()).unwrap();
    let v = f.find(Kind::Video, |c| *c == Codec::Mpeg2Video).unwrap();
    let a = f.find(Kind::Audio, |c| *c == Codec::Ac3).unwrap();
    let mut m = Muxer::new_dvd(Vec::new(), &[MuxCodec::Mpeg2Video, MuxCodec::Ac3]).unwrap();
    let (mut ai, mut vi) = (0usize, 0usize);
    let base = f.streams[v].units[0].pts.unwrap_or(0);
    let (vu, au) = (&f.streams[v].units, &f.streams[a].units);
    // AC-3 frames are 1536 samples (2880 ticks) apart; the demuxer gives them no time stamps, so
    // they start with the video
    let apts: Vec<i64> = (0..au.len() as i64).map(|k| k * 2880).collect();
    // Picture times from the temporal references: a GOP starts at its key picture, display time
    // T + 3600 * temporal reference, decode time T + 3600 * position in decode order.
    let mut times: Vec<(i64, i64)> = Vec::new();
    let (mut t0, mut start) = (0i64, 0usize);
    for (i, u) in vu.iter().enumerate() {
        let tr = i64::from(u.picture.unwrap().temporal_reference);
        if u.key {
            t0 = u.pts.unwrap() - base - tr * 3600;
            start = i;
        }
        times.push((t0 + tr * 3600, t0 + (i - start) as i64 * 3600));
    }
    // pictures in decode order, each audio frame before the first picture it follows
    while vi < vu.len() {
        let (pts, dts) = times[vi];
        while ai < au.len() && apts[ai] <= dts {
            let t = apts[ai];
            m.write(1, &f.read_unit(data.as_slice(), a, ai).unwrap(), t, None, true).unwrap_or_else(|e| panic!("audio {ai} at {t}: {e}"));
            ai += 1;
        }
        let dts = (dts != pts).then_some(dts);
        m.write(0, &f.read_unit(data.as_slice(), v, vi).unwrap(), pts, dts, vu[vi].key).unwrap_or_else(|e| panic!("video {vi}: {e}"));
        vi += 1;
    }
    let vob = d.join("mine.vob");
    std::fs::write(&vob, m.finish().unwrap()).unwrap();
    let disc = d.join("disc");
    let a = write_disc(&disc, &vob, &spec(vec![2 * 90_000, 5 * 90_000])).unwrap();
    assert_eq!(a.chapters, 3);
    assert!(a.vobus >= 12);
    if tool("lsdvd") {
        let o = Command::new("lsdvd").arg("-x").arg(&disc).output().unwrap();
        let text = String::from_utf8_lossy(&o.stdout).into_owned();
        assert!(text.contains("Chapters: 03") && text.contains("Format: ac3"), "{text}");
        assert!(text.contains("Length: 00:00:08"), "{text}");
    }
    // the authored VOB still demuxes to the same pictures
    let out = std::fs::read(disc.join("VIDEO_TS/VTS_01_1.VOB")).unwrap();
    let g = open(out.as_slice()).unwrap();
    let w = g.find(Kind::Video, |c| *c == Codec::Mpeg2Video).unwrap();
    assert_eq!(g.streams[w].units.len(), vu.len());
    for k in [0, 7, vu.len() - 1] {
        assert_eq!(g.read_unit(out.as_slice(), w, k).unwrap(), f.read_unit(data.as_slice(), v, k).unwrap(), "picture {k}");
    }
    let _ = std::fs::remove_dir_all(&d);
}

/// One MPEG-2 I picture (sequence header, GOP, picture) of a flat-colour PAL frame.
fn still_picture() -> Option<Vec<u8>> {
    let out = Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            "color=c=0x203060:size=720x576:rate=25",
            "-frames:v",
            "1",
            "-c:v",
            "mpeg2video",
            "-q:v",
            "6",
            "-g",
            "1",
            "-f",
            "mpeg2video",
            "-",
        ])
        .output()
        .ok()?;
    (out.status.success() && !out.stdout.is_empty()).then_some(out.stdout)
}

fn menu_spec(picture: Vec<u8>, buttons: Vec<MenuButton>) -> MenuSpec {
    let mut palette = [[0u8; 3]; 16];
    for (i, p) in palette.iter_mut().enumerate() {
        *p = [(16 + i * 14) as u8, 0x80, 0x80];
    }
    let (w, h) = (400usize, 40usize);
    MenuSpec {
        picture,
        overlay: Overlay { x: 100, y: 100, w, h, pixels: vec![1u8; w * h] },
        palette,
        normal: ColorSet { index: [0, 8, 4, 2], alpha: [0, 15, 15, 15] },
        select: ColorSet { index: [0, 12, 4, 2], alpha: [0, 15, 15, 15] },
        activate: ColorSet { index: [0, 15, 4, 2], alpha: [0, 15, 15, 15] },
        buttons,
        language: *b"en",
    }
}

#[test]
fn a_disc_with_a_title_menu_is_read_by_lsdvd() {
    let d = dir("menu");
    let (Some(vob), Some(pic)) = (ffmpeg_vob(&d), still_picture()) else { return };
    let disc = d.join("disc");
    let menus = DiscMenus { main: menu_spec(pic, vec![MenuButton { rect: (100, 100, 499, 139), action: MenuAction::PlayTitle(1) }]), chapters: None };
    let a = write_disc_with_menus(&disc, &vob, &spec(vec![2 * 90_000]), &menus).unwrap();
    let v = disc.join("VIDEO_TS");
    for name in ["VIDEO_TS.IFO", "VIDEO_TS.BUP", "VIDEO_TS.VOB", "VTS_01_0.IFO", "VTS_01_0.BUP", "VTS_01_1.VOB"] {
        assert!(v.join(name).exists(), "{name}");
    }
    assert_eq!(std::fs::metadata(v.join("VIDEO_TS.VOB")).unwrap().len() as usize, a.menu_vob.len());
    // the title set starts after IFO, VOB and BUP of the video manager
    let ifo = &a.disc.vmg_ifo;
    let n = ifo.len() / SECTOR;
    let vob_sectors = a.menu_vob.len() / SECTOR;
    assert_eq!(be32(ifo, 0x0C) as usize, 2 * n + vob_sectors - 1, "vmg_last_sector");
    assert_eq!(be32(ifo, 0xC0) as usize, n, "VIDEO_TS.VOB starts behind the IFO");
    let tt = be32(ifo, 0xC4) as usize * SECTOR;
    assert_eq!(be32(&ifo[tt..], 8 + 8) as usize, 2 * n + vob_sectors, "title set sector");
    if tool("lsdvd") {
        let o = Command::new("lsdvd").arg("-x").arg(&disc).output().unwrap();
        let text = String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr);
        assert!(o.status.success(), "{text}");
        assert!(text.contains("Title: 01, Length: 00:00:08") && text.contains("Chapters: 02"), "{text}");
        assert!(text.contains("Aspect ratio: 4/3"), "{text}");
    }
    if std::env::var_os("CFA4_DVD_KEEP").is_none() {
        let _ = std::fs::remove_dir_all(&d);
    }
}

#[test]
fn a_disc_with_a_title_menu_and_a_chapter_menu_has_both_tables() {
    let d = dir("menus");
    let (Some(vob), Some(pic)) = (ffmpeg_vob(&d), still_picture()) else { return };
    let disc = d.join("disc");
    let b = |y: u16, action| MenuButton { rect: (100, y, 499, y + 39), action };
    let menus = DiscMenus {
        main: menu_spec(pic.clone(), vec![b(100, MenuAction::PlayTitle(1)), b(160, MenuAction::ShowChapterMenu)]),
        chapters: Some(menu_spec(pic, vec![b(100, MenuAction::PlayChapter(1)), b(160, MenuAction::PlayChapter(2)), b(220, MenuAction::ShowMainMenu)])),
    };
    let a = write_disc_with_menus(&disc, &vob, &spec(vec![2 * 90_000]), &menus).unwrap();
    let v = disc.join("VIDEO_TS");
    assert_eq!(std::fs::metadata(v.join("VTS_01_0.VOB")).unwrap().len() as usize, a.chapter_vob.as_ref().unwrap().len());
    // VTS_01_0.IFO: the menu VOB follows the IFO, the title VOBs follow the menu VOB
    let ifo = &a.disc.vts_ifo;
    let n = ifo.len() / SECTOR;
    let m = a.chapter_vob.as_ref().unwrap().len() / SECTOR;
    assert_eq!(be32(ifo, 0xC0) as usize, n);
    assert_eq!(be32(ifo, 0xC4) as usize, n + m);
    assert_eq!(be32(ifo, 0x0C) as usize, 2 * n + m + a.disc.sectors as usize - 1);
    for at in [0xD0usize, 0xD8, 0xDC] {
        let sector = be32(ifo, at) as usize;
        assert!(sector > 0 && sector < n, "table at {at:#x}: sector {sector}");
    }
    // a button whose action does not belong to its menu is refused
    let bad = DiscMenus { main: menus.main.clone(), chapters: Some(menus.main.clone()) };
    assert!(write_disc_with_menus(&d.join("bad"), &vob, &spec(vec![]), &bad).is_err());
    let no_chapter_menu = DiscMenus { main: menus.main.clone(), chapters: None };
    assert!(write_disc_with_menus(&d.join("bad2"), &vob, &spec(vec![]), &no_chapter_menu).is_err());
    if std::env::var_os("CFA4_DVD_KEEP").is_none() {
        let _ = std::fs::remove_dir_all(&d);
    }
}

/// A tiny reader of the VM commands and tables the authoring wrote, to follow the buttons the way
/// a player's virtual machine would (decoded with the bit positions of libdvdnav's `vmcmd.c`).
mod navigation {
    use super::*;

    #[derive(Debug, PartialEq, Eq)]
    pub enum Op {
        JumpTT(u8),
        JumpSsVmgm(u8),
        JumpSsVtsm { vts: u8, title: u8, menu: u8 },
        JumpVtsPtt { title: u8, ptt: u16 },
        LinkPgcn(u16),
        SetHlBtnn(u8),
        Other(u64),
    }

    fn bits(w: u64, msb: u32, n: u32) -> u64 {
        (w >> (msb + 1 - n)) & ((1u64 << n) - 1)
    }

    pub fn decode(cmd: &[u8]) -> Op {
        let w = u64::from_be_bytes(cmd[..8].try_into().unwrap());
        match bits(w, 63, 3) {
            1 if bits(w, 60, 1) == 1 => match bits(w, 51, 4) {
                2 => Op::JumpTT(bits(w, 22, 7) as u8),
                5 => Op::JumpVtsPtt { title: bits(w, 22, 7) as u8, ptt: bits(w, 41, 10) as u16 },
                6 => match bits(w, 23, 2) {
                    1 => Op::JumpSsVmgm(bits(w, 19, 4) as u8),
                    2 => Op::JumpSsVtsm { vts: bits(w, 30, 7) as u8, title: bits(w, 38, 7) as u8, menu: bits(w, 19, 4) as u8 },
                    _ => Op::Other(w),
                },
                _ => Op::Other(w),
            },
            1 if bits(w, 51, 4) == 4 => Op::LinkPgcn(bits(w, 14, 15) as u16),
            2 if bits(w, 59, 4) == 6 => Op::SetHlBtnn(bits(w, 31, 6) as u8),
            _ => Op::Other(w),
        }
    }

    /// The pre and post commands of a PGC at `pgc`.
    pub fn pgc_commands(pgc: &[u8]) -> (Vec<Op>, Vec<Op>) {
        let off = usize::from(u16::from_be_bytes([pgc[0xE4], pgc[0xE5]]));
        let t = &pgc[off..];
        let (pre, post) = (usize::from(u16::from_be_bytes([t[0], t[1]])), usize::from(u16::from_be_bytes([t[2], t[3]])));
        let cmds: Vec<Op> = (0..pre + post).map(|i| decode(&t[8 + 8 * i..])).collect();
        let mut it = cmds.into_iter();
        let pre_cmds: Vec<Op> = it.by_ref().take(pre).collect();
        (pre_cmds, it.collect())
    }

    /// The PGC of the entry with `entry_id` in the menu table (PGCI_UT) at sector `sector`.
    pub fn menu_pgc(ifo: &[u8], sector: u32, entry_id: u8) -> Option<&[u8]> {
        let ut = &ifo[sector as usize * SECTOR..];
        let lu = be32(ut, 12) as usize;
        let pgcit = &ut[lu..];
        let n = usize::from(u16::from_be_bytes([pgcit[0], pgcit[1]]));
        (0..n).find(|i| pgcit[8 + 8 * i] == entry_id).map(|i| &pgcit[be32(pgcit, 8 + 8 * i + 4) as usize..])
    }

    /// The button commands of the first navigation pack of a menu VOB.
    pub fn button_commands(vob: &[u8]) -> Vec<Op> {
        let hli = 0x2D + 0x60;
        let n = usize::from(vob[hli + 17]);
        (0..n).map(|i| decode(&vob[hli + 46 + 18 * i + 10..])).collect()
    }
}

#[test]
fn following_the_buttons_reaches_the_titles_chapters_and_menus() {
    use navigation::*;
    let d = dir("walk");
    let (Some(vob), Some(pic)) = (ffmpeg_vob(&d), still_picture()) else { return };
    let b = |y: u16, action| MenuButton { rect: (100, y, 499, y + 39), action };
    let menus = DiscMenus {
        main: menu_spec(pic.clone(), vec![b(100, MenuAction::PlayTitle(1)), b(160, MenuAction::ShowChapterMenu)]),
        chapters: Some(menu_spec(pic, vec![b(100, MenuAction::PlayChapter(1)), b(160, MenuAction::PlayChapter(2)), b(220, MenuAction::ShowMainMenu)])),
    };
    let a =
        author_with_menus(&mut std::fs::OpenOptions::new().read(true).write(true).open(&vob).unwrap(), &spec(vec![2 * 90_000, 5 * 90_000]), &menus).unwrap();
    let (vmg, vts) = (&a.disc.vmg_ifo, &a.disc.vts_ifo);
    // power on: the first-play program chain shows the title menu
    let (pre, _) = pgc_commands(&vmg[0x400..]);
    assert_eq!(pre, [Op::JumpSsVmgm(2)]);
    // the title menu: select the first button, link back to itself when it ends
    let main_pgc = menu_pgc(vmg, be32(vmg, 0xC8), 0x82).expect("title menu");
    let (pre, post) = pgc_commands(main_pgc);
    assert_eq!((pre, post), (vec![Op::SetHlBtnn(1)], vec![Op::LinkPgcn(1)]));
    // its buttons: play title 1, open the chapter menu
    let tt = be32(vmg, 0xC4) as usize * SECTOR;
    let title_set_sector = be32(vmg, tt + 16);
    assert_eq!(button_commands(&a.menu_vob), [Op::JumpTT(1), Op::JumpSsVtsm { vts: 1, title: 1, menu: 7 }]);
    assert!(title_set_sector > 0, "JumpTT 1 finds title 1 in the title set at sector {title_set_sector}");
    // the chapter menu exists in the title set, with buttons for chapters 1 and 2 and the way back
    let chapter_pgc = menu_pgc(vts, be32(vts, 0xD0), 0x87).expect("chapter menu");
    assert_eq!(pgc_commands(chapter_pgc).0, [Op::SetHlBtnn(1)]);
    let chapter_vob = a.chapter_vob.as_ref().unwrap();
    assert_eq!(button_commands(chapter_vob), [Op::JumpVtsPtt { title: 1, ptt: 1 }, Op::JumpVtsPtt { title: 1, ptt: 2 }, Op::JumpSsVmgm(2)]);
    // JumpVTS_PTT 1:2 exists: VTS_PTT_SRPT lists the 3 chapters of title 1 (the spec has two marks)
    let ptt = &vts[be32(vts, 0xC8) as usize * SECTOR..];
    assert_eq!((be32(ptt, 4) as usize + 1 - 12) / 4, 3);
    assert_eq!(a.disc.chapters, 3);
    if std::env::var_os("CFA4_DVD_KEEP").is_none() {
        let _ = std::fs::remove_dir_all(&d);
    }
}

#[test]
fn impossible_menu_buttons_are_refused() {
    let d = dir("menu-bad");
    let (Some(vob), Some(pic)) = (ffmpeg_vob(&d), still_picture()) else { return };
    let spec = spec(vec![2 * 90_000]);
    let one = |action| vec![MenuButton { rect: (100, 100, 499, 139), action }];
    let try_main = |buttons: Vec<MenuButton>| {
        let menus = DiscMenus { main: menu_spec(pic.clone(), buttons), chapters: None };
        author_with_menus(&mut std::io::Cursor::new(std::fs::read(&vob).unwrap()), &spec, &menus)
    };
    assert!(try_main(one(MenuAction::PlayTitle(2))).is_err(), "only one title exists");
    assert!(try_main((0..300).map(|_| one(MenuAction::PlayTitle(1)).remove(0)).collect()).is_err(), "too many buttons");
    let chapters = |c| {
        let menus = DiscMenus {
            main: menu_spec(pic.clone(), vec![MenuButton { rect: (100, 100, 499, 139), action: MenuAction::ShowChapterMenu }]),
            chapters: Some(menu_spec(pic.clone(), vec![MenuButton { rect: (100, 100, 499, 139), action: MenuAction::PlayChapter(c) }])),
        };
        author_with_menus(&mut std::io::Cursor::new(std::fs::read(&vob).unwrap()), &spec, &menus)
    };
    assert!(chapters(3).is_err(), "the title has two chapters");
    assert!(chapters(1025).is_err(), "does not wrap to chapter 1");
    assert!(chapters(2).is_ok());
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn subtitle_streams_are_named_in_the_ifo_and_the_program_chain() {
    let mut s = spec(vec![0]);
    s.subtitles = vec![*b"en", [0, 0]];
    let a = write_disc_ifo(&s);
    // VTS_01_0.IFO: number of subpicture streams at 0x254, attributes of 6 bytes at 0x256
    assert_eq!(u16::from_be_bytes([a[0x254], a[0x255]]), 2);
    assert_eq!(&a[0x256..0x25C], &[1, 0, b'e', b'n', 0, 1], "RLE coding, language present");
    assert_eq!(&a[0x25C..0x262], &[0, 0, 0, 0, 0, 1], "no language");
    // the program chain: stream available, the same stream number in all four display modes
    let pgci = usize::try_from(be32(&a, 0xCC)).unwrap() * SECTOR;
    let pgc = pgci + usize::try_from(be32(&a, pgci + 0x0C)).unwrap();
    assert_eq!(be32(&a, pgc + 0x1C), 0x8000_0000);
    assert_eq!(be32(&a, pgc + 0x20), 0x8101_0101);
    assert_eq!(be32(&a, pgc + 0x24), 0, "the third stream is not there");
}

/// The VTS IFO of a title set without a VOB scan: one cell is enough for the tables we look at.
fn write_disc_ifo(spec: &TitleSetSpec) -> Vec<u8> {
    let d = dir("subs-ifo");
    let vob = d.join("in.vob");
    // one navigation pack, one pack with a picture start: a VOB of two sectors
    let mut v = vec![0u8; 2 * SECTOR];
    for (n, kind) in [(0usize, 0xBFu8), (1, 0xE0)] {
        let s = &mut v[n * SECTOR..(n + 1) * SECTOR];
        s[..14].copy_from_slice(&[0, 0, 1, 0xBA, 0x44, 0, 4, 0, 4, 1, 0x01, 0x89, 0xC3, 0xF8]);
        if kind == 0xBF {
            s[14..21].copy_from_slice(&[0, 0, 1, 0xBF, 3, 0xD4, 0]);
            s[0x400..0x407].copy_from_slice(&[0, 0, 1, 0xBF, 3, 0xFA, 1]);
        } else {
            // a video packet: PTS 90000, a sequence header start and a picture start
            let body = [0x84u8, 0x80, 5, 0x21, 0, 5, 0xBF, 0x21, 0, 0, 1, 0, 0, 0, 1, 0, 0x00, 0x0F, 0xFF, 0xF8];
            s[14..17].copy_from_slice(&[0, 0, 1]);
            s[17] = 0xE0;
            s[18..20].copy_from_slice(&(body.len() as u16).to_be_bytes());
            s[20..20 + body.len()].copy_from_slice(&body);
            let end = 20 + body.len();
            s[end..end + 6].copy_from_slice(&[0, 0, 1, 0xBE, 0x03, 0xD8]);
        }
    }
    std::fs::write(&vob, &v).unwrap();
    let a = write_disc(&d.join("disc"), &vob, spec).unwrap();
    let _ = std::fs::remove_dir_all(&d);
    a.vts_ifo
}

fn two_title_inputs(name: &str) -> Option<(PathBuf, PathBuf, PathBuf, Vec<u8>)> {
    let d = dir(name);
    let (a, b) = (d.join("a"), d.join("b"));
    std::fs::create_dir_all(&a).unwrap();
    std::fs::create_dir_all(&b).unwrap();
    Some((d, ffmpeg_vob(&a)?, ffmpeg_vob(&b)?, still_picture()?))
}

fn title_menu(picture: Vec<u8>, titles: u8) -> MenuSpec {
    let buttons =
        (1..=titles).map(|n| MenuButton { rect: (100, 100 + 40 * u16::from(n), 499, 139 + 40 * u16::from(n)), action: MenuAction::PlayTitle(n) }).collect();
    menu_spec(picture, buttons)
}

#[test]
fn a_disc_with_two_titles_has_two_title_sets_and_a_title_table_with_both() {
    let Some((d, v1, v2, pic)) = two_title_inputs("two-titles") else { return };
    let disc = d.join("disc");
    let titles = [DiscTitle { spec: spec(vec![2 * 90_000]), chapter_menu: None }, DiscTitle { spec: spec(vec![2 * 90_000, 5 * 90_000]), chapter_menu: None }];
    let a = write_disc_titles(&disc, &[v1.as_path(), v2.as_path()], &titles, Some(&title_menu(pic, 2))).unwrap();
    let v = disc.join("VIDEO_TS");
    for name in ["VIDEO_TS.IFO", "VIDEO_TS.BUP", "VIDEO_TS.VOB", "VTS_01_0.IFO", "VTS_01_0.BUP", "VTS_01_1.VOB", "VTS_02_0.IFO", "VTS_02_0.BUP", "VTS_02_1.VOB"]
    {
        assert!(v.join(name).exists(), "{name}");
    }
    assert_eq!((a.titles[0].chapters, a.titles[1].chapters), (2, 3));
    let ifo = &a.vmg_ifo;
    assert_eq!(u16::from_be_bytes([ifo[0x3E], ifo[0x3F]]), 2, "title sets on the disc");
    let n = ifo.len() / SECTOR;
    let menu_sectors = a.menu_vob.as_ref().unwrap().len() / SECTOR;
    let tt = be32(ifo, 0xC4) as usize * SECTOR;
    assert_eq!(u16::from_be_bytes([ifo[tt], ifo[tt + 1]]), 2, "titles in TT_SRPT");
    // entry k: chapters at 2, title set number at 6, title in the set at 7, start sector at 8
    let e = |k: usize| &ifo[tt + 8 + 12 * k..tt + 20 + 12 * k];
    assert_eq!((u16::from_be_bytes([e(0)[2], e(0)[3]]), e(0)[6], e(0)[7]), (2, 1, 1));
    assert_eq!((u16::from_be_bytes([e(1)[2], e(1)[3]]), e(1)[6], e(1)[7]), (3, 2, 1));
    let first = 2 * n + menu_sectors;
    assert_eq!(be32(e(0), 8) as usize, first);
    // title set 2 starts where title set 1 ends: its IFO says how long that is
    assert_eq!(be32(e(1), 8) as usize, first + be32(&a.titles[0].vts_ifo, 0x0C) as usize + 1);
    // VMG_VTS_ATRT lists both title sets
    let at = be32(ifo, 0xD0) as usize * SECTOR;
    assert_eq!(u16::from_be_bytes([ifo[at], ifo[at + 1]]), 2);
    // each title VOB is as long as its title set says
    assert_eq!(std::fs::metadata(v.join("VTS_02_1.VOB")).unwrap().len() as usize, a.titles[1].sectors as usize * SECTOR);
    if std::env::var_os("CFA4_DVD_KEEP").is_none() {
        let _ = std::fs::remove_dir_all(&d);
    }
}

#[test]
fn a_one_title_disc_is_what_write_disc_with_menus_writes() {
    let Some((d, v1, v2, pic)) = two_title_inputs("one-title") else { return };
    let s = spec(vec![2 * 90_000]);
    let old = author_with_menus(
        &mut std::fs::OpenOptions::new().read(true).write(true).open(&v1).unwrap(),
        &s,
        &DiscMenus { main: title_menu(pic.clone(), 1), chapters: None },
    )
    .unwrap();
    let new = write_disc_titles(&d.join("disc"), &[v2.as_path()], &[DiscTitle { spec: s, chapter_menu: None }], Some(&title_menu(pic, 1))).unwrap();
    assert_eq!(old.disc.vmg_ifo, new.vmg_ifo, "VIDEO_TS.IFO");
    assert_eq!(old.disc.vts_ifo, new.titles[0].vts_ifo, "VTS_01_0.IFO");
    assert_eq!(old.menu_vob, new.menu_vob.unwrap(), "VIDEO_TS.VOB");
    if std::env::var_os("CFA4_DVD_KEEP").is_none() {
        let _ = std::fs::remove_dir_all(&d);
    }
}

#[test]
fn a_disc_refuses_what_it_cannot_hold() {
    let Some((d, v1, v2, pic)) = two_title_inputs("titles-refused") else { return };
    let t = |s: TitleSetSpec| DiscTitle { spec: s, chapter_menu: None };
    let open = |p: &PathBuf| std::fs::OpenOptions::new().read(true).write(true).open(p).unwrap();
    // no titles
    assert!(author_disc::<std::fs::File>(&mut [], &[], None).is_err());
    // a button for a title that is not there
    let mut files = [open(&v1), open(&v2)];
    assert!(author_disc(&mut files, &[t(spec(vec![])), t(spec(vec![]))], Some(&title_menu(pic.clone(), 3))).is_err());
    // titles of two video standards
    let mut ntsc = spec(vec![]);
    ntsc.timing = Timing::Ntsc;
    assert!(author_disc(&mut files, &[t(spec(vec![])), t(ntsc)], None).is_err());
    // a chapter-menu button of a title that has no chapter menu
    let button = vec![MenuButton { rect: (100, 100, 499, 139), action: MenuAction::ShowTitleChapterMenu(2) }];
    assert!(author_disc(&mut files, &[t(spec(vec![])), t(spec(vec![]))], Some(&menu_spec(pic, button))).is_err());
    // more VOBs than titles
    assert!(author_disc(&mut files, &[t(spec(vec![]))], None).is_err());
    // a disc that prohibits all eight regions plays nowhere
    let mut nowhere = spec(vec![]);
    nowhere.region_mask = 0xFF;
    assert!(author_disc(&mut files, &[t(nowhere), t(spec(vec![]))], None).is_err());
    if std::env::var_os("CFA4_DVD_KEEP").is_none() {
        let _ = std::fs::remove_dir_all(&d);
    }
}
