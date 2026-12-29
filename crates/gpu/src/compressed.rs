//! Natural block-compressed texture upload (plan CFA4-TECH-INTEL-TSNC-001, P3b-5).
//!
//! A BCn or ASTC payload (the level data of a KTX2 file, already validated by `cfa4-texture-ktx`) goes to the GPU as it
//! is: no CPU decode, no format conversion, the GPU samples the blocks. Which block formats a device accepts is a
//! property of the device: [`wanted_features`] names the compression features the adapter has, to be added to the
//! features the device is created with, and [`upload`] refuses a format whose feature the device was not created with
//! (an error, never a wgpu validation panic), so the caller falls back to the CPU path or a conventional variant.
//!
//! Sizes come from outside, so every size is checked: block counts and level sizes use checked arithmetic, the base size
//! must be a whole number of blocks (a wgpu rule for compressed formats), and the data of every level must have exactly
//! the length the format and size give.

use std::fmt;

/// The block-compression features of `adapter_features`: what a device should request on top of its other features.
/// Features the adapter lacks are not included, so requesting the result always succeeds.
#[must_use]
pub fn wanted_features(adapter_features: wgpu::Features) -> wgpu::Features {
    adapter_features & (wgpu::Features::TEXTURE_COMPRESSION_BC | wgpu::Features::TEXTURE_COMPRESSION_ASTC | wgpu::Features::TEXTURE_COMPRESSION_ETC2)
}

/// Why a compressed upload was refused. Nothing was created or written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UploadError {
    /// The format is not block-compressed.
    NotCompressed,
    /// The device was created without the feature the format needs.
    FeatureMissing(wgpu::Features),
    /// A zero size, or one beyond the device's limit.
    BadSize { width: u32, height: u32 },
    /// The base size is not a whole number of blocks.
    Unaligned { width: u32, height: u32, block: (u32, u32) },
    /// No levels, or more than a texture can have.
    BadLevelCount(usize),
    /// A level's data does not have the length its size gives.
    BadLevelLength { level: usize, expected: u64, got: usize },
}

impl fmt::Display for UploadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotCompressed => write!(f, "the format is not block-compressed"),
            Self::FeatureMissing(x) => write!(f, "the device was created without {x:?}"),
            Self::BadSize { width, height } => write!(f, "{width}x{height} is not a usable texture size"),
            Self::Unaligned { width, height, block } => write!(f, "{width}x{height} is not a whole number of {}x{} blocks", block.0, block.1),
            Self::BadLevelCount(n) => write!(f, "{n} levels"),
            Self::BadLevelLength { level, expected, got } => write!(f, "level {level} has {got} bytes, {expected} expected"),
        }
    }
}

impl std::error::Error for UploadError {}

/// The bytes of one level: whole blocks, rounded up from the level's size. `None` on overflow or a zero block size.
#[must_use]
pub fn level_bytes(format: wgpu::TextureFormat, width: u32, height: u32) -> Option<u64> {
    let (bw, bh) = format.block_dimensions();
    let block = u64::from(format.block_copy_size(None)?);
    let blocks_x = u64::from(width.max(1).div_ceil(bw.max(1)));
    let blocks_y = u64::from(height.max(1).div_ceil(bh.max(1)));
    blocks_x.checked_mul(blocks_y)?.checked_mul(block)
}

/// The largest number of levels a texture of this size has (down to 1x1).
fn max_levels(width: u32, height: u32) -> usize {
    (32 - width.max(height).max(1).leading_zeros()) as usize
}

/// Creates a `width` x `height` texture of the block-compressed `format` and writes `levels` (level 0 first) into it.
/// The texture can be sampled (`TEXTURE_BINDING`).
///
/// # Errors
/// [`UploadError`]; on error nothing was created.
pub fn upload(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    format: wgpu::TextureFormat,
    width: u32,
    height: u32,
    levels: &[&[u8]],
) -> Result<wgpu::Texture, UploadError> {
    if !format.is_compressed() {
        return Err(UploadError::NotCompressed);
    }
    let missing = format.required_features() & !device.features();
    if !missing.is_empty() {
        return Err(UploadError::FeatureMissing(missing));
    }
    let max_edge = device.limits().max_texture_dimension_2d;
    if width == 0 || height == 0 || width > max_edge || height > max_edge {
        return Err(UploadError::BadSize { width, height });
    }
    let block = format.block_dimensions();
    if !width.is_multiple_of(block.0.max(1)) || !height.is_multiple_of(block.1.max(1)) {
        return Err(UploadError::Unaligned { width, height, block });
    }
    if levels.is_empty() || levels.len() > max_levels(width, height) {
        return Err(UploadError::BadLevelCount(levels.len()));
    }
    let mut sizes = Vec::with_capacity(levels.len());
    for (i, data) in levels.iter().enumerate() {
        let (w, h) = ((width >> i).max(1), (height >> i).max(1));
        let expected = level_bytes(format, w, h).ok_or(UploadError::BadSize { width: w, height: h })?;
        if u64::try_from(data.len()).ok() != Some(expected) {
            return Err(UploadError::BadLevelLength { level: i, expected, got: data.len() });
        }
        sizes.push((w, h));
    }
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("cfa4 compressed texture"),
        size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: u32::try_from(levels.len()).map_err(|_| UploadError::BadLevelCount(levels.len()))?,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let block_bytes = format.block_copy_size(None).unwrap_or(0);
    for (i, (data, (w, h))) in levels.iter().zip(sizes).enumerate() {
        let (bw, bh) = (block.0.max(1), block.1.max(1));
        let (blocks_x, blocks_y) = (w.div_ceil(bw), h.div_ceil(bh));
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: u32::try_from(i).unwrap_or(0),
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            data,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(blocks_x.saturating_mul(block_bytes)), rows_per_image: Some(blocks_y) },
            // a level smaller than a block is stored as one whole block
            wgpu::Extent3d { width: blocks_x.saturating_mul(bw), height: blocks_y.saturating_mul(bh), depth_or_array_layers: 1 },
        );
    }
    Ok(texture)
}
