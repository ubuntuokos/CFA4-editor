//! PCM → DSD: interpolation to the DSD rate, then a 5th-order 1-bit sigma-delta modulator.
//!
//! - **Interpolation:** a polyphase Kaiser FIR raises the PCM rate eightfold (512-tap
//!   prototype, β = 9), then linear interpolation reaches the DSD rate. The linear stage only
//!   has to keep images out of the audio band; its droop is 0.02 dB at 20 kHz for 88.2 kHz input.
//! - **Modulator:** error-feedback form `v = u + (NTF − 1)·e`, `y = sign(v)`, `e = y − v`, so
//!   `y = u + NTF·e`. The noise transfer function has its five zeros at DC and Butterworth
//!   high-pass poles, with the cut-off chosen so the out-of-band gain is 1.5 (the usual stability
//!   rule for 1-bit modulators, "Lee's rule"). The design is computed once from these rules;
//!   [`Ntf::design`] documents the steps.
//! - **Streaming:** [`Encoder`] takes PCM in pieces of any size and returns whole bytes, so a
//!   long export never holds the whole programme; [`encode`] is the one-shot form.
//! - **Level:** PCM ±1.0 maps to ±0.5 (50 % modulation, the SACD 0 dB reference). The input is
//!   clipped there, which keeps the modulator stable; if its state still runs away the filter
//!   is reset (counted in [`Stats::resets`]), so the output never becomes garbage.

use crate::{Container, Dsd, Error, MAX_CHANNELS, Result, check_rate};

/// Order of the modulator.
pub const ORDER: usize = 5;
/// Out-of-band gain of the noise transfer function.
pub const NTF_MAX_GAIN: f64 = 1.5;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct C(f64, f64);

impl C {
    fn mul(self, o: C) -> C {
        C(self.0 * o.0 - self.1 * o.1, self.0 * o.1 + self.1 * o.0)
    }
    fn div(self, o: C) -> C {
        let d = o.0 * o.0 + o.1 * o.1;
        C((self.0 * o.0 + self.1 * o.1) / d, (self.1 * o.0 - self.0 * o.1) / d)
    }
    fn abs(self) -> f64 {
        self.0.hypot(self.1)
    }
}

/// The noise transfer function `NTF(z) = (1 − z⁻¹)⁵ / D(z⁻¹)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ntf {
    /// `D` without its leading 1: `d[0]` multiplies z⁻¹.
    pub d: [f64; ORDER],
    /// `(1 − z⁻¹)⁵ − D`, without the (zero) leading term.
    pub b: [f64; ORDER],
}

