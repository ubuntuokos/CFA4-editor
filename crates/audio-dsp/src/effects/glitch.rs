//! Audio glitch effects (CFA4-SHADERS-001 H7): Bitcrusher and Stutter.
//!
//! CFA4's own code. The idea comes from entropictron's glitch modules (GPL-3.0, reviewed as an
//! idea only); no code was taken from it.
//!
//! Both effects follow the media position, not just the samples they have seen: the host sets
//! `sync_hi` (whole seconds) and `sync_lo` (the fraction) to the media time of each block, so a
//! sample-and-hold step or a stutter cycle falls on the same samples however playback started.
//! Without these calls they count from the first sample they process.

use crate::{AudioEffect, ParamSpec, ParamValues, Smoothed, Unit, block_len, param_plumbing};

/// Media time parameters shared by both effects.
const SYNC_HI: ParamSpec = ParamSpec::new("sync_hi", "Sync Seconds", 0.0, 1.0e7, 0.0, Unit::Seconds);
const SYNC_LO: ParamSpec = ParamSpec::new("sync_lo", "Sync Fraction", 0.0, 1.0, 0.0, Unit::None);

/// The media sample position the host's sync parameters name.
fn sync_pos(pv: &ParamValues, sr: f32) -> i64 {
    let hi = f64::from(pv.v("sync_hi")).max(0.0);
    let lo = f64::from(pv.v("sync_lo")).clamp(0.0, 1.0);
    let sr = f64::from(sr);
    // hi ≤ 1e7 s and sr ≤ a few 100 kHz: far inside i64
    (hi * sr).round() as i64 + (lo * sr).round() as i64
}

/// SplitMix64: a fixed, well-mixed hash.
fn mix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

// ------------------------------------------------------------------------------ Bitcrusher

/// Bitcrusher: quantises to `bits` and holds every `downsample`-th sample (sample-rate
/// reduction), mixed with the dry signal.
pub struct Bitcrusher {
    pv: ParamValues,
    sr: f32,
    mix: Smoothed,
    held: Vec<f32>,
    /// Media sample position of the next sample.
    pos: i64,
    /// The sync values last applied.
    synced: (f32, f32),
}

impl Bitcrusher {
    pub const PARAMS: &'static [ParamSpec] = &[
        ParamSpec::new("bits", "Bit Depth", 1.0, 24.0, 8.0, Unit::None),
        ParamSpec::new("downsample", "Downsample", 1.0, 64.0, 4.0, Unit::None),
        ParamSpec::new("mix", "Mix", 0.0, 100.0, 100.0, Unit::Percent),
        SYNC_HI,
        SYNC_LO,
    ];

    pub fn new(sample_rate: f32, channels: usize) -> Self {
        let sr = if sample_rate.is_finite() && sample_rate > 0.0 { sample_rate } else { 48000.0 };
        let mut s = Bitcrusher {
            pv: ParamValues::new(Self::PARAMS),
            sr,
            mix: Smoothed::with_ms(1.0, sr, 20.0),
            held: vec![0.0; channels.max(1)],
            pos: 0,
            synced: (0.0, 0.0),
        };
        s.apply_params(true);
        s
    }

    fn apply_params(&mut self, snap: bool) {
        self.mix.set(self.pv.v("mix") / 100.0);
        if snap {
            self.mix.snap();
        }
    }

    /// Follow a new media position (checked per block, so `sync_hi` and `sync_lo` may be set
    /// one after the other).
    fn follow_sync(&mut self) {
        let sync = (self.pv.v("sync_hi"), self.pv.v("sync_lo"));
        if sync != self.synced {
            self.synced = sync;
            self.pos = sync_pos(&self.pv, self.sr);
        }
    }
}

