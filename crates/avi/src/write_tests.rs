use std::io::Cursor;

use super::*;

fn video() -> StreamConfig {
    let info = BitmapInfo { width: 720, height: 576, bit_count: 24, compression: *b"dvsd", size_image: 144_000, extra: Vec::new() };
    StreamConfig::video(*b"dvsd", 25, 1, &info)
}

fn audio() -> StreamConfig {
    StreamConfig::audio(&WaveFormat {
        format_tag: 1,
        channels: 2,
        sample_rate: 48_000,
        avg_bytes_per_sec: 192_000,
        block_align: 4,
        bits_per_sample: 16,
        extra: Vec::new(),
    })
}

fn main_cfg() -> MainConfig {
    MainConfig { micro_sec_per_frame: 40_000, width: 720, height: 576 }
}

fn payload(n: usize, seed: u8) -> Vec<u8> {
    (0..n).map(|i| (i as u8).wrapping_mul(31).wrapping_add(seed)).collect()
}

fn write_sample() -> (Vec<u8>, Vec<(usize, Vec<u8>, bool)>) {
    let mut w = Writer::new(Cursor::new(Vec::new()), main_cfg(), vec![video(), audio()]).unwrap();
    let mut expect = Vec::new();
    for i in 0..7usize {
        let v = payload(1000 + i * 3, i as u8); // odd and even sizes
        let key = i % 3 == 0;
        w.write_chunk(0, &v, key).unwrap();
        expect.push((0, v, key));
        let a = payload(1920, 100 + i as u8);
        w.write_chunk(1, &a, true).unwrap();
        expect.push((1, a, true));
    }
    (w.finish().unwrap().into_inner(), expect)
}

fn check(bytes: &[u8], expect: &[(usize, Vec<u8>, bool)], index: IndexSource) {
    let f = open_with(bytes, OpenOptions::default()).unwrap();
    assert_eq!(f.index, index);
    assert_eq!(f.streams.len(), 2);
    let mut next = [0usize; 2];
    for (s, data, key) in expect {
        let i = next[*s];
        next[*s] += 1;
        assert_eq!(&f.read_chunk(bytes, *s, i).unwrap(), data);
        if *s == 0 {
            assert_eq!(f.streams[0].chunks[i].key, *key, "key flag of frame {i}");
        }
    }
    assert_eq!(f.streams[0].chunks.len(), next[0]);
    assert_eq!(f.streams[1].chunks.len(), next[1]);
}

#[test]
fn round_trips_through_every_index() {
    let (bytes, expect) = write_sample();
    assert!(sniff(&bytes));
    check(&bytes, &expect, IndexSource::OpenDml);
    // the same file through idx1 only, and through a plain scan
    let f = open_with(&bytes[..], OpenOptions { ignore_odml: true, ..Default::default() }).unwrap();
    assert_eq!(f.index, IndexSource::Idx1);
    let f = open_with(&bytes[..], OpenOptions { ignore_odml: true, ignore_idx1: true }).unwrap();
    assert_eq!(f.index, IndexSource::Scan);
    let idx1 = open_with(&bytes[..], OpenOptions { ignore_odml: true, ..Default::default() }).unwrap();
    for (s, st) in idx1.streams.iter().enumerate() {
        for (i, c) in st.chunks.iter().enumerate() {
            let want: Vec<&Vec<u8>> = expect.iter().filter(|e| e.0 == s).map(|e| &e.1).collect();
            assert_eq!(&idx1.read_chunk(&bytes[..], s, i).unwrap(), want[i]);
            assert_eq!(c.size as usize, want[i].len());
        }
    }
}

#[test]
fn headers_carry_the_counts() {
    let (bytes, _) = write_sample();
    let f = open(&bytes[..]).unwrap();
    assert_eq!(f.header.total_frames, 7);
    assert_eq!(f.header.micro_sec_per_frame, 40_000);
    assert_eq!((f.header.width, f.header.height, f.header.streams), (720, 576, 2));
    assert_eq!(f.streams[0].length, 7);
    assert_eq!((f.streams[0].rate, f.streams[0].scale), (25, 1));
    assert_eq!(f.streams[0].video.as_ref().unwrap().compression, *b"dvsd");
    // audio length counts samples: 7 chunks of 1920 bytes at 4 bytes per sample
    assert_eq!(f.streams[1].length, 7 * 480);
    assert_eq!(f.streams[1].audio.as_ref().unwrap().sample_rate, 48_000);
    let riff = u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize;
    assert_eq!(riff + 8, bytes.len());
}

