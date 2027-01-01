//! The bridge between the project's object tracks and the spatial data contract
//! (`cfa4-spatial-model`, CFA4-SPATIAL-MOTION-INTELLIGENCE-001 SMI-2).
//!
//! [`to_document`] gives an analysis a read-only snapshot of a media item's [`ObjectTrack`]s;
//! [`merge_samples`] puts the samples of a document back into a track. Boxes, scores, masks and
//! times survive the way there and back unchanged. What the contract has no place for (label,
//! source, prompts, model) stays in the project's track and is never touched.

use cfa4_project::object::{MaskRef, ObjectError, ObjectId, ObjectSample, ObjectTrack};
use cfa4_spatial_model as sm;
use cfa4_time::{FrameRate, Tick};

/// The coordinate frame of every box: the pixels of the source image.
pub const SOURCE_PIXELS: sm::FrameId = sm::FrameId(0);

/// The picture the tracks were made on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub rate: FrameRate,
}

/// A document and how many samples it could not take.
#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot {
    pub document: sm::SpatialDocument,
    /// Samples the contract has no value for: an empty box (a project file may hold one), or a
    /// time or a coordinate outside its limits. They stay in the project.
    pub skipped: usize,
}

#[derive(Debug, thiserror::Error)]
pub enum BridgeError {
    #[error(transparent)]
    Contract(#[from] sm::SpatialError),
    #[error(transparent)]
    Object(#[from] ObjectError),
}

/// Writes `tracks` as detections; each names its object in `track.local_id`.
pub fn to_document(header: sm::Header, picture: Picture, tracks: &[ObjectTrack]) -> Result<Snapshot, BridgeError> {
    let mut document = sm::SpatialDocument::new(header);
    document.frames.push(sm::CoordinateFrame { id: SOURCE_PIXELS, kind: sm::FrameKind::SourcePixel, unit: sm::Unit::Pixel, parent: None });
    let mut classes: Vec<&str> = tracks.iter().filter_map(class_name).collect();
    classes.sort_unstable();
    classes.dedup();
    let mut skipped = 0;
    for t in tracks {
        let class = class_name(t);
        // 0 is "no class"; the numbers mean something only within this document
        let class_id = class.and_then(|c| classes.binary_search(&c).ok()).map_or(0, |i| u32::try_from(i + 1).unwrap_or(u32::MAX));
        for s in t.samples() {
            if !fits(s) {
                skipped += 1;
                continue;
            }
            document.detections.push(sm::Detection {
                id: document.detections.len() as u64,
                frame: sm::FrameRef {
                    frame_index: u64::try_from(picture.rate.frame_at(s.time)).unwrap_or(0),
                    time: s.time,
                    width: picture.width,
                    height: picture.height,
                },
                class_id,
                class_name: class.map(str::to_string),
                score: s.score,
                geometry: sm::Geometry::AxisBox { frame: SOURCE_PIXELS, rect: s.bbox },
                mask: s.mask.as_ref().map(|m| sm::MaskRef { sha256: m.sha256().into(), width: m.width(), height: m.height() }),
                keypoints: Vec::new(),
                track: Some(document.header.track(t.id.0)),
                parent: None,
            });
        }
    }
    document.validate()?;
    Ok(Snapshot { document, skipped })
}

/// Puts the samples `document` has for the object `track.id` into a copy of `track`; a sample at
/// the same time is replaced. Only boxes in source pixels count: other shapes are no object box.
pub fn merge_samples(document: &sm::SpatialDocument, track: &ObjectTrack) -> Result<ObjectTrack, BridgeError> {
    document.validate()?;
    let mut out = track.clone();
    let pixels = |id: sm::FrameId| document.frames.iter().any(|f| f.id == id && f.kind == sm::FrameKind::SourcePixel);
    for d in &document.detections {
        if d.track.as_ref().map(|k| ObjectId(k.local_id)) != Some(track.id) {
            continue;
        }
        let sm::Geometry::AxisBox { frame, rect } = &d.geometry else { continue };
        if !pixels(*frame) {
            continue;
        }
        let mask = d.mask.as_ref().map(|m| MaskRef::new(m.sha256.as_str(), m.width, m.height)).transpose()?;
        out.insert_sample(ObjectSample { time: d.frame.time, bbox: *rect, score: d.score, mask })?;
    }
    out.validate()?;
    Ok(out)
}

/// The class, unless the contract would refuse the text.
fn class_name(t: &ObjectTrack) -> Option<&str> {
    t.class.as_deref().filter(|c| !c.is_empty() && !c.chars().any(char::is_control))
}

fn fits(s: &ObjectSample) -> bool {
    let b = &s.bbox;
    let small = |v: f64| v.is_finite() && v.abs() <= sm::MAX_COORDINATE;
    [b.x, b.y, b.w, b.h].into_iter().all(small) && b.w > 0.0 && b.h > 0.0 && (Tick::ZERO..=Tick::MAX).contains(&s.time)
}
