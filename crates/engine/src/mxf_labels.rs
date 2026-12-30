//! MCA labels and MGA information of an MXF sound track file (ST 377-42, ST 2127-1; plan
//! CFA4-SMPTE-GAP-002 2.4, E4): a read-only command that reads the header partition of a file and
//! lists the audio channel, soundfield group and group-of-soundfield-groups labels with what the
//! ST 377-42 vocabulary says about each, and the MGA tracks the file holds. Nothing in the project
//! changes, and nothing is written. (The live studio side, ST 2127-2, is not part of this.)
//!
//! Command: `mxf.audioLabels`.

use cfa4_mxf::ByteSource;
use cfa4_mxf::mca::{McaKind, SoundMca};
use cfa4_mxf::mca_vocab::{LabelCheck, check};
use cfa4_mxf::mga::{MgaMetadataIdentifier, SoundMga};
use serde_json::{Value, json};

use crate::commands::{CommandSpec, always, bad, str_p};
use crate::{Result, Session};

const CMD: &str = "mxf.audioLabels";
/// The labels listed at most: a hostile file may name many sub-descriptors.
const MAX_LABELS: usize = 4096;
/// The largest file read whole on a host without random access.
const MAX_WHOLE_FILE: u64 = 64 << 20;

/// The host's random-access reader as an MXF byte source.
struct Reader(cfa4_media::SharedReader);

impl ByteSource for Reader {
    fn len(&self) -> u64 {
        self.0.len()
    }
    fn read_at(&self, offset: u64, buf: &mut [u8]) -> std::io::Result<()> {
        self.0.read_at(offset, buf)
    }
}

fn hex(ul: &[u8; 16]) -> String {
    ul.iter().map(|b| format!("{b:02x}")).collect()
}

fn kind_name(kind: McaKind) -> &'static str {
    match kind {
        McaKind::Channel => "channel",
        McaKind::SoundfieldGroup => "soundfieldGroup",
        McaKind::GroupOfSoundfieldGroups => "groupOfSoundfieldGroups",
    }
}

fn identifier_name(id: MgaMetadataIdentifier) -> String {
    match id {
        MgaMetadataIdentifier::AudioMetadataPack => "audioMetadataPack".into(),
        MgaMetadataIdentifier::Payload => "payload".into(),
        MgaMetadataIdentifier::SinglePayload => "singlePayload".into(),
        MgaMetadataIdentifier::Other(n) => format!("other:{n}"),
    }
}

/// The answer for what the two readers found.
fn report(mca: &SoundMca, mga: &SoundMga) -> Value {
    let labels: Vec<Value> = mca
        .labels
        .iter()
        .take(MAX_LABELS)
        .map(|l| {
            let (status, registered) = match l.dictionary_id.map(|ul| check(l.kind, &ul)) {
                Some(LabelCheck::Known(r)) => ("known", Some(r.registered)),
                Some(LabelCheck::WrongKind(r)) => ("wrongKind", Some(r.registered)),
                Some(LabelCheck::NotInVocabulary) => ("notInVocabulary", None),
                None => ("noLabel", None),
            };
            json!({
                "kind": kind_name(l.kind),
                "tagSymbol": l.tag_symbol,
                "channelId": l.channel_id,
                "language": l.language,
                "dictionaryId": l.dictionary_id.as_ref().map(hex),
                "status": status,
                "registered": registered,
            })
        })
        .collect();
    let metadata: Vec<Value> = mga
        .metadata
        .iter()
        .take(MAX_LABELS)
        .map(|m| json!({"index": m.index, "identifier": m.identifier.map(identifier_name), "payloads": m.payload_uls.len()}))
        .collect();
    json!({
        "channelCount": mca.channel_count,
        "channelAssignment": mca.channel_assignment.as_ref().map(hex),
        "labels": labels,
        "mga": {
            "descriptors": mga.descriptors,
            "blockAlign": mga.block_align,
            "averageBytesPerSecond": mga.average_bytes_per_second,
            "metadata": metadata,
            "soundfieldGroups": mga.soundfield_group_section_links.len(),
        },
    })
}

