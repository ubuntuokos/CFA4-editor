use super::*;

/// A deterministic pseudo-random byte stream.
fn noise(n: usize, seed: u32) -> Vec<u8> {
    let mut x = seed.max(1);
    (0..n)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            x as u8
        })
        .collect()
}

fn sine(freq: f64, rate: u32, seconds: f64, amp: f64) -> Vec<f32> {
    let n = (f64::from(rate) * seconds) as usize;
    (0..n).map(|i| (amp * (2.0 * std::f64::consts::PI * freq * i as f64 / f64::from(rate)).sin()) as f32).collect()
}

#[test]
fn dsf_round_trips_with_a_partial_last_block() {
    let samples = (dsf::BLOCK as u64 * 8) * 2 + 8 * 1000 + 3;
    let bytes = samples.div_ceil(8) as usize;
    let dsd = Dsd { rate: DSD64, samples, channels: vec![noise(bytes, 1), noise(bytes, 2)], container: Container::Dsf, truncated: false };
    let file = dsf::write(&dsd).unwrap();
    assert_eq!(&file[..4], b"DSD ");
    assert_eq!(file.len(), 28 + 52 + 12 + 3 * dsf::BLOCK * 2);
    let back = read(&file).unwrap();
    assert_eq!(back.rate, DSD64);
    assert_eq!(back.samples, samples);
    assert_eq!(back.channels.len(), 2);
    for (a, b) in back.channels.iter().zip(&dsd.channels) {
        assert_eq!(&a[..bytes], &b[..]);
    }
    assert_eq!(back.rate_label(), "DSD64");
}

#[test]
fn dsf_msb_first_files_are_read_as_stored() {
    let dsd = Dsd { rate: DSD128, samples: 8 * 5000, channels: vec![noise(5000, 7)], container: Container::Dsf, truncated: false };
    let mut file = dsf::write(&dsd).unwrap();
    // Rewrite as "bits per sample 8" (MSB first) with the data un-reversed.
    file[28 + 32..28 + 36].copy_from_slice(&8u32.to_le_bytes());
    for v in &mut file[28 + 52 + 12..] {
        *v = v.reverse_bits();
    }
    let back = read(&file).unwrap();
    assert_eq!(&back.channels[0][..5000], &dsd.channels[0][..]);
}

#[test]
fn dsdiff_round_trips_and_keeps_the_wav_order() {
    let n = 6000;
    let planes: Vec<Vec<u8>> = (0..6).map(|c| noise(n, 10 + c)).collect();
    let dsd = Dsd { rate: DSD64, samples: n as u64 * 8, channels: planes.clone(), container: Container::Dsdiff, truncated: false };
    let file = dff::write(&dsd).unwrap();
    let back = read(&file).unwrap();
    assert_eq!(back.container, Container::Dsdiff);
    assert_eq!(back.channels, planes);
    assert_eq!(back.samples, n as u64 * 8);
}

#[test]
fn dst_compressed_dsdiff_is_refused_clearly() {
    let dsd = Dsd { rate: DSD64, samples: 800, channels: vec![noise(100, 3), noise(100, 4)], container: Container::Dsdiff, truncated: false };
    let mut file = dff::write(&dsd).unwrap();
    let at = file.windows(8).position(|w| w == b"CMPRDSD " || &w[..4] == b"CMPR").unwrap();
    // The compression type follows the chunk id and its 8-byte size.
    file[at + 12..at + 16].copy_from_slice(b"DST ");
    assert_eq!(read(&file), Err(Error::Dst));
}

#[test]
fn damaged_files_never_panic() {
    let dsd = Dsd { rate: DSD64, samples: 8 * 9000, channels: vec![noise(9000, 5), noise(9000, 6)], container: Container::Dsf, truncated: false };
    for file in [dsf::write(&dsd).unwrap(), dff::write(&dsd).unwrap()] {
        for cut in (0..file.len()).step_by(97).chain([1, 3, 11, 27, 79, 91, 92]) {
            let _ = read(&file[..cut.min(file.len())]);
        }
        let mut bad = file.clone();
        for (i, v) in noise(bad.len(), 9).into_iter().enumerate() {
            if i % 13 == 0 {
                bad[i] ^= v;
            }
        }
        let _ = read(&bad);
    }
    assert_eq!(read(b"RIFF...."), Err(Error::NotDsd));
    assert!(read(b"DSD ").is_err());
}

