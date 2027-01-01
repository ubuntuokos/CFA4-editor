//! Basic particle emitter (N-7, CFA4-UNREAL-CAPABILITY-ADAPTATION-001 §31).
//!
//! One emitter makes particles at a steady rate. Every particle is a closed-form function of the
//! emitter's numbers, its seed, its index and the time, so any frame is computed without simulating the
//! frames before it, and every machine gets the same frame (determinism rule G-8). There is no module
//! graph and no event system: speed, lifetime, gravity, air resistance, a size curve and a colour curve, drawn as a
//! point or as a round sprite.
//!
//! Particle `i` is born at `i / rate` seconds, lives `life` seconds, leaves the origin at an angle drawn
//! from `direction ± spread / 2` with a speed of `speed * (1 ± speed_random)` (a seeded hash gives both)
//! and then falls under `gravity` (which also carries the wind), slowed by `drag` (CFA4-VFX-001, E5a):
//! with `drag = k > 0` the path is the exact solution of `dv/dt = gravity - k v`, so it stays a closed
//! form. Directions: 0° is up, positive turns clockwise (screen y grows down).
//!
//! An optional [`Floor`] (CFA4-VFX-001, E5b) is a horizontal line the particles bounce off. It keeps
//! the emitter stateless: each particle's impact times are found by bisection from its birth, so a
//! frame still does not depend on the frames before it. After [`MAX_BOUNCES`] bounces, or when the
//! rebound is slower than [`REST_SPEED`], the particle stays on the floor and only slides.
//!
//! Every number is checked first ([`Emitter::validate`]): non-finite or out-of-range values are an error,
//! never a panic, and one frame returns at most [`MAX_PARTICLES`] particles (the newest ones).

use cfa4_geom::Vec2;
use cfa4_time::Tick;

use crate::error::MotionError;
use crate::limits::{MAX_COORD, MAX_DRAG, MAX_LIFE, MAX_PARTICLES, MAX_RATE};

/// Drag smaller than this (per second) is treated as none.
const MIN_DRAG: f64 = 1.0e-6;
/// Most bounces one particle makes before it rests.
pub const MAX_BOUNCES: u32 = 16;
/// A rebound slower than this (pixels per second) ends the bouncing.
const REST_SPEED: f64 = 1.0;
/// Largest swirl, degrees per second.
pub const MAX_SWIRL_DEG: f64 = 3600.0;
/// Halvings per bisection; the interval is at most `MAX_LIFE` seconds long.
const BISECT_STEPS: u32 = 40;

/// How one particle is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Shape {
    /// A dot one pixel wide whatever the size curve says.
    Point,
    /// A soft round sprite whose diameter follows the size curve.
    #[default]
    Sprite,
    /// A filled square whose side is the size curve (VFX-6.4).
    Square,
    /// A five-point star that fits the size curve's circle (VFX-6.4).
    Star,
}

/// Where on the emitter a particle is born (CFA4-VFX-001, VFX-6.1). The area is centred on the
/// origin; `width` and `height` are the [`Emitter`]'s `area_width` and `area_height`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Area {
    /// Every particle leaves the origin itself.
    #[default]
    Point,
    /// A horizontal line `area_width` long.
    Line,
    /// A filled ellipse of `area_width` by `area_height`.
    Circle,
    /// A filled rectangle of `area_width` by `area_height`.
    Box,
}

/// A horizontal floor (y grows down) that particles cannot fall through.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Floor {
    /// Height of the floor line, pixels.
    pub y: f64,
    /// Share of the vertical speed kept after a bounce, 0..=1.
    pub bounce: f64,
    /// Share of the horizontal speed lost at each bounce, 0..=1.
    pub friction: f64,
}

/// The emitter: all numbers are in pixels, seconds and degrees.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Emitter {
    pub origin: Vec2,
    /// Where around the origin particles are born ([`Area::Point`] = at the origin).
    pub area: Area,
    /// Width and height of the birth area, pixels (unused by [`Area::Point`]; a line has no height).
    pub area_width: f64,
    pub area_height: f64,
    /// Particles born per second.
    pub rate: f64,
    /// Seconds a particle lives.
    pub life: f64,
    /// Centre of the cone, degrees; 0 is up, positive is clockwise.
    pub direction_deg: f64,
    /// Width of the cone, degrees (0..=360).
    pub spread_deg: f64,
    /// Start speed, pixels per second.
    pub speed: f64,
    /// Random share of the speed, 0..=1.
    pub speed_random: f64,
    /// Acceleration, pixels per second squared (y grows down, so a positive y falls).
    pub gravity: Vec2,
    /// Air resistance, per second (0 = none).
    pub drag: f64,
    /// Wobble: each particle sways around its path by up to this many pixels (0 = none). A smooth
    /// function of the particle's age and its seed, so it is as repeatable as the flight itself.
    pub turbulence: f64,
    /// How fast the wobble changes, cycles per second.
    pub turbulence_speed: f64,
    /// Swirl: the path turns around the origin by this many degrees per second of age (0 = none).
    pub swirl_deg: f64,
    /// The floor particles bounce off (none = they fall forever).
    pub floor: Option<Floor>,
    /// Sprite diameter at birth and at death, pixels.
    pub size_start: f64,
    pub size_end: f64,
    /// Straight (non-premultiplied) RGBA at birth and at death, each 0..=1; alpha is the opacity.
    pub color_start: [f32; 4],
    pub color_end: [f32; 4],
    /// Also fade the opacity linearly to zero over the lifetime.
    pub fade: bool,
    pub shape: Shape,
    pub seed: u64,
}

