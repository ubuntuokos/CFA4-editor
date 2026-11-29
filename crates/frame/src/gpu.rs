//! Pictures that stay in GPU memory (CFA4-GPU-INTEROP-001): a hardware decoder hands the GPU
//! compositor its output without the round trip through the host. Everything else that needs the
//! samples gets the planar host copy, downloaded once on first use ([`GpuFrame::host`]).
//!
//! This crate knows nothing of the GPU API: the backend (`cfa4_platform`'s NVDEC interop) implements
//! [`GpuPicture`], and the compositor (`cfa4_gpu`) downcasts it through [`GpuPicture::as_any`].
use std::any::Any;
use std::fmt;
use std::sync::{Arc, OnceLock};

use crate::{Chroma, PixelData};

/// A decoded picture in GPU memory, owned by the GPU backend that made it.
pub trait GpuPicture: Send + Sync + 'static {
    /// The same picture as planar host samples ([`PixelData::Yuv8`] or [`PixelData::Yuv16`],
    /// never [`PixelData::Gpu`]), bit for bit what the host path would have decoded; `None` when it
    /// cannot be read back (the device was lost). Called at most once per [`GpuFrame`].
    fn download(&self) -> Option<PixelData>;
    /// GPU memory the picture holds, in bytes (for the cache budget).
    fn gpu_bytes(&self) -> usize;
    /// For the compositor that knows the concrete type.
    fn as_any(&self) -> &dyn Any;
    /// The part at `x`, `y` (on the chroma grid), `w`×`h` of this picture's samples, still on the
    /// GPU and sharing its memory; `None` when the backend cannot (then the host copy is cut).
    fn cropped(&self, x: u32, y: u32, w: u32, h: u32) -> Option<Arc<dyn GpuPicture>> {
        let _ = (x, y, w, h);
        None
    }
}

/// A [`GpuPicture`] with its chroma format and bit depth, and the host copy once downloaded.
/// Clones share both.
#[derive(Clone)]
pub struct GpuFrame {
    picture: Arc<dyn GpuPicture>,
    host: Arc<OnceLock<Option<PixelData>>>,
    /// Chroma subsampling of the picture (and of its host copy).
    pub chroma: Chroma,
    /// Significant bits per sample: 8 (host copy [`PixelData::Yuv8`]) or 9–16 ([`PixelData::Yuv16`]).
    pub bits: u32,
}

impl GpuFrame {
    pub fn new(picture: Arc<dyn GpuPicture>, chroma: Chroma, bits: u32) -> Self {
        Self { picture, host: Arc::new(OnceLock::new()), chroma, bits }
    }
    pub fn picture(&self) -> &dyn GpuPicture {
        &*self.picture
    }
    /// The planar host copy, downloaded on first use and kept; `None` when the download failed or
    /// returned anything but planar Y'CbCr of this frame's chroma format.
    pub fn host(&self) -> Option<&PixelData> {
        self.host
            .get_or_init(|| {
                let data = self.picture.download()?;
                let fits = match &data {
                    PixelData::Yuv8 { chroma, .. } => *chroma == self.chroma && self.bits == 8,
                    PixelData::Yuv16 { chroma, bits, .. } => *chroma == self.chroma && *bits == self.bits,
                    _ => false,
                };
                if !fits {
                    log::warn!("a GPU picture downloaded as the wrong format; dropping it");
                }
                fits.then_some(data)
            })
            .as_ref()
    }
    /// Whether the host copy exists already (no download needed).
    pub fn is_downloaded(&self) -> bool {
        self.host.get().is_some_and(Option::is_some)
    }
    /// GPU memory of the picture, in bytes.
    pub fn gpu_bytes(&self) -> usize {
        self.picture.gpu_bytes()
    }
}

