//! GPU-resident pictures (CFA4-GPU-INTEROP-001 N3): unpacked on the GPU they composite bit for
//! bit like their downloaded host copy uploaded as planes; the download is the decoders' own
//! biplanar conversion. On any adapter (lavapipe included); skips without one.
use super::shared::{SharedBiplanar, SharedLayout};
use super::*;
use cfa4_frame::biplanar::{Biplanar, Geometry, to_frame};
use cfa4_geom::Affine;
use cfa4_render::Blend;

fn device() -> Option<(wgpu::Device, wgpu::Queue)> {
    let instance = wgpu::Instance::default();
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default())).ok()?;
    pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).ok()
}

/// A biplanar surface of `rows` luma rows, `pitch` bytes each, after `offset` bytes of padding:
/// distinct, varied samples (10-bit codes in the high bits for `bits` 10).
fn surface(offset: usize, pitch: usize, rows: usize, bits: u32) -> Vec<u8> {
    let mut b = vec![0xa5u8; offset + pitch * (rows + rows / 2)];
    let mut seed = 0x1234_5678u32;
    let mut next = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        seed >> 8
    };
    for byte in b[offset..].chunks_exact_mut(2) {
        let v = if bits == 8 { u16::from_le_bytes([next() as u8, next() as u8]) } else { ((next() % 1024) as u16) << 6 };
        byte.copy_from_slice(&v.to_le_bytes());
    }
    b
}

#[test]
fn gpu_pictures_composite_like_their_host_copy() {
    let Some((dev, q)) = device() else {
        eprintln!("SKIPPED: no GPU adapter");
        return;
    };
    for bits in [8u32, 10] {
        let bps = if bits == 8 { 1 } else { 2 };
        // a 40x22 picture at (2, 2) of a 48x26 surface, rows padded to 256 bytes, 512 bytes in
        let (offset, pitch, rows) = (512usize, 256usize, 26usize);
        let (w, h) = (40u32, 22u32);
        assert!((2 + w as usize) * bps <= pitch);
        let bytes = surface(offset, pitch, rows, bits);
        let buffer = dev.create_buffer(&wgpu::BufferDescriptor {
            label: Some("test shared"),
            size: bytes.len() as u64,
            usage: wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });
        q.write_buffer(&buffer, 0, &bytes);
        let layout = SharedLayout { offset: offset as u64, pitch: pitch as u32, rows: rows as u32, crop: (2, 2, w, h), bits };
        let color = cfa4_color::ColorInfo::REC709;
        let picture = SharedBiplanar::new(buffer, dev.clone(), q.clone(), layout, color, (1, 1), None).expect("valid layout");
        let frame = Arc::new(picture.into_frame(Default::default()));
        let PixelData::Gpu(g) = &frame.data else { panic!("a GPU frame") };

        // scaled and shifted, so chroma and luma are interpolated
        let m = Affine { a: 1.37, b: 0.0, c: 0.0, d: 1.21, e: 3.5, f: -1.25 };
        let (ow, oh) = (64usize, 32usize);
        let plan = |f: Arc<VideoFrame>| FramePlan::Layers { width: ow, height: oh, layers: vec![PlanLayer::new(f, m, 1.0, Blend::Normal)] };
        let mut c = GpuCompositor::new(&dev, &q);
        c.composite(&plan(frame.clone()));
        let (_, _, unpacked) = c.read_output().expect("readback");
        assert_eq!((c.gpu_pictures, c.gpu_picture_downloads), (1, 0), "{bits}-bit: unpacked on the GPU, no download");
        assert!(!g.is_downloaded(), "compositing does not download");

        // the host copy: the decoders' conversion of the same surface
        let expected = to_frame(
            &Biplanar { luma: &bytes[offset..offset + pitch * rows], chroma: &bytes[offset + pitch * rows..], stride: pitch, rows },
            &Geometry { crop: (2, 2, w, h), bits, color, par: (1, 1) },
        )
        .expect("host conversion");
        let host = frame.host();
        assert_eq!(host.to_rgba8(), expected.to_rgba8(), "{bits}-bit: the download is the decoders' conversion");
        let mut planar = GpuCompositor::new(&dev, &q);
        planar.composite(&plan(Arc::new(host.into_owned())));
        let (_, _, uploaded) = planar.read_output().expect("readback");
        assert_eq!(unpacked, uploaded, "{bits}-bit: GPU unpack and planar upload composite identically");

        // a clean-aperture cut stays on the GPU and matches the cut host copy
        let region = cfa4_frame::Region { x: 3, y: 5, w: 21, h: 11 };
        let cut = Arc::new(frame.cropped(region));
        assert!(matches!(cut.data, PixelData::Gpu(_)), "{bits}-bit: the cut is still a GPU picture");
        let host_cut = Arc::new(frame.host().cropped(region));
        assert_eq!((cut.width, cut.height), (host_cut.width, host_cut.height));
        let mut a = GpuCompositor::new(&dev, &q);
        a.composite(&plan(cut));
        let mut b = GpuCompositor::new(&dev, &q);
        b.composite(&plan(host_cut));
        assert_eq!(a.read_output().expect("readback").2, b.read_output().expect("readback").2, "{bits}-bit: cut on the GPU");
        assert_eq!(a.gpu_pictures, 1);
    }
}

#[test]
fn layouts_outside_the_buffer_or_misaligned_are_refused() {
    let Some((dev, q)) = device() else {
        eprintln!("SKIPPED: no GPU adapter");
        return;
    };
    let buffer = dev.create_buffer(&wgpu::BufferDescriptor { label: None, size: 256 * 30, usage: wgpu::BufferUsages::COPY_SRC, mapped_at_creation: false });
    let ok = SharedLayout { offset: 0, pitch: 256, rows: 20, crop: (0, 0, 16, 20), bits: 8 };
    let make = |l: SharedLayout| SharedBiplanar::new(buffer.clone(), dev.clone(), q.clone(), l, cfa4_color::ColorInfo::REC709, (1, 1), None).is_some();
    assert!(make(ok));
    for bad in [
        SharedLayout { rows: 22, ..ok },                        // past the end of the buffer
        SharedLayout { pitch: 200, ..ok },                      // unaligned rows
        SharedLayout { offset: 2, ..ok },                       // unaligned offset
        SharedLayout { crop: (1, 0, 16, 20), ..ok },            // odd x
        SharedLayout { crop: (0, 0, 16, 21), ..ok },            // past the rows
        SharedLayout { crop: (0, 0, 0, 20), ..ok },             // empty
        SharedLayout { bits: 12, ..ok },                        // not NV12 / P010
        SharedLayout { crop: (0, 0, 200, 20), bits: 10, ..ok }, // 400 bytes of a 256-byte row
    ] {
        assert!(!make(bad), "{bad:?}");
    }
}
