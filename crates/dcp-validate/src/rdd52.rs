//! ISDCF-01, part 2: the composition, packing list and encryption rules of SMPTE RDD 52:2020
//! (the Bv2.1 DCP profile), in the `rdd52-bv21` profile only.
//!
//! - `DCP.RDD52.004` (sections 8.1 to 8.5, 8.7): the composition has an `AnnotationText` (should
//!   equal the `ContentTitleText`), timed text tracks have `EntryPoint` 0, every referenced track
//!   file has a `Hash`, a `feature` has the markers `FFEC` and `FFMC`, `FFOC` (should be 1) and
//!   `LFOC` (should be the last reel's duration less one) are present, an encrypted composition is
//!   signed.
//! - `DCP.RDD52.005` (section 9): the packing list has an `AnnotationText`, equal to the
//!   `ContentTitleText` of its only composition, and is signed when the package is encrypted.
//! - `DCP.RDD52.006` (section 10.1): when any track file of a composition is encrypted, all are.
//!
//! Not yet covered (the rest of ISDCF-01): the `CompositionMetadataAsset` fields and
//! `VersionNumber` (8.6), the MIC of encrypted frames (10.1) and one key per reel.

use cfa4_dcp::{AssetKind, Composition, PackingList};

use crate::integrity::{Files, asset_element, at, played};
use crate::media::FileSource;
use crate::rules::*;
use crate::{Finding, Status};

fn timed_text(k: AssetKind) -> bool {
    matches!(k, AssetKind::MainSubtitle | AssetKind::MainCaption | AssetKind::MainClosedCaption | AssetKind::ClosedSubtitle)
}

fn track_file(k: AssetKind) -> bool {
    matches!(
        k,
        AssetKind::MainPicture
            | AssetKind::MainStereoscopicPicture
            | AssetKind::MainSound
            | AssetKind::MainSubtitle
            | AssetKind::MainCaption
            | AssetKind::MainClosedCaption
            | AssetKind::ClosedSubtitle
            | AssetKind::AuxData
    )
}

/// Whether the composition is encrypted in any reel asset.
fn encrypted(c: &Composition) -> bool {
    c.reels.iter().flat_map(|r| &r.assets).any(|a| a.key_id.is_some())
}

/// `DCP.RDD52.004`.
pub(crate) fn compositions(cpls: &[(String, Composition)]) -> (Vec<Finding>, String) {
    let mut out = Vec::new();
    for (path, c) in cpls {
        let add = |out: &mut Vec<Finding>, status: Status, e: Option<String>, m: String| {
            out.push(Finding::new(RDD52_COMPOSITION, status, m).at(at(path, e, None, c.id)))
        };
        match (&c.annotation, &c.content_title) {
            (None, _) => add(&mut out, Status::Fail, Some("AnnotationText".into()), "the composition has no AnnotationText (RDD 52 8.1)".into()),
            (Some(a), Some(t)) if a != t => add(
                &mut out,
                Status::Warning,
                Some("AnnotationText".into()),
                format!("the AnnotationText '{a}' is not the ContentTitleText '{t}' (RDD 52 8.1)"),
            ),
            _ => {}
        }
        for (r, reel) in c.reels.iter().enumerate() {
            for a in &reel.assets {
                if timed_text(a.kind) && a.entry_point != Some(0) {
                    let was = a.entry_point.map_or("absent".to_string(), |e| e.to_string());
                    out.push(
                        Finding::new(RDD52_COMPOSITION, Status::Fail, format!("a timed text track has the EntryPoint {was}; RDD 52 8.3.2 requires 0")).at(at(
                            path,
                            asset_element(r, a),
                            Some(a.pos),
                            c.id,
                        )),
                    );
                }
                if track_file(a.kind) && a.hash.is_none() {
                    out.push(Finding::new(RDD52_COMPOSITION, Status::Fail, "a referenced track file has no Hash (RDD 52 8.4)".to_string()).at(at(
                        path,
                        asset_element(r, a),
                        Some(a.pos),
                        c.id,
                    )));
                }
            }
        }
        let labels: Vec<(&str, Option<u64>, usize)> = c
            .reels
            .iter()
            .enumerate()
            .flat_map(|(r, reel)| {
                reel.assets
                    .iter()
                    .filter(|a| a.kind == AssetKind::MainMarkers)
                    .flat_map(move |a| a.markers.iter().map(move |m| (m.label.as_deref().unwrap_or(""), m.offset, r)))
            })
            .collect();
        let has = |l: &str| labels.iter().any(|m| m.0 == l);
        if c.content_kind.as_deref() == Some("feature") {
            for l in ["FFEC", "FFMC"] {
                if !has(l) {
                    add(&mut out, Status::Fail, None, format!("a feature has no {l} marker (RDD 52 8.5)"));
                }
            }
        }
        for l in ["FFOC", "LFOC"] {
            if !has(l) {
                add(&mut out, Status::Warning, None, format!("the composition has no {l} marker (RDD 52 8.5 says it should)"));
            }
        }
        if let Some((_, Some(o), _)) = labels.iter().find(|m| m.0 == "FFOC")
            && *o != 1
        {
            add(&mut out, Status::Warning, None, format!("FFOC is at {o}; RDD 52 8.5 says the first frame, 1"));
        }
        let last_len = c.reels.last().and_then(|r| r.assets.iter().find(|a| a.kind != AssetKind::MainMarkers && a.edit_rate.is_some()).and_then(played));
        if let (Some((_, Some(o), _)), Some(len)) = (labels.iter().find(|m| m.0 == "LFOC"), last_len)
            && *o + 1 != len
        {
            add(&mut out, Status::Warning, None, format!("LFOC is at {o}; RDD 52 8.5 says one frame less than the last reel's {len}"));
        }
        if encrypted(c) && !c.has_signature {
            add(&mut out, Status::Fail, None, "the composition has encrypted track files but is not signed (RDD 52 8.7)".into());
        }
    }
    (out, format!("{} compositions follow the RDD 52 composition rules", cpls.len()))
}

