//! The VA-API H.264 encoder against a stand-in for the hardware: the stream's structure (IDR and
//! P pictures, frame numbers, references), the headers (read back with the software decoder's own
//! parsers), the coded data's conversion and every way the driver can answer wrongly.

use std::sync::{Arc, Mutex};

use cfa4_bitstream::{BitReader, unescape_rbsp};
use cfa4_export::{EncoderFrame, ExportError, VideoEncoder};
use cfa4_h264::params::Sps as DecodedSps;

use super::*;

const RECON: [VASurfaceID; 2] = [101, 102];

/// What the stand-in saw of one picture.
#[derive(Clone, Debug)]
struct Seen {
    recon: usize,
    idr: bool,
    frame_num: u16,
    poc_lsb: u16,
    cur_id: VASurfaceID,
    ref0: Option<(VASurfaceID, u32)>,
    packed: Vec<Packed>,
    misc: usize,
    planes: (u32, u32, usize),
}

#[derive(Clone)]
enum Answer {
    /// A valid picture of the kind asked for.
    Normal,
    Fail(String),
    Raw(Vec<u8>),
    /// A P picture, whatever was asked.
    AlwaysP,
}

struct Fake {
    seen: Arc<Mutex<Vec<Seen>>>,
    answer: Arc<Mutex<Answer>>,
}

fn annexb(ty: u8, payload: &[u8]) -> Vec<u8> {
    let mut v = vec![0, 0, 0, 1, (3 << 5) | ty];
    v.extend_from_slice(payload);
    v
}

impl EncAccel for Fake {
    fn recon_ids(&self) -> [VASurfaceID; 2] {
        RECON
    }
    fn encode(&mut self, planes: &Planes<'_>, recon: usize, job: &Job<'_>) -> std::result::Result<Vec<u8>, String> {
        let idr = job.pic.pic_fields & 1 != 0;
        let r = job.pic.ReferenceFrames[0];
        self.seen.lock().unwrap().push(Seen {
            recon,
            idr,
            frame_num: job.pic.frame_num,
            poc_lsb: job.slice.pic_order_cnt_lsb,
            cur_id: job.pic.CurrPic.picture_id,
            ref0: (r.flags & ffi::VA_PICTURE_H264_INVALID == 0).then_some((r.picture_id, r.frame_idx)),
            packed: job.packed.to_vec(),
            misc: job.misc.len(),
            planes: (planes.width, planes.height, planes.y.len()),
        });
        match self.answer.lock().unwrap().clone() {
            Answer::Fail(e) => Err(e),
            Answer::Raw(b) => Ok(b),
            Answer::AlwaysP => Ok(annexb(1, &[0xAA, 0xBB])),
            Answer::Normal => {
                let mut out = Vec::new();
                if idr {
                    out.extend(annexb(7, &[1]));
                    out.extend(annexb(8, &[2]));
                }
                out.extend(annexb(if idr { 5 } else { 1 }, &[0x88, 0, 0, 0x42]));
                Ok(out)
            }
        }
    }
}

fn avc_of(e: &H264Encoder<Fake>) -> AvcConfig {
    match e.sample_entry().codec {
        cfa4_isobmff::CodecConfig::Avc(c) => c,
        other => panic!("not an avc entry: {other:?}"),
    }
}

fn cfg(w: u32, h: u32) -> EncodeConfig {
    EncodeConfig {
        width: w,
        height: h,
        fps: (30, 1),
        bitrate_kbps: 8000,
        max_bitrate_kbps: 12000,
        cbr: false,
        keyint: 3,
        profile: Profile::High,
        level: None,
        sar: None,
        colour: (1, 1, 1),
    }
}

fn encoder(c: EncodeConfig) -> (H264Encoder<Fake>, Arc<Mutex<Vec<Seen>>>, Arc<Mutex<Answer>>) {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let answer = Arc::new(Mutex::new(Answer::Normal));
    let e = H264Encoder::new(Fake { seen: seen.clone(), answer: answer.clone() }, c).unwrap();
    (e, seen, answer)
}

fn frame(w: u32, h: u32, rgba: &[u8], index: u64) -> EncoderFrame<'_> {
    EncoderFrame { width: w, height: h, rgba, hdr: None, index }
}

