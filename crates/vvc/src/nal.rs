//! NAL units and access units (ITU-T H.266 § 7.3.1.2, § 7.4.2.4.3, Table 5).

use cfa4_bitstream::{annexb_nals, length_prefixed_nals};

use crate::{Error, Result};

/// `nal_unit_type` (Table 5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NalType {
    Trail,
    Stsa,
    Radl,
    Rasl,
    IdrWRadl,
    IdrNLp,
    Cra,
    Gdr,
    Opi,
    Dci,
    Vps,
    Sps,
    Pps,
    PrefixAps,
    SuffixAps,
    PictureHeader,
    Aud,
    EndOfSequence,
    EndOfBitstream,
    PrefixSei,
    SuffixSei,
    FillerData,
    /// Reserved (VCL 4..=6, 11; non-VCL 26, 27).
    Reserved(u8),
    /// Unspecified 28..=31.
    Unspecified(u8),
}

impl NalType {
    pub fn from_code(code: u8) -> NalType {
        match code {
            0 => NalType::Trail,
            1 => NalType::Stsa,
            2 => NalType::Radl,
            3 => NalType::Rasl,
            7 => NalType::IdrWRadl,
            8 => NalType::IdrNLp,
            9 => NalType::Cra,
            10 => NalType::Gdr,
            12 => NalType::Opi,
            13 => NalType::Dci,
            14 => NalType::Vps,
            15 => NalType::Sps,
            16 => NalType::Pps,
            17 => NalType::PrefixAps,
            18 => NalType::SuffixAps,
            19 => NalType::PictureHeader,
            20 => NalType::Aud,
            21 => NalType::EndOfSequence,
            22 => NalType::EndOfBitstream,
            23 => NalType::PrefixSei,
            24 => NalType::SuffixSei,
            25 => NalType::FillerData,
            28..=31 => NalType::Unspecified(code),
            c => NalType::Reserved(c),
        }
    }

    /// The 5-bit code.
    pub fn code(self) -> u8 {
        match self {
            NalType::Trail => 0,
            NalType::Stsa => 1,
            NalType::Radl => 2,
            NalType::Rasl => 3,
            NalType::IdrWRadl => 7,
            NalType::IdrNLp => 8,
            NalType::Cra => 9,
            NalType::Gdr => 10,
            NalType::Opi => 12,
            NalType::Dci => 13,
            NalType::Vps => 14,
            NalType::Sps => 15,
            NalType::Pps => 16,
            NalType::PrefixAps => 17,
            NalType::SuffixAps => 18,
            NalType::PictureHeader => 19,
            NalType::Aud => 20,
            NalType::EndOfSequence => 21,
            NalType::EndOfBitstream => 22,
            NalType::PrefixSei => 23,
            NalType::SuffixSei => 24,
            NalType::FillerData => 25,
            NalType::Reserved(c) | NalType::Unspecified(c) => c,
        }
    }

    /// Coded slice NAL unit (codes 0 to 11, including the reserved VCL codes).
    pub fn is_vcl(self) -> bool {
        self.code() <= 11
    }

    /// IDR, CRA or GDR: decoding can start here.
    pub fn is_random_access(self) -> bool {
        matches!(self, NalType::IdrWRadl | NalType::IdrNLp | NalType::Cra | NalType::Gdr)
    }
}

/// The two-byte NAL unit header (§ 7.3.1.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NalHeader {
    pub nal_type: NalType,
    pub layer_id: u8,
    /// `nuh_temporal_id_plus1 - 1`.
    pub temporal_id: u8,
}

impl NalHeader {
    /// Parse and validate the header of one NAL unit (without start code).
    pub fn parse(nal: &[u8]) -> Result<NalHeader> {
        let (Some(&b0), Some(&b1)) = (nal.first(), nal.get(1)) else { return Err(Error::Truncated("NAL unit header")) };
        // forbidden_zero_bit and nuh_reserved_zero_bit
        if b0 & 0xC0 != 0 {
            return Err(Error::Invalid("NAL unit header: reserved bits"));
        }
        let tid_plus1 = b1 & 7;
        if tid_plus1 == 0 {
            return Err(Error::Invalid("nuh_temporal_id_plus1 is 0"));
        }
        let nal_type = NalType::from_code(b1 >> 3);
        // IRAP and GDR pictures have TemporalId 0 (§ 7.4.2.2)
        if nal_type.is_random_access() && tid_plus1 != 1 {
            return Err(Error::Invalid("IRAP/GDR NAL unit with TemporalId above 0"));
        }
        Ok(NalHeader { nal_type, layer_id: b0 & 0x3F, temporal_id: tid_plus1 - 1 })
    }
}

