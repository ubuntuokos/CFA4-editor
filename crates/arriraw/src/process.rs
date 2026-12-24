//! RDD 31 processing: white balance, reconstruction (supplied by the caller), conversion to ARRI
//! Wide Gamut, exposure compensation and logarithmic encoding.
//!
//! The reconstruction (demosaicing) is not specified by the standard and not part of this crate:
//! [`develop`] takes it as a function, so the crate depends on no other CFA4 crate.

use crate::error::{Error, Result};
use crate::frame::{Cfa, Photosites};
use crate::header::Header;
use crate::tables::{LOG_PARAMS, MATRIX_ND1, MATRIX_NO_ND};

const BLACK: f32 = 256.0;
const MAX_16: f32 = 65535.0;

/// A developed picture: interleaved ARRI Wide Gamut RGB, logarithmically encoded (nominally 0..1).
#[derive(Clone, Debug, PartialEq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    /// `3 * width * height` values, row by row.
    pub rgb: Vec<f32>,
}

/// The parameters of the processing chain.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ProcessParams {
    /// White balance factors for red, green, blue (green is 1.0).
    pub wb: [f32; 3],
    /// Sensor RGB to ARRI Wide Gamut, rows of the 3 x 3 matrix.
    pub matrix: [[f32; 3]; 3],
    /// Exposure index (one of the table entries, 160 to 1600).
    pub exposure_index: u32,
}

/// The conversion matrix for a colour temperature (RDD 31 section 5.4): the table entry, or the
/// interpolation in 1/CCT between two entries. `nd_filter` selects the table for an ALEXA Studio
/// ND Type 1 filter. Colour temperatures outside 2000 to 11000 K are refused.
pub fn matrix_for_cct(cct: u32, nd_filter: bool) -> Result<[[f32; 3]; 3]> {
    let table: &[(u32, [f64; 9])] = if nd_filter { &MATRIX_ND1 } else { &MATRIX_NO_ND };
    let (Some(first), Some(last)) = (table.first(), table.last()) else { return Err(Error::Invalid("matrix table")) };
    if cct < first.0 || cct > last.0 {
        return Err(Error::Unsupported { what: "colour temperature", value: u64::from(cct) });
    }
    let hi = table.iter().position(|e| e.0 >= cct).unwrap_or(table.len() - 1);
    let (Some(e2), Some(e1)) = (table.get(hi), table.get(hi.saturating_sub(1))) else { return Err(Error::Invalid("matrix table")) };
    let m = if e2.0 == cct || hi == 0 {
        e2.1
    } else {
        let inv = |c: u32| 1.0 / f64::from(c);
        let a = (inv(cct) - inv(e1.0)) / (inv(e2.0) - inv(e1.0));
        let mut m = [0f64; 9];
        for (i, v) in m.iter_mut().enumerate() {
            *v = (1.0 - a) * e1.1.get(i).copied().unwrap_or(0.0) + a * e2.1.get(i).copied().unwrap_or(0.0);
        }
        m
    };
    let f = |i: usize| m.get(i).copied().unwrap_or(0.0) as f32;
    Ok([[f(0), f(1), f(2)], [f(3), f(4), f(5)], [f(6), f(7), f(8)]])
}

/// The logarithmic encoding parameters `cut, a, b, c, d, e, f` of an exposure index (section 5.6).
pub fn log_params(exposure_index: u32) -> Result<[f64; 7]> {
    LOG_PARAMS.iter().find(|e| e.0 == exposure_index).map(|e| e.1).ok_or(Error::Unsupported { what: "exposure index", value: u64::from(exposure_index) })
}