/// One live particle at one instant.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Particle {
    /// Birth number (0 is the first particle).
    pub index: u64,
    /// Seconds since birth, `0 <= age < life`.
    pub age: f64,
    pub pos: Vec2,
    /// Dot radius in pixels (at least 0.5; a [`Shape::Point`] is always 0.5).
    pub radius: f64,
    /// Straight RGBA after the colour curve; alpha includes the fade.
    pub color: [f32; 4],
}

impl Default for Emitter {
    fn default() -> Self {
        Self {
            origin: Vec2::ZERO,
            area: Area::Point,
            area_width: 100.0,
            area_height: 100.0,
            rate: 40.0,
            life: 2.0,
            direction_deg: 0.0,
            spread_deg: 60.0,
            speed: 300.0,
            speed_random: 0.3,
            gravity: Vec2::new(0.0, 200.0),
            drag: 0.0,
            turbulence: 0.0,
            turbulence_speed: 1.0,
            swirl_deg: 0.0,
            floor: None,
            size_start: 6.0,
            size_end: 6.0,
            color_start: [1.0, 0.85, 0.4, 1.0],
            color_end: [1.0, 0.85, 0.4, 1.0],
            fade: true,
            shape: Shape::Sprite,
            seed: 0,
        }
    }
}

struct Rng(u64);
impl Rng {
    /// splitmix64 step, 24 bits of it as a float in `[0, 1)`.
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        (((z ^ (z >> 31)) >> 40) as f32 / (1u64 << 24) as f32) as f64
    }
    fn signed(&mut self) -> f64 {
        self.next() * 2.0 - 1.0
    }
}

fn err(code: &'static str, msg: String) -> MotionError {
    MotionError::new(code, msg)
}

fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

impl Emitter {
    /// Checks every number; the sampling functions call it first.
    pub fn validate(&self) -> Result<(), MotionError> {
        let in_range = |v: f64, lo: f64, hi: f64| v.is_finite() && (lo..=hi).contains(&v);
        let ok = |name: &str, v: f64, lo: f64, hi: f64| {
            if in_range(v, lo, hi) { Ok(()) } else { Err(err("MOTION_PARTICLE_RANGE", format!("`{name}` must be a number in {lo}..={hi}, got {v}"))) }
        };
        ok("origin.x", self.origin.x, -MAX_COORD, MAX_COORD)?;
        ok("origin.y", self.origin.y, -MAX_COORD, MAX_COORD)?;
        ok("area_width", self.area_width, 0.0, MAX_COORD)?;
        ok("area_height", self.area_height, 0.0, MAX_COORD)?;
        ok("rate", self.rate, 0.0, MAX_RATE)?;
        ok("life", self.life, 0.01, MAX_LIFE)?;
        ok("direction", self.direction_deg, -1.0e6, 1.0e6)?;
        ok("spread", self.spread_deg, 0.0, 360.0)?;
        ok("speed", self.speed, 0.0, 1.0e5)?;
        ok("speed_random", self.speed_random, 0.0, 1.0)?;
        ok("gravity.x", self.gravity.x, -1.0e5, 1.0e5)?;
        ok("gravity.y", self.gravity.y, -1.0e5, 1.0e5)?;
        ok("drag", self.drag, 0.0, MAX_DRAG)?;
        ok("turbulence", self.turbulence, 0.0, MAX_COORD)?;
        ok("turbulence_speed", self.turbulence_speed, 0.0, 100.0)?;
        ok("swirl", self.swirl_deg, -MAX_SWIRL_DEG, MAX_SWIRL_DEG)?;
        if let Some(f) = self.floor {
            ok("floor.y", f.y, -MAX_COORD, MAX_COORD)?;
            ok("floor.bounce", f.bounce, 0.0, 1.0)?;
            ok("floor.friction", f.friction, 0.0, 1.0)?;
        }
        ok("size_start", self.size_start, 0.0, MAX_COORD)?;
        ok("size_end", self.size_end, 0.0, MAX_COORD)?;
        for (name, c) in [("color_start", self.color_start), ("color_end", self.color_end)] {
            if c.iter().any(|v| !v.is_finite() || !(0.0..=1.0).contains(v)) {
                return Err(err("MOTION_PARTICLE_COLOR", format!("`{name}` must be four numbers in 0..=1, got {c:?}")));
            }
        }
        Ok(())
    }