impl AudioEffect for Bitcrusher {
    param_plumbing!("bitcrusher");
    fn reset(&mut self) {
        self.mix.snap();
        self.held.iter_mut().for_each(|h| *h = 0.0);
        self.synced = (self.pv.v("sync_hi"), self.pv.v("sync_lo"));
        self.pos = sync_pos(&self.pv, self.sr);
    }
    fn process(&mut self, channels: &mut [&mut [f32]]) {
        self.follow_sync();
        let n = block_len(channels);
        let nch = channels.len().min(self.held.len());
        let steps = 2f32.powi(self.pv.v("bits").round().clamp(1.0, 24.0) as i32 - 1);
        let hold = self.pv.v("downsample").round().clamp(1.0, 64.0) as i64;
        for i in 0..n {
            let m = self.mix.tick();
            let fresh = self.pos.rem_euclid(hold) == 0;
            for (ch, h) in channels.iter_mut().take(nch).zip(self.held.iter_mut()) {
                let x = ch[i];
                if fresh {
                    *h = if x.is_finite() { (x * steps).round() / steps } else { 0.0 };
                }
                ch[i] = x + m * (*h - x);
            }
            self.pos = self.pos.saturating_add(1);
        }
    }
}

// ---------------------------------------------------------------------------------- Stutter

/// The longest repeated slice (seconds).
const MAX_SLICE_S: f32 = 1.0;

/// Stutter: time is cut into cycles of `period`; a cycle picked at random (`probability`,
/// `seed`) plays its first `slice` and then repeats it to the end of the cycle, with short fades
/// at the repeats' edges.
pub struct Stutter {
    pv: ParamValues,
    sr: f32,
    mix: Smoothed,
    /// The current cycle's first slice, per channel.
    buf: Vec<Vec<f32>>,
    /// The current cycle and the sample offset in it.
    cycle: i64,
    k: i64,
    /// The cycle's start was seen, so `buf` holds its slice.
    whole: bool,
    /// The current cycle stutters.
    on: bool,
    synced: (f32, f32),
}

impl Stutter {
    pub const PARAMS: &'static [ParamSpec] = &[
        ParamSpec::new("period", "Period", 50.0, 2000.0, 250.0, Unit::Milliseconds),
        ParamSpec::new("slice", "Slice Length", 5.0, 1000.0, 60.0, Unit::Milliseconds),
        ParamSpec::new("probability", "Probability", 0.0, 100.0, 50.0, Unit::Percent),
        ParamSpec::new("seed", "Random Seed", 0.0, 1000.0, 0.0, Unit::None),
        ParamSpec::new("mix", "Mix", 0.0, 100.0, 100.0, Unit::Percent),
        SYNC_HI,
        SYNC_LO,
    ];

    pub fn new(sample_rate: f32, channels: usize) -> Self {
        let sr = if sample_rate.is_finite() && sample_rate > 0.0 { sample_rate.min(768_000.0) } else { 48000.0 };
        let cap = (sr * MAX_SLICE_S).ceil() as usize;
        let mut s = Stutter {
            pv: ParamValues::new(Self::PARAMS),
            sr,
            mix: Smoothed::with_ms(1.0, sr, 20.0),
            buf: vec![vec![0.0; cap.max(1)]; channels.max(1)],
            cycle: 0,
            k: 0,
            whole: false,
            on: false,
            synced: (0.0, 0.0),
        };
        s.apply_params(true);
        s
    }

    /// The cycle length in samples.
    fn period(&self) -> i64 {
        ((self.pv.v("period") / 1000.0 * self.sr).round() as i64).max(1)
    }

    /// The slice length in samples (≤ the cycle and the buffer).
    fn slice(&self) -> i64 {
        let cap = self.buf.first().map_or(1, Vec::len) as i64;
        ((self.pv.v("slice") / 1000.0 * self.sr).round() as i64).clamp(1, cap).min(self.period())
    }

    /// Whether cycle `c` stutters.
    fn picks(&self, c: i64) -> bool {
        let seed = self.pv.v("seed").round() as u64;
        let h = mix64(seed.wrapping_mul(0x1_0000_0001) ^ (c as u64));
        ((h >> 40) as f32 / (1u64 << 24) as f32) < self.pv.v("probability") / 100.0
    }

    /// Move to media sample `pos`; a cycle entered in its middle has no slice to repeat.
    fn seek(&mut self, pos: i64) {
        let l = self.period();
        let (c, k) = (pos.div_euclid(l), pos.rem_euclid(l));
        if (c, k) != (self.cycle, self.k) {
            self.cycle = c;
            self.k = k;
            self.whole = false;
            self.on = self.picks(c);
        }
    }

    fn apply_params(&mut self, snap: bool) {
        self.mix.set(self.pv.v("mix") / 100.0);
        if snap {
            self.mix.snap();
        }
    }

    /// Follow a new media position (checked per block, so `sync_hi` and `sync_lo` may be set
    /// one after the other).
    fn follow_sync(&mut self) {
        let sync = (self.pv.v("sync_hi"), self.pv.v("sync_lo"));
        if sync != self.synced {
            self.synced = sync;
            self.seek(sync_pos(&self.pv, self.sr));
        }
    }
}

