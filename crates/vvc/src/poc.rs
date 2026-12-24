//! Picture order counts and the presentation order of an access-unit sequence (ITU-T H.266
//! § 7.4.3.8 `ph_pic_order_cnt_lsb`, § 8.3.1 decoding process for picture order count).
//!
//! Raw `.266` files carry no timestamps and VVC pictures are decoded out of presentation order,
//! so a source for such a file needs the order from the stream: [`presentation_order`].

use std::collections::HashMap;

use cfa4_bitstream::{BitReader, unescape_rbsp};

use crate::nal::{AccessUnit, NalHeader, NalType};
use crate::sps::Sps;
use crate::{Error, Result};

/// What one access unit contributes to the order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PictureOrder {
    /// `PicOrderCntVal`.
    pub poc: i64,
    /// First picture of a coded video sequence (IDR, or a CRA/GDR at the start or after an
    /// end-of-sequence NAL unit).
    pub starts_cvs: bool,
    /// The decoder does not output the picture (a RASL picture of a CRA that starts a sequence).
    pub dropped: bool,
    /// The picture header may carry `ph_pic_output_flag` (its PPS sets `pps_output_flag_present_flag`
    /// and the picture is a reference picture), so whether the picture is output is not known
    /// without decoding it: a decoder may leave it out. Reading the flag needs the whole picture
    /// header, which depends on tools of the SPS far beyond what this module parses.
    pub output_uncertain: bool,
}

/// The picture header fields the order needs, from the first bits of a picture header.
struct PicHeader {
    gdr_or_irap: bool,
    non_ref: bool,
    pps_id: u32,
    lsb: u32,
    msb_cycle: Option<u32>,
}

fn parse_picture_header(r: &mut BitReader<'_>, sps_of_pps: &dyn Fn(u32) -> Option<Sps>) -> Result<PicHeader> {
    let gdr_or_irap = r.read_flag()?;
    let non_ref = r.read_flag()?;
    let gdr_pic = gdr_or_irap && r.read_flag()?;
    let inter_allowed = r.read_flag()?;
    if inter_allowed {
        let _intra_allowed = r.read_flag()?;
    }
    let pps_id = r.read_ue()?;
    let sps = sps_of_pps(pps_id).ok_or(Error::Invalid("picture header refers to an unknown parameter set"))?;
    let lsb = r.read_bits(u32::from(sps.poc_lsb_bits))?;
    if gdr_pic {
        let _recovery_poc_cnt = r.read_ue()?;
    }
    for _ in 0..sps.num_extra_ph_bits {
        let _extra = r.read_flag()?;
    }
    let msb_cycle = match sps.poc_msb_cycle_len {
        Some(len) if r.read_flag()? => Some(r.read_bits(u32::from(len))?),
        _ => None,
    };
    Ok(PicHeader { gdr_or_irap, non_ref, pps_id, lsb, msb_cycle })
}

/// What the leading fields of a PPS say (§ 7.3.2.5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PpsLead {
    sps_id: u32,
    /// `pps_output_flag_present_flag`; `false` when the fields up to it cannot be read.
    output_flag_present: bool,
}

/// PPS id and what its leading fields say: `pps_pic_parameter_set_id`, `pps_seq_parameter_set_id`,
/// the mixed-NAL-type flag, the picture size, the conformance and scaling windows, and then
/// `pps_output_flag_present_flag`.
fn pps_lead(nal: &[u8]) -> Option<(u32, PpsLead)> {
    let rbsp = unescape_rbsp(nal.get(2..nal.len().min(2 + 64))?);
    let mut r = BitReader::new(&rbsp);
    let pps = r.read_bits(6).ok()?;
    let sps_id = r.read_bits(4).ok()?;
    let output_flag_present = (|| -> crate::Result<bool> {
        let _mixed_nalu_types = r.read_flag()?;
        let _width = r.read_ue()?;
        let _height = r.read_ue()?;
        if r.read_flag()? {
            for _ in 0..4 {
                r.read_ue()?;
            }
        }
        if r.read_flag()? {
            for _ in 0..4 {
                r.read_se()?;
            }
        }
        Ok(r.read_flag()?)
    })()
    .unwrap_or(false);
    Some((pps, PpsLead { sps_id, output_flag_present }))
}

/// Picture order counts of access units fed one by one (layer 0): the state of
/// [`picture_orders`], for a muxer that sees the stream as an encoder produces it.
#[derive(Debug)]
pub struct PocTracker {
    spses: HashMap<u32, Sps>,
    ppses: HashMap<u32, PpsLead>,
    prev_tid0_poc: i64,
    after_eos: bool,
    cvs_starter_is_cra: bool,
    /// POC of the latest picture that started a coded video sequence.
    starter_poc: Option<i64>,
}