#[test]
fn idr_every_keyint_pictures_and_p_pictures_in_between() {
    let (mut e, seen, _) = encoder(cfg(32, 16));
    let rgba = vec![90u8; 32 * 16 * 4];
    let mut keys = Vec::new();
    for i in 0..7 {
        let p = e.encode(&frame(32, 16, &rgba, i)).unwrap();
        assert_eq!(p.len(), 1);
        keys.push(p[0].key);
        assert_eq!((p[0].duration, p[0].composition_offset), (1, 0));
    }
    assert_eq!(keys, [true, false, false, true, false, false, true]);
    let seen = seen.lock().unwrap();
    assert_eq!(seen.iter().map(|s| s.frame_num).collect::<Vec<_>>(), [0, 1, 2, 0, 1, 2, 0]);
    assert_eq!(seen.iter().map(|s| s.poc_lsb).collect::<Vec<_>>(), [0, 2, 4, 0, 2, 4, 0]);
    // the picture and its reference swap between the two surfaces; an IDR picture has no reference
    assert_eq!(seen.iter().map(|s| s.recon).collect::<Vec<_>>(), [0, 1, 0, 0, 1, 0, 0]);
    assert!(seen[0].ref0.is_none() && seen[3].ref0.is_none() && seen[6].ref0.is_none());
    assert_eq!(seen[1].ref0, Some((RECON[0], 0)));
    assert_eq!(seen[2].ref0, Some((RECON[1], 1)));
    for s in seen.iter() {
        assert_eq!(s.cur_id, RECON[s.recon]);
        assert_eq!(s.misc, 3);
    }
}

#[test]
fn parameter_sets_only_on_idr_pictures_and_the_slice_header_always() {
    let (mut e, seen, _) = encoder(cfg(32, 16));
    let rgba = vec![0u8; 32 * 16 * 4];
    for i in 0..4 {
        e.encode(&frame(32, 16, &rgba, i)).unwrap();
    }
    let seen = seen.lock().unwrap();
    let types = |s: &Seen| s.packed.iter().map(|p| p.ty).collect::<Vec<_>>();
    assert_eq!(types(&seen[0]), [ffi::VAEncPackedHeaderSequence, ffi::VAEncPackedHeaderPicture, ffi::VAEncPackedHeaderSlice]);
    assert_eq!(types(&seen[1]), [ffi::VAEncPackedHeaderSlice]);
    assert_eq!(types(&seen[3]), types(&seen[0]));
    // SPS and PPS are the ones of the sample entry, with a start code and their own escaping
    let avc = avc_of(&e);
    assert_eq!(&seen[0].packed[0].data[..4], &[0, 0, 0, 1]);
    assert_eq!(&seen[0].packed[0].data[4..], &avc.sps[0][..]);
    assert_eq!(&seen[0].packed[1].data[4..], &avc.pps[0][..]);
    assert!(seen[0].packed[0].emulation && seen[0].packed[1].emulation && !seen[0].packed[2].emulation);
}

#[test]
fn the_sps_reads_back_with_the_software_decoders_parser() {
    // 1918x1078: not a multiple of 16, so the picture is coded larger and cropped
    let (e, _, _) = encoder(cfg(1918, 1078));
    let avc = avc_of(&e);
    let rbsp = unescape_rbsp(&avc.sps[0][1..]);
    let sps = DecodedSps::parse(&rbsp).unwrap();
    assert_eq!((sps.pic_width_in_mbs, sps.pic_height_in_map_units), (120, 68));
    assert_eq!(sps.profile_idc, 100);
    assert!(sps.frame_mbs_only);
    assert_eq!(sps.max_num_ref_frames, 1);
    assert_eq!(sps.pic_order_cnt_type, 0);
    assert_eq!(sps.log2_max_frame_num, LOG2_MAX_FRAME_NUM);
    assert_eq!(sps.log2_max_poc_lsb, LOG2_MAX_POC_LSB);
    // 2 columns and 10 rows of the 1920x1088 grid are cropped: the decoder gets 1918x1078
    assert_eq!(sps.frame_crop, Some((0, 1, 0, 5)));
    assert_eq!(sps.level_idc, e.level());
    assert!(e.level() >= 40, "1080p30 at 12 Mbit/s needs level 4.0 or more, got {}", e.level());
    // and the driver is told the same
    assert_eq!((e.seq.picture_width_in_mbs, e.seq.picture_height_in_mbs), (120, 68));
    assert_eq!((e.seq.frame_crop_right_offset, e.seq.frame_crop_bottom_offset), (1, 5));
    assert_eq!(e.seq.level_idc, e.level());
}