    /// Radius a particle of normalised age `u` (0..1) is drawn with.
    fn radius_at(&self, u: f64) -> f64 {
        match self.shape {
            Shape::Point => 0.5,
            Shape::Sprite | Shape::Square | Shape::Star => (lerp(self.size_start, self.size_end, u) / 2.0).max(0.5),
        }
    }

    /// `(run, fall)`: the distance covered in `age` seconds per unit of start speed and per unit of
    /// acceleration. Below [`MIN_DRAG`] the drag terms would only add rounding noise, so the path is
    /// the ballistic one.
    fn travel(&self, age: f64) -> (f64, f64) {
        if self.drag < MIN_DRAG {
            return (age, 0.5 * age * age);
        }
        let run = -(-self.drag * age).exp_m1() / self.drag;
        (run, (age - run) / self.drag)
    }

    /// Vertical speed `tau` seconds after leaving with `vy`.
    fn vy_after(&self, vy: f64, tau: f64) -> f64 {
        let (run, _) = self.travel(tau);
        let decay = if self.drag < MIN_DRAG { 1.0 } else { (-self.drag * tau).exp() };
        vy * decay + self.gravity.y * run
    }

    /// The first time in `(0, span]` at which a particle at height `y` with vertical speed `vy`
    /// reaches the floor moving down. The vertical speed changes monotonically, so the time spent
    /// moving down is one interval and the height rises monotonically inside it.
    fn impact(&self, y: f64, vy: f64, floor: f64, span: f64) -> Option<f64> {
        // the point where `after` turns from false to true in `(lo, hi]`
        let bisect = |mut lo: f64, mut hi: f64, after: &dyn Fn(f64) -> bool| {
            for _ in 0..BISECT_STEPS {
                let mid = 0.5 * (lo + hi);
                if after(mid) {
                    hi = mid;
                } else {
                    lo = mid;
                }
            }
            hi
        };
        let height = |t: f64| {
            let (run, fall) = self.travel(t);
            y + vy * run + self.gravity.y * fall
        };
        let (from, to) = match (vy > 0.0, self.vy_after(vy, span) > 0.0) {
            (true, true) => (0.0, span),
            (false, true) => (bisect(0.0, span, &|t| self.vy_after(vy, t) > 0.0), span),
            (true, false) => (0.0, bisect(0.0, span, &|t| self.vy_after(vy, t) <= 0.0)),
            (false, false) => return None,
        };
        (height(to) >= floor).then(|| bisect(from, to, &|t| height(t) >= floor))
    }

    /// Where a particle that left the origin with `velocity` is after `age` seconds.
    fn position(&self, start: Vec2, velocity: Vec2, age: f64) -> Vec2 {
        let mut p = start;
        let mut v = velocity;
        let mut left = age;
        let Some(floor) = self.floor else {
            let (run, fall) = self.travel(left);
            return Vec2::new(p.x + v.x * run + self.gravity.x * fall, p.y + v.y * run + self.gravity.y * fall);
        };
        p.y = p.y.min(floor.y);
        for bounce in 0..MAX_BOUNCES {
            let Some(hit) = self.impact(p.y, v.y, floor.y, left) else {
                let (run, fall) = self.travel(left);
                return Vec2::new(p.x + v.x * run + self.gravity.x * fall, (p.y + v.y * run + self.gravity.y * fall).min(floor.y));
            };
            let (run, fall) = self.travel(hit);
            let decay = if self.drag < MIN_DRAG { 1.0 } else { (-self.drag * hit).exp() };
            p = Vec2::new(p.x + v.x * run + self.gravity.x * fall, floor.y);
            v = Vec2::new((v.x * decay + self.gravity.x * run) * (1.0 - floor.friction), -self.vy_after(v.y, hit) * floor.bounce);
            left -= hit;
            if -v.y < REST_SPEED || bounce + 1 == MAX_BOUNCES || left <= 0.0 {
                break;
            }
        }
        // resting: slide along the floor
        let (run, fall) = self.travel(left.max(0.0));
        Vec2::new(p.x + v.x * run + self.gravity.x * fall, floor.y)
    }

