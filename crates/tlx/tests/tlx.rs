//! TLX: item limits, JSON round trip, ST 12 / PTP / media count conversions, profiles, hostile
//! input. `CFA4_TLX_SUITE_DIR` (a local copy of the `json/tests/smpte-tlx-items` directory of
//! `SMPTE/smpte-32nf-tlx`) additionally runs the SMPTE suites as an oracle.

use cfa4_time::{FrameRate, Tick};
use cfa4_tlx::profile::Profile;
use cfa4_tlx::{MediaCount, MediaUnitInterval, PtpTimestamp, Rational, St12, Tlx};
use serde_json::{Value, json};

fn ok(v: Value) -> Tlx {
    Tlx::from_value(&v).unwrap_or_else(|e| panic!("{e}: {v}"))
}

fn bad(v: Value) {
    assert!(Tlx::from_value(&v).is_err(), "should be refused: {v}");
}

#[test]
fn schema_style_examples_round_trip() {
    let docs = [
        json!({"TLXptpTimestamp": {"ptpTime": [1234567890, 123456789], "localOffset": -25237}, "TLXmediaCount": {"count": 0, "rate": [30000, 1001]}, "TLXuniqueSourceID": {"sourceID": "3ac760e0-e11b-11eb-ba80-0242ac130004"}}),
        json!({"TLXst12": {"timeAddress": [1, 0, 9, 29], "fieldMark": false, "dropFrame": true, "modulus": "30", "binaryGroups": "47210719", "bgFlags": "6", "DBB1": "01", "DBB2": "00"}, "TLXsourceName": {"name": "tape 001"}}),
        json!({"TLXmediaCount": {"count": 300, "rate": [24, 1], "extensible": null}, "TLXmediaUnitInterval": {"interval": [110, 2400]}, "vendorItem": {"a": 1}}),
        json!({"TLXsourceName": {"name": "ЛЕНТА 001"}}),
    ];
    for d in docs {
        let t = ok(d.clone());
        assert_eq!(t.to_value(), d, "{d}");
        assert_eq!(Tlx::from_json(&t.to_json()), Ok(t));
    }
}

#[test]
fn item_limits() {
    bad(json!({}));
    bad(json!({"vendorItem": {}}));
    bad(json!([]));
    bad(json!({"TLXst12": {}}));
    bad(json!({"TLXst12": {"notes": "x"}}));
    for t in [[24, 2, 3, 23], [1, 60, 3, 23], [1, 2, 60, 23], [1, 2, 3, 30]] {
        bad(json!({"TLXst12": {"timeAddress": t}}));
    }
    bad(json!({"TLXst12": {"timeAddress": [3, 23]}}));
    bad(json!({"TLXst12": {"timeAddress": [7, 1, 2, 3, 23]}}));
    bad(json!({"TLXst12": {"timeAddress": [1, 2, 3, 23], "dropFrame": 0}}));
    bad(json!({"TLXst12": {"timeAddress": [1, 2, 3, 23], "binaryGroups": "0000000"}}));
    bad(json!({"TLXst12": {"timeAddress": [1, 2, 3, 23], "binaryGroups": "0000000A"}}));
    bad(json!({"TLXst12": {"timeAddress": [1, 2, 3, 23], "bgFlags": "8"}}));
    bad(json!({"TLXst12": {"timeAddress": [1, 2, 3, 23], "subFrame": "20"}}));
    ok(json!({"TLXst12": {"timeAddress": [1, 2, 3, 23], "subFrame": "1f"}}));
    bad(json!({"TLXst12": {"timeAddress": [1, 2, 3, 23], "modulus": "31"}}));
    ok(json!({"TLXst12": {"timeAddress": [1, 2, 3, 23], "notes": "edge code reader"}}));
    ok(json!({"TLXst12": {"timeAddress": [1, 2, 3, 59], "modulus": "60"}}));
    bad(json!({"TLXst12": {"timeAddress": [1, 2, 3, 60], "modulus": "60"}}));
    bad(json!({"TLXptpTimestamp": {"ptpTime": [0, 1_000_000_000]}}));
    bad(json!({"TLXptpTimestamp": {"ptpTime": [281474976710656u64, 0]}}));
    ok(json!({"TLXptpTimestamp": {"ptpTime": [281474976710655u64, 999999999], "localOffset": -2147483648i64}}));
    bad(json!({"TLXptpTimestamp": {"ptpTime": [0, 0], "localOffset": 2147483648i64}}));
    bad(json!({"TLXmediaCount": {"count": -1}}));
    bad(json!({"TLXmediaCount": {"count": 1_000_000_000_000_000i64}}));
    bad(json!({"TLXmediaCount": {"count": 1, "rate": [0, 1]}}));
    bad(json!({"TLXmediaCount": {"count": 1, "rate": [24, 0]}}));
    bad(json!({"TLXmediaUnitInterval": {"interval": [1, 0]}}));
    bad(json!({"TLXmediaUnitInterval": {"interval": [1, 2, 3]}}));
    bad(json!({"TLXuniqueSourceID": {"sourceID": "00000000-0000-0000-0000-000000000000"}}));
    bad(json!({"TLXuniqueSourceID": {"sourceID": "3AC760E0-E11B-11EB-BA80-0242AC130004"}}));
    bad(json!({"TLXuniqueSourceID": {"sourceID": "3ac760e0e11b11ebba800242ac130004"}}));
    bad(json!({"TLXsourceName": {"name": ""}}));
    bad(json!({"TLXsourceName": {"name": "x".repeat(41)}}));
    ok(json!({"TLXsourceName": {"name": "x".repeat(40)}}));
    ok(json!({"TLXsourceName": {"name": "я".repeat(40)}}));
}

