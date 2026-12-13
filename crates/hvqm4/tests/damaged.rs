//! Random byte damage on the synthetic fixtures must never panic (R2.4, R2.6).
#![cfg(feature = "std")]

mod common;

use cfa4_hvqm4::VideoDecoder;

#[test]
fn damaged_containers_never_panic() {
    let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    for fixture in common::fixtures() {
        let good = common::container(&fixture, 2, true);
        for _ in 0..100 {
            let mut data = good.clone();
            for _ in 0..1 + next() % 6 {
                let at = (next() % data.len() as u64) as usize;
                if let Some(b) = data.get_mut(at) {
                    *b = next() as u8;
                }
            }
            if next() % 4 == 0 {
                data.truncate((next() % data.len() as u64) as usize);
            }
            if let Ok(mut d) = VideoDecoder::new(&data[..]) {
                for _ in 0..16 {
                    match d.next_frame() {
                        Ok(Some(_)) => {}
                        _ => break,
                    }
                }
            }
        }
    }
}
