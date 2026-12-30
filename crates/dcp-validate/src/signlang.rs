//! ISDCF-10 (first part): `DCP.SLV.001`, the sign language video of a composition is recognised and
//! checked (RDD 52 section 10.3.3 and Annex A, ISDCF Doc 13). Only the carriage is looked at: the
//! `SLVS` channel label, the block header on channel 15, the CPL `Sign Language Video`
//! `ExtensionMetadata` and the sample rate. The VP9 stream is not decoded, and the KDM
//! forensic marking flag (Annex A.5) is a rule of the KDM checks, not of this one.

use std::collections::BTreeMap;

use cfa4_dcp::{AssetKind, Composition, Uuid};
use cfa4_mxf::mca::McaKind;
use cfa4_mxf::{Codec, TrackKind};

use crate::integrity::{Files, asset_element, at};
use crate::media::FileSource;
use crate::rules::SLV_CARRIAGE;
use crate::{Finding, Location, Status, ValidationControl};

/// The `MCALabelDictionaryID` of the sign language video stream (RDD 52 Table 4).
pub(crate) const SLVS_LABEL: [u8; 16] = [0x06, 0x0E, 0x2B, 0x34, 0x04, 0x01, 0x01, 0x0D, 0x0D, 0x0F, 0x03, 0x02, 0x01, 0x01, 0x00, 0x00];
/// The channel of the sign language video (1-based).
const CHANNEL: usize = 15;
/// A PCM block: 2 s of 48 kHz, 3 bytes a sample (Doc 13 section 3.3).
const BLOCK: u32 = 288_000;
const HEADER: usize = 20;
/// Sample frames scanned for the first block header from the entry point: one block.
const SCAN: usize = 96_000;
/// The metadata of the composition (RDD 52 Annex A.4).
const METADATA: &str = "Sign Language Video";
const PROPERTY: &str = "Language Tag";

/// What a channel 15 byte stream says about a sign language block at its start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Block {
    /// No header: the bytes are silence or other audio.
    None,
    /// A header with these lengths (Doc 13 section 3.3).
    Header { vp9: u32, block: u32, ebml: u32, ebml_magic: bool },
}

/// The first block header in `stream` (Doc 13 section 6.2: a robust parser scans for one).
pub(crate) fn find_block(stream: &[u8]) -> Block {
    let be = |b: &[u8]| u32::from_be_bytes([b[0], b[1], b[2], b[3]]);
    let mut i = 0;
    while i + HEADER <= stream.len() {
        if stream[i..i + 4] == [0xFF; 4] && stream[i + 16..i + 20] == [0xFF; 4] {
            let (vp9, block, ebml) = (be(&stream[i + 4..]), be(&stream[i + 8..]), be(&stream[i + 12..]));
            let magic = stream.get(i + HEADER..i + HEADER + 4) == Some(&[0x1A, 0x45, 0xDF, 0xA3]);
            return Block::Header { vp9, block, ebml, ebml_magic: magic };
        }
        i += 1;
    }
    Block::None
}

/// What is wrong with a block header (Doc 13 section 3.3); empty when it is fine.
pub(crate) fn header_problems(vp9: u32, block: u32, ebml: u32, ebml_magic: bool) -> Vec<String> {
    let mut out = Vec::new();
    if block != BLOCK {
        out.push(format!("the block length is {block} bytes, not {BLOCK} (2 s of 48 kHz 24-bit PCM)"));
    }
    if vp9 == 0 || ebml == 0 {
        out.push("the VP9 segment or the EBML header is empty".to_string());
    }
    let used = u64::from(vp9) + u64::from(ebml) + HEADER as u64;
    if used > u64::from(block) {
        out.push(format!("the VP9 segment ({vp9}) and the EBML header ({ebml}) do not fit in a block of {block} bytes"));
    }
    if !ebml_magic {
        out.push("the EBML header does not start with the EBML magic 1A 45 DF A3".to_string());
    }
    out
}

