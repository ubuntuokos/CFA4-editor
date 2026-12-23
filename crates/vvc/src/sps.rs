//! The sequence parameter set (ITU-T H.266 § 7.3.2.3) up to the picture header extra bits:
//! everything the engine needs to describe a stream (profile, level, picture size, cropping,
//! chroma format, bit depth) and to read picture order counts (`sps_log2_max_pic_order_cnt_lsb_minus4`,
//! `sps_poc_msb_cycle_flag`, `sps_num_extra_ph_bytes`). The rest of the SPS is not parsed.

use cfa4_bitstream::{BitReader, unescape_rbsp};

use crate::nal::{NalHeader, NalType};
use crate::{Error, Result};

/// `sps_chroma_format_idc`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChromaFormat {
    Monochrome,
    Yuv420,
    Yuv422,
    Yuv444,
}

impl ChromaFormat {
    /// `SubWidthC` and `SubHeightC` (Table 2).
    pub fn subsampling(self) -> (u32, u32) {
        match self {
            ChromaFormat::Monochrome | ChromaFormat::Yuv444 => (1, 1),
            ChromaFormat::Yuv420 => (2, 2),
            ChromaFormat::Yuv422 => (2, 1),
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            ChromaFormat::Monochrome => "4:0:0",
            ChromaFormat::Yuv420 => "4:2:0",
            ChromaFormat::Yuv422 => "4:2:2",
            ChromaFormat::Yuv444 => "4:4:4",
        }
    }
}

/// The leading fields of a sequence parameter set.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sps {
    pub id: u8,
    pub vps_id: u8,
    pub max_sublayers: u8,
    pub chroma_format: ChromaFormat,
    pub log2_ctu_size: u8,
    /// `general_profile_idc` (0 when the SPS carries no profile/tier/level).
    pub profile_idc: u8,
    pub tier_flag: bool,
    /// `general_level_idc`.
    pub level_idc: u8,
    /// `sps_pic_width_max_in_luma_samples`, `sps_pic_height_max_in_luma_samples`.
    pub width: u32,
    pub height: u32,
    /// Conformance window offsets in chroma units: left, right, top, bottom.
    pub conf_window: [u32; 4],
    pub bit_depth: u8,
    /// `sps_log2_max_pic_order_cnt_lsb_minus4 + 4`: the bits of `ph_pic_order_cnt_lsb`.
    pub poc_lsb_bits: u8,
    /// `sps_poc_msb_cycle_len_minus1 + 1` when `sps_poc_msb_cycle_flag` is set.
    pub poc_msb_cycle_len: Option<u8>,
    /// Number of `ph_extra_bit` flags a picture header carries.
    pub num_extra_ph_bits: u8,
    /// `sps_max_num_reorder_pics` of the highest sublayer: how many pictures may precede one in
    /// decoding order and follow it in output order. `None` when the SPS has no DPB parameters or
    /// they cannot be read.
    pub max_num_reorder_pics: Option<u8>,
}

impl Sps {
    /// Parse a whole SPS NAL unit (with its two-byte header, escaped payload).
    pub fn parse(nal: &[u8]) -> Result<Sps> {
        let h = NalHeader::parse(nal)?;
        if h.nal_type != NalType::Sps {
            return Err(Error::Invalid("not an SPS NAL unit"));
        }
        // the leading fields are far shorter than any limit worth capping the copy for, but a
        // hostile 1 GB "SPS" must not be copied whole
        let rbsp = unescape_rbsp(nal.get(2..nal.len().min(2 + 4096)).unwrap_or(&[]));
        Self::parse_rbsp(&rbsp)
    }

