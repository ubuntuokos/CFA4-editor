//! Conformance checks of a decoded [`Frame`] against the constraints around ST 2098-2.
//!
//! Sources, by number only (the texts are copyrighted and stay outside the repository):
//!
//! - ST 2098-2:2022 Annex C and 10.2.5: the limits every IAB bitstream has.
//! - ST 429-18:2019 clause 7.2: the extra constraints of an IAB track file in a DCP.
//! - ISDCF Doc 15 (IAB Application Profile 1) clause 5: the subset today's cinema renderers play.
//! - ST 2067-201:2021 clause 5.6: the constraints of an IAB track file in an IMF.
//!
//! [`check`] returns every violation of one frame, [`check_sequence`] the ones between the frames
//! of one track. A violation names a stable rule id, so a validator can map it to its own report.
//! Rule ids are `ANNEXC.*` (the standard's own limits), `BED.*` / `MAXRENDERED.*` (shall-rules of
//! the syntax clauses), `PROFILE.*` (DCP and IMF), `P1.*` (Doc 15) and `SEQ.*` (between frames).
//!
//! The 29.97 / 59.94 frame rates and the FrameSequence element exist only in the committee draft
//! of the 2026 revision, not in the published ST 2098-2:2022; [`is_published_rate`] tells them
//! apart, and DCP and IMF output may not use them.

use crate::{Bed, Coding, Decorrelation, Frame, FrameRate, Gain, Object, Snap, Spread, ZoneGain, use_case};

/// What a frame is checked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Profile {
    /// ST 2098-2 alone (Annex C and the shall-rules of clause 10).
    Bitstream,
    /// An IAB track file of a DCP (ST 429-18).
    Dcp,
    /// A DCP track file that also claims ISDCF IAB Application Profile 1 (Doc 15).
    DcpProfile1,
    /// An IAB track file of an IMF (ST 2067-201).
    Imf,
}

/// One broken rule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Violation {
    /// Stable rule id, e.g. `PROFILE.CODING`.
    pub rule: &'static str,
    pub message: String,
}

fn v(rule: &'static str, message: impl Into<String>) -> Violation {
    Violation { rule, message: message.into() }
}

/// Whether the frame rate is in the published ST 2098-2:2022 (codes 0x0 to 0x9).
pub fn is_published_rate(rate: FrameRate) -> bool {
    !matches!(rate, FrameRate::R29_97 | FrameRate::R59_94)
}

/// Maximum size in bytes of one IABitstream frame in a DCP (ST 429-18 Table 1); `None` for a
/// rate the table does not list.
pub fn dcp_max_frame_size(rate: FrameRate) -> Option<usize> {
    Some(match rate {
        FrameRate::R24 => 781_250,
        FrameRate::R25 => 750_000,
        FrameRate::R30 => 625_000,
        FrameRate::R48 => 390_625,
        FrameRate::R50 => 375_000,
        FrameRate::R60 => 312_500,
        FrameRate::R96 => 195_313,
        FrameRate::R100 => 187_500,
        FrameRate::R120 => 156_250,
        FrameRate::R23_976 | FrameRate::R29_97 | FrameRate::R59_94 => return None,
    })
}

/// Checks the size of one encoded IABitstream frame against ST 429-18 Table 1.
pub fn check_dcp_frame_size(rate: FrameRate, bytes: usize) -> Option<Violation> {
    let max = dcp_max_frame_size(rate)?;
    (bytes > max).then(|| v("PROFILE.FRAMESIZE", format!("frame of {bytes} bytes exceeds the {max} bytes allowed at this rate (ST 429-18 Table 1)")))
}

/// Whether an element with this UseCase (`None`: unconditional) is activated in `env`
/// (`None`: a Target Environment that matches no UseCase but Always Use).
fn active(use_case: Option<u8>, env: Option<u8>) -> bool {
    use_case.is_none_or(|u| u == use_case::ALWAYS || env == Some(u))
}

fn walk_beds<'a>(list: &'a [Bed], f: &mut impl FnMut(&'a Bed)) {
    for b in list {
        f(b);
        walk_beds(&b.beds, f);
    }
}

fn walk_objects<'a>(list: &'a [Object], f: &mut impl FnMut(&'a Object)) {
    for o in list {
        f(o);
        walk_objects(&o.objects, f);
    }
}

