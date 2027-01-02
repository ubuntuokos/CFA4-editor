//! Offline analysis for Essential Sound auto-ducking: level envelope of the trigger audio
//! (dialogue, SFX…), activity detection with blip removal and gap bridging, and the volume
//! keyframes that duck a music clip under the detected regions.
//!
//! Pure functions on plain slices; times are seconds, levels dBFS / dB.

/// Level floor (dBFS) for silence.
pub const FLOOR_DB: f32 = -120.0;

/// RMS level (dBFS) per hop: value `k` is the RMS of the window of `window_s` seconds centred on
/// `k · hop_s` (clipped at the signal edges), with the power averaged over channels. The result
/// has `ceil(len / hop)` entries; silence reads [`FLOOR_DB`].
pub fn envelope_db(channels: &[&[f32]], sample_rate: f32, hop_s: f32, window_s: f32) -> Vec<f32> {
    let len = channels.iter().map(|c| c.len()).min().unwrap_or(0);
    if len == 0 || channels.is_empty() {
        return Vec::new();
    }
    let hop = ((hop_s * sample_rate).round() as usize).max(1);
    let half = ((window_s * sample_rate / 2.0).round() as usize).max(1);
    // prefix sums of the channel-averaged power
    let nch = channels.len() as f64;
    let mut pre = Vec::with_capacity(len + 1);
    pre.push(0.0f64);
    let mut acc = 0.0f64;
    for i in 0..len {
        let p: f64 = channels.iter().map(|c| (c[i] as f64) * (c[i] as f64)).sum::<f64>() / nch;
        acc += p;
        pre.push(acc);
    }
    (0..len.div_ceil(hop))
        .map(|k| {
            let c = k * hop;
            let (a, b) = (c.saturating_sub(half), (c + half).min(len));
            let ms = (pre[b] - pre[a]).max(0.0) / (b - a).max(1) as f64;
            if ms <= 1e-12 { FLOOR_DB } else { ((10.0 * ms.log10()) as f32).max(FLOOR_DB) }
        })
        .collect()
}

/// Regions `(start_s, end_s)` where the envelope exceeds `threshold_db`. Gaps shorter than
/// `bridge_s` are merged first, then regions shorter than `min_on_s` are dropped. A frame `k`
/// covers `[k·hop, (k+1)·hop)`.
pub fn activity(env_db: &[f32], hop_s: f32, threshold_db: f32, min_on_s: f32, bridge_s: f32) -> Vec<(f64, f64)> {
    // the f32 hop rounded to whole microseconds, so 0.01 means exactly 0.01 s
    let hop = (hop_s as f64 * 1e6).round() / 1e6;
    let mut raw: Vec<(f64, f64)> = Vec::new();
    let mut start: Option<usize> = None;
    for (k, &v) in env_db.iter().enumerate() {
        match (v > threshold_db, start) {
            (true, None) => start = Some(k),
            (false, Some(s)) => {
                raw.push((s as f64 * hop, k as f64 * hop));
                start = None;
            }
            _ => {}
        }
    }
    if let Some(s) = start {
        raw.push((s as f64 * hop, env_db.len() as f64 * hop));
    }
    let mut merged: Vec<(f64, f64)> = Vec::new();
    for r in raw {
        match merged.last_mut() {
            Some(last) if r.0 - last.1 < bridge_s as f64 - 1e-9 => last.1 = r.1,
            _ => merged.push(r),
        }
    }
    merged.retain(|(a, b)| b - a >= min_on_s as f64 - 1e-9);
    merged
}

/// Essential Sound ducking "Sensitivity" (0…10) → detection threshold in dBFS:
/// `−20 − 4·s` (5 → −40 dBFS; higher sensitivity reacts to quieter triggers).
pub fn sensitivity_threshold_db(sensitivity: f32) -> f32 {
    -20.0 - 4.0 * sensitivity.clamp(0.0, 10.0)
}

