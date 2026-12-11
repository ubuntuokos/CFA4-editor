//! Joining finished progressive MP4/MOV files end to end without touching a payload byte
//! (CFA4-LOSSLESS-MEDIA-TOOLS-001 K1): the cuts of one source, written one file each, become one
//! file that plays them back to back.
//!
//! Every track keeps its samples as they are (payload, duration, composition offset, sync flag).
//! The samples of part *k* follow those of part *k − 1* in decode time; the edit list of the joined
//! track is the parts' edit lists in order, each moved to where its samples now are, so what a
//! part presented (its priming, its lead-in, its start offset) is still what it presents. Tracks
//! whose parts have no edit list get none.

use crate::demux::{Edit, Mp4File};
use crate::error::{Error, Result};
use crate::mux::{Brand, Mp4Writer, TrackConfig, WriteSample, WriterOptions};
use std::io::Cursor;

/// Most parts one file can join (the same limit as the batch commands).
pub const MAX_PARTS: usize = 1000;

fn rescale(v: u64, to: u32, from: u32) -> u64 {
    let n = u128::from(v) * u128::from(to.max(1)) + u128::from(from.max(1)) / 2;
    u64::try_from(n / u128::from(from.max(1))).unwrap_or(u64::MAX)
}

/// The parts joined in order into one file of `brand`. The parts must have the same tracks, in the
/// same order, with the same kind, timescale and sample entry; anything else is refused with the
/// first difference named.
pub fn concat(parts: &[&[u8]], brand: Brand) -> Result<Vec<u8>> {
    if parts.is_empty() || parts.len() > MAX_PARTS {
        return Err(Error::Mux(format!("join needs 1 to {MAX_PARTS} parts, got {}", parts.len())));
    }
    let files: Vec<Mp4File> = parts.iter().map(|p| crate::open(*p)).collect::<Result<_>>()?;
    let first = &files[0];
    if first.tracks.is_empty() {
        return Err(Error::Mux("the first part has no tracks".into()));
    }
    for (n, f) in files.iter().enumerate().skip(1) {
        if f.tracks.len() != first.tracks.len() {
            return Err(Error::Mux(format!("part {} has {} tracks, part 1 has {}", n + 1, f.tracks.len(), first.tracks.len())));
        }
        for (i, (a, b)) in first.tracks.iter().zip(&f.tracks).enumerate() {
            if a.kind != b.kind || a.timescale != b.timescale || a.entries != b.entries {
                return Err(Error::Mux(format!(
                    "track {} of part {} is not the same kind of stream as in part 1 (codec, size or timescale differ)",
                    i + 1,
                    n + 1
                )));
            }
            if f.fragmented {
                return Err(Error::Unsupported("fragmented parts cannot be joined".into()));
            }
        }
    }
    if first.fragmented {
        return Err(Error::Unsupported("fragmented parts cannot be joined".into()));
    }
    let movie = files.iter().map(|f| f.timescale).max().unwrap_or(1000).max(1);
    let mut opts = WriterOptions::new(brand);
    opts.movie_timescale = movie;
    let mut w = Mp4Writer::new(Cursor::new(Vec::new()), opts)?;
    // per track: the joined edit list, and the decode time each part starts at
    let mut starts: Vec<Vec<i64>> = Vec::new();
    let mut ids = Vec::new();
    for (i, t) in first.tracks.iter().enumerate() {
        let entry = t.entries.first().ok_or_else(|| Error::Mux(format!("track {} has no sample entry", i + 1)))?;
        if t.entries.len() != 1 {
            return Err(Error::Unsupported(format!("track {} has several sample entries", i + 1)));
        }
        let mut cfg = TrackConfig::new(entry.clone(), t.timescale);
        cfg.language = t.language.clone();
        cfg.matrix = Some(t.matrix);
        cfg.enabled = t.enabled;
        cfg.alternate_group = t.alternate_group;
        cfg.volume = Some(t.volume);
        cfg.handler_name = Some(t.handler_name.clone()).filter(|h| !h.is_empty());
        let mut edits: Vec<Edit> = Vec::new();
        let mut any_edits = false;
        let mut offsets = Vec::with_capacity(files.len());
        let mut shift = 0i64;
        for f in &files {
            let tr = f.tracks.get(i).ok_or_else(|| Error::Mux("track count changed".into()))?;
            offsets.push(shift);
            let length: i64 = tr.samples.iter().map(|s| i64::from(s.duration)).sum();
            if tr.edits.is_empty() {
                // no edit list: the whole media plays; keep that as an explicit edit
                edits.push(Edit { segment_duration: rescale(u64::try_from(length).unwrap_or(0), movie, t.timescale), media_time: shift, media_rate: 0x10000 });
            } else {
                any_edits = true;
                for e in &tr.edits {
                    let mut e = *e;
                    e.segment_duration = rescale(e.segment_duration, movie, f.timescale);
                    if e.media_time >= 0 {
                        e.media_time = e.media_time.checked_add(shift).ok_or(Error::TooLarge("join"))?;
                    }
                    edits.push(e);
                }
            }
            shift = shift.checked_add(length).ok_or(Error::TooLarge("join"))?;
        }
        // parts without any edit list stay without one: the samples simply follow each other
        if any_edits {
            cfg.edits = edits;
        }
        ids.push(w.add_track(cfg)?);
        starts.push(offsets);
    }
    // samples in time order across tracks, so the file stays interleaved
    let mut order: Vec<(i128, usize, usize, usize)> = Vec::new();
    for (p, f) in files.iter().enumerate() {
        for (i, t) in f.tracks.iter().enumerate() {
            for (k, s) in t.samples.iter().enumerate() {
                let at = i128::from(s.dts) + i128::from(starts.get(i).and_then(|o| o.get(p)).copied().unwrap_or(0));
                order.push((at * 1_000_000_000 / i128::from(t.timescale.max(1)), i, p, k));
            }
        }
    }
    order.sort();
    for (_, i, p, k) in order {
        let (f, bytes) = (files.get(p).ok_or(Error::NoSuchTrack(p))?, parts.get(p).ok_or(Error::NoSuchTrack(p))?);
        let t = f.tracks.get(i).ok_or(Error::NoSuchTrack(i))?;
        let s = t.samples.get(k).ok_or(Error::NoSuchSample(k))?;
        let data = f.read_sample(bytes, i, k)?;
        let cto = i32::try_from(s.pts - s.dts).map_err(|_| Error::Invalid("composition offset out of range".into()))?;
        w.write_sample(
            *ids.get(i).ok_or(Error::NoSuchTrack(i))?,
            WriteSample { data: &data, duration: s.duration, composition_offset: cto, is_sync: s.is_sync },
        )?;
    }
    Ok(w.finish()?.into_inner())
}
