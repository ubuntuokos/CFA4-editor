//! Intra reconstruction of one transform block (spec § 5.20.7.24 `make_intra_prediction`,
//! § 7.13.2.1 `predict_intra`, § 7.14.3 `reconstruct`): the glue between the pure sample
//! functions of [`crate::intra_pred`], [`crate::secondary_transform`], [`crate::inv_transform`]
//! and a frame buffer.
//!
//! Nothing here reads a bitstream or the mode-info grids: the caller (the block decoder of the
//! next step) passes every syntax element and neighbour flag as a parameter, so the module is
//! tested on its own. Not covered (returned as [`Error::Unsupported`]): the MHCCP chroma
//! prediction (`cfl_index == CFL_MULTI`), inter prediction and the cross-component transform.

use crate::block_tables::{TX_HEIGHT, TX_WIDTH};
use crate::intra_mode::{DC_PRED, PAETH_PRED, SMOOTH_H_PRED, SMOOTH_PRED, SMOOTH_V_PRED, is_directional_mode};
use crate::intra_pred::{CflParams, DirectionalParams, EdgeParams, cfl, dc, dc_subsampled, dip, directional, ibp_dc, paeth, palette, prepare_edges, smooth};
use crate::inv_transform::{Transform2d, inverse_transform_2d};
use crate::secondary_transform::{SecondaryTx, secondary_transform};
use crate::{Error, Result};

/// Largest plane side accepted by [`Plane::new`] (R2.4: hostile headers cannot force a huge allocation).
pub const MAX_PLANE_SIDE: usize = 1 << 14;
/// Padding past the frame edge: a transform block that starts inside the frame may end up to
/// 63 samples outside it, and the spec's `CurrFrame` keeps those samples.
const PAD: usize = 64;

/// One colour plane of `CurrFrame` with `PAD` extra samples to the right and below.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plane {
    width: usize,
    height: usize,
    stride: usize,
    data: Vec<u16>,
}

impl Plane {
    /// A plane of `width` x `height` samples, all zero.
    pub fn new(width: usize, height: usize) -> Result<Self> {
        if width == 0 || height == 0 || width > MAX_PLANE_SIDE || height > MAX_PLANE_SIDE {
            return Err(Error::Invalid("plane size"));
        }
        let stride = width + PAD;
        Ok(Plane { width, height, stride, data: vec![0; stride * (height + PAD)] })
    }

    pub fn width(&self) -> usize {
        self.width
    }

    pub fn height(&self) -> usize {
        self.height
    }

    fn index(&self, y: i32, x: i32) -> Option<usize> {
        let (y, x) = (usize::try_from(y).ok()?, usize::try_from(x).ok()?);
        if y < self.height + PAD && x < self.stride { Some(y * self.stride + x) } else { None }
    }

    /// `CurrFrame[ y ][ x ]`; 0 outside the allocated area (the spec never reads there).
    pub fn get(&self, y: i32, x: i32) -> i32 {
        self.index(y, x).and_then(|i| self.data.get(i)).map_or(0, |&v| i32::from(v))
    }

    fn set(&mut self, y: i32, x: i32, v: u16) {
        if let Some(slot) = self.index(y, x).and_then(|i| self.data.get_mut(i)) {
            *slot = v;
        }
    }

    /// Writes the row-major `w * h` block at (`x`, `y`); samples outside the allocated area are dropped.
    pub fn write_block(&mut self, x: i32, y: i32, w: usize, block: &[u16]) {
        if w == 0 {
            return;
        }
        for (i, row) in block.chunks(w).enumerate() {
            for (j, &v) in row.iter().enumerate() {
                self.set(y.saturating_add(i as i32), x.saturating_add(j as i32), v);
            }
        }
    }
}

/// Chroma-from-luma inputs of `predict_chroma_from_luma` (§ 7.13.5).
#[derive(Clone, Copy, Debug)]
pub struct CflInputs {
    /// `cfl_ds_filter_index`.
    pub ds_filter_index: usize,
    /// `cfl_index == CFL_DERIVED_ALPHA`.
    pub derived_alpha: bool,
    /// `CflAlphaU * 32` or `CflAlphaV * 32` of the plane (when `derived_alpha` is false).
    pub alpha: i32,
    pub avail_u_chroma: bool,
    pub avail_l_chroma: bool,
    /// `( MiRow >> log2SbH ) << ( log2SbH + MI_SIZE_LOG2 )`.
    pub sb_top: i32,
}

