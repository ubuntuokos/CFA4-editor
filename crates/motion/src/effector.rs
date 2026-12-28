//! Effector: a field decides how strongly each copy of a [`Repeater`](crate::repeater::Repeater) is
//! changed. The weight is `0..=1`; the change is `weight * strength * delta`.
//!
//! Fields are deterministic: `Random` hashes the seed and the copy index (no random generator, no
//! clock), so a render repeats exactly.

use cfa4_geom::Vec2;
use cfa4_time::Tick;

use crate::error::MotionError;
use crate::limits::{MAX_COORD, MAX_EFFECTOR_KEYS};
use crate::repeater::Instance;
use crate::stagger::unit_progress;

/// What decides the weight of a copy.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Field {
    /// Distance along the line `from` → `to`: 0 at `from`, 1 at `to` (clamped).
    Linear { from: Vec2, to: Vec2 },
    /// Distance from `center`: 1 inside `inner`, 0 outside `outer`.
    Radial { center: Vec2, inner: f64, outer: f64 },
    /// Position in the copy order: 0 for the first copy, 1 for the last.
    Index,
    /// A repeatable pseudo-random value per copy.
    Random { seed: u64 },
}

/// How the raw field value `0..=1` is shaped.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Falloff {
    Linear,
    /// Smoothstep.
    Smooth,
    /// Quadratic: weak at first, strong near the end.
    Sharp,
    /// Hard edge at 0.5.
    Step,
}

impl Falloff {
    /// The curve blended with the plain linear one: `mix` 0 = linear, 1 = this curve (keyable).
    fn apply_mixed(self, v: f64, mix: f64) -> f64 {
        let mix = mix.clamp(0.0, 1.0);
        let lin = v.clamp(0.0, 1.0);
        lin + (self.apply(v) - lin) * mix
    }

    fn apply(self, v: f64) -> f64 {
        let v = v.clamp(0.0, 1.0);
        match self {
            Falloff::Linear => v,
            Falloff::Smooth => v * v * (3.0 - 2.0 * v),
            Falloff::Sharp => v * v,
            Falloff::Step => {
                if v >= 0.5 {
                    1.0
                } else {
                    0.0
                }
            }
        }
    }
}

/// The change at full weight.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Delta {
    pub position: Vec2,
    pub rotation_deg: f64,
    /// Added to the scale.
    pub scale: Vec2,
    /// Added to the opacity (result clamped to `0..=1`).
    pub opacity: f64,
}

impl Delta {
    pub const NONE: Delta = Delta { position: Vec2::ZERO, rotation_deg: 0.0, scale: Vec2::ZERO, opacity: 0.0 };
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Effector {
    pub field: Field,
    pub falloff: Falloff,
    pub invert: bool,
    /// Overall amount; animate this with keyframes (e.g. `0` → `1`).
    pub strength: f64,
    pub delta: Delta,
}

/// splitmix64: a fixed, portable integer hash.
pub(crate) fn hash01(seed: u64, index: u64) -> f64 {
    let mut z = seed.wrapping_add(index.wrapping_add(1).wrapping_mul(0x9E37_79B9_7F4A_7C15));
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    (z >> 11) as f64 / (1u64 << 53) as f64
}

impl Effector {
    fn validate(&self) -> Result<(), MotionError> {
        let ok = |v: f64| v.is_finite() && v.abs() <= MAX_COORD;
        let okv = |v: Vec2| ok(v.x) && ok(v.y);
        let field_ok = match self.field {
            Field::Linear { from, to } => okv(from) && okv(to),
            Field::Radial { center, inner, outer } => okv(center) && ok(inner) && ok(outer) && inner >= 0.0 && outer >= inner,
            Field::Index | Field::Random { .. } => true,
        };
        if !field_ok {
            return Err(MotionError::new("MOTION_EFFECTOR_FIELD", "the field has a non-finite, out-of-range or inverted value"));
        }
        if !(ok(self.strength) && okv(self.delta.position) && ok(self.delta.rotation_deg) && okv(self.delta.scale) && ok(self.delta.opacity)) {
            return Err(MotionError::new("MOTION_EFFECTOR_DELTA", "the strength or the change is non-finite or out of range"));
        }
        Ok(())
    }

    /// Weight `0..=1` of `inst` among `count` copies. `phase` slides the field (0 = as set; for
    /// `Index` and `Linear` it moves the edge, see [`phase_at`]); `Random` ignores it.
    pub fn weight(&self, inst: &Instance, count: usize, phase: f64) -> Result<f64, MotionError> {
        self.weight_mixed(inst, count, phase, 1.0)
    }