/// The sample frames of channel 15 as the bytes of their 24-bit samples, in storage (little endian)
/// order; `planar` holds the samples scaled to ±1 as `read_pcm` returns them.
fn channel_bytes(samples: &[f32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(samples.len() * 3);
    for s in samples {
        let v = (f64::from(*s) * 8_388_608.0).round().clamp(-8_388_608.0, 8_388_607.0) as i32;
        out.extend_from_slice(&[(v & 0xFF) as u8, ((v >> 8) & 0xFF) as u8, ((v >> 16) & 0xFF) as u8]);
    }
    out
}

/// What was found in one sound track file.
struct Found {
    path: String,
    location: Location,
    /// `SLVS` labels: the channels they are on (`None`: a label without a channel).
    labels: Vec<Option<u32>>,
    channels: u32,
    rate_48k: bool,
    /// The block header on channel 15; `None` when the file was not read (encrypted, or too few channels).
    block: Option<Block>,
}

/// `DCP.SLV.001` for every composition; `None` when cancelled.
pub(crate) fn check(cpls: &[(String, Composition)], files: &Files, control: &ValidationControl) -> Option<(Vec<Finding>, String)> {
    let mut out = Vec::new();
    let mut seen_files: BTreeMap<Uuid, ()> = BTreeMap::new();
    let mut with = 0usize;
    for (cpl, c) in cpls {
        if control.is_cancelled() {
            return None;
        }
        let here = Location::file(cpl.as_str());
        let tag: Option<(Option<String>, Location)> = c.reels.iter().enumerate().find_map(|(r, reel)| {
            reel.assets.iter().find_map(|a| {
                let mut props = a.extension_properties.iter().filter(|p| p.metadata.trim() == METADATA).peekable();
                props.peek()?;
                let value = props.find(|p| p.name.trim() == PROPERTY).map(|p| p.value.trim().to_string());
                Some((value, at(cpl, asset_element(r, a), Some(a.pos), a.id)))
            })
        });
        let mut found: Vec<Found> = Vec::new();
        for (r, reel) in c.reels.iter().enumerate() {
            let Some(a) = reel.assets.iter().find(|a| a.kind == AssetKind::MainSound) else { continue };
            let Some(id) = a.id else { continue };
            let Some((path, file)) = files.get(&id) else { continue };
            if seen_files.insert(id, ()).is_some() {
                continue;
            }
            let Ok(src) = FileSource::open(file) else { continue };
            let Ok(mxf) = cfa4_mxf::open(&src) else { continue };
            let Some(t) = mxf.tracks.first().filter(|t| t.kind == TrackKind::Sound && t.codec == Codec::Pcm) else { continue };
            let Some(s) = &t.sound else { continue };
            let labels = cfa4_mxf::mca::sound_mca(&src)
                .map(|m| {
                    m.labels
                        .iter()
                        .filter(|l| l.kind == McaKind::Channel && (l.dictionary_id == Some(SLVS_LABEL) || l.tag_symbol.as_deref() == Some("SLVS")))
                        .map(|l| l.channel_id)
                        .collect()
                })
                .unwrap_or_default();
            let mut block = None;
            if t.encryption.is_none() && s.channels as usize >= CHANNEL && s.bits == 24 {
                // from the entry point of the reel asset: the first block starts there
                let (num, den) = (i128::from(s.sample_rate.num), i128::from(s.sample_rate.den.max(1)));
                let rate = a.edit_rate.map_or((24, 1), |e| (i128::from(e.num), i128::from(e.den.max(1))));
                let start = i128::from(a.entry_point.unwrap_or(0)) * num * rate.1 / (den * rate.0.max(1));
                let start = u64::try_from(start).unwrap_or(0);
                block = mxf.read_pcm(&src, 0, start, SCAN).ok().and_then(|pcm| pcm.get(CHANNEL - 1).map(|ch| find_block(&channel_bytes(ch))));
            }
            found.push(Found {
                path: path.clone(),
                location: at(cpl, asset_element(r, a), Some(a.pos), a.id),
                labels,
                channels: s.channels,
                rate_48k: s.sample_rate.num > 0 && i64::from(s.sample_rate.num) == 48_000 * i64::from(s.sample_rate.den.max(1)),
                block,
            });
        }
        let carried = found.iter().any(|f| !f.labels.is_empty() || matches!(f.block, Some(Block::Header { .. })));
        if carried {
            with += 1;
        }
        for f in &found {
            let mut push = |st: Status, m: String| out.push(Finding::new(SLV_CARRIAGE, st, m).at(f.location.clone()));
            for l in &f.labels {
                match l {
                    Some(15) => {}
                    Some(ch) => push(Status::Fail, format!("'{}' labels channel {ch} as the sign language video; RDD 52 10.3.3 puts it on channel 15", f.path)),
                    None => push(Status::Fail, format!("'{}' has an SLVS label without a channel id", f.path)),
                }
            }
            let on_15 = f.labels.contains(&Some(15));
            if on_15 && f.channels < 15 {
                push(Status::Fail, format!("'{}' labels channel 15 as the sign language video but has {} channels", f.path, f.channels));
            }
            if (on_15 || matches!(f.block, Some(Block::Header { .. }))) && !f.rate_48k {
                push(Status::Fail, format!("'{}' carries sign language video but is not sampled at 48 kHz (Doc 13 3.1 prohibits 96 kHz)", f.path));
            }
            match &f.block {
                Some(Block::Header { vp9, block, ebml, ebml_magic }) => {
                    for p in header_problems(*vp9, *block, *ebml, *ebml_magic) {
                        push(Status::Fail, format!("'{}': the block header on channel 15: {p}", f.path));
                    }
                    if !on_15 {
                        push(
                            Status::Warning,
                            format!("'{}' carries sign language video blocks on channel 15 but no SLVS channel label (RDD 52 Table 4)", f.path),
                        );
                    }
                }
                Some(Block::None) if on_15 => {
                    push(
                        Status::Fail,
                        format!("'{}' labels channel 15 as the sign language video but its first 2 s from the entry point hold no block header", f.path),
                    );
                }
                _ => {}
            }
        }
        match (&tag, carried) {
            (None, true) => out.push(
                Finding::new(
                    SLV_CARRIAGE,
                    Status::Fail,
                    "the composition carries sign language video but has no \"Sign Language Video\" ExtensionMetadata with a Language Tag (RDD 52 A.4)",
                )
                .at(here),
            ),
            (Some((value, location)), carried) => {
                match value {
                    None => out.push(
                        Finding::new(SLV_CARRIAGE, Status::Fail, "the \"Sign Language Video\" ExtensionMetadata has no Language Tag property")
                            .at(location.clone()),
                    ),
                    Some(v) => {
                        if let Some(reason) = crate::language::problem(v) {
                            out.push(
                                Finding::new(SLV_CARRIAGE, Status::Fail, format!("the sign language tag '{v}' is not a well-formed RFC 5646 tag: {reason}"))
                                    .at(location.clone()),
                            );
                        }
                    }
                }
                if !carried {
                    out.push(
                        Finding::new(
                            SLV_CARRIAGE,
                            Status::Warning,
                            "the composition announces sign language video, but no sound track file carries it on channel 15 (an encrypted file is not read)",
                        )
                        .at(location.clone()),
                    );
                }
            }
            (None, false) => {}
        }
    }
    if out.is_empty()
        && with == 0
        && cpls.iter().all(|(_, c)| c.reels.iter().all(|r| r.assets.iter().all(|a| !a.extension_properties.iter().any(|p| p.metadata.trim() == METADATA))))
    {
        out.push(Finding::new(SLV_CARRIAGE, Status::NotApplicable, "no composition carries sign language video"));
    }
    Some((out, format!("{with} compositions carry sign language video as RDD 52 Annex A asks")))
}