#[test]
fn the_slice_header_is_the_decoders_slice_header() {
    let (mut e, seen, _) = encoder(cfg(32, 16));
    let rgba = vec![0u8; 32 * 16 * 4];
    for i in 0..2 {
        e.encode(&frame(32, 16, &rgba, i)).unwrap();
    }
    let seen = seen.lock().unwrap();
    for (s, (slice_type, frame_num)) in seen.iter().zip([(2, 0), (0, 1)]) {
        let p = s.packed.last().unwrap();
        assert_eq!(p.ty, ffi::VAEncPackedHeaderSlice);
        // start code, NAL header (nal_ref_idc, type), then the header bits
        assert_eq!(&p.data[..4], &[0, 0, 0, 1]);
        assert_eq!(p.data[4] & 0x1f, if s.idr { 5 } else { 1 });
        let mut r = BitReader::new(&p.data[5..]);
        assert_eq!(r.read_ue().unwrap(), 0, "first_mb_in_slice");
        assert_eq!(r.read_ue().unwrap(), slice_type, "slice_type");
        assert_eq!(r.read_ue().unwrap(), 0, "pic_parameter_set_id");
        assert_eq!(r.read_bits(LOG2_MAX_FRAME_NUM).unwrap(), frame_num, "frame_num");
        // the exact length is what the driver continues after
        assert!(p.bit_length as usize > 5 * 8 && p.bit_length as usize <= p.data.len() * 8);
        assert!(p.data.len() * 8 - (p.bit_length as usize) < 8);
    }
}

#[test]
fn pictures_are_padded_to_the_macroblock_grid_with_their_edge() {
    let (mut e, seen, _) = encoder(cfg(18, 10));
    let rgba = vec![200u8; 18 * 10 * 4];
    e.encode(&frame(18, 10, &rgba, 0)).unwrap();
    assert_eq!(seen.lock().unwrap()[0].planes, (32, 16, 32 * 16));
    let mut out = Vec::new();
    pad_plane(&[1, 2, 3, 4, 5, 6], 3, 2, 5, 4, &mut out);
    assert_eq!(out, [1, 2, 3, 3, 3, 4, 5, 6, 6, 6, 4, 5, 6, 6, 6, 4, 5, 6, 6, 6]);
    // an empty source never reads out of range
    pad_plane(&[], 0, 0, 2, 2, &mut out);
    assert_eq!(out, [0, 0, 0, 0]);
}

#[test]
fn the_planes_are_written_into_the_image_as_nv12() {
    let planes = Planes { width: 4, height: 2, y: &[1, 2, 3, 4, 5, 6, 7, 8], u: &[10, 11], v: &[20, 21] };
    // rows 6 bytes wide, chroma after the 2 luma rows
    let mut data = vec![0u8; 6 * 3];
    fill_nv12(&mut data, &planes, 6, 0, 6, 12).unwrap();
    assert_eq!(&data[..4], &[1, 2, 3, 4]);
    assert_eq!(&data[6..10], &[5, 6, 7, 8]);
    assert_eq!(&data[12..16], &[10, 20, 11, 21]);
    // an image too small, rows too narrow, planes too short: errors, never a panic
    assert!(fill_nv12(&mut data[..14], &planes, 6, 0, 6, 12).is_err());
    assert!(fill_nv12(&mut data, &planes, 3, 0, 6, 12).is_err());
    assert!(fill_nv12(&mut data, &Planes { y: &[1], ..planes }, 6, 0, 6, 12).is_err());
    assert!(fill_nv12(&mut data, &planes, 6, usize::MAX, 6, 12).is_err());
}

#[test]
fn coded_pictures_become_samples() {
    let mut coded = annexb(9, &[0xF0]);
    coded.extend(annexb(7, &[1, 2]));
    coded.extend(annexb(8, &[3]));
    coded.extend([0, 0, 1, 0x65, 9, 9, 0, 0, 0]); // a 3-byte start code and trailing zeros
    let (sample, key) = annexb_to_avcc(&coded).unwrap();
    assert!(key);
    assert_eq!(sample, [0, 0, 0, 3, 0x65, 9, 9]);
    let (sample, key) = annexb_to_avcc(&[annexb(1, &[5]), annexb(1, &[6, 7])].concat()).unwrap();
    assert!(!key);
    assert_eq!(sample, [0, 0, 0, 2, 0x61, 5, 0, 0, 0, 3, 0x61, 6, 7]);
}

#[test]
fn coded_data_without_a_slice_is_an_error() {
    assert!(annexb_to_avcc(&[]).is_err());
    assert!(annexb_to_avcc(&[1, 2, 3, 4, 5]).is_err());
    assert!(annexb_to_avcc(&annexb(7, &[1])).is_err());
    assert!(annexb_to_avcc(&[0, 0, 1]).is_err());
    assert!(annexb_to_avcc(&[0, 0, 1, 0, 0, 1, 0, 0, 1]).is_err());
    assert!(annexb_to_avcc(&vec![0; MAX_CODED_BYTES + 1]).is_err());
}

