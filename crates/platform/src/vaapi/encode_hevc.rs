//! HEVC (H.265 Main, 8-bit) encoding through VA-API (ADR 0004 phase 3, CFA4-ACCEL-G5-REMAINING-001
//! R2.5): the host side, all safe code, the twin of [`super::encode`] for H.264.
//!
//! CFA4 writes the VPS, SPS, PPS and slice segment headers itself with the software HEVC
//! encoder's bit writers (`cfa4_hevc::encode::headers`, owner decision D5); the driver does the
//! pictures. The stream is IDR + P pictures (one reference picture, no B pictures), one slice per
//! picture, 32×32 CTBs with 8×8 minimum coding blocks, no SAO / AMP / temporal MV prediction, so
//! every driver that has the Main profile can take it. Experimental: not tried on real AMD or Intel
//! hardware yet (R2.6 lists the physical test). Main 10 (HDR) is not offered: an HDR export is
//! declined and the format stays unavailable where only this encoder is registered.

use cfa4_bitstream::BitWriter;
use cfa4_export::{EncodedPacket, EncoderFrame, ExportError, Result, VideoEncoder};
use cfa4_hevc::encode::headers::{self, SeqParams, SliceParams};
use cfa4_isobmff::{HevcConfig, SampleEntry};

use super::encode::{EncAccel, EncodeConfig, INIT_QP, Job, Packed, Planes, VaCodec, annexb_units, misc_params, pad_plane, pic_id, push_length_prefixed};
use super::ffi::{self, VAPictureHEVC, VASurfaceID};

/// HEVC VCL NAL unit types (H.265 Table 7-1): `TRAIL_R`, `IDR_W_RADL`, `IDR_N_LP`.
const NAL_TRAIL_R: u8 = 1;
const NAL_IDR_W_RADL: u8 = 19;
const NAL_IDR_N_LP: u8 = 20;
/// The first non-VCL NAL unit type (the VPS).
const FIRST_NON_VCL: u8 = 32;

const LOG2_CTB: u32 = 5;
const LOG2_MIN_CB: u32 = 3;
const LOG2_MAX_TB: u32 = 5;
const LOG2_MAX_POC_LSB: u32 = 8;
/// `slice_type` of the HEVC syntax: 1 P, 2 I.
const SLICE_P: u8 = 1;
const SLICE_I: u8 = 2;

/// The HEVC buffers.
pub struct Hevc;

impl VaCodec for Hevc {
    type Seq = ffi::VAEncSequenceParameterBufferHEVC;
    type Pic = ffi::VAEncPictureParameterBufferHEVC;
    type Slice = ffi::VAEncSliceParameterBufferHEVC;
    fn target(pic: &mut Self::Pic, coded: ffi::VABufferID, recon: VASurfaceID) {
        pic.coded_buf = coded;
        pic.decoded_curr_pic.picture_id = recon;
    }
}

#[derive(Clone, Copy, Debug)]
struct Reference {
    recon: usize,
    poc: i32,
}

/// The HEVC encoder: IDR + P, one reference, headers by CFA4.
pub struct HevcEncoder<A: EncAccel<Hevc>> {
    accel: A,
    cfg: EncodeConfig,
    params: SeqParams,
    vps: Vec<u8>,
    sps: Vec<u8>,
    pps: Vec<u8>,
    record: HevcConfig,
    seq: Box<ffi::VAEncSequenceParameterBufferHEVC>,
    since_idr: u32,
    reference: Option<Reference>,
    y: Vec<u8>,
    u: Vec<u8>,
    v: Vec<u8>,
    ay: Vec<u8>,
    au: Vec<u8>,
    av: Vec<u8>,
}

/// The HEVC `general_level_idc` (30 × level) for the picture size, rate and peak bitrate.
fn level_idc(cfg: &EncodeConfig) -> u8 {
    let (aw, ah) = cfg.aligned();
    let kbps = cfg.max_bitrate_kbps.max(cfg.bitrate_kbps);
    match crate::nvenc::hevc::main_tier_level(aw, ah, cfg.fps, kbps).and_then(crate::nvenc::hevc::level_code) {
        Some(code) => code,
        None => headers::level_for(aw, ah, f64::from(cfg.fps.0) / f64::from(cfg.fps.1.max(1))),
    }
}