impl Default for PocTracker {
    fn default() -> Self {
        Self { spses: HashMap::new(), ppses: HashMap::new(), prev_tid0_poc: 0, after_eos: true, cvs_starter_is_cra: false, starter_poc: None }
    }
}

impl PocTracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// The order of the next access unit in decoding order; `None` when its picture header cannot
    /// be read (missing parameter sets, no picture).
    pub fn push(&mut self, au: &AccessUnit<'_>) -> Option<PictureOrder> {
        let mut header: Option<(NalHeader, PicHeader)> = None;
        let mut pending_ph: Option<Vec<u8>> = None;
        let mut eos = false;
        for nal in &au.nals {
            let Ok(h) = NalHeader::parse(nal) else { continue };
            if h.layer_id != 0 {
                continue;
            }
            match h.nal_type {
                NalType::Sps => {
                    if let Ok(s) = Sps::parse(nal) {
                        self.spses.insert(u32::from(s.id), s);
                    }
                }
                NalType::Pps => {
                    if let Some((p, lead)) = pps_lead(nal) {
                        self.ppses.insert(p, lead);
                    }
                }
                NalType::PictureHeader => pending_ph = nal.get(2..nal.len().min(2 + 64)).map(unescape_rbsp),
                NalType::EndOfSequence => eos = true,
                t if t.is_vcl() && header.is_none() => {
                    let lookup = |pps: u32| self.ppses.get(&pps).and_then(|l| self.spses.get(&l.sps_id)).cloned();
                    let parsed = match pending_ph.take() {
                        Some(ph) => parse_picture_header(&mut BitReader::new(&ph), &lookup),
                        None => {
                            // picture header in the slice header: after sh_picture_header_in_slice_header_flag
                            let rbsp = unescape_rbsp(nal.get(2..nal.len().min(2 + 64)).unwrap_or(&[]));
                            let mut r = BitReader::new(&rbsp);
                            match r.read_flag() {
                                Ok(true) => parse_picture_header(&mut r, &lookup),
                                _ => Err(Error::Invalid("no picture header")),
                            }
                        }
                    };
                    if let Ok(p) = parsed {
                        header = Some((h, p));
                    }
                }
                _ => {}
            }
        }
        let Some((h, ph)) = header else {
            self.after_eos |= eos;
            return None;
        };
        let output_flag_present = self.ppses.get(&ph.pps_id).is_some_and(|l| l.output_flag_present);
        let Some(sps) = self.ppses.get(&ph.pps_id).and_then(|l| self.spses.get(&l.sps_id)) else {
            self.after_eos |= eos;
            return None;
        };
        let max_lsb = 1i64 << sps.poc_lsb_bits;
        let irap = matches!(h.nal_type, NalType::IdrWRadl | NalType::IdrNLp | NalType::Cra);
        let starts_cvs = matches!(h.nal_type, NalType::IdrWRadl | NalType::IdrNLp) || ((irap || h.nal_type == NalType::Gdr) && self.after_eos);
        let lsb = i64::from(ph.lsb);
        let msb = match ph.msb_cycle {
            Some(c) => i64::from(c) * max_lsb,
            None if starts_cvs => 0,
            None => {
                let prev_lsb = self.prev_tid0_poc & (max_lsb - 1);
                let prev_msb = self.prev_tid0_poc - prev_lsb;
                if lsb < prev_lsb && prev_lsb - lsb >= max_lsb / 2 {
                    prev_msb + max_lsb
                } else if lsb > prev_lsb && lsb - prev_lsb > max_lsb / 2 {
                    prev_msb - max_lsb
                } else {
                    prev_msb
                }
            }
        };
        let poc = msb + lsb;
        if starts_cvs {
            self.cvs_starter_is_cra = h.nal_type == NalType::Cra || h.nal_type == NalType::Gdr;
            self.starter_poc = Some(poc);
        }
        let dropped = h.nal_type == NalType::Rasl && self.cvs_starter_is_cra && !starts_cvs && self.starter_poc.is_some_and(|s| poc < s);
        if h.temporal_id == 0 && !matches!(h.nal_type, NalType::Rasl | NalType::Radl) && !ph.non_ref {
            self.prev_tid0_poc = poc;
        }
        let _ = ph.gdr_or_irap;
        self.after_eos = eos;
        Some(PictureOrder { poc, starts_cvs, dropped, output_uncertain: output_flag_present && !ph.non_ref && !dropped })
    }
}