#[test]
fn the_noise_transfer_function_follows_its_design_rules() {
    let ntf = modulate::Ntf::design();
    assert!((ntf.gain(0.5) - modulate::NTF_MAX_GAIN).abs() < 1e-6, "{}", ntf.gain(0.5));
    // At least 66 dB of noise suppression up to 20 kHz at DSD64 (the design gives about 72).
    let at_20k = ntf.gain(20_000.0 / f64::from(DSD64));
    assert!(at_20k < 5e-4, "{at_20k}");
    assert!(ntf.gain(1_000.0 / f64::from(DSD64)) < at_20k);
}

#[test]
fn silence_decodes_to_near_zero() {
    let pcm = vec![vec![0.0f32; 8820]];
    let (dsd, stats) = modulate::encode(&pcm, 88_200, DSD64).unwrap();
    assert_eq!(stats.resets, 0);
    let (_, out) = decimate::to_pcm(&dsd).unwrap();
    let peak = out[0][1000..7800].iter().fold(0f32, |m, v| m.max(v.abs()));
    assert!(peak < 1e-4, "{peak}");
}

#[test]
fn a_sine_survives_modulation_and_decimation() {
    for (rate, dsd_rate) in [(88_200, DSD64), (44_100, DSD64), (88_200, DSD128)] {
        let pcm = vec![sine(997.0, rate, 0.4, 0.5)];
        let (dsd, stats) = modulate::encode(&pcm, rate, dsd_rate).unwrap();
        assert_eq!(stats.resets, 0);
        assert_eq!(dsd.samples, pcm[0].len() as u64 * u64::from(dsd_rate / rate));
        let (out_rate, out) = decimate::to_pcm(&dsd).unwrap();
        assert_eq!(out_rate, 88_200);
        let snr = analysis::inband_snr(&out[0], out_rate, 997.0, 4000);
        eprintln!("{rate} Hz → DSD{}: in-band SNR {snr:.1} dB", dsd_rate / 44_100);
        assert!(snr > 90.0, "{snr}");
        // Level: PCM 0.5 comes back as 0.5.
        let peak = out[0][4000..out[0].len() - 4000].iter().fold(0f32, |m, v| m.max(v.abs()));
        assert!((peak - 0.5).abs() < 0.005, "{peak}");
    }
}

#[test]
fn full_scale_input_stays_stable() {
    let pcm = vec![sine(1000.0, 88_200, 0.2, 1.2)]; // clipped at ±1.0 (50 % modulation)
    let (dsd, stats) = modulate::encode(&pcm, 88_200, DSD64).unwrap();
    assert_eq!(stats.resets, 0);
    let (_, out) = decimate::to_pcm(&dsd).unwrap();
    let peak = out[0][2000..15000].iter().fold(0f32, |m, v| m.max(v.abs()));
    assert!((0.95..1.05).contains(&peak), "{peak}");
}

#[test]
fn bad_rates_are_refused() {
    let pcm = vec![vec![0.0f32; 100]];
    assert!(modulate::encode(&pcm, 48_000, DSD64).is_err());
    assert!(modulate::encode(&pcm, 88_200, 2_822_401).is_err());
    assert!(modulate::encode(&[], 88_200, DSD64).is_err());
}

#[test]
fn streaming_encoder_and_block_writer_match_the_one_shot_forms() {
    let pcm = vec![sine(997.0, 88_200, 0.3, 0.5), sine(440.0, 88_200, 0.3, 0.25)];
    let (whole, _) = modulate::encode(&pcm, 88_200, DSD64).unwrap();
    let one_shot = dsf::write(&whole).unwrap();
    let mut enc = modulate::Encoder::new(2, 88_200, DSD64).unwrap();
    let mut blocks = dsf::BlockWriter::new(2);
    let mut file = dsf::header(2, DSD64, whole.samples).unwrap();
    let mut planes: Vec<Vec<u8>> = vec![Vec::new(); 2];
    // Pieces of odd sizes, including empty ones and ones shorter than the filter delay.
    let mut at = 0;
    for (i, len) in [0usize, 7, 1, 4410, 31, 9999, 0, 2].iter().cycle().enumerate() {
        if at >= pcm[0].len() {
            break;
        }
        let end = (at + len + i).min(pcm[0].len());
        let out = enc.push(&[pcm[0][at..end].to_vec(), pcm[1][at..end].to_vec()]);
        assert_eq!(out[0].len(), out[1].len());
        file.extend(blocks.push(&out));
        for (p, o) in planes.iter_mut().zip(out) {
            p.extend(o);
        }
        at = end;
    }
    let tail = enc.finish();
    file.extend(blocks.push(&tail));
    file.extend(blocks.finish());
    for (p, o) in planes.iter_mut().zip(tail) {
        p.extend(o);
    }
    assert_eq!(enc.bits_written(), whole.samples);
    assert_eq!(planes, whole.channels);
    assert_eq!(file, one_shot);
}