fn run(s: &mut Session, p: &Value) -> Result<Value> {
    let path = str_p(p, "path").ok_or_else(|| bad(CMD, "path is required"))?;
    let src: Box<dyn ByteSource> = match s.services.reader(path) {
        Some(Ok(r)) => Box::new(Reader(r)),
        Some(Err(e)) => return Err(bad(CMD, format!("path: {e}"))),
        // hosts without random access: only a file that fits the bound is read whole
        None => Box::new(s.services.read_file_bounded(path, MAX_WHOLE_FILE).map_err(|e| bad(CMD, format!("path: {e}")))?),
    };
    let mca = cfa4_mxf::mca::sound_mca(src.as_ref()).map_err(|e| bad(CMD, e.to_string()))?;
    let mga = cfa4_mxf::mga::sound_mga(src.as_ref()).map_err(|e| bad(CMD, e.to_string()))?;
    Ok(report(&mca, &mga))
}

pub(crate) fn commands() -> Vec<CommandSpec> {
    vec![CommandSpec {
        id: CMD,
        label: "MCA / MGA Labels…",
        menu: &[],
        shortcut: None,
        params: r#"{"path":str}"#,
        enabled: always,
        run,
        journal: false,
        named: crate::commands::NamedKeys::NONE,
    }]
}

#[cfg(test)]
mod tests {
    use super::*;
    use cfa4_mxf::mca::McaSubDescriptor;
    use cfa4_mxf::mca_vocab::LABELS;
    use cfa4_mxf::mga::MgaMetadata;

    fn sub(kind: McaKind, ul: Option<[u8; 16]>) -> McaSubDescriptor {
        McaSubDescriptor {
            kind,
            dictionary_id: ul,
            link_id: None,
            group_link_id: None,
            tag_symbol: Some("Lh".into()),
            channel_id: Some(1),
            language: Some("en".into()),
        }
    }

    #[test]
    fn the_labels_are_checked_against_the_vocabulary() {
        let known = LABELS.iter().find(|l| l.kind == McaKind::Channel).unwrap();
        let mca = SoundMca {
            channel_assignment: Some([1; 16]),
            channel_count: Some(2),
            labels: vec![
                sub(McaKind::Channel, Some(known.ul)),
                sub(McaKind::SoundfieldGroup, Some(known.ul)),
                sub(McaKind::Channel, Some([9; 16])),
                sub(McaKind::Channel, None),
            ],
        };
        let mga = SoundMga {
            descriptors: 1,
            block_align: Some(4),
            average_bytes_per_second: Some(192_000),
            metadata: vec![MgaMetadata { link_id: None, index: Some(1), identifier: Some(MgaMetadataIdentifier::Other(9)), payload_uls: vec![[2; 16]] }],
            soundfield_group_section_links: vec![[3; 16]],
        };
        let r = report(&mca, &mga);
        let status: Vec<&str> = r["labels"].as_array().unwrap().iter().map(|l| l["status"].as_str().unwrap()).collect();
        assert_eq!(status, ["known", "wrongKind", "notInVocabulary", "noLabel"], "{r}");
        assert_eq!(r["labels"][0]["registered"], known.registered);
        assert_eq!(r["channelCount"], 2);
        assert_eq!(r["channelAssignment"], "01010101010101010101010101010101");
        assert_eq!(r["mga"]["descriptors"], 1);
        assert_eq!(r["mga"]["metadata"][0]["identifier"], "other:9");
        assert_eq!(r["mga"]["soundfieldGroups"], 1);
    }

    #[test]
    fn a_file_that_is_not_mxf_or_missing_is_an_error_and_never_a_panic() {
        let dir = std::env::temp_dir().join(format!("cfa4-mxf-labels-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let junk = dir.join("junk.mxf");
        std::fs::write(&junk, vec![0x5a; 4096]).unwrap();
        let empty = dir.join("empty.mxf");
        std::fs::write(&empty, b"").unwrap();
        let mut s = Session::default();
        for p in [
            json!({}),
            json!({"path": 5}),
            json!({"path": "/nonexistent/x.mxf"}),
            json!({"path": dir.display().to_string()}),
            json!({"path": junk.display().to_string()}),
            json!({"path": empty.display().to_string()}),
        ] {
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| s.execute(CMD, p.clone())));
            assert!(r.is_ok(), "{p}");
            assert!(r.unwrap().is_err(), "{p} must be refused");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
