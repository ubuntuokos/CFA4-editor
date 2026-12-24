//! Blu-ray Disc (BDMV) authoring (CFA4 B1, plan CFA4-BLURAY-001): the `index.bdmv`,
//! `MovieObject.bdmv`, `PLAYLIST/00000.mpls` and `CLIPINF/00000.clpi` files of a one-title disc
//! without menus, around a BDAV clip written by `cfa4_mpegts::Muxer::new_bd`.
//!
//! [`author`] scans the clip (PAT / PMT, the presentation times of the video, the random access
//! points: source packet number and PTS) and builds the four files; [`write_disc`] writes the
//! `BDMV` folder: `STREAM/00000.m2ts`, the files above and their `BACKUP` copies. Subtitle
//! streams (B3) are PGS streams on PIDs 0x1200…: [`pgs::encode`] makes their segments, the muxer
//! writes them, and the spec's `subtitles` list puts them into the playlist and the clip info.
//!
//! The field layouts (header addresses, sections, the entry point map's coarse / fine split, the
//! stream tables) follow lw/BluRay by Luca Wehrstedt (GPL-3.0-or-later, a reader; see
//! `docs/licensing.md` §5) and the BDA white paper "Audio Visual Application Format
//! Specifications for BD-ROM"; the official books are licence-only and were not used. Not
//! verified on a player. The disc is not AACS-encrypted (no `AACS` folder).

#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable))]

mod bits;
mod clpi;
mod index;
mod mpls;
pub mod pgs;
pub mod profile;
mod protection;
mod scan;
#[cfg(test)]
mod tests;

use std::path::Path;

/// Bytes of one BDAV source packet.
pub const SOURCE_PACKET: usize = 192;
/// Bytes of an aligned unit (32 source packets): the `.m2ts` length is a multiple of this.
pub const ALIGNED_UNIT: usize = 32 * SOURCE_PACKET;
/// PID of the primary video of a BD-ROM clip.
pub const VIDEO_PID: u16 = 0x1011;
/// PID of the first primary audio stream of a BD-ROM clip.
pub const AUDIO_PID: u16 = 0x1100;
/// PID of the first presentation graphics (subtitle) stream of a BD-ROM clip.
pub const GRAPHICS_PID: u16 = 0x1200;
/// PID of the program map table.
pub const PMT_PID: u16 = 0x0100;
/// Most chapter marks of a playlist.
const MAX_CHAPTERS: usize = 999;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("I/O: {0}")]
    Io(#[from] std::io::Error),
    #[error("not a BDAV clip: {0}")]
    Clip(String),
    #[error("{0}")]
    Spec(String),
    /// The folder is an AACS-protected disc (`AACS` folder or `Unit_Key_RO.inf`); it is not read.
    #[error("AACS-protected disc: it cannot be imported")]
    AacsProtected,
}

pub use protection::{check_unprotected, is_aacs_protected};

pub type Result<T> = std::result::Result<T, Error>;

/// Video coding of the clip.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VideoCoding {
    Mpeg2,
    H264,
}

impl VideoCoding {
    fn stream_type(self) -> u8 {
        match self {
            VideoCoding::Mpeg2 => 0x02,
            VideoCoding::H264 => 0x1B,
        }
    }
}

/// BD video format codes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VideoFormat {
    I480 = 1,
    I576 = 2,
    P480 = 3,
    I1080 = 4,
    P720 = 5,
    P1080 = 6,
    P576 = 7,
}

/// BD frame rate codes.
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
    /// Length of one picture in 90 kHz ticks (rounded).
    fn picture_ticks(self) -> i64 {
        match self {
            FrameRate::F23_976 => 3754,
            FrameRate::F24 => 3750,
            FrameRate::F25 => 3600,
            FrameRate::F29_97 => 3003,
            FrameRate::F50 => 1800,
            FrameRate::F59_94 => 1501,
        }
    }
}

/// Display aspect ratio codes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Aspect {
    W4x3 = 2,
    W16x9 = 3,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VideoSpec {
    pub coding: VideoCoding,
    pub format: VideoFormat,
    pub rate: FrameRate,
    pub aspect: Aspect,
}

/// Channel layouts of the stream attribute tables.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AudioLayout {
    Mono = 1,
    Stereo = 3,
    Surround = 6,
}

/// Audio sampling frequency codes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SampleRate {
    Hz48 = 1,
    Hz96 = 4,
    Hz192 = 5,
}

/// An AC-3 audio stream (stream coding type 0x81).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AudioSpec {
    pub layout: AudioLayout,
    pub rate: SampleRate,
    /// ISO 639-2 code, three lower-case letters.
    pub language: [u8; 3],
}

/// A presentation graphics (PGS) subtitle stream (stream coding type 0x90).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SubtitleSpec {
    /// ISO 639-2 code, three lower-case letters.
    pub language: [u8; 3],
}

/// What the clip holds and where its chapters are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BdSpec {
    pub video: VideoSpec,
    /// In the order of the clip's audio PIDs (0x1100, 0x1101…).
    pub audio: Vec<AudioSpec>,
    /// In the order of the clip's presentation graphics PIDs (0x1200, 0x1201…).
    pub subtitles: Vec<SubtitleSpec>,
    /// Chapter starts as 90 kHz offsets from the first picture; the first chapter starts at 0
    /// whether listed or not.
    pub chapters: Vec<i64>,
}

