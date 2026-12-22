//! The AFD code (ST 2016-1 §5, Table 1) and its information byte (§9.1, Table 4).

use crate::AfdError;

/// A 4-bit Active Format Description code.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AfdCode(u8);

impl AfdCode {
    /// The code `bits` (0..=15).
    pub const fn new(bits: u8) -> Result<AfdCode, AfdError> {
        if bits > 15 { Err(AfdError::CodeRange(bits)) } else { Ok(AfdCode(bits)) }
    }

    /// The four bits.
    pub const fn bits(self) -> u8 {
        self.0
    }

    /// Whether the standard keeps this code reserved (`0001`, `0101`, `0110`, `0111`, `1100`).
    pub const fn is_reserved(self) -> bool {
        matches!(self.0, 0b0001 | 0b0101 | 0b0110 | 0b0111 | 0b1100)
    }
}

/// An AFD code with the aspect ratio of the coded frame, the two things the information byte
/// carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Afd {
    /// The 4-bit code.
    pub code: AfdCode,
    /// `true` when the coded frame is 16:9, `false` when it is 4:3 (§5.2).
    pub wide: bool,
}

/// The shape of the active image (Table 1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageAspect {
    /// Not known exactly (code `0000`).
    Unspecified,
    /// 4:3.
    R4x3,
    /// 14:9.
    R14x9,
    /// 16:9.
    R16x9,
    /// Wider than 16:9, exact height in Bar Data (code `0100`).
    WiderThan16x9,
}

/// Where the active image sits in the coded frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placement {
    /// The image is the coded frame.
    FullFrame,
    /// A letterbox at the top of the frame.
    LetterboxTop,
    /// A vertically centred letterbox.
    LetterboxCentre,
    /// A horizontally centred pillarbox.
    PillarboxCentre,
}

/// The alternative centre cut an image may carry (note 6 of Table 1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AltCentre {
    /// A 14:9 centre.
    R14x9,
    /// A 4:3 centre.
    R4x3,
}

/// What an AFD code means in a 4:3 or a 16:9 coded frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ActiveFormat {
    /// The active image's aspect ratio.
    pub aspect: ImageAspect,
    /// Where it sits.
    pub placement: Placement,
    /// The alternative centre, if any.
    pub alt_centre: Option<AltCentre>,
    /// All image areas are protected (code `1010`, note 5).
    pub all_protected: bool,
}

const fn fmt(aspect: ImageAspect, placement: Placement, alt: Option<AltCentre>, prot: bool) -> ActiveFormat {
    ActiveFormat { aspect, placement, alt_centre: alt, all_protected: prot }
}

impl Afd {
    /// An AFD from its parts.
    pub const fn new(code: AfdCode, wide: bool) -> Afd {
        Afd { code, wide }
    }

    /// The information byte: `b7` 0, `b6..b3` the code, `b2` the aspect ratio bit, `b1..b0` 0.
    pub const fn to_byte(self) -> u8 {
        (self.code.0 << 3) | ((self.wide as u8) << 2)
    }

    /// Reads an information byte; a reserved bit that is set is an error.
    pub const fn from_byte(byte: u8) -> Result<Afd, AfdError> {
        if byte & 0b1000_0011 != 0 {
            return Err(AfdError::ReservedBits("AFD information"));
        }
        Ok(Afd { code: AfdCode((byte >> 3) & 0x0f), wide: byte & 0b100 != 0 })
    }

    /// What the code means in this frame shape (Table 1); `None` for a reserved code.
    pub fn format(self) -> Option<ActiveFormat> {
        use AltCentre::{R4x3 as A43, R14x9 as A149};
        use ImageAspect::{R4x3, R14x9, R16x9, Unspecified, WiderThan16x9};
        use Placement::{FullFrame, LetterboxCentre, LetterboxTop, PillarboxCentre};
        let w = self.wide;
        Some(match self.code.0 {
            0b0000 => fmt(Unspecified, FullFrame, None, false),
            0b0010 if w => fmt(R16x9, FullFrame, None, false),
            0b0010 => fmt(R16x9, LetterboxTop, None, false),
            0b0011 if w => fmt(R14x9, PillarboxCentre, None, false),
            0b0011 => fmt(R14x9, LetterboxTop, None, false),
            0b0100 => fmt(WiderThan16x9, LetterboxCentre, None, false),
            0b1000 if w => fmt(R16x9, FullFrame, None, false),
            0b1000 => fmt(R4x3, FullFrame, None, false),
            0b1001 if w => fmt(R4x3, PillarboxCentre, None, false),
            0b1001 => fmt(R4x3, FullFrame, None, false),
            0b1010 if w => fmt(R16x9, FullFrame, None, true),
            0b1010 => fmt(R16x9, LetterboxCentre, None, true),
            0b1011 if w => fmt(R14x9, PillarboxCentre, None, false),
            0b1011 => fmt(R14x9, LetterboxCentre, None, false),
            0b1101 if w => fmt(R4x3, PillarboxCentre, Some(A149), false),
            0b1101 => fmt(R4x3, FullFrame, Some(A149), false),
            0b1110 if w => fmt(R16x9, FullFrame, Some(A149), false),
            0b1110 => fmt(R16x9, LetterboxCentre, Some(A149), false),
            0b1111 if w => fmt(R16x9, FullFrame, Some(A43), false),
            0b1111 => fmt(R16x9, LetterboxCentre, Some(A43), false),
            _ => return None,
        })
    }

    /// The preferred code for the same picture: `0010`/`0011` in a 16:9 frame are the same
    /// pictures as `1000`/`1011`, and `1001` in a 4:3 frame is `1000` (notes 2 to 4 of Table 1).
    pub fn preferred(self) -> Afd {
        let code = match (self.code.0, self.wide) {
            (0b0010, true) => 0b1000,
            (0b0011, true) => 0b1011,
            (0b1001, false) => 0b1000,
            (c, _) => c,
        };
        Afd { code: AfdCode(code), wide: self.wide }
    }
}
