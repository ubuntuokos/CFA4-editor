//! Planes to 8-bit RGBA for display (CFA4-LIVE-STUDIO-001 ST 2110 addendum, phase T3).
//!
//! The picture of a -20 stream is shown as it is encoded: no transfer-function or gamut change, so
//! an SDR stream (`TCS=SDR`, or none) appears as a monitor would show it. `PQ`, `HLG` and the other
//! transfer characteristics need a tone-mapping step that is not here yet: they are refused, with
//! the reason, instead of being shown wrongly. Y′C′BC′R 4:4:4 and 4:2:2 (chroma is repeated, not
//! interpolated) and RGB are read; interlaced and 4:2:0 streams come with a later slice.

use crate::Error;
use crate::format::VideoFormat;
use crate::pack::Planes;
use crate::video::{Colorimetry, Range, Sampling, Tcs};

/// Luma weights `(Kr, Kb)` of the colour matrix; an unspecified colorimetry is taken as
/// BT.709 for HD sizes and BT.601 below (the usual reading of an unlabelled picture).
fn matrix(format: &VideoFormat) -> (f32, f32) {
    match format.colorimetry {
        Colorimetry::Bt601 => (0.299, 0.114),
        Colorimetry::Bt709 => (0.2126, 0.0722),
        Colorimetry::Bt2020 | Colorimetry::Bt2100 => (0.2627, 0.0593),
        _ if format.height >= 720 => (0.2126, 0.0722),
        _ => (0.299, 0.114),
    }
}

/// Whether a stream of this format can be shown, and if not, why.
pub fn check(format: &VideoFormat) -> Result<(), Error> {
    match format.tcs {
        None | Some(Tcs::Sdr | Tcs::Unspecified) => {}
        Some(other) => return Err(Error::Unsupported(format!("showing TCS={} (only SDR streams are shown for now)", other.as_str()))),
    }
    match format.sampling {
        Sampling::YCbCr444 | Sampling::YCbCr422 | Sampling::Rgb => {}
        other => return Err(Error::Unsupported(format!("showing {} video", other.as_str()))),
    }
    if format.interlace {
        return Err(Error::Unsupported("showing interlaced video".into()));
    }
    if !(8..=16).contains(&format.depth.bits()) || format.depth == crate::video::Depth::D16f {
        return Err(Error::Unsupported(format!("showing {} samples", format.depth.as_str())));
    }
    Ok(())
}