fn seq_params(cfg: &EncodeConfig, level: u8) -> SeqParams {
    let (aw, ah) = cfg.aligned();
    let colour = cfg.colour;
    SeqParams {
        coded_w: aw,
        coded_h: ah,
        width: cfg.width,
        height: cfg.height,
        bit_depth: 8,
        log2_ctb: LOG2_CTB,
        log2_min_cb: LOG2_MIN_CB,
        log2_max_tb: LOG2_MAX_TB,
        log2_max_poc_lsb: LOG2_MAX_POC_LSB,
        // one reference picture and the one being made
        max_dec_pic_buffering: 2,
        num_reorder: 0,
        level_idc: level,
        fps: cfg.fps,
        sar: cfg.sar.map_or((1, 1), |(n, d)| (u16::try_from(n).unwrap_or(u16::MAX), u16::try_from(d).unwrap_or(u16::MAX))),
        color: Some((colour.0, colour.1, colour.2, false)),
        sao: false,
        tmvp: false,
        amp: false,
        sign_hiding: false,
        // the driver's rate control moves the QP per CTU
        cu_qp_delta: true,
        vps_id: 0,
        sps_id: 0,
        pps_id: 0,
    }
}

fn sequence_params(cfg: &EncodeConfig, p: &SeqParams) -> ffi::VAEncSequenceParameterBufferHEVC {
    use ffi::enc_hevc_seq_bits as b;
    let sar = cfg.sar.filter(|(n, d)| n != d && *n > 0 && *d > 0);
    let seq_fields = (1 << b::CHROMA_FORMAT_IDC) | (1 << b::STRONG_INTRA_SMOOTHING_ENABLED_FLAG) | (1 << b::LOW_DELAY_SEQ);
    ffi::VAEncSequenceParameterBufferHEVC {
        general_profile_idc: 1,
        general_level_idc: p.level_idc,
        general_tier_flag: 0,
        intra_period: cfg.keyint.max(1),
        intra_idr_period: cfg.keyint.max(1),
        ip_period: 1,
        bits_per_second: cfg.bitrate_kbps.saturating_mul(1000),
        pic_width_in_luma_samples: u16::try_from(p.coded_w).unwrap_or(u16::MAX),
        pic_height_in_luma_samples: u16::try_from(p.coded_h).unwrap_or(u16::MAX),
        seq_fields,
        log2_min_luma_coding_block_size_minus3: (p.log2_min_cb - 3) as u8,
        log2_diff_max_min_luma_coding_block_size: (p.log2_ctb - p.log2_min_cb) as u8,
        log2_min_transform_block_size_minus2: 0,
        log2_diff_max_min_transform_block_size: (p.log2_max_tb - 2) as u8,
        max_transform_hierarchy_depth_inter: 0,
        max_transform_hierarchy_depth_intra: 0,
        pcm_sample_bit_depth_luma_minus1: 0,
        pcm_sample_bit_depth_chroma_minus1: 0,
        log2_min_pcm_luma_coding_block_size_minus3: 0,
        log2_max_pcm_luma_coding_block_size_minus3: 0,
        vui_parameters_present_flag: 1,
        // aspect_ratio_info_present_flag (bit 0), vui_timing_info_present_flag (bit 3)
        vui_fields: u32::from(sar.is_some()) | (1 << 3),
        aspect_ratio_idc: if sar.is_some() { 255 } else { 0 },
        sar_width: sar.map_or(0, |s| s.0),
        sar_height: sar.map_or(0, |s| s.1),
        vui_num_units_in_tick: cfg.fps.1,
        vui_time_scale: cfg.fps.0,
        min_spatial_segmentation_idc: 0,
        max_bytes_per_pic_denom: 0,
        max_bits_per_min_cu_denom: 0,
        scc_fields: 0,
        va_reserved: [0; ffi::VA_PADDING_MEDIUM - 1],
    }
}

