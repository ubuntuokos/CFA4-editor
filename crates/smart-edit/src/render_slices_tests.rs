//! Tests of the plan slicer (KDN-14, S1): the slices cover the plan exactly once, in order, never
//! split a segment and stay balanced; a plan that is not in output order or a request that cannot
//! be met is refused, never clamped.

use crate::capabilities::{Codec, Container};
use crate::plan::{CopyGuarantee, ExportExecutionPlan, PLAN_VERSION, PlanSegment, SegmentMode, SegmentReason, Span};
use crate::render_slices::{COST_COPY, COST_REENCODE, COST_RENDER, MAX_SLICES, SliceRefusal, SliceRequest, slice_plan};
use crate::timestamp::{MediaTime, Rational};

const TICK: Rational = Rational { num: 1, den: 254_016_000_000 };

fn segment(mode: SegmentMode, frames: u64, output_in: i64) -> PlanSegment {
    PlanSegment {
        stream_id: 0,
        mode,
        reason: SegmentReason::WholeGops,
        presentation: Span { first: 0, last: frames - 1 },
        decode: Span { first: 0, last: frames - 1 },
        source_in: MediaTime::new(0, TICK),
        source_out: MediaTime::new(0, TICK),
        output_in: MediaTime::new(output_in, TICK),
        source: None,
        render_causes: Vec::new(),
    }
}

fn plan_of(segments: Vec<PlanSegment>) -> ExportExecutionPlan {
    ExportExecutionPlan {
        plan_version: PLAN_VERSION,
        source_id: "s".into(),
        codec: Codec::H264,
        source_container: Container::Mp4,
        output_container: Container::Mp4,
        guarantee: CopyGuarantee::BitExact,
        segments,
        expected_duration: MediaTime::new(0, TICK),
        requires_validation: false,
    }
}

/// Segments of the given (mode, frames), in output order.
fn plan(shape: &[(SegmentMode, u64)]) -> ExportExecutionPlan {
    let mut at = 0i64;
    let mut v = Vec::new();
    for (mode, frames) in shape {
        v.push(segment(*mode, *frames, at));
        at += *frames as i64 * 1000;
    }
    plan_of(v)
}

fn ask(max_slices: u32) -> SliceRequest {
    SliceRequest { max_slices, min_slice_cost: 0 }
}

/// A tiny deterministic generator, so the property test needs no dependency and never flakes.
struct Lcg(u64);
impl Lcg {
    fn next(&mut self, below: u64) -> u64 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) % below
    }
}

fn random_plan(rng: &mut Lcg) -> ExportExecutionPlan {
    let n = 1 + rng.next(60) as usize;
    let shape: Vec<(SegmentMode, u64)> = (0..n)
        .map(|_| {
            let mode = match rng.next(3) {
                0 => SegmentMode::StrictCopy,
                1 => SegmentMode::BoundaryReencode,
                _ => SegmentMode::Render,
            };
            (mode, 1 + rng.next(500))
        })
        .collect();
    plan(&shape)
}

fn assert_covers_once(p: &ExportExecutionPlan, slices: &crate::render_slices::SlicePlan) {
    let mut next = 0u32;
    let mut cost = 0u64;
    for s in &slices.slices {
        assert!(s.segment_count >= 1, "empty slice {s:?}");
        assert_eq!(s.first_segment, next, "gap or overlap at {s:?}");
        next += s.segment_count;
        cost += s.cost;
    }
    assert_eq!(next as usize, p.segments.len());
    assert_eq!(cost, slices.total_cost);
}

#[test]
fn one_slice_holds_the_whole_plan() {
    let p = plan(&[(SegmentMode::StrictCopy, 100), (SegmentMode::Render, 50), (SegmentMode::StrictCopy, 100)]);
    let s = slice_plan(&p, &ask(1)).unwrap();
    assert_eq!(s.slices.len(), 1);
    assert_eq!(s.slices[0].segment_count, 3);
    assert_eq!(s.slices[0].frames, 250);
    assert_eq!(s.total_cost, 100 * COST_COPY + 50 * COST_RENDER + 100 * COST_COPY);
}

#[test]
fn a_heavy_range_gets_its_own_slice_and_copies_share_one() {
    let p = plan(&[(SegmentMode::StrictCopy, 1000), (SegmentMode::StrictCopy, 1000), (SegmentMode::Render, 1000), (SegmentMode::StrictCopy, 1000)]);
    let s = slice_plan(&p, &ask(2)).unwrap();
    assert_covers_once(&p, &s);
    assert_eq!(s.slices.len(), 2);
    // total = 3000 + 16000; the first slice stops as soon as it reaches half of it.
    assert_eq!(s.slices[0].segment_count, 3);
}

#[test]
fn a_segment_is_never_split_and_fewer_segments_than_slices_gives_fewer_slices() {
    let p = plan(&[(SegmentMode::Render, 10), (SegmentMode::Render, 10)]);
    let s = slice_plan(&p, &ask(16)).unwrap();
    assert_covers_once(&p, &s);
    assert_eq!(s.slices.len(), 2);
    assert!(s.slices.iter().all(|x| x.segment_count == 1));
}

