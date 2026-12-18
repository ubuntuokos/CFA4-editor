//! High-frame-rate time code (SMPTE ST 12-3:2016, SZ-B of CFA4-SMPTE-GAP-003).
//!
//! ST 12-3 extends the ST 12-1 time code to the frame counts 72, 96, 100 and 120 (and 120 with
//! drop-frame compensation). The time address counts *super-frames* (24, 25 or 30 per second, so
//! the BCD digits stay ST 12-1 compatible) and a small *frame identifier* (sub-frame bits)
//! selects the frame inside the super-frame. This module is the 64-bit codeword (ST 12-3 §7,
//! Tables 2–4), the `DBB1`/`DBB2` bytes of the ancillary time code packet (§9.2) and the mapping of
//! the codeword to the 16 user data words (§9.3). The ST 291 packet itself (DID `60h`, SDID `61h`,
//! parity, checksum) belongs to `cfa4-anc`.
//!
//! Written from the public document's section numbers; no text of the standard is reproduced.
//! Every decode is total: a codeword with a reserved bit set, an out-of-range digit or a dropped
//! frame number is an [`HfrError`], never a panic.

use std::fmt;

/// The time code formats of ST 12-3 §6.1 (Table 1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HfrMode {
    /// 72 frames: 24 super-frames × 3.
    Fps72,
    /// 96 frames: 24 super-frames × 4.
    Fps96,
    /// 100 frames: 25 super-frames × 4.
    Fps100,
    /// 120 frames as 30 super-frames × 4, non-drop.
    Fps120,
    /// 120 frames as 30 super-frames × 4 with drop-frame compensation (§6.4.3).
    Fps120Drop,
    /// 120 frames as 24 super-frames × 5.
    Fps120By24,
}

/// Why a codeword or an address is not valid ST 12-3 time code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HfrError {
    /// An hour, minute, second or frame number is out of range for the mode.
    OutOfRange,
    /// A frame number that drop-frame counting omits (§6.4.3).
    DroppedFrame,
    /// A BCD digit above its allowed maximum (§7.2).
    BadDigit,
    /// A bit that the standard requires to be zero is set (§6.2, §7.2).
    ReservedBit,
    /// The drop-frame flag does not match the mode (§7.3).
    DropFlagMismatch,
    /// `DBB1`/`DBB2` do not name a supported format (§9.2).
    UnsupportedDbb,
}

impl fmt::Display for HfrError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            HfrError::OutOfRange => "time address out of range",
            HfrError::DroppedFrame => "frame number is dropped by drop-frame counting",
            HfrError::BadDigit => "BCD digit out of range",
            HfrError::ReservedBit => "reserved time code bit is set",
            HfrError::DropFlagMismatch => "drop-frame flag does not match the format",
            HfrError::UnsupportedDbb => "DBB1/DBB2 do not name an ST 12-3 format",
        })
    }
}

impl std::error::Error for HfrError {}

/// Codeword bit positions (Tables 2–4).
const B_DROP: u32 = 10;
const B_SUB2: u32 = 11;
const B_27: u32 = 27;
const B_43: u32 = 43;
const B_58: u32 = 58;
const B_59: u32 = 59;

impl HfrMode {
    /// Every format, for iteration.
    pub const ALL: [HfrMode; 6] = [HfrMode::Fps72, HfrMode::Fps96, HfrMode::Fps100, HfrMode::Fps120, HfrMode::Fps120Drop, HfrMode::Fps120By24];

    /// `N`, the frames per super-frame (§6.3).
    pub fn n(self) -> u8 {
        match self {
            HfrMode::Fps72 => 3,
            HfrMode::Fps96 | HfrMode::Fps100 | HfrMode::Fps120 | HfrMode::Fps120Drop => 4,
            HfrMode::Fps120By24 => 5,
        }
    }

    /// Super-frames per second (Table 1).
    pub fn superframe_count(self) -> u8 {
        match self {
            HfrMode::Fps72 | HfrMode::Fps96 | HfrMode::Fps120By24 => 24,
            HfrMode::Fps100 => 25,
            HfrMode::Fps120 | HfrMode::Fps120Drop => 30,
        }
    }

    /// Frames per timecode second.
    pub fn frame_count(self) -> u8 {
        self.n().saturating_mul(self.superframe_count())
    }

    /// Whether drop-frame compensation applies.
    pub fn is_drop(self) -> bool {
        self == HfrMode::Fps120Drop
    }

