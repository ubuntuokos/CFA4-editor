use crate::*;

/// A 1 kHz-ish tone, left-justified 24-bit.
fn tone(n: usize, freq: f64, amp: f64, rate: f64) -> Vec<i32> {
    (0..n).map(|i| (((i as f64) * freq * std::f64::consts::TAU / rate).sin() * amp * 8_388_607.0) as i32 * 256).collect()
}

fn pan(x: u16, y: u16, z: u16) -> Pan {
    Pan { gain: Gain::Unity, position: [x, y, z], snap: Snap::Off, zones: None, spread: Spread::None, decorrelation: Decorrelation::None }
}

/// A 7.1 Bed (assets 1-8), one moving Object (asset 9), at `rate`.
fn sample_frame(rate: FrameRate, sample_rate: u32, coding: Coding) -> Frame {
    let n = rate.samples(sample_rate == 96_000, 0);
    let ids = [0x00, 0x04, 0x02, 0x0D, 0x07, 0x08, 0x05, 0x09];
    let channels = ids.iter().enumerate().map(|(k, &id)| BedChannel { id, audio_id: k as u32 + 1, gain: Gain::Unity, decorrelation: None }).collect();
    let mut audio: Vec<AudioData> = (1..=9).map(|id| AudioData { id, coding, samples: tone(n, 100.0 * f64::from(id), 0.25, f64::from(sample_rate)) }).collect();
    audio[3].samples.iter_mut().for_each(|s| *s = (*s / 4) & !0xFF);
    let mut pans = vec![None; rate.sub_blocks()];
    pans[0] = Some(pan(32767, 32767, 0));
    pans[rate.sub_blocks() / 2] = Some(Pan { gain: Gain::Code(64), snap: Snap::On(Some(100)), spread: Spread::OneD(300), ..pan(65535, 65535, 65535) });
    Frame {
        version: 1,
        sample_rate,
        bit_depth: 24,
        frame_rate: rate,
        frame_index: 0,
        max_rendered: 9,
        beds: vec![Bed {
            meta_id: 1,
            use_case: None,
            channels,
            description: Description { bits: 0x81, text: Some("main bed".into()) },
            beds: Vec::new(),
            remaps: Vec::new(),
        }],
        objects: vec![Object {
            meta_id: 2,
            audio_id: 9,
            use_case: None,
            pan: pans,
            description: Description { bits: 0x02, text: None },
            objects: Vec::new(),
            zones19: None,
        }],
        audio,
        authoring_tool: Some("https://example.org/cfa4".into()),
        user_data: vec![UserData { user_id: [7; 16], bytes: vec![1, 2, 3] }],
    }
}

#[test]
fn plex_coding_follows_the_examples() {
    // 5.2 examples 1, 3 and 4: Plex(8) of 0x1234, 0x12345678 and 0xFF
    let mut f = sample_frame(FrameRate::R24, 48_000, Coding::Pcm);
    f.max_rendered = 0x1234;
    let b = write(&f).unwrap();
    // IAFrame element: id 0x08, size Plex(8), version, rate / depth / frame rate, MaxRendered
    let at = 10 + 1;
    let size_len = if b[at] == 0xFF { if b[at + 1] == 0xFF && b[at + 2] == 0xFF { 7 } else { 3 } } else { 1 };
    let mr = at + size_len + 2;
    assert_eq!(b[mr..mr + 3], [0xFF, 0x12, 0x34]);
    for v in [0xFF, 0x1234, 0x1234_5678, 0xFFFF_FFFE] {
        f.max_rendered = v;
        assert_eq!(parse(&write(&f).unwrap()).unwrap().max_rendered, v);
    }
    f.max_rendered = 0xFFFF_FFFF;
    assert!(write(&f).is_err());
}

#[test]
fn pcm_and_dlc_frames_round_trip() {
    for (rate, sr) in [(FrameRate::R24, 48_000), (FrameRate::R25, 96_000), (FrameRate::R48, 48_000), (FrameRate::R100, 96_000)] {
        for coding in [Coding::Pcm, Coding::Dlc] {
            let f = sample_frame(rate, sr, coding);
            let bytes = write(&f).unwrap();
            let g = parse(&bytes).unwrap();
            assert_eq!(g, f, "{rate:?} {sr} {coding:?}");
            assert_eq!(frame_size(&bytes), Some(bytes.len()));
        }
    }
}

#[test]
fn dlc_is_smaller_than_pcm_for_tones() {
    let pcm = write(&sample_frame(FrameRate::R24, 48_000, Coding::Pcm)).unwrap().len();
    let dlc = write(&sample_frame(FrameRate::R24, 48_000, Coding::Dlc)).unwrap().len();
    assert!(dlc * 4 < pcm * 3, "DLC {dlc} bytes, PCM {pcm}");
}

