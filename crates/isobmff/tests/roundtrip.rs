//! Property tests: write with our muxers, read back, compare sample tables and bytes.

use cfa4_isobmff::*;
use proptest::prelude::*;
use std::io::Cursor;

#[derive(Clone, Debug)]
struct S {
    size: usize,
    duration: u32,
    cto: i32,
    sync: bool,
}

fn sample_strategy() -> impl Strategy<Value = S> {
    (0usize..300, 1u32..3000, -200i32..2000, any::<bool>()).prop_map(|(size, duration, cto, sync)| S { size, duration, cto, sync })
}

fn payload(track: usize, i: usize, n: usize) -> Vec<u8> {
    (0..n).map(|k| (track * 31 + i * 7 + k) as u8).collect()
}

fn entry(kind: u8) -> SampleEntry {
    match kind {
        0 => SampleEntry::avc(AvcConfig::new(vec![vec![0x67, 0x64, 0, 0x28, 1, 2]], vec![vec![0x68, 3]], 4), 320, 240),
        1 => SampleEntry::prores(FourCc(*b"apcn"), 1920, 1080),
        2 => SampleEntry::aac(vec![0x11, 0x90], 2, 48000),
        _ => SampleEntry::jpeg(64, 64),
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn progressive_roundtrip(
        tracks in prop::collection::vec((0u8..4, prop::collection::vec(sample_strategy(), 0..40)), 1..4),
        order in prop::collection::vec(0usize..4, 0..200),
        mov in any::<bool>(),
        fast in any::<bool>(),
        with_pcm in any::<bool>(),
        start in prop::option::of(0i64..500),
    ) {
        let brand = if mov { Brand::Mov } else { Brand::Mp4 };
        let mut w = Mp4Writer::new(Cursor::new(Vec::new()), WriterOptions::new(brand)).unwrap();
        for (k, (kind, _)) in tracks.iter().enumerate() {
            let mut cfg = TrackConfig::new(entry(*kind), 1000 + k as u32 * 11);
            cfg.media_start = start;
            w.add_track(cfg).unwrap();
        }
        let pcm_track = if with_pcm {
            let p = PcmConfig { bits: 24, float: false, big_endian: false, signed: true, channels: 2, sample_rate: 48000.0 };
            Some(w.add_track(TrackConfig::new(SampleEntry::pcm(p), 48000)).unwrap())
        } else { None };
        // Interleave: follow `order`, then flush the rest.
        let mut next = vec![0usize; tracks.len()];
        let mut pcm_chunks = Vec::new();
        let emit = |w: &mut Mp4Writer<Cursor<Vec<u8>>>, t: usize, next: &mut Vec<usize>| {
            let i = next[t];
            let s = &tracks[t].1[i];
            let d = payload(t, i, s.size);
            w.write_sample(t, WriteSample { data: &d, duration: s.duration, composition_offset: s.cto, is_sync: s.sync }).unwrap();
            next[t] += 1;
        };
        for (step, &o) in order.iter().enumerate() {
            if let Some(p) = pcm_track && step % 5 == 0 {
                let d = payload(9, step, 6 * (1 + step % 7));
                w.write_sample(p, WriteSample { data: &d, duration: 0, composition_offset: 0, is_sync: true }).unwrap();
                pcm_chunks.push(d);
            }
            let t = o % tracks.len();
            if next[t] < tracks[t].1.len() {
                emit(&mut w, t, &mut next);
            }
        }
        for t in 0..tracks.len() {
            while next[t] < tracks[t].1.len() {
                emit(&mut w, t, &mut next);
            }
        }
        let out = if fast { w.finish_faststart() } else { w.finish() }.unwrap().into_inner();
        let f = open(out.as_slice()).unwrap();
        prop_assert_eq!(f.is_quicktime, mov);
        prop_assert_eq!(f.tracks.len(), tracks.len() + pcm_track.is_some() as usize);
        for (k, (kind, samples)) in tracks.iter().enumerate() {
            let t = &f.tracks[k];
            prop_assert_eq!(t.codec(), Some(&entry(*kind).codec));
            prop_assert_eq!(t.samples.len(), samples.len());
            let mut dts = 0i64;
            for (i, (s, r)) in samples.iter().zip(&t.samples).enumerate() {
                prop_assert_eq!(r.size as usize, s.size);
                prop_assert_eq!(r.duration, s.duration);
                prop_assert_eq!(r.dts, dts);
                prop_assert_eq!(r.pts, dts + s.cto as i64);
                prop_assert_eq!(r.is_sync, s.sync);
                prop_assert_eq!(f.read_sample(out.as_slice(), k, i).unwrap(), payload(k, i, s.size));
                dts += s.duration as i64;
            }
            prop_assert_eq!(t.duration, dts as u64);
            match start {
                Some(st) if !samples.is_empty() || st == 0 => prop_assert_eq!(t.edit_offset, -st),
                _ => {}
            }
        }
        if let Some(p) = pcm_track {
            let t = &f.tracks[p];
            let got: Vec<u8> = (0..t.samples.len()).flat_map(|i| f.read_sample(out.as_slice(), p, i).unwrap()).collect();
            prop_assert_eq!(got, pcm_chunks.concat());
            let frames: u64 = t.samples.iter().map(|s| s.duration as u64).sum();
            prop_assert_eq!(frames, pcm_chunks.iter().map(|c| c.len() as u64 / 6).sum::<u64>());
        }
    }

    #[test]
    fn fragmented_roundtrip(
        samples in prop::collection::vec(sample_strategy(), 1..60),
        cuts in prop::collection::vec(any::<bool>(), 60),
    ) {
        let mut w = FragmentedWriter::new(Vec::new(), WriterOptions::new(Brand::Mp4));
        let v = w.add_track(TrackConfig::new(entry(0), 90000)).unwrap();
        let a = w.add_track(TrackConfig::new(entry(2), 48000)).unwrap();
        for (i, s) in samples.iter().enumerate() {
            w.write_sample(v, WriteSample { data: &payload(0, i, s.size), duration: s.duration, composition_offset: s.cto, is_sync: s.sync }).unwrap();
            w.write_sample(a, WriteSample { data: &payload(1, i, s.size / 2), duration: 1024, composition_offset: 0, is_sync: true }).unwrap();
            if cuts[i] { w.flush_fragment().unwrap(); }
        }
        let out = w.finish().unwrap();
        let f = open(out.as_slice()).unwrap();
        prop_assert!(f.fragmented);
        let mut dts = 0i64;
        for (i, s) in samples.iter().enumerate() {
            let r = f.tracks[0].samples[i];
            prop_assert_eq!((r.size as usize, r.dts, r.pts, r.is_sync), (s.size, dts, dts + s.cto as i64, s.sync));
            prop_assert_eq!(f.read_sample(out.as_slice(), 0, i).unwrap(), payload(0, i, s.size));
            prop_assert_eq!(f.read_sample(out.as_slice(), 1, i).unwrap(), payload(1, i, s.size / 2));
            prop_assert_eq!(f.tracks[1].samples[i].dts, 1024 * i as i64);
            dts += s.duration as i64;
        }
    }
}

#[test]
fn sample_lookup() {
    let mut w = Mp4Writer::new(Cursor::new(Vec::new()), WriterOptions::new(Brand::Mp4)).unwrap();
    let t = w.add_track(TrackConfig::new(entry(0), 25)).unwrap();
    // I P B B pattern: decode order I0 P3 B1 B2 | I4 P7 B5 B6
    let cto = [1, 3, 0, 0, 1, 3, 0, 0];
    for (i, c) in cto.iter().enumerate() {
        w.write_sample(t, WriteSample { data: &[i as u8], duration: 1, composition_offset: *c, is_sync: i % 4 == 0 }).unwrap();
    }
    let out = w.finish().unwrap().into_inner();
    let f = open(out.as_slice()).unwrap();
    let tr = &f.tracks[0];
    // pts: 1,4,2,3,5,8,6,7
    assert_eq!(tr.sample_at_pts(0), Some(0));
    assert_eq!(tr.sample_at_pts(2), Some(2));
    assert_eq!(tr.sample_at_pts(4), Some(1));
    assert_eq!(tr.sample_at_pts(7), Some(7));
    assert_eq!(tr.sample_at_pts(100), Some(5));
    assert_eq!(tr.sync_sample_before(3), 0);
    assert_eq!(tr.sync_sample_before(4), 4);
    assert_eq!(tr.sync_sample_before(7), 4);
    assert_eq!(tr.sync_samples(), &[0, 4]);
}

#[test]
fn large_offsets_use_co64_and_largesize_mdat() {
    // Files > 4 GiB are impractical in tests, so patch a small file into the same layout the
    // writer produces for them: co64 chunk offsets and a 16-byte large-size mdat header.
    let mut moov = Vec::new();
    let mut w = Mp4Writer::new(Cursor::new(Vec::new()), WriterOptions::new(Brand::Mp4)).unwrap();
    let t = w.add_track(TrackConfig::new(entry(3), 30)).unwrap();
    w.write_sample(t, WriteSample { data: b"abc", duration: 1, composition_offset: 0, is_sync: true }).unwrap();
    let out = w.finish().unwrap().into_inner();
    // Replace stco with co64 (same entry count, 64-bit offsets) and rebuild.
    let f = open(out.as_slice()).unwrap();
    let off = f.tracks[0].samples[0].offset;
    let stco = out.windows(4).position(|w| w == b"stco").unwrap() - 4;
    let moov_at = out.windows(4).position(|w| w == b"moov").unwrap() - 4;
    moov.extend_from_slice(&out[moov_at..stco]);
    moov.extend_from_slice(&24u32.to_be_bytes());
    moov.extend_from_slice(b"co64");
    moov.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0, 1]);
    moov.extend_from_slice(&off.to_be_bytes());
    // Fix up sizes of moov/trak/mdia/minf/stbl (+4 bytes each).
    for name in [b"moov", b"trak", b"mdia", b"minf", b"stbl"] {
        let p = moov.windows(4).position(|w| w == name).unwrap() - 4;
        let s = u32::from_be_bytes(moov[p..p + 4].try_into().unwrap()) + 4;
        moov[p..p + 4].copy_from_slice(&s.to_be_bytes());
    }
    let mut file = out[..moov_at].to_vec();
    file.extend_from_slice(&moov);
    // ftyp is 32 bytes for MP4; then `free` (8) + `mdat` (8) → one large-size mdat header.
    let ftyp_len = u32::from_be_bytes(file[0..4].try_into().unwrap()) as usize;
    assert_eq!(&file[ftyp_len + 4..ftyp_len + 8], b"free");
    let mdat_len = (moov_at - ftyp_len) as u64;
    file[ftyp_len..ftyp_len + 4].copy_from_slice(&1u32.to_be_bytes());
    file[ftyp_len + 4..ftyp_len + 8].copy_from_slice(b"mdat");
    file[ftyp_len + 8..ftyp_len + 16].copy_from_slice(&mdat_len.to_be_bytes());
    let g = open(file.as_slice()).unwrap();
    assert_eq!(g.read_sample(file.as_slice(), 0, 0).unwrap(), b"abc");
    // size == 0 ("extends to end of file") on a trailing box.
    let mut z = file.clone();
    z.extend_from_slice(&[0, 0, 0, 0, b'f', b'r', b'e', b'e', 1, 2, 3]);
    assert!(open(z.as_slice()).is_ok());
}