    /// Where particle `index` is born: the origin plus a seeded point of the birth area. A separate
    /// random stream from [`start_velocity`](Self::start_velocity), so the area never changes the
    /// directions or speeds, and [`Area::Point`] draws nothing (the old frames stay the same).
    fn start_point(&self, index: u64) -> Vec2 {
        let mut rng = Rng(self.seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ index.wrapping_mul(0xD6E8_FEB8_6659_FD93) ^ 0xA5A5_5A5A);
        let (w, h) = (self.area_width, self.area_height);
        let (dx, dy) = match self.area {
            Area::Point => (0.0, 0.0),
            Area::Line => (rng.signed() * w / 2.0, 0.0),
            Area::Box => (rng.signed() * w / 2.0, rng.signed() * h / 2.0),
            Area::Circle => {
                // uniform over the ellipse: radius from the square root of a uniform number
                let a = rng.next() * std::f64::consts::TAU;
                let r = rng.next().sqrt();
                (a.cos() * r * w / 2.0, a.sin() * r * h / 2.0)
            }
        };
        Vec2::new(self.origin.x + dx, self.origin.y + dy)
    }

    /// Where particle `index` is at `age`: the flight, then the swirl around the origin, then the wobble
    /// (the wobble is zero at birth). A resting particle stays on the floor line.
    fn path(&self, index: u64, age: f64) -> Vec2 {
        let mut p = self.position(self.start_point(index), self.start_velocity(index), age);
        if self.swirl_deg != 0.0 {
            let (sin, cos) = (self.swirl_deg.to_radians() * age).sin_cos();
            let (dx, dy) = (p.x - self.origin.x, p.y - self.origin.y);
            p = Vec2::new(self.origin.x + dx * cos - dy * sin, self.origin.y + dx * sin + dy * cos);
        }
        if self.turbulence > 0.0 {
            let mut rng = Rng(self.seed.wrapping_mul(0xC2B2_AE3D_27D4_EB4F) ^ index.wrapping_mul(0x1656_67B1_9E37_79F9) ^ 0x5EED);
            let w = std::f64::consts::TAU * self.turbulence_speed * age;
            let sway = |rng: &mut Rng| {
                let (p1, p2) = (rng.next() * std::f64::consts::TAU, rng.next() * std::f64::consts::TAU);
                // two slow sines of different speed, both zero at age 0, summing to at most 1
                ((w + p1).sin() - p1.sin() + 0.5 * ((2.3 * w + p2).sin() - p2.sin())) / 3.0
            };
            let (sx, sy) = (sway(&mut rng), sway(&mut rng));
            p = Vec2::new(p.x + self.turbulence * sx, p.y + self.turbulence * sy);
        }
        if let Some(f) = self.floor {
            p.y = p.y.min(f.y);
        }
        p
    }

    /// The velocity particle `index` leaves the origin with (from the seed alone).
    fn start_velocity(&self, index: u64) -> Vec2 {
        let mut rng = Rng(self.seed.wrapping_mul(0x2545_F491_4F6C_DD1D) ^ index.wrapping_mul(0x9E37_79B9));
        let a = self.direction_deg.to_radians() + self.spread_deg.to_radians() * (rng.next() - 0.5);
        let v = self.speed * (1.0 + self.speed_random * rng.signed()).max(0.0);
        Vec2::new(a.sin() * v, -a.cos() * v)
    }

    /// Where particle `index` was at `age` seconds after its birth (its trail), on the same path as
    /// [`particles_at`](Self::particles_at), which has to have accepted these numbers. `None` for an
    /// age outside its life.
    pub fn position_at(&self, index: u64, age: f64) -> Option<Vec2> {
        if !(0.0..self.life).contains(&age) {
            return None;
        }
        Some(self.path(index, age)).filter(|p| p.x.is_finite() && p.y.is_finite())
    }