#[test]
fn st12_frames_round_trip_for_every_rate() {
    let rates: [(FrameRate, bool); 9] = [
        (FrameRate::FPS_23_976, false),
        (FrameRate::FPS_24, false),
        (FrameRate::FPS_25, false),
        (FrameRate::FPS_29_97, true),
        (FrameRate::FPS_29_97, false),
        (FrameRate::FPS_30, false),
        (FrameRate::FPS_50, false),
        (FrameRate::FPS_59_94, true),
        (FrameRate::FPS_60, false),
    ];
    for (rate, drop) in rates {
        let day = cfa4_time::fields_to_frames(23, 59, 59, rate.timecode_base() - 1, rate, drop);
        let step = if rate.timecode_base() <= 30 { 1 } else { 7 };
        let mut f = 0;
        while f <= day {
            let l = St12::from_frame(f, rate, drop).unwrap_or_else(|e| panic!("{e} at {f}"));
            assert_eq!(l.to_frame(rate), Ok(f), "{} drop={drop} frame {f}", rate.label());
            f += step;
        }
        let l = St12::from_frame(day, rate, drop).expect("last frame of the day");
        assert_eq!(l.time_address[0], 23);
        assert_eq!(l.to_frame(rate), Ok(day));
        assert!(St12::from_frame(day + 1, rate, drop).is_err(), "beyond 24 h");
        // through the exact tick and through JSON
        let t = rate.tick_of(day);
        let l2 = St12::from_tick(t, rate, drop).expect("tick");
        assert_eq!(l2, l);
        assert_eq!(l.to_tick(rate), Ok(t));
        let tlx = Tlx { st12: Some(l), ..Tlx::default() };
        assert_eq!(Tlx::from_json(&tlx.to_json()), Ok(tlx));
    }
}

#[test]
fn drop_frame_labels() {
    let r = FrameRate::FPS_29_97;
    let mut l = St12::from_frame(1800, r, true).expect("1 minute");
    assert_eq!(l.time_address, [0, 1, 0, 2], "00:01:00;02 follows 00:00:59;29");
    assert_eq!(l.drop_frame, Some(true));
    l.time_address = [0, 1, 0, 0];
    assert!(l.to_frame(r).is_err(), "00:01:00;00 does not exist");
    l.time_address = [0, 10, 0, 0];
    assert!(l.to_frame(r).is_ok(), "the tenth minute keeps its frames");
    assert!(St12::from_frame(5, FrameRate::FPS_25, true).is_err());
    assert!(St12::from_frame(-1, r, false).is_err());
    let mut wrong = St12::from_frame(5, r, false).expect("label");
    wrong.drop_frame = Some(true);
    assert!(wrong.to_frame(FrameRate::FPS_25).is_err());
    wrong.modulus = Some("25".into());
    assert!(wrong.to_frame(r).is_err(), "a 25 modulus is not a 30 rate");
    let mut late = St12::from_frame(5, FrameRate::FPS_24, false).expect("label");
    late.time_address[3] = 29;
    late.modulus = None;
    assert!(late.to_frame(FrameRate::FPS_24).is_err(), "frame 29 at 24 fps");
    assert!(St12::from_frame(0, FrameRate::new(120, 1), false).is_err(), "120-frame moduli are ambiguous");
}

