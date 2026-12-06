// Field layouts after BluRay (https://github.com/lw/BluRay, commit 9d8f810), a reader of the
// Blu-ray Disc formats: Copyright (C) 2011 Luca Wehrstedt, GPL-3.0-or-later (version 3 or any
// later version); re-expressed here as writers for CFA4 (GPL-3.0-or-later).

//! `index.bdmv` and `MovieObject.bdmv`.

use crate::BdSpec;
use crate::bits::W;

/// One title entry (12 bytes): an HDMV object, the playback type of a movie title (0), the id of
/// the movie object.
fn title(w: &mut W, object: u16) {
    w.u32(0x4000_0000);
    w.u16(0);
    w.u16(object);
    w.zeros(4);
}

/// `index.bdmv`: the first playback title runs movie object 0, the top menu entry has no object
/// (0xFFFF: there is no menu), and title 1 is movie object 0.
pub(crate) fn index(spec: &BdSpec) -> Vec<u8> {
    let mut w = W::default();
    w.bytes(b"INDX0200");
    w.u32(40 + 4 + 34); // indexes start
    w.u32(0); // no extension data
    w.zeros(24);
    // AppInfoBDMV
    let a = w.begin32();
    w.u8(0); // initial output mode: 2D, no stereoscopic content
    w.u8((spec.video.format as u8) << 4 | spec.video.rate as u8);
    w.zeros(32); // user data
    w.end32(a);
    // Indexes
    let i = w.begin32();
    title(&mut w, 0);
    title(&mut w, 0xFFFF);
    w.u16(1);
    title(&mut w, 0);
    w.end32(i);
    w.0
}

/// One navigation command (12 bytes).
fn command(w: &mut W, first: [u8; 4], dst: u32, src: u32) {
    w.bytes(&first);
    w.u32(dst);
    w.u32(src);
}

/// `MovieObject.bdmv`: object 0 is `PlayPL 0` (play playlist 00000, an immediate operand).
pub(crate) fn movie_object() -> Vec<u8> {
    let mut w = W::default();
    w.bytes(b"MOBJ0200");
    w.u32(0); // no extension data
    w.zeros(28);
    let m = w.begin32();
    w.zeros(4);
    w.u16(1);
    // resume intention, menu call mask and title search mask all clear
    w.u16(0);
    w.u16(1);
    // operand count 1, command group BRANCH (0), sub-group PLAY (2); immediate operand 1; PlayPL
    command(&mut w, [0x22, 0x80, 0x00, 0x00], 0, 0);
    w.end32(m);
    w.0
}