#[test]
fn the_1001_rates_follow_the_frame_sequence() {
    // 29.97: five frames of 1602 1601 1602 1601 1602 samples (8008 = 5 × 48000 × 1001 / 30000)
    let total: usize = (0..5).map(|i| FrameRate::R29_97.samples(false, i)).sum();
    assert_eq!(total, 8008);
    assert_eq!((0..5).map(|i| FrameRate::R59_94.samples(true, i)).sum::<usize>(), 8008);
    for rate in FrameRate::ALL {
        for r96 in [false, true] {
            for i in 0..5 {
                let sizes = rate.sub_block_sizes(r96, i);
                assert_eq!(sizes.len(), rate.sub_blocks());
                assert_eq!(sizes.iter().sum::<usize>(), rate.samples(r96, i), "{rate:?} 96k {r96} index {i}");
            }
        }
    }
    let mut f = sample_frame(FrameRate::R29_97, 48_000, Coding::Pcm);
    for i in 0..5u8 {
        let n = FrameRate::R29_97.samples(false, i);
        f.frame_index = i;
        for a in &mut f.audio {
            a.samples = tone(n, 440.0, 0.1, 48_000.0);
        }
        let g = parse(&write(&f).unwrap()).unwrap();
        assert_eq!(g.frame_index, i);
        assert_eq!(g.samples(), n);
        assert_eq!(g, f);
    }
    // DLC cannot be carried at a 1001 rate
    let mut f = sample_frame(FrameRate::R23_976, 48_000, Coding::Dlc);
    assert!(write(&f).is_err());
    f.audio.iter_mut().for_each(|a| a.coding = Coding::Pcm);
    assert_eq!(parse(&write(&f).unwrap()).unwrap(), f);
}

#[test]
fn split_finds_each_frame_of_a_stream() {
    let a = write(&sample_frame(FrameRate::R48, 48_000, Coding::Dlc)).unwrap();
    let b = write(&sample_frame(FrameRate::R48, 48_000, Coding::Pcm)).unwrap();
    let mut s = a.clone();
    s.extend_from_slice(&b);
    s.extend_from_slice(&a[..20]);
    let frames = split(&s);
    assert_eq!(frames, vec![&a[..], &b[..]]);
    // a preamble with content is skipped
    let mut p = vec![0x01, 0, 0, 0, 3, 9, 9, 9];
    p.extend_from_slice(&a[5..]);
    assert_eq!(parse(&p).unwrap(), parse(&a).unwrap());
    // a bare IAFrame element parses too
    assert_eq!(parse(&a[10..]).unwrap(), parse(&a).unwrap());
}

fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
}

#[test]
fn a_bed_plays_on_its_own_loudspeakers() {
    let mut f = sample_frame(FrameRate::R24, 48_000, Coding::Pcm);
    f.objects.clear();
    let out = render(&f, &Layout::surround_7_1()).unwrap();
    assert_eq!(out.len(), 8);
    // the layout's order is L R C LFE Lrs Rrs Lss Rss, the Bed's L R C LFE Lrs Rrs Lss Rss
    for (ch, o) in out.iter().enumerate() {
        let want: Vec<f32> = f.audio[ch].samples.iter().map(|&s| s as f32 / 2_147_483_648.0).collect();
        let err = o.iter().zip(&want).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
        assert!(err < 1e-6, "channel {ch}: {err}");
    }
    // on 5.1 the side and back surrounds fold into Ls / Rs and the LFE stays
    let out = render(&f, &Layout::surround_5_1()).unwrap();
    assert_eq!(out.len(), 6);
    assert!(rms(&out[4]) > 0.1 && rms(&out[5]) > 0.1);
    assert!((rms(&out[3]) - rms(&f.audio[3].samples.iter().map(|&s| s as f32 / 2_147_483_648.0).collect::<Vec<_>>())).abs() < 1e-6);
    // stereo has no LFE: it is dropped, everything else lands on L / R
    let out = render(&f, &Layout::stereo()).unwrap();
    assert_eq!(out.len(), 2);
}

#[test]
fn conditional_beds_and_remaps_follow_the_use_case() {
    let n = FrameRate::R24.samples(false, 0);
    let one = |id: u32, audio_id: u32| BedChannel { id, audio_id, gain: Gain::Unity, decorrelation: None };
    let block = RemapBlock { destinations: vec![0x00, 0x04], gains: vec![vec![Gain::Unity, Gain::Silent], vec![Gain::Silent, Gain::Code(64)]] };
    let mut f = sample_frame(FrameRate::R24, 48_000, Coding::Pcm);
    f.objects.clear();
    f.beds = vec![Bed {
        meta_id: 1,
        use_case: None,
        // a "9.1" Bed of two channels for brevity: Lss and Rss
        channels: vec![one(0x05, 1), one(0x09, 2)],
        description: Description::default(),
        beds: vec![Bed {
            meta_id: 2,
            use_case: Some(use_case::SURROUND_5_1),
            channels: vec![one(0x06, 3), one(0x0A, 4)],
            description: Description::default(),
            beds: Vec::new(),
            remaps: Vec::new(),
        }],
        remaps: vec![Remap {
            meta_id: 3,
            use_case: use_case::ITU_A,
            sources: 2,
            destinations: 2,
            blocks: vec![Some(block), None, None, None, None, None, None, None],
        }],
    }];
    f.audio.truncate(4);
    assert_eq!(parse(&write(&f).unwrap()).unwrap(), f);
    let level = |x: &[f32]| rms(x);
    // 7.1: the unconditional Bed, Lss / Rss on their own loudspeakers
    let o = render(&f, &Layout::surround_7_1()).unwrap();
    assert!(level(&o[6]) > 0.1 && level(&o[7]) > 0.1 && level(&o[4]) == 0.0);
    // 5.1: the child Bed replaces it (assets 3 and 4 on Ls / Rs)
    let o = render(&f, &Layout::surround_5_1()).unwrap();
    let a3: Vec<f32> = f.audio[2].samples.iter().map(|&s| s as f32 / 2_147_483_648.0).collect();
    assert!(o[4].iter().zip(&a3).all(|(a, b)| (a - b).abs() < 1e-6));
    // stereo: the remap sends Lss to L at unity and Rss to R at -6 dB
    let o = render(&f, &Layout::stereo()).unwrap();
    let a1: Vec<f32> = f.audio[0].samples.iter().map(|&s| s as f32 / 2_147_483_648.0).collect();
    let a2: Vec<f32> = f.audio[1].samples.iter().map(|&s| s as f32 / 2_147_483_648.0).collect();
    assert!(o[0].iter().zip(&a1).all(|(a, b)| (a - b).abs() < 1e-6));
    assert!(o[1].iter().zip(&a2).all(|(a, b)| (a - b * 0.5).abs() < 1e-6));
    assert_eq!(o[0].len(), n);
}