/// `DCP.RDD52.005`.
pub(crate) fn packing_lists(pkls: &[(String, PackingList)], cpls: &[(String, Composition)]) -> (Vec<Finding>, String) {
    let mut out = Vec::new();
    for (path, p) in pkls {
        let here = |e: Option<String>| at(path, e, None, p.id);
        match &p.annotation {
            None => out.push(Finding::new(RDD52_PACKING_LIST, Status::Fail, "the packing list has no AnnotationText (RDD 52 9.1)").at(here(None))),
            Some(a) => {
                // the packing list's own compositions: the ones whose id one of its assets has
                let own: Vec<&Composition> = cpls.iter().map(|(_, c)| c).filter(|c| c.id.is_some_and(|id| p.assets.iter().any(|x| x.id == Some(id)))).collect();
                if let [only] = own.as_slice()
                    && only.content_title.as_ref().is_some_and(|t| t != a)
                {
                    let t = only.content_title.as_deref().unwrap_or("");
                    let m = format!("the AnnotationText '{a}' is not the ContentTitleText '{t}' of its only composition (RDD 52 9.1)");
                    out.push(Finding::new(RDD52_PACKING_LIST, Status::Fail, m).at(here(None)));
                }
            }
        }
        if cpls.iter().any(|(_, c)| encrypted(c)) && !p.has_signature {
            out.push(
                Finding::new(RDD52_PACKING_LIST, Status::Fail, "the package has encrypted track files but the packing list is not signed (RDD 52 9.2)")
                    .at(here(None)),
            );
        }
    }
    (out, format!("{} packing lists follow the RDD 52 packing list rules", pkls.len()))
}

/// `DCP.RDD52.006`: all track files of a composition are encrypted, or none.
pub(crate) fn encryption(cpls: &[(String, Composition)]) -> (Vec<Finding>, String) {
    let mut out = Vec::new();
    for (path, c) in cpls {
        let files = || c.reels.iter().enumerate().flat_map(|(r, reel)| reel.assets.iter().map(move |a| (r, a))).filter(|(_, a)| track_file(a.kind));
        if !files().any(|(_, a)| a.key_id.is_some()) {
            continue;
        }
        for (r, a) in files().filter(|(_, a)| a.key_id.is_none()) {
            out.push(
                Finding::new(
                    RDD52_ENCRYPTION,
                    Status::Fail,
                    format!("a {:?} is not encrypted, but other track files of the composition are (RDD 52 10.1)", a.kind),
                )
                .at(at(path, asset_element(r, a), Some(a.pos), c.id)),
            );
        }
    }
    (out, format!("{} compositions are encrypted completely or not at all", cpls.len()))
}

