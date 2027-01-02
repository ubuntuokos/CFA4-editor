//! H.264 encoding through VA-API (ADR 0004 phase 3, CFA4-ACCEL-G5-REMAINING-001 R2.3): the host
//! side, all safe code.
//!
//! CFA4 writes the SPS, PPS and slice headers itself with the software encoder's own bit writers
//! (`cfa4_h264enc::nal`, owner decision D5), so the headers are the same whatever the driver is;
//! the driver does the pictures. The stream is IDR + P pictures, one reference picture and no
//! B pictures (D5), CAVLC, 4:2:0 8-bit progressive, so every driver that has the profile can take
//! it. [`EncAccel`] is the hardware the encoder drives (the real one is `va::EncodeSession`; the
//! tests use a stand-in), [`H264Encoder`] puts it together as a [`VideoEncoder`].
//!
//! A failure to open (no profile, no entry point, a picture beyond the driver's limits) is the
//! caller's `Declined`; a failure in the middle of an export ends the export with an error, as
//! with NVENC: the two encoders write different streams, so it cannot be replayed in software.

use cfa4_bitstream::BitWriter;
use cfa4_export::{EncodedPacket, EncoderFrame, ExportError, Result, VideoEncoder};
use cfa4_h264enc::nal::{NAL_IDR, NAL_PPS, NAL_SLICE, NAL_SPS, Pps, SliceHeader, SliceType, Sps, Vui, nal, pick_level};
use cfa4_isobmff::{AvcConfig, SampleEntry};

use super::encode_caps::{EncodeCaps, PACKED_HEADERS};
use super::ffi::{self, VAPictureH264, VAProfile, VASurfaceID};

/// The most coded bytes one picture may come back with. A driver that claims more is broken (the
/// buffer is a few times the raw picture at worst): an error, never an allocation of its size.
pub const MAX_CODED_BYTES: usize = 64 << 20;
/// The coded-buffer size of a picture of `aligned_w × aligned_h`: the raw 4:2:0 size, with a floor
/// for tiny pictures. Intra pictures at the lowest QP stay within it.
pub fn coded_buffer_size(aligned_w: u32, aligned_h: u32) -> usize {
    let raw = (aligned_w as usize).saturating_mul(aligned_h as usize).saturating_mul(3) / 2;
    raw.saturating_add(raw / 2).clamp(1 << 16, MAX_CODED_BYTES)
}

/// Whether a driver's capabilities cover an H.264 encoder for pictures of `size` (macroblock
/// aligned) with CBR (`cbr`) or VBR: the rate-control mode, the three packed headers CFA4 writes,
/// and the largest picture. `Err` says what is missing (the export then stays on the CPU).
pub fn check_caps(caps: &EncodeCaps, size: (u32, u32), cbr: bool) -> std::result::Result<(), String> {
    let mode = if cbr { ffi::VA_RC_CBR } else { ffi::VA_RC_VBR };
    if !caps.supports(mode) {
        return Err(format!("the driver has no {} rate control for this profile", if cbr { "CBR" } else { "VBR" }));
    }
    if caps.packed_headers & PACKED_HEADERS != PACKED_HEADERS {
        return Err("the driver does not take the packed sequence, picture and slice headers".into());
    }
    if caps.max_size.0.is_some_and(|m| size.0 > m) || caps.max_size.1.is_some_and(|m| size.1 > m) {
        return Err(format!("a {}x{} picture is beyond the driver's limit", size.0, size.1));
    }
    Ok(())
}

/// The planes as NV12 into a mapped image: luma at `y_offset` with `y_pitch` bytes a row, the
/// interleaved chroma at `c_offset` with `c_pitch`. `Err` when the image is smaller than that.
pub fn fill_nv12(data: &mut [u8], planes: &Planes<'_>, y_pitch: usize, y_offset: usize, c_pitch: usize, c_offset: usize) -> std::result::Result<(), String> {
    let (w, h) = (planes.width as usize, planes.height as usize);
    let (cw, ch) = (w / 2, h / 2);
    if planes.y.len() < w * h || planes.u.len() < cw * ch || planes.v.len() < cw * ch {
        return Err("the planes are smaller than the picture".into());
    }
    if y_pitch < w || c_pitch < w {
        return Err("the image rows are narrower than the picture".into());
    }
    for row in 0..h {
        let at = y_offset.saturating_add(row.saturating_mul(y_pitch));
        let dst = data.get_mut(at..at.saturating_add(w)).ok_or("the image is smaller than the picture (luma)")?;
        dst.copy_from_slice(&planes.y[row * w..(row + 1) * w]);
    }
    for row in 0..ch {
        let at = c_offset.saturating_add(row.saturating_mul(c_pitch));
        let dst = data.get_mut(at..at.saturating_add(w)).ok_or("the image is smaller than the picture (chroma)")?;
        for (x, pair) in dst.chunks_exact_mut(2).enumerate() {
            pair[0] = planes.u[row * cw + x];
            pair[1] = planes.v[row * cw + x];
        }
    }
    Ok(())
}

