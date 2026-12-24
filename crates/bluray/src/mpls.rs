// Field layouts after BluRay (https://github.com/lw/BluRay, commit 9d8f810), a reader of the
// Blu-ray Disc formats: Copyright (C) 2011 Luca Wehrstedt, GPL-3.0-or-later (version 3 or any
// later version); re-expressed here as writers for CFA4 (GPL-3.0-or-later).

//! `PLAYLIST/00000.mpls`: one play item over the clip, chapter marks.

use crate::bits::W;
use crate::{AudioSpec, BdSpec, SubtitleSpec};

/// All 64 user operation mask bits clear: nothing is prohibited.
fn uo_mask(w: &mut W) {
    w.zeros(8);
}

/// A stream entry of the STN table (a stream of the play item's clip, by PID), padded to the
/// length real discs use.
fn entry(w: &mut W, pid: u16) {
    let at = w.begin8();
    w.u8(1);
    w.u16(pid);
    w.zeros(6);
    w.end8(at);
}

fn video_attributes(w: &mut W, spec: &BdSpec) {
    let at = w.begin8();
    w.u8(spec.video.coding.stream_type());
    w.u8((spec.video.format as u8) << 4 | spec.video.rate as u8);
    w.zeros(3);
    w.end8(at);
}

fn audio_attributes(w: &mut W, a: &AudioSpec) {
    let at = w.begin8();
    w.u8(0x81);
    w.u8((a.layout as u8) << 4 | a.rate as u8);
    w.bytes(&a.language);
    w.end8(at);
}

fn subtitle_attributes(w: &mut W, g: &SubtitleSpec) {
    let at = w.begin8();
    w.u8(0x90);
    w.bytes(&g.language);
    w.end8(at);
}

/// `marks` are chapter start times in 45 kHz units' source domain (90 kHz here); the file stores
/// 45 kHz.
pub(crate) fn playlist(spec: &BdSpec, start: i64, end: i64, marks: &[i64]) -> Vec<u8> {
    let t45 = |t: i64| u32::try_from((t >> 1).max(0)).unwrap_or(u32::MAX);
    let mut w = W::default();
    w.bytes(b"MPLS0200");
    w.u32(40 + 18); // PlayList
    w.u32(0); // PlayListMark: filled in below
    w.u32(0); // no extension data
    w.zeros(20);
    // AppInfoPlayList: sequential playback, nothing prohibited, random access allowed
    let a = w.begin32();
    w.u8(0);
    w.u8(1);
    w.u16(0);
    uo_mask(&mut w);
    w.u16(0);
    w.end32(a);
    // PlayList: one play item
    let p = w.begin32();
    w.u16(0);
    w.u16(1);
    w.u16(0);
    let item = w.begin16();
    w.bytes(b"00000M2TS");
    // 11 reserved bits, no multi-angle, connection condition 1 (the first item), STC id 0
    w.u16(1);
    w.u8(0);
    w.u32(t45(start));
    w.u32(t45(end));
    uo_mask(&mut w);
    w.u8(0x80); // random access allowed
    w.u8(0); // no still
    w.u16(0);
    // STN table
    let stn = w.begin16();
    w.u16(0);
    for n in [1u8, spec.audio.len() as u8, spec.subtitles.len() as u8, 0, 0, 0, 0] {
        w.u8(n);
    }
    w.zeros(5);
    entry(&mut w, crate::VIDEO_PID);
    video_attributes(&mut w, spec);
    for (k, a) in spec.audio.iter().enumerate() {
        entry(&mut w, crate::AUDIO_PID + k as u16);
        audio_attributes(&mut w, a);
    }
    for (k, g) in spec.subtitles.iter().enumerate() {
        entry(&mut w, crate::GRAPHICS_PID + k as u16);
        subtitle_attributes(&mut w, g);
    }
    w.end16(stn);
    w.end16(item);
    w.end32(p);
    // PlayListMark
    let at = w.len();
    w.patch32(12, at as u32);
    let m = w.begin32();
    w.u16(marks.len() as u16);
    for &t in marks {
        w.u8(0);
        w.u8(1); // entry mark
        w.u16(0);
        w.u32(t45(t));
        w.u16(0xFFFF);
        w.u32(0);
    }
    w.end32(m);
    w.0
}