impl ProcessParams {
    /// The parameters recorded in a file header: the white balance factors and exposure index of
    /// the Image Content subheader, and its colour matrix (or, where it is unset, the table matrix
    /// for the recorded colour temperature and ND filter).
    pub fn from_header(h: &Header) -> Result<Self> {
        let c = &h.content;
        match c.color_processing_version {
            Some(4) => {}
            Some(v) => return Err(Error::Unsupported { what: "colour processing version", value: u64::from(v) }),
            None => return Err(Error::Missing("colour processing version")),
        }
        if c.white_balance_baked == Some(true) {
            return Err(Error::Unsupported { what: "white balance baked into the data", value: 1 });
        }
        let wb = c.white_balance.ok_or(Error::Missing("white balance factors"))?;
        if wb.iter().any(|&k| !(k > 0.0 && k <= 64.0)) {
            return Err(Error::Invalid("white balance factors"));
        }
        let exposure_index = c.exposure_index.ok_or(Error::Missing("exposure index"))?;
        log_params(exposure_index)?;
        let header_matrix = c.color_matrix.filter(|m| m.iter().any(|&v| v != 0.0));
        let matrix = match header_matrix {
            // the matrix is 3 rows of 4; the first three columns are the conversion matrix
            Some(m) => [[m[0], m[1], m[2]], [m[4], m[5], m[6]], [m[8], m[9], m[10]]],
            None => {
                let cct = c.white_balance_cct.ok_or(Error::Missing("colour matrix and colour temperature"))?;
                matrix_for_cct(cct, h.lens.nd_filter_type == Some(1))?
            }
        };
        Ok(ProcessParams { wb, matrix, exposure_index })
    }
}

/// Logarithmic encoding of a relative exposure value (section 5.6).
pub fn log_encode(v_ev: f64, p: &[f64; 7]) -> f64 {
    let [cut, a, b, c, d, e, f] = *p;
    if v_ev > cut { c * (a * v_ev + b).log10() + d } else { e * v_ev + f }
}

