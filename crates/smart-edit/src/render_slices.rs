//! Slices of an export plan for parallel and network render (KDN-14, slice S1 of
//! `CFA4-KDENLIVE-EXECUTION-PLAN-001` chapter 8C).
//!
//! The planner of [`crate::smart_render`] already cuts a timeline into segments that stand alone:
//! a copied run, a re-encoded boundary (decoded from its own access point) or a rendered range.
//! No segment reads a picture of another one, so a *slice* is a run of whole, consecutive
//! segments, and the slices can run on any number of workers in any order. Joining their outputs
//! again in slice order is the job of the muxer (slice S3); this module only decides the cut.
//!
//! The slicer is a pure function: no file, no process, no network. It never splits a segment
//! (that would break a GOP) and never produces an empty slice.
//!
//! The cost weights below are relative and **not measured** (CFA4-RULE-PERF-GATE-001): they only
//! balance the slices roughly. Measured weights come with slices S2 and S7.

use serde::{Deserialize, Serialize};

use crate::plan::{ExportExecutionPlan, PlanSegment, SegmentMode};

/// The most slices one plan is cut into. A request above it is refused, not clamped, so a caller
/// cannot silently get a different plan than it asked for.
pub const MAX_SLICES: u32 = 4096;

/// Relative cost of one output picture of a copied segment (nothing is decoded).
pub const COST_COPY: u64 = 1;
/// Relative cost of one output picture of a re-encoded boundary (decode plus encode).
pub const COST_REENCODE: u64 = 8;
/// Relative cost of one output picture of a rendered range (render plus encode).
pub const COST_RENDER: u64 = 16;

/// What the caller asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SliceRequest {
    /// The most slices wanted (at least 1, at most [`MAX_SLICES`]); usually the worker count.
    pub max_slices: u32,
    /// A slice is not made cheaper than this on purpose: a plan too small to feed every worker
    /// gets fewer slices instead of slices that cost more to start than to run. 0 means no limit.
    pub min_slice_cost: u64,
}

/// Why a plan is not sliced.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "reason")]
pub enum SliceRefusal {
    /// The plan has no segment.
    NoSegments,
    /// `max_slices` is 0.
    ZeroSlices,
    /// `max_slices` is above [`MAX_SLICES`].
    TooManySlices { asked: u32, max: u32 },
    /// A segment starts before the one that precedes it, or its time is not on a valid timebase:
    /// the plan is not in output order, so cutting it would reorder the output.
    NotInOrder { segment: u32 },
    /// A count does not fit its integer type.
    Overflow,
}

/// One slice: `segment_count` consecutive segments of the plan from `first_segment`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RenderSlice {
    pub first_segment: u32,
    pub segment_count: u32,
    /// Output pictures of the slice.
    pub frames: u64,
    /// Relative cost of the slice (see the `COST_*` weights).
    pub cost: u64,
}

/// The cut of a plan.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SlicePlan {
    /// In output order; together they cover every segment exactly once.
    pub slices: Vec<RenderSlice>,
    pub total_cost: u64,
}

/// Relative cost of one segment.
fn segment_cost(segment: &PlanSegment) -> Option<u64> {
    let per_picture = match segment.mode {
        SegmentMode::StrictCopy | SegmentMode::CompatibleCopy => COST_COPY,
        SegmentMode::BoundaryReencode => COST_REENCODE,
        SegmentMode::Render => COST_RENDER,
    };
    segment.frames().checked_mul(per_picture)
}

/// Cut `plan` into at most `request.max_slices` slices of whole segments with roughly equal cost.
///
/// Every slice but the last has at least the average cost of what is left, so no slice is more
/// than one segment above the average; the number of slices is the smallest of the request, the
/// segment count and `total cost / min_slice_cost`.
pub fn slice_plan(plan: &ExportExecutionPlan, request: &SliceRequest) -> Result<SlicePlan, SliceRefusal> {
    if request.max_slices == 0 {
        return Err(SliceRefusal::ZeroSlices);
    }
    if request.max_slices > MAX_SLICES {
        return Err(SliceRefusal::TooManySlices { asked: request.max_slices, max: MAX_SLICES });
    }
    let segments = &plan.segments;
    if segments.is_empty() {
        return Err(SliceRefusal::NoSegments);
    }
    let count = u32::try_from(segments.len()).map_err(|_| SliceRefusal::Overflow)?;

    let mut costs = Vec::with_capacity(segments.len());
    let mut previous = None;
    let mut total: u64 = 0;
    for (i, segment) in segments.iter().enumerate() {
        let at = segment.output_in.to_tick().ok_or(SliceRefusal::NotInOrder { segment: i as u32 })?;
        if previous.is_some_and(|p| at < p) {
            return Err(SliceRefusal::NotInOrder { segment: i as u32 });
        }
        previous = Some(at);
        let cost = segment_cost(segment).ok_or(SliceRefusal::Overflow)?;
        total = total.checked_add(cost).ok_or(SliceRefusal::Overflow)?;
        costs.push(cost);
    }

    let by_cost = total.checked_div(request.min_slice_cost).map_or(u64::MAX, |n| n.max(1));
    let target = u64::from(request.max_slices).min(u64::from(count)).min(by_cost).max(1);
    let mut left = target;

    let mut slices = Vec::new();
    let mut start = 0usize;
    let mut remaining = total;
    while start < segments.len() {
        let end = if left <= 1 {
            segments.len()
        } else {
            // The slices still to come need one segment each.
            let reserve = usize::try_from(left - 1).map_err(|_| SliceRefusal::Overflow)?;
            let latest = segments.len().saturating_sub(reserve).max(start + 1);
            let per_slice = remaining.div_ceil(left);
            let mut end = start;
            let mut acc: u64 = 0;
            while end < latest {
                acc = acc.saturating_add(costs.get(end).copied().unwrap_or(0));
                end += 1;
                if acc >= per_slice {
                    break;
                }
            }
            end
        };
        let mut cost: u64 = 0;
        let mut frames: u64 = 0;
        for (segment, c) in segments.get(start..end).unwrap_or(&[]).iter().zip(costs.get(start..end).unwrap_or(&[])) {
            cost = cost.checked_add(*c).ok_or(SliceRefusal::Overflow)?;
            frames = frames.checked_add(segment.frames()).ok_or(SliceRefusal::Overflow)?;
        }
        slices.push(RenderSlice {
            first_segment: u32::try_from(start).map_err(|_| SliceRefusal::Overflow)?,
            segment_count: u32::try_from(end - start).map_err(|_| SliceRefusal::Overflow)?,
            frames,
            cost,
        });
        remaining = remaining.saturating_sub(cost);
        start = end;
        left = left.saturating_sub(1).max(1);
    }
    Ok(SlicePlan { slices, total_cost: total })
}
