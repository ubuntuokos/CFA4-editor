//! ISDCF-12 (first part): `DCP.PLAY.001`, the playout check of the picture (CFA4-PLAYOUT-VERIFY-001,
//! layer L3). The released package is read back as a server would read it: every picture frame of
//! every unencrypted track file is decoded completely with the CFA4 JPEG 2000 decoder, and the
//! decoded image must have the size of the MXF picture descriptor and three 12-bit components.
//! The check shows that the package is standard and decodable; it does not prove that a given
//! server model plays it. The second, independent decoder of the plan is not part of this rule yet.

use cfa4_dcp::{AssetKind, Composition, Uuid};
use cfa4_mxf::{Codec, TrackKind};

use crate::integrity::{Files, asset_element, at};
use crate::media::FileSource;
use crate::rules::PLAY_DECODE;
use crate::{Finding, Status, ValidationControl};

/// The frames the fast mode decodes: the first, the last and every this many between.
pub(crate) const FAST_STEP: usize = 24;

/// The frame numbers (0-based) of a file of `n` frames: all of them in the full mode.
pub(crate) fn frames_to_decode(n: usize, full: bool) -> Vec<usize> {
    (0..n).filter(|k| full || *k == 0 || *k + 1 == n || k % FAST_STEP == 0).collect()
}

/// What is wrong with a decoded image of the descriptor's `size` (empty when nothing).
pub(crate) fn image_problems(w: u32, h: u32, components: &[(u8, u32, u32)], size: (u32, u32)) -> Vec<String> {
    let mut out = Vec::new();
    if (w, h) != size {
        out.push(format!("decodes to {w} × {h}, the picture descriptor says {} × {}", size.0, size.1));
    }
    if components.len() != 3 {
        out.push(format!("decodes to {} components, a cinema picture has 3", components.len()));
    }
    for (i, (precision, cw, ch)) in components.iter().enumerate() {
        if *precision != 12 {
            out.push(format!("component {} has {precision} bits, a cinema picture has 12", i + 1));
        }
        if (*cw, *ch) != size {
            out.push(format!("component {} is {cw} × {ch}, not full size", i + 1));
        }
    }
    out
}

/// `DCP.PLAY.001` for every composition; `None` when cancelled. `full`: every frame (the release
/// mode), otherwise a sample.
pub(crate) fn check(cpls: &[(String, Composition)], files: &Files, full: bool, control: &ValidationControl) -> Option<(Vec<Finding>, String)> {
    let mut out = Vec::new();
    let mut seen: Vec<Uuid> = Vec::new();
    let (mut decoded, mut tracks) = (0u64, 0usize);
    let total: u64 = 0;
    for (cpl, c) in cpls {
        for (r, reel) in c.reels.iter().enumerate() {
            for a in reel.assets.iter().filter(|a| matches!(a.kind, AssetKind::MainPicture | AssetKind::MainStereoscopicPicture)) {
                let Some(id) = a.id else { continue };
                let Some((path, file)) = files.get(&id) else { continue };
                if seen.contains(&id) {
                    continue;
                }
                seen.push(id);
                let here = at(cpl, asset_element(r, a), Some(a.pos), a.id);
                let note = |st: Status, m: String| Finding::new(PLAY_DECODE, st, m).at(here.clone());
                let Ok(src) = FileSource::open(file) else { continue };
                let Ok(mxf) = cfa4_mxf::open(&src) else { continue };
                let Some(t) = mxf.tracks.first().filter(|t| t.kind == TrackKind::Picture && t.codec == Codec::Jpeg2000) else { continue };
                if t.encryption.is_some() {
                    out.push(note(Status::Unchecked, format!("'{path}' is encrypted; its frames need the content key to be decoded")));
                    continue;
                }
                if a.kind == AssetKind::MainStereoscopicPicture {
                    out.push(note(Status::Unchecked, format!("'{path}' is stereoscopic; the playout check decodes monoscopic pictures only")));
                    continue;
                }
                let Some(size) = t.picture.as_ref().map(|p| (p.stored_width, p.stored_height)) else { continue };
                tracks += 1;
                let (mut bad, mut first): (u64, Option<(usize, String)>) = (0, None);
                for (n, k) in frames_to_decode(t.samples.len(), full).into_iter().enumerate() {
                    if n % 64 == 0 {
                        control.report("playout", decoded, total.max(decoded));
                        if control.is_cancelled() {
                            return None;
                        }
                    }
                    decoded += 1;
                    let problem = match mxf.read_sample(&src, 0, k) {
                        Err(e) => Some(format!("cannot be read: {e}")),
                        Ok(data) => match cfa4_j2k::decode(&data) {
                            Err(e) => Some(format!("does not decode: {e}")),
                            Ok(img) => {
                                let comps: Vec<(u8, u32, u32)> = img.components.iter().map(|p| (p.precision, p.width, p.height)).collect();
                                let p = image_problems(img.width, img.height, &comps, size);
                                (!p.is_empty()).then(|| p.join("; "))
                            }
                        },
                    };
                    if let Some(p) = problem {
                        bad += 1;
                        first.get_or_insert((k, p));
                    }
                }
                if let Some((k, p)) = first {
                    let more = if bad > 1 { format!(" ({bad} frames in all)") } else { String::new() };
                    out.push(note(Status::Fail, format!("'{path}' frame {k} {p}{more}")));
                }
            }
        }
    }
    let mode = if full { "every frame" } else { "a sample of the frames" };
    Some((out, format!("{decoded} frames ({mode}) of {tracks} picture track files decode completely to the picture descriptor's size")))
}
