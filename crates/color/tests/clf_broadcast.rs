//! ST 2136-10 broadcast profile checks and the 10-bit path. The CLFs here are built by the test;
//! `CFA4_CLF_BROADCAST_DIR` (a local copy of the draft's example files, which are not in this
//! repository) additionally checks them as an oracle.

use cfa4_color::clf::Clf;
use cfa4_color::clf_broadcast::{Profile, Severity, VideoRange, check, check_as, clip_10bit, process_10bit};

const NS: &str = "http://www.smpte-ra.org/ns/2136-1/2024";
const PNS: &str = "http://www.smpte-ra.org/ns/2136-10/2026";
const ID: &str = "urn:uuid:11111111-2222-4333-8444-555555555555";

fn range_in() -> String {
    r#"<Range inBitDepth="32f" outBitDepth="32f" style="noClamp"><minInValue>0.0</minInValue><maxInValue>1.0</maxInValue><minOutValue>0.06256109481915934</minOutValue><maxOutValue>0.91886608015640270</maxOutValue></Range>"#.into()
}

fn range_out() -> String {
    r#"<Range inBitDepth="32f" outBitDepth="32f" style="noClamp"><minInValue>0.06256109481915934</minInValue><maxInValue>0.91886608015640270</maxInValue><minOutValue>0.0</minOutValue><maxOutValue>1.0</maxOutValue></Range>"#.into()
}

fn lut1d() -> String {
    r#"<LUT1D inBitDepth="32f" outBitDepth="32f"><Array dim="3 1">0.000000
0.500000
1.000000</Array></LUT1D>"#
        .into()
}

fn matrix() -> String {
    r#"<Matrix inBitDepth="32f" outBitDepth="32f"><Array dim="3 3">1.000000 0.000000 0.000000
0.000000 1.000000 0.000000
0.000000 0.000000 1.000000</Array></Matrix>"#
        .into()
}