/// Palette inputs of `predict_palette` (§ 7.13.4), luma only.
#[derive(Clone, Copy, Debug)]
pub struct PaletteInputs<'a> {
    /// `palette_colors_y`.
    pub colors: &'a [u16],
    /// `ColorMapY`, row-major.
    pub color_map: &'a [u8],
    pub map_stride: usize,
}

/// Inputs of [`predict_intra_block`] (`make_intra_prediction` with `predict_intra`).
#[derive(Clone, Copy, Debug)]
pub struct IntraBlock<'a> {
    pub plane: u8,
    /// `startX` and `startY`.
    pub x: i32,
    pub y: i32,
    /// `x` and `y` of `transform_block` (4x4 units inside the block): the palette colour-map origin.
    pub x4: usize,
    pub y4: usize,
    pub log2_w: u32,
    pub log2_h: u32,
    pub have_left: bool,
    pub have_above: bool,
    pub num4_above_right: i32,
    pub num4_below_left: i32,
    /// `YMode`, or `UVMode` (with `DC_PRED` for `UV_CFL_PRED`).
    pub mode: u8,
    /// Chroma plane with `UVMode == UV_CFL_PRED`.
    pub is_cfl: bool,
    /// `AngleDeltaY` or `AngleDeltaUV`.
    pub angle_delta: i32,
    pub mrl_index: i32,
    pub mrl_sec_index: bool,
    pub use_dip: bool,
    pub dip_mode: u8,
    pub dip_transpose: bool,
    pub enable_intra_edge_filter: bool,
    pub enable_ibp: bool,
    pub filter_type_above: bool,
    pub filter_type_left: bool,
    /// `Block_Height[ SbSize ]`.
    pub sb_height: i32,
    /// `MiCols` and `MiRows`.
    pub mi_cols: u32,
    pub mi_rows: u32,
    pub sub_x: u32,
    pub sub_y: u32,
    pub bit_depth: u32,
    pub cfl: Option<CflInputs>,
    pub palette: Option<PaletteInputs<'a>>,
}