    /// Like [`Effector::weight`], with the falloff curve blended in by `mix` (`0..=1`; 0 = plain
    /// linear, 1 = the set curve). A non-finite `mix` counts as 1.
    pub fn weight_mixed(&self, inst: &Instance, count: usize, phase: f64, mix: f64) -> Result<f64, MotionError> {
        self.validate()?;
        let mix = if mix.is_finite() { mix } else { 1.0 };
        if count == 0 || inst.index >= count {
            return Err(MotionError::new("MOTION_EFFECTOR_INDEX", format!("index {} is not below count {count}", inst.index)));
        }
        let phase = if phase.is_finite() { phase } else { 0.0 };
        let raw = match self.field {
            Field::Linear { from, to } => {
                let d = to - from;
                let len2 = d.x * d.x + d.y * d.y;
                if len2 <= 0.0 {
                    0.0
                } else {
                    let p = inst.position - from;
                    ((p.x * d.x + p.y * d.y) / len2 + phase).clamp(0.0, 1.0)
                }
            }
            Field::Radial { center, inner, outer } => {
                let dist = (inst.position - center).length();
                let span = outer - inner;
                if span <= 0.0 { if dist <= inner { 1.0 } else { 0.0 } } else { (1.0 - (dist - inner) / span + phase).clamp(0.0, 1.0) }
            }
            Field::Index => {
                if count == 1 {
                    0.0
                } else {
                    (inst.index as f64 / (count - 1) as f64 + phase).clamp(0.0, 1.0)
                }
            }
            Field::Random { seed } => hash01(seed, inst.index as u64),
        };
        let shaped = self.falloff.apply_mixed(raw, mix);
        Ok(if self.invert { 1.0 - shaped } else { shaped })
    }

    /// `inst` changed by this effector.
    pub fn apply(&self, inst: &Instance, count: usize, phase: f64) -> Result<Instance, MotionError> {
        self.apply_mixed(inst, count, phase, 1.0)
    }

    /// [`Effector::apply`] with the falloff blended by `mix` (see [`Effector::weight_mixed`]).
    pub fn apply_mixed(&self, inst: &Instance, count: usize, phase: f64, mix: f64) -> Result<Instance, MotionError> {
        let k = self.weight_mixed(inst, count, phase, mix)? * self.strength;
        let d = &self.delta;
        Ok(Instance {
            index: inst.index,
            position: inst.position + d.position * k,
            rotation_deg: inst.rotation_deg + d.rotation_deg * k,
            scale: inst.scale + d.scale * k,
            opacity: (inst.opacity + d.opacity * k).clamp(0.0, 1.0),
        })
    }

    /// Applies the effector to every copy.
    pub fn apply_all(&self, copies: &[Instance], phase: f64) -> Result<Vec<Instance>, MotionError> {
        copies.iter().map(|c| self.apply(c, copies.len(), phase)).collect()
    }
}

/// A phase that sweeps from `from` to `to` between `start` and `start + duration`, in exact ticks.
pub fn phase_at(now: Tick, start: Tick, duration: Tick, from: f64, to: f64) -> f64 {
    let p = unit_progress(0, now, start, duration, Tick::ZERO);
    from + (to - from) * p
}

/// One keyframe of an effector: the strength, the field phase and the falloff blend at clip time `at`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EffectorKey {
    pub at: Tick,
    pub strength: f64,
    pub phase: f64,
    /// `0..=1`: 0 = plain linear falloff, 1 = the effector's own curve.
    pub falloff_mix: f64,
}

/// The keyed `(strength, phase, falloff_mix)` at `now`: linear between neighbouring keys, held before
/// the first and after the last. The interpolation fraction is exact tick arithmetic (R5.10).
///
/// The keys must be 1..=[`MAX_EFFECTOR_KEYS`], finite and in strictly increasing time order.
pub fn sample_keys(keys: &[EffectorKey], now: Tick) -> Result<(f64, f64, f64), MotionError> {
    if keys.is_empty() || keys.len() > MAX_EFFECTOR_KEYS {
        return Err(MotionError::new("MOTION_EFFECTOR_KEYS", format!("an effector needs 1..={MAX_EFFECTOR_KEYS} keys, got {}", keys.len())));
    }
    let ok = |v: f64| v.is_finite() && v.abs() <= MAX_COORD;
    for (i, k) in keys.iter().enumerate() {
        if !(ok(k.strength) && ok(k.phase) && k.falloff_mix.is_finite() && (0.0..=1.0).contains(&k.falloff_mix)) {
            return Err(MotionError::new("MOTION_EFFECTOR_KEYS", format!("key {i} has a non-finite or out-of-range value")));
        }
        if i > 0 && keys[i - 1].at >= k.at {
            return Err(MotionError::new("MOTION_EFFECTOR_KEYS", format!("key {i} is not later than the one before it")));
        }
    }
    let first = keys[0];
    let last = keys[keys.len() - 1];
    if now <= first.at {
        return Ok((first.strength, first.phase, first.falloff_mix));
    }
    if now >= last.at {
        return Ok((last.strength, last.phase, last.falloff_mix));
    }
    // `now` lies strictly between two keys; `partition_point` finds the first key after it.
    let hi = keys.partition_point(|k| k.at <= now);
    let (a, b) = (keys[hi - 1], keys[hi]);
    let span = (b.at.0 as i128) - (a.at.0 as i128);
    let t = ((now.0 as i128) - (a.at.0 as i128)) as f64 / span as f64;
    let lerp = |x: f64, y: f64| x + (y - x) * t;
    Ok((lerp(a.strength, b.strength), lerp(a.phase, b.phase), lerp(a.falloff_mix, b.falloff_mix)))
}

impl Effector {
    /// This effector with the keyed strength, phase and falloff blend at `now` applied to every copy.
    pub fn apply_all_keyed(&self, copies: &[Instance], keys: &[EffectorKey], now: Tick) -> Result<Vec<Instance>, MotionError> {
        let (strength, phase, mix) = sample_keys(keys, now)?;
        let at = Effector { strength, ..*self };
        copies.iter().map(|c| at.apply_mixed(c, copies.len(), phase, mix)).collect()
    }
}