#[test]
fn ptp_and_media_count_time() {
    let origin = PtpTimestamp { seconds: 1_234_567_890, nanos: 999_999_999, local_offset: Some(-3600), is_leap_second: None, extra: Default::default() };
    for ns in [0i64, 1, 999_999_999, 1_000_000_000, 86_400_000_000_001, -5, -1_000_000_000_007] {
        let t = Tick(0);
        let later = PtpTimestamp::after(&origin, Tick::from_seconds_f64(0.0)).expect("same");
        assert_eq!(later.since(&origin), Some(t));
        // an offset of whole nanoseconds survives the tick rounding both ways
        let off = Tick((i128::from(ns) * i128::from(cfa4_time::TICKS_PER_SECOND) / 1_000_000_000) as i64);
        let p = PtpTimestamp::after(&origin, off).expect("in range");
        assert_eq!(p.local_offset, Some(-3600));
        let back = p.since(&origin).expect("span");
        let again = PtpTimestamp::after(&origin, back).expect("again");
        assert_eq!((again.seconds, again.nanos), (p.seconds, p.nanos), "{ns} ns");
    }
    assert_eq!(PtpTimestamp::after(&origin, Tick(-i64::MAX / 8)).map(|p| p.seconds < origin.seconds), Some(true));
    let epoch = PtpTimestamp { seconds: 0, nanos: 0, local_offset: None, is_leap_second: None, extra: Default::default() };
    assert_eq!(PtpTimestamp::after(&epoch, Tick(-1_000)), None, "before the epoch");
    let far = PtpTimestamp { seconds: 1 << 47, nanos: 0, local_offset: None, is_leap_second: None, extra: Default::default() };
    assert_eq!(far.since(&epoch), None, "too far for a tick count");

    let c = MediaCount { count: 48, rate: Some(Rational { num: 24, den: 1 }), extra: Default::default() };
    assert_eq!(c.to_tick(None), Some(Tick(2 * cfa4_time::TICKS_PER_SECOND)));
    let ntsc = MediaCount { count: 30_000, rate: Some(Rational { num: 30000, den: 1001 }), extra: Default::default() };
    assert_eq!(ntsc.to_tick(None), Some(Tick(1001 * cfa4_time::TICKS_PER_SECOND)));
    let i = MediaUnitInterval { interval: Rational { num: 110, den: 2400 }, extra: Default::default() };
    let c = MediaCount { count: 300, rate: None, extra: Default::default() };
    assert_eq!(c.to_tick(Some(&i)), Some(Tick(300 * 110 * cfa4_time::TICKS_PER_SECOND / 2400)));
    assert_eq!(c.to_tick(None), None, "no rate and no interval");
    let zero = MediaUnitInterval { interval: Rational { num: 0, den: 1 }, extra: Default::default() };
    assert_eq!(c.to_tick(Some(&zero)), None);
    let back = MediaCount::from_tick(ntsc.to_tick(None).expect("tick"), FrameRate::FPS_29_97).expect("count");
    assert_eq!(back.count, 30_000);
}