/// Found by `progressive_roundtrip`: only zero-byte samples must not be written as uniform
/// `stsz` size 0, which readers take to mean "a size table follows".
#[test]
fn all_empty_samples_roundtrip() {
    for n in [1usize, 3] {
        let mut w = Mp4Writer::new(Cursor::new(Vec::new()), WriterOptions::new(Brand::Mp4)).unwrap();
        w.add_track(TrackConfig::new(entry(0), 1000)).unwrap();
        for _ in 0..n {
            w.write_sample(0, WriteSample { data: &[], duration: 1, composition_offset: 0, is_sync: false }).unwrap();
        }
        let out = w.finish().unwrap().into_inner();
        let f = open(out.as_slice()).unwrap();
        assert_eq!(f.tracks[0].samples.len(), n);
        assert!(f.tracks[0].samples.iter().all(|s| s.size == 0));
    }
}

#[test]
fn chapters_roundtrip_in_every_writer() {
    let chapters = vec![
        Chapter { start_100ns: 0, title: "Bevezető".into() },
        Chapter { start_100ns: 12_345_678, title: String::new() },
        Chapter { start_100ns: u64::MAX, title: "end".into() },
    ];
    for brand in [Brand::Mp4, Brand::Mov] {
        for fast in [false, true] {
            let mut opts = WriterOptions::new(brand);
            opts.chapters = chapters.clone();
            let mut w = Mp4Writer::new(Cursor::new(Vec::new()), opts).unwrap();
            w.add_track(TrackConfig::new(entry(0), 1000)).unwrap();
            w.write_sample(0, WriteSample { data: &[1, 2, 3], duration: 40, composition_offset: 0, is_sync: true }).unwrap();
            let out = if fast { w.finish_faststart() } else { w.finish() }.unwrap().into_inner();
            assert_eq!(open(out.as_slice()).unwrap().metadata.chapters, chapters, "{brand:?} faststart={fast}");
        }
    }
    let mut opts = WriterOptions::new(Brand::Mp4);
    opts.chapters = chapters.clone();
    let mut w = FragmentedWriter::new(Vec::new(), opts);
    w.add_track(TrackConfig::new(entry(0), 1000)).unwrap();
    w.write_sample(0, WriteSample { data: &[1, 2, 3], duration: 40, composition_offset: 0, is_sync: true }).unwrap();
    let out = w.finish().unwrap();
    assert_eq!(open(out.as_slice()).unwrap().metadata.chapters, chapters);
}

