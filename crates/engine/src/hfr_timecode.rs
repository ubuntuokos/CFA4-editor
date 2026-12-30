//! High-frame-rate time code of SMPTE ST 12-3 (plan CFA4-SMPTE-GAP-002 2.4, E2): a read-only
//! command that converts a frame count (or the playhead) into the ST 12-3 time address and the
//! 64-bit codeword of a mode, and a typed time address back into a frame count. Nothing in the
//! sequence or the project changes.
//!
//! Command: `timecode.hfr`.

use cfa4_time::FrameRate;
use cfa4_time::hfr::{HfrError, HfrMode, HfrTimecode};
use serde_json::{Value, json};

use crate::commands::{CommandSpec, bad, str_p};
use crate::{Result, Session};

const CMD: &str = "timecode.hfr";
/// Frames that a request may name: ten days of 120 fps, far past the 24-hour address.
const MAX_FRAMES: i64 = 120 * 86_400 * 10;

/// The modes by their command names (ST 12-3 §6.1, Table 1).
const MODES: [(&str, HfrMode); 6] = [
    ("72", HfrMode::Fps72),
    ("96", HfrMode::Fps96),
    ("100", HfrMode::Fps100),
    ("120", HfrMode::Fps120),
    ("120drop", HfrMode::Fps120Drop),
    ("120x24", HfrMode::Fps120By24),
];

/// The sequence rates ST 12-3 counts: 72, 96, 100, 120 and 119.88 fps.
fn is_hfr_rate(rate: FrameRate) -> bool {
    [(72, 1), (96, 1), (100, 1), (120, 1), (120_000, 1001)].contains(&(rate.num, rate.den))
}

/// Enabled for a sequence at an ST 12-3 frame rate (the menu entry follows this).
fn hfr_sequence(s: &Session) -> std::result::Result<(), String> {
    if s.active_sequence().is_some_and(|q| is_hfr_rate(q.settings.frame_rate)) { Ok(()) } else { Err("needs a sequence at 72, 96, 100 or 120 fps".into()) }
}

fn mode_name(mode: HfrMode) -> &'static str {
    MODES.iter().find(|(_, m)| *m == mode).map_or("120", |(n, _)| *n)
}

fn mode_p(p: &Value) -> Result<HfrMode> {
    let name = str_p(p, "mode").ok_or_else(|| bad(CMD, "mode: one of 72, 96, 100, 120, 120drop, 120x24 is required"))?;
    let key = name.trim().to_ascii_lowercase();
    MODES.iter().find(|(n, _)| *n == key).map(|(_, m)| *m).ok_or_else(|| bad(CMD, format!("mode: `{name}` is not one of 72, 96, 100, 120, 120drop, 120x24")))
}

/// Reads `HH:MM:SS:FFF` (the separators `:`, `;`, `.` and `,` are the same); every field is a number.
fn parse_address(mode: HfrMode, text: &str) -> std::result::Result<HfrTimecode, String> {
    let fields: Vec<&str> = text.trim().split([':', ';', '.', ',']).collect();
    if fields.len() != 4 {
        return Err(format!("`{text}` is not HH:MM:SS:FF"));
    }
    let mut n = [0u8; 4];
    for (slot, f) in n.iter_mut().zip(&fields) {
        if f.is_empty() || f.len() > 3 || !f.bytes().all(|b| b.is_ascii_digit()) {
            return Err(format!("`{text}` is not HH:MM:SS:FF"));
        }
        *slot = f.parse::<u8>().map_err(|_| format!("`{f}` is out of range"))?;
    }
    HfrTimecode::new(mode, n[0], n[1], n[2], n[3]).map_err(|e: HfrError| e.to_string())
}

fn answer(tc: HfrTimecode) -> Value {
    json!({
        "mode": mode_name(tc.mode),
        "timecode": tc.to_string(),
        "frames": tc.to_frames(),
        "superframe": tc.superframe(),
        "frameId": tc.frame_id(),
        "framesPerSecond": tc.mode.frame_count(),
        "drop": tc.mode.is_drop(),
        "codeword": format!("{:#018x}", tc.codeword(0)),
    })
}

fn run(s: &mut Session, p: &Value) -> Result<Value> {
    let mode = mode_p(p)?;
    if let Some(text) = str_p(p, "timecode") {
        let tc = parse_address(mode, text).map_err(|e| bad(CMD, e))?;
        return Ok(answer(tc));
    }
    let frames = if p.get("fromPlayhead").and_then(Value::as_bool) == Some(true) {
        s.sequence_rate().frame_at(s.playhead())
    } else {
        p.get("frames").and_then(Value::as_i64).ok_or_else(|| bad(CMD, "frames, timecode or fromPlayhead is required"))?
    };
    if !(0..=MAX_FRAMES).contains(&frames) {
        return Err(bad(CMD, format!("frames: {frames} is outside 0..={MAX_FRAMES}")));
    }
    Ok(answer(HfrTimecode::from_frames(mode, frames)))
}