/// Every UseCase code that appears in the frame's elements.
fn use_cases(frame: &Frame) -> Vec<u8> {
    let mut out = Vec::new();
    let mut add = |u: u8| {
        if u != use_case::ALWAYS && !out.contains(&u) {
            out.push(u);
        }
    };
    walk_beds(&frame.beds, &mut |b| {
        b.use_case.into_iter().for_each(&mut add);
        b.remaps.iter().for_each(|r| add(r.use_case));
    });
    walk_objects(&frame.objects, &mut |o| o.use_case.into_iter().for_each(&mut add));
    out
}

/// The Target Environments to consider: the one where only Always Use elements play, and one per
/// UseCase of the frame.
fn environments(frame: &Frame) -> Vec<Option<u8>> {
    std::iter::once(None).chain(use_cases(frame).into_iter().map(Some)).collect()
}

/// Bed channels and Objects that can render in `env` (10.2.5): conditional replacements
/// supersede their parent, shared channels count once per Bed, and a BedRemap counts the larger
/// of its source and destination channel numbers.
fn rendered_count(frame: &Frame, env: Option<u8>) -> u32 {
    fn beds(list: &[Bed], env: Option<u8>) -> u32 {
        let mut n = 0u32;
        for b in list.iter().filter(|b| active(b.use_case, env)) {
            if b.beds.iter().any(|c| active(c.use_case, env)) {
                n += beds(&b.beds, env);
            } else {
                let own = b.channels.len() as u32;
                n += match b.remaps.iter().find(|r| active(Some(r.use_case), env)) {
                    Some(r) => r.sources.max(r.destinations),
                    None => own,
                };
            }
        }
        n
    }
    fn objects(list: &[Object], env: Option<u8>) -> u32 {
        let mut n = 0u32;
        for o in list.iter().filter(|o| active(o.use_case, env)) {
            if o.objects.iter().any(|c| active(c.use_case, env)) {
                n += objects(&o.objects, env);
            } else {
                n += 1;
            }
        }
        n
    }
    beds(&frame.beds, env) + objects(&frame.objects, env)
}

/// The MaxRendered value a frame has to carry: the largest rendered count over every Target
/// Environment (10.2.5).
pub fn required_max_rendered(frame: &Frame) -> u32 {
    environments(frame).into_iter().map(|e| rendered_count(frame, e)).max().unwrap_or(0)
}

/// ST 2098-2 Annex C and the shall-rules checkable on a decoded frame.
fn bitstream(frame: &Frame, out: &mut Vec<Violation>) {
    let limit = if frame.rate96() { 64 } else { 128 };
    if frame.max_rendered > limit {
        out.push(v("ANNEXC.MAXRENDERED", format!("MaxRendered {} exceeds {limit} at {} Hz", frame.max_rendered, frame.sample_rate)));
    }
    let need = required_max_rendered(frame);
    if need > limit {
        out.push(v(
            "ANNEXC.MAXRENDERED",
            format!("the frame can render {need} channels and objects, more than the {limit} allowed at {} Hz", frame.sample_rate),
        ));
    }
    if frame.max_rendered < need {
        out.push(v("MAXRENDERED.COUNT", format!("MaxRendered {} is below the {need} channels and objects the frame can render", frame.max_rendered)));
    }
    let desc = |text: &Option<String>, what: &str, out: &mut Vec<Violation>| {
        if let Some(t) = text
            && t.len() + 1 > 64
        {
            out.push(v("ANNEXC.DESCRIPTION", format!("{what}: AudioDescriptionText of {} bytes plus the terminator exceeds 64", t.len())));
        }
    };
    for b in &frame.beds {
        walk_beds(std::slice::from_ref(b), &mut |bed| {
            desc(&bed.description.text, &format!("BedDefinition {}", bed.meta_id), out);
            let mut seen: Vec<u32> = Vec::new();
            for c in &bed.channels {
                if seen.contains(&c.id) {
                    out.push(v("BED.CHANNELID", format!("BedDefinition {} uses ChannelID {:#x} twice", bed.meta_id, c.id)));
                }
                seen.push(c.id);
            }
            if bed.beds.iter().any(|c| !c.beds.is_empty()) {
                out.push(v("ANNEXC.HIERARCHY", format!("a Child of BedDefinition {} has a Child BedDefinition", bed.meta_id)));
            }
            let envs = environments(frame);
            if envs.iter().any(|&e| bed.remaps.iter().filter(|r| active(Some(r.use_case), e)).count() > 1) {
                out.push(v("ANNEXC.REMAPS", format!("BedDefinition {}: more than one BedRemap can be Activated at once", bed.meta_id)));
            }
            if envs.iter().any(|&e| bed.remaps.iter().any(|r| active(Some(r.use_case), e)) && bed.beds.iter().any(|c| active(c.use_case, e))) {
                out.push(v("ANNEXC.BED_REMAP", format!("BedDefinition {}: a child Bed and a BedRemap can be Activated at once", bed.meta_id)));
            }
        });
    }
    walk_objects(&frame.objects, &mut |o| {
        desc(&o.description.text, &format!("ObjectDefinition {}", o.meta_id), out);
        if o.objects.iter().any(|c| !c.objects.is_empty()) {
            out.push(v("ANNEXC.HIERARCHY", format!("a Child of ObjectDefinition {} has a Child ObjectDefinition", o.meta_id)));
        }
    });
}