/// The files of a one-title disc and what the scan found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Authored {
    pub index: Vec<u8>,
    pub movie_object: Vec<u8>,
    pub playlist: Vec<u8>,
    pub clipinfo: Vec<u8>,
    /// First presentation time (90 kHz).
    pub start_pts: i64,
    /// End of the last picture (90 kHz).
    pub end_pts: i64,
    /// Random access points in the entry point map.
    pub entry_points: usize,
    /// Chapter marks written.
    pub chapters: usize,
}

/// Build the four files for `m2ts` (the whole clip: a multiple of [`ALIGNED_UNIT`] bytes).
pub fn author(m2ts: &[u8], spec: &BdSpec) -> Result<Authored> {
    if !m2ts.len().is_multiple_of(ALIGNED_UNIT) {
        return Err(Error::Clip("the length is not a multiple of 6144 bytes (32 source packets)".into()));
    }
    let mut sc = scan::Scanner::default();
    for unit in m2ts.chunks_exact(ALIGNED_UNIT) {
        sc.unit(unit)?;
    }
    author_scanned(sc, m2ts.len() as u64, spec)
}

/// [`author`] for a clip on disk, read one aligned unit at a time.
pub fn author_file(m2ts: &Path, spec: &BdSpec) -> Result<Authored> {
    use std::io::Read;
    let len = std::fs::metadata(m2ts)?.len();
    if len == 0 || len % ALIGNED_UNIT as u64 != 0 {
        return Err(Error::Clip("the length is not a multiple of 6144 bytes (32 source packets)".into()));
    }
    let mut f = std::io::BufReader::with_capacity(1 << 20, std::fs::File::open(m2ts)?);
    let mut sc = scan::Scanner::default();
    let mut unit = vec![0u8; ALIGNED_UNIT];
    for _ in 0..len / ALIGNED_UNIT as u64 {
        f.read_exact(&mut unit)?;
        sc.unit(&unit)?;
    }
    author_scanned(sc, len, spec)
}

fn author_scanned(sc: scan::Scanner, len: u64, spec: &BdSpec) -> Result<Authored> {
    profile::validate(spec)?;
    let sc = sc.finish(spec)?;
    let start = sc.min_pts;
    let end = sc.max_pts.saturating_add(spec.video.rate.picture_ticks());
    // chapter marks: the first at the start, the rest in order and inside the clip
    let mut marks = vec![start];
    let mut last = start;
    for &c in &spec.chapters {
        let t = start.saturating_add(c.max(0));
        if t > last && t < end && marks.len() < MAX_CHAPTERS {
            marks.push(t);
            last = t;
        }
    }
    Ok(Authored {
        index: index::index(spec),
        movie_object: index::movie_object(),
        playlist: mpls::playlist(spec, start, end, &marks),
        clipinfo: clpi::clipinfo(spec, &sc, len, start, end)?,
        start_pts: start,
        end_pts: end,
        entry_points: sc.entry_points.len(),
        chapters: marks.len(),
    })
}

/// Write `dir/BDMV` for `m2ts` (see [`author`]): `index.bdmv`, `MovieObject.bdmv`,
/// `PLAYLIST/00000.mpls`, `CLIPINF/00000.clpi`, `STREAM/00000.m2ts` and the `BACKUP` copies,
/// plus the empty `AUXDATA` and `CERTIFICATE` folders.
pub fn write_disc(dir: &Path, m2ts: &[u8], spec: &BdSpec) -> Result<Authored> {
    let a = author(m2ts, spec)?;
    let bdmv = make_tree(dir)?;
    std::fs::write(bdmv.join("STREAM/00000.m2ts"), m2ts)?;
    write_tables(&bdmv, &a)?;
    Ok(a)
}

/// [`write_disc`] for a clip on disk: it is scanned in place and then moved to
/// `BDMV/STREAM/00000.m2ts` (copied where a move is not possible).
pub fn write_disc_file(dir: &Path, m2ts: &Path, spec: &BdSpec) -> Result<Authored> {
    let a = author_file(m2ts, spec)?;
    let bdmv = make_tree(dir)?;
    let to = bdmv.join("STREAM/00000.m2ts");
    if std::fs::rename(m2ts, &to).is_err() {
        std::fs::copy(m2ts, &to)?;
        std::fs::remove_file(m2ts)?;
    }
    write_tables(&bdmv, &a)?;
    Ok(a)
}

fn make_tree(dir: &Path) -> Result<std::path::PathBuf> {
    let bdmv = dir.join("BDMV");
    for sub in ["PLAYLIST", "CLIPINF", "STREAM", "AUXDATA", "BACKUP/PLAYLIST", "BACKUP/CLIPINF", "../CERTIFICATE/BACKUP"] {
        std::fs::create_dir_all(bdmv.join(sub))?;
    }
    Ok(bdmv)
}

fn write_tables(bdmv: &Path, a: &Authored) -> Result<()> {
    for (rel, data) in
        [("index.bdmv", &a.index), ("MovieObject.bdmv", &a.movie_object), ("PLAYLIST/00000.mpls", &a.playlist), ("CLIPINF/00000.clpi", &a.clipinfo)]
    {
        std::fs::write(bdmv.join(rel), data)?;
        std::fs::write(bdmv.join("BACKUP").join(rel), data)?;
    }
    Ok(())
}
