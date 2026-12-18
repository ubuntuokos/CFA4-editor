//! The TLX items and their JSON reading and writing.

use crate::{MAX_JSON_BYTES, TlxError, err};
use serde_json::{Map, Value};

/// Attributes of an item or items of a label that this crate does not know (kept as they were).
pub type Extra = Map<String, Value>;

/// A rational with `int32` parts (the `rationalType` of the schema); the denominator is not 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rational {
    pub num: i32,
    pub den: i32,
}

/// `TLXptpTimestamp`: creation time of the label (PTP seconds and nanoseconds).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PtpTimestamp {
    /// Seconds, below 2^48.
    pub seconds: u64,
    /// Nanoseconds, below 10^9.
    pub nanos: u32,
    /// Local time offset in seconds (`int32`, as ST 2059-2).
    pub local_offset: Option<i32>,
    pub is_leap_second: Option<bool>,
    pub extra: Extra,
}

/// `TLXmediaCount`: index of the media unit in a sequence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MediaCount {
    /// 0 to 10^15 - 1.
    pub count: i64,
    /// Units per second (the numerator is at least 1).
    pub rate: Option<Rational>,
    pub extra: Extra,
}

/// `TLXmediaUnitInterval`: seconds in one media unit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MediaUnitInterval {
    pub interval: Rational,
    pub extra: Extra,
}

/// `TLXuniqueSourceID`: a lower-case UUID that is not the nil UUID.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UniqueSourceId {
    pub source_id: String,
    pub extra: Extra,
}

/// `TLXsourceName`: 1 to 40 characters.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceName {
    pub name: String,
    pub extra: Extra,
}

/// `TLXst12`: the content of an ST 12 time and control code.
///
/// Hex strings are lower case. `time_address` is hours, minutes, seconds, frames. The frames
/// field is below the `modulus` (below 30 when there is none), see [`crate::convert`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct St12 {
    pub time_address: [u32; 4],
    pub drop_frame: Option<bool>,
    pub color_frame: Option<bool>,
    pub field_mark: Option<bool>,
    /// Eight hex digits.
    pub binary_groups: Option<String>,
    /// One hex digit, 0 to 7.
    pub bg_flags: Option<String>,
    /// ST 12-3 sub-frame, two hex digits, 00 to 1f.
    pub sub_frame: Option<String>,
    /// "24", "25", "30", "48", "50", "60", "72", "96", "100", "120 (24x5)" or "120 (30x4)".
    pub modulus: Option<String>,
    pub dbb1: Option<String>,
    pub dbb2: Option<String>,
    pub extra: Extra,
}

/// A time label: at least one known item.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tlx {
    pub ptp_timestamp: Option<PtpTimestamp>,
    pub media_count: Option<MediaCount>,
    pub media_unit_interval: Option<MediaUnitInterval>,
    pub unique_source_id: Option<UniqueSourceId>,
    pub source_name: Option<SourceName>,
    pub st12: Option<St12>,
    /// Items this crate does not know.
    pub extra: Extra,
}

const MODULI: [&str; 11] = ["24", "25", "30", "48", "50", "60", "72", "96", "100", "120 (24x5)", "120 (30x4)"];
const KNOWN_ITEMS: [&str; 6] = ["TLXptpTimestamp", "TLXmediaCount", "TLXmediaUnitInterval", "TLXuniqueSourceID", "TLXsourceName", "TLXst12"];

/// The frame count of a modulus ("120 (30x4)" is 120).
pub(crate) fn modulus_base(m: &str) -> Option<u32> {
    if !MODULI.contains(&m) {
        return None;
    }
    m.split(' ').next()?.parse().ok()
}

// ---- reading ------------------------------------------------------------------------------

fn object<'a>(v: &'a Value, what: &str) -> Result<&'a Map<String, Value>, TlxError> {
    match v.as_object() {
        Some(o) => Ok(o),
        None => err(format!("{what}: not an object")),
    }
}

/// An integer in `lo..=hi`; JSON numbers such as `3.0` count as integers, like JSON Schema.
fn int(v: &Value, what: &str, lo: i64, hi: i64) -> Result<i64, TlxError> {
    let n: i128 = match v {
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                i128::from(i)
            } else if let Some(u) = n.as_u64() {
                i128::from(u)
            } else if let Some(f) = n.as_f64().filter(|f| f.is_finite() && f.fract() == 0.0 && f.abs() < 1e18) {
                f as i128
            } else {
                return err(format!("{what}: not an integer"));
            }
        }
        _ => return err(format!("{what}: not an integer")),
    };
    if n < i128::from(lo) || n > i128::from(hi) {
        return err(format!("{what}: {n} outside {lo}..={hi}"));
    }
    Ok(n as i64)
}