    /// `DBB2` (§9.2.2, Tables 6 and 7): super-frame count in bits 6–5, `N` in bits 4–0.
    pub fn dbb2(self) -> u8 {
        let sf = match self.superframe_count() {
            24 => 0b00,
            25 => 0b01,
            _ => 0b10,
        };
        (sf << 5) | (self.n() & 0x1F)
    }

    /// The mode a `DBB2` byte and the drop-frame flag of the codeword name.
    pub fn from_dbb2(dbb2: u8, drop_flag: bool) -> Result<HfrMode, HfrError> {
        if dbb2 & 0x80 != 0 {
            return Err(HfrError::ReservedBit);
        }
        let n = dbb2 & 0x1F;
        let mode = match ((dbb2 >> 5) & 0b11, n) {
            (0b00, 3) => HfrMode::Fps72,
            (0b00, 4) => HfrMode::Fps96,
            (0b00, 5) => HfrMode::Fps120By24,
            (0b01, 4) => HfrMode::Fps100,
            (0b10, 4) if drop_flag => HfrMode::Fps120Drop,
            (0b10, 4) => HfrMode::Fps120,
            _ => return Err(HfrError::UnsupportedDbb),
        };
        if drop_flag != mode.is_drop() {
            return Err(HfrError::DropFlagMismatch);
        }
        Ok(mode)
    }

    /// `DBB1` for bitstream number `stream` (0–15), §9.2.1; larger values use their low nibble.
    pub fn dbb1(stream: u8) -> u8 {
        0x80 | (stream & 0x0F)
    }

    /// The bit that carries sub-frame_1 .. sub-frame_3 (Tables 2 and 3), `None` where unused.
    fn sub_bits(self) -> (u32, u32, Option<u32>) {
        match self {
            HfrMode::Fps100 => (B_59, B_SUB2, None),
            HfrMode::Fps120By24 => (B_27, B_SUB2, Some(B_43)),
            _ => (B_27, B_SUB2, None),
        }
    }

    /// Bits that must be zero in a codeword of this mode (§6.2).
    fn zero_bits(self) -> u64 {
        let bit = |b: u32| 1u64 << b;
        match self {
            HfrMode::Fps100 => bit(B_27) | bit(B_43) | bit(B_58),
            HfrMode::Fps120By24 => bit(B_58) | bit(B_59),
            _ => bit(B_43) | bit(B_58) | bit(B_59),
        }
    }
}

/// A high-frame-rate time address.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct HfrTimecode {
    pub mode: HfrMode,
    pub hours: u8,
    pub minutes: u8,
    pub seconds: u8,
    /// Frame number inside the second, `0 .. mode.frame_count()` (§6.3).
    pub frame: u8,
}

impl HfrTimecode {
    /// A checked address: range of every field and the frames omitted by drop-frame counting.
    pub fn new(mode: HfrMode, hours: u8, minutes: u8, seconds: u8, frame: u8) -> Result<HfrTimecode, HfrError> {
        if hours > 23 || minutes > 59 || seconds > 59 || frame >= mode.frame_count() {
            return Err(HfrError::OutOfRange);
        }
        if mode.is_drop() && seconds == 0 && !minutes.is_multiple_of(10) && frame < 8 {
            return Err(HfrError::DroppedFrame);
        }
        Ok(HfrTimecode { mode, hours, minutes, seconds, frame })
    }

    /// Super-frame number (the BCD "frames" digits of the time address).
    pub fn superframe(&self) -> u8 {
        self.frame / self.mode.n().max(1)
    }

    /// Frame identifier number inside the super-frame (sub-frame bits, §6.3).
    pub fn frame_id(&self) -> u8 {
        self.frame % self.mode.n().max(1)
    }

    /// Number of frames since 00:00:00:00 (drop-frame aware), the count a clip's start offset uses.
    pub fn to_frames(&self) -> i64 {
        let base = i64::from(self.mode.frame_count());
        let total_min = i64::from(self.hours) * 60 + i64::from(self.minutes);
        let n = (total_min * 60 + i64::from(self.seconds)) * base + i64::from(self.frame);
        if self.mode.is_drop() {
            // Eight frame numbers are omitted every minute except each tenth minute.
            n - 8 * (total_min - total_min / 10)
        } else {
            n
        }
    }