#[test]
fn profiles() {
    let dbc = ok(
        json!({"TLXptpTimestamp": {"ptpTime": [1, 2], "localOffset": 0}, "TLXmediaCount": {"count": 0, "rate": [30000, 1001]}, "TLXuniqueSourceID": {"sourceID": "3ac760e0-e11b-11eb-ba80-0242ac130004"}}),
    );
    let names = |t: &Tlx| t.conforming_profiles().iter().map(|p| p.name()).collect::<Vec<_>>();
    assert_eq!(names(&dbc), ["DBC", "ptpSEQ", "countSEQ", "TimeLoc", "TimeLike", "TLXv1"]);
    assert!(Profile::TimeOnly.check(&dbc).len() == 1, "{:?}", Profile::TimeOnly.check(&dbc));

    let tc = ok(json!({"TLXst12": {"timeAddress": [1, 0, 9, 29], "modulus": "30", "dropFrame": true}}));
    assert_eq!(names(&tc), ["ST12-1", "TLXv1"]);
    let hfr = ok(json!({"TLXst12": {"timeAddress": [1, 0, 9, 71], "subFrame": "10", "modulus": "72"}}));
    assert_eq!(names(&hfr), ["ST12-3", "TLXv1"]);
    let flags = ok(json!({"TLXst12": {"timeAddress": [1, 0, 9, 71], "subFrame": "10", "modulus": "72", "bgFlags": "6"}}));
    assert!(!Profile::St12_3.check(&flags).is_empty());
    let sub = ok(json!({"TLXst12": {"timeAddress": [1, 0, 9, 7], "subFrame": "10", "modulus": "25"}}));
    assert!(!Profile::St12_1.check(&sub).is_empty() && !Profile::St12_3.check(&sub).is_empty());
    let bad_sub = ok(json!({"TLXst12": {"timeAddress": [1, 0, 9, 71], "subFrame": "11", "modulus": "72"}}));
    assert!(!Profile::St12_3.check(&bad_sub).is_empty());

    let ascii = ok(json!({"TLXsourceName": {"name": "Tape 001"}}));
    assert!(Profile::UsAscii.check(&ascii).is_empty());
    assert!(!Profile::UsAscii.check(&ok(json!({"TLXsourceName": {"name": "Páska"}}))).is_empty());
    let only = ok(json!({"TLXptpTimestamp": {"ptpTime": [1, 2]}}));
    assert!(Profile::TimeOnly.check(&only).is_empty() && !Profile::TimeLoc.check(&only).is_empty());
    assert!(!Profile::TimeLike.check(&ok(json!({"TLXmediaCount": {"count": 3}}))).is_empty());
    let ext = ok(json!({"TLXmediaCount": {"count": 3, "rate": [24, 1], "extensible": null}}));
    assert!(Profile::TimeLike.check(&ext).is_empty() && !Profile::TlxV1.check(&ext).is_empty());
    assert!(!Profile::Dbc.check(&only).is_empty());
}

#[test]
fn hostile_input_never_panics() {
    assert!(Tlx::from_json("").is_err());
    assert!(Tlx::from_json("{").is_err());
    assert!(Tlx::from_json("null").is_err());
    assert!(Tlx::from_json(&" ".repeat(cfa4_tlx::MAX_JSON_BYTES + 1)).is_err());
    assert!(Tlx::from_json(&format!("{}{}", "[".repeat(10_000), "]".repeat(10_000))).is_err());
    for v in ["1e999", "-0.5", "9223372036854775808", "1.5", "\"1\"", "true", "null", "[]", "{}"] {
        let doc = format!(
            "{{\"TLXmediaCount\": {{\"count\": {v}, \"rate\": [{v}, {v}]}}, \"TLXst12\": {{\"timeAddress\": [{v}, {v}, {v}, {v}]}}, \"TLXptpTimestamp\": {{\"ptpTime\": [{v}, {v}]}}}}"
        );
        assert!(Tlx::from_json(&doc).is_err(), "{v}");
    }
    // flipped and cut bytes of a valid label: an error or a label, never a panic
    let good = br#"{"TLXptpTimestamp":{"ptpTime":[1234567890,123456789],"localOffset":-25237},"TLXst12":{"timeAddress":[1,0,9,29],"modulus":"30","dropFrame":true},"TLXsourceName":{"name":"tape"}}"#;
    for i in 0..good.len() {
        for x in [0x20u8, 0x7f, b'"', b'9'] {
            let mut m = good.to_vec();
            m[i] = x;
            if let Ok(s) = String::from_utf8(m) {
                let _ = Tlx::from_json(&s);
            }
        }
        if let Ok(s) = String::from_utf8(good[..i].to_vec()) {
            assert!(Tlx::from_json(&s).is_err(), "cut at {i}");
        }
    }
}

/// The SMPTE test suites as an oracle (local only: the directory is not in this repository).
#[test]
fn smpte_item_suites_agree() {
    let Ok(dir) = std::env::var("CFA4_TLX_SUITE_DIR") else { return };
    let mut n = 0;
    let mut diffs = Vec::new();
    for e in std::fs::read_dir(&dir).expect("suite directory") {
        let path = e.expect("entry").path();
        if path.extension().and_then(|x| x.to_str()) != Some("json") {
            continue;
        }
        let suite: Value = serde_json::from_str(&std::fs::read_to_string(&path).expect("read")).expect("json");
        for t in suite["tests"].as_array().into_iter().flatten() {
            let want = t["valid"].as_bool().unwrap_or(false);
            let got = Tlx::from_value(&t["TLX"]).is_ok();
            n += 1;
            if want != got {
                diffs.push(format!("{}: {} (SMPTE says valid={want})", path.display(), t["description"]));
            }
        }
    }
    assert!(diffs.is_empty(), "{} of {n} differ:\n{}", diffs.len(), diffs.join("\n"));
}
