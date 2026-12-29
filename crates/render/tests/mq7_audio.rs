//! MQ-7 (cinema audio) checks of the existing mixer graph, F3-4 of CFA4-RENDER-INTEGRATION-PLAN-001:
//! 24-bit exactness, 96 kHz, 7.1 channel order, sample-accurate position, and bit-identical
//! output however the render is cut into blocks. They cover the gaps the 48 kHz mixer tests leave.

use cfa4_project::AudioChannels;
use cfa4_render::mixer::mix_graph;
#[allow(unused_imports)] // `support` takes these from its parent module
use cfa4_render::{SourceMap, mixer};

#[path = "support/mixer.rs"]
mod support;
use support::Rig;

/// Signed 24-bit code of sample `i`, cycling through the whole 24-bit range.
fn code(i: i64) -> i32 {
    (i.rem_euclid(1 << 24) - (1 << 23)) as i32
}

/// A float that is exactly the 24-bit code (24 bits fit an f32 mantissa).
fn ramp24(i: i64, _: usize) -> f32 {
    code(i) as f32 / 8_388_608.0
}

const IMPULSE_AT: i64 = 96_001;

fn impulse(i: i64, _: usize) -> f32 {
    if i == IMPULSE_AT { 1.0 } else { 0.0 }
}

fn chan_dc(_: i64, c: usize) -> f32 {
    (c + 1) as f32 / 10.0
}

fn at_rate(r: &mut Rig, rate: u32) {
    r.p.sequence_mut(r.seq).unwrap().settings.sample_rate = rate;
}

fn mix_all(r: &Rig, start: i64, n: usize) -> Vec<Vec<f32>> {
    mix_graph(&r.p, r.p.sequence(r.seq).unwrap(), start, n, &r.map, None).channels
}

/// The mix in consecutive requests of the given sizes (cycled), per channel.
fn mix_cut(r: &Rig, start: i64, n: usize, sizes: &[usize]) -> Vec<Vec<f32>> {
    let mut out: Vec<Vec<f32>> = Vec::new();
    let (mut pos, mut k) = (start, 0);
    while pos < start + n as i64 {
        let m = sizes[k % sizes.len()].min((start + n as i64 - pos) as usize);
        let b = mix_all(r, pos, m);
        if out.is_empty() {
            out = vec![Vec::new(); b.len()];
        }
        for (o, c) in out.iter_mut().zip(&b) {
            o.extend_from_slice(c);
        }
        pos += m as i64;
        k += 1;
    }
    out
}

#[test]
fn a_24_bit_signal_survives_the_mix_at_48_and_96_khz() {
    for rate in [48_000u32, 96_000] {
        let mut r = Rig::new(&[ramp24]);
        at_rate(&mut r, rate);
        let m = mix_all(&r, 1_000, 20_000);
        assert_eq!(m.len(), 2);
        let mut worst = 0i32;
        for (i, s) in m[0].iter().enumerate() {
            let got = (s * 8_388_608.0).round() as i32;
            worst = worst.max((got - code(1_000 + i as i64)).abs());
        }
        assert_eq!(worst, 0, "{rate} Hz: the mix changed a 24-bit sample by {worst} LSB");
    }
}

#[test]
fn the_mix_reports_the_sequence_sample_rate() {
    let mut r = Rig::new(&[ramp24]);
    at_rate(&mut r, 96_000);
    let b = mix_graph(&r.p, r.p.sequence(r.seq).unwrap(), 0, 100, &r.map, None);
    assert_eq!(b.sample_rate, 96_000);
    assert_eq!(b.channels[0].len(), 100);
}

#[test]
fn a_71_mix_keeps_the_channel_order_at_96_khz() {
    let mut r = Rig::with_channels(&[chan_dc], 8);
    at_rate(&mut r, 96_000);
    r.track(0).channels = AudioChannels::Surround71;
    r.p.sequence_mut(r.seq).unwrap().settings.audio_master = AudioChannels::Surround71;
    let m = mix_all(&r, 0, 512);
    assert_eq!(m.len(), 8);
    // WAV order L R C LFE Lb Rb Ls Rs in, bus order L R C LFE Lss Rss Lrs Rrs out
    for (c, want) in [0.1f32, 0.2, 0.3, 0.4, 0.7, 0.8, 0.5, 0.6].into_iter().enumerate() {
        assert!((m[c][100] - want).abs() < 1e-6, "7.1 channel {c} = {}", m[c][100]);
    }
}

#[test]
fn an_event_lands_on_the_exact_sample_whatever_the_block_size() {
    for rate in [48_000u32, 96_000] {
        let mut r = Rig::new(&[impulse]);
        at_rate(&mut r, rate);
        for sizes in [&[4096usize][..], &[1, 7, 1000], &[96_001, 5], &[512, 480, 1024]] {
            let m = mix_cut(&r, 0, 100_000, sizes);
            let hits: Vec<usize> = m[0].iter().enumerate().filter(|(_, s)| s.abs() > 0.1).map(|(i, _)| i).collect();
            assert_eq!(hits, vec![IMPULSE_AT as usize], "{rate} Hz, blocks {sizes:?}");
        }
    }
}

#[test]
fn the_71_mix_is_bit_identical_across_runs_and_block_cuts() {
    let build = || {
        let mut r = Rig::with_channels(&[ramp24, chan_dc], 8);
        at_rate(&mut r, 96_000);
        for k in 0..2 {
            r.track(k).channels = AudioChannels::Surround71;
        }
        r.p.sequence_mut(r.seq).unwrap().settings.audio_master = AudioChannels::Surround71;
        r
    };
    let n = 60_000;
    let whole = mix_cut(&build(), 0, n, &[n]);
    assert_eq!(whole.len(), 8);
    assert!(whole.iter().flatten().any(|s| s.abs() > 1e-3), "the mix is not silent");
    assert_eq!(mix_cut(&build(), 0, n, &[n]), whole, "a second run differs");
    assert_eq!(mix_cut(&build(), 0, n, &[480, 1024, 7, 4096]), whole, "cutting into blocks changes the output");
}
