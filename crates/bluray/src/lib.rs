//! Blu-ray Disc (BDMV) authoring (CFA4 #245, phase B1): the files of a one-title disc folder
//! around a BDAV clip written by `cfa4_mpegts::Muxer::new_bluray`.
//!
//! ```text
//! BDMV/index.bdmv            title table: first playback and title 1 run movie object 0
//! BDMV/MovieObject.bdmv      object 0: PLAY PLAYLIST 0
//! BDMV/PLAYLIST/00000.mpls   one play item (the whole clip), chapter marks
//! BDMV/CLIPINF/00000.clpi    stream attributes, STC / ATC sequence, EP_map (random access)
//! BDMV/STREAM/00000.m2ts     the clip (written by the caller)
//! BDMV/BACKUP/…              copies of index, movie object, playlist and clip information
//! BDMV/AUXDATA/, CERTIFICATE/id.bdmv
//! ```
//!
//! [`author`] scans the clip (PAT / PMT, the video's random-access packets and their PTS) and
//! builds the files; [`write_disc`] writes the folder. There is no menu, no AACS (the disc is
//! unencrypted: most stand-alone players refuse it, software players read it) and no BD-J.
//!
//! The byte layouts follow the BDA white paper "2.B Audio Visual Application Format
//! Specifications for BD-ROM" for the folder, the aligned unit and the stream limits; the field
//! order of the binary files was checked against the readers of libbluray 1.3.4 (LGPL-2.1+),
//! oxideav-bluray (MIT) and lw/BluRay (GPL-3.0+). No code was copied from them. The official
//! books are licence-only and not used, so the result is verified by reading it back with
//! libbluray, not by a player.

#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable))]

mod files;
mod scan;
#[cfg(test)]
mod tests;

use std::path::Path;

pub use scan::ClipScan;

/// One BDAV source packet and one aligned unit (32 packets).
pub const SOURCE_PACKET: usize = 192;
pub const ALIGNED_UNIT: usize = 32 * SOURCE_PACKET;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("I/O: {0}")]
    Io(#[from] std::io::Error),
    #[error("not a Blu-ray clip: {0}")]
    Clip(String),
    #[error("{0}")]
    Spec(String),
}

pub type Result<T> = std::result::Result<T, Error>;

/// Video coding of the clip.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VideoCodec {
    /// MPEG-2 (stream type 0x02).
    Mpeg2,
    /// H.264 / AVC (stream type 0x1B).
    H264,
}

impl VideoCodec {
    fn stream_type(self) -> u8 {
        match self {
            VideoCodec::Mpeg2 => 0x02,
            VideoCodec::H264 => 0x1B,
        }
    }
    /// EP_stream_type of the EP_map.
    fn ep_type(self) -> u8 {
        match self {
            VideoCodec::Mpeg2 => 1,
            VideoCodec::H264 => 5,
        }
    }
}

/// Picture format code of the BD-ROM stream attributes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VideoFormat {
    P480i = 1,
    P576i = 2,
    P480p = 3,
    P1080i = 4,
    P720p = 5,
    P1080p = 6,
    P576p = 7,
}

/// Frame rate code of the BD-ROM stream attributes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameRate {
    F23_976 = 1,
    F24 = 2,
    F25 = 3,
    F29_97 = 4,
    F50 = 6,
    F59_94 = 7,
}

impl FrameRate {
    /// One picture period of the rate code in 90 kHz ticks (for interlaced formats the code is the field
    /// rate: use [`Video::frame_ticks`] for a frame).
    pub fn frame_ticks(self) -> u32 {
        match self {
            FrameRate::F23_976 => 3754,
            FrameRate::F24 => 3750,
            FrameRate::F25 => 3600,
            FrameRate::F29_97 => 3003,
            FrameRate::F50 => 1800,
            FrameRate::F59_94 => 1502,
        }
    }
}

