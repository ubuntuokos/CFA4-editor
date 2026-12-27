//! Recognition of an MGA (Metadata-Guided Audio) sound track of an MXF file, ST 2127-1:2022
//! (CFA4-SMPTE-GAP-002 SZ-E E4): the MGA Sound Element key, the essence container and sound coding
//! labels, and what the header partition says about the MGA Sound Essence Descriptor and its MGA
//! Audio Metadata and MGA Soundfield Group Label sub-descriptors.
//!
//! Reading and passing through only: nothing here writes MGA, and the audio metadata sections
//! (ST 2109, Table 1 and 2 of the standard) are not interpreted. The reader is tested on
//! hand-built header sets because no real MGA MXF file is available as an oracle.

use crate::Result;
use crate::klv::{Ul, batch_of, int_of};
use crate::peek::header_sets;
use crate::regxml::{RawSet, raw_set};
use crate::source::ByteSource;

/// How the MGA Sound Element is wrapped (key byte 15, Table 3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MgaWrapping {
    Frame,
    Clip,
}

/// The first 12 bytes of an MGA Sound Element key follow ST 379-2: `060e2b34.0102.0101.0d010301`
/// (the registry version byte, 8, is not compared), then the sound item type 0x16.
const ELEMENT_PREFIX: [u8; 12] = [0x06, 0x0e, 0x2b, 0x34, 0x01, 0x02, 0x01, 0x00, 0x0d, 0x01, 0x03, 0x01];

/// The MGA Sound Element key's wrapping, `None` for any other key (Table 3).
pub fn element_wrapping(key: &[u8; 16]) -> Option<MgaWrapping> {
    let same = key.iter().zip(&ELEMENT_PREFIX).enumerate().all(|(i, (a, b))| i == 7 || a == b);
    if !same || key[12] != 0x16 {
        return None;
    }
    match key[14] {
        0x0e => Some(MgaWrapping::Frame),
        0x0f => Some(MgaWrapping::Clip),
        _ => None,
    }
}

/// The essence container label of MGA, Table 4: the wrapping it names, ignoring byte 8's version.
pub fn essence_container_wrapping(label: &[u8; 16]) -> Option<MgaWrapping> {
    const BASE: [u8; 14] = [0x06, 0x0e, 0x2b, 0x34, 0x04, 0x01, 0x01, 0x00, 0x0d, 0x01, 0x03, 0x01, 0x02, 0x25];
    let same = label.iter().zip(&BASE).enumerate().all(|(i, (a, b))| i == 7 || a == b) && label[14] == 0;
    match (same, label[15]) {
        (true, 0x01) => Some(MgaWrapping::Frame),
        (true, 0x02) => Some(MgaWrapping::Clip),
        _ => None,
    }
}

/// True for the MGA Audio Essence Uncompressed Sound Coding label of Table 5.
pub fn is_uncompressed_coding(label: &[u8; 16]) -> bool {
    const BASE: [u8; 14] = [0x06, 0x0e, 0x2b, 0x34, 0x04, 0x01, 0x01, 0x00, 0x04, 0x02, 0x02, 0x01, 0x02, 0x01];
    label.iter().zip(&BASE).enumerate().all(|(i, (a, b))| i == 7 || a == b) && label[14] == 0 && label[15] == 0
}

/// The MGA Soundfield label of Table 13 (the value of `MCALabelDictionaryID` with tag symbol `MGASf`).
pub fn is_mga_soundfield_label(label: &[u8; 16]) -> bool {
    const BASE: [u8; 12] = [0x06, 0x0e, 0x2b, 0x34, 0x04, 0x01, 0x01, 0x00, 0x03, 0x02, 0x02, 0x22];
    label.iter().zip(&BASE).enumerate().all(|(i, (a, b))| i == 7 || a == b) && label[12..].iter().all(|&b| b == 0)
}

/// What the `MGAAudioMetadataIdentifier` (Table 2) says the payload array holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MgaMetadataIdentifier {
    /// 0x01: all the ST 2109 payload ULs of the Audio Metadata Pack.
    AudioMetadataPack,
    /// 0x02: the ST 2109 payload UL of one payload.
    Payload,
    /// 0x03: one single payload UL.
    SinglePayload,
    /// Any other value, kept as read.
    Other(u8),
}

impl MgaMetadataIdentifier {
    fn of(v: u8) -> Self {
        match v {
            1 => Self::AudioMetadataPack,
            2 => Self::Payload,
            3 => Self::SinglePayload,
            n => Self::Other(n),
        }
    }
}

/// One MGA Audio Metadata SubDescriptor (Tables 8, 9).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MgaMetadata {
    pub link_id: Option<[u8; 16]>,
    pub index: Option<u8>,
    pub identifier: Option<MgaMetadataIdentifier>,
    pub payload_uls: Vec<[u8; 16]>,
}

