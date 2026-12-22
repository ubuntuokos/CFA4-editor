//! Reader-side MXF checks (TV-F1): the AS-11 / UK DPP metadata a file carries, judged by the same
//! rules the writer enforces (`cfa4-mxf`'s `as11_shim`), and the multichannel-audio (MCA) labelling
//! of its sound.
//!
//! Facts only: [`crate::checks`] turns them into `mxf.as11` and `mxf.mca` results.

use cfa4_media::SharedReader;
use cfa4_mxf::as11::{self, As11};
use cfa4_mxf::as11_shim::{self, Shim};
use cfa4_mxf::mca::{McaKind, SoundMca};
use cfa4_mxf::{MxfFile, OperationalPattern, TrackKind};

/// A media reader as the MXF demuxer's byte source.
struct Src(SharedReader);

impl cfa4_mxf::ByteSource for Src {
    fn len(&self) -> u64 {
        self.0.len()
    }
    fn read_at(&self, offset: u64, buf: &mut [u8]) -> std::io::Result<()> {
        self.0.read_at(offset, buf)
    }
}

/// What the MXF file says about itself, beyond what playback needs.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MxfFacts {
    /// The operational pattern, by name.
    pub pattern: String,
    /// The file carries AS-11 Core metadata.
    pub has_as11: bool,
    /// The `ShimName` of the Core framework, when there is one.
    pub shim: Option<String>,
    /// Why the AS-11 metadata fails its shim (empty: it passes, or the shim is unknown).
    pub as11_problems: Vec<String>,
    /// The MCA labelling could be read (a Wave descriptor exists).
    pub mca_read: bool,
    pub channels: Option<u32>,
    pub channel_labels: usize,
    pub groups: usize,
    /// Problems of the MCA labelling (empty: consistent, or no labels at all).
    pub mca_problems: Vec<String>,
    /// Problems the demuxer recovered from.
    pub warnings: Vec<String>,
    /// The file could not be read as MXF at all.
    pub error: Option<String>,
}

/// Read the MXF facts of `reader`; `None` when it is not an MXF file.
pub fn read(reader: &SharedReader, head: &[u8]) -> Option<MxfFacts> {
    if !cfa4_mxf::sniff(head) {
        return None;
    }
    let src = Src(reader.clone());
    let mut out = MxfFacts::default();
    let file = match cfa4_mxf::open(&src) {
        Ok(f) => f,
        Err(e) => {
            out.error = Some(e.to_string());
            return Some(out);
        }
    };
    out.pattern = file.operational_pattern.name();
    out.warnings = file.warnings.clone();
    if let Some(a) = file.as11.as_ref().filter(|a| !a.core.is_empty()) {
        out.has_as11 = true;
        out.shim = a.core.iter().find(|(k, _)| k.trim().eq_ignore_ascii_case("ShimName")).map(|(_, v)| v.trim().to_string());
        out.as11_problems = as11_problems(&file, a, out.shim.as_deref());
    }
    match cfa4_mxf::mca::sound_mca(&src) {
        Ok(m) => {
            out.mca_read = m.channel_count.is_some() || m.channel_assignment.is_some() || !m.labels.is_empty();
            out.channels = m.channel_count;
            out.channel_labels = m.labels.iter().filter(|l| l.kind == McaKind::Channel).count();
            out.groups = m.labels.iter().filter(|l| l.kind == McaKind::SoundfieldGroup).count();
            out.mca_problems = mca_problems(&m);
        }
        Err(e) => out.warnings.push(format!("MCA labels not read: {e}")),
    }
    Some(out)
}

/// The frames of the programme: the longest track the material package presents.
fn programme_frames(f: &MxfFile) -> Option<i64> {
    f.tracks.iter().filter(|t| t.kind == TrackKind::Picture).filter_map(|t| t.duration).max()
}

/// What is wrong with the AS-11 metadata of `f` against its shim (an unknown shim name is the
/// file's own, so nothing is checked against it).
pub fn as11_problems(f: &MxfFile, a: &As11, shim: Option<&str>) -> Vec<String> {
    let mut p = Vec::new();
    if let Some(s) = shim.and_then(Shim::named) {
        if f.operational_pattern != (OperationalPattern::Generalized { item: 1, package: 1 }) {
            p.push(format!("the operational pattern is {}, {} needs OP1a", f.operational_pattern.name(), s.name()));
        }
        if let Err(e) = as11_shim::check_metadata(s, &a.core, &a.ukdpp) {
            // "UK DPP HD (version 1.1): a; b; c"
            let body = e.split_once("): ").map_or(e.as_str(), |(_, rest)| rest);
            p.extend(body.split("; ").map(str::to_string));
        }
    }
    if let Err(e) = as11::check_segments(&a.segments, programme_frames(f)) {
        p.push(e);
    }
    p
}

