//! Measurement helpers shared by the tests and the FFmpeg oracle test.

/// Signal-to-noise ratio of `x` against the best-fitting sine at `freq` (plus DC), with the
/// residual band-limited to 20 kHz; the first and last `skip` samples are left out.
/// `x` must be longer than `2 × skip` plus the 511-tap filter.
pub fn inband_snr(x: &[f32], rate: u32, freq: f64, skip: usize) -> f64 {
    let x: Vec<f64> = x[skip..x.len() - skip].iter().map(|&v| f64::from(v)).collect();
    let w = 2.0 * std::f64::consts::PI * freq / f64::from(rate);
    // Least squares on [sin, cos, 1].
    let mut m = [[0.0f64; 3]; 3];
    let mut v = [0.0f64; 3];
    for (i, &y) in x.iter().enumerate() {
        let b = [(w * (i + skip) as f64).sin(), (w * (i + skip) as f64).cos(), 1.0];
        for r in 0..3 {
            v[r] += b[r] * y;
            for c in 0..3 {
                m[r][c] += b[r] * b[c];
            }
        }
    }
    // Gauss–Jordan on the 3×3 system.
    for c in 0..3 {
        let p = m[c][c];
        for k in 0..3 {
            m[c][k] /= p;
        }
        v[c] /= p;
        for r in 0..3 {
            if r != c {
                let f = m[r][c];
                for k in 0..3 {
                    m[r][k] -= f * m[c][k];
                }
                v[r] -= f * v[c];
            }
        }
    }
    let fit: Vec<f64> = (0..x.len()).map(|i| v[0] * (w * (i + skip) as f64).sin() + v[1] * (w * (i + skip) as f64).cos() + v[2]).collect();
    let resid: Vec<f64> = x.iter().zip(&fit).map(|(a, b)| a - b).collect();
    let lp = crate::decimate::kaiser_lowpass(511, 20_000.0 / f64::from(rate), 10.0, 1.0);
    let half = lp.len() / 2;
    let mut noise = 0.0;
    let mut count = 0;
    for i in half..resid.len().saturating_sub(half) {
        let s: f64 = lp.iter().enumerate().map(|(k, c)| c * resid[i + half - k]).sum();
        noise += s * s;
        count += 1;
    }
    let signal = (v[0] * v[0] + v[1] * v[1]) / 2.0;
    10.0 * (signal / (noise / count as f64)).log10()
}

/// Amplitude of the best-fitting sine at `freq` (least squares on sin, cos and DC), leaving out
/// the first and last `skip` samples.
pub fn sine_amplitude(x: &[f32], rate: u32, freq: f64, skip: usize) -> f64 {
    let w = 2.0 * std::f64::consts::PI * freq / f64::from(rate);
    let (mut ss, mut cc, mut sc, mut s1, mut c1, mut n, mut ys, mut yc, mut y1) = (0.0f64, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    for (i, &y) in x.iter().enumerate().take(x.len() - skip).skip(skip) {
        let (s, c, y) = ((w * i as f64).sin(), (w * i as f64).cos(), f64::from(y));
        ss += s * s;
        cc += c * c;
        sc += s * c;
        s1 += s;
        c1 += c;
        n += 1.0;
        ys += y * s;
        yc += y * c;
        y1 += y;
    }
    // Solve [[ss sc s1] [sc cc c1] [s1 c1 n]] · [a b d] = [ys yc y1] by Cramer's rule.
    let det3 = |m: [[f64; 3]; 3]| {
        m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1]) - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
            + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
    };
    let m = [[ss, sc, s1], [sc, cc, c1], [s1, c1, n]];
    let d = det3(m);
    let a = det3([[ys, sc, s1], [yc, cc, c1], [y1, c1, n]]) / d;
    let b = det3([[ss, ys, s1], [sc, yc, c1], [s1, y1, n]]) / d;
    a.hypot(b)
}