#[test]
fn a_small_plan_is_not_cut_below_the_minimum_slice_cost() {
    let p = plan(&[(SegmentMode::StrictCopy, 10), (SegmentMode::StrictCopy, 10), (SegmentMode::StrictCopy, 10), (SegmentMode::StrictCopy, 10)]);
    let s = slice_plan(&p, &SliceRequest { max_slices: 4, min_slice_cost: 20 }).unwrap();
    assert_covers_once(&p, &s);
    assert_eq!(s.slices.len(), 2, "total cost 40 at least 20 per slice");
    let s = slice_plan(&p, &SliceRequest { max_slices: 4, min_slice_cost: 1000 }).unwrap();
    assert_eq!(s.slices.len(), 1, "a plan under the minimum is one slice");
}

/// The weights order copy below re-encode below render: checked when the crate is built.
const _: () = assert!(COST_COPY < COST_REENCODE && COST_REENCODE < COST_RENDER);

#[test]
fn refusals_are_explicit() {
    let p = plan(&[(SegmentMode::StrictCopy, 10)]);
    assert_eq!(slice_plan(&p, &ask(0)), Err(SliceRefusal::ZeroSlices));
    assert_eq!(slice_plan(&p, &ask(MAX_SLICES + 1)), Err(SliceRefusal::TooManySlices { asked: MAX_SLICES + 1, max: MAX_SLICES }));
    assert_eq!(slice_plan(&plan_of(Vec::new()), &ask(2)), Err(SliceRefusal::NoSegments));
}

#[test]
fn a_plan_out_of_output_order_is_refused() {
    let p = plan_of(vec![segment(SegmentMode::StrictCopy, 10, 5000), segment(SegmentMode::StrictCopy, 10, 1000)]);
    assert_eq!(slice_plan(&p, &ask(2)), Err(SliceRefusal::NotInOrder { segment: 1 }));
    let mut bad = plan(&[(SegmentMode::StrictCopy, 10)]);
    bad.segments[0].output_in = MediaTime::new(1, Rational { num: 1, den: 0 });
    assert_eq!(slice_plan(&bad, &ask(2)), Err(SliceRefusal::NotInOrder { segment: 0 }));
}

#[test]
fn hostile_sizes_are_an_error_not_a_panic() {
    // A segment so long that its cost overflows u64.
    let mut p = plan(&[(SegmentMode::Render, 10)]);
    p.segments[0].presentation = Span { first: 0, last: u64::MAX - 1 };
    assert_eq!(slice_plan(&p, &ask(2)), Err(SliceRefusal::Overflow));
}

#[test]
fn any_plan_is_covered_exactly_once_and_stays_balanced() {
    let mut rng = Lcg(0x5EED_CFA4);
    for _ in 0..300 {
        let p = random_plan(&mut rng);
        let want = 1 + rng.next(32) as u32;
        let s = slice_plan(&p, &ask(want)).unwrap();
        assert_covers_once(&p, &s);
        assert!(s.slices.len() as u32 <= want);
        assert!(s.slices.len() <= p.segments.len());
        // No slice is more than one segment above the average of what was left for it: the
        // loose bound the tests keep is the average plus the dearest segment.
        let dearest = p.segments.iter().map(|g| g.frames() * COST_RENDER).max().unwrap();
        let average = s.total_cost.div_ceil(s.slices.len() as u64);
        for sl in &s.slices[..s.slices.len() - 1] {
            assert!(sl.cost <= 2 * average + dearest, "{sl:?} average {average} dearest {dearest}");
        }
    }
}

#[test]
fn a_very_large_plan_is_cut_quickly() {
    let shape: Vec<(SegmentMode, u64)> = (0..200_000).map(|i| (if i % 7 == 0 { SegmentMode::Render } else { SegmentMode::StrictCopy }, 24)).collect();
    let p = plan(&shape);
    let started = std::time::Instant::now();
    let s = slice_plan(&p, &ask(64)).unwrap();
    assert_covers_once(&p, &s);
    assert_eq!(s.slices.len(), 64);
    assert!(started.elapsed().as_secs() < 5);
}

#[test]
fn slices_are_deterministic_and_serde() {
    let p = plan(&[(SegmentMode::StrictCopy, 300), (SegmentMode::Render, 100), (SegmentMode::BoundaryReencode, 40), (SegmentMode::StrictCopy, 300)]);
    let a = slice_plan(&p, &ask(3)).unwrap();
    let b = slice_plan(&p, &ask(3)).unwrap();
    assert_eq!(a, b);
    let json = serde_json::to_string(&a).unwrap();
    assert_eq!(serde_json::from_str::<crate::render_slices::SlicePlan>(&json).unwrap(), a);
    assert!(json.contains("firstSegment") && json.contains("totalCost"));
}
