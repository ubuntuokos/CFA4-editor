//! Resumable QC (TV-F1): the full decode of a long file is the slow part, and it runs stream by
//! stream. After each finished stream the run hands out a [`Checkpoint`] (JSON-serialisable); a
//! later run given that checkpoint skips the streams it already holds and decodes only the rest.
//!
//! A checkpoint belongs to one file: it carries the file's SHA-256 and size, and a run only trusts
//! it when both match the file being checked (and the decode setting is the same); otherwise it is
//! ignored and the run starts afresh. A stream is the unit: the stream that was cut off is decoded
//! again from its start.

use serde::{Deserialize, Serialize};

use crate::inspect::DecodeFacts;

pub const CHECKPOINT_SCHEMA: &str = "cfa4-qc-checkpoint/1";

/// What a run has finished so far.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Checkpoint {
    pub schema: String,
    pub sha256: String,
    pub bytes: u64,
    /// The video stream is decoded and analysed (its facts are in `decode`).
    pub video_done: bool,
    /// How many audio streams, in order, are decoded and analysed.
    pub audio_done: usize,
    pub decode: DecodeFacts,
}

impl Checkpoint {
    pub fn new(sha256: &str, bytes: u64) -> Self {
        Checkpoint { schema: CHECKPOINT_SCHEMA.into(), sha256: sha256.into(), bytes, video_done: false, audio_done: 0, decode: DecodeFacts::default() }
    }

    /// Does this checkpoint belong to the file with `sha256` and `bytes`?
    pub fn matches(&self, sha256: &str, bytes: u64) -> bool {
        self.schema == CHECKPOINT_SCHEMA && !sha256.is_empty() && self.sha256 == sha256 && self.bytes == bytes
    }

    pub fn to_json(&self) -> Result<String, crate::Error> {
        serde_json::to_string(self).map_err(|e| crate::Error::InvalidReport(format!("checkpoint: {e}")))
    }

    pub fn from_json(s: &str) -> Result<Checkpoint, crate::Error> {
        serde_json::from_str(s).map_err(|e| crate::Error::InvalidReport(format!("checkpoint: {e}")))
    }
}

/// `f64` that may be infinite or NaN (a level of digital silence is −∞ dB): kept as its bits,
/// because JSON has no infinity.
pub(crate) mod bits {
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(v: &f64, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_u64(v.to_bits())
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<f64, D::Error> {
        u64::deserialize(d).map(f64::from_bits)
    }
}

pub(crate) mod bits_vec {
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(v: &[f64], s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(v.iter().map(|x| x.to_bits()))
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<f64>, D::Error> {
        Vec::<u64>::deserialize(d).map(|v| v.into_iter().map(f64::from_bits).collect())
    }
}

/// Bytes as a hex string (a PNG as an array of numbers would be five times as long).
pub(crate) mod hex {
    use serde::{Deserialize, Deserializer, Serializer, de::Error};

    pub fn serialize<S: Serializer>(v: &[u8], s: S) -> Result<S::Ok, S::Error> {
        let mut out = String::with_capacity(v.len().saturating_mul(2));
        for b in v {
            out.push_str(&format!("{b:02x}"));
        }
        s.serialize_str(&out)
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<u8>, D::Error> {
        let t = String::deserialize(d)?;
        if t.len() % 2 != 0 {
            return Err(D::Error::custom("odd hex length"));
        }
        (0..t.len() / 2).map(|i| t.get(2 * i..2 * i + 2).and_then(|h| u8::from_str_radix(h, 16).ok()).ok_or_else(|| D::Error::custom("bad hex"))).collect()
    }
}