#[test]
fn objects_pan_by_position_with_snap_and_zones() {
    let n = FrameRate::R48.samples(false, 0);
    let mut f = sample_frame(FrameRate::R48, 48_000, Coding::Pcm);
    f.beds.clear();
    let layout = Layout::surround_7_1_4();
    let at = |p: Pan| {
        let mut f = f.clone();
        f.objects[0].pan = vec![Some(p), None, None, None];
        render(&f, &layout).unwrap().iter().map(|c| rms(c)).collect::<Vec<f32>>()
    };
    // front left corner, snapped: only L
    let g = at(Pan { snap: Snap::On(None), ..pan(32767, 32767, 0) });
    assert!(g[0] > 0.1 && g.iter().skip(1).all(|&v| v == 0.0), "{g:?}");
    // centre of the screen wall: mostly C
    let g = at(pan(49151, 32767, 0));
    let c = g[2];
    assert!(g.iter().enumerate().all(|(i, &v)| i == 2 || v < c * 0.3), "{g:?}");
    // overhead centre: the four tops share it equally, ahead of the floor loudspeakers
    let g = at(pan(49151, 49151, 65535));
    assert!((g[8] - g[11]).abs() < 1e-4 && g[8] > g[0] * 2.0, "{g:?}");
    // constant power
    let total: f32 = g.iter().map(|v| v * v).sum();
    let level = rms(&f.audio[8].samples.iter().map(|&s| s as f32 / 2_147_483_648.0).collect::<Vec<_>>());
    assert!((total.sqrt() - level).abs() < level * 0.01, "{total} {level}");
    // zone gains: the screen-left zone off moves a left-corner object off L
    let mut zones = [ZoneGain::Unity; 9];
    zones[0] = ZoneGain::Zero;
    let g = at(Pan { zones: Some(zones), ..pan(32767, 32767, 0) });
    assert_eq!(g[0], 0.0);
    assert!(g[6] > 0.0);
    // a zone gain attenuates: every zone at about half gives about half the unity level, panned
    // and snapped alike (equal gains must not cancel in the normalisation)
    let half = [ZoneGain::Code(512); 9];
    let k = ZoneGain::Code(512).linear();
    for p in [pan(49151, 32767, 0), Pan { snap: Snap::On(None), ..pan(32767, 32767, 0) }] {
        let unity: f32 = at(p.clone()).iter().map(|v| v * v).sum::<f32>().sqrt();
        let g: f32 = at(Pan { zones: Some(half), ..p }).iter().map(|v| v * v).sum::<f32>().sqrt();
        assert!((g - unity * k).abs() < unity * 0.01, "{g} vs {unity} × {k}");
    }
    // the LFE never carries objects
    assert_eq!(at(pan(49151, 32767, 0))[3], 0.0);
    assert_eq!(n, 1000);
}

#[test]
fn gains_ramp_between_sub_blocks() {
    let mut f = sample_frame(FrameRate::R96, 48_000, Coding::Pcm);
    f.beds.clear();
    // a constant signal, full left in the first sub-block, full right in the second
    f.audio[8].samples = vec![1 << 30; 500];
    f.objects[0].pan = vec![Some(Pan { snap: Snap::On(None), ..pan(32767, 32767, 0) }), Some(Pan { snap: Snap::On(None), ..pan(65535, 32767, 0) })];
    let o = render(&f, &Layout::stereo()).unwrap();
    assert!((o[0][100] - 0.5).abs() < 1e-6 && o[1][100] == 0.0);
    // halfway through the second sub-block the gains have crossed half way
    assert!((o[0][375] - 0.25).abs() < 0.01 && (o[1][375] - 0.25).abs() < 0.01, "{} {}", o[0][375], o[1][375]);
    assert!(o[0][499].abs() < 1e-6 && (o[1][499] - 0.5).abs() < 1e-6);
}

#[test]
fn malformed_frames_are_errors_never_panics() {
    let good = write(&sample_frame(FrameRate::R25, 96_000, Coding::Dlc)).unwrap();
    let pcm = write(&sample_frame(FrameRate::R24, 48_000, Coding::Pcm)).unwrap();
    for data in [&good, &pcm] {
        for cut in (0..data.len()).step_by(37) {
            let _ = parse(&data[..cut]);
        }
        let mut seed = 0x2545_F491_4F6C_DD1Du64;
        for _ in 0..300 {
            let mut d = data.clone();
            for _ in 0..4 {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                let i = (seed % d.len() as u64) as usize;
                d[i] ^= 1 << (seed >> 61);
            }
            if let Ok(f) = parse(&d) {
                for l in [Layout::stereo(), Layout::surround_7_1_4()] {
                    let _ = render(&f, &l);
                }
            }
        }
    }
    assert_eq!(parse(&[]), Err(Error::Truncated));
    assert_eq!(parse(&[0x40, 0x00]), Err(Error::Invalid("not an IAFrame element")));
    // nesting deeper than any real stream
    let mut b = vec![0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00];
    for _ in 0..20 {
        let mut e = vec![0x10, b.len() as u8];
        e.extend_from_slice(&b);
        b = vec![0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01];
        b.extend_from_slice(&e);
        if b.len() > 250 {
            break;
        }
    }
    let mut frame = vec![0x01, 0x00, 0x00, 0x08, 0x00, 0x01];
    frame.extend_from_slice(&b);
    let mut el = vec![0x08, frame.len() as u8];
    el.extend_from_slice(&frame);
    let _ = parse(&el);
}