/// The QuickTime chapter track (`text` + `tref/chap`) alone, read back without `chpl`.
#[test]
fn chapter_track_roundtrip() {
    let chapters = vec![
        Chapter { start_100ns: 30_000_000, title: "beyond the end".into() },
        Chapter { start_100ns: 12_000_000, title: "Kettő".into() },
        Chapter { start_100ns: 5_000_000, title: "Egy".into() },
        Chapter { start_100ns: 12_005_000, title: "same millisecond".into() },
    ];
    let want = vec![Chapter { start_100ns: 5_000_000, title: "Egy".into() }, Chapter { start_100ns: 12_000_000, title: "Kettő".into() }];
    for brand in [Brand::Mp4, Brand::Mov] {
        for fast in [false, true] {
            let mut w = Mp4Writer::new(Cursor::new(Vec::new()), WriterOptions::new(brand)).unwrap();
            let v = w.add_track(TrackConfig::new(entry(0), 1000)).unwrap();
            assert!(matches!(w.add_chapter_track(5, &chapters), Err(Error::NoSuchTrack(5))));
            assert!(w.add_chapter_track(v, &[]).is_err());
            let c = w.add_chapter_track(v, &chapters).unwrap();
            assert!(w.add_chapter_track(v, &chapters).is_err(), "one chapter track");
            assert!(w.add_chapter_track(c, &chapters).is_err());
            assert!(w.write_sample(c, WriteSample { data: &[0], duration: 1, composition_offset: 0, is_sync: true }).is_err());
            for _ in 0..50 {
                w.write_sample(v, WriteSample { data: &[1, 2, 3], duration: 40, composition_offset: 0, is_sync: true }).unwrap();
            }
            let out = if fast { w.finish_faststart() } else { w.finish() }.unwrap().into_inner();
            let f = open(out.as_slice()).unwrap();
            assert_eq!(f.metadata.chapters, want, "{brand:?} faststart={fast}");
            let t = &f.tracks[c];
            assert_eq!((t.kind, t.handler, t.enabled), (TrackKind::Other, FourCc(*b"text"), false));
            assert_eq!(f.tracks[v].references, vec![(FourCc(*b"chap"), vec![t.id])]);
            // the chapters end with the video (2 s), not later
            assert_eq!(f.duration, 2000, "{brand:?}");
        }
    }
    // a chapter at 0 needs no edit list; both chapter lists together read as one
    let mut opts = WriterOptions::new(Brand::Mp4);
    let both = vec![Chapter { start_100ns: 0, title: "A".into() }, Chapter { start_100ns: 10_000_000, title: "B".into() }];
    opts.chapters = both.clone();
    let mut w = Mp4Writer::new(Cursor::new(Vec::new()), opts).unwrap();
    w.add_track(TrackConfig::new(entry(2), 48_000)).unwrap();
    let c = w.add_chapter_track(0, &both).unwrap();
    w.write_sample(0, WriteSample { data: &[1], duration: 96_000, composition_offset: 0, is_sync: true }).unwrap();
    let f = open(w.finish().unwrap().into_inner().as_slice()).unwrap();
    assert_eq!(f.metadata.chapters, both);
    assert!(f.tracks[c].edits.is_empty());
    assert_eq!(f.tracks[c].samples.iter().map(|s| s.duration).collect::<Vec<_>>(), [1000, 1000]);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    /// Any bytes in a `chpl` payload: no panic, and never more chapters than the count byte says.
    #[test]
    fn chpl_payload_never_panics(payload in proptest::collection::vec(any::<u8>(), 0..600)) {
        let mut w = Mp4Writer::new(Cursor::new(Vec::new()), WriterOptions::new(Brand::Mp4)).unwrap();
        w.add_track(TrackConfig::new(entry(0), 1000)).unwrap();
        w.write_sample(0, WriteSample { data: &[0], duration: 1, composition_offset: 0, is_sync: true }).unwrap();
        let mut out = w.finish().unwrap().into_inner();
        // Append a moov-level udta/chpl with the arbitrary payload to the trailing moov.
        let chpl_len = 8 + payload.len();
        let udta_len = 8 + chpl_len;
        let moov = out.windows(4).rposition(|x| x == b"moov").unwrap() - 4;
        let moov_len = u32::from_be_bytes(out[moov..moov + 4].try_into().unwrap()) as usize + udta_len;
        out[moov..moov + 4].copy_from_slice(&(moov_len as u32).to_be_bytes());
        out.extend_from_slice(&(udta_len as u32).to_be_bytes());
        out.extend_from_slice(b"udta");
        out.extend_from_slice(&(chpl_len as u32).to_be_bytes());
        out.extend_from_slice(b"chpl");
        out.extend_from_slice(&payload);
        let f = open(out.as_slice()).unwrap();
        let count = usize::from(payload.get(if payload.first().copied().unwrap_or(0) >= 1 { 8 } else { 4 }).copied().unwrap_or(0));
        prop_assert!(f.metadata.chapters.len() <= count);
    }
}

