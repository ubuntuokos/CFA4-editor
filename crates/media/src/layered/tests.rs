//! Fixtures are built here byte by byte; no image files are committed.

use std::io::{Cursor, Write};

use super::*;

#[derive(Clone)]
struct L {
    name: &'static str,
    rect: [i32; 4],
    channels: Vec<(i16, Vec<u8>)>,
    blend: &'static [u8; 4],
    opacity: u8,
    clipped: u8,
    flags: u8,
    mask: Option<([i32; 4], u8)>,
    blocks: Vec<(&'static [u8; 4], Vec<u8>)>,
}

impl Default for L {
    fn default() -> Self {
        L { name: "", rect: [0; 4], channels: Vec::new(), blend: b"norm", opacity: 255, clipped: 0, flags: 0, mask: None, blocks: Vec::new() }
    }
}

fn raw(samples: &[u8]) -> Vec<u8> {
    [&[0, 0], samples].concat()
}

fn block(data: &[u8]) -> Vec<u8> {
    [&(data.len() as u32).to_be_bytes()[..], data].concat()
}

fn record(l: &L) -> Vec<u8> {
    let mut out = Vec::new();
    l.rect.iter().for_each(|v| out.extend(v.to_be_bytes()));
    out.extend((l.channels.len() as u16).to_be_bytes());
    for (id, data) in &l.channels {
        out.extend(id.to_be_bytes());
        out.extend((data.len() as u32).to_be_bytes());
    }
    out.extend(b"8BIM");
    out.extend(l.blend);
    out.extend([l.opacity, l.clipped, l.flags, 0]);
    let mask = l.mask.map_or(Vec::new(), |(rect, default)| {
        let mut m: Vec<u8> = rect.iter().flat_map(|v| v.to_be_bytes()).collect();
        m.extend([default, 0, 0, 0]);
        m
    });
    let mut extra = block(&mask);
    extra.extend(block(&[]));
    extra.push(l.name.len() as u8);
    extra.extend(l.name.as_bytes());
    while !(extra.len() - mask.len() - 8).is_multiple_of(4) {
        extra.push(0);
    }
    for (key, data) in &l.blocks {
        extra.extend(b"8BIM");
        extra.extend(*key);
        extra.extend(block(data));
        if data.len() % 2 == 1 {
            extra.push(0);
        }
    }
    out.extend(block(&extra));
    out
}

/// An RGB PSD; `merged` is the image data section.
fn psd(width: u32, height: u32, depth: u16, layers: &[L], count: i16, merged: &[u8]) -> Vec<u8> {
    let mut out = b"8BPS\0\x01\0\0\0\0\0\0".to_vec();
    out.extend(if count < 0 { 4u16 } else { 3 }.to_be_bytes());
    out.extend(height.to_be_bytes());
    out.extend(width.to_be_bytes());
    out.extend(depth.to_be_bytes());
    out.extend(3u16.to_be_bytes());
    out.extend(block(&[]));
    out.extend(block(&[]));
    let mut info = count.to_be_bytes().to_vec();
    layers.iter().for_each(|l| info.extend(record(l)));
    layers.iter().flat_map(|l| &l.channels).for_each(|(_, data)| info.extend(data));
    let mut section = block(&info);
    section.extend(block(&[]));
    out.extend(block(&section));
    out.extend(merged);
    out
}

fn solid(name: &'static str, rect: [i32; 4], rgb: [u8; 3]) -> L {
    let n = ((rect[2] - rect[0]) * (rect[3] - rect[1])) as usize;
    L { name, rect, channels: (0..3).map(|i| (i, raw(&vec![rgb[i as usize]; n]))).collect(), ..L::default() }
}

fn section(kind: u32, blend: &[u8; 4]) -> (&'static [u8; 4], Vec<u8>) {
    (b"lsct", [&kind.to_be_bytes()[..], b"8BIM", blend].concat())
}

#[test]
fn psd_layers_masks_groups_and_attributes() {
    let mut masked = solid("base", [0, 0, 2, 2], [10, 20, 30]);
    masked.channels.push((-1, raw(&[255, 255, 255, 128])));
    // Mask covers only the top row of the layer; its default colour hides the rest.
    masked.mask = Some(([0, 0, 1, 2], 0));
    masked.channels.push((-2, raw(&[255, 51])));
    let mut top = solid("x", [-1, 1, 1, 2], [200, 100, 50]);
    top.blend = b"mul ";
    top.opacity = 51;
    top.clipped = 1;
    top.flags = 2;
    top.blocks = vec![
        (b"luni", [&3u32.to_be_bytes()[..], &[0, 0x61, 0x01, 0x51, 0, 0x7A]].concat()),
        (b"lyid", 7u32.to_be_bytes().to_vec()),
        (b"lfx2", vec![1, 2, 3]),
        (b"zzzz", Vec::new()),
    ];
    let divider = L { name: "</Layer group>", blocks: vec![section(3, b"norm")], ..L::default() };
    let folder = L { name: "group", blocks: vec![section(1, b"pass")], ..L::default() };
    let data = psd(2, 2, 8, &[masked, divider, top, folder], 4, &[]);

    let mut doc = Document::open(&data).unwrap();
    assert_eq!((doc.width, doc.height, doc.has_merged), (2, 2, false));
    assert_eq!(doc.layers.len(), 2);
    let base = doc.layers[0].clone();
    assert_eq!(base.kind, Kind::Raster(0));
    assert_eq!(doc.layer(0).unwrap().data, [10, 20, 30, 255, 10, 20, 30, 51, 10, 20, 30, 0, 10, 20, 30, 0]);

    let group = &doc.layers[1];
    assert_eq!(group.name, "group");
    let Kind::Group { layers, pass_through } = &group.kind else { panic!("not a group") };
    assert!(*pass_through);
    let top = &layers[0];
    assert_eq!((top.name.as_str(), top.left, top.top, top.width, top.height), ("aőz", 1, -1, 1, 2));
    assert_eq!((top.id, top.blend.as_str(), top.clipped, top.visible), (Some(7), "mul ", true, false));
    assert!((top.opacity - 0.2).abs() < 1e-6);
    assert!(top.notes.contains(&Note::LayerEffects) && top.notes.contains(&Note::UnknownKey("zzzz".into())), "{:?}", top.notes);
    assert_eq!(doc.layer(1).unwrap().data, [200, 100, 50, 255, 200, 100, 50, 255]);
    assert!(doc.layer(2).is_err());
}

#[test]
fn psd_compressed_and_sixteen_bit_channels_and_merged() {
    // PackBits: two equal bytes, then two literals.
    let rle = |row: &[u8]| [&[0, 1][..], &(row.len() as u16).to_be_bytes(), row].concat();
    let mut l = L { name: "rle", rect: [0, 0, 1, 4], ..L::default() };
    l.channels = vec![(0, rle(&[0xFF, 9, 1, 8, 7])), (1, rle(&[0xFD, 5])), (2, rle(&[3, 1, 2, 3, 4]))];
    // Merged: one count per row per channel, then the rows.
    let mut merged = vec![0, 1];
    (0..3).for_each(|_| merged.extend(2u16.to_be_bytes()));
    [100u8, 101, 102].iter().for_each(|&v| merged.extend([0xFD, v]));
    let data = psd(4, 1, 8, &[l], 1, &merged);
    let mut doc = Document::open(&data).unwrap();
    assert_eq!(doc.layer(0).unwrap().data, [9, 5, 1, 255, 9, 5, 2, 255, 8, 5, 3, 255, 7, 5, 4, 255]);
    assert_eq!(doc.merged().unwrap().data, [100, 101, 102, 255].repeat(4));

    // 16-bit, ZIP without and with prediction (stored deflate blocks).
    let zlib = |code: u8, bytes: &[u8]| {
        let len = bytes.len() as u16;
        [&[0, code, 0x78, 0x01, 1][..], &len.to_le_bytes(), &(!len).to_le_bytes(), bytes, &[0; 4]].concat()
    };
    let mut l = L { name: "deep", rect: [0, 0, 1, 2], ..L::default() };
    l.channels = vec![(0, zlib(2, &[0xFF, 0xFF, 0x80, 0x80])), (1, zlib(3, &[0x10, 0x10, 0x10, 0x10])), (2, raw(&[0, 0, 0xFF, 0xFF]))];
    let data = psd(2, 1, 16, &[l], 1, &[]);
    let mut doc = Document::open(&data).unwrap();
    assert!(doc.notes.contains(&Note::SixteenBit));
    assert_eq!(doc.layer(0).unwrap().data, [255, 16, 0, 255, 128, 32, 255, 255]);
}

#[test]
fn psd_merged_alpha() {
    let merged = [&[0, 0][..], &[1, 2, 3, 4]].concat();
    let data = psd(1, 1, 8, &[solid("a", [0, 0, 1, 1], [1, 2, 3])], -1, &merged);
    assert_eq!(Document::open(&data).unwrap().merged().unwrap().data, [1, 2, 3, 4]);
}

#[test]
fn damaged_and_oversized_psd_files_are_errors() {
    let good = psd(2, 2, 8, &[solid("a", [0, 0, 2, 2], [1, 2, 3])], 1, &raw(&[0; 12]));
    // Every truncation either fails to open or fails to decode something; none panics.
    for n in 0..good.len() {
        if let Ok(mut doc) = Document::open(&good[..n]) {
            let _ = doc.layer(0);
            assert!(doc.merged().is_err() || n >= good.len(), "truncated at {n}");
        }
    }
    for i in 0..good.len() {
        for v in [0u8, 1, 0x7F, 0xFF] {
            let mut bad = good.clone();
            bad[i] = v;
            if let Ok(mut doc) = Document::open(&bad) {
                let _ = doc.layer(0);
                let _ = doc.merged();
            }
        }
    }
    let huge = psd(20_000, 1, 8, &[], 0, &[]);
    assert!(matches!(Document::open(&huge), Err(MediaError::Unsupported(_))));
    // A tiny stream that claims a huge channel is rejected before the buffer is made.
    let bomb = L { name: "b", rect: [0, 0, 16_000, 16_000], channels: (0..3).map(|i| (i, [vec![0, 1], vec![0; 32_000]].concat())).collect(), ..L::default() };
    let data = psd(4, 4, 8, &[bomb], 1, &[]);
    assert!(Document::open(&data).unwrap().layer(0).is_err());
}

fn png_bytes(width: u32, height: u32, rgba: [u8; 4]) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    image::RgbaImage::from_pixel(width, height, image::Rgba(rgba)).write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

fn ora(entries: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, data) in entries {
        zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(data).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

const STACK: &str = r#"<image w="4" h="3"><stack>
  <layer name="top" src="data/a.png" x="1" y="2" opacity="0.5" composite-op="svg:multiply" visibility="hidden"/>
  <stack name="g" x="10" isolation="auto"><layer name="in" src="data/b.png" x="-1" composite-op="svg:src-atop"/></stack>
</stack></image>"#;

#[test]
fn openraster_tree_and_pixels() {
    let data = ora(&[
        ("mimetype", b"image/openraster".to_vec()),
        ("stack.xml", STACK.into()),
        ("data/a.png", png_bytes(2, 1, [1, 2, 3, 4])),
        ("data/b.png", png_bytes(1, 1, [5, 6, 7, 8])),
        ("mergedimage.png", png_bytes(4, 3, [9, 9, 9, 255])),
    ]);
    let mut doc = Document::open(&data).unwrap();
    assert_eq!((doc.width, doc.height, doc.has_merged), (4, 3, true));
    let Kind::Group { layers, pass_through } = &doc.layers[0].kind else { panic!("the bottom layer is the group") };
    assert!(*pass_through);
    assert_eq!((layers[0].left, layers[0].clipped), (9, true));
    let top = &doc.layers[1];
    assert_eq!((top.name.as_str(), top.left, top.top, top.width, top.height), ("top", 1, 2, 2, 1));
    assert_eq!((top.visible, top.opacity, top.blend.as_str()), (false, 0.5, "svg:multiply"));
    let Kind::Raster(index) = top.kind else { panic!("not a raster layer") };
    assert_eq!(doc.layer(index).unwrap().data, [1, 2, 3, 4, 1, 2, 3, 4]);
    assert_eq!(doc.merged().unwrap().data, [9, 9, 9, 255].repeat(12));
}

#[test]
fn bad_openraster_files_are_errors() {
    let mime = ("mimetype", b"image/openraster".to_vec());
    assert!(Document::open(&ora(&[("mimetype", b"application/zip".to_vec())])).is_err());
    assert!(Document::open(&ora(std::slice::from_ref(&mime))).is_err());
    let dtd = r#"<!DOCTYPE image [<!ENTITY a "aaaa">]><image w="1" h="1"><stack/></image>"#;
    assert!(Document::open(&ora(&[mime.clone(), ("stack.xml", dtd.into())])).is_err());
    let deep = format!(r#"<image w="1" h="1">{}{}</image>"#, "<stack>".repeat(40), "</stack>".repeat(40));
    assert!(Document::open(&ora(&[mime.clone(), ("stack.xml", deep.into())])).is_err());
    let big = " ".repeat((4 << 20) + 1);
    assert!(Document::open(&ora(&[mime.clone(), ("stack.xml", big.into())])).is_err());
    let missing = r#"<image w="1" h="1"><stack><layer src="data/none.png"/></stack></image>"#;
    assert!(Document::open(&ora(&[mime, ("stack.xml", missing.into())])).is_err());
    assert!(Document::open(b"PK garbage").is_err());
}

#[test]
fn psd_group_mask_reaches_every_member() {
    let member = solid("m", [0, 0, 1, 2], [1, 2, 3]);
    let divider = L { name: "</Layer group>", blocks: vec![section(3, b"norm")], ..L::default() };
    // the group's mask hides the right-hand pixel
    let folder = L { name: "group", blocks: vec![section(1, b"norm")], mask: Some(([0, 0, 1, 1], 0)), channels: vec![(-2, raw(&[255]))], ..L::default() };
    let data = psd(2, 1, 8, &[divider, member, folder], 3, &[]);
    let mut doc = Document::open(&data).unwrap();
    assert_eq!(doc.layer(0).unwrap().data, [1, 2, 3, 255, 1, 2, 3, 0]);
}