#[test]
fn a_failing_driver_ends_the_export_with_an_error_that_names_it() {
    let (mut e, _, answer) = encoder(cfg(32, 16));
    let rgba = vec![0u8; 32 * 16 * 4];
    e.encode(&frame(32, 16, &rgba, 0)).unwrap();
    for bad in [Answer::Fail("vaSyncSurface: the GPU hung".into()), Answer::Raw(Vec::new()), Answer::Raw(vec![7; 100])] {
        *answer.lock().unwrap() = bad;
        let err = e.encode(&frame(32, 16, &rgba, 1)).err().expect("an error");
        match err {
            ExportError::Encode(m) => assert!(m.starts_with("VA-API: "), "{m}"),
            other => panic!("{other:?}"),
        }
    }
}

#[test]
fn a_picture_of_the_wrong_kind_is_an_error() {
    // an IDR picture was asked for and the driver coded a P picture (its state would not match ours)
    let (mut e, _, answer) = encoder(cfg(32, 16));
    *answer.lock().unwrap() = Answer::AlwaysP;
    let rgba = vec![0u8; 32 * 16 * 4];
    assert!(matches!(e.encode(&frame(32, 16, &rgba, 0)), Err(ExportError::Encode(_))));
}

#[test]
fn a_failed_picture_does_not_advance_the_stream() {
    let (mut e, seen, answer) = encoder(cfg(32, 16));
    let rgba = vec![0u8; 32 * 16 * 4];
    *answer.lock().unwrap() = Answer::Fail("busy".into());
    assert!(e.encode(&frame(32, 16, &rgba, 0)).is_err());
    *answer.lock().unwrap() = Answer::Normal;
    let p = e.encode(&frame(32, 16, &rgba, 0)).unwrap();
    assert!(p[0].key, "the first picture that works is the IDR picture");
    assert_eq!(seen.lock().unwrap().len(), 2);
}

#[test]
fn pictures_that_do_not_fit_the_encoder_are_refused_before_the_driver_sees_them() {
    let (mut e, seen, _) = encoder(cfg(32, 16));
    let rgba = vec![0u8; 32 * 16 * 4];
    assert!(matches!(e.encode(&frame(16, 16, &rgba, 0)), Err(ExportError::Encode(_))));
    assert!(matches!(e.encode(&frame(32, 16, &rgba[..100], 0)), Err(ExportError::Encode(_))));
    let hdr = [0.0f32; 32 * 16 * 3];
    let f = EncoderFrame { hdr: Some(&hdr), ..frame(32, 16, &rgba, 0) };
    assert!(matches!(e.encode(&f), Err(ExportError::Unsupported(_))));
    assert!(seen.lock().unwrap().is_empty());
}

#[test]
fn what_the_encoder_will_not_open_for() {
    let accel = || Fake { seen: Arc::default(), answer: Arc::new(Mutex::new(Answer::Normal)) };
    assert!(H264Encoder::new(accel(), cfg(0, 16)).is_err());
    assert!(H264Encoder::new(accel(), cfg(31, 16)).is_err());
    assert!(H264Encoder::new(accel(), EncodeConfig { fps: (30, 0), ..cfg(32, 16) }).is_err());
    assert!(H264Encoder::new(accel(), EncodeConfig { fps: (0, 1), ..cfg(32, 16) }).is_err());
}

#[test]
fn profile_level_and_rate_control_follow_the_settings() {
    assert_eq!(Profile::Baseline.idc(), (66, 0x40));
    assert_eq!(Profile::Main.va(), ffi::VAProfileH264Main);
    // a requested level is kept when the stream fits, and raised when it does not
    let small = EncodeConfig { level: Some(31), ..cfg(32, 16) };
    assert_eq!(small.level_idc(), 31);
    let big = EncodeConfig { level: Some(31), ..cfg(1920, 1080) };
    assert!(big.level_idc() >= 40);
    // CBR: the target is the rate; VBR: the ceiling is, and the target is a share of it
    let vbr = misc_params(&cfg(32, 16));
    let Misc::RateControl(rc) = vbr[0] else { panic!() };
    assert_eq!((rc.bits_per_second, rc.target_percentage), (12_000_000, 66));
    let cbr = misc_params(&EncodeConfig { cbr: true, ..cfg(32, 16) });
    let Misc::RateControl(rc) = cbr[0] else { panic!() };
    assert_eq!((rc.bits_per_second, rc.target_percentage), (8_000_000, 100));
    let Misc::FrameRate(fr) = cbr[1] else { panic!() };
    assert_eq!(fr.framerate, 30 | (1 << 16));
    let Misc::Hrd(h) = cbr[2] else { panic!() };
    assert_eq!((h.buffer_size, h.initial_buffer_fullness), (12_000_000, 6_000_000));
    // a ceiling below the target, or zero, never divides by zero or exceeds 100 %
    let odd = misc_params(&EncodeConfig { bitrate_kbps: 0, max_bitrate_kbps: 0, ..cfg(32, 16) });
    let Misc::RateControl(rc) = odd[0] else { panic!() };
    assert!((1..=100).contains(&rc.target_percentage));
}