/// Thousands of tiny silent DLC elements used to expand into unbounded sample buffers (Codex:
/// 5 000 assets, 80 MB); past 1024 per frame the frame is refused before decoding them.
#[test]
fn too_many_audio_elements_are_refused() {
    let mut f = sample_frame(FrameRate::R24, 96_000, Coding::Dlc);
    let n = f.audio[0].samples.len();
    let silent = |id| AudioData { id, coding: Coding::Dlc, samples: vec![0; n] };
    f.audio = (1..=1024).map(silent).collect();
    assert!(parse(&write(&f).unwrap()).is_ok());
    f.audio.push(silent(1025));
    assert!(matches!(parse(&write(&f).unwrap()), Err(Error::Invalid(_))));
}

// ---- conformance (ST 2098-2 Annex C, ST 429-18, ISDCF Doc 15, ST 2067-201) ----

fn rules(f: &Frame, profile: Profile) -> Vec<&'static str> {
    let mut r: Vec<&'static str> = check(f, profile).into_iter().map(|v| v.rule).collect();
    r.dedup();
    r
}

fn ch(id: u32, audio_id: u32) -> BedChannel {
    BedChannel { id, audio_id, gain: Gain::Unity, decorrelation: None }
}

fn bed_of(meta_id: u32, ids: &[u32], first_audio: u32, use_case: Option<u8>) -> Bed {
    Bed {
        meta_id,
        use_case,
        channels: ids.iter().enumerate().map(|(k, &id)| ch(id, first_audio + k as u32)).collect(),
        description: Description::default(),
        beds: Vec::new(),
        remaps: Vec::new(),
    }
}

fn object_of(meta_id: u32, audio_id: u32, use_case: Option<u8>, at: Pan) -> Object {
    let mut pan = vec![None; FrameRate::R24.sub_blocks()];
    pan[0] = Some(at);
    Object { meta_id, audio_id, use_case, pan, description: Description::default(), objects: Vec::new(), zones19: None }
}

/// A 24 fps, 48 kHz, 24-bit PCM frame with assets 1..=`assets` (distinct tones) and no beds or
/// objects yet.
fn empty_frame(assets: u32, max_rendered: u32) -> Frame {
    let mut f = sample_frame(FrameRate::R24, 48_000, Coding::Pcm);
    f.beds.clear();
    f.objects.clear();
    f.authoring_tool = None;
    f.user_data.clear();
    f.max_rendered = max_rendered;
    let n = f.samples();
    f.audio = (1..=assets).map(|id| AudioData { id, coding: Coding::Pcm, samples: tone(n, 50.0 + 37.0 * f64::from(id), 0.1, 48_000.0) }).collect();
    f
}

fn asset(f: &Frame, id: u32) -> Vec<f32> {
    f.audio_data(id).map(|a| a.samples.iter().map(|&s| s as f32 / 2_147_483_648.0).collect()).unwrap_or_default()
}

fn close(a: &[f32], b: &[f32]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-6)
}

fn at(layout: &Layout, label: &str) -> usize {
    layout.speakers.iter().position(|s| s.label == label).unwrap()
}

/// The ten channels of a 9.1 Bed of the Annex A figures: L C R Lss Rss Lrs Rrs Lts Rts LFE.
const OH_IDS: [u32; 10] = [0x00, 0x02, 0x04, 0x05, 0x09, 0x07, 0x08, 0x0B, 0x0C, 0x0D];
const FIVE_IDS: [u32; 6] = [0x00, 0x02, 0x04, 0x06, 0x0A, 0x0D];
const DS_IDS: [u32; 8] = [0x00, 0x02, 0x04, 0x05, 0x09, 0x07, 0x08, 0x0D];

/// Annex A: writes, parses again, and checks the frame is clean for the bare bitstream profile
/// and needs `max` as MaxRendered.
fn annex_ok(f: &Frame, max: u32) {
    assert_eq!(required_max_rendered(f), max);
    assert_eq!(f.max_rendered, max);
    assert!(check(f, Profile::Bitstream).is_empty(), "{:?}", check(f, Profile::Bitstream));
    assert_eq!(&parse(&write(f).unwrap()).unwrap(), f);
}

#[test]
fn annex_a1_two_simultaneous_beds_play_together() {
    let mut f = empty_frame(20, 20);
    f.beds = vec![bed_of(1, &OH_IDS, 1, None), bed_of(2, &OH_IDS, 11, None)];
    annex_ok(&f, 20);
    let l = Layout::overhead_9_1();
    let out = render(&f, &l).unwrap();
    let sum: Vec<f32> = asset(&f, 1).iter().zip(asset(&f, 11)).map(|(a, b)| a + b).collect();
    assert!(close(&out[at(&l, "L")], &sum));
}