/// The H.264 profile of the stream (what the export settings call Baseline, Main and High).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Profile {
    /// Constrained Baseline.
    Baseline,
    Main,
    High,
}

impl Profile {
    /// The VA profile asked of the driver.
    pub fn va(self) -> VAProfile {
        match self {
            Profile::Baseline => ffi::VAProfileH264ConstrainedBaseline,
            Profile::Main => ffi::VAProfileH264Main,
            Profile::High => ffi::VAProfileH264High,
        }
    }
    /// `profile_idc` and the constraint flags of the SPS.
    fn idc(self) -> (u8, u8) {
        match self {
            // constraint_set1_flag: the stream is Main-compatible; it uses nothing beyond Baseline
            Profile::Baseline => (66, 0x40),
            Profile::Main => (77, 0),
            Profile::High => (100, 0),
        }
    }
}

/// What the encoder is asked for. Sizes are even and nonzero (checked by the caller).
#[derive(Clone, Debug)]
pub struct EncodeConfig {
    pub width: u32,
    pub height: u32,
    /// Frame rate as `num / den` (the MP4 timescale is `num`, a picture lasts `den`).
    pub fps: (u32, u32),
    pub bitrate_kbps: u32,
    pub max_bitrate_kbps: u32,
    /// CBR; otherwise VBR.
    pub cbr: bool,
    /// Distance between IDR pictures.
    pub keyint: u32,
    pub profile: Profile,
    /// A requested level (raised when the stream needs more).
    pub level: Option<u8>,
    /// Pixel aspect ratio, when not square.
    pub sar: Option<(u32, u32)>,
    /// VUI colour description (code points).
    pub colour: (u8, u8, u8),
}

impl EncodeConfig {
    pub fn aligned(&self) -> (u32, u32) {
        (self.width.next_multiple_of(16), self.height.next_multiple_of(16))
    }
    fn level_idc(&self) -> u8 {
        let (aw, ah) = self.aligned();
        let fps = f64::from(self.fps.0) / f64::from(self.fps.1.max(1));
        let needed = pick_level(aw / 16, ah / 16, fps, 2, Some(self.max_bitrate_kbps.max(self.bitrate_kbps)), false);
        self.level.map_or(needed, |l| cfa4_h264enc::nal::level_at_least(l, needed))
    }
}

const LOG2_MAX_FRAME_NUM: u32 = 8;
const LOG2_MAX_POC_LSB: u32 = 8;
/// Initial QP; the rate control moves it from there.
pub(super) const INIT_QP: u8 = 26;

/// The planes of one input picture, padded to the macroblock grid (`width × height` luma samples,
/// half of each for the two chroma planes).
pub struct Planes<'a> {
    pub width: u32,
    pub height: u32,
    pub y: &'a [u8],
    pub u: &'a [u8],
    pub v: &'a [u8],
}

/// A packed header the driver puts into the stream (type, exact bit length, bytes).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Packed {
    pub ty: u32,
    pub bit_length: u32,
    /// The data has its emulation prevention bytes already (SPS, PPS); the slice header is raw.
    pub emulation: bool,
    pub data: Vec<u8>,
}

/// A rate-control parameter buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Misc {
    RateControl(ffi::VAEncMiscParameterRateControl),
    FrameRate(ffi::VAEncMiscParameterFrameRate),
    Hrd(ffi::VAEncMiscParameterHRD),
}

