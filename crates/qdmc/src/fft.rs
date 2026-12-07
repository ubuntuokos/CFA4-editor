//! Unscaled inverse complex FFT for 128, 256 and 512 points: the portable C split-radix FFT of
//! FFmpeg's `libavutil/tx_template.c` (n7.1.1; `av_tx` with `AV_TX_FLOAT_FFT`, `inv = 1`, scale 1),
//! LGPL-2.1-or-later. The same float operations in the same order, so the output is identical to
//! FFmpeg's non-SIMD path (`-cpuflags 0`); its SIMD code rounds a little differently.

type C = (f32, f32);

/// The input permutation of the split-radix FFT (`split_radix_permutation`).
fn split_radix_permutation(i: usize, len: usize, inv: bool) -> usize {
    let len = len >> 1;
    if len <= 1 {
        return i & 1;
    }
    if i & len == 0 {
        return split_radix_permutation(i, len, inv).wrapping_mul(2);
    }
    let len = len >> 1;
    let clear = usize::from(i & len == 0);
    // FFmpeg computes this in `int`, where it can be -1; the caller masks the wrapped value
    // (`Fft::new`), so wrap here instead of panicking on the underflow (fuzz finding)
    (split_radix_permutation(i, len, inv).wrapping_mul(4)).wrapping_add(1).wrapping_sub(2 * (clear ^ usize::from(inv)))
}

pub(crate) struct Fft {
    n: usize,
    map: Vec<usize>,
    /// `ff_tx_tab_N` for N = 8, 16, 32 ...: `cos(i * 2 pi / N)` for `i < N / 4`, then 0.
    tabs: Vec<Vec<f32>>,
}

fn tab(len: usize) -> Vec<f32> {
    let freq = 2.0 * std::f64::consts::PI / len as f64;
    let mut t: Vec<f32> = (0..len / 4).map(|i| (i as f64 * freq).cos() as f32).collect();
    t.push(0.0);
    t
}

/// `BUTTERFLIES`, with `t1`, `t2`, `t5`, `t6` already set.
#[allow(clippy::too_many_arguments)]
fn butterflies(z: &mut [C], a0: usize, a1: usize, a2: usize, a3: usize, t1: f32, t2: f32, t5: f32, mut t6: f32) {
    let (r0, i0, r1, i1) = (z[a0].0, z[a0].1, z[a1].0, z[a1].1);
    let t3 = t5 - t1;
    let t5 = t5 + t1;
    z[a2].0 = r0 - t5;
    z[a0].0 = r0 + t5;
    z[a3].1 = i1 - t3;
    z[a1].1 = i1 + t3;
    let t4 = t2 - t6;
    t6 += t2;
    z[a3].0 = r1 - t4;
    z[a1].0 = r1 + t4;
    z[a2].1 = i0 - t6;
    z[a0].1 = i0 + t6;
}

/// `TRANSFORM`.
fn transform(z: &mut [C], a0: usize, a1: usize, a2: usize, a3: usize, wre: f32, wim: f32) {
    let (t1, t2) = (z[a2].0 * wre - z[a2].1 * -wim, z[a2].0 * -wim + z[a2].1 * wre);
    let (t5, t6) = (z[a3].0 * wre - z[a3].1 * wim, z[a3].0 * wim + z[a3].1 * wre);
    butterflies(z, a0, a1, a2, a3, t1, t2, t5, t6);
}

fn fft4(z: &mut [C]) {
    let (s0, s1, s2, s3) = (z[0], z[1], z[2], z[3]);
    let (t3, t1) = (s0.0 - s1.0, s0.0 + s1.0);
    let (t8, t6) = (s3.0 - s2.0, s3.0 + s2.0);
    z[2].0 = t1 - t6;
    z[0].0 = t1 + t6;
    let (t4, t2) = (s0.1 - s1.1, s0.1 + s1.1);
    let (t7, t5) = (s2.1 - s3.1, s2.1 + s3.1);
    z[3].1 = t4 - t8;
    z[1].1 = t4 + t8;
    z[3].0 = t3 - t7;
    z[1].0 = t3 + t7;
    z[2].1 = t2 - t5;
    z[0].1 = t2 + t5;
}