/// Every header field set to hostile values (sizes, offsets, sample and channel counts):
/// the readers return an error or a file, never panic.
#[test]
fn hostile_header_fields_never_panic() {
    let dsd = Dsd { rate: DSD64, samples: 8 * 3000, channels: vec![noise(3000, 21), noise(3000, 22)], container: Container::Dsf, truncated: false };
    let values: [u64; 6] = [0, 1, 0x7FFF_FFFF, 0xFFFF_FFFF, u64::MAX / 2, u64::MAX];
    // DSF: DSD chunk size, fmt size, format id, channel type, channels, rate, bits, samples,
    // block size, data size.
    let dsf = dsf::write(&dsd).unwrap();
    let dsf_fields: [(usize, usize); 10] = [(4, 8), (32, 8), (44, 4), (48, 4), (52, 4), (56, 4), (60, 4), (64, 8), (72, 4), (84, 8)];
    // DSDIFF: FRM8 size, then every 8-byte chunk size and the 2-byte CHNL count found in the file.
    let dff = dff::write(&dsd).unwrap();
    let mut dff_fields: Vec<(usize, usize)> = vec![(4, 8)];
    for id in [b"FVER", b"PROP", b"FS  ", b"CHNL", b"CMPR", b"DSD "] {
        for at in dff.windows(4).enumerate().filter(|(i, w)| *i > 12 && w == id).map(|(i, _)| i) {
            dff_fields.push((at + 4, 8));
            if id == b"CHNL" {
                dff_fields.push((at + 12, 2));
            }
        }
    }
    for (file, fields, big_endian) in [(&dsf, &dsf_fields[..], false), (&dff, &dff_fields[..], true)] {
        for &(at, width) in fields {
            for v in values {
                let mut bad = file.clone();
                let bytes = if big_endian { v.to_be_bytes() } else { v.to_le_bytes() };
                let field = if big_endian { &bytes[8 - width..] } else { &bytes[..width] };
                bad[at..at + width].copy_from_slice(field);
                let r = std::panic::catch_unwind(|| read(&bad));
                assert!(r.is_ok(), "field at {at} = {v:#x} panicked");
            }
        }
    }
}

#[test]
fn dsdiff_multichannel_ids_follow_the_spec() {
    let ids = |file: &[u8]| -> Vec<[u8; 4]> {
        let at = file.windows(4).position(|w| w == b"CHNL").unwrap() + 12;
        let n = usize::from(u16::from_be_bytes([file[at], file[at + 1]]));
        (0..n).map(|i| file[at + 2 + 4 * i..at + 6 + 4 * i].try_into().unwrap()).collect()
    };
    let make = |n: usize| Dsd {
        rate: DSD64,
        samples: 800,
        channels: (0..n).map(|c| noise(100, 30 + c as u32)).collect(),
        container: Container::Dsdiff,
        truncated: false,
    };
    assert_eq!(ids(&dff::write(&make(2)).unwrap()), [*b"SLFT", *b"SRGT"]);
    assert_eq!(ids(&dff::write(&make(5)).unwrap()), [*b"MLFT", *b"MRGT", *b"C   ", *b"LS  ", *b"RS  "]);
    assert_eq!(ids(&dff::write(&make(6)).unwrap()), [*b"MLFT", *b"MRGT", *b"C   ", *b"LFE ", *b"LS  ", *b"RS  "]);
    // A file in another channel order (MLFT/MRGT included) is read back in the WAV order.
    let dsd = make(6);
    let mut file = dff::write(&dsd).unwrap();
    let at = file.windows(4).position(|w| w == b"CHNL").unwrap() + 14;
    // Swap the ids of the first two channels and their data: RS first, MLFT last.
    file[at..at + 4].copy_from_slice(b"RS  ");
    file[at + 20..at + 24].copy_from_slice(b"MLFT");
    let data = file.windows(4).rposition(|w| w == b"DSD ").unwrap() + 12;
    for frame in file[data..].chunks_exact_mut(6) {
        frame.swap(0, 5);
    }
    assert_eq!(read(&file).unwrap().channels, dsd.channels);
}

