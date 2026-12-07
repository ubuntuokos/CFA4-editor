use super::*;

struct W(Vec<u8>, usize);
impl W {
    fn new() -> Self {
        W(Vec::new(), 0)
    }
    fn bits(&mut self, n: usize, v: u32) {
        for k in (0..n).rev() {
            if self.1.is_multiple_of(8) {
                self.0.push(0);
            }
            let last = self.0.len() - 1;
            self.0[last] |= (((v >> k) & 1) as u8) << (7 - self.1 % 8);
            self.1 += 1;
        }
    }
    fn align(&mut self) {
        self.1 = self.1.div_ceil(8) * 8;
    }
}

fn seg(kind: u8, page: u16, body: &[u8]) -> Vec<u8> {
    let mut v = vec![0x0F, kind];
    v.extend_from_slice(&page.to_be_bytes());
    v.extend_from_slice(&(body.len() as u16).to_be_bytes());
    v.extend_from_slice(body);
    v
}

/// A page with one region (`w x h`, depth code `depth`, CLUT 1) holding object 7 at (x, y).
fn page(version: u8, state: u8, w: u16, h: u16, depth: u8, fill: bool, region_at: (u16, u16), obj_at: (u16, u16)) -> Vec<u8> {
    let mut pc = vec![5, version << 4 | state << 2];
    pc.extend_from_slice(&[3, 0]);
    pc.extend_from_slice(&region_at.0.to_be_bytes());
    pc.extend_from_slice(&region_at.1.to_be_bytes());
    let mut rc = vec![3, version << 4 | u8::from(fill) << 3 | 7];
    rc.extend_from_slice(&w.to_be_bytes());
    rc.extend_from_slice(&h.to_be_bytes());
    rc.extend_from_slice(&[0x20 | depth << 2 | 3, 1, 0x00, 0x00]);
    rc.extend_from_slice(&[0, 7, (obj_at.0 >> 8) as u8, obj_at.0 as u8, (obj_at.1 >> 8) as u8, obj_at.1 as u8]);
    let mut out = vec![0x20, 0x00];
    out.extend(seg(0x10, 1, &pc));
    out.extend(seg(0x11, 1, &rc));
    out
}

fn object(top: &[u8], bottom: &[u8]) -> Vec<u8> {
    let mut b = vec![0, 7, 0x00];
    b.extend_from_slice(&(top.len() as u16).to_be_bytes());
    b.extend_from_slice(&(bottom.len() as u16).to_be_bytes());
    b.extend_from_slice(top);
    b.extend_from_slice(bottom);
    seg(0x13, 1, &b)
}

fn decode_all(d: &mut Decoder, parts: &[Vec<u8>]) -> Option<Subtitle> {
    let mut v: Vec<u8> = Vec::new();
    for p in parts {
        v.extend_from_slice(p);
    }
    v.extend(seg(0x80, 1, &[]));
    v.push(0xFF);
    d.decode(&v).expect("decode")
}

fn indices(s: &Subtitle, clut: &Clut, depth: u8) -> Vec<u32> {
    let table: Vec<u32> = match depth {
        1 => clut.c2.to_vec(),
        2 => clut.c4.to_vec(),
        _ => clut.c8.to_vec(),
    };
    s.rects[0]
        .rgba
        .chunks_exact(4)
        .map(|p| table.iter().position(|&c| c == argb(u32::from(p[3]), u32::from(p[0]), u32::from(p[1]), u32::from(p[2]))).map_or(u32::MAX, |i| i as u32))
        .collect()
}

#[test]
fn two_bit_codes_all_forms() {
    let mut w = W::new();
    w.bits(2, 2); // one pixel, code 2
    w.bits(2, 0);
    w.bits(1, 1);
    w.bits(3, 2); // run of 5
    w.bits(2, 3);
    w.bits(2, 0);
    w.bits(1, 0);
    w.bits(1, 1); // one pixel code 0
    w.bits(2, 0);
    w.bits(1, 0);
    w.bits(1, 0);
    w.bits(2, 1); // two pixels code 0
    w.bits(2, 0);
    w.bits(1, 0);
    w.bits(1, 0);
    w.bits(2, 2);
    w.bits(4, 1);
    w.bits(2, 1); // run 13 of code 1
    w.bits(2, 0);
    w.bits(1, 0);
    w.bits(1, 0);
    w.bits(2, 3);
    w.bits(8, 1);
    w.bits(2, 2); // run 30 of code 2
    w.bits(2, 0);
    w.bits(1, 0);
    w.bits(1, 0);
    w.bits(2, 0); // end of string
    w.align();
    let mut top = vec![0x10];
    top.extend(&w.0);
    top.push(0xF0);
    let mut d = Decoder::accept_all();
    let width = 1 + 5 + 1 + 2 + 13 + 30;
    let s = decode_all(&mut d, &[page(0, 2, width as u16, 2, 1, true, (10, 20), (0, 0)), object(&top, &[])]).expect("subtitle");
    assert_eq!((s.rects[0].x, s.rects[0].y, s.rects[0].w, s.rects[0].h), (10, 20, width as u32, 2));
    let idx = indices(&s, &Clut::default_table(0), 1);
    let mut want = vec![2];
    want.extend([3; 5]);
    want.push(0);
    want.extend([0; 2]);
    want.extend([1; 13]);
    want.extend([2; 30]);
    assert_eq!(&idx[..width], &want[..]);
    // a zero-length bottom field repeats the top field: row 1 equals row 0
    assert_eq!(&idx[width..], &want[..]);
}