#[test]
fn annex_a2_conditional_beds_replace_the_parent() {
    let mut f = empty_frame(24, 10);
    let mut parent = bed_of(1, &OH_IDS, 1, None);
    parent.beds = vec![bed_of(2, &FIVE_IDS, 11, Some(use_case::SURROUND_5_1)), bed_of(5, &DS_IDS, 17, Some(use_case::SURROUND_7_1_DS))];
    f.beds = vec![parent];
    annex_ok(&f, 10);
    for (layout, first) in [(Layout::surround_5_1(), 11), (Layout::surround_7_1(), 17), (Layout::overhead_9_1(), 1), (Layout::stereo(), 1)] {
        let out = render(&f, &layout).unwrap();
        let l = &out[at(&layout, "L")];
        if layout.name == "2.0" {
            // nothing replaces it: the 10-channel Bed folds down, L gets its own channel
            assert!(rms(l) > 0.05);
        } else {
            assert!(close(l, &asset(&f, first)), "{}", layout.name);
        }
    }
}

#[test]
fn annex_a3_bed_remap_applies_in_its_target_environment() {
    let mut f = empty_frame(10, 10);
    let mut bed = bed_of(1, &OH_IDS, 1, None);
    // 10 → 5.1: L, C, R, LFE straight through, Lss → Ls, Rss → Rs
    let dest = vec![0x00, 0x02, 0x04, 0x0D, 0x06, 0x0A];
    let src = [0usize, 1, 2, 9, 3, 4];
    let gains = src.iter().map(|&s| (0..10).map(|c| if c == s { Gain::Unity } else { Gain::Silent }).collect()).collect();
    bed.remaps = vec![Remap {
        meta_id: 1,
        use_case: use_case::SURROUND_5_1,
        sources: 10,
        destinations: 6,
        blocks: std::iter::once(Some(RemapBlock { destinations: dest, gains })).chain(std::iter::repeat_n(None, FrameRate::R24.sub_blocks() - 1)).collect(),
    }];
    f.beds = vec![bed];
    annex_ok(&f, 10);
    let five = Layout::surround_5_1();
    let out = render(&f, &five).unwrap();
    assert!(close(&out[at(&five, "Ls")], &asset(&f, 4)), "Lss feeds Ls");
    assert!(close(&out[at(&five, "LFE")], &asset(&f, 10)));
    let oh = Layout::overhead_9_1();
    let out = render(&f, &oh).unwrap();
    assert!(close(&out[at(&oh, "Lss")], &asset(&f, 4)), "no remap off its UseCase");
}

#[test]
fn annex_a4_bed_and_object_render_together() {
    let mut f = empty_frame(11, 11);
    f.beds = vec![bed_of(1, &OH_IDS, 1, None)];
    f.objects = vec![object_of(2, 11, None, pan(49151, 32767, 0))];
    annex_ok(&f, 11);
    let oh = Layout::overhead_9_1();
    let with = render(&f, &oh).unwrap();
    let beds_only = render_beds(&f, &oh).unwrap();
    let c = at(&oh, "C");
    assert!(rms(&with[c]) > rms(&beds_only[c]) * 1.01);
}

#[test]
fn annex_a5_a_replacement_object_takes_the_parents_place() {
    let mut f = empty_frame(2, 1);
    let mut parent = object_of(2, 1, None, Pan { snap: Snap::On(None), ..pan(32767, 32767, 0) });
    parent.objects = vec![object_of(3, 2, Some(use_case::SURROUND_5_1), Pan { snap: Snap::On(None), ..pan(32767, 32767, 0) })];
    f.objects = vec![parent];
    annex_ok(&f, 1);
    for (layout, want) in [(Layout::surround_5_1(), 2), (Layout::surround_7_1(), 1)] {
        let out = render(&f, &layout).unwrap();
        assert!(close(&out[at(&layout, "L")], &asset(&f, want)), "{}", layout.name);
    }
}

#[test]
fn annex_c_limits_and_hierarchy() {
    let mut f = empty_frame(10, 10);
    f.beds = vec![bed_of(1, &OH_IDS, 1, None)];
    assert!(rules(&f, Profile::Bitstream).is_empty());
    f.max_rendered = 129;
    assert!(rules(&f, Profile::Bitstream).contains(&"ANNEXC.MAXRENDERED"));
    f.max_rendered = 9;
    assert_eq!(rules(&f, Profile::Bitstream), ["MAXRENDERED.COUNT"]);
    // 96 kHz halves the limit
    f.max_rendered = 65;
    f.sample_rate = 96_000;
    assert!(rules(&f, Profile::Bitstream).contains(&"ANNEXC.MAXRENDERED"));
    f.sample_rate = 48_000;
    f.max_rendered = 10;
    // AudioDescriptionText, with its terminator, is 64 bytes at most
    f.beds[0].description.text = Some("x".repeat(63));
    assert!(rules(&f, Profile::Bitstream).is_empty());
    f.beds[0].description.text = Some("x".repeat(64));
    assert_eq!(rules(&f, Profile::Bitstream), ["ANNEXC.DESCRIPTION"]);
    f.beds[0].description.text = None;
    // a Child of a Bed may not have a Child Bed
    let mut inner = bed_of(2, &[0x00], 1, Some(use_case::SURROUND_5_1));
    inner.beds = vec![bed_of(3, &[0x00], 1, Some(use_case::SURROUND_7_1_DS))];
    f.beds[0].beds = vec![inner];
    assert!(rules(&f, Profile::Bitstream).contains(&"ANNEXC.HIERARCHY"));
    f.beds[0].beds.clear();
    // the same for Objects
    let mut o = object_of(2, 1, None, pan(0, 0, 0));
    let mut child = object_of(3, 1, Some(1), pan(0, 0, 0));
    child.objects = vec![object_of(4, 1, Some(2), pan(0, 0, 0))];
    o.objects = vec![child];
    f.objects = vec![o];
    f.max_rendered = 11;
    assert!(rules(&f, Profile::Bitstream).contains(&"ANNEXC.HIERARCHY"));
    f.objects.clear();
    f.max_rendered = 10;
    // a ChannelID appears once per Bed
    f.beds[0].channels[1].id = f.beds[0].channels[0].id;
    assert_eq!(rules(&f, Profile::Bitstream), ["BED.CHANNELID"]);
}