    /// The address of `frames` frames after 00:00:00:00, wrapping at 24 hours.
    pub fn from_frames(mode: HfrMode, frames: i64) -> HfrTimecode {
        let base = i64::from(mode.frame_count());
        let day = base * 86_400 - if mode.is_drop() { 8 * (1440 - 144) } else { 0 };
        let mut n = frames.rem_euclid(day.max(1));
        if mode.is_drop() {
            let per_min = base * 60 - 8;
            let per_10 = per_min * 10 + 8;
            let d = n / per_10;
            let m = n % per_10;
            n += 8 * 9 * d;
            if m > 8 {
                n += 8 * ((m - 8) / per_min);
            }
        }
        let frame = (n % base) as u8;
        let seconds = ((n / base) % 60) as u8;
        let minutes = ((n / (base * 60)) % 60) as u8;
        let hours = ((n / (base * 3600)) % 24) as u8;
        HfrTimecode { mode, hours, minutes, seconds, frame }
    }

    /// The 64-bit codeword (§7.5, Table 4). `user_bits` fills the eight binary groups, group `i`
    /// in bits `4i + 4 ..= 4i + 7` of the codeword; its nibble `i` is `(user_bits >> 4i) & 15`.
    pub fn codeword(&self, user_bits: u32) -> u64 {
        let put = |value: u8, shift: u32| u64::from(value) << shift;
        let sf = self.superframe();
        let id = self.frame_id();
        let mut w = 0u64;
        w |= put(sf % 10, 0) | put(sf / 10, 8);
        w |= put(self.seconds % 10, 16) | put(self.seconds / 10, 24);
        w |= put(self.minutes % 10, 32) | put(self.minutes / 10, 40);
        w |= put(self.hours % 10, 48) | put(self.hours / 10, 56);
        if self.mode.is_drop() {
            w |= 1 << B_DROP;
        }
        // The identifier is sub-frame_1 (MSB), sub-frame_2, sub-frame_3 (LSB for N = 5).
        let (b1, b2, b3) = self.mode.sub_bits();
        let (s1, s2, s3) = match self.mode.n() {
            5 => ((id >> 2) & 1, (id >> 1) & 1, id & 1),
            _ => ((id >> 1) & 1, id & 1, 0),
        };
        w |= u64::from(s1) << b1 | u64::from(s2) << b2;
        if let Some(b3) = b3 {
            w |= u64::from(s3) << b3;
        }
        for i in 0..8u32 {
            w |= u64::from((user_bits >> (4 * i)) & 0xF) << (4 + 8 * i);
        }
        w
    }

    /// Decode a codeword of a known mode; the user bits come back as in [`HfrTimecode::codeword`].
    pub fn from_codeword(mode: HfrMode, word: u64) -> Result<(HfrTimecode, u32), HfrError> {
        if word & mode.zero_bits() != 0 {
            return Err(HfrError::ReservedBit);
        }
        let drop_flag = word >> B_DROP & 1 == 1;
        if drop_flag != mode.is_drop() {
            return Err(HfrError::DropFlagMismatch);
        }
        let field = |shift: u32, width: u32| ((word >> shift) & ((1 << width) - 1)) as u8;
        let digit = |units: u8, tens: u8, max_tens: u8| -> Result<u8, HfrError> {
            if units > 9 || tens > max_tens { Err(HfrError::BadDigit) } else { Ok(tens * 10 + units) }
        };
        let sf = digit(field(0, 4), field(8, 2), 2)?;
        let seconds = digit(field(16, 4), field(24, 3), 5)?;
        let minutes = digit(field(32, 4), field(40, 3), 5)?;
        let hours = digit(field(48, 4), field(56, 2), 2)?;
        let (b1, b2, b3) = mode.sub_bits();
        let bit = |b: u32| ((word >> b) & 1) as u8;
        let id = match b3 {
            Some(b3) => bit(b1) << 2 | bit(b2) << 1 | bit(b3),
            None => bit(b1) << 1 | bit(b2),
        };
        if sf >= mode.superframe_count() || id >= mode.n() {
            return Err(HfrError::OutOfRange);
        }
        let frame = sf * mode.n() + id;
        let mut user = 0u32;
        for i in 0..8u32 {
            user |= (((word >> (4 + 8 * i)) & 0xF) as u32) << (4 * i);
        }
        Ok((HfrTimecode::new(mode, hours, minutes, seconds, frame)?, user))
    }

    /// The 16 user data words' payload nibbles (§9.3, Table 8): word `k` (0-based) carries
    /// codeword bits `4k ..= 4k + 3` in its bits 4–7. The returned value is the nibble (0–15);
    /// the packet writer places it in bits 4–7 and adds parity.
    pub fn udw_nibbles(word: u64) -> [u8; 16] {
        let mut out = [0u8; 16];
        for (k, slot) in out.iter_mut().enumerate() {
            *slot = ((word >> (4 * k)) & 0xF) as u8;
        }
        out
    }