/// The three parameter buffers of a codec's encode job (H.264 here, HEVC in `encode_hevc`).
pub trait VaCodec {
    type Seq: Copy;
    type Pic: Copy;
    type Slice: Copy;
    /// Point the picture buffer at the coded buffer and at the reconstruction surface being made.
    fn target(pic: &mut Self::Pic, coded: ffi::VABufferID, recon: VASurfaceID);
}

/// The H.264 buffers.
pub struct H264;

impl VaCodec for H264 {
    type Seq = ffi::VAEncSequenceParameterBufferH264;
    type Pic = ffi::VAEncPictureParameterBufferH264;
    type Slice = ffi::VAEncSliceParameterBufferH264;
    fn target(pic: &mut Self::Pic, coded: ffi::VABufferID, recon: VASurfaceID) {
        pic.coded_buf = coded;
        pic.CurrPic.picture_id = recon;
    }
}

/// Everything the driver is given for one picture besides the pixels.
pub struct Job<'a, C: VaCodec = H264> {
    pub seq: &'a C::Seq,
    pub pic: &'a C::Pic,
    pub slice: &'a C::Slice,
    pub misc: &'a [Misc],
    pub packed: &'a [Packed],
}

/// The hardware an [`H264Encoder`] (or the HEVC one) drives.
pub trait EncAccel<C: VaCodec = H264>: Send {
    /// The VA ids of the two reconstruction surfaces (the picture being encoded and its reference
    /// swap between them).
    fn recon_ids(&self) -> [VASurfaceID; 2];
    /// Encode `planes` into reconstruction surface `recon` with `job`; the coded bytes of the
    /// picture (Annex B, the packed headers included) come back.
    fn encode(&mut self, planes: &Planes<'_>, recon: usize, job: &Job<'_, C>) -> std::result::Result<Vec<u8>, String>;
}

/// The reference picture the next P picture predicts from.
#[derive(Clone, Copy, Debug)]
struct Reference {
    recon: usize,
    frame_num: u32,
    poc: i32,
}

/// The H.264 encoder: IDR + P, one reference, headers by CFA4.
pub struct H264Encoder<A: EncAccel> {
    accel: A,
    cfg: EncodeConfig,
    sps_nal: Vec<u8>,
    pps_nal: Vec<u8>,
    seq: Box<ffi::VAEncSequenceParameterBufferH264>,
    level: u8,
    /// Pictures since (and including) the last IDR picture; 0 before the first.
    since_idr: u32,
    idr_pic_id: u32,
    reference: Option<Reference>,
    y: Vec<u8>,
    u: Vec<u8>,
    v: Vec<u8>,
    ay: Vec<u8>,
    au: Vec<u8>,
    av: Vec<u8>,
}

pub(super) fn pic_id(recon_ids: &[VASurfaceID; 2], recon: usize) -> VASurfaceID {
    recon_ids.get(recon).copied().unwrap_or(ffi::VA_INVALID_SURFACE)
}

impl<A: EncAccel> H264Encoder<A> {
    pub fn new(accel: A, cfg: EncodeConfig) -> std::result::Result<Self, String> {
        if cfg.width == 0 || cfg.height == 0 || !cfg.width.is_multiple_of(2) || !cfg.height.is_multiple_of(2) {
            return Err("VA-API encoding needs nonzero even dimensions".into());
        }
        if cfg.fps.0 == 0 || cfg.fps.1 == 0 {
            return Err("frame rate".into());
        }
        let (aw, ah) = cfg.aligned();
        let level = cfg.level_idc();
        let (profile_idc, constraint_flags) = cfg.profile.idc();
        let colour = cfg.colour;
        let sps = Sps {
            id: 0,
            profile_idc,
            constraint_flags,
            level_idc: level,
            width_mbs: aw / 16,
            height_mbs: ah / 16,
            crop_right: aw - cfg.width,
            crop_bottom: ah - cfg.height,
            log2_max_frame_num: LOG2_MAX_FRAME_NUM,
            log2_max_poc_lsb: LOG2_MAX_POC_LSB,
            max_num_ref_frames: 1,
            vui: Vui {
                sar: cfg.sar.map_or((1, 1), |(n, d)| (u16::try_from(n).unwrap_or(u16::MAX), u16::try_from(d).unwrap_or(u16::MAX))),
                video_full_range: false,
                colour_primaries: colour.0,
                transfer: colour.1,
                matrix: colour.2,
                num_units_in_tick: cfg.fps.1,
                time_scale: cfg.fps.0.saturating_mul(2),
                max_num_reorder_frames: 0,
                max_dec_frame_buffering: 1,
            },
        };
        let pps = Pps { id: 0, sps_id: 0, cabac: false, pic_init_qp: i32::from(INIT_QP), chroma_qp_offset: 0, transform_8x8: false, high: profile_idc == 100 };
        let sps_nal = nal(3, NAL_SPS, &sps.rbsp());
        let pps_nal = nal(3, NAL_PPS, &pps.rbsp());
        let seq = Box::new(sequence_params(&cfg, &sps));
        Ok(Self {
            accel,
            cfg,
            sps_nal,
            pps_nal,
            seq,
            level,
            since_idr: 0,
            idr_pic_id: 0,
            reference: None,
            y: Vec::new(),
            u: Vec::new(),
            v: Vec::new(),
            ay: Vec::new(),
            au: Vec::new(),
            av: Vec::new(),
        })
    }

