//! Trim Path on a shape layer (CFA4-UNREAL-CAPABILITY-ADAPTATION-001 D-3b, D-U11): the closed
//! outline of the shape is cut to the part `cfa4_motion::TrimPath` leaves visible and drawn as a
//! line. Stand-alone open lines (pen strokes) are not here: they are `crate::open_line` (LINEART-001 L2b).

use cfa4_motion::TrimPath;
use cfa4_project::graphic::TrimProps;
use cfa4_text::{Path, pen::stroke_polyline};

/// The part of the closed `contour` between the fractions `from` and `to` of its length (the
/// closing edge included), as an open polyline.
fn slice(contour: &[(f32, f32)], from: f64, to: f64) -> Vec<(f32, f32)> {
    let n = contour.len();
    if n < 2 {
        return Vec::new();
    }
    let point = |i: usize| contour.get(i % n).copied().unwrap_or((0.0, 0.0));
    let seg: Vec<f64> = (0..n)
        .map(|i| {
            let (a, b) = (point(i), point(i + 1));
            f64::from(b.0 - a.0).hypot(f64::from(b.1 - a.1))
        })
        .collect();
    let total: f64 = seg.iter().sum();
    if !total.is_finite() || total <= 1e-9 {
        return Vec::new();
    }
    let (lo, hi) = (from.clamp(0.0, 1.0) * total, to.clamp(0.0, 1.0) * total);
    let at = |d: f64, i: usize, run: f64| {
        let (a, b) = (point(i), point(i + 1));
        let k = if seg.get(i).is_some_and(|l| *l > 1e-12) { ((d - run) / seg.get(i).copied().unwrap_or(1.0)).clamp(0.0, 1.0) } else { 0.0 };
        (a.0 + (b.0 - a.0) * k as f32, a.1 + (b.1 - a.1) * k as f32)
    };
    let mut out: Vec<(f32, f32)> = Vec::new();
    let mut run = 0.0;
    for (i, l) in seg.iter().enumerate() {
        let end = run + l;
        if end > lo && run < hi {
            if out.is_empty() {
                out.push(at(lo, i, run));
            }
            if end < hi {
                out.push(point(i + 1));
            } else {
                out.push(at(hi, i, run));
            }
        }
        run = end;
    }
    out
}

/// `outline` (closed contours) drawn as a line of `trim.width`, cut to the trim's visible spans.
/// A trim that shows nothing (or a zero width) gives an empty path.
pub fn trimmed_line(outline: &Path, trim: &TrimProps) -> Path {
    let spans = match (TrimPath { start: trim.start, end: trim.end, offset: trim.offset, closed: true }).spans() {
        Ok(s) => s,
        Err(_) => return Path::new(),
    };
    let mut out = Path::new();
    for contour in &outline.contours {
        for s in &spans {
            let part = slice(contour, s.from, s.to);
            out.contours.extend(stroke_polyline(&part, trim.width).contours);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square() -> Vec<(f32, f32)> {
        vec![(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)]
    }

    fn length(p: &[(f32, f32)]) -> f32 {
        p.windows(2).map(|w| (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1)).sum()
    }

    #[test]
    fn a_slice_has_the_asked_length_and_ends() {
        let half = slice(&square(), 0.0, 0.5);
        assert!((length(&half) - 20.0).abs() < 1e-4, "{half:?}");
        assert_eq!(half.first(), Some(&(0.0, 0.0)));
        assert_eq!(half.last(), Some(&(10.0, 10.0)));
        let whole = slice(&square(), 0.0, 1.0);
        assert!((length(&whole) - 40.0).abs() < 1e-4, "the closing edge is included");
        let mid = slice(&square(), 0.125, 0.375);
        assert!((length(&mid) - 10.0).abs() < 1e-4);
        assert_eq!(mid.first(), Some(&(5.0, 0.0)));
    }

    #[test]
    fn hostile_contours_give_nothing_and_do_not_panic() {
        assert!(slice(&[], 0.0, 1.0).is_empty());
        assert!(slice(&[(1.0, 1.0)], 0.0, 1.0).is_empty());
        assert!(slice(&[(1.0, 1.0), (1.0, 1.0), (1.0, 1.0)], 0.0, 1.0).is_empty());
        assert!(slice(&[(f32::NAN, 0.0), (1.0, 1.0)], 0.0, 1.0).is_empty());
        assert!(slice(&square(), f64::NAN, 2.0).len() <= 5);
    }

    #[test]
    fn nothing_shows_for_an_empty_trim_or_zero_width() {
        let mut o = Path::new();
        o.contours.push(square());
        let t = TrimProps { start: 0.3, end: 0.3, offset: 0.0, width: 2.0 };
        assert!(trimmed_line(&o, &t).contours.is_empty());
        let t = TrimProps { start: 0.0, end: 1.0, offset: 0.0, width: 0.0 };
        assert!(trimmed_line(&o, &t).contours.is_empty());
        let bad = TrimProps { start: f64::NAN, end: 1.0, offset: 0.0, width: 2.0 };
        assert!(trimmed_line(&o, &bad).contours.is_empty());
    }

    #[test]
    fn the_offset_wraps_round_the_closed_outline() {
        let mut o = Path::new();
        o.contours.push(square());
        let t = TrimProps { start: 0.0, end: 0.25, offset: 0.9, width: 1.0 };
        // the window 0.9..1.15 crosses the join: two spans, so two pieces of line
        let pieces = trimmed_line(&o, &t).contours.len();
        let one = trimmed_line(&o, &TrimProps { offset: 0.0, ..t }).contours.len();
        assert!(pieces > one, "{pieces} vs {one}");
    }
}
