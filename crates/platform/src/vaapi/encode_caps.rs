//! What a VA-API driver says it can encode (ADR 0004 phase 3, CFA4-ACCEL-G5-REMAINING-001 R2.1):
//! the encode entry point of a profile, the rate-control modes, the packed-header support (CFA4
//! writes the SPS, PPS and slice headers itself with its own bit writers, owner decision D5), the
//! reference-frame counts and the largest picture. Pure logic over the answers of
//! `vaQueryConfigEntrypoints` and `vaGetConfigAttributes`, so it is tested on every system with
//! stand-in drivers; `va::Display::encode_caps` asks the real one.

use super::ffi::{self, VAConfigAttrib, VAEntrypoint};

/// The attributes asked of every encode entry point, in this order.
pub const ASKED: [ffi::VAConfigAttribType; 5] = [
    ffi::VAConfigAttribRateControl,
    ffi::VAConfigAttribEncPackedHeaders,
    ffi::VAConfigAttribEncMaxRefFrames,
    ffi::VAConfigAttribMaxPictureWidth,
    ffi::VAConfigAttribMaxPictureHeight,
];

/// The rate-control modes CFA4's export settings map to (CQP: CRF, CBR, VBR).
pub const RATE_CONTROL_MODES: u32 = ffi::VA_RC_CQP | ffi::VA_RC_CBR | ffi::VA_RC_VBR;
/// The three headers CFA4 writes itself: the driver must accept all of them as packed data.
pub const PACKED_HEADERS: u32 = ffi::VA_ENC_PACKED_HEADER_SEQUENCE | ffi::VA_ENC_PACKED_HEADER_PICTURE | ffi::VA_ENC_PACKED_HEADER_SLICE;

/// The most the driver's answers are believed in (a bogus size would otherwise size a surface pool).
pub const MAX_PICTURE_SIDE: u32 = 16_384;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EncodeCaps {
    /// `VAEntrypointEncSlice`, or `VAEntrypointEncSliceLP` where the driver has no other.
    pub entrypoint: VAEntrypoint,
    /// The rate-control modes of [`RATE_CONTROL_MODES`] the driver has.
    pub rate_control: u32,
    /// The packed headers the driver accepts (bits of `VA_ENC_PACKED_HEADER_*`).
    pub packed_headers: u32,
    /// Reference pictures of list 0 and of list 1 (0 when the driver does not say).
    pub max_refs: (u32, u32),
    /// The largest picture the driver encodes, `None` when it does not say.
    pub max_size: Option<(u32, u32)>,
}

impl EncodeCaps {
    pub fn supports(&self, mode: u32) -> bool {
        self.rate_control & mode == mode
    }

    /// Reads the capabilities from a driver's answers: `entrypoints` of the profile and `attribs`,
    /// which asks the attributes of one entry point ([`ASKED`], same order). `Err` says why the
    /// profile cannot encode here.
    pub fn from_driver<F>(entrypoints: &[VAEntrypoint], mut attribs: F) -> Result<Self, String>
    where
        F: FnMut(VAEntrypoint) -> Result<Vec<VAConfigAttrib>, String>,
    {
        let mut why = "the driver has no encode entry point for this profile".to_string();
        // the full encoder first: it takes more tools than the low-power one
        for entry in [ffi::VAEntrypointEncSlice, ffi::VAEntrypointEncSliceLP] {
            if !entrypoints.contains(&entry) {
                continue;
            }
            match Self::of_entrypoint(entry, &attribs(entry)?) {
                Ok(caps) => return Ok(caps),
                Err(e) => why = e,
            }
        }
        Err(why)
    }

    fn of_entrypoint(entrypoint: VAEntrypoint, attribs: &[VAConfigAttrib]) -> Result<Self, String> {
        let value = |t: ffi::VAConfigAttribType| attribs.iter().find(|a| a.type_ == t).map(|a| a.value).filter(|v| *v != ffi::VA_ATTRIB_NOT_SUPPORTED);
        let rate_control = value(ffi::VAConfigAttribRateControl).unwrap_or(0) & RATE_CONTROL_MODES;
        if rate_control == 0 {
            return Err("the driver has none of the constant-QP, CBR or VBR rate controls".into());
        }
        let packed_headers = value(ffi::VAConfigAttribEncPackedHeaders).unwrap_or(0);
        if packed_headers & PACKED_HEADERS != PACKED_HEADERS {
            return Err("the driver does not accept packed sequence, picture and slice headers".into());
        }
        // list 0 in the low 16 bits, list 1 in the high 16 (va.h, VAConfigAttribEncMaxRefFrames)
        let refs = value(ffi::VAConfigAttribEncMaxRefFrames).unwrap_or(0);
        let size = match (value(ffi::VAConfigAttribMaxPictureWidth), value(ffi::VAConfigAttribMaxPictureHeight)) {
            (Some(w), Some(h)) if w > 0 && h > 0 => Some((w.min(MAX_PICTURE_SIDE), h.min(MAX_PICTURE_SIDE))),
            _ => None,
        };
        Ok(Self { entrypoint, rate_control, packed_headers, max_refs: (refs & 0xffff, refs >> 16), max_size: size })
    }