fn picture_params(current: VAPictureHEVC, reference: Option<VAPictureHEVC>, idr: bool) -> ffi::VAEncPictureParameterBufferHEVC {
    use ffi::enc_hevc_pic_bits as b;
    let mut refs = [VAPictureHEVC::INVALID; 15];
    if let Some(r) = reference {
        refs[0] = r;
    }
    let coding_type: u32 = if idr { 1 } else { 2 };
    let pic_fields = (u32::from(idr) << b::IDR_PIC_FLAG)
        | (coding_type << b::CODING_TYPE)
        | (1 << b::REFERENCE_PIC_FLAG)
        | (1 << b::CU_QP_DELTA_ENABLED_FLAG)
        | (1 << b::PPS_LOOP_FILTER_ACROSS_SLICES_ENABLED_FLAG);
    ffi::VAEncPictureParameterBufferHEVC {
        decoded_curr_pic: current,
        reference_frames: refs,
        coded_buf: ffi::VA_INVALID_ID,
        // no temporal MV prediction, so no collocated picture
        collocated_ref_pic_index: 0xff,
        last_picture: 0,
        pic_init_qp: INIT_QP,
        diff_cu_qp_delta_depth: 0,
        pps_cb_qp_offset: 0,
        pps_cr_qp_offset: 0,
        num_tile_columns_minus1: 0,
        num_tile_rows_minus1: 0,
        column_width_minus1: [0; 19],
        row_height_minus1: [0; 21],
        log2_parallel_merge_level_minus2: 0,
        ctu_max_bitsize_allowed: 0,
        num_ref_idx_l0_default_active_minus1: 0,
        num_ref_idx_l1_default_active_minus1: 0,
        slice_pic_parameter_set_id: 0,
        nal_unit_type: if idr { NAL_IDR_W_RADL } else { NAL_TRAIL_R },
        pic_fields,
        hierarchical_level_plus1: 0,
        va_byte_reserved: 0,
        scc_fields: 0,
        va_reserved: [0; ffi::VA_PADDING_HIGH - 1],
    }
}

fn slice_params(p: &SeqParams, idr: bool, reference: Option<VAPictureHEVC>) -> ffi::VAEncSliceParameterBufferHEVC {
    use ffi::enc_hevc_slice_bits as b;
    let ctb = 1u32 << p.log2_ctb;
    let ctus = p.coded_w.div_ceil(ctb).saturating_mul(p.coded_h.div_ceil(ctb));
    let mut list0 = [VAPictureHEVC::INVALID; 15];
    if let Some(r) = reference.filter(|_| !idr) {
        list0[0] = r;
    }
    let mut fields = (1 << b::LAST_SLICE_OF_PIC_FLAG) | (1 << b::SLICE_LOOP_FILTER_ACROSS_SLICES_ENABLED_FLAG);
    if !idr {
        fields |= (1 << b::NUM_REF_IDX_ACTIVE_OVERRIDE_FLAG) | (1 << b::COLLOCATED_FROM_L0_FLAG);
    }
    ffi::VAEncSliceParameterBufferHEVC {
        slice_segment_address: 0,
        num_ctu_in_slice: ctus,
        slice_type: if idr { SLICE_I } else { SLICE_P },
        slice_pic_parameter_set_id: 0,
        num_ref_idx_l0_active_minus1: 0,
        num_ref_idx_l1_active_minus1: 0,
        ref_pic_list0: list0,
        ref_pic_list1: [VAPictureHEVC::INVALID; 15],
        luma_log2_weight_denom: 0,
        delta_chroma_log2_weight_denom: 0,
        delta_luma_weight_l0: [0; 15],
        luma_offset_l0: [0; 15],
        delta_chroma_weight_l0: [[0; 2]; 15],
        chroma_offset_l0: [[0; 2]; 15],
        delta_luma_weight_l1: [0; 15],
        luma_offset_l1: [0; 15],
        delta_chroma_weight_l1: [[0; 2]; 15],
        chroma_offset_l1: [[0; 2]; 15],
        max_num_merge_cand: 5,
        // the PPS says init_qp 26 and the slice header the same QP
        slice_qp_delta: 0,
        slice_cb_qp_offset: 0,
        slice_cr_qp_offset: 0,
        slice_beta_offset_div2: 0,
        slice_tc_offset_div2: 0,
        slice_fields: fields,
        pred_weight_table_bit_offset: 0,
        pred_weight_table_bit_length: 0,
        va_reserved: [0; ffi::VA_PADDING_MEDIUM - 2],
    }
}

/// `nal` (header and payload, no start code) behind a 4-byte start code.
fn with_start_code(nal: &[u8], out: &mut Vec<u8>) {
    out.extend_from_slice(&[0, 0, 0, 1]);
    out.extend_from_slice(nal);
}

