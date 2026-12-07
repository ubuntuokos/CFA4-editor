use super::*;

/// Run-length code the rows `first, first + 2, …` (the form `cfa4-dvd` and DVD authoring tools write).
fn field(bitmap: &[u8], w: usize, h: usize, first: usize) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    let mut half = false;
    let push = |out: &mut Vec<u8>, half: &mut bool, n: u8| {
        if *half {
            if let Some(l) = out.last_mut() {
                *l |= n & 15;
            }
        } else {
            out.push((n & 15) << 4);
        }
        *half = !*half;
    };
    for y in (first..h).step_by(2) {
        let row = &bitmap[y * w..(y + 1) * w];
        let mut x = 0;
        while x < w {
            let c = row[x];
            let mut n = 1;
            while x + n < w && row[x + n] == c {
                n += 1;
            }
            x += n;
            if x >= w {
                for k in [0, 0, 0, c] {
                    push(&mut out, &mut half, k);
                }
            } else {
                let mut left = n;
                while left > 0 {
                    let take = left.min(255);
                    let code = (take as u32) << 2 | u32::from(c);
                    let nibbles = match take {
                        1..=3 => 1,
                        4..=15 => 2,
                        16..=63 => 3,
                        _ => 4,
                    };
                    for k in (0..nibbles).rev() {
                        push(&mut out, &mut half, (code >> (4 * k)) as u8);
                    }
                    left -= take;
                }
            }
        }
        half = false;
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn unit(bitmap: &[u8], w: usize, h: usize, x: usize, y: usize, colors: [u8; 4], alpha: [u8; 4], start: u16, stop: Option<u16>) -> Vec<u8> {
    let top = field(bitmap, w, h, 0);
    let bottom = field(bitmap, w, h, 1);
    let cmd_at = 4 + top.len() + bottom.len();
    let mut c = Vec::new();
    // first sequence at `start`
    c.extend(start.to_be_bytes());
    let next_at = cmd_at + 4 + 1 + 3 + 3 + 7 + 5 + 1;
    c.extend(if stop.is_some() { (next_at as u16).to_be_bytes() } else { (cmd_at as u16).to_be_bytes() });
    c.push(0x01);
    c.extend([0x03, colors[3] << 4 | colors[2], colors[1] << 4 | colors[0]]);
    c.extend([0x04, alpha[3] << 4 | alpha[2], alpha[1] << 4 | alpha[0]]);
    let (x2, y2) = (x + w - 1, y + h - 1);
    c.extend([0x05, (x >> 4) as u8, ((x & 15) << 4 | x2 >> 8) as u8, x2 as u8, (y >> 4) as u8, ((y & 15) << 4 | y2 >> 8) as u8, y2 as u8]);
    c.push(0x06);
    c.extend(4u16.to_be_bytes());
    c.extend(((4 + top.len()) as u16).to_be_bytes());
    c.push(0xFF);
    if let Some(stop) = stop {
        assert_eq!(cmd_at + c.len(), next_at);
        c.extend(stop.to_be_bytes());
        c.extend((next_at as u16).to_be_bytes());
        c.extend([0x02, 0xFF]);
    }
    let total = cmd_at + c.len();
    let mut out = Vec::new();
    out.extend((total as u16).to_be_bytes());
    out.extend((cmd_at as u16).to_be_bytes());
    out.extend(&top);
    out.extend(&bottom);
    out.extend(&c);
    out
}

#[test]
fn units_round_trip_with_every_run_length() {
    let lens = [1usize, 3, 4, 15, 16, 63, 64, 255, 300];
    let w: usize = lens.iter().sum::<usize>() + 4;
    let mut row = Vec::new();
    for (i, l) in lens.iter().enumerate() {
        row.extend(std::iter::repeat_n((i % 3) as u8 + 1, *l));
    }
    row.extend([0, 3, 0, 3]);
    let bitmap: Vec<u8> = row.iter().chain(row.iter().rev()).chain(row.iter()).copied().collect();
    let u = unit(&bitmap, w, 3, 100, 400, [4, 5, 6, 7], [0, 15, 8, 15], 5, None);
    let p = decode_spu(&u).expect("decode");
    assert_eq!((p.x, p.y, p.w, p.h), (100, 400, w as u32, 3));
    assert_eq!(p.bitmap, bitmap);
    assert_eq!(p.colors, [4, 5, 6, 7]);
    assert_eq!(p.alpha, [0, 15, 8, 15]);
    assert_eq!(p.start_ms, (5u64 << 10) as u32 / 90);
    assert_eq!(p.end_ms, None);
    assert!(!p.forced);
}

#[test]
fn stop_time_and_rgba() {
    let bitmap = [0, 1, 2, 3, 3, 2, 1, 0];
    let u = unit(&bitmap, 4, 2, 0, 0, [0, 1, 2, 3], [0, 15, 7, 15], 0, Some(200));
    let p = decode_spu(&u).expect("decode");
    assert_eq!(p.end_ms, Some((200u64 << 10) as u32 / 90));
    let mut pal = [0u32; 16];
    pal[1] = 0x112233;
    pal[2] = 0xAABBCC;
    let rgba = p.to_rgba(&pal);
    assert_eq!(&rgba[0..4], &[0, 0, 0, 0]);
    assert_eq!(&rgba[4..8], &[0x11, 0x22, 0x33, 255]);
    assert_eq!(&rgba[8..12], &[0xAA, 0xBB, 0xCC, 7 * 17]);
}

#[test]
fn idx_text() {
    let idx = Idx::parse(b"# VobSub index file, v7 (do not modify this line!)\nsize: 720x576\norg: 0, 0\ndelay: 00:00:00:100\npalette: 000000, ffffff, 0000ff, 123456, 000000, 000000, 000000, 000000, 000000, 000000, 000000, 000000, 000000, 000000, 000000, 000000\n\nid: cs, index: 0\ntimestamp: 00:00:12:345, filepos: 000000800\ntimestamp: 00:01:00:000, filepos: 00001f000\nid: en, index: 1\ntimestamp: 01:00:00:001, filepos: 00001ffff\n");
    assert_eq!(idx.size, Some((720, 576)));
    assert_eq!(idx.delay_ms, 100);
    assert!(idx.has_palette);
    assert_eq!(idx.palette[3], 0x123456);
    assert_eq!(idx.streams.len(), 2);
    assert_eq!(idx.streams[0].language, "cs");
    assert_eq!(idx.streams[0].entries, vec![IdxEntry { time_ms: 12_345, filepos: 0x800 }, IdxEntry { time_ms: 60_000, filepos: 0x1f000 }]);
    assert_eq!(idx.streams[1].index, 1);
    assert_eq!(idx.streams[1].entries[0].time_ms, 3_600_001);
    // junk and a missing palette never fail
    let none = Idx::parse(b"\xff\xfe nonsense\nsize: x\ntimestamp: bad\n");
    assert!(!none.has_palette && none.size.is_none() && none.streams.is_empty());
}

fn pes(sub_id: u8, pts: Option<u64>, payload: &[u8]) -> Vec<u8> {
    let mut v = vec![0, 0, 1, 0xBD];
    let mut hdr = Vec::new();
    if let Some(p) = pts {
        hdr.extend([0x21 | ((p >> 29) & 0xE) as u8, (p >> 22) as u8, 1 | ((p >> 14) & 0xFE) as u8, (p >> 7) as u8, 1 | ((p << 1) & 0xFE) as u8]);
    }
    let len = 3 + hdr.len() + 1 + payload.len();
    v.extend((len as u16).to_be_bytes());
    v.extend([0x81, if pts.is_some() { 0x80 } else { 0 }, hdr.len() as u8]);
    v.extend(hdr);
    v.push(sub_id);
    v.extend_from_slice(payload);
    v
}

fn pack() -> Vec<u8> {
    let mut v = vec![0, 0, 1, 0xBA, 0x44, 0, 4, 0, 4, 1, 0x01, 0x89, 0xC3, 0xF8];
    v.extend([0, 0, 1, 0xBE, 0, 2, 0xFF, 0xFF]); // padding stream
    v
}

#[test]
fn sub_file_units_are_reassembled() {
    let bitmap = [1u8, 2, 3, 0, 0, 1, 2, 3];
    let a = unit(&bitmap, 4, 2, 0, 0, [0, 1, 2, 3], [0, 15, 15, 15], 0, None);
    let b = unit(&bitmap, 2, 4, 10, 10, [0, 1, 2, 3], [0, 15, 15, 15], 0, None);
    let mut sub = Vec::new();
    // unit a in two packets, with a different sub-stream's packet in between and padding after
    sub.extend(pack());
    sub.extend(pes(0x20, Some(90_000), &a[..6]));
    sub.extend(pes(0x21, Some(90_000), &b));
    sub.extend(pack());
    sub.extend(pes(0x20, None, &a[6..]));
    sub.extend(pack());
    sub.extend(pes(0x20, Some(180_000), &b));
    sub.extend([0, 0, 1, 0xB9]);
    let units = split_sub(&sub, Some(0));
    assert_eq!(units.len(), 2);
    assert_eq!(units[0].pts, Some(90_000));
    assert_eq!(units[0].data, a);
    assert_eq!(units[1].pts, Some(180_000));
    assert_eq!(units[1].data, b);
    assert_eq!(decode_spu(&units[1].data).expect("decode").bitmap.len(), 8);
    // `None` follows the first stream seen; stream 1 holds one unit
    assert_eq!(split_sub(&sub, None).len(), 2);
    assert_eq!(split_sub(&sub, Some(1)).len(), 1);
}

#[test]
fn bad_units_are_errors_not_panics() {
    assert!(decode_spu(&[]).is_err());
    assert!(decode_spu(&[0, 4, 0, 4]).is_err());
    assert!(decode_spu(&[0xFF, 0xFF, 0, 4]).is_err());
    let mut seed = 0xC0FFEEu32;
    let mut next = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 24) as u8
    };
    let bitmap: Vec<u8> = (0..60).map(|i| (i % 4) as u8).collect();
    let base = unit(&bitmap, 10, 6, 5, 5, [0, 1, 2, 3], [0, 15, 15, 15], 0, Some(50));
    for _ in 0..5000 {
        let mut m = base.clone();
        for _ in 0..3 {
            let at = usize::from(next()) % m.len();
            m[at] = next();
        }
        let cut = usize::from(next()) % (m.len() + 1);
        let _ = decode_spu(&m[..cut]);
        let _ = decode_spu(&m);
        let _ = split_sub(&m, None);
    }
}

#[test]
fn zlib_blocks() {
    let raw = b"a sub-picture unit would be here";
    let z = miniz_oxide::deflate::compress_to_vec_zlib(raw, 6);
    assert_eq!(inflate_block(&z).expect("inflate"), raw);
    assert!(inflate_block(b"not zlib").is_err());
}
