//! DTS-UHD frame table of contents (ETSI TS 103 491 V1.2.1 clause 6.4): just enough of the FTOC
//! to tell a sync frame from a non-sync frame, to read the stream parameters a sync frame carries
//! (frame duration, sample rate, stream version) and to check the FTOC CRC. The audio and the
//! metadata chunks are never interpreted.
//!
//! Reading of the specification that the text leaves open, and what the code does about it:
//!
//! - The time stamp is coded with `UpdateCode(sync, 32)` (5.2.3.2). The text does not say whether
//!   it has a predefined sync-frame value. Read here as "none": a presence bit, then, when set,
//!   32 + 4 bits. The sample rate multiplier follows it, so a wrong reading shows up as an
//!   implausible rate, and such a frame is refused ([`Ftoc::parse`] error) instead of guessed.
//! - The pseudo-code that compares the CRC reads the stored word from `[size - 1]` and `[size]`,
//!   one byte beyond the FTOC, while it is computed over `size - 2` bytes. Read here as the
//!   big-endian word in the last two bytes of the FTOC payload. No real stream has verified it,
//!   so a CRC mismatch is a finding, never a reason to refuse a frame.

/// Sync word of a sync frame (6.4.4.1).
pub const SYNC: u32 = 0x4041_1BF2;
/// Sync word of a non-sync frame.
pub const NON_SYNC: u32 = 0x71C4_42E8;

/// Stream parameters, present in sync frames only (6.4.6).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StreamParams {
    /// `bFullChannelBasedMixFlag`: one channel-based presentation, no objects.
    pub full_channel_mix: bool,
    pub major: u8,
    pub minor: u8,
    /// Clock rate in Hz (32 000, 44 100 or 48 000).
    pub clock_rate: u32,
    /// Audio sampling rate in Hz: the clock rate times 1, 2, 4 or 8.
    pub sample_rate: u32,
    /// Audio samples per frame (frame duration in clock periods times the rate multiplier).
    pub samples: u32,
}

/// The FTOC of one frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ftoc {
    pub sync: bool,
    /// Size of the FTOC in bytes, from its sync word to its CRC word (6.4.4.3).
    pub payload_bytes: usize,
    pub params: Option<StreamParams>,
}

struct Bits<'a> {
    d: &'a [u8],
    pos: usize,
}

impl Bits<'_> {
    fn take(&mut self, n: usize) -> Option<u32> {
        let mut v = 0u32;
        for _ in 0..n {
            let byte = *self.d.get(self.pos / 8)?;
            v = (v << 1) | u32::from((byte >> (7 - self.pos % 8)) & 1);
            self.pos += 1;
        }
        Some(v)
    }

    /// `ExtractVarLenBitFields` (5.2.3.1): prefix 0 / 10 / 110 / 111, then a field whose width
    /// comes from `table`, added to the sum of `1 << table[k]` over the shorter entries.
    fn var_len(&mut self, table: [u32; 4]) -> Option<u32> {
        let mut index = 0;
        while index < 3 && self.take(1)? == 1 {
            index += 1;
        }
        let base: u32 = table[..index].iter().map(|&w| 1u32 << w).sum();
        Some(base + self.take(table[index] as usize)?)
    }
}