/// K14 of CFA4-LOSSLESS-MEDIA-TOOLS-001: the chapters of a finished file are replaced, nothing else moves.
#[test]
fn replace_chapters_changes_only_the_chpl_box() {
    let build = |chapters: Vec<Chapter>, fast: bool| {
        let mut opts = WriterOptions::new(Brand::Mp4);
        opts.metadata = vec![("©nam".into(), "Title".into())];
        opts.chapters = chapters;
        let mut w = Mp4Writer::new(Cursor::new(Vec::new()), opts).unwrap();
        w.add_track(TrackConfig::new(entry(0), 1000)).unwrap();
        for i in 0..3u8 {
            w.write_sample(0, WriteSample { data: &[i, 1, 2, 3], duration: 40, composition_offset: 0, is_sync: i == 0 }).unwrap();
        }
        if fast { w.finish_faststart() } else { w.finish() }.unwrap().into_inner()
    };
    let old = vec![Chapter { start_100ns: 0, title: "old".into() }];
    let new = vec![Chapter { start_100ns: 0, title: "Első".into() }, Chapter { start_100ns: 10_000_000, title: "Második".into() }];
    let file = build(old, false);
    let changed = replace_chapters(&file, &new).unwrap();
    let a = open(file.as_slice()).unwrap();
    let b = open(changed.as_slice()).unwrap();
    assert_eq!(b.metadata.chapters, new);
    // the title tag and every sample are untouched
    assert_eq!(b.metadata.get("©nam"), a.metadata.get("©nam"));
    assert_eq!(b.tracks[0].samples.len(), 3);
    for i in 0..3 {
        assert_eq!(b.read_sample(&changed.as_slice(), 0, i).unwrap(), a.read_sample(&file.as_slice(), 0, i).unwrap());
    }
    // the bytes before moov are the same file
    let mdat_end = file.windows(4).position(|w| w == b"moov").unwrap() - 4;
    assert_eq!(&changed[..mdat_end], &file[..mdat_end]);
    // none: the chapters go, the title stays
    let none = replace_chapters(&changed, &[]).unwrap();
    let c = open(none.as_slice()).unwrap();
    assert!(c.metadata.chapters.is_empty());
    assert_eq!(c.metadata.get("©nam"), a.metadata.get("©nam"));
    // a file without a udta gets one; a faststart file (moov first) is refused; garbage is an error
    let plain = {
        let mut w = Mp4Writer::new(Cursor::new(Vec::new()), WriterOptions::new(Brand::Mp4)).unwrap();
        w.add_track(TrackConfig::new(entry(0), 1000)).unwrap();
        w.write_sample(0, WriteSample { data: &[9], duration: 40, composition_offset: 0, is_sync: true }).unwrap();
        w.finish().unwrap().into_inner()
    };
    assert_eq!(open(replace_chapters(&plain, &new).unwrap().as_slice()).unwrap().metadata.chapters, new);
    assert!(replace_chapters(&build(vec![], true), &new).is_err());
    assert!(replace_chapters(b"not a file", &new).is_err());
    assert!(replace_chapters(&[], &new).is_err());
}

