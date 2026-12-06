//! Inverse DCT and half-pel motion compensation: FFmpeg's `simple_idct` (8-bit) and the
//! `put_pixels` / `put_no_rnd_pixels` families of `hpeldsp`, re-expressed in safe Rust.

const W1: i32 = 22725;
const W2: i32 = 21407;
const W3: i32 = 19266;
const W4: i32 = 16383;
const W5: i32 = 12873;
const W6: i32 = 8867;
const W7: i32 = 4520;
const ROW_SHIFT: u32 = 11;
const COL_SHIFT: u32 = 20;

fn idct_row(row: &mut [i16]) {
    let r: [i32; 8] = std::array::from_fn(|i| i32::from(row.get(i).copied().unwrap_or(0)));
    if r[1..].iter().all(|&v| v == 0) {
        let t = r[0].wrapping_mul(8) as i16;
        for v in row.iter_mut().take(8) {
            *v = t;
        }
        return;
    }
    let mut a0 = W4.wrapping_mul(r[0]).wrapping_add(1 << (ROW_SHIFT - 1));
    let mut a1 = a0;
    let mut a2 = a0;
    let mut a3 = a0;
    a0 = a0.wrapping_add(W2.wrapping_mul(r[2]));
    a1 = a1.wrapping_add(W6.wrapping_mul(r[2]));
    a2 = a2.wrapping_sub(W6.wrapping_mul(r[2]));
    a3 = a3.wrapping_sub(W2.wrapping_mul(r[2]));
    let mut b0 = W1.wrapping_mul(r[1]).wrapping_add(W3.wrapping_mul(r[3]));
    let mut b1 = W3.wrapping_mul(r[1]).wrapping_sub(W7.wrapping_mul(r[3]));
    let mut b2 = W5.wrapping_mul(r[1]).wrapping_sub(W1.wrapping_mul(r[3]));
    let mut b3 = W7.wrapping_mul(r[1]).wrapping_sub(W5.wrapping_mul(r[3]));
    if r[4] != 0 || r[5] != 0 || r[6] != 0 || r[7] != 0 {
        a0 = a0.wrapping_add(W4.wrapping_mul(r[4])).wrapping_add(W6.wrapping_mul(r[6]));
        a1 = a1.wrapping_sub(W4.wrapping_mul(r[4])).wrapping_sub(W2.wrapping_mul(r[6]));
        a2 = a2.wrapping_sub(W4.wrapping_mul(r[4])).wrapping_add(W2.wrapping_mul(r[6]));
        a3 = a3.wrapping_add(W4.wrapping_mul(r[4])).wrapping_sub(W6.wrapping_mul(r[6]));
        b0 = b0.wrapping_add(W5.wrapping_mul(r[5])).wrapping_add(W7.wrapping_mul(r[7]));
        b1 = b1.wrapping_sub(W1.wrapping_mul(r[5])).wrapping_sub(W5.wrapping_mul(r[7]));
        b2 = b2.wrapping_add(W7.wrapping_mul(r[5])).wrapping_add(W3.wrapping_mul(r[7]));
        b3 = b3.wrapping_add(W3.wrapping_mul(r[5])).wrapping_sub(W1.wrapping_mul(r[7]));
    }
    let out = [
        a0.wrapping_add(b0),
        a1.wrapping_add(b1),
        a2.wrapping_add(b2),
        a3.wrapping_add(b3),
        a3.wrapping_sub(b3),
        a2.wrapping_sub(b2),
        a1.wrapping_sub(b1),
        a0.wrapping_sub(b0),
    ];
    for (v, o) in row.iter_mut().zip(out) {
        *v = (o >> ROW_SHIFT) as i16;
    }
}