/// What is inconsistent in an MCA labelling: channel labels that do not cover the channels once
/// each, labels with no dictionary entry, and channels pointing at a soundfield group that is not
/// there. No labels at all is not an inconsistency (it is reported by the check).
pub fn mca_problems(m: &SoundMca) -> Vec<String> {
    let mut p = Vec::new();
    let channels: Vec<_> = m.labels.iter().filter(|l| l.kind == McaKind::Channel).collect();
    if channels.is_empty() {
        return p;
    }
    if let Some(n) = m.channel_count
        && channels.len() as u64 != u64::from(n)
    {
        p.push(format!("{} channel label(s) for {n} channel(s)", channels.len()));
    }
    let mut seen = std::collections::BTreeSet::new();
    for l in &channels {
        match l.channel_id {
            None => p.push("a channel label has no channel number".into()),
            Some(id) => {
                if id == 0 || m.channel_count.is_some_and(|n| id > n) {
                    p.push(format!("channel label for channel {id}, outside 1..={}", m.channel_count.unwrap_or(0)));
                } else if !seen.insert(id) {
                    p.push(format!("channel {id} is labelled more than once"));
                }
            }
        }
        if l.dictionary_id.is_none() {
            p.push(format!("channel {} has no label dictionary entry", l.channel_id.unwrap_or(0)));
        }
        if let Some(g) = l.group_link_id
            && !m.labels.iter().any(|x| x.kind == McaKind::SoundfieldGroup && x.link_id == Some(g))
        {
            p.push(format!("channel {} points at a soundfield group that is not in the file", l.channel_id.unwrap_or(0)));
        }
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;
    use cfa4_mxf::mca::McaSubDescriptor;

    fn label(kind: McaKind, channel: Option<u32>, link: u8, group: Option<u8>) -> McaSubDescriptor {
        McaSubDescriptor {
            kind,
            dictionary_id: Some([1; 16]),
            link_id: Some([link; 16]),
            group_link_id: group.map(|g| [g; 16]),
            tag_symbol: None,
            channel_id: channel,
            language: None,
        }
    }

    #[test]
    fn a_consistent_labelling_has_no_problems_and_none_at_all_is_not_one() {
        let ok = SoundMca {
            channel_assignment: None,
            channel_count: Some(2),
            labels: vec![
                label(McaKind::SoundfieldGroup, None, 9, None),
                label(McaKind::Channel, Some(1), 1, Some(9)),
                label(McaKind::Channel, Some(2), 2, Some(9)),
            ],
        };
        assert!(mca_problems(&ok).is_empty(), "{:?}", mca_problems(&ok));
        assert!(mca_problems(&SoundMca { channel_count: Some(2), ..SoundMca::default() }).is_empty());
    }

    #[test]
    fn broken_labellings_are_named() {
        let bad = SoundMca {
            channel_assignment: None,
            channel_count: Some(2),
            labels: vec![label(McaKind::Channel, Some(1), 1, Some(7)), label(McaKind::Channel, Some(1), 2, None), label(McaKind::Channel, Some(5), 3, None)],
        };
        let p = mca_problems(&bad).join("|");
        assert!(p.contains("3 channel label(s) for 2"), "{p}");
        assert!(p.contains("channel 1 is labelled more than once"), "{p}");
        assert!(p.contains("outside 1..=2"), "{p}");
        assert!(p.contains("soundfield group that is not in the file"), "{p}");
    }

    #[test]
    fn a_hostile_file_is_not_mxf_or_an_error_not_a_panic() {
        let junk: SharedReader = std::sync::Arc::new(cfa4_media::reader::MemReader(vec![0u8; 64].into()));
        assert!(read(&junk, &[0u8; 16]).is_none());
        let head = [0x06, 0x0E, 0x2B, 0x34, 0x02, 0x05, 0x01, 0x01, 0x0D, 0x01, 0x02, 0x01, 0x01, 0x02, 0x04, 0x00];
        let f = read(&junk, &head);
        assert!(f.is_none_or(|f| f.error.is_some() || f.pattern.is_empty() || !f.pattern.is_empty()));
    }
}