/// `DCP.RDD52.007` (section 8.6.1): the composition has a `CompositionMetadataAsset`. Its fields
/// are not yet checked; the reader keeps only the element. (The standard says "the element", not
/// one per reel, so one anywhere in the composition is enough.)
pub(crate) fn metadata(cpls: &[(String, Composition)]) -> (Vec<Finding>, String) {
    let mut out = Vec::new();
    for (path, c) in cpls {
        if !c.reels.iter().flat_map(|r| &r.assets).any(|a| a.kind == AssetKind::CompositionMetadata) {
            out.push(
                Finding::new(RDD52_METADATA, Status::Fail, "the composition has no CompositionMetadataAsset (RDD 52 8.6.1, ST 429-16)")
                    .at(at(path, None, None, c.id)),
            );
        }
    }
    (out, format!("{} compositions have a CompositionMetadataAsset", cpls.len()))
}

/// The soundfield values ST 428-12 permits in a `MainSoundConfiguration`.
const SOUNDFIELDS: &[&str] = &["51", "71", "SDS", "M"];

/// `DCP.RDD52.012` (sections 8.6.2 and 8.6.3, ST 429-16): the `Application` extension metadata of
/// the first reel's `CompositionMetadataAsset` names the `DCP Constraints Profile`
/// `SMPTE-RDD-52:2020-Bv2.1` (a composition that only has an `IAB Profile` property gets a warning),
/// and a `MainSoundConfiguration` has a permitted soundfield, at most 16 channel entries and none
/// twice (`-` marks an unused channel).
pub(crate) fn metadata_fields(cpls: &[(String, Composition)]) -> (Vec<Finding>, String) {
    const PROFILE: &str = "SMPTE-RDD-52:2020-Bv2.1";
    let mut out = Vec::new();
    for (path, c) in cpls {
        let Some((r, a)) =
            c.reels.iter().enumerate().find_map(|(r, reel)| reel.assets.iter().find(|a| a.kind == AssetKind::CompositionMetadata).map(|a| (r, a)))
        else {
            continue; // DCP.RDD52.007 reports the missing asset
        };
        let add = |out: &mut Vec<Finding>, status: Status, m: String| {
            out.push(Finding::new(RDD52_METADATA_FIELDS, status, m).at(at(path, asset_element(r, a), Some(a.pos), c.id)))
        };
        let prop = |name: &str| a.extension_properties.iter().find(|p| p.metadata == "Application" && p.name == name);
        match prop("DCP Constraints Profile") {
            Some(p) if p.value == PROFILE => {}
            Some(p) => add(&mut out, Status::Fail, format!("the DCP Constraints Profile is '{}', RDD 52 Bv2.1 needs '{PROFILE}' (8.6.3)", p.value)),
            None if prop("IAB Profile").is_some() => {
                add(&mut out, Status::Warning, format!("the Application metadata names an IAB Profile but no DCP Constraints Profile '{PROFILE}' (8.6.3)"))
            }
            None => add(&mut out, Status::Fail, format!("the Application ExtensionMetadata has no DCP Constraints Profile '{PROFILE}' (8.6.3)")),
        }
        if let Some(cfg) = a.main_sound_configuration.as_deref() {
            let (field, channels) = cfg.split_once('/').unwrap_or((cfg, ""));
            if !SOUNDFIELDS.contains(&field) {
                add(&mut out, Status::Warning, format!("the MainSoundConfiguration soundfield '{field}' is not one of {} (ST 428-12)", SOUNDFIELDS.join(", ")));
            }
            let entries: Vec<&str> = if channels.is_empty() { Vec::new() } else { channels.split(',').map(str::trim).collect() };
            if entries.len() > 16 {
                add(&mut out, Status::Fail, format!("the MainSoundConfiguration lists {} channels, at most 16 are possible", entries.len()));
            }
            for (i, e) in entries.iter().enumerate().filter(|(_, e)| **e != "-" && !e.is_empty()) {
                if entries[..i].contains(e) {
                    add(&mut out, Status::Fail, format!("the MainSoundConfiguration lists the channel '{e}' twice"));
                }
            }
        }
    }
    (out, format!("{} compositions checked for the DCP Constraints Profile and MainSoundConfiguration", cpls.len()))
}