/// The eight column outputs (before the final shift) for column `x` of `block`.
fn idct_col(block: &[i16; 64], x: usize) -> [i32; 8] {
    let c = |k: usize| i32::from(block[8 * k + x]);
    let mut a0 = W4.wrapping_mul(c(0).wrapping_add((1 << (COL_SHIFT - 1)) / W4));
    let mut a1 = a0;
    let mut a2 = a0;
    let mut a3 = a0;
    a0 = a0.wrapping_add(W2.wrapping_mul(c(2)));
    a1 = a1.wrapping_add(W6.wrapping_mul(c(2)));
    a2 = a2.wrapping_sub(W6.wrapping_mul(c(2)));
    a3 = a3.wrapping_sub(W2.wrapping_mul(c(2)));
    let mut b0 = W1.wrapping_mul(c(1)).wrapping_add(W3.wrapping_mul(c(3)));
    let mut b1 = W3.wrapping_mul(c(1)).wrapping_sub(W7.wrapping_mul(c(3)));
    let mut b2 = W5.wrapping_mul(c(1)).wrapping_sub(W1.wrapping_mul(c(3)));
    let mut b3 = W7.wrapping_mul(c(1)).wrapping_sub(W5.wrapping_mul(c(3)));
    if c(4) != 0 {
        a0 = a0.wrapping_add(W4.wrapping_mul(c(4)));
        a1 = a1.wrapping_sub(W4.wrapping_mul(c(4)));
        a2 = a2.wrapping_sub(W4.wrapping_mul(c(4)));
        a3 = a3.wrapping_add(W4.wrapping_mul(c(4)));
    }
    if c(5) != 0 {
        b0 = b0.wrapping_add(W5.wrapping_mul(c(5)));
        b1 = b1.wrapping_sub(W1.wrapping_mul(c(5)));
        b2 = b2.wrapping_add(W7.wrapping_mul(c(5)));
        b3 = b3.wrapping_add(W3.wrapping_mul(c(5)));
    }
    if c(6) != 0 {
        a0 = a0.wrapping_add(W6.wrapping_mul(c(6)));
        a1 = a1.wrapping_sub(W2.wrapping_mul(c(6)));
        a2 = a2.wrapping_add(W2.wrapping_mul(c(6)));
        a3 = a3.wrapping_sub(W6.wrapping_mul(c(6)));
    }
    if c(7) != 0 {
        b0 = b0.wrapping_add(W7.wrapping_mul(c(7)));
        b1 = b1.wrapping_sub(W5.wrapping_mul(c(7)));
        b2 = b2.wrapping_add(W3.wrapping_mul(c(7)));
        b3 = b3.wrapping_sub(W1.wrapping_mul(c(7)));
    }
    [
        a0.wrapping_add(b0),
        a1.wrapping_add(b1),
        a2.wrapping_add(b2),
        a3.wrapping_add(b3),
        a3.wrapping_sub(b3),
        a2.wrapping_sub(b2),
        a1.wrapping_sub(b1),
        a0.wrapping_sub(b0),
    ]
}

fn clip(v: i32) -> u8 {
    v.clamp(0, 255) as u8
}

fn idct(block: &mut [i16; 64]) {
    for row in block.chunks_exact_mut(8) {
        idct_row(row);
    }
}

/// `ff_simple_idct_put`: the inverse DCT of `block` stored (clamped) at `dst[off..]` with `stride`.
pub(crate) fn idct_put(dst: &mut [u8], off: usize, stride: usize, block: &mut [i16; 64]) {
    idct(block);
    for x in 0..8 {
        for (y, v) in idct_col(block, x).into_iter().enumerate() {
            if let Some(p) = dst.get_mut(off + y * stride + x) {
                *p = clip(v >> COL_SHIFT);
            }
        }
    }
}

/// `ff_simple_idct_add`: the inverse DCT of `block` added to `dst[off..]`.
pub(crate) fn idct_add(dst: &mut [u8], off: usize, stride: usize, block: &mut [i16; 64]) {
    idct(block);
    for x in 0..8 {
        for (y, v) in idct_col(block, x).into_iter().enumerate() {
            if let Some(p) = dst.get_mut(off + y * stride + x) {
                *p = clip(i32::from(*p) + (v >> COL_SHIFT));
            }
        }
    }
}

/// A reference plane sampled with the coordinates clamped to the plane (FFmpeg's edge emulation).
pub(crate) struct RefPlane<'a> {
    pub(crate) data: &'a [u8],
    pub(crate) w: usize,
    pub(crate) h: usize,
}

impl RefPlane<'_> {
    fn px(&self, x: i64, y: i64) -> i32 {
        let xc = x.clamp(0, self.w as i64 - 1) as usize;
        let yc = y.clamp(0, self.h as i64 - 1) as usize;
        i32::from(self.data.get(yc * self.w + xc).copied().unwrap_or(128))
    }
}

/// Half-pel prediction of a `size` x `size` block at `(sx, sy)` of `src` into `dst[off..]`:
/// `dxy` bit 0 = horizontal half-pel, bit 1 = vertical; `no_rnd` selects the no-rounding variants.
pub(crate) fn mc_block(dst: &mut [u8], off: usize, stride: usize, src: &RefPlane<'_>, sx: i64, sy: i64, dxy: u8, size: usize, no_rnd: bool) {
    let r1 = i32::from(!no_rnd);
    for y in 0..size {
        for x in 0..size {
            let (px, py) = (sx + x as i64, sy + y as i64);
            let v = match dxy {
                0 => src.px(px, py),
                1 => (src.px(px, py) + src.px(px + 1, py) + r1) >> 1,
                2 => (src.px(px, py) + src.px(px, py + 1) + r1) >> 1,
                _ => (src.px(px, py) + src.px(px + 1, py) + src.px(px, py + 1) + src.px(px + 1, py + 1) + 1 + r1) >> 2,
            };
            if let Some(p) = dst.get_mut(off + y * stride + x) {
                *p = v as u8;
            }
        }
    }
}