/// The picture order of every access unit (layer 0), in decoding order. `None` for an access unit
/// whose picture header cannot be read (missing parameter sets, no picture).
pub fn picture_orders(aus: &[AccessUnit<'_>]) -> Vec<Option<PictureOrder>> {
    let mut t = PocTracker::new();
    aus.iter().map(|au| t.push(au)).collect()
}

/// The presentation order of access units: `order[k]` is the decoding index of the k-th picture
/// shown. Pictures the decoder drops are left out. `None` when any picture order is unknown (the
/// stream then has to be treated as already in presentation order).
pub fn presentation_order(aus: &[AccessUnit<'_>]) -> Option<Vec<usize>> {
    let orders = picture_orders(aus);
    let mut order: Vec<usize> = Vec::with_capacity(orders.len());
    let mut group: Vec<(i64, usize)> = Vec::new();
    for (i, o) in orders.iter().enumerate() {
        let o = (*o)?;
        if o.starts_cvs {
            group.sort_unstable();
            order.extend(group.drain(..).map(|(_, i)| i));
        }
        if !o.dropped {
            group.push((o.poc, i));
        }
    }
    group.sort_unstable();
    order.extend(group.into_iter().map(|(_, i)| i));
    Some(order)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nal::annexb_access_units;

    /// Bits written most significant first, for hand-made parameter sets.
    #[derive(Default)]
    struct Bits(Vec<bool>);

    impl Bits {
        fn put(&mut self, v: u32, n: u32) {
            for k in (0..n).rev() {
                self.0.push(v >> k & 1 == 1);
            }
        }
        fn ue(&mut self, v: u32) {
            let x = v + 1;
            let len = 32 - x.leading_zeros();
            self.put(0, len - 1);
            self.put(x, len);
        }
        fn se(&mut self, v: i32) {
            self.ue(if v > 0 { 2 * v as u32 - 1 } else { (-2 * v) as u32 });
        }
        /// A PPS NAL unit with `rbsp_trailing_bits`.
        fn pps_nal(mut self) -> Vec<u8> {
            self.put(1, 1);
            while !self.0.len().is_multiple_of(8) {
                self.put(0, 1);
            }
            let mut out = vec![0x00, (18 << 3) | 1];
            out.extend(self.0.chunks(8).map(|c| c.iter().fold(0u8, |a, &b| a << 1 | u8::from(b))));
            out
        }
    }

    fn pps(id: u32, sps: u32, conf_window: bool, scaling_window: bool, output_flag: bool) -> Vec<u8> {
        let mut b = Bits::default();
        b.put(id, 6);
        b.put(sps, 4);
        b.put(0, 1); // pps_mixed_nalu_types_in_pic_flag
        b.ue(416);
        b.ue(240);
        b.put(u32::from(conf_window), 1);
        if conf_window {
            (0..4).for_each(|k| b.ue(k));
        }
        b.put(u32::from(scaling_window), 1);
        if scaling_window {
            (0..4).for_each(|k| b.se(k - 2));
        }
        b.put(u32::from(output_flag), 1);
        b.put(0b1011, 4); // what follows is not looked at
        b.pps_nal()
    }

    #[test]
    fn the_output_flag_of_a_pps_is_read_behind_the_optional_windows() {
        for conf in [false, true] {
            for scaling in [false, true] {
                for flag in [false, true] {
                    let nal = pps(5, 2, conf, scaling, flag);
                    assert_eq!(pps_lead(&nal), Some((5, PpsLead { sps_id: 2, output_flag_present: flag })), "conf {conf} scaling {scaling}");
                }
            }
        }
    }

    #[test]
    fn a_cut_off_pps_does_not_claim_an_output_flag() {
        let nal = pps(1, 0, true, true, true);
        for len in 2..nal.len().min(6) {
            if let Some((_, lead)) = pps_lead(&nal[..len]) {
                assert!(!lead.output_flag_present, "{len} bytes");
            }
        }
        assert_eq!(pps_lead(&[0x00]), None);
    }

    #[test]
    fn garbage_has_no_order() {
        let data: Vec<u8> = (0..200u32).map(|i| (i * 31 + 5) as u8).collect();
        let aus = annexb_access_units(&data);
        let _ = picture_orders(&aus);
        assert!(presentation_order(&[]).is_some_and(|o| o.is_empty()));
    }
}