/// Converts `planes` (as [`crate::pack::rows_to_planes`] makes them) to straight RGBA8, `width × height × 4` bytes.
pub fn to_rgba8(format: &VideoFormat, planes: &Planes) -> Result<Vec<u8>, Error> {
    check(format)?;
    let (w, h) = (planes.width as usize, planes.height as usize);
    let ycc = format.sampling != Sampling::Rgb;
    if planes.planes.len() != 3 || w == 0 || h == 0 || planes.planes[0].len() != w * h {
        return Err(Error::Invalid("planes do not match the format"));
    }
    let cw = planes.planes[1].len() / h;
    if cw == 0 || planes.planes[1].len() != cw * h || planes.planes[2].len() != cw * h || (cw != w && cw != w.div_ceil(2)) {
        return Err(Error::Invalid("chroma planes do not match the format"));
    }
    let bits = format.depth.bits();
    let size = 1usize << bits;
    let top = (size - 1) as f32;
    let full = matches!(format.range, Some(Range::Full | Range::FullProtect));
    let shift = (bits - 8) as f32;
    let scale = 2f32.powf(shift);
    // sample code → 0..1 (luma, RGB) and -0.5..0.5 (colour differences)
    let (y_off, y_span, c_mid, c_span) = if full { (0.0, top, (size / 2) as f32, top) } else { (16.0 * scale, 219.0 * scale, 128.0 * scale, 224.0 * scale) };
    let luma: Vec<f32> = (0..size).map(|v| ((v as f32 - y_off) / y_span).clamp(-0.1, 1.1)).collect();
    let chroma: Vec<f32> = (0..size).map(|v| ((v as f32 - c_mid) / c_span).clamp(-0.6, 0.6)).collect();
    let (kr, kb) = matrix(format);
    let kg = 1.0 - kr - kb;
    let (cr_r, cb_b) = (2.0 * (1.0 - kr), 2.0 * (1.0 - kb));
    let (cb_g, cr_g) = (-cb_b * kb / kg, -cr_r * kr / kg);
    let mask = (size - 1) as u16;
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;

    let mut out = vec![0u8; w * h * 4];
    let rows_per_chunk = h.div_ceil(std::thread::available_parallelism().map_or(1, |n| n.get().min(8)));
    let (p0, p1, p2) = (&planes.planes[0], &planes.planes[1], &planes.planes[2]);
    let run = |first_row: usize, chunk: &mut [u8]| {
        for (r, row) in chunk.chunks_exact_mut(w * 4).enumerate() {
            let y = first_row + r;
            for (x, px) in row.chunks_exact_mut(4).enumerate() {
                let cx = if cw == w { x } else { x / 2 };
                let a = usize::from(p0[y * w + x] & mask);
                let b = usize::from(p1[y * cw + cx] & mask);
                let c = usize::from(p2[y * cw + cx] & mask);
                let (r8, g8, b8) = if ycc {
                    let (yv, cb, cr) = (luma[a], chroma[b], chroma[c]);
                    (byte(yv + cr_r * cr), byte(yv + cb_g * cb + cr_g * cr), byte(yv + cb_b * cb))
                } else {
                    (byte(luma[a]), byte(luma[b]), byte(luma[c]))
                };
                px.copy_from_slice(&[r8, g8, b8, 255]);
            }
        }
    };
    std::thread::scope(|scope| {
        for (i, chunk) in out.chunks_mut(rows_per_chunk * w * 4).enumerate() {
            let run = &run;
            scope.spawn(move || run(i * rows_per_chunk, chunk));
        }
    });
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pack::Planes;
    use crate::video::{Depth, FrameRate};

    fn fmt(sampling: Sampling, depth: Depth, colorimetry: Colorimetry) -> VideoFormat {
        VideoFormat::progressive(sampling, depth, 4, 2, FrameRate::new(50, 1).unwrap(), colorimetry)
    }

    /// Forward 10-bit narrow-range BT.709 Y′C′BC′R of an RGB triple (0..1).
    fn forward709(r: f32, g: f32, b: f32) -> (u16, u16, u16) {
        let (kr, kb) = (0.2126f32, 0.0722f32);
        let y = kr * r + (1.0 - kr - kb) * g + kb * b;
        let cb = (b - y) / (2.0 * (1.0 - kb));
        let cr = (r - y) / (2.0 * (1.0 - kr));
        ((4.0 * (16.0 + 219.0 * y)).round() as u16, (4.0 * (128.0 + 224.0 * cb)).round() as u16, (4.0 * (128.0 + 224.0 * cr)).round() as u16)
    }

    fn planes(y: u16, cb: u16, cr: u16, cw: usize) -> Planes {
        Planes { width: 4, height: 2, planes: vec![vec![y; 8], vec![cb; cw * 2], vec![cr; cw * 2]] }
    }

    #[test]
    fn black_white_and_a_colour_come_out_right() {
        let f = fmt(Sampling::YCbCr422, Depth::D10, Colorimetry::Bt709);
        assert_eq!(&to_rgba8(&f, &planes(64, 512, 512, 2)).unwrap()[..4], &[0, 0, 0, 255]);
        assert_eq!(&to_rgba8(&f, &planes(940, 512, 512, 2)).unwrap()[..4], &[255, 255, 255, 255]);
        let (y, cb, cr) = forward709(200.0 / 255.0, 30.0 / 255.0, 90.0 / 255.0);
        let out = to_rgba8(&f, &planes(y, cb, cr, 2)).unwrap();
        for (got, want) in out[..3].iter().zip([200i32, 30, 90]) {
            assert!((i32::from(*got) - want).abs() <= 2, "{:?}", &out[..4]);
        }
        assert_eq!(out.len(), 4 * 2 * 4);
    }

    #[test]
    fn full_range_and_444_and_rgb_are_read() {
        let mut f = fmt(Sampling::YCbCr444, Depth::D8, Colorimetry::Bt709);
        f.range = Some(Range::Full);
        assert_eq!(&to_rgba8(&f, &planes(255, 128, 128, 4)).unwrap()[..4], &[255, 255, 255, 255]);
        let rgb = fmt(Sampling::Rgb, Depth::D10, Colorimetry::Bt709);
        // narrow range like the others: code 940 is full red, 64 is none
        assert_eq!(&to_rgba8(&rgb, &Planes { width: 4, height: 2, planes: vec![vec![940; 8], vec![64; 8], vec![64; 8]] }).unwrap()[..4], &[255, 0, 0, 255]);
    }

    #[test]
    fn what_cannot_be_shown_is_refused_with_a_reason() {
        let mut f = fmt(Sampling::YCbCr422, Depth::D10, Colorimetry::Bt2100);
        f.tcs = Some(Tcs::Pq);
        assert!(to_rgba8(&f, &planes(64, 512, 512, 2)).unwrap_err().to_string().contains("PQ"));
        let f = fmt(Sampling::YCbCr420, Depth::D10, Colorimetry::Bt709);
        assert!(to_rgba8(&f, &planes(64, 512, 512, 2)).is_err());
        let f = fmt(Sampling::YCbCr422, Depth::D10, Colorimetry::Bt709);
        assert!(to_rgba8(&f, &planes(64, 512, 512, 3)).is_err(), "a chroma plane of the wrong width");
        assert!(to_rgba8(&f, &Planes { width: 4, height: 2, planes: vec![vec![0; 8]] }).is_err());
        // a sample above the depth is masked, not an index out of range
        assert!(to_rgba8(&f, &planes(u16::MAX, u16::MAX, u16::MAX, 2)).is_ok());
    }
}