#[test]
fn four_and_eight_bit_codes() {
    let mut w = W::new();
    w.bits(4, 9);
    w.bits(4, 0);
    w.bits(1, 0);
    w.bits(3, 3); // run of 5, code 0
    w.bits(4, 0);
    w.bits(1, 1);
    w.bits(1, 0);
    w.bits(2, 1);
    w.bits(4, 6); // run 5, code 6
    w.bits(4, 0);
    w.bits(1, 1);
    w.bits(1, 1);
    w.bits(2, 2);
    w.bits(4, 2);
    w.bits(4, 0xA); // run 11, code A
    w.bits(4, 0);
    w.bits(1, 1);
    w.bits(1, 1);
    w.bits(2, 3);
    w.bits(8, 0);
    w.bits(4, 0xC); // run 25, code C
    w.bits(4, 0);
    w.bits(1, 1);
    w.bits(1, 1);
    w.bits(2, 1); // two pixels 0
    w.bits(4, 0);
    w.bits(1, 0);
    w.bits(3, 0); // end
    w.align();
    let mut top = vec![0x11];
    top.extend(&w.0);
    let mut d = Decoder::accept_all();
    let width = 1 + 5 + 5 + 11 + 25 + 2;
    let s = decode_all(&mut d, &[page(0, 2, width as u16, 1, 2, false, (0, 0), (0, 0)), object(&top, &[])]).expect("subtitle");
    let idx = indices(&s, &Clut::default_table(0), 2);
    let mut want = vec![9];
    want.extend([0; 5]);
    want.extend([6; 5]);
    want.extend([0xA; 11]);
    want.extend([0xC; 25]);
    want.extend([0; 2]);
    assert_eq!(idx, want);

    let mut w = W::new();
    w.bits(8, 0x41);
    w.bits(8, 0);
    w.bits(1, 0);
    w.bits(7, 3); // run 3 of code 0
    w.bits(8, 0);
    w.bits(1, 1);
    w.bits(7, 100);
    w.bits(8, 0xEE); // run 100 of 0xEE
    w.bits(8, 0);
    w.bits(1, 0);
    w.bits(7, 0); // end
    w.align();
    let mut top = vec![0x12];
    top.extend(&w.0);
    let s = decode_all(&mut Decoder::accept_all(), &[page(0, 2, 104, 1, 3, false, (0, 0), (0, 0)), object(&top, &[])]).expect("subtitle");
    let idx = indices(&s, &Clut::default_table(0), 3);
    assert_eq!(idx[0], 0x41);
    assert!(idx[1..4].iter().all(|&i| i == 0 || i == u32::MAX));
    assert!(idx[4..].iter().all(|&i| i == 0xEE));
}

#[test]
fn interlaced_fields_and_mapping() {
    // 2-bit strings in a 4-bit region map through 0 7 8 F; the bottom field is its own string
    let mut top = vec![0x10];
    let mut w = W::new();
    w.bits(2, 1);
    w.bits(2, 2);
    w.bits(2, 3);
    w.bits(2, 0);
    w.bits(1, 0);
    w.bits(1, 0);
    w.bits(2, 0);
    w.align();
    top.extend(&w.0);
    let mut bottom = vec![0x10];
    let mut w = W::new();
    w.bits(2, 3);
    w.bits(2, 3);
    w.bits(2, 3);
    w.bits(2, 0);
    w.bits(1, 0);
    w.bits(1, 0);
    w.bits(2, 0);
    w.align();
    bottom.extend(&w.0);
    let s = decode_all(&mut Decoder::accept_all(), &[page(0, 2, 3, 2, 2, false, (0, 0), (0, 0)), object(&top, &bottom)]).expect("subtitle");
    let idx = indices(&s, &Clut::default_table(0), 2);
    assert_eq!(idx, vec![7, 8, 0xF, 0xF, 0xF, 0xF]);
}