/// K1 of CFA4-LOSSLESS-MEDIA-TOOLS-001: files joined end to end keep every payload, duration,
/// composition offset and sync flag, and what each part presented.
#[test]
fn concat_keeps_every_sample_and_what_each_part_presents() {
    // a video track with B-frame style offsets and a start offset, an AAC track with a lead-in edit
    let part = |seed: u8, frames: usize, movie: u32| {
        let mut opts = WriterOptions::new(Brand::Mp4);
        opts.movie_timescale = movie;
        let mut w = Mp4Writer::new(Cursor::new(Vec::new()), opts).unwrap();
        let mut v = TrackConfig::new(entry(0), 25);
        v.media_start = Some(2);
        let v = w.add_track(v).unwrap();
        let mut a = TrackConfig::new(entry(2), 48000);
        a.edits = vec![
            Edit { segment_duration: u64::from(movie) / 10, media_time: -1, media_rate: 0x10000 },
            Edit { segment_duration: u64::from(movie) * frames as u64 / 25, media_time: 1024, media_rate: 0x10000 },
        ];
        let a = w.add_track(a).unwrap();
        for i in 0..frames {
            let cto = [2, 4, 0, 0][i % 4];
            w.write_sample(v, WriteSample { data: &[seed, i as u8, 7, 7, 7], duration: 1, composition_offset: cto, is_sync: i % 4 == 0 }).unwrap();
            w.write_sample(a, WriteSample { data: &[seed, 100 + i as u8, 9], duration: 1920, composition_offset: 0, is_sync: true }).unwrap();
        }
        w.finish().unwrap().into_inner()
    };
    // part 2 was written with another movie timescale (a file from another tool)
    let (p1, p2) = (part(1, 8, 1000), part(2, 12, 600));
    let joined = concat(&[p1.as_slice(), p2.as_slice()], Brand::Mp4).unwrap();
    let (f1, f2, fj) = (open(p1.as_slice()).unwrap(), open(p2.as_slice()).unwrap(), open(joined.as_slice()).unwrap());
    assert_eq!(fj.tracks.len(), 2);
    for t in 0..2 {
        let (a, b, j) = (&f1.tracks[t], &f2.tracks[t], &fj.tracks[t]);
        assert_eq!(j.samples.len(), a.samples.len() + b.samples.len());
        let want: Vec<(Vec<u8>, u32, i64, bool)> = [(&f1, p1.as_slice(), a), (&f2, p2.as_slice(), b)]
            .iter()
            .flat_map(|(f, bytes, tr)| {
                (0..tr.samples.len())
                    .map(move |i| (f.read_sample(*bytes, t, i).unwrap(), tr.samples[i].duration, tr.samples[i].pts - tr.samples[i].dts, tr.samples[i].is_sync))
            })
            .collect();
        let got: Vec<(Vec<u8>, u32, i64, bool)> = (0..j.samples.len())
            .map(|i| (fj.read_sample(joined.as_slice(), t, i).unwrap(), j.samples[i].duration, j.samples[i].pts - j.samples[i].dts, j.samples[i].is_sync))
            .collect();
        assert_eq!(got, want, "track {t}");
        // decode time runs on without a gap
        for w in j.samples.windows(2) {
            assert_eq!(w[1].dts, w[0].dts + i64::from(w[0].duration));
        }
    }
    // the presented time of the joined file is the sum of the parts' (movie timescale 1000 or the larger)
    let movie = fj.timescale.max(1) as f64;
    let presented = |f: &Mp4File, t: usize| f.tracks[t].edits.iter().map(|e| e.segment_duration as f64 / f.timescale as f64).sum::<f64>();
    for t in 0..2 {
        let expect = presented(&f1, t) + presented(&f2, t);
        assert!((presented(&fj, t) - expect).abs() < 2.0 / movie, "track {t}: {} vs {expect}", presented(&fj, t));
        // the second part's first sample still starts where its own edit says: after the first part's media
        let shifted = fj.tracks[t].edits.iter().filter(|e| e.media_time >= 0).count();
        let own = |f: &Mp4File| f.tracks[t].edits.iter().filter(|e| e.media_time >= 0).count();
        assert_eq!(shifted, own(&f1) + own(&f2));
        // the second part's edit starts after all of the first part's media
        let media_len: i64 = f1.tracks[t].samples.iter().map(|s| i64::from(s.duration)).sum();
        assert!(fj.tracks[t].edits.iter().any(|e| e.media_time >= media_len));
    }
    // one part is the same file with its edits kept
    let single = open(concat(&[p1.as_slice()], Brand::Mp4).unwrap().as_slice()).unwrap();
    assert_eq!(single.tracks[0].samples.len(), f1.tracks[0].samples.len());
    // other tracks, other codec, no parts, garbage: refused
    let other = {
        let mut w = Mp4Writer::new(Cursor::new(Vec::new()), WriterOptions::new(Brand::Mp4)).unwrap();
        let v = w.add_track(TrackConfig::new(entry(0), 25)).unwrap();
        w.write_sample(v, WriteSample { data: &[1], duration: 1, composition_offset: 0, is_sync: true }).unwrap();
        w.finish().unwrap().into_inner()
    };
    assert!(concat(&[p1.as_slice(), other.as_slice()], Brand::Mp4).is_err());
    assert!(concat(&[], Brand::Mp4).is_err());
    assert!(concat(&[b"junk".as_slice()], Brand::Mp4).is_err());
}
