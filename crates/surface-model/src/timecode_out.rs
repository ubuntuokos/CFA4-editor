//! F-TC-A (CFA4-CONTROL-SURFACE-001 F1b–F2 plan 1.3, chapter 11): the timecode a control surface shows,
//! sent as the SysEx message its profile describes. Pure: no I/O, no device knowledge of its own.
//!
//! A profile's `feedback.timecode` names a template such as `F0 00 00 66 14 12 00 {tc} F7` (hex bytes,
//! exactly one `{tc}` placeholder) and an encoding for the digits:
//!
//! - [`TcEncoding::Ascii`]: `hh:mm:ss:ff` as 11 ASCII characters, `;` before the frames in drop frame;
//! - [`TcEncoding::Digits`]: 8 bytes, one 0–9 value per digit, `hh mm ss ff`.
//!
//! A bad template is refused when the profile is loaded ([`TimecodeCarrier::new`]); it never panics and
//! never produces a message longer than [`MAX_MESSAGE_BYTES`] (R2.4).

use serde::{Deserialize, Serialize};

use crate::midi_out::Msg;

/// The longest message that is ever produced.
pub const MAX_MESSAGE_BYTES: usize = 64;
/// The most tokens a template may have before the placeholder is expanded.
pub const MAX_TEMPLATE_TOKENS: usize = 64;
/// The shortest allowed gap between two messages, in milliseconds.
pub const MIN_INTERVAL_MS: u32 = 20;
/// The longest allowed gap.
pub const MAX_INTERVAL_MS: u32 = 1000;
/// The gap when the profile gives none.
pub const DEFAULT_INTERVAL_MS: u32 = 100;
const PLACEHOLDER: &str = "{tc}";

/// How the digits are written into the message.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TcEncoding {
    Ascii,
    Digits,
}

impl TcEncoding {
    /// The profile's text for it (`ascii`, `digits`).
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "ascii" => Some(Self::Ascii),
            "digits" => Some(Self::Digits),
            _ => None,
        }
    }

    fn expanded_len(self) -> usize {
        match self {
            Self::Ascii => 11,
            Self::Digits => 8,
        }
    }
}

/// A timecode to show: the fields of `hh:mm:ss:ff`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TcParts {
    pub hours: u8,
    pub minutes: u8,
    pub seconds: u8,
    pub frames: u8,
    pub drop_frame: bool,
}

/// What a profile's `feedback.timecode` describes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimecodeCarrier {
    /// The template in upper-case hex, tokens separated by one space.
    pub template: String,
    pub encoding: TcEncoding,
    /// The gap between two messages (20–1000 ms).
    pub min_interval_ms: u32,
}

/// The template split around its placeholder.
fn split(template: &str) -> Result<(Vec<u8>, Vec<u8>), String> {
    let tokens: Vec<&str> = template.split_whitespace().collect();
    if tokens.len() > MAX_TEMPLATE_TOKENS {
        return Err(format!("the template has more than {MAX_TEMPLATE_TOKENS} parts"));
    }
    let (Some(first), Some(last)) = (tokens.first(), tokens.last()) else { return Err("the template is empty".into()) };
    if !first.eq_ignore_ascii_case("F0") || !last.eq_ignore_ascii_case("F7") || tokens.len() < 3 {
        return Err("the template starts with F0 and ends with F7".into());
    }
    let (mut before, mut after) = (Vec::new(), Vec::new());
    let mut seen = false;
    for (i, token) in tokens.iter().enumerate() {
        if *token == PLACEHOLDER {
            if seen {
                return Err("the template has more than one {tc}".into());
            }
            seen = true;
            continue;
        }
        let byte = hex_byte(token).ok_or_else(|| format!("`{token}` is not a hex byte"))?;
        let edge = i == 0 || i + 1 == tokens.len();
        if !edge && byte >= 0x80 {
            return Err(format!("`{token}` is not a data byte (below 80)"));
        }
        if seen { after.push(byte) } else { before.push(byte) }
    }
    if !seen {
        return Err("the template has no {tc}".into());
    }
    Ok((before, after))
}

fn hex_byte(token: &str) -> Option<u8> {
    if token.len() != 2 || !token.is_ascii() {
        return None;
    }
    u8::from_str_radix(token, 16).ok()
}

impl TimecodeCarrier {
    /// Check and normalise a profile's description.
    pub fn new(template: &str, encoding: TcEncoding, min_interval_ms: u32) -> Result<Self, String> {
        let (before, after) = split(template)?;
        if before.len() + after.len() + encoding.expanded_len() > MAX_MESSAGE_BYTES {
            return Err(format!("the message is longer than {MAX_MESSAGE_BYTES} bytes"));
        }
        if !(MIN_INTERVAL_MS..=MAX_INTERVAL_MS).contains(&min_interval_ms) {
            return Err(format!("minIntervalMs is {MIN_INTERVAL_MS}–{MAX_INTERVAL_MS}"));
        }
        let normal: Vec<String> =
            template.split_whitespace().map(|t| if t == PLACEHOLDER { PLACEHOLDER.to_string() } else { t.to_ascii_uppercase() }).collect();
        Ok(Self { template: normal.join(" "), encoding, min_interval_ms })
    }