/// `DCP.RDD52.013` (section 8.6, ST 429-16): the first `CompositionMetadataAsset` gives the
/// `MainPictureStoredArea` of the picture track file (equal to its stored size, when the file can be
/// read) and a `MainPictureActiveArea` that fits inside it, and has exactly one `MCASubDescriptors`
/// element when the composition has sound.
pub(crate) fn areas(cpls: &[(String, Composition)], files: &Files) -> (Vec<Finding>, String) {
    let mut out = Vec::new();
    for (path, c) in cpls {
        let Some((r, a)) =
            c.reels.iter().enumerate().find_map(|(r, reel)| reel.assets.iter().find(|a| a.kind == AssetKind::CompositionMetadata).map(|a| (r, a)))
        else {
            continue; // DCP.RDD52.007 reports the missing asset
        };
        let add = |out: &mut Vec<Finding>, status: Status, m: String| {
            out.push(Finding::new(RDD52_AREAS, status, m).at(at(path, asset_element(r, a), Some(a.pos), c.id)))
        };
        let pictures = || c.reels.iter().flat_map(|r| &r.assets).filter(|p| p.kind == AssetKind::MainPicture);
        match (a.main_picture_stored_area, pictures().next()) {
            (None, Some(_)) => add(&mut out, Status::Fail, "the CompositionMetadataAsset has no MainPictureStoredArea (ST 429-16)".into()),
            (Some((w, h)), Some(p)) => {
                let size = p.id.and_then(|id| files.get(&id)).and_then(|(_, f)| {
                    let src = FileSource::open(f).ok()?;
                    cfa4_mxf::open(&src).ok()?.tracks.into_iter().find_map(|t| t.picture)
                });
                if let Some(s) = size
                    && (s.stored_width, s.stored_height) != (w, h)
                {
                    add(
                        &mut out,
                        Status::Fail,
                        format!("the MainPictureStoredArea is {w}×{h}, the picture track file is {}×{}", s.stored_width, s.stored_height),
                    );
                }
            }
            _ => {}
        }
        match (a.main_picture_stored_area, a.main_picture_active_area) {
            (_, None) => add(&mut out, Status::Warning, "the CompositionMetadataAsset has no MainPictureActiveArea (ST 429-16)".into()),
            (Some((sw, sh)), Some((w, h))) if w > sw || h > sh => {
                add(&mut out, Status::Fail, format!("the MainPictureActiveArea {w}×{h} is larger than the MainPictureStoredArea {sw}×{sh}"))
            }
            _ => {}
        }
        if c.reels.iter().flat_map(|r| &r.assets).any(|s| s.kind == AssetKind::MainSound) {
            match a.mca_sub_descriptor_lists {
                0 => add(&mut out, Status::Warning, "the CompositionMetadataAsset has no MCASubDescriptors element (RDD 52 8.6.4)".into()),
                1 => {}
                n => add(&mut out, Status::Fail, format!("the CompositionMetadataAsset has {n} MCASubDescriptors elements, RDD 52 8.6.4 allows one")),
            }
        }
    }
    (out, format!("{} compositions checked for the picture areas and the MCA sub-descriptors", cpls.len()))
}

/// `DCP.RDD52.009` (section 8.3): no `MainCaption` and no `ClosedSubtitle` (8.3.1); if a reel has a
/// `MainSubtitle`, every reel has one, and every reel has as many closed caption tracks as the first
/// (8.3.2). The reader keeps both forbidden kinds, so nothing is lost on import.
pub(crate) fn tracks(cpls: &[(String, Composition)]) -> (Vec<Finding>, String) {
    let mut out = Vec::new();
    for (path, c) in cpls {
        for (r, reel) in c.reels.iter().enumerate() {
            for a in reel.assets.iter().filter(|a| matches!(a.kind, AssetKind::MainCaption | AssetKind::ClosedSubtitle)) {
                out.push(Finding::new(RDD52_TRACKS, Status::Fail, format!("a {:?} is not allowed in an RDD 52 composition (8.3.1)", a.kind)).at(at(
                    path,
                    asset_element(r, a),
                    Some(a.pos),
                    c.id,
                )));
            }
        }
        let count = |reel: &cfa4_dcp::Reel, k: AssetKind| reel.assets.iter().filter(|a| a.kind == k).count();
        for (kind, label) in [(AssetKind::MainSubtitle, "MainSubtitle"), (AssetKind::MainClosedCaption, "ClosedCaption")] {
            let most = c.reels.iter().map(|reel| count(reel, kind)).max().unwrap_or(0);
            // a subtitle track is all or nothing; closed captions must match the first reel
            let want = if kind == AssetKind::MainSubtitle { most.min(1) } else { c.reels.first().map_or(0, |reel| count(reel, kind)) };
            for (r, reel) in c.reels.iter().enumerate() {
                let n = count(reel, kind);
                if n != want && (kind != AssetKind::MainSubtitle || n < want) {
                    out.push(
                        Finding::new(
                            RDD52_TRACKS,
                            Status::Fail,
                            format!("reel {} has {n} {label} track(s) where RDD 52 8.3.2 requires {want}, as on the other reels", r + 1),
                        )
                        .at(at(path, None, None, c.id)),
                    );
                }
            }
        }
    }
    (out, format!("{} compositions have allowed track kinds on every reel", cpls.len()))
}