    /// The `level_idc` the SPS carries.
    pub fn level(&self) -> u8 {
        self.level
    }

    /// The picture's slice header as a packed header: start code, NAL header, header bits.
    fn packed_slice(&self, idr: bool, frame_num: u32, poc_lsb: u32) -> Packed {
        let nal_ref_idc: u8 = if idr { 3 } else { 2 };
        let header = SliceHeader {
            first_mb: 0,
            slice_type: if idr { SliceType::I } else { SliceType::P },
            nal_ref_idc,
            idr,
            idr_pic_id: self.idr_pic_id,
            frame_num,
            log2_max_frame_num: LOG2_MAX_FRAME_NUM,
            poc_lsb,
            log2_max_poc_lsb: LOG2_MAX_POC_LSB,
            l0_modification: None,
            pps_id: 0,
            cabac: false,
            slice_qp: i32::from(INIT_QP),
            pic_init_qp: i32::from(INIT_QP),
            disable_deblocking: 0,
            alpha_offset_div2: 0,
            beta_offset_div2: 0,
        };
        let mut w = BitWriter::new();
        w.write_bytes(&[0, 0, 0, 1, (nal_ref_idc << 5) | if idr { NAL_IDR } else { NAL_SLICE }]);
        header.write(&mut w);
        let bit_length = u32::try_from(w.bit_len()).unwrap_or(u32::MAX);
        Packed { ty: ffi::VAEncPackedHeaderSlice, bit_length, emulation: false, data: w.finish() }
    }

    fn packed_nal(&self, ty: u32, nal: &[u8]) -> Packed {
        let mut data = vec![0, 0, 0, 1];
        data.extend_from_slice(nal);
        Packed { ty, bit_length: u32::try_from(data.len().saturating_mul(8)).unwrap_or(u32::MAX), emulation: true, data }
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
            self.idr_pic_id = (self.idr_pic_id + 1) & 1;
            self.reference = None;
        }
        let frame_num = if idr { 0 } else { self.reference.map_or(0, |r| (r.frame_num + 1) % (1 << LOG2_MAX_FRAME_NUM)) };
        let poc = i32::try_from(self.since_idr.saturating_mul(2) % (1 << LOG2_MAX_POC_LSB)).unwrap_or(0);
        let recon_ids = self.accel.recon_ids();
        let recon = self.reference.map_or(0, |r| 1 - r.recon);

