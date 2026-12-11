use super::*;
use cfa4_mxf::UncompressedLayout;

fn ramp(n: usize, mask: u16, seed: u16) -> Vec<u16> {
    (0..n).map(|i| (i as u16).wrapping_mul(37).wrapping_add(seed) & mask).collect()
}

fn yuv(w: u32, h: u32, mask: u16) -> [Vec<u16>; 3] {
    let (wu, hu) = (w as usize, h as usize);
    let cw = wu.div_ceil(2);
    [ramp(wu * hu, mask, 3), ramp(cw * hu, mask, 101), ramp(cw * hu, mask, 211)]
}

#[test]
fn row_sizes() {
    assert_eq!(row_bytes(PixelFormat::Yuv10V210, 1920).unwrap(), 5120);
    assert_eq!(row_bytes(PixelFormat::Yuv10V210, 1280).unwrap(), 3456);
    assert_eq!(row_bytes(PixelFormat::Yuv8Uyvy, 1920).unwrap(), 3840);
    assert_eq!(row_bytes(PixelFormat::Rgb10R210, 1920).unwrap(), 7680);
    assert_eq!(row_bytes(PixelFormat::Bgra8, 1920).unwrap(), 7680);
}

#[test]
fn yuv_round_trips_for_odd_and_even_widths() {
    for (fmt, mask) in [(PixelFormat::Yuv8Uyvy, 0xFF), (PixelFormat::Yuv10V210, 0x3FF)] {
        for (w, h) in [(1u32, 1u32), (2, 2), (5, 3), (6, 2), (7, 2), (48, 2), (49, 2), (1920, 4)] {
            let p = yuv(w, h, mask);
            let bytes = pack_yuv422(fmt, w, h, [&p[0], &p[1], &p[2]]).unwrap();
            assert_eq!(bytes.len(), picture_bytes(fmt, w, h).unwrap());
            let back = unpack_yuv422(fmt, w, h, &bytes).unwrap();
            assert_eq!(back.planes, p, "{fmt:?} {w}x{h}");
        }
    }
}

#[test]
fn rgb_round_trips() {
    for (fmt, mask) in [(PixelFormat::Rgb10R210, 0x3FF), (PixelFormat::Rgb10R10l, 0x3FF), (PixelFormat::Bgra8, 0xFF), (PixelFormat::Argb8, 0xFF)] {
        for (w, h) in [(1u32, 1u32), (3, 2), (64, 2), (65, 2), (200, 3)] {
            let n = (w * h) as usize;
            let p = [ramp(n, mask, 1), ramp(n, mask, 77), ramp(n, mask, 150)];
            let a = ramp(n, 0xFF, 9);
            let alpha = matches!(fmt, PixelFormat::Bgra8 | PixelFormat::Argb8).then_some(a.as_slice());
            let bytes = pack_rgb(fmt, w, h, [&p[0], &p[1], &p[2]], alpha).unwrap();
            let back = unpack_rgb(fmt, w, h, &bytes).unwrap();
            assert_eq!(back.planes, p, "{fmt:?} {w}x{h}");
            assert_eq!(back.alpha.as_deref(), alpha);
        }
    }
}

#[test]
fn known_words() {
    // r210: big endian, R in bits 29..20.
    let b = pack_rgb(PixelFormat::Rgb10R210, 1, 1, [&[0x3FF], &[0], &[1]], None).unwrap();
    assert_eq!(&b[..4], &[0x3F, 0xF0, 0x00, 0x01]);
    // R10L: little endian word, R in bits 31..22, two padding bits.
    let b = pack_rgb(PixelFormat::Rgb10R10l, 1, 1, [&[1], &[0], &[0]], None).unwrap();
    assert_eq!(u32::from_le_bytes([b[0], b[1], b[2], b[3]]), 1 << 22);
    // BGRA / ARGB byte order.
    let b = pack_rgb(PixelFormat::Bgra8, 1, 1, [&[1], &[2], &[3]], Some(&[4])).unwrap();
    assert_eq!(&b[..4], &[3, 2, 1, 4]);
    let b = pack_rgb(PixelFormat::Argb8, 1, 1, [&[1], &[2], &[3]], None).unwrap();
    assert_eq!(&b[..4], &[255, 1, 2, 3]);
    // v210: first word is Cb0 | Y0 << 10 | Cr0 << 20.
    let b = pack_yuv422(PixelFormat::Yuv10V210, 6, 1, [&[2, 4, 6, 8, 10, 12], &[1, 5, 9], &[3, 7, 11]]).unwrap();
    assert_eq!(u32::from_le_bytes([b[0], b[1], b[2], b[3]]), 1 | 2 << 10 | 3 << 20);
    assert_eq!(u32::from_le_bytes([b[4], b[5], b[6], b[7]]), 4 | 5 << 10 | 6 << 20);
}

/// The capture packers and the MXF writer define the same layouts.
#[test]
fn matches_the_mxf_writer() {
    for (fmt, layout, mask) in [(PixelFormat::Yuv10V210, UncompressedLayout::V210, 0x3FF), (PixelFormat::Yuv8Uyvy, UncompressedLayout::Uyvy8, 0xFF)] {
        for (w, h) in [(6u32, 2u32), (7, 2), (50, 3), (1920, 2)] {
            let p = yuv(w, h, mask);
            let ours = pack_yuv422(fmt, w, h, [&p[0], &p[1], &p[2]]).unwrap();
            assert_eq!(ours, layout.pack(w, h, [&p[0], &p[1], &p[2]]), "{fmt:?} {w}x{h}");
        }
    }
}

#[test]
fn hostile_sizes_and_short_buffers_are_errors() {
    for (w, h) in [(0, 1), (1, 0), (MAX_EDGE + 1, 1), (1, MAX_EDGE + 1), (u32::MAX, u32::MAX)] {
        assert!(row_bytes(PixelFormat::Yuv10V210, w).is_ok() || w == 0 || w > MAX_EDGE);
        assert!(picture_bytes(PixelFormat::Yuv10V210, w, h).is_err());
        assert!(pack_yuv422(PixelFormat::Yuv10V210, w, h, [&[], &[], &[]]).is_err());
        assert!(unpack_rgb(PixelFormat::Bgra8, w, h, &[]).is_err());
    }
    assert!(unpack_yuv422(PixelFormat::Yuv10V210, 6, 2, &[0; 100]).is_err());
    assert!(unpack_rgb(PixelFormat::Bgra8, 4, 4, &[0; 10]).is_err());
}

#[test]
fn wrong_family_and_r12l_are_refused() {
    assert!(pack_yuv422(PixelFormat::Bgra8, 2, 2, [&[], &[], &[]]).is_err());
    assert!(unpack_rgb(PixelFormat::Yuv10V210, 2, 2, &[0; 1000]).is_err());
    assert!(row_bytes(PixelFormat::Rgb12R12l, 8).is_err());
}

#[test]
fn missing_samples_are_zero() {
    let b = pack_yuv422(PixelFormat::Yuv8Uyvy, 2, 1, [&[], &[], &[]]).unwrap();
    assert_eq!(b, vec![0; 4]);
}