#[test]
fn padding_bits_of_the_last_byte_are_not_audio() {
    // The same audio with the 3 padding bits of the last byte set or clear decodes the same.
    let mut ones = noise(2000, 41);
    let mut zeros = ones.clone();
    ones.truncate(1999);
    zeros.truncate(1999);
    let last = noise(1, 42)[0] & 0xF8;
    ones.push(last | 0x07);
    zeros.push(last);
    // the last audio byte is index 1999: 5 audio bits, 3 padding bits
    let samples = 1999 * 8 + 5;
    let a = decimate::to_pcm(&Dsd { rate: DSD64, samples, channels: vec![ones], container: Container::Dsf, truncated: false }).unwrap();
    let b = decimate::to_pcm(&Dsd { rate: DSD64, samples, channels: vec![zeros], container: Container::Dsf, truncated: false }).unwrap();
    assert_eq!(a, b);
}

#[test]
fn only_the_named_dsd_rates_are_read() {
    let dsd = |rate| Dsd { rate, samples: 800, channels: vec![noise(100, 50)], container: Container::Dsf, truncated: false };
    for rate in [DSD64, DSD128, DSD256, 8 * DSD64] {
        assert_eq!(read(&dsf::write(&dsd(rate)).unwrap()).unwrap().rate, rate);
    }
    // DSD192 is a multiple of DSD64 but not one of the rates the error message names
    for rate in [3 * DSD64, 5 * DSD64, 16 * DSD64] {
        assert!(dsf::write(&dsd(rate)).is_err(), "{rate}");
    }
}

#[test]
fn dsf_l_r_c_lfe_becomes_5_1_and_quad_stays_quad() {
    let planes: Vec<Vec<u8>> = (0..4).map(|c| noise(100, 60 + c)).collect();
    let dsd = Dsd { rate: DSD64, samples: 800, channels: planes.clone(), container: Container::Dsf, truncated: false };
    let mut file = dsf::write(&dsd).unwrap();
    // the writer labels four channels quad (type 4): read back as they are
    assert_eq!(read(&file).unwrap().channels, planes);
    // channel type 5 (L R C LFE): C and LFE keep their places, the surrounds are silent
    file[48..52].copy_from_slice(&5u32.to_le_bytes());
    let back = read(&file).unwrap();
    assert_eq!(back.channels.len(), 6);
    assert_eq!(back.channels[..4], planes[..]);
    assert!(back.channels[4..].iter().all(|p| p.iter().all(|&v| v == 0x69)));
}

#[test]
fn dsdiff_c_and_lfe_without_surrounds_become_5_1() {
    let planes: Vec<Vec<u8>> = (0..4).map(|c| noise(100, 70 + c)).collect();
    let dsd = Dsd { rate: DSD64, samples: 800, channels: planes.clone(), container: Container::Dsdiff, truncated: false };
    let mut file = dff::write(&dsd).unwrap();
    // quad ids (MLFT MRGT LS RS) → C and LFE
    let at = file.windows(4).position(|w| w == b"CHNL").unwrap() + 14;
    file[at + 8..at + 12].copy_from_slice(b"C   ");
    file[at + 12..at + 16].copy_from_slice(b"LFE ");
    let back = read(&file).unwrap();
    assert_eq!(back.channels.len(), 6);
    assert_eq!(back.channels[..4], planes[..]);
    assert!(back.channels[4..].iter().all(|p| p.iter().all(|&v| v == 0x69)));
}

#[test]
fn dsdiff_content_after_the_form_is_ignored() {
    let dsd = Dsd { rate: DSD64, samples: 8 * 100, channels: vec![noise(100, 80)], container: Container::Dsdiff, truncated: false };
    let mut file = dff::write(&dsd).unwrap();
    // a stray second sound chunk after the FRM8 end must not replace the audio
    file.extend_from_slice(b"DSD ");
    file.extend_from_slice(&2u64.to_be_bytes());
    file.extend_from_slice(&[0xFF, 0xFF]);
    let back = read(&file).unwrap();
    assert_eq!(back.channels, dsd.channels);
    assert_eq!(back.samples, 800);
    assert!(!back.truncated);
}