/// One access unit: its NAL units (without start codes, escaped payloads as in the stream).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AccessUnit<'a> {
    pub nals: Vec<&'a [u8]>,
}

impl AccessUnit<'_> {
    /// Whether decoding can start at this access unit.
    pub fn is_random_access(&self) -> bool {
        is_random_access(&self.nals)
    }
    /// Whether no later picture refers to this one.
    pub fn is_disposable(&self) -> bool {
        is_disposable(&self.nals)
    }
}

/// The flags the first payload byte of a slice or picture header holds:
/// `(picture_header_in_slice_header, ph_non_ref_pic_flag)`; for a picture header NAL the first
/// is false. The picture header syntax starts `ph_gdr_or_irap_pic_flag`, `ph_non_ref_pic_flag`
/// (§ 7.3.2.7); in a slice header it follows `sh_picture_header_in_slice_header_flag` (§ 7.3.7.1).
/// The first payload byte cannot be an emulation-prevention byte.
fn picture_flags(nal: &[u8], h: &NalHeader) -> Option<(bool, bool)> {
    let b = *nal.get(2)?;
    match h.nal_type {
        NalType::PictureHeader => Some((false, b & 0x40 != 0)),
        t if t.is_vcl() => Some((b & 0x80 != 0, b & 0x20 != 0)),
        _ => None,
    }
}

/// Split NAL units into access units (§ 7.4.2.4.3; single-layer streams, and layered streams
/// whose layers come in increasing `nuh_layer_id` order). A new access unit starts at an access
/// unit delimiter; at a NAL unit that must precede the first slice of a picture (OPI, DCI, VPS,
/// SPS, PPS, prefix APS, picture header, prefix SEI) once a coded slice of the same or a higher
/// layer was seen; and at a slice with `sh_picture_header_in_slice_header_flag` set after such a
/// slice. NAL units that fail the header check stay with the current access unit. The result is
/// `(first, end)` index ranges into `nals`; only the first three bytes of each NAL unit are read,
/// so truncated copies of the NAL units give the same answer.
pub fn access_unit_ranges(nals: &[&[u8]]) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = Vec::new();
    let mut first = 0usize;
    let mut max_vcl_layer: Option<u8> = None;
    for (i, nal) in nals.iter().enumerate() {
        if let Ok(h) = NalHeader::parse(nal) {
            let seen = max_vcl_layer.is_some_and(|l| h.layer_id <= l);
            let starts = match h.nal_type {
                NalType::Aud => true,
                NalType::Opi | NalType::Dci | NalType::Vps | NalType::Sps | NalType::Pps | NalType::PrefixAps | NalType::PictureHeader | NalType::PrefixSei => {
                    seen
                }
                t if t.is_vcl() => seen && picture_flags(nal, &h).is_some_and(|(in_sh, _)| in_sh),
                _ => false,
            };
            if starts && i > first {
                out.push((first, i));
                first = i;
                max_vcl_layer = None;
            }
            if h.nal_type.is_vcl() {
                max_vcl_layer = Some(max_vcl_layer.map_or(h.layer_id, |l| l.max(h.layer_id)));
            }
        }
    }
    if nals.len() > first {
        out.push((first, nals.len()));
    }
    out
}

/// [`access_unit_ranges`] as lists of NAL units.
pub fn split_access_units<'a>(nals: &[&'a [u8]]) -> Vec<AccessUnit<'a>> {
    access_unit_ranges(nals).into_iter().map(|(a, b)| AccessUnit { nals: nals.get(a..b).unwrap_or(&[]).to_vec() }).collect()
}

/// The access units of an Annex B byte stream (borrowing from it).
pub fn annexb_access_units(data: &[u8]) -> Vec<AccessUnit<'_>> {
    split_access_units(&annexb_nals(data))
}

/// Whether the NAL units of one access unit contain an IDR, CRA or GDR picture.
pub fn is_random_access(nals: &[&[u8]]) -> bool {
    nals.iter().any(|n| NalHeader::parse(n).is_ok_and(|h| h.nal_type.is_random_access()))
}

/// Whether the picture of the access unit is marked as not used for reference
/// (`ph_non_ref_pic_flag`, § 7.4.3.8). False when the flag cannot be read.
pub fn is_disposable(nals: &[&[u8]]) -> bool {
    for n in nals {
        let Ok(h) = NalHeader::parse(n) else { continue };
        match (h.nal_type, picture_flags(n, &h)) {
            (NalType::PictureHeader, Some((_, non_ref))) => return non_ref,
            (t, Some((true, non_ref))) if t.is_vcl() => return non_ref,
            _ => {}
        }
    }
    false
}