/// Volume keyframes `(time_s, level_db)` that duck by `reduce_db` under each region: ramp from
/// `base_db` at `a − fade` down to `base_db − reduce_db` at `a`, hold until `b`, ramp back up to
/// `base_db` at `b + fade`. Regions whose ramps would overlap are merged (the level stays
/// ducked between them). Everything is clamped to `[clip_start_s, clip_end_s]`; a ramp cut by a
/// clip edge gets a keyframe at the edge with the ramp's value there (fully ducked when the region
/// itself reaches the edge). Times are strictly increasing; no regions → no keyframes. `fade_s` is
/// at least 1 ms so a ramp never collapses into two keyframes at the same time.
pub fn duck_keyframes(regions: &[(f64, f64)], clip_start_s: f64, clip_end_s: f64, base_db: f64, reduce_db: f64, fade_s: f64) -> Vec<(f64, f64)> {
    let fade = fade_s.max(1e-3);
    let ducked = base_db - reduce_db.abs();
    let mut sorted: Vec<(f64, f64)> = regions.iter().copied().filter(|(a, b)| b > a && *b > clip_start_s && *a < clip_end_s).collect();
    sorted.sort_by(|x, y| x.0.total_cmp(&y.0));
    // merge regions whose ramps touch or overlap
    let mut groups: Vec<(f64, f64)> = Vec::new();
    for r in sorted {
        match groups.last_mut() {
            Some(g) if r.0 - fade <= g.1 + fade => g.1 = g.1.max(r.1),
            _ => groups.push(r),
        }
    }
    let mut out: Vec<(f64, f64)> = Vec::new();
    let mut push = |t: f64, v: f64| {
        if t < clip_start_s || t > clip_end_s {
            return;
        }
        match out.last_mut() {
            Some(last) if t <= last.0 + 1e-9 => {
                last.1 = v;
            }
            _ => out.push((t, v)),
        }
    };
    // value of the down-ramp ending at `a` / up-ramp starting at `b`, at time t
    let down = |a: f64, t: f64| base_db + (ducked - base_db) * ((t - (a - fade)) / fade).clamp(0.0, 1.0);
    let up = |b: f64, t: f64| ducked + (base_db - ducked) * ((t - b) / fade).clamp(0.0, 1.0);
    for (a, b) in groups {
        let ramp_start = a - fade;
        if ramp_start >= clip_start_s {
            push(ramp_start, base_db);
        } else {
            push(clip_start_s, down(a, clip_start_s));
        }
        push(a.max(clip_start_s), ducked);
        if b < clip_end_s {
            push(b, ducked);
            if b + fade <= clip_end_s {
                push(b + fade, base_db);
            } else {
                push(clip_end_s, up(b, clip_end_s));
            }
        } else {
            push(clip_end_s, ducked);
        }
    }
    out
}

/// Streaming sidechain ducker: while the key signal is above the threshold the gain falls towards
/// `−depth_db` with the attack time, otherwise it returns to 0 dB with the release time.
#[derive(Clone, Debug)]
pub struct Ducker {
    sample_rate: f32,
    /// Peak envelope of the key (linear).
    env: f32,
    /// Current gain in dB (≤ 0).
    gain_db: f32,
}

impl Ducker {
    /// Release of the key's peak detector, so the gain does not follow single cycles.
    const DETECTOR_S: f32 = 0.02;

    pub fn new(sample_rate: f32) -> Self {
        let sample_rate = if sample_rate.is_finite() && sample_rate >= 1.0 { sample_rate } else { 48_000.0 };
        Ducker { sample_rate, env: 0.0, gain_db: 0.0 }
    }

