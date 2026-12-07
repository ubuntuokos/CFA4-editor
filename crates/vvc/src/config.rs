//! The VVC decoder configuration record, the payload of the `vvcC` box (ISO/IEC 14496-15
//! § 11.2.4.2; the box has a 4-byte version/flags prefix that the caller removes).

use crate::nal::NalType;
use crate::{Error, Result};

/// A parsed `VvcDecoderConfigurationRecord`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VvcConfig {
    /// `LengthSizeMinusOne + 1`: bytes of the NAL unit length prefix in samples.
    pub length_size: usize,
    /// `general_profile_idc` and tier/level of the native PTL record, when present.
    pub profile_idc: Option<u8>,
    pub tier_flag: bool,
    pub level_idc: Option<u8>,
    pub chroma_format_idc: Option<u8>,
    pub bit_depth: Option<u8>,
    pub max_width: Option<u16>,
    pub max_height: Option<u16>,
    /// Parameter-set and SEI NAL units of the arrays, in file order (without length prefix).
    pub nals: Vec<Vec<u8>>,
}

/// A bounds-checked byte cursor.
struct Cur<'a>(&'a [u8]);

impl<'a> Cur<'a> {
    fn take(&mut self, n: usize, what: &'static str) -> Result<&'a [u8]> {
        let (a, b) = (self.0.get(..n), self.0.get(n..));
        match (a, b) {
            (Some(a), Some(b)) => {
                self.0 = b;
                Ok(a)
            }
            _ => Err(Error::Truncated(what)),
        }
    }
    fn u8(&mut self, what: &'static str) -> Result<u8> {
        Ok(self.take(1, what)?.first().copied().unwrap_or(0))
    }
    fn u16(&mut self, what: &'static str) -> Result<u16> {
        let b = self.take(2, what)?;
        Ok(u16::from_be_bytes([b.first().copied().unwrap_or(0), b.get(1).copied().unwrap_or(0)]))
    }
}

impl VvcConfig {
    /// Parse the record.
    pub fn parse(data: &[u8]) -> Result<VvcConfig> {
        let mut c = Cur(data);
        let b0 = c.u8("vvcC")?;
        let mut cfg = VvcConfig { length_size: usize::from((b0 >> 1) & 3) + 1, ..Default::default() };
        if cfg.length_size == 3 {
            return Err(Error::Invalid("vvcC LengthSizeMinusOne = 2"));
        }
        if b0 & 1 != 0 {
            let a = c.u16("vvcC")?; // ols_idx(9) num_sublayers(3) constant_frame_rate(2) chroma_format_idc(2)
            let num_sublayers = ((a >> 4) & 7) as usize;
            cfg.chroma_format_idc = Some((a & 3) as u8);
            let d = c.u8("vvcC")?; // bit_depth_minus8(3) reserved(5)
            cfg.bit_depth = Some(8 + (d >> 5));
            // VvcPTLRecord
            let nbc = usize::from(c.u8("vvcC PTL")? & 0x3F);
            let p = c.u8("vvcC PTL")?;
            cfg.profile_idc = Some(p >> 1);
            cfg.tier_flag = p & 1 != 0;
            cfg.level_idc = Some(c.u8("vvcC PTL")?);
            if nbc == 0 {
                return Err(Error::Invalid("vvcC num_bytes_constraint_info"));
            }
            c.take(nbc, "vvcC constraint info")?; // includes the two flag bits of the first byte
            if num_sublayers > 1 {
                let flags = c.u8("vvcC PTL")?;
                let present = (0..num_sublayers - 1).filter(|i| flags >> (7 - i) & 1 != 0).count();
                c.take(present, "vvcC sublayer levels")?;
            }
            let subs = usize::from(c.u8("vvcC PTL")?);
            c.take(subs * 4, "vvcC sub profiles")?;
            cfg.max_width = Some(c.u16("vvcC")?);
            cfg.max_height = Some(c.u16("vvcC")?);
            c.take(2, "vvcC avg_frame_rate")?;
        }
        let arrays = c.u8("vvcC")?;
        for _ in 0..arrays {
            let t = c.u8("vvcC array")? & 0x1F;
            let count = if matches!(NalType::from_code(t), NalType::Dci | NalType::Opi) { 1 } else { usize::from(c.u16("vvcC array")?) };
            for _ in 0..count {
                let len = usize::from(c.u16("vvcC NAL unit")?);
                let nal = c.take(len, "vvcC NAL unit")?;
                cfg.nals.push(nal.to_vec());
            }
        }
        Ok(cfg)
    }