#[test]
fn dsdiff_writer_refuses_a_partial_last_byte() {
    let dsd = Dsd { rate: DSD64, samples: 9, channels: vec![noise(2, 90)], container: Container::Dsdiff, truncated: false };
    assert!(matches!(dff::write(&dsd), Err(Error::Unsupported(_))));
    assert!(dff::write(&Dsd { samples: 16, ..dsd }).is_ok());
}

#[test]
fn cut_off_files_play_what_is_there_and_say_so() {
    let samples = 8 * 3 * dsf::BLOCK as u64;
    let bytes = samples.div_ceil(8) as usize;
    let dsd = Dsd { rate: DSD64, samples, channels: vec![noise(bytes, 91), noise(bytes, 92)], container: Container::Dsf, truncated: false };
    let dsf = dsf::write(&dsd).unwrap();
    assert!(!read(&dsf).unwrap().truncated);
    // only the first round of blocks is left
    let cut = read(&dsf[..92 + 2 * dsf::BLOCK]).unwrap();
    assert!(cut.truncated);
    assert_eq!(cut.samples, 8 * dsf::BLOCK as u64);
    let dff = dff::write(&Dsd { container: Container::Dsdiff, ..dsd }).unwrap();
    assert!(!read(&dff).unwrap().truncated);
    let cut = read(&dff[..dff.len() - 1000]).unwrap();
    assert!(cut.truncated);
    assert!(cut.samples < samples);
}

#[test]
fn nan_input_is_silence() {
    let mut pcm = vec![vec![0.0f32; 8820]];
    for v in pcm[0].iter_mut().step_by(7) {
        *v = f32::NAN;
    }
    let (dsd, stats) = modulate::encode(&pcm, 88_200, DSD64).unwrap();
    assert_eq!(stats.resets, 0);
    let (_, out) = decimate::to_pcm(&dsd).unwrap();
    let peak = out[0][1000..7800].iter().fold(0f32, |m, v| m.max(v.abs()));
    assert!(peak < 1e-4, "{peak}");
}

#[test]
fn the_pcm_limit_counts_the_channels_a_layout_adds() {
    // one centre plane with an LFE id: four 88.2 kHz samples per plane, six planes after 5.1
    let dsd = Dsd { rate: DSD64, samples: 8 * 16, channels: vec![noise(16, 90)], container: Container::Dsdiff, truncated: false };
    let mut file = dff::write(&dsd).unwrap();
    let at = file.windows(4).position(|w| w == b"CHNL").unwrap() + 14;
    file[at..at + 4].copy_from_slice(b"LFE ");
    assert_eq!(crate::read_within(&file, 24).unwrap().channels.len(), 6);
    assert_eq!(crate::read_within(&file, 23), Err(Error::TooLong(23)));
    let dsf = dsf::write(&Dsd { container: Container::Dsf, ..dsd.clone() }).unwrap();
    assert_eq!(crate::read_within(&dsf, 4).unwrap().channels.len(), 1);
    assert_eq!(crate::read_within(&dsf, 3), Err(Error::TooLong(3)));
    assert_eq!(crate::pcm_samples(6, 32 * 1000, DSD64), 6000);
}

#[test]
fn the_limit_also_bounds_the_dsd_planes_a_layout_adds() {
    // DSD512: 64 bytes a plane decimate to only two PCM samples, so the PCM count alone would
    // let six 64-byte planes through a 50-sample limit; their 384 bytes exceed its 4 × 50.
    let dsd = Dsd { rate: 8 * DSD64, samples: 8 * 64, channels: vec![noise(64, 91)], container: Container::Dsdiff, truncated: false };
    let mut file = dff::write(&dsd).unwrap();
    let at = file.windows(4).position(|w| w == b"CHNL").unwrap() + 14;
    file[at..at + 4].copy_from_slice(b"LFE ");
    assert_eq!(crate::read_within(&file, 50), Err(Error::TooLarge(200)));
    assert_eq!(crate::read_within(&file, 96).unwrap().channels.len(), 6);
}