impl Ftoc {
    /// Read the FTOC at the start of a frame.
    pub fn parse(d: &[u8]) -> Result<Ftoc, &'static str> {
        let word = d.get(..4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]])).ok_or("shorter than a DTS-UHD sync word")?;
        let sync = match word {
            SYNC => true,
            NON_SYNC => false,
            _ => return Err("no DTS-UHD sync word"),
        };
        let mut r = Bits { d, pos: 32 };
        let payload_bytes = r.var_len([5, 8, 10, 12]).ok_or("truncated FTOC")? as usize + 1;
        if payload_bytes < 6 || payload_bytes > d.len() {
            return Err("FTOC size does not fit the frame");
        }
        if !sync {
            return Ok(Ftoc { sync, payload_bytes, params: None });
        }
        let full_channel_mix = r.take(1).ok_or("truncated FTOC")? == 1;
        let (major, minor) = if full_channel_mix {
            (2, 0)
        } else {
            let short = r.take(1).ok_or("truncated FTOC")? == 1;
            let bits = if short { 6 } else { 12 };
            let v = r.take(bits).ok_or("truncated FTOC")?;
            let half = bits / 2;
            ((v >> half) as u8 + 2, (v & ((1 << half) - 1)) as u8)
        };
        let base = match r.take(2).ok_or("truncated FTOC")? {
            0 => 512,
            1 => 480,
            2 => 384,
            _ => return Err("reserved DTS-UHD base duration"),
        };
        let multiplier = r.take(3).ok_or("truncated FTOC")? + 1;
        let clock_rate = match r.take(2).ok_or("truncated FTOC")? {
            0 => 32_000,
            1 => 44_100,
            2 => 48_000,
            _ => return Err("reserved DTS-UHD clock rate"),
        };
        // time stamp: presence bit, then 32 + 4 bits (see the module note)
        if r.take(1).ok_or("truncated FTOC")? == 1 {
            r.take(32).ok_or("truncated FTOC")?;
            r.take(4).ok_or("truncated FTOC")?;
        }
        let rate_mod = 1u32 << r.take(2).ok_or("truncated FTOC")?;
        Ok(Ftoc {
            sync,
            payload_bytes,
            params: Some(StreamParams {
                full_channel_mix,
                major,
                minor,
                clock_rate,
                sample_rate: clock_rate * rate_mod,
                samples: base * multiplier * rate_mod,
            }),
        })
    }

    /// Check the FTOC CRC. `full_channel_mix` is the flag of the last sync frame: such a stream
    /// carries the CRC in sync frames only (6.4.6.2). `None` when this frame has no CRC.
    pub fn crc_ok(&self, d: &[u8], full_channel_mix: bool) -> Option<bool> {
        if !self.sync && full_channel_mix {
            return None;
        }
        let body = d.get(..self.payload_bytes.checked_sub(2)?)?;
        let stored = d.get(self.payload_bytes - 2..self.payload_bytes)?;
        Some(crc16(body) == u16::from_be_bytes([stored[0], stored[1]]))
    }
}

/// CRC-16 of 6.3.8 / Table 6-9: polynomial 0x1021, register 0xFFFF at the start, most
/// significant bit first, no final inversion.
pub fn crc16(data: &[u8]) -> u16 {
    let mut crc = 0xFFFFu16;
    for &b in data {
        crc ^= u16::from(b) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 != 0 { (crc << 1) ^ 0x1021 } else { crc << 1 };
        }
    }
    crc
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Append `n` bits of `v` to a bit vector.
    pub(crate) fn put(bits: &mut Vec<bool>, v: u32, n: usize) {
        for i in (0..n).rev() {
            bits.push((v >> i) & 1 == 1);
        }
    }

    pub(crate) fn pack(bits: &[bool]) -> Vec<u8> {
        bits.chunks(8).map(|c| c.iter().enumerate().fold(0u8, |a, (i, &b)| a | (u8::from(b) << (7 - i)))).collect()
    }

    /// A sync frame: `full` mix flag, 48 kHz clock, 512 x `mult` base duration, rate multiplier
    /// `1 << rate_mod`, optional time stamp, an FTOC of `payload` bytes ending in a valid CRC.
    pub(crate) fn sync_frame(full: bool, mult: u32, rate_mod: u32, time_stamp: bool, payload: usize) -> Vec<u8> {
        let mut bits = Vec::new();
        put(&mut bits, SYNC, 32);
        // payload size - 1 in the first var-len class (5 bits), prefix 0
        put(&mut bits, 0, 1);
        put(&mut bits, (payload - 1) as u32, 5);
        put(&mut bits, u32::from(full), 1);
        if !full {
            put(&mut bits, 1, 1); // short revision number
            put(&mut bits, 0b001_010, 6); // major 2 + 1, minor 2
        }
        put(&mut bits, 0, 2); // base duration 512
        put(&mut bits, mult - 1, 3);
        put(&mut bits, 2, 2); // 48 kHz clock
        put(&mut bits, u32::from(time_stamp), 1);
        if time_stamp {
            put(&mut bits, 0x1234_5678, 32);
            put(&mut bits, 9, 4);
        }
        put(&mut bits, rate_mod, 2);
        let mut v = pack(&bits);
        v.resize(payload, 0);
        let crc = crc16(&v[..payload - 2]);
        v[payload - 2..].copy_from_slice(&crc.to_be_bytes());
        v.extend_from_slice(&[0xEE; 20]); // chunks
        v
    }

    #[test]
    fn crc16_check_value() {
        // CRC-16/CCITT-FALSE of "123456789"
        assert_eq!(crc16(b"123456789"), 0x29B1);
    }

    #[test]
    fn reads_a_sync_frame() {
        let f = sync_frame(false, 2, 0, true, 32);
        let t = Ftoc::parse(&f).unwrap();
        assert!(t.sync);
        assert_eq!(t.payload_bytes, 32);
        let p = t.params.unwrap();
        assert_eq!((p.full_channel_mix, p.major, p.minor), (false, 3, 2));
        assert_eq!((p.clock_rate, p.sample_rate, p.samples), (48_000, 48_000, 1024));
        assert_eq!(t.crc_ok(&f, false), Some(true));
    }

    #[test]
    fn full_channel_mix_and_rate_multiplier() {
        let f = sync_frame(true, 1, 1, false, 24);
        let p = Ftoc::parse(&f).unwrap().params.unwrap();
        assert_eq!((p.full_channel_mix, p.major, p.minor), (true, 2, 0));
        assert_eq!((p.sample_rate, p.samples), (96_000, 1024));
    }

    #[test]
    fn a_damaged_ftoc_fails_the_crc_but_still_parses() {
        let mut f = sync_frame(false, 1, 0, false, 32);
        f[20] ^= 0x40;
        let t = Ftoc::parse(&f).unwrap();
        assert_eq!(t.crc_ok(&f, false), Some(false));
    }

    #[test]
    fn non_sync_frames_carry_no_parameters() {
        let mut bits = Vec::new();
        put(&mut bits, NON_SYNC, 32);
        put(&mut bits, 0, 1);
        put(&mut bits, 15, 5);
        let mut f = pack(&bits);
        f.resize(40, 0);
        let t = Ftoc::parse(&f).unwrap();
        assert!(!t.sync && t.params.is_none());
        assert_eq!(t.crc_ok(&f, true), None, "a full-channel-mix stream has no CRC in non-sync frames");
        assert!(t.crc_ok(&f, false).is_some());
    }

    #[test]
    fn rubbish_is_refused() {
        assert!(Ftoc::parse(&[0x40, 0x41]).is_err());
        assert!(Ftoc::parse(&[0, 0, 0, 0, 0, 0, 0, 0]).is_err());
        let mut f = sync_frame(false, 1, 0, false, 32);
        f.truncate(16); // FTOC claims 32 bytes
        assert!(Ftoc::parse(&f).is_err());
        // reserved clock rate code 3
        let mut bits = Vec::new();
        put(&mut bits, SYNC, 32);
        put(&mut bits, 0, 1);
        put(&mut bits, 15, 5);
        put(&mut bits, 1, 1);
        put(&mut bits, 0, 2);
        put(&mut bits, 0, 3);
        put(&mut bits, 3, 2);
        let mut f = pack(&bits);
        f.resize(32, 0);
        assert!(Ftoc::parse(&f).is_err());
    }
}