impl<A: EncAccel<Hevc>> HevcEncoder<A> {
    pub fn new(accel: A, cfg: EncodeConfig) -> std::result::Result<Self, String> {
        if cfg.width == 0 || cfg.height == 0 || !cfg.width.is_multiple_of(2) || !cfg.height.is_multiple_of(2) {
            return Err("VA-API encoding needs nonzero even dimensions".into());
        }
        if cfg.fps.0 == 0 || cfg.fps.1 == 0 {
            return Err("frame rate".into());
        }
        let params = seq_params(&cfg, level_idc(&cfg));
        let (vps, sps, pps) = (headers::vps(&params), headers::sps(&params), headers::pps(&params));
        let record = crate::nvenc::hevc::hevc_config(&vps, &sps, &pps, (cfg.width, cfg.height), 8)?;
        let seq = Box::new(sequence_params(&cfg, &params));
        Ok(Self {
            accel,
            cfg,
            params,
            vps,
            sps,
            pps,
            record,
            seq,
            since_idr: 0,
            reference: None,
            y: Vec::new(),
            u: Vec::new(),
            v: Vec::new(),
            ay: Vec::new(),
            au: Vec::new(),
            av: Vec::new(),
        })
    }

    /// The `general_level_idc` the SPS carries.
    pub fn level(&self) -> u8 {
        self.params.level_idc
    }

    /// VPS, SPS and PPS as the packed sequence header (start codes, escaped).
    fn packed_parameter_sets(&self) -> Packed {
        let mut data = Vec::new();
        for nal in [&self.vps, &self.sps, &self.pps] {
            with_start_code(nal, &mut data);
        }
        Packed { ty: ffi::VAEncPackedHeaderSequence, bit_length: u32::try_from(data.len().saturating_mul(8)).unwrap_or(u32::MAX), emulation: true, data }
    }

    /// The slice segment header as a packed header: start code, NAL header, header bits up to and
    /// including the byte alignment; the driver adds the emulation prevention bytes.
    fn packed_slice(&self, idr: bool, poc: i32) -> Packed {
        let s = SliceParams {
            idr,
            slice_type: u32::from(if idr { SLICE_I } else { SLICE_P }),
            poc,
            ref_deltas: if idr { Vec::new() } else { vec![-1] },
            ref_deltas_after: Vec::new(),
            num_ref: [if idr { 0 } else { 1 }, 0],
            col_from_l0: true,
            col_ref_idx: 0,
            qp: i32::from(INIT_QP),
            max_merge_cand: 5,
            address: 0,
            address_bits: 0,
        };
        let header = headers::slice_header(&self.params, &s);
        let mut w = BitWriter::new();
        let nal_type = if idr { NAL_IDR_W_RADL } else { NAL_TRAIL_R };
        w.write_bytes(&[0, 0, 0, 1, nal_type << 1, 1]);
        w.write_bytes(&header);
        let bit_length = u32::try_from(w.bit_len()).unwrap_or(u32::MAX);
        Packed { ty: ffi::VAEncPackedHeaderSlice, bit_length, emulation: false, data: w.finish() }
    }