    /// The reverse of [`HfrTimecode::udw_nibbles`].
    pub fn from_udw_nibbles(nibbles: &[u8; 16]) -> u64 {
        nibbles.iter().enumerate().fold(0u64, |w, (k, n)| w | u64::from(n & 0xF) << (4 * k))
    }
}

impl fmt::Display for HfrTimecode {
    /// `HH:MM:SS:FFF` (`;` before the frames in drop-frame), three frame digits like ST 12-3's 100/120 counts.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sep = if self.mode.is_drop() { ';' } else { ':' };
        write!(f, "{:02}:{:02}:{:02}{sep}{:03}", self.hours, self.minutes, self.seconds, self.frame)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{FrameRate, frames_to_fields};

    fn rate_of(mode: HfrMode) -> FrameRate {
        match mode {
            HfrMode::Fps72 => FrameRate { num: 72, den: 1 },
            HfrMode::Fps96 => FrameRate { num: 96, den: 1 },
            HfrMode::Fps100 => FrameRate { num: 100, den: 1 },
            HfrMode::Fps120 | HfrMode::Fps120By24 => FrameRate::FPS_120,
            HfrMode::Fps120Drop => FrameRate::FPS_119_88,
        }
    }

    #[test]
    fn table_1_counts() {
        let rows = [
            (HfrMode::Fps120, 4, 30, 120),
            (HfrMode::Fps120Drop, 4, 30, 120),
            (HfrMode::Fps100, 4, 25, 100),
            (HfrMode::Fps120By24, 5, 24, 120),
            (HfrMode::Fps96, 4, 24, 96),
            (HfrMode::Fps72, 3, 24, 72),
        ];
        for (m, n, sf, total) in rows {
            assert_eq!((m.n(), m.superframe_count(), m.frame_count()), (n, sf, total), "{m:?}");
        }
    }

    #[test]
    fn dbb2_roundtrip_and_values() {
        assert_eq!(HfrMode::Fps120.dbb2(), 0b0100_0100);
        assert_eq!(HfrMode::Fps100.dbb2(), 0b0010_0100);
        assert_eq!(HfrMode::Fps72.dbb2(), 0b0000_0011);
        assert_eq!(HfrMode::dbb1(0), 0x80);
        assert_eq!(HfrMode::dbb1(0x1F), 0x8F);
        for m in HfrMode::ALL {
            assert_eq!(HfrMode::from_dbb2(m.dbb2(), m.is_drop()), Ok(m));
        }
        assert_eq!(HfrMode::from_dbb2(0x80, false), Err(HfrError::ReservedBit));
        assert_eq!(HfrMode::from_dbb2(0b0110_0100, false), Err(HfrError::UnsupportedDbb));
        assert_eq!(HfrMode::from_dbb2(HfrMode::Fps100.dbb2(), true), Err(HfrError::DropFlagMismatch));
    }

    #[test]
    fn codeword_roundtrip_every_frame_of_a_minute_and_user_bits() {
        for m in HfrMode::ALL {
            for minute in [0u8, 1, 10, 59] {
                for second in [0u8, 1, 59] {
                    for frame in 0..m.frame_count() {
                        let Ok(tc) = HfrTimecode::new(m, 23, minute, second, frame) else { continue };
                        let w = tc.codeword(0xA5C3_1E87);
                        let (back, user) = HfrTimecode::from_codeword(m, w).expect("valid");
                        assert_eq!(back, tc);
                        assert_eq!(user, 0xA5C3_1E87);
                        assert_eq!(HfrTimecode::from_udw_nibbles(&HfrTimecode::udw_nibbles(w)), w);
                    }
                }
            }
        }
    }

    #[test]
    fn bit_positions_match_the_tables() {
        // 120 (30 x 4), frame 7 = super-frame 1, id 3: units b0, sub-frame_1 b27, sub-frame_2 b11.
        let tc = HfrTimecode::new(HfrMode::Fps120, 1, 2, 3, 7).expect("ok");
        let w = tc.codeword(0);
        assert_eq!(w & 0xF, 1);
        assert_eq!(w >> 11 & 1, 1);
        assert_eq!(w >> 27 & 1, 1);
        assert_eq!(w >> 10 & 1, 0);
        // 100 frames: sub-frame_1 lives in b59, b27 stays zero.
        let tc = HfrTimecode::new(HfrMode::Fps100, 0, 0, 0, 2).expect("ok");
        let w = tc.codeword(0);
        assert_eq!((w >> 59 & 1, w >> 11 & 1, w >> 27 & 1), (1, 0, 0));
        // 120 as 24 x 5, frame 4 = id 4 = [1,0,0]: sub-frame_1 b27, sub-frame_3 b43.
        let tc = HfrTimecode::new(HfrMode::Fps120By24, 0, 0, 0, 4).expect("ok");
        let w = tc.codeword(0);
        assert_eq!((w >> 27 & 1, w >> 11 & 1, w >> 43 & 1), (1, 0, 0));
        let tc = HfrTimecode::new(HfrMode::Fps120By24, 0, 0, 0, 3).expect("ok"); // [0,1,1]
        let w = tc.codeword(0);
        assert_eq!((w >> 27 & 1, w >> 11 & 1, w >> 43 & 1), (0, 1, 1));
        // Drop-frame flag.
        let tc = HfrTimecode::new(HfrMode::Fps120Drop, 0, 1, 0, 8).expect("ok");
        assert_eq!(tc.codeword(0) >> 10 & 1, 1);
    }