    /// Parse an SPS RBSP (header removed, emulation prevention removed).
    pub fn parse_rbsp(rbsp: &[u8]) -> Result<Sps> {
        let mut r = BitReader::new(rbsp);
        let id = r.read_bits(4)? as u8;
        let vps_id = r.read_bits(4)? as u8;
        let max_sublayers_minus1 = r.read_bits(3)?;
        if max_sublayers_minus1 > 6 {
            return Err(Error::Invalid("sps_max_sublayers_minus1"));
        }
        let chroma_format = match r.read_bits(2)? {
            0 => ChromaFormat::Monochrome,
            1 => ChromaFormat::Yuv420,
            2 => ChromaFormat::Yuv422,
            _ => ChromaFormat::Yuv444,
        };
        let ctu = r.read_bits(2)?;
        if ctu > 2 {
            return Err(Error::Invalid("sps_log2_ctu_size_minus5"));
        }
        let log2_ctu_size = 5 + ctu as u8;
        let ptl_present = r.read_flag()?;
        let (mut profile_idc, mut tier_flag, mut level_idc) = (0, false, 0);
        if ptl_present {
            (profile_idc, tier_flag, level_idc) = profile_tier_level(&mut r, true, max_sublayers_minus1)?;
        }
        let _gdr_enabled = r.read_flag()?;
        if r.read_flag()? {
            let _res_change_in_clvs_allowed = r.read_flag()?;
        }
        let width = r.read_ue()?;
        let height = r.read_ue()?;
        if width == 0 || height == 0 || width > 1 << 20 || height > 1 << 20 {
            return Err(Error::Invalid("picture size"));
        }
        let mut conf_window = [0u32; 4];
        if r.read_flag()? {
            for o in &mut conf_window {
                *o = r.read_ue()?;
            }
        }
        if r.read_flag()? {
            skip_subpic_info(&mut r, width, height, 1u32 << log2_ctu_size)?;
        }
        let bit_depth_minus8 = r.read_ue()?;
        if bit_depth_minus8 > 8 {
            return Err(Error::Invalid("sps_bitdepth_minus8"));
        }
        let _entropy_coding_sync = r.read_flag()?;
        let _entry_point_offsets_present = r.read_flag()?;
        let poc_lsb_bits = r.read_bits(4)? as u8 + 4;
        let poc_msb_cycle_len = if r.read_flag()? {
            let n = r.read_ue()?.checked_add(1).filter(|&n| n <= 32).ok_or(Error::Invalid("sps_poc_msb_cycle_len_minus1"))?;
            Some(n as u8)
        } else {
            None
        };
        let extra_ph_bytes = r.read_bits(2)?;
        let mut num_extra_ph_bits = 0u8;
        for _ in 0..extra_ph_bytes * 8 {
            num_extra_ph_bits += u8::from(r.read_flag()?);
        }
        let max_num_reorder_pics = dpb_reorder(&mut r, ptl_present, max_sublayers_minus1);
        Ok(Sps {
            id,
            vps_id,
            max_sublayers: max_sublayers_minus1 as u8 + 1,
            chroma_format,
            log2_ctu_size,
            profile_idc,
            tier_flag,
            level_idc,
            width,
            height,
            conf_window,
            bit_depth: 8 + bit_depth_minus8 as u8,
            poc_lsb_bits,
            poc_msb_cycle_len,
            num_extra_ph_bits,
            max_num_reorder_pics,
        })
    }

    /// The picture size inside the conformance window, or `None` when the window is larger than the
    /// picture.
    pub fn cropped_size(&self) -> Option<(u32, u32)> {
        let (sw, sh) = self.chroma_format.subsampling();
        let [l, rt, t, b] = self.conf_window;
        let cw = l.checked_add(rt)?.checked_mul(sw)?;
        let ch = t.checked_add(b)?.checked_mul(sh)?;
        let (w, h) = (self.width.checked_sub(cw)?, self.height.checked_sub(ch)?);
        (w > 0 && h > 0).then_some((w, h))
    }
}