fn boolean(v: &Value, what: &str) -> Result<bool, TlxError> {
    match v.as_bool() {
        Some(b) => Ok(b),
        None => err(format!("{what}: not a boolean")),
    }
}

fn hex(v: &Value, what: &str, min: usize, max: usize) -> Result<String, TlxError> {
    let Some(s) = v.as_str() else { return err(format!("{what}: not a string")) };
    let n = s.chars().count();
    if n < min || n > max || !s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
        return err(format!("{what}: not {min}..={max} lower-case hex digits"));
    }
    Ok(s.to_string())
}

fn rational(v: &Value, what: &str) -> Result<Rational, TlxError> {
    let Some(a) = v.as_array() else { return err(format!("{what}: not an array")) };
    if a.len() != 2 {
        return err(format!("{what}: needs numerator and denominator"));
    }
    let num = int(&a[0], what, i64::from(i32::MIN), i64::from(i32::MAX))? as i32;
    let den = int(&a[1], what, i64::from(i32::MIN), i64::from(i32::MAX))? as i32;
    if den == 0 {
        return err(format!("{what}: denominator is 0"));
    }
    Ok(Rational { num, den })
}

fn extras(o: &Map<String, Value>, known: &[&str]) -> Extra {
    o.iter().filter(|(k, _)| !known.contains(&k.as_str())).map(|(k, v)| (k.clone(), v.clone())).collect()
}

impl PtpTimestamp {
    fn from_value(v: &Value) -> Result<Self, TlxError> {
        let o = object(v, "TLXptpTimestamp")?;
        let Some(t) = o.get("ptpTime").and_then(Value::as_array).filter(|t| t.len() == 2) else {
            return err("TLXptpTimestamp: ptpTime must be [seconds, nanoseconds]");
        };
        Ok(PtpTimestamp {
            seconds: int(&t[0], "ptpTime seconds", 0, (1i64 << 48) - 1)? as u64,
            nanos: int(&t[1], "ptpTime nanoseconds", 0, 999_999_999)? as u32,
            local_offset: o.get("localOffset").map(|x| int(x, "localOffset", i64::from(i32::MIN), i64::from(i32::MAX)).map(|n| n as i32)).transpose()?,
            is_leap_second: o.get("isLeapSecond").map(|x| boolean(x, "isLeapSecond")).transpose()?,
            extra: extras(o, &["ptpTime", "localOffset", "isLeapSecond"]),
        })
    }

    fn to_value(&self) -> Value {
        let mut o = Map::new();
        o.insert("ptpTime".into(), Value::from(vec![Value::from(self.seconds), Value::from(self.nanos)]));
        put(&mut o, "localOffset", self.local_offset.map(Value::from));
        put(&mut o, "isLeapSecond", self.is_leap_second.map(Value::from));
        merge(o, &self.extra)
    }
}

impl MediaCount {
    fn from_value(v: &Value) -> Result<Self, TlxError> {
        let o = object(v, "TLXmediaCount")?;
        let Some(c) = o.get("count") else { return err("TLXmediaCount: count is missing") };
        let rate = o.get("rate").map(|r| rational(r, "TLXmediaCount rate")).transpose()?;
        if rate.is_some_and(|r| r.num < 1) {
            return err("TLXmediaCount: the rate numerator must be at least 1");
        }
        Ok(MediaCount { count: int(c, "count", 0, 999_999_999_999_999)?, rate, extra: extras(o, &["count", "rate"]) })
    }

    fn to_value(&self) -> Value {
        let mut o = Map::new();
        o.insert("count".into(), Value::from(self.count));
        put(&mut o, "rate", self.rate.map(rat_value));
        merge(o, &self.extra)
    }
}

impl MediaUnitInterval {
    fn from_value(v: &Value) -> Result<Self, TlxError> {
        let o = object(v, "TLXmediaUnitInterval")?;
        let Some(i) = o.get("interval") else { return err("TLXmediaUnitInterval: interval is missing") };
        Ok(MediaUnitInterval { interval: rational(i, "interval")?, extra: extras(o, &["interval"]) })
    }

    fn to_value(&self) -> Value {
        let mut o = Map::new();
        o.insert("interval".into(), rat_value(self.interval));
        merge(o, &self.extra)
    }
}