#[test]
fn the_drivers_capabilities_decide_whether_it_encodes() {
    let caps = |rc: u32, packed: u32, max: (Option<u32>, Option<u32>)| EncodeCaps {
        entrypoint: ffi::VAEntrypointEncSlice,
        rate_control: rc,
        packed_headers: packed,
        max_refs: (1, 0),
        max_size: max,
    };
    let all = (None, None);
    let ok = caps(ffi::VA_RC_CBR | ffi::VA_RC_VBR | ffi::VA_RC_CQP, PACKED_HEADERS, all);
    assert!(check_caps(&ok, (1920, 1088), true).is_ok());
    assert!(check_caps(&ok, (1920, 1088), false).is_ok());
    assert!(check_caps(&caps(ffi::VA_RC_CBR, PACKED_HEADERS, all), (64, 64), false).is_err());
    assert!(check_caps(&caps(ffi::VA_RC_VBR, PACKED_HEADERS, all), (64, 64), true).is_err());
    assert!(check_caps(&caps(ffi::VA_RC_CBR, ffi::VA_ENC_PACKED_HEADER_SEQUENCE, all), (64, 64), true).is_err());
    assert!(check_caps(&caps(ffi::VA_RC_CBR, 0, all), (64, 64), true).is_err());
    let small = caps(ffi::VA_RC_CBR, PACKED_HEADERS, (Some(1920), Some(1088)));
    assert!(check_caps(&small, (1920, 1088), true).is_ok());
    assert!(check_caps(&small, (3840, 2160), true).is_err());
    assert!(check_caps(&small, (1920, 1104), true).is_err());
}

#[test]
fn the_coded_buffer_is_bounded() {
    assert_eq!(coded_buffer_size(16, 16), 1 << 16);
    assert!(coded_buffer_size(1920, 1088) > 1920 * 1088 * 3 / 2);
    assert_eq!(coded_buffer_size(u32::MAX, u32::MAX), MAX_CODED_BYTES);
}

#[test]
fn the_export_factory_hands_the_encoder_to_the_export_and_a_failing_open_falls_back() {
    use cfa4_export::{BitrateMode, ExportSettings, Format, HardwareEncoding};
    use cfa4_time::FrameRate;

    let settings =
        ExportSettings { hardware_encoding: HardwareEncoding::Auto, bitrate_mode: BitrateMode::Cbr, keyframe_distance: Some(2), ..Default::default() };
    let seen = Arc::new(Mutex::new(Vec::new()));
    let opened = Arc::new(Mutex::new(None));
    let (s2, o2) = (seen.clone(), opened.clone());
    let made = super::super::export::factory_with(
        Format::H264,
        32,
        16,
        FrameRate::FPS_24,
        &settings,
        || Ok(()),
        move |c| {
            *o2.lock().unwrap() = Some(c.clone());
            let fake = Fake { seen: s2, answer: Arc::new(Mutex::new(Answer::Normal)) };
            Ok(Box::new(H264Encoder::new(fake, c.clone())?) as Box<dyn VideoEncoder>)
        },
    );
    let mut enc = made.expect("the factory takes the export").expect("the encoder opens");
    let c = opened.lock().unwrap().clone().unwrap();
    assert!(c.cbr && c.keyint == 2 && c.fps == (24, 1));
    assert_eq!(enc.timescale(), 24);
    let rgba = vec![60u8; 32 * 16 * 4];
    let mut keys = Vec::new();
    for i in 0..4 {
        for p in enc.encode(&frame(32, 16, &rgba, i)).unwrap() {
            keys.push(p.key);
        }
    }
    assert!(enc.flush().unwrap().is_empty());
    assert_eq!(keys, [true, false, true, false]);
    assert_eq!(seen.lock().unwrap().len(), 4);
    // the sample entry carries the parameter sets of the stream, ready for the MP4 writer
    assert!(matches!(enc.sample_entry().codec, cfa4_isobmff::CodecConfig::Avc(_)));
}