/// `sps_max_num_reorder_pics` of the highest sublayer (§ 7.3.2.3, `dpb_parameters()` § 7.3.4): after
/// the `sps_num_extra_sh_bytes` and its flags. `None` when the SPS carries no DPB parameters or the
/// bits are not there.
fn dpb_reorder(r: &mut BitReader<'_>, dpb_present: bool, max_sublayers_minus1: u32) -> Option<u8> {
    let extra_sh_bytes = r.read_bits(2).ok()?;
    for _ in 0..extra_sh_bytes * 8 {
        r.read_flag().ok()?;
    }
    if !dpb_present {
        return None;
    }
    let sublayer_info = if max_sublayers_minus1 > 0 { r.read_flag().ok()? } else { false };
    let first = if sublayer_info { 0 } else { max_sublayers_minus1 };
    let mut reorder = None;
    for _ in first..=max_sublayers_minus1 {
        let _max_dec_pic_buffering_minus1 = r.read_ue().ok()?;
        reorder = Some(u8::try_from(r.read_ue().ok()?).ok()?);
        let _max_latency_increase_plus1 = r.read_ue().ok()?;
    }
    reorder
}

/// `profile_tier_level()` (§ 7.3.3.1) with `general_constraints_info()` (§ 7.3.3.2). Returns
/// `(general_profile_idc, general_tier_flag, general_level_idc)`.
fn profile_tier_level(r: &mut BitReader<'_>, profile_tier_present: bool, max_sublayers_minus1: u32) -> Result<(u8, bool, u8)> {
    let (mut profile, mut tier) = (0u8, false);
    if profile_tier_present {
        profile = r.read_bits(7)? as u8;
        tier = r.read_flag()?;
    }
    let level = r.read_bits(8)? as u8;
    let _frame_only = r.read_flag()?;
    let _multilayer = r.read_flag()?;
    if profile_tier_present {
        // general_constraints_info(): gci_present_flag, 71 constraint bits, gci_num_additional_bits
        if r.read_flag()? {
            r.skip(71)?;
            let n = r.read_bits(8)?;
            r.skip(n as usize)?;
        }
        r.byte_align();
    }
    let mut sublayer_level_present = [false; 8];
    for i in (0..max_sublayers_minus1 as usize).rev() {
        if let Some(slot) = sublayer_level_present.get_mut(i) {
            *slot = r.read_flag()?;
        }
    }
    r.byte_align();
    for i in (0..max_sublayers_minus1 as usize).rev() {
        if sublayer_level_present.get(i).copied().unwrap_or(false) {
            r.skip(8)?;
        }
    }
    if profile_tier_present {
        let n = r.read_bits(8)?;
        r.skip(n as usize * 32)?;
    }
    Ok((profile, tier, level))
}

