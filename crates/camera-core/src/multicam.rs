//! Multi-camera registry, shared coordinate frame and inter-camera extrinsics (F6).
//!
//! Shared frame: right-handed, Y up, metres (F1 Camera Entity convention).
//! Internal vision poses stay X-right, Y-down, Z-forward; conversion uses the F2
//! `pose_to_entity` / `entity_to_pose` helpers.

use crate::CameraError;
use crate::entity::{CameraEntity, Extrinsics};
use crate::ids::CameraId;
use crate::pinhole::{Pose, entity_to_pose, pose_to_entity};
use crate::units::{Rational, quat_is_unit};
use crate::validate::Checked;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Identifier of a multi-camera rig. Zero means "allocate on set".
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct RigId(pub u64);

/// How the cameras in a rig share a clock.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SyncKind {
    #[default]
    Unsynced,
    SoftwareTrigger,
    Ltc,
    Mtc,
    PtpSt2110,
    CaptureReference,
    HardwareTrigger,
}

/// One registered multi-camera group in a shared world frame.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MultiCameraRig {
    #[serde(default)]
    pub id: RigId,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub cameras: Vec<CameraId>,
    #[serde(default)]
    pub reference_camera: Option<CameraId>,
    #[serde(default = "default_rate")]
    pub frame_rate: Rational,
    #[serde(default)]
    pub sync: SyncKind,
    /// Shared-frame origin label; the frame itself is always F1 Y-up metres.
    #[serde(default)]
    pub world_frame: String,
}

fn default_rate() -> Rational {
    Rational { num: 24, den: 1 }
}

impl Default for MultiCameraRig {
    fn default() -> Self {
        Self {
            id: RigId(0),
            name: String::new(),
            cameras: Vec::new(),
            reference_camera: None,
            frame_rate: default_rate(),
            sync: SyncKind::Unsynced,
            world_frame: "cfa4-y-up-metres".into(),
        }
    }
}

impl Checked for MultiCameraRig {
    fn checked(&self) -> bool {
        self.frame_rate.num > 0
            && self.frame_rate.den > 0
            && self.frame_rate.normalized() == self.frame_rate
            && self.cameras.len() <= 64
            && self.cameras.iter().all(|id| id.0 != 0)
            && unique_ids(&self.cameras)
            && self.reference_camera.is_none_or(|r| self.cameras.contains(&r))
            && !self.world_frame.is_empty()
    }
}

fn unique_ids(ids: &[CameraId]) -> bool {
    let mut seen = std::collections::BTreeSet::new();
    ids.iter().all(|id| seen.insert(*id))
}

/// Relative pose of `to` expressed in `from` (vision, camera-from-camera).
pub fn relative_pose(from: &Pose, to: &Pose) -> Option<Pose> {
    let r_from_t = crate::linalg::mat3_transpose(&from.r);
    let r = crate::linalg::mat3_mul(&to.r, &r_from_t);
    let rt = crate::linalg::mat3_vec(&to.r, from.t);
    let t = [to.t[0] - rt[0], to.t[1] - rt[1], to.t[2] - rt[2]];
    if r.iter().flatten().chain(t.iter()).any(|v| !v.is_finite()) {
        return None;
    }
    Some(Pose { r, t })
}

/// Stereo / inter-camera extrinsics from two camera-from-board poses of the same board.
pub fn calibrate_stereo(pose_a_from_board: &Pose, pose_b_from_board: &Pose) -> Option<Pose> {
    relative_pose(pose_a_from_board, pose_b_from_board)
}

/// Write a vision pose into Camera Entity extrinsics (shared Y-up frame).
pub fn apply_pose_to_entity(cam: &mut CameraEntity, pose: &Pose) -> Result<(), CameraError> {
    let (pos, q) = pose_to_entity(pose).ok_or_else(|| CameraError::Invalid("pose to entity failed".into()))?;
    if !quat_is_unit(q) {
        return Err(CameraError::Invalid("non-unit rotation".into()));
    }
    cam.extrinsics = Extrinsics { position: pos, rotation: q, parent: cam.extrinsics.parent };
    Ok(())
}

/// Read a camera's extrinsics as a vision pose.
pub fn entity_pose(cam: &CameraEntity) -> Result<Pose, CameraError> {
    entity_to_pose(cam.extrinsics.position, cam.extrinsics.rotation).ok_or_else(|| CameraError::Invalid("entity to pose failed".into()))
}

/// Place every rig camera into the shared frame from per-camera board poses.
/// The reference camera keeps its pose; the others are rewritten relative to it
/// only when `rebase` is true. Otherwise each board pose is stored as world pose
/// (the board is the world origin).
pub fn apply_shared_frame(
    cameras: &mut BTreeMap<CameraId, CameraEntity>,
    rig: &MultiCameraRig,
    board_poses: &BTreeMap<CameraId, Pose>,
    rebase: bool,
) -> Result<(), CameraError> {
    if !rig.checked() {
        return Err(CameraError::Invalid("invalid rig".into()));
    }
    if board_poses.len() != rig.cameras.len() {
        return Err(CameraError::Invalid("need one board pose per rig camera".into()));
    }
    let reference = rig.reference_camera.or_else(|| rig.cameras.first().copied()).ok_or_else(|| CameraError::Invalid("empty rig".into()))?;
    let ref_pose = board_poses.get(&reference).copied().ok_or_else(|| CameraError::Invalid("missing reference pose".into()))?;
    for id in &rig.cameras {
        let pose = board_poses.get(id).copied().ok_or_else(|| CameraError::Invalid("missing camera pose".into()))?;
        let world = if rebase {
            if *id == reference {
                Pose::identity()
            } else {
                relative_pose(&ref_pose, &pose).ok_or_else(|| CameraError::Invalid("relative pose failed".into()))?
            }
        } else {
            pose
        };
        let cam = cameras.get_mut(id).ok_or_else(|| CameraError::Invalid("rig camera is not in the project".into()))?;
        apply_pose_to_entity(cam, &world)?;
    }
    Ok(())
}

/// Allocate the next rig id from existing rigs.
pub fn next_rig_id(rigs: &[MultiCameraRig]) -> RigId {
    let max = rigs.iter().map(|r| r.id.0).max().unwrap_or(0);
    RigId(max.saturating_add(1).max(1))
}
