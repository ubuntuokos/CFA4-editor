//! The pure parts of a neural job (plan CFA4-TECH-INTEL-TSNC-001, 16.3, P4-4): which encoder parameters belong to which
//! backend, the conventional template derived for the KTX2 fallback, the fallback variants taken from its result, and
//! the NNTC CPU decode read back as an image for the quality measurement. Nothing here touches the cache or the store.

use std::collections::BTreeMap;

use cfa4_texture_ktx::quality::Image;
use cfa4_texture_model::{BackendKind, FallbackFormat, FallbackVariant, Manifest, ParamValue};

use crate::OrchError;

/// Encoder parameters that start with this prefix belong to the KTX2 fallback (`fallback.encode`, `fallback.quality` ...),
/// the others to NNTC (`c0`, `c1`, `rounds`, `jobs`). Both backends refuse a parameter they do not know, so a typo fails.
pub const FALLBACK_PREFIX: &str = "fallback.";

/// Splits the template's encoder parameters into (NNTC, KTX2 fallback); the prefix is removed from the second.
#[must_use]
pub fn split_params(all: &BTreeMap<String, ParamValue>) -> (BTreeMap<String, ParamValue>, BTreeMap<String, ParamValue>) {
    let mut nntc = BTreeMap::new();
    let mut ktx = BTreeMap::new();
    for (k, v) in all {
        match k.strip_prefix(FALLBACK_PREFIX) {
            Some(rest) => ktx.insert(rest.to_owned(), v.clone()),
            None => nntc.insert(k.clone(), v.clone()),
        };
    }
    (nntc, ktx)
}

/// The template of the conventional (KTX2) job that makes the fallback.
#[must_use]
pub fn ktx_template(neural: &Manifest, ktx_params: BTreeMap<String, ParamValue>) -> Manifest {
    let mut t = neural.clone();
    t.backend_kind = BackendKind::Conventional;
    t.encoder_parameters = ktx_params;
    t.fallback_variants.clear();
    t
}

/// The template of the NNTC job: its own parameters and the validated fallback files of the conventional result.
#[must_use]
pub fn nntc_template(neural: &Manifest, nntc_params: BTreeMap<String, ParamValue>, fallbacks: Vec<FallbackVariant>) -> Manifest {
    let mut t = neural.clone();
    t.encoder_parameters = nntc_params;
    t.fallback_variants = fallbacks;
    t
}

/// The fallback variants of a conventional KTX2 result: one per source, in the format its backend id names.
///
/// # Errors
/// [`OrchError::Invalid`] for a backend id that is not a KTX2 format, or a texture that is not per source.
pub fn fallback_variants(conventional: &Manifest) -> Result<Vec<FallbackVariant>, OrchError> {
    let format = match conventional.backend_id.as_str() {
        "ktx2-uastc" => FallbackFormat::Ktx2Uastc,
        "ktx2-etc1s" => FallbackFormat::Ktx2Etc1s,
        "ktx2-astc-4x4" => FallbackFormat::Astc4x4,
        "ktx2-astc-6x6" => FallbackFormat::Astc6x6,
        other => return Err(OrchError::Invalid(format!("`{other}` is not a conventional fallback format"))),
    };
    conventional
        .textures
        .iter()
        .map(|t| {
            let source_index = t.source_index.ok_or_else(|| OrchError::Invalid("a fallback texture is not per source".into()))?;
            Ok(FallbackVariant { format, source_index: Some(source_index), payload_uri: t.payload_uri.clone(), payload_hash: t.payload_hash.clone() })
        })
        .collect()
}

/// Reads a binary PPM (`P6`, 8 bits) as written by the NNTC reference decoder.
///
/// # Errors
/// A message for anything else, or a body whose length does not match the header.
pub fn read_ppm(bytes: &[u8]) -> Result<Image, String> {
    let mut at = 0usize;
    let mut token = || -> Option<&str> {
        while bytes.get(at).is_some_and(u8::is_ascii_whitespace) {
            at += 1;
        }
        let start = at;
        while bytes.get(at).is_some_and(|b| !b.is_ascii_whitespace()) {
            at += 1;
        }
        std::str::from_utf8(bytes.get(start..at)?).ok()
    };
    if token() != Some("P6") {
        return Err("not a P6 image".into());
    }
    let width: usize = token().and_then(|t| t.parse().ok()).ok_or("bad width")?;
    let height: usize = token().and_then(|t| t.parse().ok()).ok_or("bad height")?;
    if token() != Some("255") {
        return Err("only 8-bit images".into());
    }
    let body = bytes.get(at + 1..).ok_or("no pixel data")?;
    if width == 0 || height == 0 || Some(body.len()) != width.checked_mul(height).and_then(|n| n.checked_mul(3)) {
        return Err("the pixel data does not match the header".into());
    }
    Ok(Image { width, height, channels: 3, data: body.to_vec() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parameters_split_by_prefix() {
        let all: BTreeMap<String, ParamValue> = [
            ("c0".to_owned(), ParamValue::Int(2)),
            ("fallback.encode".to_owned(), ParamValue::Text("astc".into())),
            ("fallback.block".to_owned(), ParamValue::Text("6x6".into())),
        ]
        .into();
        let (nntc, ktx) = split_params(&all);
        assert_eq!(nntc.keys().collect::<Vec<_>>(), ["c0"]);
        assert_eq!(ktx.keys().collect::<Vec<_>>(), ["block", "encode"]);
    }

    #[test]
    fn a_ppm_is_read_back_and_a_damaged_one_is_refused() {
        let mut p = b"P6\n2 1\n255\n".to_vec();
        p.extend([1, 2, 3, 4, 5, 6]);
        let img = read_ppm(&p).unwrap();
        assert_eq!((img.width, img.height, img.channels, img.data.len()), (2, 1, 3, 6));
        for bad in [&p[..p.len() - 1], b"P5\n2 1\n255\n123456", b"P6\n0 1\n255\n", b"P6\n2 1\n65535\n123456", b""] {
            assert!(read_ppm(bad).is_err());
        }
    }
}