/// `sps_subpic_info_present_flag` = 1 branch (§ 7.3.2.3): parsed only to find what follows.
fn skip_subpic_info(r: &mut BitReader<'_>, width: u32, height: u32, ctb: u32) -> Result<()> {
    let num_minus1 = r.read_ue()?;
    if num_minus1 > 1 << 16 {
        return Err(Error::Invalid("sps_num_subpics_minus1"));
    }
    let (mut independent, mut same_size) = (true, false);
    if num_minus1 > 0 {
        independent = r.read_flag()?;
        same_size = r.read_flag()?;
    }
    let bits_for = |n: u32| -> u32 { n.max(1).next_power_of_two().trailing_zeros() };
    let wb = bits_for(width.div_ceil(ctb));
    let hb = bits_for(height.div_ceil(ctb));
    if num_minus1 > 0 {
        for i in 0..=num_minus1 {
            if !same_size || i == 0 {
                if i > 0 && width > ctb {
                    r.skip(wb as usize)?;
                }
                if i > 0 && height > ctb {
                    r.skip(hb as usize)?;
                }
                if i < num_minus1 && width > ctb {
                    r.skip(wb as usize)?;
                }
                if i < num_minus1 && height > ctb {
                    r.skip(hb as usize)?;
                }
            }
            if !independent {
                r.skip(2)?;
            }
        }
    }
    let id_len = r.read_ue()?.checked_add(1).filter(|&l| l <= 16).ok_or(Error::Invalid("sps_subpic_id_len_minus1"))?;
    if r.read_flag()? && r.read_flag()? {
        r.skip((num_minus1 as usize + 1) * id_len as usize)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use cfa4_bitstream::BitWriter;

    /// A Main 10 style SPS RBSP: 4:2:0, 128 CTU, no subpictures, bit depth given.
    pub(crate) fn sample_sps(width: u32, height: u32, bit_depth: u32, conf: Option<[u32; 4]>) -> Vec<u8> {
        let mut w = BitWriter::new();
        w.write_bits(0, 4); // sps id
        w.write_bits(0, 4); // vps id
        w.write_bits(0, 3); // max sublayers - 1
        w.write_bits(1, 2); // 4:2:0
        w.write_bits(2, 2); // 128x128 CTU
        w.write_bit(true); // ptl_dpb_hrd present
        w.write_bits(1, 7); // Main 10
        w.write_bit(false); // tier
        w.write_bits(51, 8); // level
        w.write_bit(true); // frame only
        w.write_bit(false); // multilayer
        w.write_bit(true); // gci_present
        for _ in 0..71 {
            w.write_bit(false);
        }
        w.write_bits(0, 8); // gci_num_additional_bits
        w.align_zero();
        w.write_bits(0, 8); // num_sub_profiles
        w.write_bit(false); // gdr
        w.write_bit(false); // ref pic resampling
        w.write_ue(width);
        w.write_ue(height);
        match conf {
            Some(c) => {
                w.write_bit(true);
                for v in c {
                    w.write_ue(v);
                }
            }
            None => w.write_bit(false),
        }
        w.write_bit(false); // subpic info
        w.write_ue(bit_depth - 8);
        w.write_bit(false); // entropy coding sync
        w.write_bit(true); // entry point offsets present
        w.write_bits(4, 4); // log2 max poc lsb - 4: 8 bits
        w.write_bit(true); // poc msb cycle flag
        w.write_ue(2); // len - 1
        w.write_bits(1, 2); // one extra ph byte
        w.write_bits(0b1000_0001, 8); // two extra bits present
        w.write_bit(true); // (later fields are not parsed; keep a non-empty tail)
        w.finish()
    }

    #[test]
    fn leading_fields() {
        let sps = Sps::parse_rbsp(&sample_sps(1920, 1088, 10, Some([0, 0, 0, 4]))).unwrap();
        assert_eq!((sps.width, sps.height, sps.bit_depth, sps.profile_idc, sps.level_idc), (1920, 1088, 10, 1, 51));
        assert_eq!((sps.chroma_format, sps.log2_ctu_size, sps.tier_flag), (ChromaFormat::Yuv420, 7, false));
        assert_eq!(sps.cropped_size(), Some((1920, 1080)));
        assert_eq!((sps.poc_lsb_bits, sps.poc_msb_cycle_len, sps.num_extra_ph_bits), (8, Some(3), 2));
        // the NAL form, with the header
        let mut nal = vec![0x00, 15 << 3 | 1];
        nal.extend_from_slice(&cfa4_bitstream::escape_rbsp(&sample_sps(64, 64, 8, None)));
        let s = Sps::parse(&nal).unwrap();
        assert_eq!((s.width, s.bit_depth, s.cropped_size()), (64, 8, Some((64, 64))));
    }

    #[test]
    fn hostile_input_is_an_error() {
        let good = sample_sps(64, 64, 10, None);
        for n in 0..good.len() {
            assert!(Sps::parse_rbsp(&good[..n]).is_err(), "truncated at {n}");
        }
        assert!(Sps::parse_rbsp(&sample_sps(0, 64, 10, None)).is_err());
        assert!(Sps::parse(&crate::nal::tests::nal(16, &good)).is_err()); // a PPS
        let big = Sps { conf_window: [u32::MAX, u32::MAX, 0, 0], ..Sps::parse_rbsp(&good).unwrap() };
        assert_eq!(big.cropped_size(), None);
        for seed in 0..64u32 {
            let junk: Vec<u8> = (0..48u32).map(|i| (i.wrapping_mul(seed.wrapping_add(7)).wrapping_add(seed * 31)) as u8).collect();
            let _ = Sps::parse_rbsp(&junk);
        }
    }
}