    /// Per-sample gain (linear) into `gain` for the key's peak level in `key` (the largest
    /// magnitude over its channels). Where `key` ends, it reads as silence.
    pub fn process(&mut self, key: &[&[f32]], threshold_db: f32, depth_db: f32, attack_s: f32, release_s: f32, gain: &mut [f32]) {
        let coef = |s: f32| if s.is_finite() && s > 0.0 { (-1.0 / (s * self.sample_rate)).exp() } else { 0.0 };
        let (down, up, fall) = (coef(attack_s), coef(release_s), coef(Self::DETECTOR_S));
        let threshold = 10f32.powf(threshold_db.clamp(FLOOR_DB, 24.0) / 20.0);
        let depth = if depth_db.is_finite() { depth_db.abs().min(-FLOOR_DB) } else { 0.0 };
        for (i, g) in gain.iter_mut().enumerate() {
            let x = key.iter().filter_map(|c| c.get(i)).filter(|x| x.is_finite()).fold(0.0f32, |m, x| m.max(x.abs()));
            self.env = x.max(self.env * fall);
            if self.env < 1e-9 {
                self.env = 0.0;
            }
            let target = if self.env > threshold { -depth } else { 0.0 };
            let c = if target < self.gain_db { down } else { up };
            self.gain_db = target + (self.gain_db - target) * c;
            if self.gain_db > -1e-4 {
                self.gain_db = 0.0;
            }
            *g = 10f32.powf(self.gain_db / 20.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn envelope_levels() {
        let sr = 1000.0;
        // 1 s silence, 1 s of a ±0.1 square wave (−20 dBFS RMS)
        let x: Vec<f32> = (0..2000)
            .map(|i| {
                if i < 1000 {
                    0.0
                } else if i % 2 == 0 {
                    0.1
                } else {
                    -0.1
                }
            })
            .collect();
        let e = envelope_db(&[&x, &x], sr, 0.01, 0.02);
        assert_eq!(e.len(), 200);
        assert_eq!(e[10], FLOOR_DB);
        assert!((e[150] + 20.0).abs() < 0.01, "{}", e[150]);
        // the window straddling the edge is in between
        assert!(e[100] < -20.0 && e[100] > -30.0);
        assert!(envelope_db(&[], sr, 0.01, 0.02).is_empty());
    }

    #[test]
    fn activity_bridges_then_drops_blips() {
        let hop = 0.01;
        let mut env = vec![-80.0f32; 300];
        // speech 0.50–1.00 and 1.10–1.50 (gap 0.1 s → bridged), blip 2.00–2.03 (dropped)
        for (a, b) in [(50, 100), (110, 150), (200, 203)] {
            env[a..b].iter_mut().for_each(|v| *v = -20.0);
        }
        let r = activity(&env, hop, -40.0, 0.1, 0.2);
        assert_eq!(r.len(), 1);
        assert!((r[0].0 - 0.5).abs() < 1e-6 && (r[0].1 - 1.5).abs() < 1e-6, "{r:?}");
        // without bridging both remain, the blip still goes
        let r = activity(&env, hop, -40.0, 0.1, 0.0);
        assert_eq!(r.len(), 2);
        // a region running to the end is closed at the end
        let mut env2 = vec![-80.0f32; 10];
        env2[5..].iter_mut().for_each(|v| *v = 0.0);
        assert_eq!(activity(&env2, 0.1, -40.0, 0.0, 0.0), vec![(0.5, 1.0)]);
    }

    #[test]
    fn sensitivity_mapping() {
        assert_eq!(sensitivity_threshold_db(5.0), -40.0);
        assert_eq!(sensitivity_threshold_db(0.0), -20.0);
        assert_eq!(sensitivity_threshold_db(10.0), -60.0);
        assert_eq!(sensitivity_threshold_db(99.0), -60.0);
    }

    fn strictly_increasing(k: &[(f64, f64)]) -> bool {
        k.windows(2).all(|w| w[1].0 > w[0].0)
    }

    #[test]
    fn duck_keyframes_basic_and_merge() {
        let k = duck_keyframes(&[(2.0, 4.0)], 0.0, 10.0, 0.0, 15.0, 0.5);
        assert_eq!(k, vec![(1.5, 0.0), (2.0, -15.0), (4.0, -15.0), (4.5, 0.0)]);
        // ramps overlap (4.5 > 4.8 − 0.5 = 4.3) → stay ducked
        let k = duck_keyframes(&[(2.0, 4.0), (4.8, 6.0)], 0.0, 10.0, -3.0, 12.0, 0.5);
        assert_eq!(k, vec![(1.5, -3.0), (2.0, -15.0), (6.0, -15.0), (6.5, -3.0)]);
        // separate regions
        let k = duck_keyframes(&[(5.0, 6.0), (1.0, 2.0)], 0.0, 10.0, 0.0, 10.0, 0.25);
        assert_eq!(k.len(), 8);
        assert!(strictly_increasing(&k));
        assert!(duck_keyframes(&[], 0.0, 10.0, 0.0, 10.0, 0.5).is_empty());
    }

    #[test]
    fn duck_keyframes_clamped_to_clip() {
        // region starts before the clip: fully ducked at the start edge
        let k = duck_keyframes(&[(-1.0, 2.0)], 0.0, 10.0, 0.0, 10.0, 0.5);
        assert_eq!(k, vec![(0.0, -10.0), (2.0, -10.0), (2.5, 0.0)]);
        // ramp partially before the clip: ramp value at the edge
        let k = duck_keyframes(&[(0.25, 2.0)], 0.0, 10.0, 0.0, 10.0, 0.5);
        assert_eq!(k[0], (0.0, -5.0));
        assert_eq!(k[1], (0.25, -10.0));
        // region runs past the end: ducked at the end edge
        let k = duck_keyframes(&[(8.0, 12.0)], 0.0, 10.0, 0.0, 10.0, 0.5);
        assert_eq!(k, vec![(7.5, 0.0), (8.0, -10.0), (10.0, -10.0)]);
        // up-ramp cut by the end
        let k = duck_keyframes(&[(8.0, 9.75)], 0.0, 10.0, 0.0, 10.0, 0.5);
        assert_eq!(*k.last().unwrap(), (10.0, -5.0));
        // outside the clip: nothing; zero fade still strictly increasing
        assert!(duck_keyframes(&[(11.0, 12.0)], 0.0, 10.0, 0.0, 10.0, 0.5).is_empty());
        let k = duck_keyframes(&[(2.0, 3.0)], 0.0, 10.0, 0.0, 10.0, 0.0);
        assert!(strictly_increasing(&k) && k.len() == 4);
    }

    #[test]
    fn the_ducker_attenuates_under_the_key_and_recovers() {
        let key: Vec<f32> = (0..96_000).map(|i| if (24_000..48_000).contains(&i) { 0.5 } else { 0.0 }).collect();
        let mut gain = vec![0.0f32; key.len()];
        Ducker::new(48_000.0).process(&[&key], -30.0, 12.0, 0.01, 0.1, &mut gain);
        assert_eq!(gain[23_999], 1.0);
        assert!((20.0 * gain[47_999].log10() + 12.0).abs() < 0.01);
        assert!(gain[95_999] > 0.999);
        // the same in two blocks
        let mut d = Ducker::new(48_000.0);
        let mut two = vec![0.0f32; key.len()];
        let (a, b) = two.split_at_mut(30_001);
        d.process(&[&key[..30_001]], -30.0, 12.0, 0.01, 0.1, a);
        d.process(&[&key[30_001..]], -30.0, 12.0, 0.01, 0.1, b);
        assert_eq!(gain, two);
    }
}