impl Ntf {
    /// The design:
    /// 1. Analog Butterworth low-pass prototype poles `s_k = exp(iπ(2k + N + 1) / 2N)`.
    /// 2. High-pass transform with the pre-warped cut-off `Ωc = 2 tan(π fc)`: `p = Ωc / s_k`.
    /// 3. Bilinear transform: `z_k = (2 + p) / (2 − p)`.
    /// 4. The NTF keeps the poles, puts all zeros at z = 1 and is monic, so `h[0] = 1` (the
    ///    loop is realisable). Its gain at Nyquist is `2^N / Π|1 + z_k|`; `fc` is found by
    ///    bisection so that this is [`NTF_MAX_GAIN`].
    pub fn design() -> Self {
        let poles = |fc: f64| -> Vec<C> {
            let n = ORDER as f64;
            let wc = 2.0 * (std::f64::consts::PI * fc).tan();
            (0..ORDER)
                .map(|k| {
                    let a = std::f64::consts::PI * (2.0 * k as f64 + n + 1.0) / (2.0 * n);
                    let s = C(a.cos(), a.sin());
                    let p = C(wc, 0.0).div(s);
                    C(2.0 + p.0, p.1).div(C(2.0 - p.0, -p.1))
                })
                .collect()
        };
        let nyquist = |fc: f64| -> f64 { 2f64.powi(ORDER as i32) / poles(fc).iter().map(|z| C(1.0 + z.0, z.1).abs()).product::<f64>() };
        let (mut lo, mut hi) = (1e-5, 0.24);
        for _ in 0..200 {
            let mid = 0.5 * (lo + hi);
            if nyquist(mid) < NTF_MAX_GAIN {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        // D(x) = Π(1 − z_k x), x = z⁻¹; complex poles come in conjugate pairs, so D is real.
        let mut poly = vec![C(1.0, 0.0)];
        for z in poles(0.5 * (lo + hi)) {
            let mut next = vec![C::default(); poly.len() + 1];
            for (i, &c) in poly.iter().enumerate() {
                next[i] = C(next[i].0 + c.0, next[i].1 + c.1);
                let m = c.mul(z);
                next[i + 1] = C(next[i + 1].0 - m.0, next[i + 1].1 - m.1);
            }
            poly = next;
        }
        let numerator = [1.0, -5.0, 10.0, -10.0, 5.0, -1.0];
        let mut d = [0.0; ORDER];
        let mut b = [0.0; ORDER];
        for k in 0..ORDER {
            d[k] = poly[k + 1].0;
            b[k] = numerator[k + 1] - d[k];
        }
        Self { d, b }
    }

    /// |NTF| at `f` cycles per sample.
    pub fn gain(&self, f: f64) -> f64 {
        let w = 2.0 * std::f64::consts::PI * f;
        let x = C(w.cos(), -w.sin()); // z⁻¹
        let mut num = C(1.0, 0.0);
        let mut den = C(1.0, 0.0);
        let mut xp = C(1.0, 0.0);
        let numerator = [-5.0, 10.0, -10.0, 5.0, -1.0];
        for k in 0..ORDER {
            xp = xp.mul(x);
            num = C(num.0 + numerator[k] * xp.0, num.1 + numerator[k] * xp.1);
            den = C(den.0 + self.d[k] * xp.0, den.1 + self.d[k] * xp.1);
        }
        num.div(den).abs()
    }
}

/// What happened while modulating.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    /// Times the modulator state ran away and was reset (0 in normal use).
    pub resets: u64,
}

#[derive(Clone)]
struct Modulator {
    ntf: Ntf,
    e: [f64; ORDER],
    r: [f64; ORDER],
    resets: u64,
}

impl Modulator {
    #[inline]
    fn step(&mut self, u: f64) -> bool {
        let mut r = 0.0;
        for k in 0..ORDER {
            r += self.ntf.b[k] * self.e[k] - self.ntf.d[k] * self.r[k];
        }
        if !r.is_finite() || r.abs() > 64.0 {
            self.e = [0.0; ORDER];
            self.r = [0.0; ORDER];
            self.resets += 1;
            r = 0.0;
        }
        let v = u + r;
        let bit = v >= 0.0;
        let y = if bit { 1.0 } else { -1.0 };
        self.e.copy_within(0..ORDER - 1, 1);
        self.r.copy_within(0..ORDER - 1, 1);
        self.e[0] = y - v;
        self.r[0] = r;
        bit
    }
}

/// The eightfold interpolator's prototype: 64 taps per phase.
const PHASES: usize = 8;
const TAPS_PER_PHASE: usize = 64;
/// The prototype's delay in input samples, so the output lines up with the input.
const DELAY: usize = TAPS_PER_PHASE / 2;

fn interpolation_filter() -> Vec<f64> {
    // Cut off at 0.45 of the input rate (in output cycles per sample), gain = PHASES.
    crate::decimate::kaiser_lowpass(PHASES * TAPS_PER_PHASE, 0.45 / PHASES as f64, 9.0, PHASES as f64)
}

/// One channel's state: the input still needed by the interpolator, the modulator and the bits
/// of the byte being filled.
#[derive(Clone)]
struct Channel {
    m: Modulator,
    /// Scaled input samples; `input[0]` is input sample `base`.
    input: Vec<f64>,
    base: usize,
    prev: f64,
    first: bool,
    byte: u8,
    nbits: u8,
}

impl Channel {
    fn sample(&self, i: isize) -> f64 {
        if i < self.base as isize {
            return 0.0;
        }
        self.input.get(i as usize - self.base).copied().unwrap_or(0.0)
    }
}

/// A streaming PCM → DSD modulator. Every channel gets the same number of input frames, so every
/// call returns the same number of bytes for each channel.
pub struct Encoder {
    phases: Vec<Vec<f64>>,
    linear: usize,
    ratio: u64,
    channels: Vec<Channel>,
    /// Input frames received.
    received: usize,
    /// The next eightfold-rate input index to interpolate.
    next: usize,
    /// Bits written per channel.
    bits: u64,
}

impl Encoder {
    /// A modulator for `channels` channels of PCM at `pcm_rate` into DSD at `dsd_rate`.
    /// `dsd_rate / pcm_rate` must be a whole multiple of 8 (88.2 kHz → DSD64 is 32).
    pub fn new(channels: usize, pcm_rate: u32, dsd_rate: u32) -> Result<Self> {
        check_rate(dsd_rate)?;
        if channels == 0 || channels > MAX_CHANNELS {
            return Err(Error::Unsupported("channel count"));
        }
        if pcm_rate == 0 || !dsd_rate.is_multiple_of(pcm_rate) || !(dsd_rate / pcm_rate).is_multiple_of(PHASES as u32) {
            return Err(Error::Unsupported("PCM rate (must divide the DSD rate by a multiple of 8)"));
        }
        let ntf = Ntf::design();
        let h = interpolation_filter();
        // Polyphase: phase p uses taps p, p + 8, p + 16…
        let phases = (0..PHASES).map(|p| h.iter().skip(p).step_by(PHASES).copied().collect()).collect();
        let m = Modulator { ntf, e: [0.0; ORDER], r: [0.0; ORDER], resets: 0 };
        let ch = Channel { m, input: Vec::new(), base: 0, prev: 0.0, first: true, byte: 0, nbits: 0 };
        Ok(Self {
            phases,
            linear: (dsd_rate / pcm_rate) as usize / PHASES,
            ratio: u64::from(dsd_rate / pcm_rate),
            channels: vec![ch; channels],
            received: 0,
            next: 0,
            bits: 0,
        })
    }

