//! The VA-API HEVC encoder against a stand-in for the hardware: the stream's structure (IDR and P
//! pictures, references), the parameter sets (read back with the software decoder's own parser),
//! the packed headers, the coded data's conversion and the ways the driver can answer wrongly.

use std::sync::{Arc, Mutex};

use cfa4_export::{EncoderFrame, ExportError, VideoEncoder};

use super::*;
use crate::vaapi::encode::Profile;

const RECON: [VASurfaceID; 2] = [201, 202];

#[derive(Clone, Debug)]
struct Seen {
    recon: usize,
    idr: bool,
    nal_type: u8,
    poc: i32,
    cur_id: VASurfaceID,
    ref0: Option<(VASurfaceID, i32)>,
    slice_type: u8,
    packed: Vec<Packed>,
    planes: (u32, u32),
}

#[derive(Clone)]
enum Answer {
    Normal,
    Fail(String),
    Raw(Vec<u8>),
    AlwaysP,
}

struct Fake {
    seen: Arc<Mutex<Vec<Seen>>>,
    answer: Arc<Mutex<Answer>>,
}

/// A NAL unit with a 4-byte start code and the 2-byte HEVC header of type `ty`.
fn annexb(ty: u8, payload: &[u8]) -> Vec<u8> {
    let mut v = vec![0, 0, 0, 1, ty << 1, 1];
    v.extend_from_slice(payload);
    v
}