/// `make_intra_prediction` (§ 5.20.7.24) for an intra block: predicts one transform block into
/// `frame`. `luma` is the reconstructed luma plane, needed only for chroma-from-luma.
pub fn predict_intra_block(frame: &mut Plane, luma: Option<&Plane>, b: &IntraBlock<'_>) -> Result<()> {
    let (w, h) = (1usize << b.log2_w.min(7), 1usize << b.log2_h.min(7));
    if b.log2_w > 6 || b.log2_h > 6 || b.sub_x > 1 || b.sub_y > 1 || b.plane > 2 || b.bit_depth == 0 || b.bit_depth > 16 {
        return Err(Error::Invalid("intra block parameters"));
    }
    let limit = (MAX_PLANE_SIDE + PAD) as i32;
    if !(0..=limit).contains(&b.x)
        || !(0..=limit).contains(&b.y)
        || b.num4_above_right < 0
        || b.num4_below_left < 0
        || b.num4_above_right > 64
        || b.num4_below_left > 64
    {
        return Err(Error::Invalid("intra block position"));
    }
    if b.plane == 0
        && let Some(pal) = b.palette
    {
        let pred = palette(pal.colors, pal.color_map, pal.map_stride, b.x4 * 4, b.y4 * 4, w, h)?;
        frame.write_block(b.x, b.y, w, &pred);
        return Ok(());
    }
    let (sub_x, sub_y) = if b.plane > 0 { (b.sub_x, b.sub_y) } else { (0, 0) };
    let to_i32 = |v: u32| i32::try_from(v).map_err(|_| Error::Invalid("frame size"));
    let frame_w = to_i32(b.mi_cols)?.checked_mul(4).ok_or(Error::Invalid("frame size"))?;
    let frame_h = to_i32(b.mi_rows)?.checked_mul(4).ok_or(Error::Invalid("frame size"))?;
    let max_x = (frame_w >> sub_x) - 1;
    let max_y = (frame_h >> sub_y) - 1;
    let use_dip = b.plane == 0 && b.use_dip;
    let ep = EdgeParams {
        plane: b.plane,
        x: b.x,
        y: b.y,
        w: w as i32,
        h: h as i32,
        have_left: b.have_left,
        have_above: b.have_above,
        num4_above_right: b.num4_above_right,
        num4_below_left: b.num4_below_left,
        max_x,
        max_y,
        mrl_index: b.mrl_index,
        sb_height: b.sb_height,
        use_dip,
        bit_depth: b.bit_depth,
    };
    let mut edges = prepare_edges(&ep, &|y, x| frame.get(y, x));
    let large_chroma = b.plane > 0 && (w > 32 || h > 32);
    let mut pred = if use_dip {
        dip(&edges, w, h, b.dip_mode, b.dip_transpose, b.bit_depth)?
    } else if is_directional_mode(b.mode) {
        let dp = DirectionalParams {
            plane: b.plane,
            mode: b.mode,
            angle_delta: b.angle_delta,
            mrl_index: if b.plane == 0 { b.mrl_index } else { 0 },
            mrl_sec_index: b.mrl_sec_index,
            w,
            h,
            have_left: b.have_left,
            have_above: b.have_above,
            avail_w: max_x - b.x + 1,
            avail_h: max_y - b.y + 1,
            enable_intra_edge_filter: b.enable_intra_edge_filter,
            enable_ibp: b.enable_ibp,
            is_inter: false,
            filter_type_above: b.filter_type_above,
            filter_type_left: b.filter_type_left,
            bit_depth: b.bit_depth,
        };
        directional(&mut edges, &dp)?
    } else if matches!(b.mode, SMOOTH_PRED | SMOOTH_V_PRED | SMOOTH_H_PRED) {
        smooth(&edges, b.mode, w, h)?
    } else if large_chroma && b.mode == DC_PRED && b.is_cfl {
        dc_subsampled(&edges, b.have_left, b.have_above, w, h, b.bit_depth)?
    } else if b.mode == DC_PRED {
        dc(&edges, b.have_left, b.have_above, w, h, b.bit_depth)?
    } else if b.mode == PAETH_PRED {
        paeth(&edges, w, h)?
    } else {
        return Err(Error::Invalid("intra mode"));
    };
    if b.enable_ibp && !use_dip && b.mode == DC_PRED && (w != 4 || h != 4) && !(b.plane > 0 && b.is_cfl) {
        ibp_dc(&mut pred, &edges, b.have_left, b.have_above, w, h)?;
    }
    if b.plane > 0 && b.is_cfl {
        let c = b.cfl.ok_or(Error::Invalid("missing CfL inputs"))?;
        let luma = luma.ok_or(Error::Invalid("missing luma plane"))?;
        let p = CflParams {
            plane: b.plane,
            start_x: b.x,
            start_y: b.y,
            w,
            h,
            sub_x,
            sub_y,
            bit_depth: b.bit_depth,
            ds_filter_index: c.ds_filter_index,
            derived_alpha: c.derived_alpha,
            alpha: c.alpha,
            avail_u_chroma: c.avail_u_chroma,
            avail_l_chroma: c.avail_l_chroma,
            frame_w,
            frame_h,
            sb_top: c.sb_top,
        };
        // CfL reads the current chroma plane (the DC prediction is written first, as in the spec).
        frame.write_block(b.x, b.y, w, &pred);
        cfl(&mut pred, &p, &|y, x| luma.get(y, x), &|y, x| frame.get(y, x))?;
    }
    frame.write_block(b.x, b.y, w, &pred);
    Ok(())
}

/// Inputs of [`reconstruct_block`] (§ 7.14.3).
#[derive(Clone, Copy, Debug)]
pub struct ReconBlock {
    pub plane: u8,
    /// `x` and `y` of the top left sample in `CurrFrame[ plane ]`.
    pub x: i32,
    pub y: i32,
    pub tx_size: u8,
    /// `PlaneTxType`.
    pub tx_type: u8,
    pub bit_depth: u32,
    pub lossless: bool,
    /// `sec_tx_type` (0: no secondary transform; only applies to plane 0).
    pub sec_tx_type: u8,
    pub most_probable_stx_set: u8,
    /// `YMode` after `wide_angle_mapping`, for the secondary transform kernel.
    pub y_mode: u8,
    /// `useDpcm` of the plane and its direction (`V_PRED`).
    pub use_dpcm: bool,
    pub dpcm_vertical: bool,
}