#[test]
fn annex_c_remaps_exclude_each_other_and_child_beds() {
    let remap = |meta_id: u32, use_case: u8| Remap { meta_id, use_case, sources: 10, destinations: 6, blocks: vec![None; FrameRate::R24.sub_blocks()] };
    let mut f = empty_frame(10, 10);
    f.beds = vec![bed_of(1, &OH_IDS, 1, None)];
    f.beds[0].remaps = vec![remap(1, 0x01), remap(2, 0x02)];
    assert!(rules(&f, Profile::Bitstream).is_empty(), "different UseCases never meet");
    f.beds[0].remaps = vec![remap(1, 0x01), remap(2, 0x01)];
    assert!(rules(&f, Profile::Bitstream).contains(&"ANNEXC.REMAPS"));
    f.beds[0].remaps = vec![remap(1, 0x01)];
    f.beds[0].beds = vec![bed_of(2, &FIVE_IDS, 1, Some(0x01))];
    assert!(rules(&f, Profile::Bitstream).contains(&"ANNEXC.BED_REMAP"));
    f.beds[0].beds = vec![bed_of(2, &FIVE_IDS, 1, Some(0x02))];
    assert!(!rules(&f, Profile::Bitstream).contains(&"ANNEXC.BED_REMAP"));
}

#[test]
fn dcp_and_imf_profiles_are_opposites() {
    let mut pcm = sample_frame(FrameRate::R24, 48_000, Coding::Pcm);
    pcm.user_data.clear();
    assert!(check(&pcm, Profile::Bitstream).is_empty());
    assert_eq!(rules(&pcm, Profile::Dcp), ["PROFILE.CODING"]);
    assert!(rules(&pcm, Profile::Imf).is_empty());
    let dlc = sample_frame(FrameRate::R24, 48_000, Coding::Dlc);
    assert_eq!(rules(&dlc, Profile::Dcp), ["PROFILE.USERDATA"]);
    assert_eq!(rules(&dlc, Profile::Imf), ["PROFILE.CODING"]);
    // 24 bits in both; 29.97 and 59.94 are not in the published standard
    let mut f = sample_frame(FrameRate::R24, 48_000, Coding::Pcm);
    f.user_data.clear();
    f.bit_depth = 16;
    assert!(rules(&f, Profile::Imf).contains(&"PROFILE.BITDEPTH"));
    let mut f = sample_frame(FrameRate::R29_97, 48_000, Coding::Dlc);
    f.user_data.clear();
    assert!(check(&f, Profile::Bitstream).is_empty());
    assert_eq!(rules(&f, Profile::Dcp), ["PROFILE.FRAMERATE"]);
    assert!(is_published_rate(FrameRate::R23_976) && !is_published_rate(FrameRate::R59_94));
    // an IMF has no BedRemap, no conditional elements but Always Use, and no children
    let mut f = empty_frame(10, 10);
    f.beds = vec![bed_of(1, &OH_IDS, 1, Some(use_case::ALWAYS))];
    assert!(rules(&f, Profile::Imf).is_empty());
    f.beds[0].use_case = Some(use_case::OH_9_1);
    assert!(rules(&f, Profile::Imf).contains(&"PROFILE.CONDITIONAL"));
    f.beds[0].use_case = None;
    f.beds[0].beds = vec![bed_of(2, &FIVE_IDS, 1, Some(use_case::ALWAYS))];
    assert!(rules(&f, Profile::Imf).contains(&"PROFILE.CHILDREN"));
    f.beds[0].beds.clear();
    f.beds[0].remaps = vec![Remap { meta_id: 1, use_case: 1, sources: 10, destinations: 6, blocks: vec![None; FrameRate::R24.sub_blocks()] }];
    assert!(rules(&f, Profile::Imf).contains(&"PROFILE.REMAP"));
}

#[test]
fn sequences_keep_their_beds_and_rates() {
    let a = sample_frame(FrameRate::R24, 48_000, Coding::Pcm);
    assert!(check_sequence(&[a.clone(), a.clone(), a.clone()]).is_empty());
    let mut b = a.clone();
    b.frame_rate = FrameRate::R25;
    b.bit_depth = 16;
    b.sample_rate = 96_000;
    let r: Vec<_> = check_sequence(&[a.clone(), b]).into_iter().map(|v| v.rule).collect();
    assert_eq!(r, ["SEQ.FRAMERATE", "SEQ.BITDEPTH", "SEQ.SAMPLERATE"]);
    let mut c = a.clone();
    c.beds[0].channels.pop();
    assert_eq!(check_sequence(&[a, c]).first().map(|v| v.rule), Some("SEQ.BEDS"));
}