impl EncAccel<Hevc> for Fake {
    fn recon_ids(&self) -> [VASurfaceID; 2] {
        RECON
    }
    fn encode(&mut self, planes: &Planes<'_>, recon: usize, job: &Job<'_, Hevc>) -> std::result::Result<Vec<u8>, String> {
        let idr = job.pic.pic_fields & 1 != 0;
        let r = job.pic.reference_frames[0];
        self.seen.lock().unwrap().push(Seen {
            recon,
            idr,
            nal_type: job.pic.nal_unit_type,
            poc: job.pic.decoded_curr_pic.pic_order_cnt,
            cur_id: job.pic.decoded_curr_pic.picture_id,
            ref0: (r.flags & ffi::VA_PICTURE_HEVC_INVALID == 0).then_some((r.picture_id, r.pic_order_cnt)),
            slice_type: job.slice.slice_type,
            packed: job.packed.to_vec(),
            planes: (planes.width, planes.height),
        });
        match self.answer.lock().unwrap().clone() {
            Answer::Fail(e) => Err(e),
            Answer::Raw(b) => Ok(b),
            Answer::AlwaysP => Ok(annexb(1, &[0xAA, 0xBB])),
            Answer::Normal => {
                let mut out = Vec::new();
                if idr {
                    out.extend(annexb(32, &[1]));
                    out.extend(annexb(33, &[2]));
                    out.extend(annexb(34, &[3]));
                }
                out.extend(annexb(if idr { 19 } else { 1 }, &[0x88, 0, 0, 0x42]));
                Ok(out)
            }
        }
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

fn encoder(c: EncodeConfig) -> (HevcEncoder<Fake>, Arc<Mutex<Vec<Seen>>>, Arc<Mutex<Answer>>) {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let answer = Arc::new(Mutex::new(Answer::Normal));
    let e = HevcEncoder::new(Fake { seen: seen.clone(), answer: answer.clone() }, c).unwrap();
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
    assert_eq!(seen.iter().map(|s| s.poc).collect::<Vec<_>>(), [0, 1, 2, 0, 1, 2, 0]);
    assert_eq!(seen.iter().map(|s| s.recon).collect::<Vec<_>>(), [0, 1, 0, 0, 1, 0, 0]);
    assert!(seen[0].ref0.is_none() && seen[3].ref0.is_none() && seen[6].ref0.is_none());
    assert_eq!(seen[1].ref0, Some((RECON[0], 0)));
    assert_eq!(seen[2].ref0, Some((RECON[1], 1)));
    assert_eq!(seen.iter().map(|s| (s.idr, s.nal_type, s.slice_type)).collect::<Vec<_>>()[..3], [(true, 19, 2), (false, 1, 1), (false, 1, 1)]);
    for s in seen.iter() {
        assert_eq!(s.cur_id, RECON[s.recon]);
        // the 32x16 picture is already on the 16-sample grid
        assert_eq!(s.planes, (32, 16));
    }
}

#[test]
fn the_parameter_sets_and_the_slice_header_are_packed_for_the_driver() {
    let (mut e, seen, _) = encoder(cfg(30, 14));
    let rgba = vec![10u8; 30 * 14 * 4];
    e.encode(&frame(30, 14, &rgba, 0)).unwrap();
    e.encode(&frame(30, 14, &rgba, 1)).unwrap();
    let seen = seen.lock().unwrap();
    // IDR: VPS + SPS + PPS in one sequence header with their start codes, then the slice header
    let kinds: Vec<_> = seen[0].packed.iter().map(|p| p.ty).collect();
    assert_eq!(kinds, [ffi::VAEncPackedHeaderSequence, ffi::VAEncPackedHeaderSlice]);
    let ps = &seen[0].packed[0];
    assert!(ps.emulation);
    assert_eq!(ps.bit_length as usize, ps.data.len() * 8);
    let types: Vec<u8> = ps.data.windows(4).enumerate().filter(|(_, w)| w == &[0, 0, 0, 1]).map(|(i, _)| (ps.data[i + 4] >> 1) & 0x3f).collect();
    assert_eq!(types, [32, 33, 34]);
    // P: only the slice header
    assert_eq!(seen[1].packed.iter().map(|p| p.ty).collect::<Vec<_>>(), [ffi::VAEncPackedHeaderSlice]);
    for (n, idr) in [(0usize, true), (1, false)] {
        let slice = seen[n].packed.last().unwrap();
        assert!(!slice.emulation, "the driver escapes the slice header");
        assert_eq!(&slice.data[..4], &[0, 0, 0, 1]);
        assert_eq!((slice.data[4] >> 1) & 0x3f, if idr { 19 } else { 1 });
        assert_eq!(slice.bit_length as usize, slice.data.len() * 8, "up to the byte alignment");
    }
    // the SPS reads back as Main, 4:2:0 8-bit, cropped to the 30x14 picture
    let sps = cfa4_hevc::params::Sps::parse(&cfa4_bitstream::unescape_rbsp(&e.sps[2..])).unwrap();
    assert_eq!((sps.bit_depth_luma, sps.chroma_format_idc, sps.ptl.profile_idc), (8, 1, 1));
    let (_, _, cw, ch) = sps.crop_rect();
    assert_eq!((cw, ch), (30, 14));
}

#[test]
fn the_sample_entry_is_a_main_profile_hvc1_record() {
    let (e, _, _) = encoder(cfg(64, 32));
    match e.sample_entry().codec {
        cfa4_isobmff::CodecConfig::Hevc(c) => assert_eq!(c.general_profile_idc, 1),
        other => panic!("not an hevc entry: {other:?}"),
    }
    assert_eq!(e.timescale(), 30);
    assert!([30, 60, 63, 90, 93, 120].contains(&e.level()), "level {}", e.level());
}

#[test]
fn the_coded_data_becomes_a_length_prefixed_sample() {
    let (mut e, _, _) = encoder(cfg(32, 16));
    let rgba = vec![1u8; 32 * 16 * 4];
    let p = e.encode(&frame(32, 16, &rgba, 0)).unwrap().remove(0);
    // only the slice: 4-byte length, 2-byte header, payload; the parameter sets live in hvcC
    let mut want = 6u32.to_be_bytes().to_vec();
    want.extend([19 << 1, 1, 0x88, 0, 0, 0x42]);
    assert_eq!(p.data, want);
    assert!(p.key);
    assert!(!annexb_to_hvcc(&annexb(1, &[5])).unwrap().1);
    assert!(annexb_to_hvcc(&annexb(20, &[5])).unwrap().1);
    let mut sei_only = annexb(39, &[1, 2]);
    sei_only.extend(annexb(35, &[]));
    assert!(annexb_to_hvcc(&sei_only).is_err());
    assert!(annexb_to_hvcc(&[]).is_err());
    assert!(annexb_to_hvcc(&[0, 0, 0]).is_err());
}

#[test]
fn a_driver_that_answers_wrongly_ends_the_export_with_an_error() {
    let rgba = vec![1u8; 32 * 16 * 4];
    for answer in [Answer::Fail("VA_STATUS_ERROR_ENCODING_ERROR".into()), Answer::Raw(annexb(39, &[1])), Answer::AlwaysP, Answer::Raw(vec![0xAB; 8])] {
        let (mut e, _, a) = encoder(cfg(32, 16));
        *a.lock().unwrap() = answer;
        let err = e.encode(&frame(32, 16, &rgba, 0)).err().expect("the driver answered wrongly");
        assert!(matches!(err, ExportError::Encode(ref m) if m.starts_with("VA-API: ")), "{err}");
    }
}

#[test]
fn hostile_inputs_are_errors_not_panics() {
    let accel = || Fake { seen: Arc::default(), answer: Arc::new(Mutex::new(Answer::Normal)) };
    for (w, h) in [(0, 16), (16, 0), (31, 16), (16, 15)] {
        assert!(HevcEncoder::new(accel(), cfg(w, h)).is_err(), "{w}x{h}");
    }
    assert!(HevcEncoder::new(accel(), EncodeConfig { fps: (0, 1), ..cfg(32, 16) }).is_err());
    assert!(HevcEncoder::new(accel(), EncodeConfig { fps: (30, 0), ..cfg(32, 16) }).is_err());
    let (mut e, _, _) = encoder(cfg(32, 16));
    assert!(e.encode(&frame(16, 16, &[0; 16 * 16 * 4], 0)).is_err(), "wrong size");
    assert!(e.encode(&frame(32, 16, &[0; 10], 0)).is_err(), "short picture");
    let hdr = vec![0f32; 32 * 16 * 3];
    let f = EncoderFrame { width: 32, height: 16, rgba: &vec![0; 32 * 16 * 4], hdr: Some(&hdr), index: 0 };
    assert!(matches!(e.encode(&f), Err(ExportError::Unsupported(_))));
}

#[test]
fn the_vui_and_the_sequence_buffer_agree_with_the_headers() {
    let c = EncodeConfig { sar: Some((4, 3)), cbr: true, ..cfg(64, 32) };
    let (e, _, _) = encoder(c);
    let s = &*e.seq;
    assert_eq!((s.pic_width_in_luma_samples, s.pic_height_in_luma_samples), (64, 32));
    assert_eq!((s.general_profile_idc, s.general_level_idc), (1, e.level()));
    assert_eq!((s.vui_num_units_in_tick, s.vui_time_scale), (1, 30));
    assert_eq!((s.aspect_ratio_idc, s.sar_width, s.sar_height), (255, 4, 3));
    assert_eq!(s.bits_per_second, 8_000_000);
    // 32x32 CTBs over 8x8 minimum blocks, 4..32 transforms: what the SPS says
    assert_eq!((s.log2_min_luma_coding_block_size_minus3, s.log2_diff_max_min_luma_coding_block_size), (0, 2));
    assert_eq!((s.log2_min_transform_block_size_minus2, s.log2_diff_max_min_transform_block_size), (0, 3));
}