    #[test]
    fn drop_frame_omits_eight_frames_except_tenth_minutes() {
        assert_eq!(HfrTimecode::new(HfrMode::Fps120Drop, 0, 1, 0, 7), Err(HfrError::DroppedFrame));
        assert!(HfrTimecode::new(HfrMode::Fps120Drop, 0, 1, 0, 8).is_ok());
        assert!(HfrTimecode::new(HfrMode::Fps120Drop, 0, 10, 0, 0).is_ok());
        assert!(HfrTimecode::new(HfrMode::Fps120Drop, 0, 1, 1, 0).is_ok());
    }

    #[test]
    fn frames_agree_with_the_st12_1_counter_and_roundtrip_a_whole_day_on_a_stride() {
        for m in HfrMode::ALL {
            let rate = rate_of(m);
            let day = i64::from(m.frame_count()) * 86_400 - if m.is_drop() { 8 * 1296 } else { 0 };
            let mut f = 0i64;
            while f < day {
                let tc = HfrTimecode::from_frames(m, f);
                assert_eq!(tc.to_frames(), f, "{m:?} frame {f}");
                let (_, h, mi, s, fr) = frames_to_fields(f, rate, m.is_drop());
                assert_eq!((i64::from(tc.hours), i64::from(tc.minutes), i64::from(tc.seconds), i64::from(tc.frame)), (h, mi, s, fr), "{m:?} frame {f}");
                f += 997;
            }
            // The last frame of the day wraps to zero.
            assert_eq!(HfrTimecode::from_frames(m, day).to_frames(), 0);
            let last = HfrTimecode::from_frames(m, day - 1);
            assert_eq!((last.hours, last.minutes, last.seconds), (23, 59, 59));
        }
    }

    #[test]
    fn hostile_codewords_are_errors_not_panics() {
        for m in HfrMode::ALL {
            let expect = if m.is_drop() { HfrError::DropFlagMismatch } else { HfrError::BadDigit };
            assert_eq!(HfrTimecode::from_codeword(m, 0xF).err(), Some(expect));
            for b in 0..64u32 {
                let _ = HfrTimecode::from_codeword(m, 1u64 << b);
            }
            let _ = HfrTimecode::from_codeword(m, u64::MAX);
            let _ = HfrTimecode::from_codeword(m, 0);
        }
        // A reserved bit.
        assert_eq!(HfrTimecode::from_codeword(HfrMode::Fps96, 1 << 58), Err(HfrError::ReservedBit));
        // Super-frame 30 does not exist in a 24-super-frame format.
        let w = 3u64 << 8;
        assert!(HfrTimecode::from_codeword(HfrMode::Fps96, w).is_err());
        // Frame id 3 in a 3-frame super-frame.
        let w = 1u64 << 11 | 1u64 << 27;
        assert_eq!(HfrTimecode::from_codeword(HfrMode::Fps72, w), Err(HfrError::OutOfRange));
        assert_eq!(HfrTimecode::new(HfrMode::Fps72, 24, 0, 0, 0), Err(HfrError::OutOfRange));
        assert_eq!(HfrTimecode::new(HfrMode::Fps72, 0, 0, 0, 72), Err(HfrError::OutOfRange));
    }

    #[test]
    fn from_frames_is_total() {
        for m in HfrMode::ALL {
            for f in [i64::MIN, -1, 0, i64::MAX] {
                let tc = HfrTimecode::from_frames(m, f);
                assert!(tc.hours < 24 && tc.minutes < 60 && tc.seconds < 60 && tc.frame < m.frame_count());
            }
        }
    }

    #[test]
    fn display() {
        let tc = HfrTimecode::new(HfrMode::Fps120Drop, 1, 2, 3, 100).expect("ok");
        assert_eq!(tc.to_string(), "01:02:03;100");
    }
}
