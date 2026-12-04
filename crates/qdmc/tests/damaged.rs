//! Damaged and random blocks: an error or noise, never a panic.

use cfa4_qdmc::Decoder;

fn extradata(channels: u32, rate: u32, bit_rate: u32, fft_size: u32, block: u32) -> Vec<u8> {
    let atom = |t: &[u8], b: &[u8]| {
        let mut v = ((b.len() + 8) as u32).to_be_bytes().to_vec();
        v.extend_from_slice(t);
        v.extend_from_slice(b);
        v
    };
    let mut q = Vec::new();
    for v in [0, channels, rate, bit_rate, 0, fft_size, block] {
        q.extend_from_slice(&v.to_be_bytes());
    }
    let mut e = atom(b"frma", b"QDMC");
    e.extend(atom(b"QDCA", &q));
    e.extend(atom(&[0; 4], &[]));
    e
}

fn rng(s: &mut u64) -> u8 {
    *s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
    (*s >> 33) as u8
}

#[test]
fn random_blocks_never_panic() {
    let mut s = 7u64;
    for (ch, rate, fft) in [(1, 44100, 256), (2, 22050, 128), (2, 11025, 64), (1, 48000, 256)] {
        let size = 900usize;
        let mut dec = Decoder::new(&extradata(ch, rate, 64000, fft, size as u32)).unwrap();
        for _ in 0..300 {
            let mut b: Vec<u8> = (0..size).map(|_| rng(&mut s)).collect();
            b[..4].copy_from_slice(b"QMC\x01");
            let sum = b[6..].iter().fold(226u16, |a, &x| a.wrapping_add(u16::from(x)));
            b[4..6].copy_from_slice(&sum.to_le_bytes());
            let _ = dec.decode(&b);
            // a flipped byte breaks the checksum or changes the stream
            let at = usize::from(rng(&mut s)) % size;
            b[at] ^= 1 << (rng(&mut s) % 8);
            let _ = dec.decode(&b);
            let _ = dec.decode(&b[..usize::from(rng(&mut s)) % size]);
        }
    }
}

#[test]
fn bad_extradata_is_an_error() {
    for len in 0..60 {
        let e = extradata(1, 44100, 48000, 256, 600);
        let _ = Decoder::new(&e[..len.min(e.len())]);
    }
    assert!(Decoder::new(&extradata(3, 44100, 48000, 256, 600)).is_err());
    assert!(Decoder::new(&extradata(1, 44100, 48000, 200, 600)).is_err());
    assert!(Decoder::new(&extradata(1, 44100, 48000, 256, 1 << 30)).is_err());
    let mut hostile = extradata(1, -1i32 as u32, u32::MAX, 256, 600);
    hostile[16..20].copy_from_slice(&[0xff; 4]);
    let _ = Decoder::new(&hostile);
}