impl fmt::Debug for GpuFrame {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GpuFrame")
            .field("chroma", &self.chroma)
            .field("bits", &self.bits)
            .field("gpu_bytes", &self.gpu_bytes())
            .field("downloaded", &self.is_downloaded())
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::VideoFrame;
    use cfa4_color::ColorInfo;
    use cfa4_time::Tick;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct Fake {
        data: Option<PixelData>,
        downloads: AtomicUsize,
    }
    impl GpuPicture for Fake {
        fn download(&self) -> Option<PixelData> {
            self.downloads.fetch_add(1, Ordering::Relaxed);
            self.data.clone()
        }
        fn gpu_bytes(&self) -> usize {
            1234
        }
        fn as_any(&self) -> &dyn Any {
            self
        }
    }

    fn planar(w: usize, h: usize) -> PixelData {
        let y: Vec<u8> = (0..w * h).map(|i| (16 + i * 7 % 200) as u8).collect();
        let c = (w / 2) * (h / 2);
        let u: Vec<u8> = (0..c).map(|i| (90 + i % 60) as u8).collect();
        let v: Vec<u8> = (0..c).map(|i| (170 - i % 50) as u8).collect();
        PixelData::Yuv8 { planes: [Arc::new(y), Arc::new(u), Arc::new(v)], chroma: Chroma::C420, alpha: None }
    }

    fn frame(data: PixelData) -> VideoFrame {
        VideoFrame { width: 8, height: 6, data, color: ColorInfo::default(), par: (1, 1), pts: Tick::ZERO, layout: Default::default() }
    }

    #[test]
    fn cpu_consumers_see_the_host_copy_bit_for_bit() {
        let host = frame(planar(8, 6));
        let fake = Arc::new(Fake { data: Some(planar(8, 6)), downloads: AtomicUsize::new(0) });
        let g = frame(PixelData::Gpu(GpuFrame::new(fake.clone(), Chroma::C420, 8)));
        assert_eq!(g.byte_size(), 0, "nothing on the host before the download");
        assert_eq!(g.cache_bytes(), 1234, "a cache charges the GPU memory");
        assert!(g.format_label().contains("GPU"));
        assert_eq!(g.to_rgba8(), host.to_rgba8());
        assert_eq!(g.to_linear_f32(), host.to_linear_f32());
        assert_eq!(g.luma8(), host.luma8());
        assert_eq!(g.cropped(crate::Region { x: 2, y: 2, w: 4, h: 2 }).to_rgba8(), host.cropped(crate::Region { x: 2, y: 2, w: 4, h: 2 }).to_rgba8());
        assert_eq!(g.rotated(1).to_rgba8(), host.rotated(1).to_rgba8());
        assert!(matches!(g.host().data, PixelData::Yuv8 { .. }));
        assert_eq!(g.byte_size(), host.byte_size(), "the downloaded copy counts once it exists");
        assert_eq!(g.cache_bytes(), 1234, "the cache cost stays what it was when stored");
        assert!(matches!(crate::convert::convert(&g, crate::convert::PixelFormat::Yuv8).map(|f| f.data), Ok(PixelData::Yuv8 { .. })));
        // clones share the one download
        let again = g.clone();
        let _ = again.to_rgba8();
        assert_eq!(fake.downloads.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn failed_or_wrong_downloads_are_black_never_gpu() {
        for data in [None, Some(PixelData::Rgba8(Arc::new(vec![0; 8 * 6 * 4]))), Some(planar(8, 6))] {
            // the last one claims 10 bits but downloads 8: wrong format
            let bits = if matches!(data, Some(PixelData::Yuv8 { .. })) { 10 } else { 8 };
            let g = frame(PixelData::Gpu(GpuFrame::new(Arc::new(Fake { data, downloads: AtomicUsize::new(0) }), Chroma::C420, bits)));
            let host = g.host();
            match &host.data {
                PixelData::Yuv8 { planes, .. } => assert!(planes[0].iter().all(|&y| y == 16) && planes[1].iter().all(|&c| c == 128)),
                PixelData::Yuv16 { planes, bits, .. } => {
                    assert!(planes[0].iter().all(|&y| y == 16 << (bits - 8)) && planes[1].iter().all(|&c| c == 1 << (bits - 1)))
                }
                other => panic!("not planar: {other:?}"),
            }
        }
    }
}