    /// The message that shows `parts`, or `None` for a field out of range or a template that no longer
    /// passes the check (a hand-edited preferences file).
    #[must_use]
    pub fn encode(&self, parts: &TcParts) -> Option<Msg> {
        if parts.hours > 99 || parts.minutes > 59 || parts.seconds > 59 || parts.frames > 99 {
            return None;
        }
        let (before, after) = split(&self.template).ok()?;
        let mut msg = before;
        match self.encoding {
            TcEncoding::Ascii => {
                for (i, n) in [parts.hours, parts.minutes, parts.seconds, parts.frames].into_iter().enumerate() {
                    msg.push(b'0' + n / 10);
                    msg.push(b'0' + n % 10);
                    if i < 3 {
                        msg.push(if i == 2 && parts.drop_frame { b';' } else { b':' });
                    }
                }
            }
            TcEncoding::Digits => {
                for n in [parts.hours, parts.minutes, parts.seconds, parts.frames] {
                    msg.push(n / 10);
                    msg.push(n % 10);
                }
            }
        }
        msg.extend(after);
        (msg.len() <= MAX_MESSAGE_BYTES).then_some(msg)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: &str = "F0 00 00 66 14 12 00 {tc} F7";
    fn parts(h: u8, m: u8, s: u8, f: u8, drop_frame: bool) -> TcParts {
        TcParts { hours: h, minutes: m, seconds: s, frames: f, drop_frame }
    }

    #[test]
    fn ascii_writes_the_eleven_characters_and_marks_drop_frame() {
        let c = TimecodeCarrier::new(T, TcEncoding::Ascii, 100).unwrap();
        let msg = c.encode(&parts(1, 2, 3, 4, false)).unwrap();
        assert_eq!(&msg[..7], &[0xf0, 0, 0, 0x66, 0x14, 0x12, 0]);
        assert_eq!(&msg[7..18], b"01:02:03:04");
        assert_eq!(*msg.last().unwrap(), 0xf7);
        assert_eq!(&c.encode(&parts(1, 2, 3, 4, true)).unwrap()[7..18], b"01:02:03;04");
    }

    #[test]
    fn digits_write_eight_values_in_order() {
        let c = TimecodeCarrier::new("f0 7e {tc} f7", TcEncoding::Digits, 20).unwrap();
        assert_eq!(c.template, "F0 7E {tc} F7", "normalised");
        assert_eq!(c.encode(&parts(23, 59, 58, 29, false)).unwrap(), [0xf0, 0x7e, 2, 3, 5, 9, 5, 8, 2, 9, 0xf7]);
        assert_eq!(c.encode(&parts(0, 0, 0, 0, false)).unwrap()[2..10], [0u8; 8]);
    }

    #[test]
    fn fields_out_of_range_give_nothing() {
        let c = TimecodeCarrier::new(T, TcEncoding::Ascii, 100).unwrap();
        for p in [parts(100, 0, 0, 0, false), parts(0, 60, 0, 0, false), parts(0, 0, 60, 0, false), parts(0, 0, 0, 100, false)] {
            assert_eq!(c.encode(&p), None);
        }
        assert!(c.encode(&parts(99, 59, 59, 99, false)).is_some(), "the largest value");
    }

    #[test]
    fn bad_templates_are_refused_with_a_reason() {
        for bad in ["", "F0 F7", "F0 {tc}", "00 {tc} F7", "F0 {tc} {tc} F7", "F0 00 F7", "F0 80 {tc} F7", "F0 0 {tc} F7", "F0 GG {tc} F7", "F0 {TC} F7"] {
            assert!(TimecodeCarrier::new(bad, TcEncoding::Ascii, 100).is_err(), "{bad:?}");
        }
        let long = format!("F0 {} {{tc}} F7", vec!["01"; 60].join(" "));
        assert!(TimecodeCarrier::new(&long, TcEncoding::Ascii, 100).is_err(), "more than 64 bytes once expanded");
        let many = format!("F0 {} {{tc}} F7", vec!["01"; 70].join(" "));
        assert!(TimecodeCarrier::new(&many, TcEncoding::Digits, 100).is_err(), "too many parts");
    }

    #[test]
    fn the_interval_is_bounded() {
        assert!(TimecodeCarrier::new(T, TcEncoding::Ascii, 19).is_err());
        assert!(TimecodeCarrier::new(T, TcEncoding::Ascii, 1001).is_err());
        assert!(TimecodeCarrier::new(T, TcEncoding::Ascii, 20).is_ok());
        assert!(TimecodeCarrier::new(T, TcEncoding::Ascii, 1000).is_ok());
    }

    #[test]
    fn a_hand_edited_template_encodes_nothing_instead_of_panicking() {
        let c = TimecodeCarrier { template: "garbage".into(), encoding: TcEncoding::Ascii, min_interval_ms: 100 };
        assert_eq!(c.encode(&parts(0, 0, 0, 0, false)), None);
        assert_eq!(TcEncoding::parse("ascii"), Some(TcEncoding::Ascii));
        assert_eq!(TcEncoding::parse("bcd"), None);
    }
}