/// What the header partition says about the MGA tracks of a file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SoundMga {
    /// The number of MGA Sound Essence Descriptors.
    pub descriptors: usize,
    /// `MGASoundEssenceBlockAlign` of the first descriptor.
    pub block_align: Option<u16>,
    /// `MGASoundEssenceAverageBytesPerSecond` of the first descriptor.
    pub average_bytes_per_second: Option<u32>,
    pub metadata: Vec<MgaMetadata>,
    /// The `MGAMetadataSectionLinkID` of each MGA Soundfield Group Label SubDescriptor.
    pub soundfield_group_section_links: Vec<[u8; 16]>,
}

// set keys, Tables 7, 9 and 11 (byte 8, the registry version, is not compared)
const DESCRIPTOR_SET: [u8; 8] = [0x0d, 0x01, 0x01, 0x01, 0x01, 0x01, 0x81, 0x06];
const METADATA_SET: [u8; 8] = [0x0d, 0x01, 0x01, 0x01, 0x01, 0x01, 0x81, 0x07];
const SOUNDFIELD_SET: [u8; 8] = [0x0d, 0x01, 0x01, 0x01, 0x01, 0x01, 0x81, 0x08];

fn set_is(key: &Ul, item: &[u8; 8]) -> bool {
    key.0[8..] == *item && key.0[4] == 0x02 && key.0[5] == 0x7f
}

fn dynamic<'a>(s: &'a RawSet, item: &[u8]) -> Option<&'a [u8]> {
    s.props.iter().find_map(|(_, ul, v)| {
        let ul = ul.as_ref()?;
        (ul.item_starts_with(item) && ul.0.get(8 + item.len()..).is_some_and(|rest| rest.iter().all(|&b| b == 0))).then_some(v.as_slice())
    })
}

fn bytes16(v: Option<&[u8]>) -> Option<[u8; 16]> {
    v.and_then(|b| b.get(..16)).and_then(|b| <[u8; 16]>::try_from(b).ok())
}

/// The MGA tracks of the file, from the header partition only; empty when the file has none.
pub fn sound_mga(src: &(impl ByteSource + ?Sized)) -> Result<SoundMga> {
    let (_, primer, sets) = header_sets(src)?;
    Ok(mga_of_sets(sets.iter().map(|(k, v)| (*k, raw_set(*k, v, &primer)))))
}