        let current = VAPictureH264 {
            picture_id: pic_id(&recon_ids, recon),
            frame_idx: frame_num,
            flags: 0,
            TopFieldOrderCnt: poc,
            BottomFieldOrderCnt: poc,
            ..VAPictureH264::INVALID
        };
        let mut refs = [VAPictureH264::INVALID; 16];
        let mut ref_list0 = [VAPictureH264::INVALID; 32];
        if let Some(r) = self.reference {
            let p = VAPictureH264 {
                picture_id: pic_id(&recon_ids, r.recon),
                frame_idx: r.frame_num,
                flags: ffi::VA_PICTURE_H264_SHORT_TERM_REFERENCE,
                TopFieldOrderCnt: r.poc,
                BottomFieldOrderCnt: r.poc,
                ..VAPictureH264::INVALID
            };
            refs[0] = p;
            ref_list0[0] = p;
        }
        let pic = picture_params(current, refs, idr, frame_num);
        let slice = slice_params(&self.seq, idr, self.idr_pic_id, u32::try_from(poc).unwrap_or(0), ref_list0);
        let mut packed = Vec::new();
        if idr {
            packed.push(self.packed_nal(ffi::VAEncPackedHeaderSequence, &self.sps_nal));
            packed.push(self.packed_nal(ffi::VAEncPackedHeaderPicture, &self.pps_nal));
        }
        packed.push(self.packed_slice(idr, frame_num, u32::try_from(poc).unwrap_or(0)));
        let misc = misc_params(&self.cfg);
        let job: Job<'_, H264> = Job { seq: &*self.seq, pic: &pic, slice: &slice, misc: &misc, packed: &packed };
        let planes = Planes { width: aw, height: ah, y: &self.ay, u: &self.au, v: &self.av };
        let coded = self.accel.encode(&planes, recon, &job)?;
        let (data, key) = annexb_to_avcc(&coded)?;
        if key != idr {
            return Err(format!(
                "the driver coded {} where an {} picture was asked for",
                if key { "an IDR picture" } else { "a P picture" },
                if idr { "IDR" } else { "P" }
            ));
        }
        self.reference = Some(Reference { recon, frame_num, poc });
        self.since_idr += 1;
        Ok(EncodedPacket { data, key, duration: self.cfg.fps.1, composition_offset: 0 })
    }
}

impl<A: EncAccel> VideoEncoder for H264Encoder<A> {
    fn backend(&self) -> &'static str {
        "vaapi"
    }

    fn sample_entry(&self) -> SampleEntry {
        let (w, h) = (u16::try_from(self.cfg.width).unwrap_or(u16::MAX), u16::try_from(self.cfg.height).unwrap_or(u16::MAX));
        // the first byte of a NAL unit is its header; the record holds the units as they are
        SampleEntry::avc(AvcConfig::new(vec![self.sps_nal.clone()], vec![self.pps_nal.clone()], 4), w, h)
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
            return Err(ExportError::Unsupported("VA-API H.264 does not take HDR pictures".into()));
        }
        let packet = self
            .encode_picture(f)
            .map_err(|e| ExportError::Encode(format!("VA-API: {e} (turn Export ▸ Hardware encoding off to use the software encoder)")))?;
        cfa4_export::note_hw_encode_frame();
        Ok(vec![packet])
    }

    fn flush(&mut self) -> Result<Vec<EncodedPacket>> {
        // no B pictures, no delay: every picture came out with its own `encode`
        Ok(Vec::new())
    }
}

/// `src` (`w × h`) into `dst` (`aw × ah`), the extra columns and rows copies of the last ones.
pub fn pad_plane(src: &[u8], w: usize, h: usize, aw: usize, ah: usize, dst: &mut Vec<u8>) {
    dst.clear();
    dst.reserve(aw.saturating_mul(ah));
    for row in 0..ah {
        let r = row.min(h.saturating_sub(1));
        let line = src.get(r * w..(r + 1) * w).unwrap_or(&[]);
        dst.extend_from_slice(line);
        let last = line.last().copied().unwrap_or(0);
        dst.resize((row + 1) * aw, last);
    }
}