/// Constraints both track-file profiles share: constant essence parameters, 24 bits, rates of
/// the published standard.
fn track_file(frame: &Frame, out: &mut Vec<Violation>) {
    if frame.bit_depth != 24 {
        out.push(v("PROFILE.BITDEPTH", format!("bit depth {} instead of 24", frame.bit_depth)));
    }
    if !is_published_rate(frame.frame_rate) {
        out.push(v("PROFILE.FRAMERATE", "29.97 and 59.94 exist only in the draft of the next revision, not in ST 2098-2:2022"));
    }
}

/// ST 429-18 clause 7.2.
fn dcp(frame: &Frame, out: &mut Vec<Violation>) {
    track_file(frame, out);
    if frame.audio.iter().any(|a| a.coding == Coding::Pcm) {
        out.push(v("PROFILE.CODING", "AudioDataPCM in a DCP IAB track file; AudioDataDLC is required (ST 429-18 7.2.2)"));
    }
    if !frame.user_data.is_empty() {
        out.push(v("PROFILE.USERDATA", "UserData elements are not allowed (ST 429-18 7.2.5)"));
    }
    let bad_use = |u: u8| (0x30..=0xFE).contains(&u);
    let mut use_bad = false;
    let mut chan_bad = false;
    walk_beds(&frame.beds, &mut |b| {
        use_bad |= b.use_case.is_some_and(bad_use) || b.remaps.iter().any(|r| bad_use(r.use_case));
        chan_bad |= b.channels.iter().any(|c| c.id > 0x7F);
        for r in &b.remaps {
            chan_bad |= r.blocks.iter().flatten().any(|blk| blk.destinations.iter().any(|&d| d > 0x7F));
        }
    });
    walk_objects(&frame.objects, &mut |o| use_bad |= o.use_case.is_some_and(bad_use));
    if use_bad {
        out.push(v("PROFILE.USECASE", "UseCase 0x30 to 0xFE is not allowed in a DCP (ST 429-18 7.2.6)"));
    }
    if chan_bad {
        out.push(v("PROFILE.CHANNELID", "ChannelID above 0x7F is not allowed in a DCP (ST 429-18 7.2.7)"));
    }
}

/// ST 2067-201 clause 5.6.
fn imf(frame: &Frame, out: &mut Vec<Violation>) {
    track_file(frame, out);
    if frame.audio.iter().any(|a| a.coding == Coding::Dlc) {
        out.push(v("PROFILE.CODING", "AudioDataDLC in an IMF IAB track file; only AudioDataPCM is allowed (ST 2067-201 5.6.1)"));
    }
    let (mut remap, mut conditional, mut children) = (false, false, false);
    walk_beds(&frame.beds, &mut |b| {
        remap |= !b.remaps.is_empty();
        conditional |= b.use_case.is_some_and(|u| u != use_case::ALWAYS);
        children |= !b.beds.is_empty();
    });
    walk_objects(&frame.objects, &mut |o| {
        conditional |= o.use_case.is_some_and(|u| u != use_case::ALWAYS);
        children |= !o.objects.is_empty();
    });
    if remap {
        out.push(v("PROFILE.REMAP", "BedRemap is not allowed in an IMF (ST 2067-201 5.6.2.2)"));
    }
    if conditional {
        out.push(v("PROFILE.CONDITIONAL", "conditional Beds and Objects need UseCase 0xFF in an IMF (ST 2067-201 5.6.2.3)"));
    }
    if children {
        out.push(v("PROFILE.CHILDREN", "Child elements of BedDefinition and ObjectDefinition are not allowed in an IMF (ST 2067-201 5.6.2.1)"));
    }
}