fn mga_of_sets(sets: impl Iterator<Item = (Ul, RawSet)>) -> SoundMga {
    let mut out = SoundMga::default();
    for (key, s) in sets {
        if set_is(&key, &DESCRIPTOR_SET) {
            if out.descriptors == 0 {
                out.block_align = dynamic(&s, &[0x04, 0x02, 0x03, 0x04, 0x01]).and_then(|v| int_of(v, false)).and_then(|n| u16::try_from(n).ok());
                out.average_bytes_per_second = dynamic(&s, &[0x04, 0x02, 0x03, 0x04, 0x02]).and_then(|v| int_of(v, false)).and_then(|n| u32::try_from(n).ok());
            }
            out.descriptors = out.descriptors.saturating_add(1);
        } else if set_is(&key, &METADATA_SET) {
            let index = dynamic(&s, &[0x04, 0x02, 0x03, 0x05, 0x02]).and_then(|v| v.first().copied());
            let identifier = dynamic(&s, &[0x04, 0x02, 0x03, 0x05, 0x03]).and_then(|v| v.first().copied()).map(MgaMetadataIdentifier::of);
            let payload_uls = dynamic(&s, &[0x04, 0x02, 0x03, 0x05, 0x04]).map(batch_of).unwrap_or_default().iter().filter_map(|r| bytes16(Some(r))).collect();
            out.metadata.push(MgaMetadata { link_id: bytes16(dynamic(&s, &[0x04, 0x02, 0x03, 0x05, 0x01])), index, identifier, payload_uls });
        } else if set_is(&key, &SOUNDFIELD_SET)
            && let Some(l) = bytes16(dynamic(&s, &[0x04, 0x02, 0x03, 0x06, 0x01]))
        {
            out.soundfield_group_section_links.push(l);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::panic::catch_unwind;

    fn key(b14: u8) -> [u8; 16] {
        [0x06, 0x0e, 0x2b, 0x34, 0x01, 0x02, 0x01, 0x01, 0x0d, 0x01, 0x03, 0x01, 0x16, 0x02, b14, 0x01]
    }

    #[test]
    fn the_sound_element_key_names_its_wrapping() {
        assert_eq!(element_wrapping(&key(0x0e)), Some(MgaWrapping::Frame));
        assert_eq!(element_wrapping(&key(0x0f)), Some(MgaWrapping::Clip));
        assert_eq!(element_wrapping(&key(0x01)), None);
        let mut k = key(0x0e);
        k[12] = 0x15; // not a sound item
        assert_eq!(element_wrapping(&k), None);
        k = key(0x0e);
        k[7] = 0x7f; // version byte ignored
        assert_eq!(element_wrapping(&k), Some(MgaWrapping::Frame));
        k[9] ^= 1;
        assert_eq!(element_wrapping(&k), None);
    }

    #[test]
    fn the_labels_of_tables_4_5_and_13() {
        let c = |last| [0x06, 0x0e, 0x2b, 0x34, 0x04, 0x01, 0x01, 0x0d, 0x0d, 0x01, 0x03, 0x01, 0x02, 0x25, 0x00, last];
        assert_eq!(essence_container_wrapping(&c(0x01)), Some(MgaWrapping::Frame));
        assert_eq!(essence_container_wrapping(&c(0x02)), Some(MgaWrapping::Clip));
        assert_eq!(essence_container_wrapping(&c(0x00)), None); // the NODE
        let coding = [0x06, 0x0e, 0x2b, 0x34, 0x04, 0x01, 0x01, 0x0d, 0x04, 0x02, 0x02, 0x01, 0x02, 0x01, 0x00, 0x00];
        assert!(is_uncompressed_coding(&coding));
        assert!(!is_uncompressed_coding(&[0u8; 16]));
        let sf = [0x06, 0x0e, 0x2b, 0x34, 0x04, 0x01, 0x01, 0x0d, 0x03, 0x02, 0x02, 0x22, 0, 0, 0, 0];
        assert!(is_mga_soundfield_label(&sf));
        let mut other = sf;
        other[11] = 0x21;
        assert!(!is_mga_soundfield_label(&other));
    }

    fn ul(item: &[u8]) -> Ul {
        let mut b = [0u8; 16];
        b[..8].copy_from_slice(&[0x06, 0x0e, 0x2b, 0x34, 0x01, 0x01, 0x01, 0x0e]);
        b[8..8 + item.len()].copy_from_slice(item);
        Ul(b)
    }

    fn set_key(last: u8) -> Ul {
        Ul([0x06, 0x0e, 0x2b, 0x34, 0x02, 0x7f, 0x01, 0x01, 0x0d, 0x01, 0x01, 0x01, 0x01, 0x01, 0x81, last])
    }

    fn raw(props: Vec<(Ul, Vec<u8>)>) -> RawSet {
        RawSet { kind: None, uid: [0; 16], props: props.into_iter().map(|(u, v)| (0x8001, Some(u), v)).collect() }
    }

    #[test]
    fn the_descriptor_and_the_sub_descriptors_are_read_from_hand_built_sets() {
        let payload = [7u8; 16];
        let mut batch = 1u32.to_be_bytes().to_vec();
        batch.extend_from_slice(&16u32.to_be_bytes());
        batch.extend_from_slice(&payload);
        let sets = vec![
            (set_key(0x06), raw(vec![(ul(&[0x04, 0x02, 0x03, 0x04, 0x01]), vec![0, 8]), (ul(&[0x04, 0x02, 0x03, 0x04, 0x02]), vec![0, 0, 0xbb, 0x80])])),
            (
                set_key(0x07),
                raw(vec![
                    (ul(&[0x04, 0x02, 0x03, 0x05, 0x01]), vec![9u8; 16]),
                    (ul(&[0x04, 0x02, 0x03, 0x05, 0x02]), vec![3]),
                    (ul(&[0x04, 0x02, 0x03, 0x05, 0x03]), vec![2]),
                    (ul(&[0x04, 0x02, 0x03, 0x05, 0x04]), batch),
                ]),
            ),
            (set_key(0x08), raw(vec![(ul(&[0x04, 0x02, 0x03, 0x06, 0x01]), vec![9u8; 16])])),
            (Ul([0u8; 16]), raw(vec![])),
        ];
        let m = mga_of_sets(sets.into_iter());
        assert_eq!(m.descriptors, 1);
        assert_eq!(m.block_align, Some(8));
        assert_eq!(m.average_bytes_per_second, Some(48_000));
        assert_eq!(m.metadata.len(), 1);
        assert_eq!(m.metadata[0].identifier, Some(MgaMetadataIdentifier::Payload));
        assert_eq!(m.metadata[0].index, Some(3));
        assert_eq!(m.metadata[0].payload_uls, vec![payload]);
        assert_eq!(m.soundfield_group_section_links, vec![[9u8; 16]]);
    }

    #[test]
    fn hostile_sets_do_not_panic() {
        let r = catch_unwind(|| {
            let sets = vec![
                (set_key(0x06), raw(vec![(ul(&[0x04, 0x02, 0x03, 0x04, 0x01]), vec![]), (ul(&[0x04, 0x02, 0x03, 0x04, 0x02]), vec![0xff; 40])])),
                (set_key(0x07), raw(vec![(ul(&[0x04, 0x02, 0x03, 0x05, 0x04]), vec![0xff; 9]), (ul(&[0x04, 0x02, 0x03, 0x05, 0x01]), vec![1; 3])])),
                (set_key(0x08), raw(vec![(ul(&[0x04, 0x02, 0x03, 0x06, 0x01]), vec![])])),
            ];
            mga_of_sets(sets.into_iter())
        });
        assert!(r.is_ok());
        assert_eq!(MgaMetadataIdentifier::of(9), MgaMetadataIdentifier::Other(9));
        assert_eq!(element_wrapping(&[0xff; 16]), None);
        assert_eq!(essence_container_wrapping(&[0xff; 16]), None);
    }
}