/// The sequence parameters of the driver, in step with the SPS.
fn sequence_params(cfg: &EncodeConfig, sps: &Sps) -> ffi::VAEncSequenceParameterBufferH264 {
    use ffi::enc_seq_bits as b;
    let (aw, ah) = cfg.aligned();
    let seq_fields = (1 << b::CHROMA_FORMAT_IDC)
        | (1 << b::FRAME_MBS_ONLY_FLAG)
        | (1 << b::DIRECT_8X8_INFERENCE_FLAG)
        | ((LOG2_MAX_FRAME_NUM - 4) << b::LOG2_MAX_FRAME_NUM_MINUS4)
        | ((LOG2_MAX_POC_LSB - 4) << b::LOG2_MAX_PIC_ORDER_CNT_LSB_MINUS4);
    let (sar_w, sar_h) = sps.vui.sar;
    ffi::VAEncSequenceParameterBufferH264 {
        seq_parameter_set_id: 0,
        level_idc: sps.level_idc,
        intra_period: cfg.keyint.max(1),
        intra_idr_period: cfg.keyint.max(1),
        ip_period: 1,
        bits_per_second: cfg.bitrate_kbps.saturating_mul(1000),
        max_num_ref_frames: 1,
        picture_width_in_mbs: u16::try_from(aw / 16).unwrap_or(u16::MAX),
        picture_height_in_mbs: u16::try_from(ah / 16).unwrap_or(u16::MAX),
        seq_fields,
        bit_depth_luma_minus8: 0,
        bit_depth_chroma_minus8: 0,
        num_ref_frames_in_pic_order_cnt_cycle: 0,
        offset_for_non_ref_pic: 0,
        offset_for_top_to_bottom_field: 0,
        offset_for_ref_frame: [0; 256],
        frame_cropping_flag: u8::from(aw != cfg.width || ah != cfg.height),
        frame_crop_left_offset: 0,
        frame_crop_right_offset: (aw - cfg.width) / 2,
        frame_crop_top_offset: 0,
        frame_crop_bottom_offset: (ah - cfg.height) / 2,
        vui_parameters_present_flag: 1,
        vui_fields: 0,
        aspect_ratio_idc: if (sar_w, sar_h) == (1, 1) { 1 } else { 255 },
        sar_width: u32::from(sar_w),
        sar_height: u32::from(sar_h),
        num_units_in_tick: sps.vui.num_units_in_tick,
        time_scale: sps.vui.time_scale,
        va_reserved: [0; ffi::VA_PADDING_LOW],
    }
}

fn picture_params(current: VAPictureH264, refs: [VAPictureH264; 16], idr: bool, frame_num: u32) -> ffi::VAEncPictureParameterBufferH264 {
    use ffi::enc_pic_bits as b;
    let pic_fields = (u32::from(idr) << b::IDR_PIC_FLAG) | (1 << b::REFERENCE_PIC_FLAG) | (1 << b::DEBLOCKING_FILTER_CONTROL_PRESENT_FLAG);
    ffi::VAEncPictureParameterBufferH264 {
        CurrPic: current,
        ReferenceFrames: refs,
        coded_buf: ffi::VA_INVALID_ID,
        pic_parameter_set_id: 0,
        seq_parameter_set_id: 0,
        last_picture: 0,
        frame_num: u16::try_from(frame_num).unwrap_or(0),
        pic_init_qp: INIT_QP,
        num_ref_idx_l0_active_minus1: 0,
        num_ref_idx_l1_active_minus1: 0,
        chroma_qp_index_offset: 0,
        second_chroma_qp_index_offset: 0,
        pic_fields,
        va_reserved: [0; ffi::VA_PADDING_LOW],
    }
}

fn slice_params(
    seq: &ffi::VAEncSequenceParameterBufferH264,
    idr: bool,
    idr_pic_id: u32,
    poc_lsb: u32,
    ref_list0: [VAPictureH264; 32],
) -> ffi::VAEncSliceParameterBufferH264 {
    let mbs = u32::from(seq.picture_width_in_mbs) * u32::from(seq.picture_height_in_mbs);
    ffi::VAEncSliceParameterBufferH264 {
        macroblock_address: 0,
        num_macroblocks: mbs,
        macroblock_info: ffi::VA_INVALID_ID,
        slice_type: if idr { 2 } else { 0 },
        pic_parameter_set_id: 0,
        idr_pic_id: u16::try_from(idr_pic_id).unwrap_or(0),
        pic_order_cnt_lsb: u16::try_from(poc_lsb).unwrap_or(0),
        delta_pic_order_cnt_bottom: 0,
        delta_pic_order_cnt: [0; 2],
        direct_spatial_mv_pred_flag: 0,
        num_ref_idx_active_override_flag: 0,
        num_ref_idx_l0_active_minus1: 0,
        num_ref_idx_l1_active_minus1: 0,
        RefPicList0: ref_list0,
        RefPicList1: [VAPictureH264::INVALID; 32],
        luma_log2_weight_denom: 0,
        chroma_log2_weight_denom: 0,
        luma_weight_l0_flag: 0,
        luma_weight_l0: [0; 32],
        luma_offset_l0: [0; 32],
        chroma_weight_l0_flag: 0,
        chroma_weight_l0: [[0; 2]; 32],
        chroma_offset_l0: [[0; 2]; 32],
        luma_weight_l1_flag: 0,
        luma_weight_l1: [0; 32],
        luma_offset_l1: [0; 32],
        chroma_weight_l1_flag: 0,
        chroma_weight_l1: [[0; 2]; 32],
        chroma_offset_l1: [[0; 2]; 32],
        cabac_init_idc: 0,
        slice_qp_delta: 0,
        disable_deblocking_filter_idc: 0,
        slice_alpha_c0_offset_div2: 0,
        slice_beta_offset_div2: 0,
        va_reserved: [0; ffi::VA_PADDING_LOW],
    }
}