/// The nine zones of ObjectZoneDefinition (ST 2098-2 Table 24) in the order of Doc 15 5.5:
/// screen left, centre, screen right, left wall, right wall, rear left, rear right, overhead
/// left, overhead right. The sets Doc 15 allows (1a, 1b, 2a, 2b, 3a, 3b, 4a, 4b, 5a, 5b, 6).
pub const P1_ZONE_SETS: [[bool; 9]; 11] = {
    const T: bool = true;
    const F: bool = false;
    [
        [T, T, T, T, T, F, F, T, T],
        [T, T, T, T, T, F, F, F, F],
        [T, T, T, F, F, T, T, T, T],
        [T, T, T, F, F, T, T, F, F],
        [F, T, F, F, F, T, T, T, T],
        [F, T, F, F, F, T, T, F, F],
        [T, T, T, F, F, F, F, T, T],
        [T, T, T, F, F, F, F, F, F],
        [F, F, F, T, T, T, T, T, T],
        [F, F, F, T, T, T, T, F, F],
        [T, T, T, T, T, T, T, F, F],
    ]
};

/// The ChannelIDs Doc 15 B2 allows in the single Bed: L C R Lss Lrs Rrs Rss Lts Rts LFE.
pub const P1_CHANNELS: [u32; 10] = [0x0, 0x2, 0x4, 0x5, 0x7, 0x8, 0x9, 0xB, 0xC, 0xD];

/// ISDCF Doc 15 clause 5 (on top of the DCP rules).
fn profile1(frame: &Frame, out: &mut Vec<Violation>) {
    if frame.sample_rate != 48_000 {
        out.push(v("P1.SAMPLERATE", "sample rate must be 48 kHz (Doc 15 5.1.1)"));
    }
    if !matches!(frame.frame_rate, FrameRate::R24 | FrameRate::R25 | FrameRate::R30 | FrameRate::R48 | FrameRate::R50 | FrameRate::R60) {
        out.push(v("P1.FRAMERATE", "frame rate must be 24, 25, 30, 48, 50 or 60 (Doc 15 5.1.2)"));
    }
    if frame.beds.len() > 1 {
        out.push(v("P1.BEDS", "at most one Bed per frame (Doc 15 5.1.4, B7)"));
    }
    let bed_channels: usize = frame.beds.iter().map(|b| b.channels.len()).sum();
    if bed_channels > 10 {
        out.push(v("P1.BEDCHANNELS", format!("{bed_channels} Bed channels, at most 10 (Doc 15 5.1.3a)")));
    }
    if frame.objects.len() > 118 {
        out.push(v("P1.OBJECTS", format!("{} Objects, at most 118 (Doc 15 5.1.3b, O7)", frame.objects.len())));
    }
    if frame.max_rendered > 128 {
        out.push(v("P1.MAXRENDERED", "MaxRendered above 128 (Doc 15 5.1.3c)"));
    }
    if frame.authoring_tool.is_some() {
        out.push(v("P1.AUTHORING", "AuthoringToolInfo is not allowed (Doc 15 IM2)"));
    }
    if !frame.user_data.is_empty() {
        out.push(v("P1.USERDATA", "UserData is not allowed (Doc 15 IM3)"));
    }
    if frame.audio.iter().any(|a| a.id > 0xFFFF) {
        out.push(v("P1.IDS", "AudioDataID above 0xFFFF (Doc 15 IM4)"));
    }
    walk_beds(&frame.beds, &mut |b| {
        if b.meta_id > 0xFFFF {
            out.push(v("P1.IDS", "MetaID above 0xFFFF (Doc 15 IM5)"));
        }
        if !b.beds.is_empty() {
            out.push(v("P1.CHILDREN", "BedDefinition has Children (Doc 15 B1)"));
        }
        if !b.remaps.is_empty() {
            out.push(v("P1.REMAP", "BedRemap is not allowed (Doc 15 B5)"));
        }
        if b.use_case.is_some_and(|u| u != use_case::ALWAYS) {
            out.push(v("P1.CONDITIONAL", "a conditional Bed needs UseCase 0xFF (Doc 15 B4)"));
        }
        for c in &b.channels {
            if !P1_CHANNELS.contains(&c.id) {
                out.push(v("P1.CHANNELS", format!("ChannelID {:#x} is not among the channels of Doc 15 B2", c.id)));
            }
            if c.gain != Gain::Unity {
                out.push(v("P1.BEDGAIN", "Bed channel gain must use prefix 0 (Doc 15 B3)"));
            }
            if c.decorrelation.is_some() {
                out.push(v("P1.DECOR", "Bed channel decorrelation is not allowed (Doc 15 B6)"));
            }
        }
    });
    walk_objects(&frame.objects, &mut |o| {
        if o.meta_id > 118 {
            out.push(v("P1.OBJECT_METAID", format!("Object MetaID {} above 118 (Doc 15 O1)", o.meta_id)));
        }
        if !o.objects.is_empty() {
            out.push(v("P1.CHILDREN", "ObjectDefinition has Children (Doc 15 O1)"));
        }
        if o.use_case.is_some_and(|u| u != use_case::ALWAYS) {
            out.push(v("P1.CONDITIONAL", "a conditional Object needs UseCase 0xFF (Doc 15 O9)"));
        }
        if o.zones19.is_some() {
            out.push(v("P1.ZONES19", "ObjectZoneDefinition19 is not allowed (Doc 15 O3)"));
        }
        for p in o.pan.iter().flatten() {
            if matches!(p.snap, Snap::On(Some(_))) {
                out.push(v("P1.SNAP", "an explicit snap tolerance is not allowed (Doc 15 O2)"));
            }
            if p.gain != Gain::Unity {
                out.push(v("P1.OBJECTGAIN", "Object gain must use prefix 0 (Doc 15 O5)"));
            }
            if !matches!(p.spread, Spread::OneD(_)) {
                out.push(v("P1.SPREAD", "ObjectSpreadMode must be OBJECT_SPREAD_1D (Doc 15 O6)"));
            }
            if matches!(p.decorrelation, Decorrelation::Coef(_)) {
                out.push(v("P1.DECOR", "ObjectDecorCoef is not allowed (Doc 15 O8)"));
            }
            if let Some(z) = &p.zones {
                if z.iter().any(|g| matches!(g, ZoneGain::Code(_))) {
                    out.push(v("P1.ZONEGAIN", "ZoneGainPrefix must be 0 or 1 (Doc 15 O4)"));
                } else {
                    let set: Vec<bool> = z.iter().map(|g| *g == ZoneGain::Unity).collect();
                    if !P1_ZONE_SETS.iter().any(|s| s[..] == set[..]) {
                        out.push(v("P1.ZONESET", "the zone gains are not one of the sets of Doc 15 5.5"));
                    }
                }
            }
        }
    });
}

