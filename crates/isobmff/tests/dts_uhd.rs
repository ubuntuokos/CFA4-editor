//! DTS-UHD (`dtsx` / `dtsy`) sample entries survive a write and read through the muxer.

use cfa4_isobmff::*;
use std::io::Cursor;

/// `udts` payload of a Profile 3 stream (ETSI TS 103 491 Table B-2): 2048-sample frames,
/// 4096-byte payload, one presentation, mask 0x0180A03F, 48 kHz, representation type 7.
fn udts() -> Vec<u8> {
    let mut v = vec![0b0000_0110, 0b0010_0000];
    v.extend_from_slice(&0x0180_A03Fu32.to_be_bytes());
    v.extend_from_slice(&[0b1001_1100, 0]);
    v
}

#[test]
fn dtsy_entry_round_trips() {
    let cfg = DtsUhdConfig::parse(&udts()).unwrap();
    let mut w = Mp4Writer::new(Cursor::new(Vec::new()), WriterOptions::new(Brand::Mp4)).unwrap();
    let t = w.add_track(TrackConfig::new(SampleEntry::dts_uhd(cfg.clone()), 48000)).unwrap();
    w.write_sample(t, WriteSample { data: &[0x40, 0x41, 0x1B, 0xF2, 1, 2, 3], duration: 2048, composition_offset: 0, is_sync: true }).unwrap();
    let bytes = w.finish().unwrap().into_inner();
    let file = open(bytes).unwrap();
    let entry = &file.tracks[0].entries[0];
    assert_eq!(entry.format, FourCc(*b"dtsy"));
    assert_eq!(entry.codec, CodecConfig::DtsUhd(cfg));
    assert_eq!(entry.codec.name(), "dts-uhd");
    assert_eq!(entry.audio.as_ref().map(|a| a.sample_rate), Some(48000.0));
}

#[test]
fn dtsx_without_udts_stays_unknown() {
    // A `dtsx` entry that lacks the box is kept as an opaque entry, never guessed.
    let mut entry = SampleEntry::dts_uhd(DtsUhdConfig::parse(&udts()).unwrap());
    entry.codec = CodecConfig::Unknown { fourcc: FourCc(*b"dtsx"), raw: vec![0; 28] };
    let mut w = Mp4Writer::new(Cursor::new(Vec::new()), WriterOptions::new(Brand::Mp4)).unwrap();
    let t = w.add_track(TrackConfig::new(entry, 48000)).unwrap();
    w.write_sample(t, WriteSample { data: &[0; 4], duration: 1024, composition_offset: 0, is_sync: true }).unwrap();
    let file = open(w.finish().unwrap().into_inner()).unwrap();
    assert!(matches!(file.tracks[0].entries[0].codec, CodecConfig::Unknown { .. }));
}
