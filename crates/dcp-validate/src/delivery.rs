//! ISDCF-07: the delivery notes of ISDCF Doc 14 (digital delivery of DCPs).
//!
//! `DCP.DELIV.001`: an encrypted Interop composition has timed text that is not encrypted. Interop
//! subtitles cannot be encrypted, so such a delivery is less secure than a SMPTE one; this is
//! information for the sender, always a warning.

use cfa4_dcp::{AssetKind, Composition, Standard};

use crate::integrity::{asset_element, at};
use crate::rules::DELIVERY_INTEROP_SUBTITLES;
use crate::{Finding, Status};

fn encrypted_essence(k: AssetKind) -> bool {
    matches!(k, AssetKind::MainPicture | AssetKind::MainStereoscopicPicture | AssetKind::MainSound)
}

fn timed_text(k: AssetKind) -> bool {
    matches!(k, AssetKind::MainSubtitle | AssetKind::MainCaption | AssetKind::MainClosedCaption | AssetKind::ClosedSubtitle)
}

pub(crate) fn interop_subtitles(cpls: &[(String, Composition)]) -> (Vec<Finding>, String) {
    let mut out = Vec::new();
    let mut interop = 0;
    for (path, c) in cpls.iter().filter(|(_, c)| c.standard == Standard::Interop) {
        interop += 1;
        let encrypted = c.reels.iter().flat_map(|r| &r.assets).any(|a| encrypted_essence(a.kind) && a.key_id.is_some());
        if !encrypted {
            continue;
        }
        for (r, reel) in c.reels.iter().enumerate() {
            for a in reel.assets.iter().filter(|a| timed_text(a.kind) && a.key_id.is_none()) {
                out.push(
                    Finding::new(
                        DELIVERY_INTEROP_SUBTITLES,
                        Status::Warning,
                        "the composition is encrypted but its Interop subtitles cannot be, so they travel in the clear (ISDCF Doc 14)",
                    )
                    .at(at(path, asset_element(r, a), Some(a.pos), c.id)),
                );
            }
        }
    }
    (out, format!("{interop} Interop compositions checked for unencrypted subtitles"))
}

#[cfg(test)]
mod tests {
    use cfa4_dcp::{Document, Limits, parse};

    use super::*;

    const KEY: &str = "<KeyId>urn:uuid:11111111-2222-4333-8444-555555555555</KeyId>";

    fn cpl(picture_key: &str, subtitle: bool, ns: &str) -> String {
        let sub = if subtitle {
            "<MainSubtitle><Id>urn:uuid:dddddddd-2222-4333-8444-555555555555</Id><EditRate>24 1</EditRate><IntrinsicDuration>240</IntrinsicDuration><Language>en</Language></MainSubtitle>"
        } else {
            ""
        };
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<CompositionPlaylist xmlns="{ns}"><Id>urn:uuid:aaaaaaaa-2222-4333-8444-555555555555</Id><IssueDate>2010-01-01T00:00:00+00:00</IssueDate><ContentTitleText>T</ContentTitleText><ContentKind>trailer</ContentKind><ReelList><Reel><Id>urn:uuid:bbbbbbbb-2222-4333-8444-555555555555</Id><AssetList><MainPicture><Id>urn:uuid:cccccccc-2222-4333-8444-555555555555</Id><EditRate>24 1</EditRate><IntrinsicDuration>240</IntrinsicDuration>{picture_key}<FrameRate>24 1</FrameRate><ScreenAspectRatio>1.85</ScreenAspectRatio></MainPicture>{sub}</AssetList></Reel></ReelList></CompositionPlaylist>"#
        )
    }

    fn run(text: &str) -> (Vec<Finding>, String) {
        let Ok(Document::Composition(c)) = parse(text, Limits::default()) else { panic!("not a composition") };
        interop_subtitles(&[("CPL.xml".to_string(), c)])
    }

    #[test]
    fn an_encrypted_interop_composition_warns_about_its_clear_subtitles() {
        let (f, summary) = run(&cpl(KEY, true, cfa4_dcp::ns::INTEROP_CPL));
        assert_eq!(f.len(), 1, "{f:?}");
        assert_eq!(f[0].status, Status::Warning);
        assert!(f[0].message.contains("Interop subtitles cannot be"), "{}", f[0].message);
        assert_eq!(summary, "1 Interop compositions checked for unencrypted subtitles");
    }

    #[test]
    fn nothing_to_say_without_encryption_without_subtitles_or_for_smpte() {
        assert!(run(&cpl("", true, cfa4_dcp::ns::INTEROP_CPL)).0.is_empty());
        assert!(run(&cpl(KEY, false, cfa4_dcp::ns::INTEROP_CPL)).0.is_empty());
        let (f, summary) = run(&cpl(KEY, true, cfa4_dcp::ns::SMPTE_CPL));
        assert!(f.is_empty(), "{f:?}");
        assert_eq!(summary, "0 Interop compositions checked for unencrypted subtitles");
    }
}
