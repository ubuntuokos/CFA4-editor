//! DCP.AUX.001 (ST 429-14:2014): auxiliary data track files of a composition.
//!
//! ST 429-14 describes the generic auxiliary data track file; what its frames hold depends on
//! the reel asset's `DataType`. Immersive audio is `DCP.IAB.001`'s. For every other `AuxData`
//! asset the rule checks what is true of any such file and reports the rest as not checked:
//!
//! - `FAIL`: the file is not an MXF file, or is a damaged one;
//! - `WARNING`: the reel asset has no `DataType`;
//! - `UNCHECKED`: the file is an MXF file whose data this validator does not read (an unknown
//!   data type is never a failure; the report names the `DataType`);
//! - `UNCHECKED`: the file is encrypted.
//!
//! The edit rate and duration of a track the reader does not expose cannot be compared, so the
//! reel's own rules (`DCP.CPL.004`, `DCP.CPL.005`) are the only check of those.

use std::collections::BTreeMap;

use cfa4_dcp::{AssetKind, Composition, Uuid};
use cfa4_mxf::Codec;

use crate::integrity::{Files, asset_element, at};
use crate::media::FileSource;
use crate::rules::AUX_DATA;
use crate::{Finding, Status, ValidationControl};

/// The result of the rule; `None` when cancelled.
pub(crate) fn check(cpls: &[(String, Composition)], files: &Files, control: &ValidationControl) -> Option<(Vec<Finding>, String)> {
    let mut out = Vec::new();
    // asset → whether its file is of a known kind (immersive audio)
    let mut seen: BTreeMap<Uuid, bool> = BTreeMap::new();
    let mut known = 0usize;
    let mut unknown = 0usize;
    for (cpl, c) in cpls {
        if control.is_cancelled() {
            return None;
        }
        for (r, reel) in c.reels.iter().enumerate() {
            for a in reel.assets.iter().filter(|a| a.kind == AssetKind::AuxData) {
                let loc = at(cpl, asset_element(r, a), Some(a.pos), a.id);
                if a.data_type.as_deref().is_none_or(str::is_empty) {
                    out.push(
                        Finding::new(AUX_DATA, Status::Warning, "the AuxData has no DataType, so what the track file holds is not stated").at(loc.clone()),
                    );
                }
                let Some(id) = a.id else { continue };
                let Some((path, file)) = files.get(&id) else { continue };
                if seen.contains_key(&id) {
                    continue;
                }
                let opened = FileSource::open(file).map_err(cfa4_mxf::Error::Io).and_then(|src| cfa4_mxf::open(&src));
                let m = match opened {
                    Ok(m) => Some(m),
                    // a valid file the reader has no track for (or cannot open without its key)
                    Err(cfa4_mxf::Error::Unsupported(_) | cfa4_mxf::Error::Encrypted(_)) => None,
                    Err(e) => {
                        seen.insert(id, false);
                        let status = if matches!(e, cfa4_mxf::Error::Io(_)) { Status::Unchecked } else { Status::Fail };
                        out.push(Finding::new(AUX_DATA, status, format!("'{path}' cannot be read as an MXF file: {e}")).at(loc));
                        continue;
                    }
                };
                let m = m.as_ref();
                if m.is_some_and(|m| m.tracks.iter().any(|t| t.codec == Codec::Iab)) {
                    // DCP.IAB.001 reads it
                    seen.insert(id, true);
                    known += 1;
                    continue;
                }
                seen.insert(id, false);
                unknown += 1;
                let ty = a.data_type.as_deref().filter(|t| !t.is_empty()).unwrap_or("no DataType");
                let why = if m.is_some_and(|m| m.tracks.iter().any(|t| t.encryption.is_some())) {
                    "is encrypted"
                } else {
                    "is auxiliary data this validator does not read"
                };
                out.push(
                    Finding::new(AUX_DATA, Status::Unchecked, format!("'{path}' ({ty}) {why}; it is a valid MXF file and its frames were not checked")).at(loc),
                );
            }
        }
    }
    if seen.is_empty() && out.is_empty() {
        out.push(Finding::new(AUX_DATA, Status::NotApplicable, "no auxiliary data track file"));
    }
    Some((out, format!("{} auxiliary data track files ({known} immersive audio, {unknown} of other data types)", seen.len())))
}
