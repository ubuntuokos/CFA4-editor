//! The AFD of a recording, frame by frame, as change points (CFA4-DECKLINK-001 F3.4.2–F3.4.3).
//!
//! [`AfdTrack`] is pure: it gets, per frame, the ancillary packets of the frame and keeps only
//! where the AFD state changes. "No packet" is a state of its own (it is never silently carried
//! over from the frame before). The side file `<media>.afd.json` (`cfa4-afd-track/1`) is the track
//! as JSON; reading it is bounded and total.

use cfa4_anc::AncPacket;
use serde::{Deserialize, Serialize};

use crate::anc::{AfdPacket, from_packet, to_packet};
use crate::{Afd, AfdError, BarData};

/// Schema name of the side file.
pub const SCHEMA: &str = "cfa4-afd-track/1";
/// Most change points kept; later changes are counted in `dropped_changes` and `truncated` is set.
pub const MAX_CHANGES: usize = 65_536;
/// Largest side file read (8 MiB).
pub const MAX_JSON_BYTES: usize = 8 * 1024 * 1024;

/// The state of one frame: a packet, or none.
pub type State = Option<AfdPacket>;

/// Where the state changes: from `frame` on the state is `state` (until the next change).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Change {
    pub frame: u64,
    pub state: State,
}

/// Counters of what was odd in the stream (none of it is an error of the recording).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Counters {
    /// A second AFD packet in the same field (the first one counts).
    pub duplicates: u64,
    /// The second field's packet differs from the first field's.
    pub field_mismatch: u64,
    /// AFD packets that could not be read (wrong data count, reserved bits, bad bar data).
    pub invalid: u64,
    /// Packets accepted with a non-zero reserved word.
    pub reserved_nonzero: u64,
    /// Changes beyond [`MAX_CHANGES`] that were not kept.
    pub dropped_changes: u64,
}

/// The AFD track of a recording.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AfdTrack {
    changes: Vec<Change>,
    counters: Counters,
    /// Frames pushed so far.
    frames: u64,
    /// The state of the last frame pushed (also when its change point was not kept).
    last: Option<State>,
}

impl AfdTrack {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds the packets of frame `frame` (frames must come in rising order; a frame the device
    /// dropped is not pushed, and the state before it stays). For an interlaced picture
    /// `second_field_from_line` is the first line of the second field: the first field's packet
    /// is the frame's state and a different second-field packet is counted as a mismatch.
    /// Packets that are not AFD packets are ignored.
    pub fn push<'a>(&mut self, frame: u64, packets: impl IntoIterator<Item = &'a AncPacket>, second_field_from_line: Option<u16>) {
        let mut first: State = None;
        let mut second: State = None;
        for p in packets {
            let read = match from_packet(p) {
                Ok(Some(r)) => r,
                Ok(None) => continue,
                Err(_) => {
                    self.counters.invalid += 1;
                    continue;
                }
            };
            if read.reserved_nonzero {
                self.counters.reserved_nonzero += 1;
            }
            let in_second = second_field_from_line.is_some_and(|l| p.location.line >= l && p.location.line != 0);
            let slot = if in_second { &mut second } else { &mut first };
            if slot.is_some() {
                self.counters.duplicates += 1;
            } else {
                *slot = Some(read.packet);
            }
        }
        if second.is_some() && first.is_some() && first != second {
            self.counters.field_mismatch += 1;
        }
        // the first field's packet is the frame's; a frame with only a second-field packet takes it
        self.set(frame, first.or(second));
        self.frames = self.frames.max(frame.saturating_add(1));
    }

    fn set(&mut self, frame: u64, state: State) {
        if self.last == Some(state) {
            return;
        }
        self.last = Some(state);
        if self.changes.len() >= MAX_CHANGES {
            self.counters.dropped_changes += 1;
            return;
        }
        self.changes.push(Change { frame, state });
    }

    /// The change points.
    pub fn changes(&self) -> &[Change] {
        &self.changes
    }

    pub fn counters(&self) -> Counters {
        self.counters
    }

    /// Frames up to the last one pushed.
    pub fn frames(&self) -> u64 {
        self.frames
    }

    /// The change points beyond [`MAX_CHANGES`] were not kept.
    pub fn truncated(&self) -> bool {
        self.counters.dropped_changes > 0
    }

    /// True when no frame ever carried an AFD packet (a recording without AFD).
    pub fn is_empty(&self) -> bool {
        self.changes.iter().all(|c| c.state.is_none())
    }

    /// The state of `frame` (`None` before the first change point and where there is no packet).
    pub fn state_at(&self, frame: u64) -> State {
        let i = self.changes.partition_point(|c| c.frame <= frame);
        i.checked_sub(1).and_then(|i| self.changes.get(i)).and_then(|c| c.state)
    }

