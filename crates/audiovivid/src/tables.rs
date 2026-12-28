// SPDX-License-Identifier: GPL-3.0-or-later
//! Configuration tables of GY/T 363-2023 annex A (tables A.8 to A.20).

/// Table A.9: sampling frequency by `sampling_frequency_index`.
pub const fn sampling_frequency(index: u8) -> Option<u32> {
    match index {
        0 => Some(192_000),
        1 => Some(96_000),
        2 => Some(48_000),
        3 => Some(44_100),
        _ => None,
    }
}

/// Table A.8: channel layouts selected by `channel_number_index`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChannelConfig {
    /// 0x0, one channel.
    Mono,
    /// 0x1, two channels.
    Stereo,
    /// 0x2, 5.1.
    Surround51,
    /// 0x3, 7.1.
    Surround71,
    /// 0x6, first-order ambisonics.
    Foa,
    /// 0x7, 5.1.2.
    Surround512,
    /// 0x8, 5.1.4.
    Surround514,
    /// 0x9, 7.1.2.
    Surround712,
    /// 0xa, 7.1.4.
    Surround714,
    /// 0xb, third-order HOA.
    Hoa3,
    /// 0xc, second-order HOA.
    Hoa2,
}

impl ChannelConfig {
    /// Table A.8 lookup; reserved indices (0x4, 0x5, 0xd..=0x7f) give `None`.
    pub const fn from_index(index: u8) -> Option<Self> {
        Some(match index {
            0x0 => Self::Mono,
            0x1 => Self::Stereo,
            0x2 => Self::Surround51,
            0x3 => Self::Surround71,
            0x6 => Self::Foa,
            0x7 => Self::Surround512,
            0x8 => Self::Surround514,
            0x9 => Self::Surround712,
            0xa => Self::Surround714,
            0xb => Self::Hoa3,
            0xc => Self::Hoa2,
            _ => return None,
        })
    }

    /// Number of channels (`channel_number` column of table A.8).
    pub const fn channels(self) -> u32 {
        match self {
            Self::Mono => 1,
            Self::Stereo => 2,
            Self::Surround51 => 6,
            Self::Surround71 | Self::Surround512 => 8,
            Self::Foa => 4,
            Self::Surround514 | Self::Surround712 => 10,
            Self::Surround714 => 12,
            Self::Hoa3 => 16,
            Self::Hoa2 => 9,
        }
    }

    /// `codecFormat` of clause 7.2.2: 0 mono, 1 stereo, 2 multi-channel, 3 FOA / HOA.
    pub const fn codec_format(self) -> u8 {
        match self {
            Self::Mono => 0,
            Self::Stereo => 1,
            Self::Foa | Self::Hoa2 | Self::Hoa3 => 3,
            _ => 2,
        }
    }

    /// Bit rate in kbit/s for a `bitrate_index` of this layout (tables A.10 to A.20).
    ///
    /// Table A.15 prints its first row as `H`; the row sequence 0x1, 0x2, 0x3 that follows makes it the
    /// index 0x0 row (152 kbit/s).
    pub fn bitrate_kbps(self, index: u8) -> Option<u32> {
        let table: &[u32] = match self {
            Self::Mono => &[0, 32, 44, 56, 64, 72, 80, 96, 128, 144, 164, 192],
            Self::Stereo => &[0, 32, 48, 64, 80, 96, 128, 144, 192, 256, 320],
            Self::Surround51 => &[192, 256, 320, 384, 448, 512, 640, 720, 144, 96, 128, 160],
            Self::Surround71 => &[192, 480, 256, 384, 576, 640, 128, 160],
            Self::Foa => &[0, 96, 128, 192, 256],
            Self::Surround512 => &[152, 320, 480, 576],
            Self::Surround514 => &[176, 384, 576, 704, 256, 448],
            Self::Surround712 => &[216, 480, 576, 384, 768],
            Self::Surround714 => &[240, 608, 384, 512, 832],
            Self::Hoa2 => &[192, 256, 320, 384, 480, 512, 640],
            Self::Hoa3 => &[256, 320, 384, 512, 640, 896],
        };
        // Index 0 of tables A.10, A.11 and A.14 is reserved (stored as 0).
        table.get(usize::from(index)).copied().filter(|&v| v != 0)
    }
}