impl AudioEffect for Stutter {
    param_plumbing!("stutter");
    fn reset(&mut self) {
        self.mix.snap();
        for b in &mut self.buf {
            b.iter_mut().for_each(|v| *v = 0.0);
        }
        // start over at the synced position, as if new
        self.synced = (self.pv.v("sync_hi"), self.pv.v("sync_lo"));
        let pos = sync_pos(&self.pv, self.sr);
        let l = self.period();
        self.cycle = pos.div_euclid(l);
        self.k = pos.rem_euclid(l);
        self.whole = false;
        self.on = self.picks(self.cycle);
    }
    fn process(&mut self, channels: &mut [&mut [f32]]) {
        self.follow_sync();
        let n = block_len(channels);
        let nch = channels.len().min(self.buf.len());
        let (l, s) = (self.period(), self.slice());
        let fade = (s / 4).clamp(1, 96) as f32;
        for i in 0..n {
            if self.k >= l {
                self.k = 0;
                self.cycle = self.cycle.saturating_add(1);
            }
            if self.k == 0 {
                self.whole = true;
                self.on = self.picks(self.cycle);
            }
            let m = self.mix.tick();
            let k = self.k;
            let repeat = self.on && self.whole && k >= s;
            let j = k.rem_euclid(s);
            let env = ((j + 1) as f32 / fade).min((s - j) as f32 / fade).min(1.0);
            let ju = j as usize;
            for (ch, b) in channels.iter_mut().take(nch).zip(self.buf.iter_mut()) {
                let x = ch[i];
                if k < s {
                    if let Some(v) = b.get_mut(ju) {
                        *v = if x.is_finite() { x } else { 0.0 };
                    }
                } else if repeat {
                    let y = b.get(ju).copied().unwrap_or(0.0) * env;
                    ch[i] = x + m * (y - x);
                }
            }
            self.k += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48000.0;

    fn ramp(n: usize) -> Vec<f32> {
        (0..n).map(|i| ((i * 37 % 1000) as f32 / 1000.0) - 0.5).collect()
    }

    #[test]
    fn bitcrusher_quantises_and_holds() {
        let mut fx = Bitcrusher::new(SR, 1);
        fx.set_param("bits", 2.0);
        fx.set_param("downsample", 4.0);
        let mut x = vec![0.1, 0.3, -0.2, 0.9, 0.6, 0.1, 0.1, 0.1];
        fx.process(&mut [&mut x]);
        // 2 bits: steps of 1/2; held for 4 samples
        assert_eq!(x, vec![0.0, 0.0, 0.0, 0.0, 0.5, 0.5, 0.5, 0.5]);
        // 24 bits, no downsampling: transparent to float precision
        let mut fx = Bitcrusher::new(SR, 1);
        fx.set_param("bits", 24.0);
        fx.set_param("downsample", 1.0);
        let src = ramp(1000);
        let mut y = src.clone();
        fx.process(&mut [&mut y]);
        assert!(src.iter().zip(&y).all(|(a, b)| (a - b).abs() < 1e-6));
    }

    #[test]
    fn bitcrusher_holds_on_the_media_grid() {
        // started at sample 2 of a hold of 4: the next hold starts at media sample 4
        let mut fx = Bitcrusher::new(SR, 1);
        fx.set_param("downsample", 4.0);
        fx.set_param("bits", 24.0);
        fx.set_param("sync_lo", 2.0 / SR);
        let mut x = vec![0.1, 0.2, 0.3, 0.4, 0.5, 0.6];
        fx.process(&mut [&mut x]);
        // 24 bits rounds 0.3 to the nearest 1/2^23
        assert_eq!(&x[..2], &[0.0, 0.0]);
        assert!(x[2..].iter().all(|v| (v - 0.3).abs() < 1e-6), "{x:?}");
    }

    #[test]
    fn stutter_repeats_the_first_slice_of_a_picked_cycle() {
        let mut fx = Stutter::new(SR, 1);
        fx.set_param("probability", 100.0);
        fx.set_param("period", 100.0);
        fx.set_param("slice", 25.0);
        let (l, s) = (4800usize, 1200usize);
        let src = ramp(3 * l);
        let mut y = src.clone();
        fx.process(&mut [&mut y]);
        // the first slice plays unchanged, then repeats (faded only at its edges)
        assert_eq!(&y[..s], &src[..s]);
        for k in [s + 200, 2 * s + 500, l - 300] {
            assert!((y[k] - src[k % s]).abs() < 1e-6, "{k}");
        }
        // every cycle starts over with its own slice
        assert_eq!(&y[l..l + s], &src[l..l + s]);
        // probability 0: untouched
        let mut fx = Stutter::new(SR, 1);
        fx.set_param("probability", 0.0);
        let mut z = src.clone();
        fx.process(&mut [&mut z]);
        assert_eq!(z, src);
    }

    #[test]
    fn stutter_entered_mid_cycle_waits_for_the_next_one_and_matches_a_full_run() {
        let src = ramp(48000);
        let full = {
            let mut fx = Stutter::new(SR, 1);
            fx.set_param("probability", 100.0);
            let mut y = src.clone();
            fx.process(&mut [&mut y]);
            y
        };
        // a chain that starts at media sample 7000 (mid-cycle) agrees from the next cycle on
        let start = 7000usize;
        let mut fx = Stutter::new(SR, 1);
        fx.set_param("probability", 100.0);
        fx.set_param("sync_lo", start as f32 / SR);
        let mut y = src[start..].to_vec();
        fx.process(&mut [&mut y]);
        let next = 12000; // 250 ms cycles
        assert_eq!(&y[next - start..], &full[next..]);
    }

    #[test]
    fn stutter_follows_sync_set_in_two_steps() {
        // the host sets sync_hi and sync_lo one after the other; only the final pair counts
        let src = ramp(24000);
        let run = |steps: &[(&str, f32)]| {
            let mut fx = Stutter::new(SR, 1);
            fx.set_param("probability", 100.0);
            let mut y = src[..12000].to_vec();
            fx.process(&mut [&mut y]);
            for (id, v) in steps {
                fx.set_param(id, *v);
            }
            let mut z = src[12000..].to_vec();
            fx.process(&mut [&mut z]);
            z
        };
        // continuing at media 0.25 s: the same as not syncing at all
        assert_eq!(run(&[("sync_hi", 1.0), ("sync_lo", 0.25), ("sync_hi", 0.0)]), run(&[]));
    }

    #[test]
    fn stutter_seed_picks_other_cycles() {
        let picks = |seed: f32| {
            let mut fx = Stutter::new(SR, 1);
            fx.set_param("seed", seed);
            (0..64).map(|c| fx.picks(c)).collect::<Vec<_>>()
        };
        let a = picks(0.0);
        assert_ne!(a, picks(1.0));
        let on = a.iter().filter(|p| **p).count();
        assert!((16..=48).contains(&on), "about half: {on}");
    }
}