    /// A record without profile/tier/level (`ptl_present_flag` 0) holding `nals` as arrays (in
    /// order; NAL units of one type that follow each other share an array; DCI and OPI units get
    /// one array each), for a muxer. Returns `None` for a `length_size` other than 1, 2 or 4 or a
    /// NAL unit that does not fit a 16-bit length.
    pub fn build(length_size: usize, nals: &[Vec<u8>]) -> Option<Vec<u8>> {
        let mut arrays: Vec<(u8, Vec<&Vec<u8>>)> = Vec::new();
        for n in nals {
            let t = crate::nal::NalHeader::parse(n).ok()?.nal_type;
            let single = matches!(t, NalType::Dci | NalType::Opi);
            match arrays.last_mut() {
                Some((c, v)) if *c == t.code() && !single => v.push(n),
                _ => arrays.push((t.code(), vec![n])),
            }
        }
        let mut out = vec![0b1111_1000 | (u8::try_from(length_size.checked_sub(1)?).ok().filter(|l| *l <= 3 && *l != 2)? << 1)];
        out.push(u8::try_from(arrays.len()).ok()?);
        for (code, v) in arrays {
            out.push(0x80 | code);
            if !matches!(NalType::from_code(code), NalType::Dci | NalType::Opi) {
                out.extend_from_slice(&u16::try_from(v.len()).ok()?.to_be_bytes());
            }
            for n in v {
                out.extend_from_slice(&u16::try_from(n.len()).ok()?.to_be_bytes());
                out.extend_from_slice(n);
            }
        }
        Some(out)
    }

    /// The NAL units to put before the first sample of a stream (all of the arrays).
    pub fn parameter_sets(&self) -> &[Vec<u8>] {
        &self.nals
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record() -> Vec<u8> {
        let mut v = vec![0b1111_1111]; // reserved 11111, LengthSizeMinusOne 3, ptl present
        v.extend_from_slice(&[0x00, 0x11]); // ols 0, sublayers 1, cfr 0, chroma 1
        v.push(0b0100_0000 | 0x1F); // bit depth 10
        v.extend_from_slice(&[0x02, 0x02, 0x33, 0xC0, 0x00]); // nbc=2 (flags + 1 byte), profile 1, level 0x33...
        v.push(0); // num_sub_profiles
        v.extend_from_slice(&[0x07, 0x80, 0x04, 0x38, 0x00, 0x00]); // 1920x1080, fps 0
        v.push(2); // arrays
        v.extend_from_slice(&[0x80 | 15, 0, 1, 0, 3, 0x00, 0x79, 0x01]); // SPS
        v.extend_from_slice(&[0x80 | 13, 0, 2, 0x00, 0x69]); // DCI: one NAL implied
        v
    }

    #[test]
    fn parses_the_record() {
        let c = VvcConfig::parse(&record()).unwrap();
        assert_eq!((c.length_size, c.profile_idc, c.bit_depth, c.chroma_format_idc), (4, Some(1), Some(10), Some(1)));
        assert_eq!((c.max_width, c.max_height), (Some(1920), Some(1080)));
        assert_eq!(c.nals, vec![vec![0x00, 0x79, 0x01], vec![0x00, 0x69]]);
    }

    #[test]
    fn built_records_parse_back() {
        let nals = vec![vec![0x00, 0x79, 1, 2], vec![0x00, 0x79, 3], vec![0x00, 0x81, 9], vec![0x00, 0x69, 7]];
        let rec = VvcConfig::build(4, &nals).unwrap();
        let c = VvcConfig::parse(&rec).unwrap();
        assert_eq!((c.length_size, c.profile_idc, c.nals), (4, None, nals));
        assert!(VvcConfig::build(3, &[]).is_none());
        assert!(VvcConfig::build(4, &[vec![0x80, 0x01]]).is_none());
    }

    #[test]
    fn truncation_is_an_error() {
        let r = record();
        for n in 0..r.len() {
            assert!(VvcConfig::parse(&r[..n]).is_err() || n == r.len(), "n = {n}");
        }
        assert!(VvcConfig::parse(&[0b1111_0101, 0]).is_err()); // length size 3 is not valid
    }
}