fn lut3d(n: usize) -> String {
    let mut s = format!(r#"<LUT3D interpolation="tetrahedral" inBitDepth="32f" outBitDepth="32f"><Array dim="{n} {n} {n} 3">"#);
    let d = (n - 1) as f64;
    for r in 0..n {
        for g in 0..n {
            for b in 0..n {
                s.push_str(&format!("{:.6} {:.6} {:.6}\n", r as f64 / d, g as f64 / d, b as f64 / d));
            }
        }
    }
    s.push_str("</Array></LUT3D>");
    s
}

fn info(profile: &str, clip: &str) -> String {
    format!(
        r#"<Info><Profile>{PNS}#{profile}</Profile><clfbp:InputCharacteristics><clfbp:ColorPrimaries>ColorPrimaries_ITU709</clfbp:ColorPrimaries><clfbp:TransferCharacteristic>TransferCharacteristic_ITU709</clfbp:TransferCharacteristic><clfbp:CodingEquations>CodingEquations_ITU709</clfbp:CodingEquations></clfbp:InputCharacteristics><clfbp:OutputCharacteristics><clfbp:ColorPrimaries>ColorPrimaries_ITU2020</clfbp:ColorPrimaries><clfbp:TransferCharacteristic>TransferCharacteristic_ITU709</clfbp:TransferCharacteristic><clfbp:CodingEquations>CodingEquations_ITU2020</clfbp:CodingEquations></clfbp:OutputCharacteristics><clfbp:OutputVideoSignalClipping>{clip}</clfbp:OutputVideoSignalClipping></Info>"#
    )
}

fn doc(profile: &str, clip: &str, nodes: &[String]) -> String {
    format!(
        r#"<ProcessList xmlns="{NS}" xmlns:clfbp="{PNS}" id="{ID}"><Id>{ID}</Id><Description>test</Description>{}{}</ProcessList>"#,
        info(profile, clip),
        nodes.join("\n")
    )
}

fn good33() -> String {
    doc("Live_Broadcast_LUT33", "sdiClip", &[range_in(), lut3d(33), range_out()])
}

fn errors(x: &str) -> Vec<String> {
    check(x).expect("xml").findings.into_iter().filter(|f| f.severity == Severity::Error).map(|f| f.message).collect()
}

fn refused(x: &str, needle: &str) {
    let e = errors(x);
    assert!(e.iter().any(|m| m.contains(needle)), "wanted an error with {needle:?}, got {e:?}");
}

#[test]
fn the_three_profiles_conform() {
    let r = check(&good33()).expect("xml");
    assert_eq!(r.profile, Some(Profile::Lut33));
    assert!(r.conforms(), "{:?}", r.findings);
    let x65 = doc("Live_Broadcast_LUT65", "noClip", &[range_in(), lut1d(), lut3d(65), lut1d(), range_out()]);
    assert!(check(&x65).expect("xml").conforms());
    let adv = doc("Live_Broadcast_Advanced", "ebur103Clip", &[range_in(), lut1d(), matrix(), lut1d(), lut3d(33), lut1d(), matrix(), lut1d(), range_out()]);
    assert!(check(&adv).expect("xml").conforms());
    // the Id element and the two-number Matrix dim are read (SG-01 parser)
    let parsed = Clf::parse(&adv.replace(&format!(" id=\"{ID}\""), "")).expect("parse");
    assert_eq!(parsed.id, ID);
    assert_eq!(parsed.nodes.len(), 9);
    let adv65 = doc("Live_Broadcast_Advanced", "narrowClip", &[range_in(), lut3d(65), range_out()]);
    assert!(check(&adv65).expect("xml").conforms());
    // another profile checked as this one
    assert!(check_as(&good33(), Profile::Lut65).expect("xml").findings.iter().any(|f| f.message.contains("65 65 65 3")));
}

#[test]
fn rule_breaks_are_named() {
    let g = good33();
    refused(&g.replace("#Live_Broadcast_LUT33", "#Other"), "not a broadcast profile");
    refused(&doc("Live_Broadcast_LUT33", "sdiClip", &[range_in(), lut3d(65), range_out()]), "33 33 33 3");
    refused(&doc("Live_Broadcast_LUT33", "sdiClip", &[lut3d(33), range_out()]), "order");
    refused(&doc("Live_Broadcast_LUT33", "sdiClip", &[range_in(), lut3d(33)]), "order");
    refused(&doc("Live_Broadcast_LUT33", "sdiClip", &[range_in(), matrix(), lut3d(33), range_out()]), "order");
    refused(&doc("Live_Broadcast_LUT33", "sdiClip", &[range_in(), lut3d(33), lut3d(33), range_out()]), "order");
    refused(
        &doc(
            "Live_Broadcast_LUT33",
            "sdiClip",
            &[
                range_in(),
                r#"<Exponent inBitDepth="32f" outBitDepth="32f" style="basicFwd"><ExponentParams exponent="2.2"/></Exponent>"#.into(),
                lut3d(33),
                range_out(),
            ],
        ),
        "Exponent",
    );
    refused(&g.replace("tetrahedral", "trilinear"), "tetrahedral");
    refused(&g.replace("noClamp", "clamp"), "noClamp");
    refused(&g.replace(r#"inBitDepth="32f" outBitDepth="32f" style"#, r#"inBitDepth="16i" outBitDepth="32f" style"#), "inBitDepth");
    refused(&g.replacen("0.91886608015640270</maxOutValue>", "0.9</maxOutValue>", 1), "Range node");
    refused(&g.replace("sdiClip", "wideClip"), "OutputVideoSignalClipping");
    refused(&g.replace("<Id>", "<Id>x"), "Id element");
    refused(&g.replace("<Description>test</Description>", ""), "Description");
    refused(&g.replace("<clfbp:OutputVideoSignalClipping>sdiClip</clfbp:OutputVideoSignalClipping>", ""), "OutputVideoSignalClipping");
    refused(&g.replace("<clfbp:CodingEquations>CodingEquations_ITU709</clfbp:CodingEquations>", ""), "characteristics need");
    refused(&g.replace("0.500000", "0.5"), "decimal places");
    refused(&g.replacen("<Description>test</Description>", "<Description>a</Description><Description language=\"en\">b</Description>", 1), "language");
    refused(
        &doc(
            "Live_Broadcast_LUT33",
            "sdiClip",
            &[
                range_in(),
                r#"<LUT1D halfDomain="true" inBitDepth="32f" outBitDepth="32f"><Array dim="3 1">0 1 2</Array></LUT1D>"#.into(),
                lut3d(33),
                range_out(),
            ],
        ),
        "halfDomain",
    );
    refused(&g.replace(NS, "urn:other"), "namespace");
    // a malformed UUID only warns
    let w = check(&g.replace(&format!("id=\"{ID}\""), "id=\"nonsense\"").replace(&format!("<Id>{ID}</Id>"), "")).expect("xml");
    assert!(w.findings.iter().any(|f| f.severity == Severity::Warning && f.message.contains("UUID")));
    assert!(w.conforms(), "{:?}", w.findings);
}

#[test]
fn hostile_input_is_an_error_or_a_report() {
    assert!(check("").is_err());
    assert!(check("<a/>").is_err());
    assert!(check("<!DOCTYPE x [<!ENTITY a \"b\">]><ProcessList/>").is_err());
    assert!(check(&format!("<ProcessList xmlns=\"{NS}\"/>")).is_ok_and(|r| !r.conforms()));
    let g = good33();
    for i in (0..g.len()).step_by(37).take(400) {
        if !g.is_char_boundary(i) {
            continue;
        }
        let _ = check(&g[..i]);
        let mut m = g.clone();
        m.replace_range(i..i + 1.min(g.len() - i), "<");
        let _ = check(&m);
    }
}

#[test]
fn ten_bit_path_matches_the_float_path() {
    let x = good33();
    let clf = Clf::parse(&x).expect("parse");
    let clip = clip_10bit("noClip").expect("clip");
    for c in [0u16, 4, 64, 100, 512, 940, 1019, 1023] {
        assert_eq!(process_10bit(&clf, [c, c, c], VideoRange::Narrow, VideoRange::Narrow, clip), Some([c, c, c]), "narrow {c}");
        assert_eq!(process_10bit(&clf, [c, c, c], VideoRange::Full, VideoRange::Full, clip), Some([c, c, c]), "full {c}");
    }
    // full to narrow scales 0..1023 onto 64..940; narrow to full the reverse, below black clamps
    assert_eq!(process_10bit(&clf, [0, 1023, 512], VideoRange::Full, VideoRange::Narrow, clip), Some([64, 940, 502]));
    assert_eq!(process_10bit(&clf, [64, 940, 502], VideoRange::Narrow, VideoRange::Full, clip), Some([0, 1023, 512]));
    assert_eq!(process_10bit(&clf, [0, 30, 1023], VideoRange::Narrow, VideoRange::Full, clip), Some([0, 0, 1023]));
    for c in (0..=1023u16).step_by(7) {
        let f = clf.apply([f32::from(c) / 1023.0; 3]);
        let want = (f[0] * 1023.0).round().clamp(0.0, 1023.0) as u16;
        assert_eq!(process_10bit(&clf, [c; 3], VideoRange::Narrow, VideoRange::Narrow, clip).map(|v| v[0]), Some(want), "{c}");
    }
    for (sym, lo, hi) in [("sdiClip", 4, 1019), ("narrowClip", 64, 940), ("ebur103Clip", 20, 984), ("noClip", 0, 1023)] {
        assert_eq!(clip_10bit(sym), Some((lo, hi)));
        let c = clip_10bit(sym).expect("clip");
        assert_eq!(process_10bit(&clf, [0, 1023, 500], VideoRange::Narrow, VideoRange::Narrow, c).map(|v| (v[0], v[1])), Some((lo, hi)), "{sym}");
    }
    assert_eq!(clip_10bit("other"), None);
    let no_range = Clf::parse(&doc("Live_Broadcast_LUT33", "noClip", &[lut3d(33)])).expect("parse");
    assert_eq!(process_10bit(&no_range, [1; 3], VideoRange::Narrow, VideoRange::Narrow, clip), None);
}

/// The draft's own example files, when a local copy is given.
#[test]
fn draft_examples_conform() {
    let Ok(dir) = std::env::var("CFA4_CLF_BROADCAST_DIR") else { return };
    let mut n = 0;
    for e in std::fs::read_dir(&dir).expect("directory") {
        let p = e.expect("entry").path();
        if p.extension().and_then(|x| x.to_str()) != Some("clf") {
            continue;
        }
        let x = std::fs::read_to_string(&p).expect("read");
        let r = check(&x).expect("xml");
        assert!(r.conforms(), "{}: {:?}", p.display(), r.findings);
        assert!(Clf::parse(&x).is_ok(), "{}", p.display());
        n += 1;
    }
    assert!(n > 0, "no .clf files in {dir}");
}