    /// A short, language-independent value for the clip metadata: the codes in order of first
    /// appearance (at most four, then `…`) and the coded frame aspect of the first packet, for
    /// example `10 · 16:9` or `10/8/10 · 4:3`. Empty when no frame carried a packet.
    pub fn summary(&self) -> String {
        let mut codes: Vec<u8> = Vec::new();
        let mut more = false;
        let mut wide = None;
        for p in self.changes.iter().filter_map(|c| c.state) {
            wide.get_or_insert(p.afd.wide);
            if codes.last() != Some(&p.afd.code.bits()) {
                if codes.len() == 4 {
                    more = true;
                    break;
                }
                codes.push(p.afd.code.bits());
            }
        }
        let Some(wide) = wide else { return String::new() };
        let list: Vec<String> = codes.iter().map(u8::to_string).collect();
        format!("{}{} · {}", list.join("/"), if more { "…" } else { "" }, if wide { "16:9" } else { "4:3" })
    }

    /// The side file: `cfa4-afd-track/1` JSON. `rate` is the frame rate of the recording
    /// (numerator, denominator).
    pub fn to_json(&self, rate: (u32, u32)) -> String {
        let file = File {
            schema: SCHEMA.to_string(),
            frames: self.frames,
            rate_num: rate.0,
            rate_den: rate.1,
            changes: self.changes.iter().map(JsonChange::from).collect(),
            counters: self.counters,
            truncated: self.truncated(),
        };
        serde_json::to_string(&file).unwrap_or_default()
    }

    /// Reads a side file. At most [`MAX_JSON_BYTES`]; a wrong schema, disordered change points
    /// or an AFD/bar value that cannot be read is an error. Returns the track and the frame rate.
    pub fn from_json(bytes: &[u8]) -> Result<(AfdTrack, (u32, u32)), TrackError> {
        if bytes.len() > MAX_JSON_BYTES {
            return Err(TrackError::TooLarge(bytes.len()));
        }
        let file: File = serde_json::from_slice(bytes).map_err(|e| TrackError::Json(e.to_string()))?;
        if file.schema != SCHEMA {
            return Err(TrackError::Schema(file.schema));
        }
        if file.changes.len() > MAX_CHANGES {
            return Err(TrackError::TooManyChanges(file.changes.len()));
        }
        let mut changes: Vec<Change> = Vec::with_capacity(file.changes.len());
        for c in &file.changes {
            if changes.last().is_some_and(|l| l.frame >= c.frame) || c.frame >= file.frames.max(1) {
                return Err(TrackError::Order(c.frame));
            }
            changes.push(Change { frame: c.frame, state: c.state()? });
        }
        let last = changes.last().map(|c| c.state);
        Ok((AfdTrack { changes, counters: file.counters, frames: file.frames, last }, (file.rate_num, file.rate_den)))
    }
}