fn fft8(z: &mut [C], tabs: &[Vec<f32>]) {
    let cos = tabs[0][1];
    fft4(z);
    let (s4, s5, s6, s7) = (z[4], z[5], z[6], z[7]);
    let t1 = s4.0 - -s5.0;
    z[5].0 = s4.0 + -s5.0;
    let t2 = s4.1 - -s5.1;
    z[5].1 = s4.1 + -s5.1;
    let t5 = s6.0 - -s7.0;
    z[7].0 = s6.0 + -s7.0;
    let t6 = s6.1 - -s7.1;
    z[7].1 = s6.1 + -s7.1;
    butterflies(z, 0, 2, 4, 6, t1, t2, t5, t6);
    transform(z, 1, 3, 5, 7, cos, cos);
}

fn fft16(z: &mut [C], tabs: &[Vec<f32>]) {
    let cos = &tabs[1];
    let (c1, c2, c3) = (cos[1], cos[2], cos[3]);
    fft8(&mut z[0..], tabs);
    fft4(&mut z[8..]);
    fft4(&mut z[12..]);
    let (t1, t2, t5, t6) = (z[8].0, z[8].1, z[12].0, z[12].1);
    butterflies(z, 0, 4, 8, 12, t1, t2, t5, t6);
    transform(z, 2, 6, 10, 14, c2, c2);
    transform(z, 1, 5, 9, 13, c1, c3);
    transform(z, 3, 7, 11, 15, c3, c1);
}

/// `ff_tx_fft_sr_combine`: `z[0..8 * len]`, with the cosine table of length `8 * len * 2`.
fn combine(z: &mut [C], cos: &[f32], len: usize) {
    let (o1, o2, o3) = (2 * len, 4 * len, 6 * len);
    let mut c = 0usize;
    // `wim = cos + o1 - 7`, walking backwards in steps of 8
    let mut w = o1 as isize - 7;
    let mut zo = 0usize;
    let mut i = 0;
    while i < len {
        let wim = |k: isize| cos[(w + k) as usize];
        for (j, wk) in [(0, 7), (2, 5), (4, 3), (6, 1), (1, 6), (3, 4), (5, 2), (7, 0)] {
            let (wre, wi) = (cos[c + j], wim(wk));
            let b = &mut z[zo..];
            transform(b, j, o1 + j, o2 + j, o3 + j, wre, wi);
        }
        zo += 8;
        c += 8;
        w -= 8;
        i += 4;
    }
}

impl Fft {
    pub(crate) fn new(n: usize) -> Self {
        let mut tabs = Vec::new();
        let mut l = 8;
        while l <= n {
            tabs.push(tab(l));
            l *= 2;
        }
        let map = (0..n).map(|i| (split_radix_permutation(i, n, true).wrapping_neg()) & (n - 1)).collect();
        Fft { n, map, tabs }
    }

    /// `ff_tx_fftN_ns` for N >= 32, N = 16, 8 and 4 (in place).
    fn sr(&self, z: &mut [C], n: usize) {
        match n {
            2 => {
                let (a, b) = (z[0], z[1]);
                z[0] = (a.0 + b.0, a.1 + b.1);
                z[1] = (a.0 - b.0, a.1 - b.1);
            }
            4 => fft4(z),
            8 => fft8(z, &self.tabs),
            16 => fft16(z, &self.tabs),
            _ => {
                let (n2, n4) = (n / 2, n / 4);
                self.sr(&mut z[0..], n2);
                self.sr(&mut z[n4 * 2..], n4);
                self.sr(&mut z[n4 * 3..], n4);
                let t = &self.tabs[(n.trailing_zeros() - 3) as usize];
                combine(z, t, n4 >> 1);
            }
        }
    }

    /// `output[k] = sum_n input[n] * exp(+2 pi i n k / N)`; both slices are `N` long.
    pub(crate) fn inverse(&self, input: &[C], output: &mut [C]) {
        let n = self.n;
        if input.len() < n || output.len() < n {
            return;
        }
        for i in 0..n {
            output[i] = input[self.map[i]];
        }
        self.sr(output, n);
    }
}