/// Every violation of `frame` for `profile`, in the order the clauses are checked.
pub fn check(frame: &Frame, profile: Profile) -> Vec<Violation> {
    let mut out = Vec::new();
    bitstream(frame, &mut out);
    match profile {
        Profile::Bitstream => {}
        Profile::Dcp => dcp(frame, &mut out),
        Profile::DcpProfile1 => {
            dcp(frame, &mut out);
            profile1(frame, &mut out);
        }
        Profile::Imf => imf(frame, &mut out),
    }
    out
}

/// Constraints between the frames of one track (ST 429-18 7.2.1, ST 2067-201 5.6 and 5.6.2.1):
/// frame rate, bit depth and sample rate stay constant, and the Beds keep their MetaIDs, UseCases
/// and ChannelIDs.
pub fn check_sequence(frames: &[Frame]) -> Vec<Violation> {
    let mut out = Vec::new();
    let Some(first) = frames.first() else { return out };
    for (i, f) in frames.iter().enumerate().skip(1) {
        if f.frame_rate != first.frame_rate {
            out.push(v("SEQ.FRAMERATE", format!("frame {i} changes the frame rate")));
        }
        if f.bit_depth != first.bit_depth {
            out.push(v("SEQ.BITDEPTH", format!("frame {i} changes the bit depth")));
        }
        if f.sample_rate != first.sample_rate {
            out.push(v("SEQ.SAMPLERATE", format!("frame {i} changes the sample rate")));
        }
        let shape = |fr: &Frame| -> Vec<(u32, Option<u8>, Vec<u32>)> {
            fr.beds.iter().map(|b| (b.meta_id, b.use_case, b.channels.iter().map(|c| c.id).collect())).collect()
        };
        if shape(f) != shape(first) {
            out.push(v("SEQ.BEDS", format!("frame {i} changes the Beds (MetaID, UseCase or ChannelIDs)")));
        }
    }
    out
}