/// Why a side file could not be read.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum TrackError {
    #[error("AFD side file of {0} bytes is larger than the limit")]
    TooLarge(usize),
    #[error("AFD side file is not valid JSON: {0}")]
    Json(String),
    #[error("AFD side file has the unknown schema \"{0}\"")]
    Schema(String),
    #[error("AFD side file has {0} change points")]
    TooManyChanges(usize),
    #[error("AFD side file change point at frame {0} is out of order or past the end")]
    Order(u64),
    #[error(transparent)]
    Value(#[from] AfdError),
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct File {
    schema: String,
    frames: u64,
    rate_num: u32,
    rate_den: u32,
    changes: Vec<JsonChange>,
    #[serde(default)]
    counters: Counters,
    #[serde(default)]
    truncated: bool,
}

/// One change point: `afd` is the information byte and `bars` the five Bar Data bytes; both are
/// absent for "no packet".
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct JsonChange {
    frame: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    afd: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    bars: Option<[u8; 5]>,
}

impl From<&Change> for JsonChange {
    fn from(c: &Change) -> Self {
        match c.state {
            None => JsonChange { frame: c.frame, afd: None, bars: None },
            Some(p) => JsonChange { frame: c.frame, afd: Some(p.afd.to_byte()), bars: Some(p.bars.to_bytes().unwrap_or([0; 5])) },
        }
    }
}

impl JsonChange {
    fn state(&self) -> Result<State, AfdError> {
        match (self.afd, self.bars) {
            (None, _) => Ok(None),
            (Some(a), bars) => Ok(Some(AfdPacket { afd: Afd::from_byte(a)?, bars: BarData::from_bytes(&bars.unwrap_or([0; 5]))? })),
        }
    }
}

/// The packet of a state, for writing it back to an output (F3.6).
pub fn state_packet(state: State, location: cfa4_anc::AncLocation) -> Option<AncPacket> {
    state.and_then(|p| to_packet(p, location).ok())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AfdCode;
    use cfa4_anc::AncLocation;

    fn pkt(code: u8, wide: bool, line: u16) -> AncPacket {
        let p = AfdPacket { afd: Afd::new(AfdCode::new(code).unwrap(), wide), bars: BarData::None };
        to_packet(p, AncLocation { line, ..Default::default() }).unwrap()
    }

    /// 10 → 8 → 10 at frames 0, 250, 500, with a stretch without packets and gaps of frames the
    /// device dropped (not pushed).
    #[test]
    fn a_known_sequence_gives_the_expected_change_points() {
        let mut t = AfdTrack::new();
        let (a, b) = (pkt(10, true, 9), pkt(8, true, 9));
        for f in 0..1000u64 {
            if f % 97 == 5 {
                continue; // dropped by the device
            }
            match f {
                0..=249 => t.push(f, [&a], None),
                250..=399 => t.push(f, [&b], None),
                400..=449 => t.push(f, [], None), // no packet
                450..=499 => t.push(f, [&b], None),
                _ => t.push(f, [&a], None),
            }
        }
        let want: Vec<(u64, Option<u8>)> = vec![(0, Some(10)), (250, Some(8)), (400, None), (450, Some(8)), (500, Some(10))];
        let got: Vec<(u64, Option<u8>)> = t.changes().iter().map(|c| (c.frame, c.state.map(|p| p.afd.code.bits()))).collect();
        assert_eq!(got, want);
        assert_eq!(t.frames(), 1000);
        assert_eq!(t.state_at(420), None);
        assert_eq!(t.state_at(499).map(|p| p.afd.code.bits()), Some(8));
        assert_eq!(t.summary(), "10/8/10 · 16:9");
        assert_eq!(t.counters(), Counters::default());
    }

    #[test]
    fn fields_duplicates_and_bad_packets_are_counted() {
        let mut t = AfdTrack::new();
        let (a, b) = (pkt(10, true, 9), pkt(8, true, 572));
        t.push(0, [&a, &b], Some(563)); // second field differs
        t.push(1, [&a, &a], Some(563)); // two packets in one field
        let bad = AncPacket::new(0x41, 0x05, AncLocation::default(), vec![0xFF; 8]).unwrap();
        let other = AncPacket::new(0x61, 0x01, AncLocation::default(), vec![1]).unwrap();
        t.push(2, [&bad, &other], None);
        let c = t.counters();
        assert_eq!((c.field_mismatch, c.duplicates, c.invalid), (1, 1, 1));
        assert_eq!(t.state_at(0).map(|p| p.afd.code.bits()), Some(10));
        assert_eq!(t.state_at(2), None);
    }

    #[test]
    fn the_change_list_is_bounded() {
        let mut t = AfdTrack::new();
        let (a, b) = (pkt(10, true, 9), pkt(8, true, 9));
        for f in 0..100_000u64 {
            t.push(f, [if f % 2 == 0 { &a } else { &b }], None);
        }
        assert_eq!(t.changes().len(), MAX_CHANGES);
        assert!(t.truncated());
        assert_eq!(t.counters().dropped_changes, 100_000 - MAX_CHANGES as u64);
        assert!(t.to_json((25, 1)).len() < MAX_JSON_BYTES);
    }

    #[test]
    fn the_side_file_round_trips() {
        let mut t = AfdTrack::new();
        let with_bars = to_packet(
            AfdPacket { afd: Afd::new(AfdCode::new(4).unwrap(), false), bars: BarData::TopBottom { top_end: 20, bottom_start: 1060 } },
            AncLocation::default(),
        )
        .unwrap();
        t.push(0, [&pkt(10, true, 9)], None);
        t.push(7, [&with_bars], None);
        t.push(9, [], None);
        let json = t.to_json((30000, 1001));
        let (back, rate) = AfdTrack::from_json(json.as_bytes()).unwrap();
        assert_eq!((back.changes(), rate), (t.changes(), (30000, 1001)));
        assert_eq!(back.frames(), t.frames());
    }

    #[test]
    fn hostile_side_files_are_errors_not_panics() {
        let mut t = AfdTrack::new();
        t.push(0, [&pkt(10, true, 9)], None);
        t.push(5, [&pkt(8, true, 9)], None);
        let good = t.to_json((25, 1));
        assert!(AfdTrack::from_json(good.as_bytes()).is_ok());
        for cut in (0..good.len()).step_by(3) {
            assert!(AfdTrack::from_json(&good.as_bytes()[..cut]).is_err(), "cut at {cut}");
        }
        assert!(matches!(AfdTrack::from_json(&vec![b' '; MAX_JSON_BYTES + 1]), Err(TrackError::TooLarge(_))));
        let wrong_schema = good.replace(SCHEMA, "cfa4-afd-track/9");
        assert!(matches!(AfdTrack::from_json(wrong_schema.as_bytes()), Err(TrackError::Schema(_))));
        let reserved_bit = good.replace("\"afd\":84", "\"afd\":255");
        assert!(matches!(AfdTrack::from_json(reserved_bit.as_bytes()), Err(TrackError::Value(_))));
        let disordered = good.replace("\"frame\":5", "\"frame\":0");
        assert!(matches!(AfdTrack::from_json(disordered.as_bytes()), Err(TrackError::Order(_))));
        for junk in ["", "[]", "null", "{}", "{\"schema\":1}", "\u{0}\u{1}"] {
            assert!(AfdTrack::from_json(junk.as_bytes()).is_err(), "{junk:?}");
        }
    }

    #[test]
    fn a_recording_without_afd_is_empty() {
        let mut t = AfdTrack::new();
        t.push(0, [], None);
        t.push(1, [], None);
        assert!(t.is_empty());
        assert_eq!(t.summary(), "");
    }
}
