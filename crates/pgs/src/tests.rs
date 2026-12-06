use super::*;

fn seg(pts: u32, kind: u8, payload: &[u8]) -> Vec<u8> {
    let mut v = b"PG".to_vec();
    v.extend_from_slice(&pts.to_be_bytes());
    v.extend_from_slice(&0u32.to_be_bytes());
    v.push(kind);
    v.extend_from_slice(&(payload.len() as u16).to_be_bytes());
    v.extend_from_slice(payload);
    v
}

fn pcs(state: u8, objects: &[(u16, u8, u16, u16, Option<[u16; 4]>)]) -> Vec<u8> {
    let mut p = vec![];
    p.extend_from_slice(&1920u16.to_be_bytes());
    p.extend_from_slice(&1080u16.to_be_bytes());
    p.extend_from_slice(&[0x10, 0, 1, state, 0, 0, objects.len() as u8]);
    for (id, flags, x, y, crop) in objects {
        p.extend_from_slice(&id.to_be_bytes());
        p.push(0);
        p.push(*flags);
        p.extend_from_slice(&x.to_be_bytes());
        p.extend_from_slice(&y.to_be_bytes());
        if let Some(c) = crop {
            for v in c {
                p.extend_from_slice(&v.to_be_bytes());
            }
        }
    }
    p
}

/// 4x2 object: row0 = [1,1,2,0], row1 = [0,0,0,0].
fn ods(id: u16, single: bool) -> Vec<Vec<u8>> {
    // row0 = 1 1 2 then a short run of one colour-0 pixel, EOL; row1 = 4 zeros (short form), EOL
    let rle: Vec<u8> = vec![0x01, 0x01, 0x02, 0x00, 0x01, 0x00, 0x00, 0x00, 0x04, 0x00, 0x00];
    let mut head = id.to_be_bytes().to_vec();
    head.push(0);
    if single {
        head.push(0xC0);
        let total = rle.len() + 4;
        head.extend_from_slice(&[(total >> 16) as u8, (total >> 8) as u8, total as u8, 0, 4, 0, 2]);
        head.extend_from_slice(&rle);
        vec![head]
    } else {
        let (a, b) = rle.split_at(5);
        let mut first = head.clone();
        first.push(0x80);
        let total = rle.len() + 4;
        first.extend_from_slice(&[(total >> 16) as u8, (total >> 8) as u8, total as u8, 0, 4, 0, 2]);
        first.extend_from_slice(a);
        let mut second = head;
        second.push(0x40);
        second.extend_from_slice(b);
        vec![first, second]
    }
}

fn pds() -> Vec<u8> {
    vec![0, 0, 1, 235, 128, 128, 255, 2, 16, 240, 128, 128]
}

fn stream(split: bool, objects: &[(u16, u8, u16, u16, Option<[u16; 4]>)]) -> Vec<u8> {
    let mut s = seg(9000, SEG_PCS, &pcs(0x80, objects));
    s.extend(seg(9000, SEG_WDS, &[1, 0, 0, 10, 0, 20, 0, 4, 0, 2]));
    s.extend(seg(9000, SEG_PDS, &pds()));
    for o in ods(1, !split) {
        s.extend(seg(9000, SEG_ODS, &o));
    }
    s.extend(seg(9000, SEG_END, &[]));
    s.extend(seg(18000, SEG_PCS, &pcs(0, &[])));
    s.extend(seg(18000, SEG_END, &[]));
    s
}

#[test]
fn rle_forms() {
    // long colour-0 run, short coloured run, long coloured run, EOL
    let d = [0x00, 0x42, 0x03, 0x00, 0x82, 7, 0x00, 0xC0, 0x02, 9, 0x00, 0x00];
    let o = decode_rle(&d, 1000, 1).unwrap();
    assert!(o[..0x203].iter().all(|&v| v == 0));
    assert_eq!(&o[0x203..0x205], &[7, 7]);
    assert_eq!(&o[0x205..0x205 + 2], &[9, 9]);
    assert_eq!(decode_rle(&[], 4, 4), Err(Error::BadRle));
}

#[test]
fn display_set_and_clear() {
    let ev = Decoder::new().feed_sup(&stream(false, &[(1, 0, 100, 200, None)]));
    assert_eq!(ev.len(), 2);
    let Event::Show(s) = &ev[0] else { panic!() };
    assert_eq!((s.pts_90khz, s.screen_width, s.state), (9000, 1920, CompositionState::EpochStart));
    let b = &s.bitmaps[0];
    assert_eq!((b.x, b.y, b.width, b.height), (100, 200, 4, 2));
    assert_eq!(b.rgba.len(), 32);
    assert_eq!(&b.rgba[..4], &[255, 255, 255, 255]); // Y=235 neutral
    assert_eq!(b.rgba[7], 255);
    assert_eq!(b.rgba[12 + 3], 0); // index 0 transparent
    assert_eq!(ev[1], Event::Clear { pts_90khz: 18000 });
    let c = cues(&ev);
    assert_eq!((c[0].start_90khz, c[0].end_90khz), (9000, Some(18000)));
    assert_eq!(pts_to_ticks(90_000), 254_016_000_000);
}

#[test]
fn split_ods_equals_single() {
    let a = Decoder::new().feed_sup(&stream(false, &[(1, 0, 0, 0, None)]));
    let b = Decoder::new().feed_sup(&stream(true, &[(1, 0, 0, 0, None)]));
    assert_eq!(a, b);
}

#[test]
fn crop_and_forced() {
    let ev = Decoder::new().feed_sup(&stream(false, &[(1, 0xC0, 10, 20, Some([1, 0, 2, 1]))]));
    let Event::Show(s) = &ev[0] else { panic!() };
    let b = &s.bitmaps[0];
    assert!(b.forced);
    assert_eq!((b.x, b.y, b.width, b.height), (11, 20, 2, 1));
}

#[test]
fn matroska_block() {
    let mut d = Decoder::new();
    let mut block = vec![SEG_PCS];
    let p = pcs(0x80, &[(1, 0, 0, 0, None)]);
    block.extend_from_slice(&(p.len() as u16).to_be_bytes());
    block.extend(p);
    for (k, pl) in [(SEG_PDS, pds()), (SEG_ODS, ods(1, true).remove(0)), (SEG_END, vec![])] {
        block.push(k);
        block.extend_from_slice(&(pl.len() as u16).to_be_bytes());
        block.extend(pl);
    }
    let ev = d.feed_block(500, &block);
    assert!(matches!(&ev[..], [Event::Show(s)] if s.pts_90khz == 500));
}

#[test]
fn hostile_input_does_not_panic() {
    let good = stream(true, &[(1, 0xC0, 10, 20, Some([1, 0, 2, 1]))]);
    for cut in 0..good.len() {
        let mut d = Decoder::new();
        d.feed_sup(&good[..cut]);
        let mut bad = good.clone();
        let i = cut % bad.len();
        bad[i] ^= 0xFF;
        Decoder::new().feed_sup(&bad);
        Decoder::new().feed_block(0, &bad[..cut]);
    }
    // huge object size is refused
    let mut d = Decoder::new();
    let mut o = vec![0, 1, 0, 0xC0, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 1, 2];
    assert!(d.push_segment(0, SEG_ODS, &o).is_none());
    o[3] = 0x80;
    d.push_segment(0, SEG_ODS, &o);
    assert!(d.damaged_segments() >= 1);
}