/// The rate-control buffers: bit rate (CBR: the target; VBR: the target and the ceiling), the
/// frame rate, and the video buffer (one second at the ceiling, half full to start).
pub(super) fn misc_params(cfg: &EncodeConfig) -> [Misc; 3] {
    let target = cfg.bitrate_kbps.saturating_mul(1000);
    let ceiling = cfg.max_bitrate_kbps.max(cfg.bitrate_kbps).saturating_mul(1000);
    let (bits_per_second, target_percentage) =
        if cfg.cbr { (target, 100) } else { (ceiling, u32::try_from(u64::from(target) * 100 / u64::from(ceiling.max(1))).unwrap_or(100).clamp(1, 100)) };
    let buffer = ceiling.max(target);
    [
        Misc::RateControl(ffi::VAEncMiscParameterRateControl {
            bits_per_second,
            target_percentage,
            window_size: 1000,
            initial_qp: u32::from(INIT_QP),
            min_qp: 0,
            max_qp: 51,
            ..Default::default()
        }),
        Misc::FrameRate(ffi::VAEncMiscParameterFrameRate { framerate: cfg.fps.0 | (cfg.fps.1 << 16), framerate_flags: 0, ..Default::default() }),
        Misc::Hrd(ffi::VAEncMiscParameterHRD { initial_buffer_fullness: buffer / 2, buffer_size: buffer, ..Default::default() }),
    ]
}

/// The coded bytes of a picture (Annex B) as an MP4 sample: the slice NAL units with 4-byte
/// lengths (the parameter sets are in the sample entry). `true` when it is an IDR picture. A
/// stream without a slice, or a NAL unit the length does not fit, is an error.
pub fn annexb_to_avcc(data: &[u8]) -> std::result::Result<(Vec<u8>, bool), String> {
    let mut out = Vec::with_capacity(data.len());
    let mut key = false;
    for unit in annexb_units(data)? {
        let ty = unit[0] & 0x1f;
        if ty != NAL_SLICE && ty != NAL_IDR {
            continue;
        }
        key |= ty == NAL_IDR;
        push_length_prefixed(&mut out, unit)?;
    }
    if out.is_empty() {
        return Err("the driver returned no slice".into());
    }
    Ok((out, key))
}

/// The NAL units of an Annex B stream (without start codes and trailing zero bytes), none empty.
pub(super) fn annexb_units(data: &[u8]) -> std::result::Result<Vec<&[u8]>, String> {
    if data.len() > MAX_CODED_BYTES {
        return Err(format!("the driver returned {} bytes for one picture", data.len()));
    }
    // the start codes: `00 00 01` (a longer one is a zero byte before it)
    let mut starts = Vec::new();
    let mut i = 0;
    while i + 3 <= data.len() {
        if data[i] == 0 && data[i + 1] == 0 && data[i + 2] == 1 {
            starts.push(i + 3);
            i += 3;
        } else {
            i += 1;
        }
    }
    let mut units = Vec::with_capacity(starts.len());
    for (n, &begin) in starts.iter().enumerate() {
        let mut end = starts.get(n + 1).map_or(data.len(), |&next| next - 3);
        // the zero bytes before the next start code (and the trailing ones) are not part of the unit
        while end > begin && data.get(end - 1) == Some(&0) {
            end -= 1;
        }
        if let Some(unit) = data.get(begin..end).filter(|u| !u.is_empty()) {
            units.push(unit);
        }
    }
    Ok(units)
}

/// `unit` with its 4-byte big-endian length in front, appended to `out`.
pub(super) fn push_length_prefixed(out: &mut Vec<u8>, unit: &[u8]) -> std::result::Result<(), String> {
    let len = u32::try_from(unit.len()).map_err(|_| "a NAL unit longer than 4 GiB".to_string())?;
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(unit);
    Ok(())
}

#[cfg(test)]
mod tests;