/// Run the chain on `ph`: white balance, `demosaic`, conversion, exposure, logarithmic encoding,
/// then crop to the active area.
///
/// `demosaic(plane, width, height, cfa)` receives the white balanced photosite plane (16-bit
/// scale, black level 256) and returns interleaved RGB (`3 * width * height` values) on the same
/// scale. Only 16-bit linear data (12-bit AL) is handled: the standard defines the black level and
/// scale only for it.
pub fn develop<F>(ph: &Photosites, params: &ProcessParams, demosaic: F) -> Result<Image>
where
    F: FnOnce(&[f32], usize, usize, Cfa) -> Vec<f32>,
{
    if ph.linear_bits != 16 {
        return Err(Error::Unsupported { what: "photosite bit depth", value: u64::from(ph.linear_bits) });
    }
    let (w, h) = (ph.width as usize, ph.height as usize);
    let n = w.checked_mul(h).ok_or(Error::Invalid("picture size"))?;
    if ph.samples.len() != n {
        return Err(Error::Invalid("photosite count"));
    }
    let lp = log_params(params.exposure_index)?;
    let a = ph.active;
    let (x0, y0) = (a.left as usize, a.top as usize);
    let (aw, ah) = (a.width as usize, a.height as usize);
    if aw == 0 || ah == 0 || x0.checked_add(aw).is_none_or(|x| x > w) || y0.checked_add(ah).is_none_or(|y| y > h) {
        return Err(Error::Invalid("active area"));
    }

    // white balance on the photosites: red and blue are scaled about the black level
    let mut plane = Vec::with_capacity(n);
    for (i, &s) in ph.samples.iter().enumerate() {
        let k = params.wb.get(usize::from(ph.cfa.color(i % w, i / w))).copied().unwrap_or(1.0);
        plane.push((s as f32 - BLACK) * k + BLACK);
    }
    let rgb = demosaic(&plane, w, h, ph.cfa);
    if rgb.len() != n.checked_mul(3).ok_or(Error::Invalid("picture size"))? {
        return Err(Error::Invalid("demosaiced picture size"));
    }

    let m = &params.matrix;
    let scale = f64::from(0.18f32 * params.exposure_index as f32 / 4.0) / f64::from(MAX_16);
    let mut out = Vec::with_capacity(aw * ah * 3);
    for y in y0..y0 + ah {
        for x in x0..x0 + aw {
            let i = (y * w + x) * 3;
            let (Some(&r), Some(&g), Some(&b)) = (rgb.get(i), rgb.get(i + 1), rgb.get(i + 2)) else {
                return Err(Error::Invalid("demosaiced picture size"));
            };
            let (r, g, b) = (r - BLACK, g - BLACK, b - BLACK);
            for row in m {
                let v = row[0] * r + row[1] * g + row[2] * b;
                let v_ev = f64::from(v) * scale;
                // negative or non-finite exposure (out of gamut) stays on the linear segment
                let enc = log_encode(if v_ev.is_finite() { v_ev } else { 0.0 }, &lp);
                out.push(enc as f32);
            }
        }
    }
    Ok(Image { width: a.width, height: a.height, rgb: out })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::{decode_ari, photosites_from_packed};
    use crate::header::testing::{Spec, build};
    use crate::header::{Rect, parse_header};
    use crate::unpack::Packing;

    const IDENTITY: [[f32; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

    fn flat(rgb_value: f32) -> impl FnOnce(&[f32], usize, usize, Cfa) -> Vec<f32> {
        move |_, w, h, _| vec![rgb_value; w * h * 3]
    }

    fn photosites(w: u32, h: u32, v: u32) -> Photosites {
        let r = Rect { left: 0, top: 0, width: w, height: h };
        Photosites { width: w, height: h, cfa: Cfa::Grbg, active: r, full: r, linear_bits: 16, samples: vec![v; (w * h) as usize] }
    }

    #[test]
    fn middle_grey_at_ei_800_is_logc_0_391() {
        // a sensor value of 583.675 is relative exposure 0.18 at EI 800
        let p = ProcessParams { wb: [1.0; 3], matrix: IDENTITY, exposure_index: 800 };
        let img = develop(&photosites(2, 2, 0), &p, flat(583.675)).unwrap();
        for v in img.rgb {
            assert!((v - 0.391).abs() < 0.001, "{v}");
        }
    }

    #[test]
    fn black_and_continuity_at_the_cut() {
        let p = ProcessParams { wb: [1.0; 3], matrix: IDENTITY, exposure_index: 800 };
        let img = develop(&photosites(2, 2, 0), &p, flat(256.0)).unwrap();
        assert!((img.rgb[0] - 0.092809).abs() < 1e-6);
        for ei in [160u32, 200, 250, 320, 400, 500, 640, 800, 1000, 1280, 1600] {
            let lp = log_params(ei).unwrap();
            let cut = lp[0];
            let lo = log_encode(cut, &lp);
            let hi = log_encode(cut + 1e-9, &lp);
            assert!((lo - hi).abs() < 1e-4, "EI {ei}: {lo} vs {hi}");
        }
    }

    #[test]
    fn matrix_table_and_interpolation() {
        let m = matrix_for_cct(5600, false).unwrap();
        assert_eq!(m[0], [1.176639, -0.119021, -0.057618]);
        let nd = matrix_for_cct(5600, true).unwrap();
        assert_eq!(nd[2], [0.074584, -0.351141, 1.276557]);
        // between 5100 and 5600 the result lies between the two rows
        let mid = matrix_for_cct(5300, false).unwrap();
        assert!(mid[0][0] > 1.169736 && mid[0][0] < 1.176639);
        // rows of the table sum near one (neutral stays neutral)
        for cct in [2000, 3200, 5600, 11000] {
            for row in matrix_for_cct(cct, false).unwrap() {
                assert!((row.iter().sum::<f32>() - 1.0).abs() < 0.01);
            }
        }
        assert!(matrix_for_cct(1999, false).is_err());
        assert!(matrix_for_cct(11001, true).is_err());
        assert!(log_params(123).is_err());
    }

    #[test]
    fn white_balance_scales_red_and_blue_about_black() {
        let p = ProcessParams { wb: [2.0, 1.0, 3.0], matrix: IDENTITY, exposure_index: 800 };
        let mut seen = Vec::new();
        let _ = develop(&photosites(2, 2, 356), &p, |plane, w, h, cfa| {
            seen = plane.to_vec();
            assert_eq!(cfa, Cfa::Grbg);
            vec![256.0; w * h * 3]
        })
        .unwrap();
        // GRBG: G R / B G
        assert_eq!(seen, vec![356.0, 456.0, 556.0, 356.0]);
    }

    #[test]
    fn crop_and_bad_demosaic_output() {
        let mut ph = photosites(4, 4, 300);
        ph.active = Rect { left: 1, top: 1, width: 2, height: 3 };
        let p = ProcessParams { wb: [1.0; 3], matrix: IDENTITY, exposure_index: 800 };
        let img = develop(&ph, &p, flat(300.0)).unwrap();
        assert_eq!((img.width, img.height, img.rgb.len()), (2, 3, 18));
        assert!(develop(&ph, &p, |_, _, _, _| vec![0.0; 5]).is_err());
        ph.active = Rect { left: 3, top: 0, width: 2, height: 1 };
        assert!(develop(&ph, &p, flat(0.0)).is_err());
        let mut ph18 = photosites(2, 2, 0);
        ph18.linear_bits = 18;
        assert_eq!(develop(&ph18, &p, flat(0.0)), Err(Error::Unsupported { what: "photosite bit depth", value: 18 }));
    }

    #[test]
    fn params_from_a_header() {
        let h = parse_header(&build(&Spec::default())).unwrap();
        let p = ProcessParams::from_header(&h).unwrap();
        assert_eq!(p.exposure_index, 800);
        assert_eq!(p.matrix, matrix_for_cct(5600, false).unwrap());
        let mut m = [0f32; 12];
        m[0] = 1.0;
        m[5] = 1.0;
        m[10] = 1.0;
        m[3] = 7.0; // offset column, ignored
        let h = parse_header(&build(&Spec { matrix: Some(m), ..Spec::default() })).unwrap();
        assert_eq!(ProcessParams::from_header(&h).unwrap().matrix, IDENTITY);
        let h = parse_header(&build(&Spec { nd_filter: 1, ..Spec::default() })).unwrap();
        assert_eq!(ProcessParams::from_header(&h).unwrap().matrix, matrix_for_cct(5600, true).unwrap());
        let h = parse_header(&build(&Spec { ei: 123, ..Spec::default() })).unwrap();
        assert!(ProcessParams::from_header(&h).is_err());
        let h = parse_header(&build(&Spec { wb: [0.0, 1.0, 1.0], ..Spec::default() })).unwrap();
        assert!(ProcessParams::from_header(&h).is_err());
    }

    #[test]
    fn file_to_picture_with_the_cfa4_demosaicer() {
        use cfa4_dng::demosaic::{Pattern, demosaic};
        let spec = Spec::default();
        // a flat grey field: the AL code of 583 is below 1024, so it is stored as is
        let f = crate::frame::tests::make_ari(&spec, |_| 583);
        let (h, ph) = decode_ari(&f).unwrap();
        let mut p = ProcessParams::from_header(&h).unwrap();
        p.wb = [1.0; 3];
        p.matrix = IDENTITY;
        let img = develop(&ph, &p, |plane, w, hh, cfa| {
            let pat = Pattern { rows: 2, cols: 2, colors: cfa.block().to_vec() };
            demosaic(plane, w, hh, &pat)
        })
        .unwrap();
        assert_eq!((img.width, img.height), (16, 8));
        for v in &img.rgb {
            assert!((v - 0.391).abs() < 0.002, "{v}");
        }
        let _ = photosites_from_packed;
        let _ = Packing::Packed12;
    }
}
