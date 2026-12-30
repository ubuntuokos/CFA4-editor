//! ISDCF-11: the signalling and limits of an HDR DCP (DCI HDR Addendum 1.2.2, sections 6.1, 7.2 and
//! 7.3) and the recognition of a P-HFR picture track file (ISDCF "Proposed High Frame Rate DCP",
//! 2012). Data and pure functions; no I/O. P-HFR is only recognised: nothing here writes it.
//!
//! Frame rates are exact rationals (`num/den` edit units per second); nothing here uses f64.

use crate::{ExtensionProperty, Rational};

/// The `TransferCharacteristic` label of an HDR picture track file (ST 2084; Addendum 7.2).
pub const TRANSFER_ST2084: [u8; 16] = [0x06, 0x0E, 0x2B, 0x34, 0x04, 0x01, 0x01, 0x0D, 0x04, 0x01, 0x01, 0x01, 0x01, 0x0A, 0x00, 0x00];

/// The `PictureEssenceCoding` label of a 2K P-HFR JPEG 2000 codestream (class 14, ISDCF 2012 section 2.2).
pub const PHFR_2K: [u8; 16] = [0x06, 0x0E, 0x2B, 0x34, 0x04, 0x01, 0x01, 0x0D, 0x0E, 0x16, 0x02, 0x02, 0x03, 0x01, 0x01, 0x03];
/// The 4K P-HFR label: defined by the registrar but "not used in this document".
pub const PHFR_4K: [u8; 16] = [0x06, 0x0E, 0x2B, 0x34, 0x04, 0x01, 0x01, 0x0D, 0x0E, 0x16, 0x02, 0x02, 0x03, 0x01, 0x01, 0x04];

/// The `Name` of the `ExtensionMetadata` that signals an HDR composition (Addendum Table 4).
pub const METADATA_NAME: &str = "Image Encoding Parameters";
/// The `scope` attribute of that `ExtensionMetadata`.
pub const METADATA_SCOPE: &str = "http://www.dcimovies.com/schemas/2018/HDR-Metadata";
/// The property that names the transfer function, and its only HDR value.
pub const PROPERTY_EOTF: &str = "EOTF";
pub const VALUE_ST2084: &str = "ST 2084";

/// What a composition's `ExtensionMetadata` says about HDR.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CplFlag {
    /// No `Image Encoding Parameters` metadata.
    Absent,
    /// `EOTF` = `ST 2084`.
    St2084,
    /// The metadata is there but `EOTF` is missing, empty or another value (the text found).
    Other(Option<String>),
}

/// The HDR flag of a composition's `ExtensionMetadata` properties (Addendum Table 4).
#[must_use]
pub fn cpl_flag(properties: &[ExtensionProperty]) -> CplFlag {
    let mut present = false;
    for p in properties.iter().filter(|p| p.metadata.trim() == METADATA_NAME) {
        present = true;
        if p.name.trim() == PROPERTY_EOTF {
            return if p.value.trim() == VALUE_ST2084 { CplFlag::St2084 } else { CplFlag::Other(Some(p.value.trim().to_string())) };
        }
    }
    if present { CplFlag::Other(None) } else { CplFlag::Absent }
}

/// The edit rates (edit units per second) an HDR DCDM may have (Addendum Table 2). 3D HDR is
/// "reserved": its list is the one of the table and nothing more is allowed.
#[must_use]
pub fn edit_rates(four_k: bool, stereo: bool) -> &'static [i64] {
    match (four_k, stereo) {
        (false, false) => &[24, 48, 60, 96, 120],
        (true, false) | (false, true) => &[24, 48, 60],
        (true, true) => &[],
    }
}

/// The largest sizes, in bytes, of one HDR codestream (Addendum Table 5): the whole codestream,
/// component 1, and components 2 and 3 together; `None` when the rate is not a positive integer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CodestreamLimits {
    pub total: u64,
    pub component_1: u64,
    pub components_2_3: u64,
}

/// `floor(56 250 000 / R)` and the other three quotients of Table 5; stereoscopic halves them.
#[must_use]
pub fn codestream_limits(rate: Rational, stereo: bool) -> Option<CodestreamLimits> {
    if rate.num <= 0 || rate.den <= 0 {
        return None;
    }
    let (n, d) = (u128::try_from(rate.num).ok()?, u128::try_from(rate.den).ok()?);
    // floor(X / (n/d)) = floor(X * d / n), exactly
    let q = |x: u128| u64::try_from(x * d / n).ok();
    let (whole, rest) = if stereo { (28_125_000, 14_062_500) } else { (56_250_000, 28_125_000) };
    Some(CodestreamLimits { total: q(whole)?, component_1: q(whole)?, components_2_3: q(rest)? })
}

/// The kind of P-HFR picture a `PictureEssenceCoding` label names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phfr {
    /// The 2K label, the one the document proposes.
    K2,
    /// The 4K label, defined but unused.
    K4,
}

/// Recognises a P-HFR picture by its `PictureEssenceCoding` label.
#[must_use]
pub fn phfr_label(coding: &[u8; 16]) -> Option<Phfr> {
    if *coding == PHFR_2K {
        Some(Phfr::K2)
    } else if *coding == PHFR_4K {
        Some(Phfr::K4)
    } else {
        None
    }
}

/// What is wrong with the rates of a P-HFR stereoscopic picture track file (ISDCF 2012 sections
/// 2.3 and 2.4): the edit rate is 48, 50 or 60 and the `SampleRate` is twice it. Empty when fine.
#[must_use]
pub fn phfr_rate_problems(edit_rate: Rational, sample_rate: Rational) -> Vec<String> {
    let mut out: Vec<String> = phfr_edit_rate_problem(edit_rate).into_iter().collect();
    let doubled = Rational { num: edit_rate.num.saturating_mul(2), den: edit_rate.den };
    if !rational_eq(sample_rate, doubled) {
        out.push(format!("the SampleRate {sample_rate} is not twice the edit rate {edit_rate}"));
    }
    out
}

/// What is wrong with the edit rate of a P-HFR composition (ISDCF 2012 section 2.4): it is 48, 50 or 60.
#[must_use]
pub fn phfr_edit_rate_problem(edit_rate: Rational) -> Option<String> {
    let whole = (edit_rate.den > 0 && edit_rate.num % edit_rate.den == 0).then(|| edit_rate.num / edit_rate.den);
    (!matches!(whole, Some(48 | 50 | 60))).then(|| format!("the edit rate {edit_rate} is not 48, 50 or 60"))
}

fn rational_eq(a: Rational, b: Rational) -> bool {
    a.den != 0 && b.den != 0 && i128::from(a.num) * i128::from(b.den) == i128::from(b.num) * i128::from(a.den)
}

#[cfg(test)]
mod tests;