impl UniqueSourceId {
    fn from_value(v: &Value) -> Result<Self, TlxError> {
        let o = object(v, "TLXuniqueSourceID")?;
        let Some(s) = o.get("sourceID").and_then(Value::as_str) else { return err("TLXuniqueSourceID: sourceID must be a string") };
        let b = s.as_bytes();
        let shape = b.len() == 36
            && b.iter().enumerate().all(|(i, c)| if matches!(i, 8 | 13 | 18 | 23) { *c == b'-' } else { c.is_ascii_digit() || (b'a'..=b'f').contains(c) });
        if !shape {
            return err("TLXuniqueSourceID: not a lower-case UUID");
        }
        if s.bytes().all(|c| c == b'0' || c == b'-') {
            return err("TLXuniqueSourceID: the nil UUID is not a source");
        }
        Ok(UniqueSourceId { source_id: s.to_string(), extra: extras(o, &["sourceID"]) })
    }

    fn to_value(&self) -> Value {
        let mut o = Map::new();
        o.insert("sourceID".into(), Value::from(self.source_id.clone()));
        merge(o, &self.extra)
    }
}

impl SourceName {
    fn from_value(v: &Value) -> Result<Self, TlxError> {
        let o = object(v, "TLXsourceName")?;
        let Some(s) = o.get("name").and_then(Value::as_str) else { return err("TLXsourceName: name must be a string") };
        let n = s.chars().count();
        if !(1..=40).contains(&n) {
            return err("TLXsourceName: name must be 1 to 40 characters");
        }
        Ok(SourceName { name: s.to_string(), extra: extras(o, &["name"]) })
    }

    fn to_value(&self) -> Value {
        let mut o = Map::new();
        o.insert("name".into(), Value::from(self.name.clone()));
        merge(o, &self.extra)
    }
}

impl St12 {
    fn from_value(v: &Value) -> Result<Self, TlxError> {
        let o = object(v, "TLXst12")?;
        let Some(t) = o.get("timeAddress").and_then(Value::as_array).filter(|t| t.len() == 4) else {
            return err("TLXst12: timeAddress must be [hours, minutes, seconds, frames]");
        };
        let modulus = match o.get("modulus") {
            None => None,
            Some(m) => match m.as_str().filter(|m| MODULI.contains(m)) {
                Some(m) => Some(m.to_string()),
                None => return err("TLXst12: unknown modulus"),
            },
        };
        let frame_limit = modulus.as_deref().and_then(modulus_base).unwrap_or(30);
        let time_address = [
            int(&t[0], "hours", 0, 23)? as u32,
            int(&t[1], "minutes", 0, 59)? as u32,
            int(&t[2], "seconds", 0, 59)? as u32,
            int(&t[3], "frames", 0, i64::from(frame_limit) - 1)? as u32,
        ];
        let bg_flags = match o.get("bgFlags") {
            None => None,
            Some(x) => {
                let s = hex(x, "bgFlags", 1, 1)?;
                if !matches!(s.as_bytes().first(), Some(b'0'..=b'7')) {
                    return err("TLXst12: bgFlags must be 0 to 7");
                }
                Some(s)
            }
        };
        Ok(St12 {
            time_address,
            drop_frame: o.get("dropFrame").map(|x| boolean(x, "dropFrame")).transpose()?,
            color_frame: o.get("colorFrame").map(|x| boolean(x, "colorFrame")).transpose()?,
            field_mark: o.get("fieldMark").map(|x| boolean(x, "fieldMark")).transpose()?,
            binary_groups: o.get("binaryGroups").map(|x| hex(x, "binaryGroups", 8, 8)).transpose()?,
            bg_flags,
            sub_frame: match o.get("subFrame").map(|x| hex(x, "subFrame", 2, 2)).transpose()? {
                Some(f) if u8::from_str_radix(&f, 16).map_or(true, |n| n > 0x1f) => return err("TLXst12: subFrame must be 00 to 1f"),
                f => f,
            },
            modulus,
            dbb1: o.get("DBB1").map(|x| hex(x, "DBB1", 2, 2)).transpose()?,
            dbb2: o.get("DBB2").map(|x| hex(x, "DBB2", 2, 2)).transpose()?,
            extra: extras(o, &["timeAddress", "dropFrame", "colorFrame", "fieldMark", "binaryGroups", "bgFlags", "subFrame", "modulus", "DBB1", "DBB2"]),
        })
    }