#[test]
fn dcp_use_case_channel_and_frame_size_limits() {
    let mut f = empty_frame(10, 10);
    f.beds = vec![bed_of(1, &OH_IDS, 1, None)];
    f.audio.iter_mut().for_each(|a| a.coding = Coding::Dlc);
    assert!(rules(&f, Profile::Dcp).is_empty());
    f.beds[0].beds = vec![bed_of(2, &FIVE_IDS, 1, Some(use_case::ITU_D))];
    f.beds[0].use_case = None;
    assert_eq!(rules(&f, Profile::Dcp), ["PROFILE.USECASE"]);
    f.beds[0].beds.clear();
    f.beds[0].channels[0].id = 0x80;
    assert_eq!(rules(&f, Profile::Dcp), ["PROFILE.CHANNELID"]);
    // ST 429-18 Table 1
    assert_eq!(dcp_max_frame_size(FrameRate::R24), Some(781_250));
    assert_eq!(dcp_max_frame_size(FrameRate::R96), Some(195_313));
    assert_eq!(dcp_max_frame_size(FrameRate::R120), Some(156_250));
    assert_eq!(dcp_max_frame_size(FrameRate::R23_976), None);
    assert!(check_dcp_frame_size(FrameRate::R24, 781_250).is_none());
    assert_eq!(check_dcp_frame_size(FrameRate::R24, 781_251).map(|v| v.rule), Some("PROFILE.FRAMESIZE"));
    assert!(check_dcp_frame_size(FrameRate::R23_976, usize::MAX).is_none());
}

/// A frame that satisfies ISDCF Doc 15: 7.1 Bed, one Object.
fn profile1_frame() -> Frame {
    let mut f = sample_frame(FrameRate::R24, 48_000, Coding::Dlc);
    f.authoring_tool = None;
    f.user_data.clear();
    f.objects[0].pan =
        f.objects[0].pan.iter().map(|p| p.as_ref().map(|p| Pan { gain: Gain::Unity, snap: Snap::On(None), spread: Spread::OneD(0), ..p.clone() })).collect();
    f
}

#[test]
fn profile_1_follows_isdcf_doc_15() {
    let base = profile1_frame();
    assert_eq!(rules(&base, Profile::DcpProfile1), Vec::<&str>::new());
    let breaks = |what: &str, rule: &str, edit: &dyn Fn(&mut Frame)| {
        let mut f = base.clone();
        edit(&mut f);
        assert!(rules(&f, Profile::DcpProfile1).contains(&rule), "{what}: expected {rule}, got {:?}", rules(&f, Profile::DcpProfile1));
    };
    breaks("96 kHz", "P1.SAMPLERATE", &|f| f.sample_rate = 96_000);
    breaks("25 fps ok but 96 fps not", "P1.FRAMERATE", &|f| f.frame_rate = FrameRate::R96);
    breaks("two beds", "P1.BEDS", &|f| f.beds.push(bed_of(9, &[0x00], 1, None)));
    breaks("eleven channels", "P1.BEDCHANNELS", &|f| f.beds[0].channels.extend((0..3).map(|k| ch(0x0B + k, 1))));
    breaks("odd channel", "P1.CHANNELS", &|f| f.beds[0].channels[0].id = 0x06);
    breaks("119 objects", "P1.OBJECTS", &|f| {
        let o = f.objects[0].clone();
        f.objects = vec![o; 119];
    });
    breaks("object id", "P1.OBJECT_METAID", &|f| f.objects[0].meta_id = 119);
    breaks("authoring tool", "P1.AUTHORING", &|f| f.authoring_tool = Some("x".into()));
    breaks("bed gain", "P1.BEDGAIN", &|f| f.beds[0].channels[0].gain = Gain::Code(0));
    breaks("bed decorrelation", "P1.DECOR", &|f| f.beds[0].channels[0].decorrelation = Some(Decorrelation::Max));
    breaks("conditional bed", "P1.CONDITIONAL", &|f| f.beds[0].use_case = Some(use_case::OH_9_1));
    breaks("child bed", "P1.CHILDREN", &|f| f.beds[0].beds = vec![bed_of(7, &[0x00], 1, Some(use_case::ALWAYS))]);
    breaks("remap", "P1.REMAP", &|f| f.beds[0].remaps = vec![Remap { meta_id: 1, use_case: 1, sources: 8, destinations: 6, blocks: vec![None; 8] }]);
    let pan_edit = |f: &mut Frame, e: &dyn Fn(&mut Pan)| f.objects[0].pan.iter_mut().flatten().for_each(e);
    breaks("snap tolerance", "P1.SNAP", &|f| pan_edit(f, &|p| p.snap = Snap::On(Some(10))));
    breaks("object gain", "P1.OBJECTGAIN", &|f| pan_edit(f, &|p| p.gain = Gain::Code(64)));
    breaks("spread", "P1.SPREAD", &|f| pan_edit(f, &|p| p.spread = Spread::None));
    breaks("decor coef", "P1.DECOR", &|f| pan_edit(f, &|p| p.decorrelation = Decorrelation::Coef(9)));
    breaks("zones19", "P1.ZONES19", &|f| f.objects[0].zones19 = Some(ObjectZones19 { blocks: vec![Some([ZoneGain::Unity; 19])] }));
    breaks("zone code", "P1.ZONEGAIN", &|f| pan_edit(f, &|p| p.zones = Some([ZoneGain::Code(5); 9])));
    // the zone sets of 5.5: set 1a is allowed, all nine on is not
    let mut ok = base.clone();
    let set1a = [true, true, true, true, true, false, false, true, true].map(|on| if on { ZoneGain::Unity } else { ZoneGain::Zero });
    ok.objects[0].pan.iter_mut().flatten().for_each(|p| p.zones = Some(set1a));
    assert!(rules(&ok, Profile::DcpProfile1).is_empty());
    breaks("all zones on", "P1.ZONESET", &|f| pan_edit(f, &|p| p.zones = Some([ZoneGain::Unity; 9])));
    // the table has 11 distinct sets
    assert_eq!(P1_ZONE_SETS.len(), 11);
    assert!(P1_CHANNELS.iter().all(|&c| channel_position(c).is_some()));
}