pub(crate) fn commands() -> Vec<CommandSpec> {
    vec![CommandSpec {
        id: CMD,
        label: "HFR Timecode (ST 12-3)…",
        menu: &[],
        shortcut: None,
        params: r#"{"mode":"72|96|100|120|120drop|120x24","frames":int?,"timecode":"HH:MM:SS:FF"?,"fromPlayhead":bool?}"#,
        enabled: hfr_sequence,
        run,
        journal: false,
        named: crate::commands::NamedKeys::NONE,
    }]
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// A session with a sequence at `fps`.
    fn session_at(fps: f64) -> Session {
        let mut s = Session::default();
        s.execute("file.newSequence", json!({"name": "HFR", "fps": fps})).unwrap();
        s
    }

    #[test]
    fn the_command_is_enabled_only_at_an_st_12_3_frame_rate() {
        for (num, den, hfr) in
            [(72, 1, true), (96, 1, true), (100, 1, true), (120, 1, true), (120_000, 1001, true), (24, 1, false), (60, 1, false), (30_000, 1001, false)]
        {
            assert_eq!(is_hfr_rate(FrameRate { num, den }), hfr, "{num}/{den}");
        }
        assert!(hfr_sequence(&Session::default()).is_err(), "no sequence");
        assert!(hfr_sequence(&session_at(120.0)).is_ok());
        assert!(hfr_sequence(&session_at(24.0)).is_err());
    }

    #[test]
    fn every_mode_round_trips_frames_and_addresses() {
        let mut s = session_at(120.0);
        for (name, mode) in MODES {
            for frames in [0i64, 1, 71, 119, 120, 7_199, 7_200, 431_999, 432_000, 10_368_000 - 1] {
                let r = s.execute(CMD, json!({"mode": name, "frames": frames})).unwrap();
                let wrapped = r["frames"].as_i64().unwrap();
                let text = r["timecode"].as_str().unwrap().to_string();
                let back = s.execute(CMD, json!({"mode": name, "timecode": text})).unwrap();
                assert_eq!(back["frames"].as_i64().unwrap(), wrapped, "{name} {frames}");
                assert_eq!(back["timecode"], r["timecode"], "{name} {frames}");
                assert_eq!(r["framesPerSecond"].as_u64().unwrap(), u64::from(mode.frame_count()));
                assert!(r["codeword"].as_str().unwrap().starts_with("0x"), "{r}");
            }
        }
        let r = s.execute(CMD, json!({"mode": "120", "frames": 3_723 * 120 + 45})).unwrap();
        assert_eq!(r["timecode"], "01:02:03:045");
        assert_eq!(r["superframe"], 11);
        assert_eq!(r["frameId"], 1);
    }

    #[test]
    fn the_playhead_is_read_in_the_sequence_frames() {
        let mut s = session_at(100.0);
        s.execute("playhead.set", json!({"seconds": 2.0})).unwrap();
        let r = s.execute(CMD, json!({"mode": "100", "fromPlayhead": true})).unwrap();
        let frames = s.sequence_rate().frame_at(s.playhead());
        assert_eq!(r["frames"].as_i64().unwrap(), frames);
    }

    #[test]
    fn bad_input_is_an_error_and_never_a_panic() {
        let mut s = session_at(120.0);
        for p in [
            json!({}),
            json!({"mode": "25", "frames": 0}),
            json!({"mode": "120"}),
            json!({"mode": "120", "frames": -1}),
            json!({"mode": "120", "frames": i64::MAX}),
            json!({"mode": "120", "timecode": "24:00:00:00"}),
            json!({"mode": "120", "timecode": "00:00:00:120"}),
            json!({"mode": "100", "timecode": "00:00:00:100"}),
            json!({"mode": "120drop", "timecode": "00:01:00:03"}),
            json!({"mode": "120", "timecode": "1:2:3"}),
            json!({"mode": "120", "timecode": "aa:bb:cc:dd"}),
            json!({"mode": "120", "timecode": "00:00:00:99999999999999999999"}),
            json!({"mode": 7, "frames": 1}),
        ] {
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| s.execute(CMD, p.clone())));
            assert!(r.is_ok(), "{p}");
            assert!(r.unwrap().is_err(), "{p} must be refused");
        }
    }
}