#[cfg(test)]
mod index_tests {
    use super::tests::*;
    use super::*;
    use crate::audio_index::{AudioCodec, AudioIndexError, index_audio};

    fn non_sync() -> Vec<u8> {
        let mut bits = Vec::new();
        put(&mut bits, NON_SYNC, 32);
        put(&mut bits, 0, 1);
        put(&mut bits, 15, 5);
        let mut f = pack(&bits);
        f.resize(40, 0);
        f
    }

    #[test]
    fn only_sync_frames_are_entry_points_and_need_no_pre_roll() {
        let (s, n) = (sync_frame(false, 2, 0, false, 32), non_sync());
        let packets = [s.as_slice(), n.as_slice(), n.as_slice(), s.as_slice(), n.as_slice()];
        let index = index_audio(AudioCodec::DtsUhd, packets).unwrap();
        assert_eq!(index.units.iter().map(|u| u.entry).collect::<Vec<_>>(), [true, false, false, true, false]);
        assert!(index.units.iter().all(|u| u.samples == 1024), "a non-sync frame lasts as long as the sync frame before it");
        assert_eq!(index.configs.len(), 1);
        assert_eq!(index.copy_start(2), Some(0));
        assert_eq!(index.copy_start(4), Some(3));
    }

    #[test]
    fn a_stream_must_start_with_a_sync_frame() {
        let n = non_sync();
        assert_eq!(index_audio(AudioCodec::DtsUhd, [n.as_slice()]), Err(AudioIndexError::NoSyncFrame));
    }

    #[test]
    fn a_changed_rate_is_a_new_configuration() {
        let (a, b) = (sync_frame(false, 1, 0, false, 32), sync_frame(false, 1, 1, false, 32));
        let index = index_audio(AudioCodec::DtsUhd, [a.as_slice(), b.as_slice()]).unwrap();
        assert_eq!(index.configs.len(), 2);
        assert!(!index.one_config(0, 1));
    }
}