/// The reconstruct process (§ 7.14.3): secondary transform (luma), 2D inverse transform and the
/// clipped addition to the prediction in `frame`.
///
/// `dequant` is `Dequant[ i ][ j ]` with a stride of `Min( 32, Tx_Width )`; it is modified by the
/// secondary transform. `scan_in` is `get_scan( txSz, TX_CLASS_2D )` and is read only when
/// `sec_tx_type` is not 0.
pub fn reconstruct_block(frame: &mut Plane, r: &ReconBlock, dequant: &mut [i32], scan_in: &[u16]) -> Result<()> {
    let tx = usize::from(r.tx_size);
    let (w, h) = match (TX_WIDTH.get(tx), TX_HEIGHT.get(tx)) {
        (Some(&w), Some(&h)) => (usize::from(w), usize::from(h)),
        _ => return Err(Error::Invalid("transform size")),
    };
    if r.plane > 2 || r.sec_tx_type > 3 {
        return Err(Error::Invalid("reconstruct parameters"));
    }
    if r.plane == 0 && r.sec_tx_type != 0 {
        let sp = SecondaryTx {
            tx_size: r.tx_size,
            plane_tx_type: r.tx_type,
            mode: r.y_mode,
            is_inter: false,
            sec_tx_type: r.sec_tx_type,
            most_probable_stx_set: r.most_probable_stx_set,
            bit_depth: r.bit_depth,
        };
        secondary_transform(&sp, scan_in, dequant)?;
    }
    let t = Transform2d {
        tx_size: r.tx_size,
        tx_type: r.tx_type,
        bit_depth: r.bit_depth,
        lossless: r.lossless,
        use_ddt: false,
        use_dpcm: r.use_dpcm,
        dpcm_vertical: r.dpcm_vertical,
    };
    let mut residual = vec![0i32; w * h];
    inverse_transform_2d(&t, dequant, &mut residual)?;
    let max = (1i32 << r.bit_depth.clamp(1, 16)) - 1;
    for i in 0..h {
        for j in 0..w {
            let (yy, xx) = (r.y.saturating_add(i as i32), r.x.saturating_add(j as i32));
            let v = (frame.get(yy, xx) + residual[i * w + j]).clamp(0, max);
            frame.set(yy, xx, v as u16);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::intra_mode::{D45_PRED, H_PRED, V_PRED};

    fn block(plane: u8, x: i32, y: i32, log2: u32, mode: u8) -> IntraBlock<'static> {
        IntraBlock {
            plane,
            x,
            y,
            x4: 0,
            y4: 0,
            log2_w: log2,
            log2_h: log2,
            have_left: x > 0,
            have_above: y > 0,
            num4_above_right: 0,
            num4_below_left: 0,
            mode,
            is_cfl: false,
            angle_delta: 0,
            mrl_index: 0,
            mrl_sec_index: false,
            use_dip: false,
            dip_mode: 0,
            dip_transpose: false,
            enable_intra_edge_filter: false,
            enable_ibp: false,
            filter_type_above: false,
            filter_type_left: false,
            sb_height: 64,
            mi_cols: 16,
            mi_rows: 16,
            sub_x: 1,
            sub_y: 1,
            bit_depth: 8,
            cfl: None,
            palette: None,
        }
    }

    fn recon(tx_size: u8, tx_type: u8) -> ReconBlock {
        ReconBlock {
            plane: 0,
            x: 0,
            y: 0,
            tx_size,
            tx_type,
            bit_depth: 8,
            lossless: false,
            sec_tx_type: 0,
            most_probable_stx_set: 0,
            y_mode: 0,
            use_dpcm: false,
            dpcm_vertical: false,
        }
    }

    #[test]
    fn dc_without_neighbours_is_mid_grey() {
        let mut f = Plane::new(64, 64).unwrap();
        predict_intra_block(&mut f, None, &block(0, 0, 0, 3, DC_PRED)).unwrap();
        assert_eq!(f.get(0, 0), 128);
        assert_eq!(f.get(7, 7), 128);
        assert_eq!(f.get(8, 8), 0);
    }

    #[test]
    fn edges_without_one_side_use_the_spec_constants() {
        let mut f = Plane::new(64, 64).unwrap();
        // No neighbour: V_PRED copies AboveRow = mid - 1, H_PRED copies LeftCol = mid + 1.
        predict_intra_block(&mut f, None, &block(0, 0, 0, 2, V_PRED)).unwrap();
        assert_eq!(f.get(3, 3), 127);
        predict_intra_block(&mut f, None, &block(0, 0, 0, 2, H_PRED)).unwrap();
        assert_eq!(f.get(3, 3), 129);
    }

    #[test]
    fn vertical_and_horizontal_copy_the_neighbours() {
        let mut f = Plane::new(64, 64).unwrap();
        for i in 0..8 {
            f.set(7, 8 + i, 10 + i as u16); // row above the block at (8, 8)
            f.set(8 + i, 7, 50 + i as u16); // column left of it
        }
        f.set(7, 7, 99);
        predict_intra_block(&mut f, None, &block(0, 8, 8, 2, V_PRED)).unwrap();
        assert_eq!((f.get(8, 8), f.get(11, 11)), (10, 13));
        predict_intra_block(&mut f, None, &block(0, 8, 8, 2, H_PRED)).unwrap();
        assert_eq!((f.get(8, 8), f.get(11, 11)), (50, 53));
    }

    #[test]
    fn dc_averages_both_edges() {
        let mut f = Plane::new(64, 64).unwrap();
        for i in 0..4 {
            f.set(7, 8 + i, 100);
            f.set(8 + i, 7, 200);
        }
        predict_intra_block(&mut f, None, &block(0, 8, 8, 2, DC_PRED)).unwrap();
        assert_eq!(f.get(9, 9), 150);
    }

    #[test]
    fn directional_prediction_runs_and_stays_in_range() {
        let mut f = Plane::new(64, 64).unwrap();
        for i in 0..32 {
            f.set(15, 16 + i, (i * 7) as u16);
            f.set(16 + i, 15, (i * 5) as u16);
        }
        let mut b = block(0, 16, 16, 3, D45_PRED);
        b.num4_above_right = 2;
        predict_intra_block(&mut f, None, &b).unwrap();
        assert!((0..8).all(|i| (0..8).all(|j| f.get(16 + i, 16 + j) < 256)));
        assert!(f.get(16, 16) > 0);
    }

    #[test]
    fn palette_block_reads_the_colour_map_at_the_4x4_origin() {
        let colors = [10u16, 20, 30];
        let map: Vec<u8> = (0..64).map(|i| (i % 3) as u8).collect();
        let mut f = Plane::new(64, 64).unwrap();
        let mut b = block(0, 4, 4, 2, DC_PRED);
        b.x4 = 1;
        b.y4 = 1;
        b.palette = Some(PaletteInputs { colors: &colors, color_map: &map, map_stride: 8 });
        predict_intra_block(&mut f, None, &b).unwrap();
        assert_eq!(f.get(4, 4), i32::from(colors[usize::from(map[4 * 8 + 4])]));
        assert_eq!(f.get(7, 7), i32::from(colors[usize::from(map[7 * 8 + 7])]));
    }

    #[test]
    fn cfl_needs_its_inputs_and_the_luma_plane() {
        let mut f = Plane::new(32, 32).unwrap();
        let mut b = block(1, 0, 0, 2, DC_PRED);
        b.is_cfl = true;
        assert!(predict_intra_block(&mut f, None, &b).is_err());
        b.cfl = Some(CflInputs { ds_filter_index: 0, derived_alpha: false, alpha: 0, avail_u_chroma: false, avail_l_chroma: false, sb_top: 0 });
        assert!(predict_intra_block(&mut f, None, &b).is_err());
        let luma = Plane::new(64, 64).unwrap();
        // alpha 0: the prediction is the DC value (mid grey without neighbours).
        predict_intra_block(&mut f, Some(&luma), &b).unwrap();
        assert_eq!(f.get(0, 0), 128);
    }

    #[test]
    fn hostile_parameters_are_errors() {
        let mut f = Plane::new(16, 16).unwrap();
        let mut b = block(0, 0, 0, 7, DC_PRED);
        assert!(predict_intra_block(&mut f, None, &b).is_err());
        b = block(3, 0, 0, 2, DC_PRED);
        assert!(predict_intra_block(&mut f, None, &b).is_err());
        b = block(0, 0, 0, 2, 200);
        assert!(predict_intra_block(&mut f, None, &b).is_err());
        b = block(0, i32::MAX - 1, i32::MIN + 1, 2, DC_PRED);
        // Far outside the plane: an error, no panic.
        assert!(predict_intra_block(&mut f, None, &b).is_err());
        assert!(Plane::new(0, 4).is_err());
        assert!(Plane::new(MAX_PLANE_SIDE + 1, 4).is_err());
    }

    #[test]
    fn dc_only_dct_adds_a_flat_residual() {
        let mut f = Plane::new(16, 16).unwrap();
        f.write_block(0, 0, 4, &[100u16; 16]);
        let r = recon(0, 0);
        let mut dq = [0i32; 16];
        dq[0] = 64;
        let mut expect = [0i32; 16];
        inverse_transform_2d(
            &Transform2d { tx_size: 0, tx_type: 0, bit_depth: 8, lossless: false, use_ddt: false, use_dpcm: false, dpcm_vertical: false },
            &dq,
            &mut expect,
        )
        .unwrap();
        assert!(expect[0] > 0 && expect.iter().all(|&e| e == expect[0]));
        reconstruct_block(&mut f, &r, &mut dq, &[]).unwrap();
        assert_eq!(f.get(2, 2), 100 + expect[0]);
    }

    #[test]
    fn reconstruction_clips_to_the_bit_depth() {
        let mut f = Plane::new(16, 16).unwrap();
        f.write_block(0, 0, 4, &[250u16; 16]);
        let mut dq = [0i32; 16];
        dq[0] = 4000;
        reconstruct_block(&mut f, &recon(0, 0), &mut dq, &[]).unwrap();
        assert_eq!(f.get(0, 0), 255);
        let mut g = Plane::new(16, 16).unwrap();
        g.write_block(0, 0, 4, &[5u16; 16]);
        let mut dq = [0i32; 16];
        dq[0] = -4000;
        reconstruct_block(&mut g, &recon(0, 0), &mut dq, &[]).unwrap();
        assert_eq!(g.get(3, 3), 0);
    }

    #[test]
    fn lossless_identity_transform_round_trips_small_residuals() {
        let mut f = Plane::new(16, 16).unwrap();
        f.write_block(0, 0, 4, &[100u16; 16]);
        let mut r = recon(0, 9);
        r.lossless = true;
        let mut dq = [0i32; 16];
        dq[5] = 16;
        reconstruct_block(&mut f, &r, &mut dq, &[]).unwrap();
        assert_eq!(f.get(1, 1), 100 + (16 >> 3));
        assert_eq!(f.get(0, 0), 100);
    }

    #[test]
    fn blocks_past_the_frame_edge_are_kept_in_the_padding() {
        let mut f = Plane::new(8, 8).unwrap();
        let mut dq = [0i32; 16];
        dq[0] = 64;
        let mut r = recon(0, 0);
        r.x = 6;
        r.y = 6;
        reconstruct_block(&mut f, &r, &mut dq, &[]).unwrap();
        assert!(f.get(9, 9) > 0);
        assert_eq!(f.get(200, 200), 0);
    }

    #[test]
    fn reconstruct_rejects_bad_parameters() {
        let mut f = Plane::new(16, 16).unwrap();
        let mut dq = [0i32; 16];
        assert!(reconstruct_block(&mut f, &recon(200, 0), &mut dq, &[]).is_err());
        assert!(reconstruct_block(&mut f, &recon(0, 99), &mut dq, &[]).is_err());
        let mut r = recon(0, 0);
        r.sec_tx_type = 4;
        assert!(reconstruct_block(&mut f, &r, &mut dq, &[]).is_err());
        let mut r = recon(0, 0);
        r.sec_tx_type = 1;
        assert!(reconstruct_block(&mut f, &r, &mut dq, &[]).is_err());
        assert!(reconstruct_block(&mut f, &recon(0, 0), &mut [0i32; 4], &[]).is_err());
    }
}