    /// Whether a `width` x `height` picture is within what the driver says it encodes (a driver
    /// that does not say takes any size: its own error then tells).
    pub fn fits(&self, width: u32, height: u32) -> bool {
        self.max_size.is_none_or(|(w, h)| width <= w && height <= h)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn attr(type_: ffi::VAConfigAttribType, value: u32) -> VAConfigAttrib {
        VAConfigAttrib { type_, value }
    }

    fn intel() -> Vec<VAConfigAttrib> {
        vec![
            attr(ffi::VAConfigAttribRateControl, ffi::VA_RC_CQP | ffi::VA_RC_CBR | ffi::VA_RC_VBR | 0x40),
            attr(ffi::VAConfigAttribEncPackedHeaders, PACKED_HEADERS | 0x8),
            attr(ffi::VAConfigAttribEncMaxRefFrames, 4 | (2 << 16)),
            attr(ffi::VAConfigAttribMaxPictureWidth, 4096),
            attr(ffi::VAConfigAttribMaxPictureHeight, 4096),
        ]
    }

    #[test]
    fn a_full_driver_is_read_through() {
        let caps = EncodeCaps::from_driver(&[ffi::VAEntrypointVLD, ffi::VAEntrypointEncSlice], |_| Ok(intel())).unwrap();
        assert_eq!(caps.entrypoint, ffi::VAEntrypointEncSlice);
        assert_eq!(caps.rate_control, RATE_CONTROL_MODES, "the ICQ bit is not one of ours");
        assert_eq!(caps.max_refs, (4, 2));
        assert_eq!(caps.max_size, Some((4096, 4096)));
        assert!(caps.supports(ffi::VA_RC_CBR) && caps.fits(3840, 2160) && !caps.fits(8192, 4320));
    }

    #[test]
    fn the_full_encoder_wins_and_the_low_power_one_is_the_fallback() {
        let mut asked = Vec::new();
        let both = [ffi::VAEntrypointEncSliceLP, ffi::VAEntrypointEncSlice];
        let caps = EncodeCaps::from_driver(&both, |e| {
            asked.push(e);
            Ok(intel())
        })
        .unwrap();
        assert_eq!((caps.entrypoint, asked), (ffi::VAEntrypointEncSlice, vec![ffi::VAEntrypointEncSlice]));
        // the full one unusable (no packed headers), the low-power one fine
        let caps = EncodeCaps::from_driver(&both, |e| {
            Ok(if e == ffi::VAEntrypointEncSlice { vec![attr(ffi::VAConfigAttribRateControl, ffi::VA_RC_CQP)] } else { intel() })
        })
        .unwrap();
        assert_eq!(caps.entrypoint, ffi::VAEntrypointEncSliceLP);
    }

    #[test]
    fn a_driver_that_cannot_do_the_job_says_why() {
        let none = EncodeCaps::from_driver(&[ffi::VAEntrypointVLD], |_| panic!("asked about a decode-only profile")).unwrap_err();
        assert!(none.contains("no encode entry point"), "{none}");
        let no_rc = EncodeCaps::from_driver(&[ffi::VAEntrypointEncSlice], |_| Ok(vec![attr(ffi::VAConfigAttribRateControl, ffi::VA_ATTRIB_NOT_SUPPORTED)]))
            .unwrap_err();
        assert!(no_rc.contains("rate control"), "{no_rc}");
        let no_headers = EncodeCaps::from_driver(&[ffi::VAEntrypointEncSlice], |_| {
            Ok(vec![attr(ffi::VAConfigAttribRateControl, ffi::VA_RC_CBR), attr(ffi::VAConfigAttribEncPackedHeaders, ffi::VA_ENC_PACKED_HEADER_SEQUENCE)])
        })
        .unwrap_err();
        assert!(no_headers.contains("packed"), "{no_headers}");
        // a failing driver call is the answer too
        assert_eq!(EncodeCaps::from_driver(&[ffi::VAEntrypointEncSlice], |_| Err("boom".into())).unwrap_err(), "boom");
    }

    #[test]
    fn missing_sizes_and_reference_counts_are_unknown_not_zero_limits() {
        let mut a = intel();
        a.retain(|x| x.type_ != ffi::VAConfigAttribMaxPictureWidth && x.type_ != ffi::VAConfigAttribEncMaxRefFrames);
        let caps = EncodeCaps::from_driver(&[ffi::VAEntrypointEncSlice], |_| Ok(a.clone())).unwrap();
        assert_eq!((caps.max_size, caps.max_refs), (None, (0, 0)));
        assert!(caps.fits(100_000, 100_000));
        // an absurd size is clamped, a zero size is no size
        let mut b = intel();
        b[3].value = u32::MAX - 1;
        b[4].value = 0;
        assert_eq!(EncodeCaps::from_driver(&[ffi::VAEntrypointEncSlice], |_| Ok(b.clone())).unwrap().max_size, None);
        b[4].value = 99_999;
        assert_eq!(EncodeCaps::from_driver(&[ffi::VAEntrypointEncSlice], |_| Ok(b.clone())).unwrap().max_size, Some((MAX_PICTURE_SIDE, MAX_PICTURE_SIDE)));
    }
}

#[cfg(all(test, target_os = "linux"))]
mod system_tests {
    /// On any machine, with or without a VA-API driver, asking never panics; without one it says why.
    #[test]
    fn asking_the_real_driver_answers_either_way() {
        for profile in [super::ffi::VAProfileH264ConstrainedBaseline, super::ffi::VAProfileH264High, super::ffi::VAProfileHEVCMain] {
            match crate::vaapi::va::encode_capabilities(profile) {
                Ok(caps) => assert!(caps.rate_control != 0),
                Err(why) => assert!(!why.is_empty()),
            }
        }
    }
}
