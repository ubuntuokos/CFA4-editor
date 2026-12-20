//! The multichannel audio (MCA) labelling of a sound track file (ST 377-4, ST 429-2 Annex A):
//! the channel assignment of the Wave descriptor and its audio channel, soundfield group and
//! group-of-soundfield-groups label sub-descriptors, read from the header partition only.

use crate::klv::{Ul, batch_of, int_of, utf16_of};
use crate::meta::set_type as st;
use crate::peek::header_sets;
use crate::regxml::{RawSet, raw_set};
use crate::source::ByteSource;
use crate::{Error, Result};

/// The kind of an MCA label sub-descriptor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum McaKind {
    /// `AudioChannelLabelSubDescriptor` (0x6B).
    Channel,
    /// `SoundfieldGroupLabelSubDescriptor` (0x6C).
    SoundfieldGroup,
    /// `GroupOfSoundfieldGroupsLabelSubDescriptor` (0x6D).
    GroupOfSoundfieldGroups,
}

/// One MCA label sub-descriptor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct McaSubDescriptor {
    pub kind: McaKind,
    /// `MCALabelDictionaryID`, the label's UL.
    pub dictionary_id: Option<[u8; 16]>,
    /// `MCALinkID`.
    pub link_id: Option<[u8; 16]>,
    /// `SoundfieldGroupLinkID` (a channel's group).
    pub group_link_id: Option<[u8; 16]>,
    pub tag_symbol: Option<String>,
    /// `MCAChannelID`, 1-based (audio channel labels).
    pub channel_id: Option<u32>,
    /// `RFC5646SpokenLanguage`.
    pub language: Option<String>,
}

/// The MCA labelling of a sound track file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SoundMca {
    /// `ChannelAssignment` of the Wave descriptor (ST 429-2 Config 4 is `060e2b34.0401010d.0d010801.0004`…).
    pub channel_assignment: Option<[u8; 16]>,
    /// `ChannelCount` of the Wave descriptor.
    pub channel_count: Option<u32>,
    pub labels: Vec<McaSubDescriptor>,
}

fn dynamic<'a>(s: &'a RawSet, item: &[u8]) -> Option<&'a [u8]> {
    s.props.iter().find_map(|(_, ul, v)| {
        let ul: &Ul = ul.as_ref()?;
        (ul.item_starts_with(item) && ul.0.get(8 + item.len()..).is_some_and(|rest| rest.iter().all(|&b| b == 0))).then_some(v.as_slice())
    })
}

fn bytes16(v: Option<&[u8]>) -> Option<[u8; 16]> {
    v.and_then(|b| b.get(..16)).and_then(|b| <[u8; 16]>::try_from(b).ok())
}

/// The MCA labelling of the file's sound descriptor; empty when it has no Wave descriptor.
pub fn sound_mca(src: &(impl ByteSource + ?Sized)) -> Result<SoundMca> {
    let (_, primer, sets) = header_sets(src)?;
    let raw: Vec<RawSet> = sets.iter().map(|(k, v)| raw_set(*k, v, &primer)).collect();
    let descriptor = raw
        .iter()
        .filter(|s| s.kind == Some(st::SOURCE_PACKAGE))
        .find_map(|p| p.props.iter().find(|(t, _, _)| *t == 0x4701).and_then(|(_, _, v)| bytes16(Some(v))))
        .ok_or_else(|| Error::Invalid("no file package with an essence descriptor".into()))?;
    let mut root = raw.iter().find(|s| s.uid == descriptor).ok_or_else(|| Error::Invalid("the essence descriptor set is missing".into()))?;
    // an OP1a file with picture and sound describes its essence by a Multiple Descriptor: the sound
    // is its (first) Wave descriptor
    if root.kind == Some(st::MULTIPLE_DESCRIPTOR) {
        let parts = root.props.iter().find(|(t, _, _)| *t == 0x3F01).map(|(_, _, v)| batch_of(v)).unwrap_or_default();
        if let Some(wave) =
            parts.iter().filter_map(|r| bytes16(Some(r))).find_map(|uid| raw.iter().find(|s| s.uid == uid && s.kind == Some(st::WAVE_DESCRIPTOR)))
        {
            root = wave;
        }
    }
    let mut out = SoundMca::default();
    if root.kind != Some(st::WAVE_DESCRIPTOR) {
        return Ok(out);
    }
    let prop = |tag: u16| root.props.iter().find(|(t, _, _)| *t == tag).map(|(_, _, v)| v.as_slice());
    out.channel_assignment = bytes16(prop(0x3D32));
    out.channel_count = prop(0x3D07).and_then(|v| int_of(v, false)).and_then(|n| u32::try_from(n).ok());
    // the sub-descriptors batch is a dynamic property (SubDescriptors, 06.01.01.04.06.10)
    let Some(subs) = dynamic(root, &[0x06, 0x01, 0x01, 0x04, 0x06, 0x10]) else { return Ok(out) };
    for r in batch_of(subs) {
        let Some(uid) = bytes16(Some(r)) else { continue };
        let Some(s) = raw.iter().find(|s| s.uid == uid) else { continue };
        let kind = match s.kind {
            Some(0x6B) => McaKind::Channel,
            Some(0x6C) => McaKind::SoundfieldGroup,
            Some(0x6D) => McaKind::GroupOfSoundfieldGroups,
            _ => continue,
        };
        out.labels.push(McaSubDescriptor {
            kind,
            dictionary_id: bytes16(dynamic(s, &[0x01, 0x03, 0x07, 0x01, 0x01])),
            link_id: bytes16(dynamic(s, &[0x01, 0x03, 0x07, 0x01, 0x05])),
            group_link_id: bytes16(dynamic(s, &[0x01, 0x03, 0x07, 0x01, 0x06])),
            tag_symbol: dynamic(s, &[0x01, 0x03, 0x07, 0x01, 0x02]).map(utf16_of),
            channel_id: dynamic(s, &[0x01, 0x03, 0x04, 0x0A]).and_then(|v| int_of(v, false)).and_then(|n| u32::try_from(n).ok()),
            language: dynamic(s, &[0x03, 0x01, 0x01, 0x02, 0x03, 0x15]).map(|v| String::from_utf8_lossy(v).trim_end_matches('\0').to_string()),
        });
    }
    Ok(out)
}
