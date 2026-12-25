//! Hald CLUT images: a 3D LUT stored as a square picture, so that any image editor can grade it.
//!
//! A level-`L` image is `L³ × L³` pixels and holds a cube of `L²` points per axis, in pixel order
//! with red changing fastest, then green, then blue (the layout of a `.cube` table).

use crate::lut::{Lut, Lut3d};

/// Smallest and largest Hald level read: 8 × 8 up to 4096 × 4096 pixels.
pub const MIN_LEVEL: usize = 2;
pub const MAX_LEVEL: usize = 16;

/// Largest cube kept from an image; a finer one is resampled, so that the `.cube` text stored in a
/// project stays within its size limit.
pub const MAX_IMPORT_CUBE: usize = 65;

/// The level of a `width` × `height` Hald image, or why it is not one.
pub fn level_of(width: u32, height: u32) -> Result<usize, String> {
    let side = usize::try_from(width).map_err(|_| "image too large".to_string())?;
    let level = (MIN_LEVEL..=MAX_LEVEL).find(|l| l * l * l == side);
    match level {
        Some(l) if width == height => Ok(l),
        _ => Err(format!("not a Hald CLUT image: {width}×{height} is not a square with a side of level³ (level {MIN_LEVEL}–{MAX_LEVEL})")),
    }
}

/// The pixels of the identity Hald image of `level` (row by row), and its side.
pub fn identity(level: usize) -> Result<(usize, Vec<[f32; 3]>), String> {
    if !(MIN_LEVEL..=MAX_LEVEL).contains(&level) {
        return Err(format!("Hald level must be {MIN_LEVEL}–{MAX_LEVEL}"));
    }
    Ok((level * level * level, Lut3d::identity(level * level).data))
}

/// The LUT a Hald image holds: `pixels` row by row, values 0…1.
pub fn to_lut(width: u32, height: u32, pixels: Vec<[f32; 3]>) -> Result<Lut, String> {
    let level = level_of(width, height)?;
    let size = level * level;
    if pixels.len() != size * size * size {
        return Err("the image data does not match its size".into());
    }
    let cube = Lut3d { title: String::new(), size, domain_min: [0.0; 3], domain_max: [1.0; 3], data: pixels };
    if size <= MAX_IMPORT_CUBE {
        return Ok(Lut::from_cube(cube));
    }
    Ok(Lut::from_cube(Lut3d::from_fn(MAX_IMPORT_CUBE, |c| cube.apply(c))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_image_is_the_identity_lut() {
        let (side, px) = identity(4).unwrap();
        assert_eq!((side, px.len()), (64, 64 * 64));
        // pixel 1 is one red step, pixel 16 one green step, pixel 256 one blue step
        assert_eq!(px[1], [1.0 / 15.0, 0.0, 0.0]);
        assert_eq!(px[16], [0.0, 1.0 / 15.0, 0.0]);
        assert_eq!(px[256], [0.0, 0.0, 1.0 / 15.0]);
        let lut = to_lut(64, 64, px).unwrap();
        let v = lut.apply([0.2, 0.5, 0.9]);
        assert!((v[0] - 0.2).abs() < 1e-5 && (v[1] - 0.5).abs() < 1e-5 && (v[2] - 0.9).abs() < 1e-5, "{v:?}");
    }

    #[test]
    fn large_levels_are_resampled_and_wrong_sizes_refused() {
        let (_, px) = identity(9).unwrap();
        let lut = to_lut(729, 729, px).unwrap();
        assert_eq!(lut.cube.map(|c| c.size), Some(MAX_IMPORT_CUBE));
        for (w, h) in [(0, 0), (1, 1), (100, 100), (64, 63), (512, 8), (u32::MAX, u32::MAX)] {
            assert!(level_of(w, h).is_err(), "{w}×{h}");
        }
        assert!(to_lut(64, 64, vec![[0.0; 3]; 10]).is_err());
        assert!(identity(1).is_err() && identity(17).is_err());
    }
}