#[test]
fn rejects_bad_setups() {
    assert!(Writer::new(Cursor::new(Vec::new()), main_cfg(), vec![]).is_err());
    let mut z = video();
    z.rate = 0;
    assert!(Writer::new(Cursor::new(Vec::new()), main_cfg(), vec![z]).is_err());
    let mut w = Writer::new(Cursor::new(Vec::new()), main_cfg(), vec![video()]).unwrap();
    assert!(w.write_chunk(3, b"x", true).is_err());
}

#[test]
fn an_empty_file_opens() {
    let w = Writer::new(Cursor::new(Vec::new()), main_cfg(), vec![video()]).unwrap();
    let bytes = w.finish().unwrap().into_inner();
    let f = open(&bytes[..]).unwrap();
    assert_eq!(f.streams[0].chunks.len(), 0);
}

#[test]
fn segments_become_avix_extensions() {
    let mut w = Writer::new(Cursor::new(Vec::new()), main_cfg(), vec![video(), audio()]).unwrap();
    w.set_segment_limit(20_000);
    let mut expect = Vec::new();
    for i in 0..40usize {
        let v = payload(1500 + i, i as u8);
        w.write_chunk(0, &v, i % 5 == 0).unwrap();
        expect.push((0, v, i % 5 == 0));
        let a = payload(1920, 9 + i as u8);
        w.write_chunk(1, &a, true).unwrap();
        expect.push((1, a, true));
    }
    let bytes = w.finish().unwrap().into_inner();
    // several RIFF forms: the first `AVI `, then `AVIX`
    let mut at = 0usize;
    let mut forms = Vec::new();
    while at + 12 <= bytes.len() {
        assert_eq!(&bytes[at..at + 4], b"RIFF");
        let size = u32::from_le_bytes(bytes[at + 4..at + 8].try_into().unwrap()) as usize;
        forms.push(bytes[at + 8..at + 12].to_vec());
        assert!(size <= 20_000 + 8192, "segment of {size} bytes");
        at += 8 + size;
    }
    assert_eq!(at, bytes.len());
    assert!(forms.len() >= 3);
    assert_eq!(forms[0], b"AVI ");
    assert!(forms[1..].iter().all(|f| f == b"AVIX"));
    check(&bytes, &expect, IndexSource::OpenDml);
    // idx1 covers the first segment only: the AVIX ones are scanned
    let f = open_with(&bytes[..], OpenOptions { ignore_odml: true, ..Default::default() }).unwrap();
    assert_eq!(f.index, IndexSource::Idx1);
    assert_eq!(f.streams[0].chunks.len(), 40);
    let f = open(&bytes[..]).unwrap();
    assert_eq!(f.header.total_frames, 40);
}

#[test]
fn mutations_of_a_written_file_never_panic() {
    let mut w = Writer::new(Cursor::new(Vec::new()), main_cfg(), vec![video(), audio()]).unwrap();
    w.set_segment_limit(9_000);
    for i in 0..12usize {
        w.write_chunk(0, &payload(300 + i, i as u8), i % 4 == 0).unwrap();
        w.write_chunk(1, &payload(480, i as u8), true).unwrap();
    }
    let base = w.finish().unwrap().into_inner();
    let walk = |b: &[u8]| {
        if let Ok(f) = open(b) {
            for (s, st) in f.streams.iter().enumerate() {
                for i in 0..st.chunks.len() {
                    let _ = f.read_chunk(b, s, i);
                }
            }
        }
    };
    for cut in 0..base.len() {
        walk(&base[..cut]);
    }
    for at in (0..base.len()).step_by(3) {
        for v in [0x00u8, 0xFF, 0x7F, 0x80] {
            let mut b = base.clone();
            b[at] = v;
            walk(&b);
        }
    }
}
