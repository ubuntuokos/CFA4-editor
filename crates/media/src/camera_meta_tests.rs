use std::io::Cursor;

use super::*;

fn xml(gamma: &str, primaries: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<NonRealTimeMeta xmlns="urn:schemas-professionalDisc:nonRealTimeMeta:ver.2.20">
  <Duration value="10"/>
  <AcquisitionRecord>
    <Group name="CameraUnitMetadata">
      <Item name="CaptureGammaEquation" value="{gamma}"/>
      <Item name="CaptureColorPrimaries" value="{primaries}"/>
      <Item name="CodingEquations" value="rec709"/>
    </Group>
  </AcquisitionRecord>
</NonRealTimeMeta>
"#
    )
}

fn boxed(kind: &[u8; 4], payload: &[u8]) -> Vec<u8> {
    let mut b = ((payload.len() + 8) as u32).to_be_bytes().to_vec();
    b.extend_from_slice(kind);
    b.extend_from_slice(payload);
    b
}

fn mp4(handler: &[u8; 4], doc: &str) -> Vec<u8> {
    let mut hdlr = vec![0u8; 8];
    hdlr.extend_from_slice(handler);
    hdlr.extend_from_slice(&[0u8; 13]);
    let mut x = vec![0u8; 4];
    x.extend_from_slice(doc.as_bytes());
    let mut meta = vec![0u8; 4];
    meta.extend(boxed(b"hdlr", &hdlr));
    meta.extend(boxed(b"xml ", &x));
    let mut file = boxed(b"ftyp", b"XAVC\0\0\0\0mp42");
    file.extend(boxed(b"mdat", &[7u8; 64]));
    file.extend(boxed(b"meta", &meta));
    file
}

/// Not a valid MXF, but the partition pack key and the XML where a generic stream would hold it.
fn mxf(doc: &str, padding: usize) -> Vec<u8> {
    let mut f = vec![0x06, 0x0E, 0x2B, 0x34, 0x02, 0x05, 0x01, 0x01, 0x0D, 0x01, 0x02, 0x01, 0x01, 0x02, 0x04, 0x00];
    f.resize(f.len() + padding, 0x55);
    f.extend_from_slice(doc.as_bytes());
    f.extend_from_slice(&[0u8; 40]);
    f
}

fn read_bytes(b: &[u8]) -> Option<CameraColor> {
    read_from(&mut Cursor::new(b), b.len() as u64)
}

fn space(b: &[u8]) -> Option<ColorSpace> {
    read_bytes(b).and_then(|c| c.color_space())
}

#[test]
fn sony_values_map_to_colour_spaces() {
    for (gamma, primaries, want) in [
        ("s-log3-cine", "s-gamut3-cine", Some(ColorSpace::SLog3SGamut3Cine)),
        ("s-log3", "S-Gamut3.Cine", Some(ColorSpace::SLog3SGamut3Cine)),
        ("s-log3", "s-gamut3", Some(ColorSpace::SLog3SGamut3)),
        ("rec2100-hlg", "rec2020", Some(ColorSpace::Rec2100Hlg)),
        ("rec709", "rec709", Some(ColorSpace::Rec709)),
        // unknown or unsupported: nothing
        ("s-log2", "s-gamut", None),
        ("s-cinetone", "rec709", None),
        ("s-log3-cine", "rec709", None),
        ("", "", None),
    ] {
        let doc = xml(gamma, primaries);
        assert_eq!(space(&mp4(b"nrtm", &doc)), want, "{gamma} / {primaries}");
        assert_eq!(space(&mxf(&doc, 100)), want, "MXF {gamma} / {primaries}");
    }
}

#[test]
fn mxf_document_is_found_at_the_end_of_a_long_file() {
    let doc = xml("s-log3-cine", "s-gamut3-cine");
    for padding in [MXF_HEAD as usize - 100, MXF_HEAD as usize + MXF_TAIL as usize + 100] {
        assert_eq!(space(&mxf(&doc, padding)), Some(ColorSpace::SLog3SGamut3Cine), "{padding}");
    }
}

#[test]
fn missing_broken_and_contradictory_metadata_give_nothing() {
    let doc = xml("s-log3-cine", "s-gamut3-cine");
    assert_eq!(read_bytes(&mp4(b"mdta", &doc)), None, "another handler");
    assert_eq!(read_bytes(&mp4(b"nrtm", "<NonRealTimeMeta></NonRealTimeMeta>")), None);
    assert_eq!(read_bytes(&mp4(b"nrtm", "<Other/>")), None);
    assert_eq!(read_bytes(&mp4(b"nrtm", &doc.replace("</NonRealTimeMeta>", ""))), None, "cut XML");
    assert_eq!(read_bytes(&mp4(b"nrtm", "<!DOCTYPE a [<!ENTITY b \"c\">]><NonRealTimeMeta/>")), None);
    let twice = doc.replace("</Group>", r#"<Item name="CaptureGammaEquation" value="rec709"/></Group>"#);
    assert_eq!(read_bytes(&mp4(b"nrtm", &twice)), None, "two gammas");
    let mut two_copies = mxf(&doc, 10);
    two_copies.extend_from_slice(xml("rec709", "rec709").as_bytes());
    assert_eq!(read_bytes(&two_copies), None, "header and footer copies disagree");
    for not_a_video in [&b""[..], b"RIFF1234WAVE", &[0xff; 64]] {
        assert_eq!(read_bytes(not_a_video), None);
    }
}

/// Every truncation and many single-byte corruptions of a valid file: no panic.
#[test]
fn mutated_files_never_panic() {
    let doc = xml("s-log3-cine", "s-gamut3-cine");
    for good in [mp4(b"nrtm", &doc), mxf(&doc, 32)] {
        for n in 0..good.len() {
            let _ = read_bytes(&good[..n]);
            for v in [0u8, 1, 0x7f, 0xff] {
                let mut bad = good.clone();
                bad[n] = v;
                let _ = read_bytes(&bad);
            }
        }
    }
}

#[test]
fn cache_follows_the_file() {
    let path = std::env::temp_dir().join(format!("cfa4-camera-meta-{}.mp4", std::process::id()));
    std::fs::write(&path, mp4(b"nrtm", &xml("s-log3-cine", "s-gamut3-cine"))).unwrap();
    assert!(read_cached(&path).is_some());
    assert!(read_cached(&path).is_some());
    std::fs::write(&path, b"no longer a video").unwrap();
    assert_eq!(read_cached(&path), None);
    std::fs::remove_file(&path).unwrap();
    assert_eq!(read_cached(&path), None);
}