    /// Times the modulator state ran away and was reset, over all channels.
    pub fn stats(&self) -> Stats {
        Stats { resets: self.channels.iter().map(|c| c.m.resets).sum() }
    }

    /// Bits written so far per channel.
    pub fn bits_written(&self) -> u64 {
        self.bits
    }

    /// Feeds one block of planar PCM (±1.0 full scale; the shortest plane sets the length) and
    /// returns the whole bytes it completed, one plane per channel.
    pub fn push(&mut self, pcm: &[Vec<f32>]) -> Vec<Vec<u8>> {
        let n = pcm.iter().take(self.channels.len()).map(Vec::len).min().unwrap_or(0);
        let n = if pcm.len() < self.channels.len() { 0 } else { n };
        for (c, plane) in self.channels.iter_mut().zip(pcm) {
            // NaN (from a broken float source) is silence; infinities clamp like any overload
            c.input.extend(plane[..n].iter().map(|&v| if v.is_nan() { 0.0 } else { f64::from(v.clamp(-1.0, 1.0)) * 0.5 }));
        }
        self.received += n;
        // Index `next` needs input up to `next + DELAY`.
        let until = self.received.saturating_sub(DELAY + 1);
        self.run(until, u64::MAX)
    }

    /// Flushes the filter (the input is taken as silent after its end) and returns the last
    /// bytes, the final one padded with zero bits. After this the stream holds exactly
    /// `frames × dsd_rate / pcm_rate` bits.
    pub fn finish(&mut self) -> Vec<Vec<u8>> {
        let total = self.received as u64 * self.ratio;
        let mut out = self.run(self.received + 1, total);
        for (c, plane) in self.channels.iter_mut().zip(&mut out) {
            if c.nbits > 0 {
                plane.push(c.byte << (8 - c.nbits));
                c.byte = 0;
                c.nbits = 0;
            }
        }
        out
    }

    /// Interpolates input indices `next..until`, writing at most `limit` bits per channel.
    fn run(&mut self, until: usize, limit: u64) -> Vec<Vec<u8>> {
        let start = self.next;
        let mut out = vec![Vec::new(); self.channels.len()];
        let mut bits_after = self.bits;
        for (c, plane) in self.channels.iter_mut().zip(&mut out) {
            let mut bits = self.bits;
            for n in start..until {
                for phase in &self.phases {
                    let mut acc = 0.0;
                    for (k, &v) in phase.iter().enumerate() {
                        acc += v * c.sample(n as isize + DELAY as isize - k as isize);
                    }
                    if c.first {
                        c.prev = acc;
                        c.first = false;
                        continue;
                    }
                    for j in 0..self.linear {
                        if bits >= limit {
                            break;
                        }
                        let t = (j + 1) as f64 / self.linear as f64;
                        let bit = c.m.step(c.prev + (acc - c.prev) * t);
                        c.byte = c.byte << 1 | u8::from(bit);
                        c.nbits += 1;
                        if c.nbits == 8 {
                            plane.push(c.byte);
                            c.byte = 0;
                            c.nbits = 0;
                        }
                        bits += 1;
                    }
                    c.prev = acc;
                }
            }
            // Drop the input no later index needs.
            let keep_from = until.saturating_sub(TAPS_PER_PHASE);
            if keep_from > c.base {
                let drop = (keep_from - c.base).min(c.input.len());
                c.input.drain(..drop);
                c.base += drop;
            }
            bits_after = bits;
        }
        self.next = self.next.max(until);
        self.bits = bits_after;
        out
    }
}

/// Modulates PCM (one plane per channel, ±1.0 full scale) at `pcm_rate` into DSD at
/// `dsd_rate` in one go (see [`Encoder`]).
pub fn encode(pcm: &[Vec<f32>], pcm_rate: u32, dsd_rate: u32) -> Result<(Dsd, Stats)> {
    let mut enc = Encoder::new(pcm.len(), pcm_rate, dsd_rate)?;
    let frames = pcm.iter().map(Vec::len).min().unwrap_or(0);
    if frames == 0 {
        return Err(Error::Empty);
    }
    let mut channels = enc.push(pcm);
    for (all, tail) in channels.iter_mut().zip(enc.finish()) {
        all.extend(tail);
    }
    let samples = frames as u64 * u64::from(dsd_rate / pcm_rate);
    Ok((Dsd { rate: dsd_rate, samples, channels, container: Container::Dsf, truncated: false }, enc.stats()))
}