/// Convert one length-prefixed sample (`LengthSizeMinusOne + 1` bytes of length) to Annex B
/// (4-byte start codes), prepending `parameter_sets` (NAL units) when `with_params`.
pub fn length_prefixed_to_annexb(sample: &[u8], length_size: usize, parameter_sets: &[Vec<u8>], with_params: bool) -> Result<Vec<u8>> {
    let nals = length_prefixed_nals(sample, length_size)?;
    let mut out = Vec::with_capacity(sample.len().saturating_add(64));
    if with_params {
        for p in parameter_sets {
            out.extend_from_slice(&[0, 0, 0, 1]);
            out.extend_from_slice(p);
        }
    }
    for n in nals {
        out.extend_from_slice(&[0, 0, 0, 1]);
        out.extend_from_slice(n);
    }
    Ok(out)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A NAL unit: header for type `ty` (layer 0, TemporalId 0) and `payload`.
    pub(crate) fn nal(ty: u8, payload: &[u8]) -> Vec<u8> {
        let mut v = vec![0x00, (ty << 3) | 1];
        v.extend_from_slice(payload);
        v
    }

    fn stream(nals: &[Vec<u8>]) -> Vec<u8> {
        let mut s = Vec::new();
        for n in nals {
            s.extend_from_slice(&[0, 0, 0, 1]);
            s.extend_from_slice(n);
        }
        s
    }

    #[test]
    fn headers() {
        assert_eq!(NalHeader::parse(&[0x00, 0x39]).unwrap().nal_type, NalType::IdrWRadl);
        assert_eq!(NalHeader::parse(&[0x00, 0x79, 0]).unwrap().nal_type, NalType::Sps);
        assert_eq!(NalHeader::parse(&[0x01, 0x79]).unwrap().layer_id, 1);
        assert!(NalHeader::parse(&[0x00]).is_err());
        assert!(NalHeader::parse(&[0x80, 0x01]).is_err()); // forbidden zero bit
        assert!(NalHeader::parse(&[0x40, 0x01]).is_err()); // reserved zero bit
        assert!(NalHeader::parse(&[0x00, 0x00]).is_err()); // temporal id plus 1 = 0
        assert!(NalHeader::parse(&[0x00, 0x3A]).is_err()); // IDR with TemporalId 1
        for c in 0..32u8 {
            assert_eq!(NalType::from_code(c).code(), c);
        }
    }

    #[test]
    fn access_units_split_at_the_right_places() {
        let s = stream(&[
            nal(15, &[1, 2]),
            nal(16, &[3]),
            nal(19, &[0x80]),
            nal(7, &[0x00, 9]),
            nal(0, &[0x80 | 0x20, 9]), // sh_picture_header_in_slice_header_flag = 1, ph_non_ref_pic_flag = 1
            nal(20, &[0x40]),
            nal(19, &[0x00]),
            nal(0, &[0x00, 1]),
            nal(0, &[0x00, 2]), // second slice of the same picture
        ]);
        let aus = annexb_access_units(&s);
        assert_eq!(aus.len(), 3);
        assert_eq!(aus[0].nals.len(), 4);
        assert!(aus[0].is_random_access() && !aus[0].is_disposable());
        assert!(!aus[1].is_random_access() && aus[1].is_disposable());
        assert_eq!(aus[2].nals.len(), 4);
        assert!(!aus[2].is_random_access() && !aus[2].is_disposable());
    }

    #[test]
    fn garbage_never_panics() {
        for len in 0..40usize {
            let data: Vec<u8> = (0..len).map(|i| (i * 37 + 11) as u8).collect();
            let _ = annexb_access_units(&data);
            let _ = split_access_units(&[&data]);
            let _ = is_disposable(&[&data]);
        }
        assert!(annexb_access_units(&[]).is_empty());
    }

    #[test]
    fn mp4_samples_become_annex_b() {
        let sample = [0, 0, 0, 3, 0x00, 0x39, 0xAA, 0, 0, 0, 2, 0x00, 0x39];
        let out = length_prefixed_to_annexb(&sample, 4, &[vec![0x00, 0x79, 1]], true).unwrap();
        assert_eq!(out, [0, 0, 0, 1, 0x00, 0x79, 1, 0, 0, 0, 1, 0x00, 0x39, 0xAA, 0, 0, 0, 1, 0x00, 0x39]);
        assert!(length_prefixed_to_annexb(&[0, 0, 0, 9, 1], 4, &[], false).is_err());
        assert!(length_prefixed_to_annexb(&sample, 5, &[], false).is_err());
    }
}
