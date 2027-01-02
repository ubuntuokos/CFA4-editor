//! An HVQM4 file read through the media source: every picture equals what the sequential decoder
//! gives for its presentation index, whichever order the pictures are asked for in (B pictures
//! included), and a file of several GOPs seeks from block to block.

#[path = "../../hvqm4/tests/common/mod.rs"]
mod common;

use cfa4_frame::PixelData;
use cfa4_hvqm4::VideoDecoder;
use cfa4_media::FrameRequest;
use cfa4_time::Tick;
use std::sync::Arc;

#[test]
fn hvqm4_file_reads_in_any_order() {
    let mut checked = 0;
    for fixture in common::fixtures() {
        if fixture.packets.len() < 2 {
            continue;
        }
        let gops = 3u32;
        let data = common::container(&fixture, gops, false);
        // the reference: the sequential decoder, planes by presentation index
        let mut seq = VideoDecoder::new(&data[..]).unwrap();
        let mut want: Vec<Option<[Vec<u8>; 3]>> = vec![None; fixture.packets.len() * gops as usize];
        while let Some(f) = seq.next_frame().unwrap() {
            want[f.display_index() as usize] = Some([f.y().data().to_vec(), f.u().data().to_vec(), f.v().data().to_vec()]);
        }
        let src = cfa4_codecs::open_bytes("clip.h4m", Arc::from(data.clone())).unwrap();
        let info = src.info();
        assert_eq!(info.container, "Nintendo HVQM4");
        let v = info.video.as_ref().unwrap();
        assert_eq!((v.width, v.height), (u32::from(fixture.info.width()), u32::from(fixture.info.height())));
        let rate = v.frame_rate;
        let n = want.len();
        let at = |k: usize| FrameRequest::full(rate.tick_of(k as i64) + Tick::from_rational(1, 1, 1000));
        let order = [0, n - 1, 1, n / 2, 0, n - 2, 2 % n, n / 3, n - 1, 1];
        for k in order {
            let f = src.video_frame(at(k)).unwrap();
            let PixelData::Yuv8 { planes, .. } = &f.data else { panic!("not 8-bit YUV") };
            let w = want[k].as_ref().unwrap();
            for p in 0..3 {
                assert!(*planes[p] == w[p], "{}: frame {k}, plane {p}", fixture.name);
            }
            checked += 1;
        }
    }
    assert!(checked > 100, "{checked}");
}

#[test]
fn damaged_files_are_errors_not_panics() {
    let fixture = common::fixtures().remove(5);
    let data = common::container(&fixture, 2, true);
    for len in (0..data.len()).step_by(7) {
        let _ = cfa4_codecs::open_bytes("clip.h4m", Arc::from(data[..len].to_vec()));
    }
    for at in 0..data.len().min(600) {
        let mut copy = data.clone();
        copy[at] ^= 0x5A;
        if let Ok(src) = cfa4_codecs::open_bytes("clip.h4m", Arc::from(copy)) {
            let _ = src.video_frame(FrameRequest::full(Tick::ZERO));
        }
    }
}

#[allow(dead_code)]
#[path = "../../hvqm4/tests/common/audio.rs"]
mod audio_fixture;

#[test]
fn hvqm4_sound_of_the_first_track() {
    let fixture = common::fixtures().remove(0);
    let mut data = common::container(&fixture, 1, false);
    let first = audio_fixture::packet(3, 3, &[&[0, 100, 0, 0, 200, 0, 0x11, 0x99, 0xff], &[0, 10, 0, 0, 20, 0, 0x77, 0xff, 0]]);
    let second = audio_fixture::packet(2, 2, &[&[0x11, 0x11], &[0, 0]]);
    let added = (first.len() + second.len()) as u32;
    let put = |d: &mut Vec<u8>, at: usize, v: u32| d[at..at + 4].copy_from_slice(&v.to_be_bytes());
    let get = |d: &[u8], at: usize| u32::from_be_bytes([d[at], d[at + 1], d[at + 2], d[at + 3]]);
    let body = get(&data, 20);
    put(&mut data, 20, body + added);
    put(&mut data, 32, 2);
    put(&mut data, 48, 22);
    put(&mut data, 64, 32028);
    data[60..64].copy_from_slice(&[2, 16, 0, 1]);
    let (remaining, audio_count) = (get(&data, 68 + 4), get(&data, 68 + 12));
    put(&mut data, 68 + 4, remaining + added);
    put(&mut data, 68 + 12, audio_count + 2);
    data.extend(first);
    data.extend(second);
    let src = cfa4_codecs::open_bytes("clip.h4m", Arc::from(data)).unwrap();
    let a = src.info().audio().unwrap();
    assert_eq!((a.sample_rate, a.channels, a.codec.as_str()), (32028, 2, "HVQM4 IMA ADPCM"));
    let got = src.audio(0, 5, 32028).unwrap();
    let want = [200.0, 201.0, 200.0, 201.0, 202.0].map(|v: f32| v / 32768.0);
    assert_eq!(got.channels[0], want);
    assert_eq!(got.channels[1], [100.0, 101.0, 100.0, 101.0, 102.0].map(|v: f32| v / 32768.0));
}