#[test]
fn clut_reduced_and_full_range() {
    let mut d = Decoder::accept_all();
    let mut clut = vec![1, 0x10];
    // entry 1, 8-bit table, full range: Y 235 Cr 128 Cb 128 T 0 -> white opaque
    clut.extend([1, 0x20 | 1, 235, 128, 128, 0]);
    // entry 2, 8-bit, reduced: Y 0 -> transparent
    clut.extend([2, 0x20, 0, 0]);
    // entry 3, 2-bit table only, reduced: Y=16 -> black, T=3 -> 255 * (1 - 3 * 85 / 255) = 0 alpha
    clut.extend([3, 0x80, 16 << 2, 0x03]);
    let top = [0x12, 1, 2, 0xF0];
    let _ = top;
    let mut w = W::new();
    w.bits(8, 1);
    w.bits(8, 2);
    w.bits(8, 0);
    w.bits(1, 0);
    w.bits(7, 0);
    w.align();
    let mut t = vec![0x12];
    t.extend(&w.0);
    let s = decode_all(&mut d, &[page(0, 2, 2, 1, 3, false, (0, 0), (0, 0)), seg(0x12, 1, &clut), object(&t, &[])]).expect("subtitle");
    assert_eq!(&s.rects[0].rgba[0..4], &[255, 255, 255, 255]);
    assert_eq!(s.rects[0].rgba[7], 0);
    assert_eq!(d.cluts[&1].c2[3] >> 24, 0);
}

#[test]
fn page_state_and_versions() {
    let mut d = Decoder::accept_all();
    let mut w = W::new();
    w.bits(8, 5);
    w.bits(8, 0);
    w.bits(1, 0);
    w.bits(7, 0);
    w.align();
    let mut t = vec![0x12];
    t.extend(&w.0);
    let first = decode_all(&mut d, &[page(1, 2, 4, 1, 3, true, (1, 2), (0, 0)), object(&t, &[])]).expect("first");
    assert_eq!(first.timeout_s, 5);
    // same version, normal state: nothing new
    assert!(decode_all(&mut d, &[page(1, 0, 4, 1, 3, true, (1, 2), (0, 0))]).is_none());
    // a page without regions erases
    let mut pc = vec![5, 2 << 4];
    let mut v = vec![0x20, 0x00];
    v.extend(seg(0x10, 1, &pc));
    pc.clear();
    let erase = decode_all(&mut d, &[v]).expect("erase");
    assert!(erase.rects.is_empty());
}

#[test]
fn other_pages_are_ignored() {
    let mut d = Decoder::with_pages(9, 9);
    assert!(decode_all(&mut d, &[page(0, 2, 4, 1, 3, true, (0, 0), (0, 0))]).is_none());
    let d2 = Decoder::new(&[0, 1, 0, 2]);
    assert_eq!((d2.composition_id, d2.ancillary_id), (Some(1), Some(2)));
}

#[test]
fn descriptor_entries() {
    let e = parse_subtitling_descriptor(&[b'n', b'o', b'r', 0x10, 0, 1, 0, 2, b'e', b'n', b'g', 0x20, 0, 3, 0, 4, 9]);
    assert_eq!(e.len(), 2);
    assert_eq!((e[1].language, e[1].subtitling_type, e[1].composition_page_id, e[1].ancillary_page_id), (*b"eng", 0x20, 3, 4));
}

#[test]
fn display_definition_and_garbage() {
    let mut d = Decoder::accept_all();
    let mut dds = vec![8, 0x07, 0x7F, 0x04, 0x37];
    for v in [10u16, 1900, 20, 1000] {
        dds.extend(v.to_be_bytes());
    }
    let mut v = vec![0x20, 0x00];
    v.extend(seg(0x14, 1, &dds));
    let mut pc = vec![0, 0x20];
    pc.clear();
    v.extend(seg(0x10, 1, &[0, 0x08]));
    let s = decode_all(&mut d, &[v]).expect("set");
    assert_eq!(s.display, Display { width: 1920, height: 1080, window: Some([10, 1900, 20, 1000]) });
    assert!(Decoder::accept_all().decode(&[1, 2, 3]).is_err());
}

#[test]
fn hostile_input_never_panics() {
    let mut seed = 0x1234_5678u32;
    let mut next = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 24) as u8
    };
    let mut base = Vec::new();
    base.extend(page(0, 2, 40, 8, 3, true, (0, 0), (0, 0)));
    base.extend(object(&[0x12, 1, 2, 3, 0xF0, 4, 5], &[0x12, 0, 0x80, 7]));
    base.extend(seg(0x80, 1, &[]));
    for _ in 0..3000 {
        let mut m = base.clone();
        for _ in 0..4 {
            let at = usize::from(next()) % m.len();
            m[at] = next();
        }
        let cut = usize::from(next()) % (m.len() + 1);
        let mut d = Decoder::accept_all();
        let _ = d.decode(&m[..cut]);
        let _ = d.decode(&m);
    }
    // huge regions are refused
    let mut d = Decoder::accept_all();
    assert!(decode_all(&mut d, &[page(0, 2, 65535, 65535, 3, true, (0, 0), (0, 0))]).is_some_and(|s| s.rects.is_empty()));
}