    fn to_value(&self) -> Value {
        let mut o = Map::new();
        o.insert("timeAddress".into(), Value::from(self.time_address.iter().map(|n| Value::from(*n)).collect::<Vec<_>>()));
        put(&mut o, "dropFrame", self.drop_frame.map(Value::from));
        put(&mut o, "colorFrame", self.color_frame.map(Value::from));
        put(&mut o, "fieldMark", self.field_mark.map(Value::from));
        put(&mut o, "binaryGroups", self.binary_groups.clone().map(Value::from));
        put(&mut o, "bgFlags", self.bg_flags.clone().map(Value::from));
        put(&mut o, "subFrame", self.sub_frame.clone().map(Value::from));
        put(&mut o, "modulus", self.modulus.clone().map(Value::from));
        put(&mut o, "DBB1", self.dbb1.clone().map(Value::from));
        put(&mut o, "DBB2", self.dbb2.clone().map(Value::from));
        merge(o, &self.extra)
    }
}

fn rat_value(r: Rational) -> Value {
    Value::from(vec![Value::from(r.num), Value::from(r.den)])
}

fn put(o: &mut Map<String, Value>, key: &str, v: Option<Value>) {
    if let Some(v) = v {
        o.insert(key.into(), v);
    }
}

/// Known attributes win over extras of the same name.
fn merge(mut o: Map<String, Value>, extra: &Extra) -> Value {
    for (k, v) in extra {
        o.entry(k.clone()).or_insert_with(|| v.clone());
    }
    Value::Object(o)
}

impl Tlx {
    /// Reads a label from a JSON value: an object with at least one known item.
    pub fn from_value(v: &Value) -> Result<Tlx, TlxError> {
        let o = object(v, "TLX")?;
        if !KNOWN_ITEMS.iter().any(|k| o.contains_key(*k)) {
            return err("TLX: no known item (TLXptpTimestamp, TLXmediaCount, TLXmediaUnitInterval, TLXuniqueSourceID, TLXsourceName or TLXst12)");
        }
        Ok(Tlx {
            ptp_timestamp: o.get("TLXptpTimestamp").map(PtpTimestamp::from_value).transpose()?,
            media_count: o.get("TLXmediaCount").map(MediaCount::from_value).transpose()?,
            media_unit_interval: o.get("TLXmediaUnitInterval").map(MediaUnitInterval::from_value).transpose()?,
            unique_source_id: o.get("TLXuniqueSourceID").map(UniqueSourceId::from_value).transpose()?,
            source_name: o.get("TLXsourceName").map(SourceName::from_value).transpose()?,
            st12: o.get("TLXst12").map(St12::from_value).transpose()?,
            extra: extras(o, &KNOWN_ITEMS),
        })
    }

    /// Reads a label from JSON text (at most [`MAX_JSON_BYTES`]).
    pub fn from_json(text: &str) -> Result<Tlx, TlxError> {
        if text.len() > MAX_JSON_BYTES {
            return err("TLX: JSON text too large");
        }
        match serde_json::from_str::<Value>(text) {
            Ok(v) => Tlx::from_value(&v),
            Err(e) => err(format!("TLX: invalid JSON: {e}")),
        }
    }

    /// The label as a JSON value.
    pub fn to_value(&self) -> Value {
        let mut o = Map::new();
        put(&mut o, "TLXptpTimestamp", self.ptp_timestamp.as_ref().map(PtpTimestamp::to_value));
        put(&mut o, "TLXmediaCount", self.media_count.as_ref().map(MediaCount::to_value));
        put(&mut o, "TLXmediaUnitInterval", self.media_unit_interval.as_ref().map(MediaUnitInterval::to_value));
        put(&mut o, "TLXuniqueSourceID", self.unique_source_id.as_ref().map(UniqueSourceId::to_value));
        put(&mut o, "TLXsourceName", self.source_name.as_ref().map(SourceName::to_value));
        put(&mut o, "TLXst12", self.st12.as_ref().map(St12::to_value));
        merge(o, &self.extra)
    }

    /// The label as compact JSON text.
    pub fn to_json(&self) -> String {
        self.to_value().to_string()
    }

    /// Whether no known item is set (such a label cannot be written as valid TLX).
    pub fn is_empty(&self) -> bool {
        self.ptp_timestamp.is_none()
            && self.media_count.is_none()
            && self.media_unit_interval.is_none()
            && self.unique_source_id.is_none()
            && self.source_name.is_none()
            && self.st12.is_none()
    }
}