    /// The particles alive at `now`, oldest first, at most `limit` of them (the newest ones; `limit` is
    /// itself capped at [`MAX_PARTICLES`]). Before time 0, or with a rate of 0, there are none.
    pub fn particles_at(&self, now: Tick, limit: usize) -> Result<Vec<Particle>, MotionError> {
        self.validate()?;
        let t = now.seconds();
        if !t.is_finite() || t < 0.0 || self.rate <= 0.0 {
            return Ok(Vec::new());
        }
        let limit = limit.min(MAX_PARTICLES) as f64;
        let last = (t * self.rate).floor();
        let first = ((t - self.life) * self.rate).ceil().max(0.0);
        let count = (last - first + 1.0).clamp(0.0, limit);
        let first = last - count + 1.0;
        let mut out = Vec::with_capacity(count as usize);
        for n in 0..count as u64 {
            let i = first + n as f64;
            let age = t - i / self.rate;
            if !(0.0..self.life).contains(&age) {
                continue;
            }
            let pos = self.path(i as u64, age);
            let u = age / self.life;
            let mut color = [0.0f32; 4];
            for (k, c) in color.iter_mut().enumerate() {
                *c = lerp(self.color_start[k] as f64, self.color_end[k] as f64, u) as f32;
            }
            if self.fade {
                color[3] *= (1.0 - u) as f32;
            }
            if !pos.x.is_finite() || !pos.y.is_finite() || color[3] <= 0.0 {
                continue;
            }
            out.push(Particle { index: i as u64, age, pos, radius: self.radius_at(u), color });
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn secs(s: f64) -> Tick {
        Tick::from_seconds_f64(s)
    }

    fn base() -> Emitter {
        Emitter {
            origin: Vec2::new(100.0, 100.0),
            rate: 10.0,
            life: 1.0,
            spread_deg: 0.0,
            speed_random: 0.0,
            speed: 50.0,
            gravity: Vec2::ZERO,
            fade: false,
            ..Emitter::default()
        }
    }

    #[test]
    fn none_before_the_start_and_with_no_rate() {
        let e = base();
        assert!(e.particles_at(secs(-1.0), 100).unwrap().is_empty());
        assert!(Emitter { rate: 0.0, ..e }.particles_at(secs(3.0), 100).unwrap().is_empty());
    }

    #[test]
    fn flight_follows_the_formula_up_with_gravity() {
        let e = Emitter { gravity: Vec2::new(0.0, 100.0), ..base() };
        let ps = e.particles_at(secs(0.5), 100).unwrap();
        // births at 0.0, 0.1 ... 0.5 -> six live particles, the oldest is 0.5 s old
        assert_eq!(ps.len(), 6);
        let p = ps[0];
        assert_eq!(p.index, 0);
        assert!((p.age - 0.5).abs() < 1e-9);
        // straight up at 50 px/s, then 0.5 * 100 * 0.25 down
        assert!((p.pos.x - 100.0).abs() < 1e-9);
        assert!((p.pos.y - (100.0 - 25.0 + 12.5)).abs() < 1e-9, "{:?}", p.pos);
    }

    #[test]
    fn direction_turns_clockwise_and_wind_pushes_sideways() {
        let right = Emitter { direction_deg: 90.0, ..base() }.particles_at(secs(0.5), 100).unwrap();
        assert!((right[0].pos.x - 125.0).abs() < 1e-6 && (right[0].pos.y - 100.0).abs() < 1e-6, "{:?}", right[0].pos);
        let wind = Emitter { speed: 0.0, gravity: Vec2::new(-40.0, 0.0), ..base() }.particles_at(secs(0.5), 100).unwrap();
        assert!((wind[0].pos.x - (100.0 - 5.0)).abs() < 1e-9);
    }

    #[test]
    fn drag_slows_the_flight_and_gives_a_terminal_speed() {
        let at = |e: Emitter, s: f64| e.particles_at(secs(s), 100).unwrap()[0].pos;
        let e = Emitter { direction_deg: 90.0, life: 100.0, rate: 0.01, ..base() };
        // a tiny drag is the ballistic path, bit for bit
        assert_eq!(at(e, 2.0), at(Emitter { drag: 1.0e-9, ..e }, 2.0));
        // horizontal flight: x = v (1 - e^-kt) / k
        let x = at(Emitter { drag: 2.0, ..e }, 1.0).x;
        assert!((x - (100.0 + 50.0 * (1.0 - (-2.0f64).exp()) / 2.0)).abs() < 1e-9, "{x}");
        // falling: after a long time the speed settles at gravity / drag
        let fall = Emitter { speed: 0.0, gravity: Vec2::new(0.0, 100.0), drag: 4.0, ..e };
        assert!(((at(fall, 11.0).y - at(fall, 10.0).y) - 25.0).abs() < 1e-6);
        // the smallest drag that counts agrees with the ballistic path
        let near = at(Emitter { drag: MIN_DRAG, gravity: Vec2::new(0.0, 100.0), ..e }, 1.0);
        let none = at(Emitter { gravity: Vec2::new(0.0, 100.0), ..e }, 1.0);
        assert!((near.x - none.x).abs() < 1e-3 && (near.y - none.y).abs() < 1e-3, "{near:?} {none:?}");
    }

    #[test]
    fn the_floor_bounces_and_nothing_falls_through() {
        let floor = Floor { y: 200.0, bounce: 0.5, friction: 0.0 };
        let e = Emitter { speed: 0.0, gravity: Vec2::new(0.0, 200.0), floor: Some(floor), rate: 0.01, life: 100.0, ..base() };
        let y = |e: Emitter, s: f64| e.particles_at(secs(s), 10).unwrap()[0].pos.y;
        // 100 px of fall takes exactly 1 s; before that the floor changes nothing
        assert_eq!(y(e, 0.9), y(Emitter { floor: None, ..e }, 0.9));
        assert!((y(e, 1.0) - 200.0).abs() < 1e-6);
        // rebounds with half the speed: the top of the first hop is a quarter of the drop
        assert!((y(e, 1.5) - 175.0).abs() < 1e-6, "{}", y(e, 1.5));
        // it comes to rest and stays
        assert_eq!(y(e, 50.0), 200.0);
        assert_eq!(y(Emitter { floor: Some(Floor { bounce: 0.0, ..floor }), ..e }, 1.5), 200.0);
        // never below the floor, whatever the drag, the wind or the direction of gravity
        for (gy, drag, speed) in [(200.0, 0.0, 300.0), (200.0, 3.0, 300.0), (-200.0, 1.0, 400.0), (0.0, 0.0, 400.0), (5000.0, 0.0, 5000.0)] {
            let e = Emitter { spread_deg: 360.0, speed, drag, gravity: Vec2::new(40.0, gy), rate: 50.0, life: 5.0, floor: Some(floor), ..base() };
            for s in [0.1, 0.7, 1.9, 4.9] {
                assert!(e.particles_at(secs(s), 500).unwrap().iter().all(|p| p.pos.y <= 200.0 + 1e-6 && p.pos.x.is_finite()), "gy {gy} drag {drag} at {s}");
            }
        }
        // born below the floor: put on it
        assert!(y(Emitter { origin: Vec2::new(0.0, 500.0), ..e }, 0.5) <= 200.0);
        // friction takes horizontal speed at each bounce
        let side = |friction| {
            let e = Emitter { direction_deg: 90.0, speed: 50.0, floor: Some(Floor { friction, ..floor }), ..e };
            e.particles_at(secs(2.0), 10).unwrap()[0].pos.x
        };
        assert!(side(0.5) < side(0.0));
        // the same frame whatever was sampled before
        let at = e.particles_at(secs(2.0), 10).unwrap();
        e.particles_at(secs(10.0), 10).unwrap();
        assert_eq!(at, e.particles_at(secs(2.0), 10).unwrap());
    }

    #[test]
    fn is_a_pure_function_of_time_and_seed() {
        let e = Emitter { spread_deg: 120.0, speed_random: 0.5, seed: 7, ..base() };
        let a = e.particles_at(secs(0.95), 100).unwrap();
        // the same frame without sampling any frame before it
        assert_eq!(a, e.particles_at(secs(0.95), 100).unwrap());
        let other = Emitter { seed: 8, ..e }.particles_at(secs(0.95), 100).unwrap();
        assert_ne!(a, other);
        // the spread keeps every start direction inside the cone
        for p in e.particles_at(secs(0.05), 100).unwrap() {
            let (dx, dy) = (p.pos.x - 100.0, 100.0 - p.pos.y);
            let ang = dx.atan2(dy).to_degrees();
            assert!(ang.abs() <= 60.0 + 1e-6, "{ang}");
        }
    }

    #[test]
    fn size_and_colour_curves_and_fade() {
        let e = Emitter { size_start: 20.0, size_end: 4.0, color_start: [1.0, 0.0, 0.0, 1.0], color_end: [0.0, 0.0, 1.0, 1.0], fade: true, ..base() };
        let ps = e.particles_at(secs(0.5), 100).unwrap();
        let oldest = ps[0]; // half way through its life
        assert!((oldest.radius - 6.0).abs() < 1e-9, "{}", oldest.radius);
        assert!((oldest.color[0] - 0.5).abs() < 1e-6 && (oldest.color[2] - 0.5).abs() < 1e-6);
        assert!((oldest.color[3] - 0.5).abs() < 1e-6, "fade");
        let newest = ps[ps.len() - 1];
        assert!((newest.radius - 10.0).abs() < 1e-9 && (newest.color[3] - 1.0).abs() < 1e-6);
        // a point stays one pixel wide, a tiny sprite never vanishes
        assert_eq!(Emitter { shape: Shape::Point, ..e }.particles_at(secs(0.5), 100).unwrap()[0].radius, 0.5);
        assert_eq!(Emitter { size_start: 0.0, size_end: 0.0, ..e }.particles_at(secs(0.5), 100).unwrap()[0].radius, 0.5);
    }

    #[test]
    fn the_newest_particles_win_when_the_limit_is_low() {
        let e = Emitter { rate: 1000.0, life: 3600.0, ..base() };
        let ps = e.particles_at(secs(5.0), 10).unwrap();
        assert_eq!(ps.len(), 10);
        assert_eq!(ps.last().map(|p| p.index), Some(5000));
        // never more than MAX_PARTICLES, however large the request or the backlog
        assert_eq!(e.particles_at(secs(30.0), usize::MAX).unwrap().len(), MAX_PARTICLES);
    }

    #[test]
    fn a_trail_point_is_where_the_particle_was() {
        let e = Emitter { spread_deg: 200.0, speed_random: 0.5, gravity: Vec2::new(10.0, 90.0), drag: 1.0, ..base() };
        let then = e.particles_at(secs(0.55), 100).unwrap()[0];
        assert_eq!(e.position_at(then.index, then.age), Some(then.pos));
        assert_eq!(e.position_at(then.index, -0.1), None);
        assert_eq!(e.position_at(then.index, f64::NAN), None);
    }

    #[test]
    fn hostile_numbers_are_errors_not_panics() {
        for bad in [f64::NAN, f64::INFINITY, -1.0e300, 1.0e300] {
            for f in [
                |e: &mut Emitter, v| e.rate = v,
                |e: &mut Emitter, v| e.life = v,
                |e: &mut Emitter, v| e.speed = v,
                |e: &mut Emitter, v| e.spread_deg = v,
                |e: &mut Emitter, v| e.gravity.y = v,
                |e: &mut Emitter, v| e.drag = v,
                |e: &mut Emitter, v| e.origin.x = v,
                |e: &mut Emitter, v| e.size_end = v,
                |e: &mut Emitter, v| e.speed_random = v,
            ] {
                let mut e = base();
                f(&mut e, bad);
                assert!(e.particles_at(secs(1.0), 10).is_err(), "{bad}");
            }
        }
        for bad in [f64::NAN, -2.0, 1.0e300] {
            for floor in
                [Floor { y: bad, bounce: 0.5, friction: 0.0 }, Floor { y: 0.0, bounce: bad, friction: 0.0 }, Floor { y: 0.0, bounce: 0.5, friction: bad }]
            {
                // -2 is a fine floor height but not a fine share
                assert_eq!(Emitter { floor: Some(floor), ..base() }.validate().is_err(), !(floor.y == -2.0), "{floor:?}");
            }
        }
        let e = Emitter { color_end: [f32::NAN, 0.0, 0.0, 1.0], ..base() };
        assert_eq!(e.particles_at(secs(1.0), 10).unwrap_err().code, "MOTION_PARTICLE_COLOR");
        let e = Emitter { color_start: [2.0, 0.0, 0.0, 1.0], ..base() };
        assert!(e.validate().is_err());
        // the largest time and the largest rate are still fine
        assert!(Emitter { rate: MAX_RATE, ..base() }.particles_at(Tick::MAX, 10).is_ok());
        assert!(base().particles_at(Tick::MIN, 10).unwrap().is_empty());
    }

    // ---- VFX-6.1: birth areas ----

    #[test]
    fn a_point_area_is_the_old_emitter_bit_for_bit() {
        let old = Emitter { area: Area::Point, area_width: 1.0e5, area_height: 7.0, ..base() };
        let a = old.particles_at(secs(0.9), 100).unwrap();
        let b = Emitter { area_width: 3.0, area_height: 3.0, ..base() }.particles_at(secs(0.9), 100).unwrap();
        assert_eq!(a, b);
        // the birth point is exactly the origin, whatever the index
        for i in 0..20 {
            assert_eq!(old.start_point(i), old.origin);
        }
    }

    #[test]
    fn areas_keep_particles_inside_and_do_not_change_the_flight() {
        let point = base();
        for area in [Area::Line, Area::Circle, Area::Box] {
            let e = Emitter { area, area_width: 80.0, area_height: 40.0, ..base() };
            let (mut sx, mut sy) = (0.0f64, 0.0f64);
            for i in 0..2000u64 {
                let p = e.start_point(i);
                let (dx, dy) = (p.x - 100.0, p.y - 100.0);
                assert!(dx.abs() <= 40.0 + 1e-9 && dy.abs() <= 20.0 + 1e-9, "{area:?} {dx} {dy}");
                if area == Area::Line {
                    assert_eq!(dy, 0.0);
                }
                if area == Area::Circle {
                    assert!((dx / 40.0).powi(2) + (dy / 20.0).powi(2) <= 1.0 + 1e-9);
                }
                sx += dx;
                sy += dy;
                // the direction and speed come from the other stream, so they are the same
                assert_eq!(e.start_velocity(i), point.start_velocity(i));
            }
            // roughly centred
            assert!((sx / 2000.0).abs() < 3.0 && (sy / 2000.0).abs() < 2.0, "{area:?}");
        }
    }

    #[test]
    fn an_area_particle_is_the_same_at_any_frame_and_hostile_sizes_are_refused() {
        let e = Emitter { area: Area::Circle, area_width: 200.0, area_height: 200.0, gravity: Vec2::new(0.0, 100.0), ..base() };
        let direct = e.particles_at(secs(0.8), 100).unwrap();
        // visit other frames first (random access), then the same frame again
        for t in [0.1, 3.0, 0.5] {
            e.particles_at(secs(t), 100).unwrap();
        }
        assert_eq!(direct, e.particles_at(secs(0.8), 100).unwrap());
        assert_eq!(e.position_at(direct[0].index, direct[0].age), Some(direct[0].pos));
        for bad in [f64::NAN, -1.0, 1.0e300, f64::INFINITY] {
            assert!(Emitter { area_width: bad, ..e }.validate().is_err(), "{bad}");
            assert!(Emitter { area_height: bad, ..e }.validate().is_err(), "{bad}");
        }
    }

    // ---- VFX-6.2: swirl and turbulence ----

    #[test]
    fn swirl_and_turbulence_off_are_the_old_emitter_bit_for_bit() {
        let old = base().particles_at(secs(0.9), 100).unwrap();
        let off = Emitter { turbulence: 0.0, turbulence_speed: 77.0, swirl_deg: 0.0, ..base() }.particles_at(secs(0.9), 100).unwrap();
        assert_eq!(old, off);
    }

    #[test]
    fn swirl_turns_the_path_around_the_origin() {
        // straight up 50 px/s; after 0.5 s it is 25 px above the origin; a swirl of 90°/s turns it 45°
        let e = Emitter { swirl_deg: 90.0, ..base() };
        let p = e.particles_at(secs(0.5), 100).unwrap()[0].pos;
        let a = 45.0f64.to_radians();
        assert!((p.x - (100.0 + 25.0 * a.sin())).abs() < 1e-9 && (p.y - (100.0 - 25.0 * a.cos())).abs() < 1e-9, "{p:?}");
        // the distance from the origin is unchanged by the swirl
        assert!(((p.x - 100.0).hypot(p.y - 100.0) - 25.0).abs() < 1e-9);
    }

    #[test]
    fn turbulence_starts_at_zero_stays_in_range_and_is_repeatable() {
        let e = Emitter { turbulence: 30.0, turbulence_speed: 2.0, ..base() };
        let plain = base();
        for i in 0..200u64 {
            assert_eq!(e.position_at(i, 0.0), plain.position_at(i, 0.0));
            for k in 1..20 {
                let age = k as f64 * 0.05;
                let (a, b) = (e.position_at(i, age).unwrap(), plain.position_at(i, age).unwrap());
                assert!((a.x - b.x).abs() <= 30.0 + 1e-9 && (a.y - b.y).abs() <= 30.0 + 1e-9, "{i} {age}");
            }
        }
        // some wobble really happens, and it differs between particles
        let d = |i| {
            let (a, b) = (e.position_at(i, 0.6).unwrap(), plain.position_at(i, 0.6).unwrap());
            (a.x - b.x, a.y - b.y)
        };
        assert!(d(1) != (0.0, 0.0) && d(1) != d(2));
        // the same frame after visiting others
        let first = e.particles_at(secs(0.8), 100).unwrap();
        e.particles_at(secs(0.1), 100).unwrap();
        assert_eq!(first, e.particles_at(secs(0.8), 100).unwrap());
    }

    #[test]
    fn hostile_swirl_and_turbulence_are_refused_and_nothing_sinks_below_the_floor() {
        for bad in [f64::NAN, -1.0, 1.0e300] {
            assert!(Emitter { turbulence: bad, ..base() }.validate().is_err(), "{bad}");
            assert!(Emitter { turbulence_speed: bad, ..base() }.validate().is_err(), "{bad}");
        }
        for bad in [f64::NAN, 3601.0, -3601.0] {
            assert!(Emitter { swirl_deg: bad, ..base() }.validate().is_err(), "{bad}");
        }
        let e = Emitter {
            turbulence: 500.0,
            swirl_deg: 3600.0,
            floor: Some(Floor { y: 120.0, bounce: 0.5, friction: 0.1 }),
            gravity: Vec2::new(0.0, 300.0),
            ..base()
        };
        for t in [0.3, 0.9, 5.0] {
            for p in e.particles_at(secs(t), 100).unwrap() {
                assert!(p.pos.y <= 120.0 + 1e-9, "{:?}", p.pos);
            }
        }
    }
}