// ---- loudspeaker layouts (ST 2098-5) and the nineteen zones ----

#[test]
fn st_2098_5_layouts_have_their_loudspeakers_and_use_cases() {
    let want = [
        ("2.0", 2, None),
        ("5.1", 6, Some(use_case::SURROUND_5_1)),
        ("7.1", 8, Some(use_case::SURROUND_7_1_DS)),
        ("7.1.4", 12, Some(use_case::ITU_J)),
        ("9.1OH", 10, Some(use_case::OH_9_1)),
        ("9.1HT", 10, None),
        ("11.1HT", 12, Some(use_case::HT_11_1)),
        ("13.1HT", 14, Some(use_case::HT_13_1)),
        ("15.1HT", 16, None),
        ("4+5+0", 10, Some(use_case::ITU_D)),
    ];
    let all = Layout::all();
    assert_eq!(all.len(), want.len());
    for (l, (name, n, uc)) in all.iter().zip(want) {
        assert_eq!(l.name, name);
        assert_eq!(l.channels(), n, "{name}");
        if let Some(u) = uc {
            assert!(l.use_cases.contains(&u), "{name}");
        }
        let mut ids: Vec<u32> = l.speakers.iter().map(|s| s.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), n, "{name}: every loudspeaker has its own ChannelID");
        assert_eq!(l.speakers.iter().filter(|s| s.lfe).count(), usize::from(name != "2.0"), "{name}");
    }
    let labels = |l: &Layout| l.speakers.iter().map(|s| s.label).collect::<Vec<_>>().join(" ");
    assert_eq!(labels(&Layout::height_15_1()), "L R C LFE Lss Rss Lrs Rrs Lh Rh Ch Lssh Rssh Lrsh Rrsh Ts");
    assert_eq!(labels(&Layout::overhead_9_1()), "L R C LFE Lss Rss Lrs Rrs Lts Rts");
}

#[test]
fn a_bed_for_every_soundfield_group_plays_only_there() {
    // an 11.1HT, 13.1HT and 9.1OH Bed, each one channel on the loudspeaker that group adds
    let mut f = empty_frame(4, 4);
    let mut parent = bed_of(1, &[0x00], 1, None);
    parent.beds =
        vec![bed_of(2, &[0x10], 2, Some(use_case::HT_11_1)), bed_of(3, &[0x0E], 3, Some(use_case::HT_13_1)), bed_of(4, &[0x0B], 4, Some(use_case::OH_9_1))];
    f.beds = vec![parent];
    f.max_rendered = 1;
    assert!(rules(&f, Profile::Bitstream).is_empty());
    for (layout, label, asset_id) in [(Layout::height_11_1(), "Ch", 2), (Layout::height_13_1(), "Lh", 3), (Layout::overhead_9_1(), "Lts", 4)] {
        let out = render(&f, &layout).unwrap();
        assert!(close(&out[at(&layout, label)], &asset(&f, asset_id)), "{}", layout.name);
        assert_eq!(rms(&out[at(&layout, "L")]), 0.0, "{}: the parent Bed is replaced", layout.name);
    }
    // 7.1 matches none of them: the parent Bed plays
    let l = Layout::surround_7_1();
    assert!(close(&render(&f, &l).unwrap()[0], &asset(&f, 1)));
}

#[test]
fn object_zone_definition_19_replaces_the_nine_zones() {
    let l = Layout::height_15_1();
    let blocks = FrameRate::R24.sub_blocks();
    let mut f = empty_frame(1, 1);
    // an object in the middle of the ceiling; all nine zones off would silence it
    let p = Pan { zones: Some([ZoneGain::Zero; 9]), ..pan(49151, 49151, 65535) };
    f.objects = vec![object_of(2, 1, None, p)];
    let silent = render(&f, &l).unwrap();
    assert!(silent.iter().all(|c| rms(c) == 0.0));
    // nineteen zones with only the centre ceiling on: the zones of the Object definition
    // replace the nine, so Ts plays and nothing else does
    let mut z = [ZoneGain::Zero; 19];
    z[17] = ZoneGain::Unity;
    f.objects[0].zones19 = Some(ObjectZones19 { blocks: std::iter::once(Some(z)).chain(std::iter::repeat_n(None, blocks - 1)).collect() });
    let out = render(&f, &l).unwrap();
    for (s, c) in l.speakers.iter().zip(&out) {
        assert_eq!(rms(c) > 0.0, s.label == "Ts", "{}", s.label);
    }
    // the order of Table 28: height screen left / centre / right, walls, ceiling
    let zone = |label: &str| zone19(&l.speakers[at(&l, label)]);
    assert_eq!([zone("L"), zone("C"), zone("R")], [Some(0), Some(1), Some(2)]);
    assert_eq!([zone("Lh"), zone("Ch"), zone("Rh")], [Some(3), Some(4), Some(5)]);
    assert_eq!([zone("Lrs"), zone("Rrs"), zone("Lrsh"), zone("Rrsh")], [Some(6), Some(8), Some(9), Some(11)]);
    assert_eq!([zone("Lss"), zone("Lssh"), zone("Rss"), zone("Rssh")], [Some(12), Some(13), Some(14), Some(15)]);
    assert_eq!((zone("Ts"), zone("LFE")), (Some(17), None));
}