    fn encode_picture(&mut self, f: &EncoderFrame<'_>) -> std::result::Result<EncodedPacket, String> {
        let (w, h) = (self.cfg.width as usize, self.cfg.height as usize);
        let (aw, ah) = self.cfg.aligned();
        cfa4_export::timed(cfa4_export::Stage::Convert, || cfa4_export::rgba_to_yuv420_8(f.rgba, w, h, &mut self.y, &mut self.u, &mut self.v));
        pad_plane(&self.y, w, h, aw as usize, ah as usize, &mut self.ay);
        pad_plane(&self.u, w / 2, h / 2, aw as usize / 2, ah as usize / 2, &mut self.au);
        pad_plane(&self.v, w / 2, h / 2, aw as usize / 2, ah as usize / 2, &mut self.av);

        let idr = self.reference.is_none() || self.since_idr >= self.cfg.keyint.max(1);
        if idr {
            self.since_idr = 0;
            self.reference = None;
        }
        // the POC counts the pictures since the IDR; the slice header sends its low bits and the
        // decoder keeps the high ones, as a reference is always the previous picture
        let poc = i32::try_from(self.since_idr).unwrap_or(i32::MAX);
        let recon_ids = self.accel.recon_ids();
        let recon = self.reference.map_or(0, |r| 1 - r.recon);
        let current = VAPictureHEVC { picture_id: pic_id(&recon_ids, recon), pic_order_cnt: poc, flags: 0, ..VAPictureHEVC::INVALID };
        let reference = self.reference.map(|r| VAPictureHEVC {
            picture_id: pic_id(&recon_ids, r.recon),
            pic_order_cnt: r.poc,
            flags: ffi::VA_PICTURE_HEVC_RPS_ST_CURR_BEFORE,
            ..VAPictureHEVC::INVALID
        });
        let pic = picture_params(current, reference, idr);
        let slice = slice_params(&self.params, idr, reference);
        let mut packed = Vec::new();
        if idr {
            packed.push(self.packed_parameter_sets());
        }
        packed.push(self.packed_slice(idr, poc));
        let misc = misc_params(&self.cfg);
        let job: Job<'_, Hevc> = Job { seq: &self.seq, pic: &pic, slice: &slice, misc: &misc, packed: &packed };
        let planes = Planes { width: aw, height: ah, y: &self.ay, u: &self.au, v: &self.av };
        let coded = self.accel.encode(&planes, recon, &job)?;
        let (data, key) = annexb_to_hvcc(&coded)?;
        if key != idr {
            return Err(format!(
                "the driver coded {} where an {} picture was asked for",
                if key { "an IDR picture" } else { "a P picture" },
                if idr { "IDR" } else { "P" }
            ));
        }
        self.reference = Some(Reference { recon, poc });
        self.since_idr += 1;
        Ok(EncodedPacket { data, key, duration: self.cfg.fps.1, composition_offset: 0 })
    }
}

impl<A: EncAccel<Hevc>> VideoEncoder for HevcEncoder<A> {
    fn backend(&self) -> &'static str {
        "vaapi"
    }

    fn sample_entry(&self) -> SampleEntry {
        let (w, h) = (u16::try_from(self.cfg.width).unwrap_or(u16::MAX), u16::try_from(self.cfg.height).unwrap_or(u16::MAX));
        SampleEntry::hevc(self.record.clone(), w, h)
    }

    fn timescale(&self) -> u32 {
        self.cfg.fps.0
    }

    fn encode(&mut self, f: &EncoderFrame<'_>) -> Result<Vec<EncodedPacket>> {
        if f.width != self.cfg.width || f.height != self.cfg.height {
            return Err(ExportError::Encode(format!("VA-API: a {}x{} picture for a {}x{} encoder", f.width, f.height, self.cfg.width, self.cfg.height)));
        }
        let need = (self.cfg.width as usize).saturating_mul(self.cfg.height as usize).saturating_mul(4);
        if f.rgba.len() < need {
            return Err(ExportError::Encode("VA-API: the picture is shorter than its size says".into()));
        }
        if f.hdr.is_some() {
            return Err(ExportError::Unsupported("VA-API HEVC (Main) does not take HDR pictures".into()));
        }
        let packet = self.encode_picture(f).map_err(|e| ExportError::Encode(format!("VA-API: {e}")))?;
        cfa4_export::note_hw_encode_frame();
        Ok(vec![packet])
    }

    fn flush(&mut self) -> Result<Vec<EncodedPacket>> {
        // no B pictures, no delay
        Ok(Vec::new())
    }
}

/// The coded bytes of a picture (Annex B) as an MP4 sample: the VCL NAL units with 4-byte lengths
/// (the parameter sets are in the `hvcC` record). `true` for an IDR picture. A stream without a
/// slice is an error.
pub fn annexb_to_hvcc(data: &[u8]) -> std::result::Result<(Vec<u8>, bool), String> {
    let mut out = Vec::with_capacity(data.len());
    let mut key = false;
    for unit in annexb_units(data)? {
        // the NAL unit type is bits 1..=6 of the first header byte
        let ty = (unit[0] >> 1) & 0x3f;
        if ty >= FIRST_NON_VCL || unit.len() < 3 {
            continue;
        }
        key |= ty == NAL_IDR_W_RADL || ty == NAL_IDR_N_LP;
        push_length_prefixed(&mut out, unit)?;
    }
    if out.is_empty() {
        return Err("the driver returned no slice".into());
    }
    Ok((out, key))
}

#[cfg(test)]
mod tests;