impl VideoFormat {
    /// Whether the format codes interlaced pictures (480i, 576i, 1080i): its rate code is the field rate.
    pub fn interlaced(self) -> bool {
        matches!(self, VideoFormat::P480i | VideoFormat::P576i | VideoFormat::P1080i)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Video {
    pub codec: VideoCodec,
    pub format: VideoFormat,
    pub rate: FrameRate,
    /// 16:9 (else 4:3).
    pub widescreen: bool,
}

impl Video {
    /// One frame (two fields for interlaced video) in 90 kHz ticks.
    pub fn frame_ticks(&self) -> u32 {
        self.rate.frame_ticks() * if self.format.interlaced() { 2 } else { 1 }
    }
}

/// Audio coding of one stream.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AudioCodec {
    /// Dolby Digital (stream type 0x81).
    Ac3,
    /// Blu-ray LPCM (stream type 0x80).
    Lpcm,
}

impl AudioCodec {
    fn stream_type(self) -> u8 {
        match self {
            AudioCodec::Ac3 => 0x81,
            AudioCodec::Lpcm => 0x80,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Audio {
    pub codec: AudioCodec,
    /// 1 (mono), 2 (stereo) or 6 (5.1).
    pub channels: u8,
    /// ISO 639-2 language code, for example `*b"eng"`; `*b"und"` when unknown.
    pub language: [u8; 3],
}

/// What the clip contains and how the disc presents it.
#[derive(Clone, Debug)]
pub struct DiscSpec {
    pub video: Video,
    /// The audio streams in the order they were muxed (PID 0x1100, 0x1101 …).
    pub audio: Vec<Audio>,
    /// Chapter starts as 90 kHz offsets from the first picture's presentation time; the first
    /// chapter starts at 0 whether listed or not.
    pub chapters: Vec<u64>,
}

/// The files built for a clip.
#[derive(Clone, Debug)]
pub struct Authored {
    pub index: Vec<u8>,
    pub movie_object: Vec<u8>,
    pub playlist: Vec<u8>,
    pub clip_info: Vec<u8>,
    pub id: Vec<u8>,
    pub scan: ClipScan,
    /// Chapter marks written.
    pub marks: usize,
}

/// Build the files of a one-clip disc from the BDAV clip in `m2ts`.
pub fn author(m2ts: &mut impl std::io::Read, spec: &DiscSpec) -> Result<Authored> {
    check_spec(spec)?;
    let scan = scan::scan(m2ts, spec.video.codec)?;
    files::build(spec, scan)
}

/// Build the disc folder `dir/BDMV`: the clip must already be at `dir/BDMV/STREAM/00000.m2ts`.
pub fn write_disc(dir: &Path, spec: &DiscSpec) -> Result<Authored> {
    let bdmv = dir.join("BDMV");
    let clip = bdmv.join("STREAM").join("00000.m2ts");
    let mut f = std::io::BufReader::with_capacity(1 << 20, std::fs::File::open(&clip)?);
    let a = author(&mut f, spec)?;
    for sub in ["PLAYLIST", "CLIPINF", "BACKUP/PLAYLIST", "BACKUP/CLIPINF", "AUXDATA", "META"] {
        std::fs::create_dir_all(bdmv.join(sub))?;
    }
    std::fs::create_dir_all(dir.join("CERTIFICATE").join("BACKUP"))?;
    for (rel, data) in [
        ("index.bdmv", &a.index),
        ("MovieObject.bdmv", &a.movie_object),
        ("PLAYLIST/00000.mpls", &a.playlist),
        ("CLIPINF/00000.clpi", &a.clip_info),
        ("BACKUP/index.bdmv", &a.index),
        ("BACKUP/MovieObject.bdmv", &a.movie_object),
        ("BACKUP/PLAYLIST/00000.mpls", &a.playlist),
        ("BACKUP/CLIPINF/00000.clpi", &a.clip_info),
    ] {
        std::fs::write(bdmv.join(rel), data)?;
    }
    std::fs::write(dir.join("CERTIFICATE").join("id.bdmv"), &a.id)?;
    std::fs::write(dir.join("CERTIFICATE").join("BACKUP").join("id.bdmv"), &a.id)?;
    Ok(a)
}

fn check_spec(spec: &DiscSpec) -> Result<()> {
    if spec.audio.len() > 32 {
        return Err(Error::Spec(format!("{} audio streams: at most 32", spec.audio.len())));
    }
    if let Some(a) = spec.audio.iter().find(|a| !matches!(a.channels, 1 | 2 | 6)) {
        return Err(Error::Spec(format!("{} audio channels: 1, 2 or 6 are written", a.channels)));
    }
    Ok(())
}
