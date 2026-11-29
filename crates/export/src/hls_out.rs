//! HLS output of the stepped exporter (RFC 8216): H.264 + AAC in CMAF fragmented-MP4 segments.
//! The output path is the multivariant playlist; next to it go each picture rendition's media
//! playlist, init segment (`ftyp` + `moov`) and numbered `moof` + `mdat` segments, and, with sound,
//! the same set for the sound ([`hls_files`]): one track per file, as CMAF and DASH expect, so the
//! segments serve a DASH manifest too. The multivariant playlist lists one variant per picture
//! rendition (the ABR ladder, by falling bandwidth) and declares the sound as one `EXT-X-MEDIA`
//! audio group that every variant refers to. All renditions are cut at the same times: the first
//! rendition's key frames decide the cuts, and the others must have key frames there too.
//! A segment starts at a video key frame once the
//! previous one holds the target length ([`ExportSettings::segment_seconds`], [`SEGMENT_SECONDS`]
//! unless set), so every segment decodes on its own
//! (`EXT-X-INDEPENDENT-SEGMENTS`). Sound segment `n` holds the AAC access units starting before
//! the end of picture segment `n`; a segment is cut only once the sound has caught up with it.
//! With [`ExportSettings::dash_manifest`] a DASH manifest (`<stem>.mpd`) over the same segments
//! goes next to the playlists.
//! With [`ExportSettings::hls_subtitles`] each subtitle track becomes a WebVTT rendition in the
//! `subs` group: segment `i` (`<stem>_sub_<n>_<i:05>.vtt`) spans picture segment `i` and holds
//! every cue showing then, after an `X-TIMESTAMP-MAP` header; the DASH manifest gets each track as
//! one whole `<stem>_sub_<n>.vtt` (plan D6).

use std::collections::VecDeque;
use std::fmt::Write as _;

use cfa4_isobmff::{Brand, CodecConfig, FragmentedWriter, SampleEntry, TrackConfig, WriteSample, WriterOptions};
use cfa4_time::FrameRate;

use crate::dash_out::{DashAdaptation, DashMedia, DashRepresentation, DashText, dash_files, dash_mpd_with_text};
use crate::{EncodedPacket, ExportError, ExportSettings, Result, write_output};

/// Default target segment length (Apple's HLS authoring guidance).
pub const SEGMENT_SECONDS: u32 = 6;

/// Longest target segment length [`ExportSettings::hls_segment_seconds`] may ask for.
pub const MAX_SEGMENT_SECONDS: u32 = 30;

/// The files of an HLS export to `path` with a `height`-line rendition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HlsFiles {
    /// The multivariant playlist: `path` itself.
    pub multivariant: String,
    /// `<stem>_<height>p.m3u8`.
    pub media: String,
    /// `<stem>_<height>p_init.mp4`.
    pub init: String,
    /// `<stem>_<height>p_`: segment `n` is `<prefix><n:05>.m4s`.
    pub segment_prefix: String,
    /// The sound's media playlist, `<stem>_audio.m3u8` (written when the export has sound).
    pub audio_media: String,
    /// `<stem>_audio_init.mp4`.
    pub audio_init: String,
    /// `<stem>_audio_`: sound segment `n` is `<prefix><n:05>.m4s`.
    pub audio_segment_prefix: String,
    /// `<stem>_sub_`: subtitle track `t` (from 1) has the playlist `<prefix><t>.m3u8`, segment
    /// `n` `<prefix><t>_<n:05>.vtt` and, for DASH, the whole file `<prefix><t>.vtt`.
    pub subtitle_prefix: String,
}

impl HlsFiles {
    pub fn segment(&self, n: usize) -> String {
        format!("{}{n:05}.m4s", self.segment_prefix)
    }
    pub fn audio_segment(&self, n: usize) -> String {
        format!("{}{n:05}.m4s", self.audio_segment_prefix)
    }
    /// Further sound `n` (from 1, [`ExportSettings::hls_audio_renditions`]): its media playlist
    /// `<stem>_audio_<n>.m3u8`.
    pub fn audio_rendition_media(&self, n: usize) -> String {
        format!("{}{n}.m3u8", self.audio_segment_prefix)
    }
    /// `<stem>_audio_<n>_init.mp4`.
    pub fn audio_rendition_init(&self, n: usize) -> String {
        format!("{}{n}_init.mp4", self.audio_segment_prefix)
    }
    /// `<stem>_audio_<n>_`: its segment `i` is `<prefix><i:05>.m4s`.
    pub fn audio_rendition_prefix(&self, n: usize) -> String {
        format!("{}{n}_", self.audio_segment_prefix)
    }
    pub fn subtitle_media(&self, track: usize) -> String {
        format!("{}{track}.m3u8", self.subtitle_prefix)
    }
    pub fn subtitle_segment(&self, track: usize, n: usize) -> String {
        format!("{}{track}_{n:05}.vtt", self.subtitle_prefix)
    }
    pub fn subtitle_file(&self, track: usize) -> String {
        format!("{}{track}.vtt", self.subtitle_prefix)
    }
}

/// Where an HLS export to `path` writes its files.
pub fn hls_files(path: &str, height: u32) -> HlsFiles {
    let p = std::path::Path::new(path);
    let stem = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "export".into());
    let at = |name: String| match p.parent().filter(|d| !d.as_os_str().is_empty()) {
        Some(d) => d.join(name).to_string_lossy().to_string(),
        None => name,
    };
    HlsFiles {
        multivariant: path.to_string(),
        media: at(format!("{stem}_{height}p.m3u8")),
        init: at(format!("{stem}_{height}p_init.mp4")),
        segment_prefix: at(format!("{stem}_{height}p_")),
        audio_media: at(format!("{stem}_audio.m3u8")),
        audio_init: at(format!("{stem}_audio_init.mp4")),
        audio_segment_prefix: at(format!("{stem}_audio_")),
        subtitle_prefix: at(format!("{stem}_sub_")),
    }
}

/// One picture rendition an HLS export encodes ([`hls_rungs`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HlsRendition {
    pub width: u32,
    pub height: u32,
    /// Target video bitrate in kbit/s.
    pub bitrate_kbps: u32,
}

/// The picture renditions of an HLS ladder for an output of `out_w`×`out_h`, the tallest first.
/// Rungs taller than the output are left out (no upscaling); when that leaves none, the tallest
/// rung is encoded at the output size. Sizes are even, the width keeps the output's aspect ratio.
/// An empty ladder gives no renditions (the export then writes one at the output size).
pub fn hls_rungs(ladder: &[crate::HlsRung], out_w: u32, out_h: u32) -> Vec<HlsRendition> {
    let (out_w, out_h) = (out_w.max(2), out_h.max(2));
    let mut rungs: Vec<HlsRendition> = Vec::new();
    let mut fitting: Vec<&crate::HlsRung> = ladder.iter().filter(|r| r.height > 0 && r.height <= out_h).collect();
    fitting.sort_by_key(|r| std::cmp::Reverse(r.height));
    for r in fitting {
        let height = (r.height & !1).max(2);
        let width = ((u64::from(out_w) * u64::from(height) + u64::from(out_h) / 2) / u64::from(out_h)) as u32 & !1;
        if rungs.iter().any(|o| o.height == height) {
            continue;
        }
        rungs.push(HlsRendition { width: width.max(2), height, bitrate_kbps: r.bitrate_kbps });
    }
    if rungs.is_empty()
        && let Some(top) = ladder.iter().max_by_key(|r| r.height)
    {
        rungs.push(HlsRendition { width: out_w & !1, height: out_h & !1, bitrate_kbps: top.bitrate_kbps });
    }
    rungs
}

/// Heights of the "HLS ABR Ladder" preset's renditions (plan D1).
pub const AUTO_LADDER_HEIGHTS: [u32; 4] = [1080, 720, 480, 360];

/// Target bitrates in kbit/s at up to 30 fps for [`AUTO_LADDER_HEIGHTS`] (plan D1).
const AUTO_LADDER_KBPS: [u32; 4] = [6000, 3000, 1500, 800];

/// The "HLS ABR Ladder" preset's renditions, each with an automatic bitrate ([`hls_rung_kbps`]).
pub fn hls_auto_ladder() -> Vec<crate::HlsRung> {
    AUTO_LADDER_HEIGHTS.iter().map(|&height| crate::HlsRung { height, bitrate_kbps: 0 }).collect()
}

/// The automatic target bitrate of a `height`-line rendition at `rate`: the preset's value for
/// its heights, otherwise the nearest one scaled by the line count squared; 1.5 times as much
/// above 30 fps. Always between 100 and 500 000 kbit/s.
pub fn hls_rung_kbps(height: u32, rate: FrameRate) -> u32 {
    let (base_h, base_kbps) = AUTO_LADDER_HEIGHTS
        .iter()
        .zip(AUTO_LADDER_KBPS)
        .min_by_key(|(h, _)| h.abs_diff(height))
        .map(|(&h, k)| (u64::from(h), u64::from(k)))
        .unwrap_or((1080, 6000));
    let h = u64::from(height.max(1));
    let mut kbps = base_kbps.saturating_mul(h).saturating_mul(h) / (base_h * base_h);
    if rate.den > 0 && i128::from(rate.num) > 30 * i128::from(rate.den) {
        kbps = kbps.saturating_mul(3) / 2;
    }
    kbps.clamp(100, 500_000) as u32
}

/// Parses an HLS ladder as the CLI and the control channel write it: `auto` (the preset's
/// ladder), `off` or an empty text (one rendition), or comma-separated heights, each optionally
/// with its bitrate in kbit/s (`1080,720:2500,480`); a missing bitrate is automatic.
pub fn parse_hls_ladder(text: &str) -> std::result::Result<Vec<crate::HlsRung>, String> {
    let text = text.trim();
    match text.to_ascii_lowercase().as_str() {
        "auto" => return Ok(hls_auto_ladder()),
        "" | "off" | "none" => return Ok(Vec::new()),
        _ => {}
    }
    text.split(',')
        .map(|part| {
            let part = part.trim();
            let (h, k) = part.split_once(':').map_or((part, None), |(h, k)| (h, Some(k)));
            let height =
                h.trim().trim_end_matches(['p', 'P']).parse::<u32>().map_err(|_| format!("HLS ladder: \"{part}\" is not a height such as 720 or 720:3000"))?;
            let bitrate_kbps = match k {
                None => 0,
                Some(k) => k.trim().parse::<u32>().map_err(|_| format!("HLS ladder: \"{part}\" has no bitrate in kbit/s after the colon"))?,
            };
            Ok(crate::HlsRung { height, bitrate_kbps })
        })
        .collect()
}

/// The file name of `path` (playlists refer to files next to them).
fn file_name(path: &str) -> String {
    std::path::Path::new(path).file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()
}

/// The RFC 6381 `CODECS` entry of a video sample entry (`avc1.PPCCLL`).
pub(crate) fn video_codecs(entry: &SampleEntry) -> String {
    match &entry.codec {
        CodecConfig::Avc(c) => format!("avc1.{:02x}{:02x}{:02x}", c.profile, c.compatibility, c.level),
        _ => "avc1.640028".into(),
    }
}

fn mux_err(e: cfa4_isobmff::Error) -> ExportError {
    ExportError::Io(e.to_string())
}

/// One picture rendition of an HLS export.
pub(crate) struct HlsVideo {
    pub width: u32,
    pub height: u32,
    pub entry: SampleEntry,
    pub timescale: u32,
    /// The B-frame delay in the video timescale: subtracted from composition offsets so that the
    /// first picture is presented at 0.
    pub delay: i64,
}

/// Everything the HLS muxer needs from the export.
pub(crate) struct HlsSetup<'a> {
    pub settings: &'a ExportSettings,
    pub rate: FrameRate,
    /// The picture renditions, the largest first: its key frames decide where segments are cut,
    /// and every other rendition must have a key frame at the same times. All share one timescale.
    pub videos: Vec<HlsVideo>,
    /// Chapters written to the init segments (`moov/udta/chpl`).
    pub chapters: Vec<cfa4_isobmff::Chapter>,
    /// The sounds, the full mix first (none without sound). All share one sample rate.
    pub audio: Vec<HlsAudio>,
    /// Subtitle tracks, timed from the first exported frame ([`ExportSettings::hls_subtitles`]).
    pub subtitles: Vec<HlsSubtitle>,
}

/// A sound of an HLS export: a rendition of the `audio` group.
pub(crate) struct HlsAudio {
    pub entry: SampleEntry,
    pub sample_rate: u32,
    /// Encoder delay (priming) in samples.
    pub priming: u32,
    /// `NAME`.
    pub name: String,
    /// `LANGUAGE` (left out when empty).
    pub language: String,
    /// `DEFAULT=YES` (exactly one sound has it).
    pub default: bool,
    /// The full mix (DASH `Role` main) or a mix of some tracks (alternate / commentary).
    pub main: bool,
}

/// A subtitle track of an HLS export: a WebVTT rendition in the `subs` group.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct HlsSubtitle {
    /// `NAME` (the caption track's name).
    pub name: String,
    /// `LANGUAGE` (BCP-47; left out when empty).
    pub language: String,
    pub doc: cfa4_captions::Document,
}

/// One written segment.
struct Segment {
    name: String,
    seconds: f64,
    /// Duration in the track's timescale (the DASH `SegmentTimeline`).
    duration: u64,
    bytes: u64,
}

/// A sound rendition: its own fragmented MP4 (CMAF: one track per file), cut at the same times
/// as the picture.
struct AudioRendition {
    frag: FragmentedWriter<Vec<u8>>,
    track: usize,
    channels: u32,
    sample_rate: u32,
    segments: Vec<Segment>,
    /// Decode time where the next sound segment starts.
    seg_start: u64,
    /// AAC access units not in a segment yet: decode time, data, duration.
    queue: VecDeque<(u64, Vec<u8>, u32)>,
    /// Decode time after the last access unit received.
    end: u64,
    media: String,
    init: String,
    segment_prefix: String,
    name: String,
    language: String,
    default: bool,
    main: bool,
}

impl AudioRendition {
    fn segment(&self, n: usize) -> String {
        format!("{}{n:05}.m4s", self.segment_prefix)
    }
}

/// A picture rendition: its own fragmented MP4, media playlist and segments.
struct VideoRendition {
    files: HlsFiles,
    frag: FragmentedWriter<Vec<u8>>,
    track: usize,
    delay: i64,
    /// Packets not in a segment yet, with their decode times.
    queue: VecDeque<(u64, EncodedPacket)>,
    /// Decode time after the last packet received.
    end: u64,
    /// Decode time where the next segment starts.
    seg_start: u64,
    segments: Vec<Segment>,
    /// How many of the muxer's cut times this rendition's packets have passed (renditions after
    /// the first check that a key frame starts each cut).
    cuts_seen: usize,
    /// `CODECS` of the picture alone (the sound is `mp4a.40.2`).
    codecs: String,
    width: u32,
    height: u32,
}

/// An HLS export in progress: each picture rendition and the sound in separate segments (one
/// track per fragmented MP4), each with a media playlist; the multivariant playlist lists one
/// variant per picture rendition and declares the sound as an `EXT-X-MEDIA` audio group the
/// variants refer to.
pub(crate) struct HlsMux {
    settings: ExportSettings,
    videos: Vec<VideoRendition>,
    /// The sounds, the full mix first.
    audio: Vec<AudioRendition>,
    v_ts: u64,
    a_ts: u64,
    /// Every cut time so far (decode times of the first rendition's key frames that start a segment).
    cut_times: Vec<u64>,
    /// How many of `cut_times` have been written as segments.
    cuts_done: usize,
    last_cut: u64,
    /// Bytes written (playlists included at the end).
    bytes: u64,
    rate: FrameRate,
    /// Target segment length in the video timescale.
    target: u64,
    subtitles: Vec<HlsSubtitle>,
}

impl HlsMux {
    pub fn new(s: HlsSetup<'_>) -> Result<Self> {
        let Some(first) = s.videos.first() else {
            return Err(ExportError::Encode("internal: an HLS export needs a picture rendition".into()));
        };
        let v_timescale = first.timescale.max(1);
        for (i, v) in s.videos.iter().enumerate() {
            if v.timescale.max(1) != v_timescale {
                return Err(ExportError::Encode("internal: HLS picture renditions must share one timescale".into()));
            }
            if s.videos[..i].iter().any(|o| o.height == v.height) {
                return Err(ExportError::Unsupported(format!("the HLS ladder lists {}p twice", v.height)));
            }
        }
        let mut opts = WriterOptions::new(Brand::Mp4);
        opts.metadata = s.settings.metadata.udta();
        opts.chapters = s.chapters;
        let mut bytes = 0u64;
        let mut videos = Vec::with_capacity(s.videos.len());
        for v in s.videos {
            let files = hls_files(&s.settings.path, v.height);
            let mut frag = FragmentedWriter::new(Vec::new(), opts.clone());
            let codecs = video_codecs(&v.entry);
            let track = frag.add_track(TrackConfig::new(v.entry, v_timescale)).map_err(mux_err)?;
            frag.write_init_segment().map_err(mux_err)?;
            let init = std::mem::take(frag.get_mut());
            bytes = bytes.saturating_add(write_output(s.settings, &files.init, init)?);
            videos.push(VideoRendition {
                files,
                frag,
                track,
                delay: v.delay,
                queue: VecDeque::new(),
                end: 0,
                seg_start: 0,
                segments: Vec::new(),
                cuts_seen: 0,
                codecs,
                width: v.width,
                height: v.height,
            });
        }
        let a_ts = s.audio.first().map_or(1, |a| u64::from(a.sample_rate.max(1)));
        let mut audio = Vec::with_capacity(s.audio.len());
        for (n, a) in s.audio.into_iter().enumerate() {
            if u64::from(a.sample_rate.max(1)) != a_ts {
                return Err(ExportError::Encode("internal: HLS sounds must share one sample rate".into()));
            }
            let files = &videos[0].files;
            let (media, init_path, segment_prefix) = if n == 0 {
                (files.audio_media.clone(), files.audio_init.clone(), files.audio_segment_prefix.clone())
            } else {
                (files.audio_rendition_media(n), files.audio_rendition_init(n), files.audio_rendition_prefix(n))
            };
            let channels = a.entry.audio.as_ref().map_or(2, |e| e.channels);
            let mut c = TrackConfig::new(a.entry, a.sample_rate);
            c.media_start = Some(i64::from(a.priming));
            let mut frag = FragmentedWriter::new(Vec::new(), opts.clone());
            let track = frag.add_track(c).map_err(mux_err)?;
            frag.write_init_segment().map_err(mux_err)?;
            let init = std::mem::take(frag.get_mut());
            bytes = bytes.saturating_add(write_output(s.settings, &init_path, init)?);
            audio.push(AudioRendition {
                frag,
                track,
                channels,
                sample_rate: a.sample_rate,
                segments: Vec::new(),
                seg_start: 0,
                queue: VecDeque::new(),
                end: 0,
                media,
                init: init_path,
                segment_prefix,
                name: a.name,
                language: a.language,
                default: a.default,
                main: a.main,
            });
        }
        Ok(HlsMux {
            settings: s.settings.clone(),
            videos,
            audio,
            v_ts: u64::from(v_timescale),
            a_ts,
            cut_times: Vec::new(),
            cuts_done: 0,
            last_cut: 0,
            bytes,
            rate: s.rate,
            target: u64::from(s.settings.segment_seconds()).saturating_mul(u64::from(v_timescale)),
            subtitles: s.subtitles,
        })
    }

    /// Encoded packets of picture rendition `rendition` (an index into [`HlsSetup::videos`]).
    /// The first rendition's packets for a stretch of time must come before the others' (its key
    /// frames decide the cuts the others are checked against).
    pub fn write_video(&mut self, rendition: usize, packets: Vec<EncodedPacket>) -> Result<()> {
        if rendition >= self.videos.len() {
            return Err(ExportError::Encode(format!("internal: no HLS picture rendition {rendition}")));
        }
        for p in packets {
            let end = self.videos[rendition].end;
            if rendition == 0 {
                if p.key && end > self.last_cut && end - self.last_cut >= self.target {
                    self.cut_times.push(end);
                    self.last_cut = end;
                }
            } else {
                let v = &mut self.videos[rendition];
                if self.cut_times.get(v.cuts_seen).is_some_and(|&t| t < end) {
                    // a cut this rendition has passed without a packet starting there
                    return Err(ExportError::Encode(format!("internal: the {}p rendition has no picture where a segment starts", v.height)));
                }
                if self.cut_times.get(v.cuts_seen) == Some(&end) {
                    if !p.key {
                        return Err(ExportError::Encode(format!("internal: the {}p rendition has no key frame where a segment starts", v.height)));
                    }
                    v.cuts_seen += 1;
                }
            }
            let v = &mut self.videos[rendition];
            v.end = end.saturating_add(u64::from(p.duration));
            v.queue.push_back((end, p));
        }
        self.pump()
    }

    /// AAC access units of sound `rendition` (an index into [`HlsSetup::audio`]) with their
    /// durations (samples).
    pub fn write_audio(&mut self, rendition: usize, units: Vec<(Vec<u8>, u32)>) -> Result<()> {
        let Some(a) = self.audio.get_mut(rendition) else {
            return Err(ExportError::Encode(format!("internal: no HLS sound {rendition}")));
        };
        for (au, d) in units {
            a.queue.push_back((a.end, au, d));
            a.end = a.end.saturating_add(u64::from(d));
        }
        self.pump()
    }

    /// Whether every sound has reached video time `t`.
    fn audio_reached(&self, t: u64) -> bool {
        self.audio.iter().all(|a| u128::from(a.end) * u128::from(self.v_ts) >= u128::from(t) * u128::from(self.a_ts))
    }

    /// Whether every picture rendition has received its packets up to video time `t`, and the
    /// ones after the first the packet that starts there (so its key frame has been checked).
    fn video_reached(&self, t: u64) -> bool {
        self.videos.iter().enumerate().all(|(i, v)| if i == 0 { v.end >= t } else { v.end > t })
    }

    fn pump(&mut self) -> Result<()> {
        while let Some(&t) = self.cut_times.get(self.cuts_done) {
            if !self.audio_reached(t) || !self.video_reached(t) {
                break;
            }
            self.cuts_done += 1;
            self.segment(t)?;
        }
        Ok(())
    }

    /// Write the samples before video time `end` as the next segment of every rendition.
    fn segment(&mut self, end: u64) -> Result<()> {
        for v in &mut self.videos {
            let mut last = v.seg_start;
            while v.queue.front().is_some_and(|(dts, _)| *dts < end) {
                let Some((dts, p)) = v.queue.pop_front() else { break };
                last = dts.saturating_add(u64::from(p.duration));
                let cto = i64::from(p.composition_offset).saturating_sub(v.delay);
                let cto = i32::try_from(cto).unwrap_or(0);
                v.frag.write_sample(v.track, WriteSample { data: &p.data, duration: p.duration, composition_offset: cto, is_sync: p.key }).map_err(mux_err)?;
            }
            v.frag.flush_fragment().map_err(mux_err)?;
            let data = std::mem::take(v.frag.get_mut());
            if !data.is_empty() {
                let path = v.files.segment(v.segments.len());
                let n = write_output(&self.settings, &path, data)?;
                self.bytes = self.bytes.saturating_add(n);
                let duration = last.saturating_sub(v.seg_start);
                let seconds = duration as f64 / self.v_ts as f64;
                v.segments.push(Segment { name: file_name(&path), seconds, duration, bytes: n });
                v.seg_start = last;
            }
        }
        self.audio_segment(end)
    }

    /// Write each sound before video time `end` as its next segment.
    fn audio_segment(&mut self, end: u64) -> Result<()> {
        let (v_ts, a_ts) = (u128::from(self.v_ts), u128::from(self.a_ts));
        for a in &mut self.audio {
            let mut last = a.seg_start;
            while a.queue.front().is_some_and(|(dts, ..)| u128::from(*dts) * v_ts < u128::from(end) * a_ts) {
                let Some((dts, au, d)) = a.queue.pop_front() else { break };
                last = dts.saturating_add(u64::from(d));
                a.frag.write_sample(a.track, WriteSample { data: &au, duration: d, composition_offset: 0, is_sync: true }).map_err(mux_err)?;
            }
            a.frag.flush_fragment().map_err(mux_err)?;
            let data = std::mem::take(a.frag.get_mut());
            if data.is_empty() {
                continue;
            }
            let path = a.segment(a.segments.len());
            let n = write_output(&self.settings, &path, data)?;
            self.bytes = self.bytes.saturating_add(n);
            let duration = last.saturating_sub(a.seg_start);
            let seconds = duration as f64 / self.a_ts as f64;
            a.segments.push(Segment { name: file_name(&path), seconds, duration, bytes: n });
            a.seg_start = last;
        }
        Ok(())
    }

    /// Write the last segment and the playlists; returns (total bytes, files besides the path).
    pub fn finish(mut self) -> Result<(u64, Vec<String>)> {
        // every cut, then everything left
        while let Some(&t) = self.cut_times.get(self.cuts_done) {
            self.cuts_done += 1;
            self.segment(t)?;
        }
        self.segment(u64::MAX)?;
        let mut extra = Vec::new();
        for v in &self.videos {
            let media = media_playlist(&v.segments, &v.files.init);
            self.bytes = self.bytes.saturating_add(write_output(&self.settings, &v.files.media, media.into_bytes())?);
            extra.extend([v.files.media.clone(), v.files.init.clone()]);
            extra.extend((0..v.segments.len()).map(|n| v.files.segment(n)));
        }
        let files = self.videos[0].files.clone();
        for a in &self.audio {
            let media = media_playlist(&a.segments, &a.init);
            self.bytes = self.bytes.saturating_add(write_output(&self.settings, &a.media, media.into_bytes())?);
            extra.extend([a.media.clone(), a.init.clone()]);
            extra.extend((0..a.segments.len()).map(|n| a.segment(n)));
        }
        let sub_bandwidth = self.write_subtitles(&mut extra)?;
        if self.settings.dash_manifest {
            let mpd = self.dash_manifest(&sub_bandwidth);
            let path = dash_files(&files.multivariant);
            self.bytes = self.bytes.saturating_add(write_output(&self.settings, &path, mpd.into_bytes())?);
            extra.push(path);
        }
        let multivariant = self.multivariant_playlist();
        self.bytes = self.bytes.saturating_add(write_output(&self.settings, &files.multivariant, multivariant.into_bytes())?);
        Ok((self.bytes, extra))
    }

    /// Every subtitle track's segments and media playlist (and, for DASH, its whole file), cut at
    /// the picture's segment edges; returns each track's bits per second.
    fn write_subtitles(&mut self, extra: &mut Vec<String>) -> Result<Vec<u64>> {
        let files = self.videos[0].files.clone();
        let edges = self.segment_edges();
        let total: f64 = self.videos[0].segments.iter().map(|s| s.seconds).sum();
        let mut bandwidth = Vec::with_capacity(self.subtitles.len());
        for (i, sub) in self.subtitles.iter().enumerate() {
            let track = i + 1;
            let mut segments = Vec::with_capacity(self.videos[0].segments.len());
            for (n, v) in self.videos[0].segments.iter().enumerate() {
                let (from, to) = (edges[n], edges.get(n + 1).copied().filter(|_| n + 2 < edges.len()).unwrap_or(cfa4_time::Tick::MAX));
                let text = cfa4_captions::vtt::write_segment(&sub.doc, from, to, 0);
                let path = files.subtitle_segment(track, n);
                let bytes = write_output(&self.settings, &path, text.into_bytes())?;
                self.bytes = self.bytes.saturating_add(bytes);
                segments.push(Segment { name: file_name(&path), seconds: v.seconds, duration: v.duration, bytes });
                extra.push(path);
            }
            let media = subtitle_playlist(&segments);
            self.bytes = self.bytes.saturating_add(write_output(&self.settings, &files.subtitle_media(track), media.into_bytes())?);
            extra.push(files.subtitle_media(track));
            let mut bytes: u64 = segments.iter().map(|s| s.bytes).sum();
            if self.settings.dash_manifest {
                let whole = cfa4_captions::vtt::write(&sub.doc).into_bytes();
                bytes = whole.len() as u64;
                self.bytes = self.bytes.saturating_add(write_output(&self.settings, &files.subtitle_file(track), whole)?);
                extra.push(files.subtitle_file(track));
            }
            bandwidth.push(if total > 0.0 { (bytes as f64 * 8.0 / total).ceil() as u64 } else { 0 });
        }
        Ok(bandwidth)
    }

    /// The times where the first rendition's segments start, then where the last one ends.
    fn segment_edges(&self) -> Vec<cfa4_time::Tick> {
        let ts = u128::from(self.v_ts.max(1));
        let mut at = 0u64;
        let mut edges = vec![cfa4_time::Tick::ZERO];
        for s in &self.videos[0].segments {
            at = at.saturating_add(s.duration);
            let t = u128::from(at) * u128::from(cfa4_time::TICKS_PER_SECOND.unsigned_abs()) / ts;
            edges.push(cfa4_time::Tick(i64::try_from(t).unwrap_or(i64::MAX)));
        }
        edges
    }

    /// The DASH manifest over the same init and media segments as the playlists.
    fn dash_manifest(&self, sub_bandwidth: &[u64]) -> String {
        let segments = |s: &[Segment]| s.iter().map(|s| s.duration).collect::<Vec<u64>>();
        let single = self.videos.len() == 1;
        let mut reps: Vec<DashRepresentation> = self
            .videos
            .iter()
            .map(|v| DashRepresentation {
                id: if single { "video".into() } else { format!("video_{}p", v.height) },
                media: DashMedia::Video { width: v.width, height: v.height, frame_rate: (self.rate.num, self.rate.den) },
                codecs: v.codecs.clone(),
                bandwidth: rates(&v.segments).0,
                timescale: u32::try_from(self.v_ts).unwrap_or(u32::MAX),
                init: file_name(&v.files.init),
                segment_prefix: file_name(&v.files.segment_prefix),
                start: 0,
                segments: segments(&v.segments),
                adaptation: DashAdaptation::default(),
            })
            .collect();
        // with further sounds (or a language) each sound gets its own AdaptationSet with its
        // `lang` and `Role`; a lone sound without a language is written as before
        let labelled = self.audio.len() > 1 || self.audio.iter().any(|a| !a.language.is_empty());
        for (n, a) in self.audio.iter().enumerate() {
            reps.push(DashRepresentation {
                id: if n == 0 { "audio".into() } else { format!("audio_{n}") },
                media: DashMedia::Audio { sample_rate: a.sample_rate, channels: u16::try_from(a.channels).unwrap_or(2) },
                codecs: AUDIO_CODECS.into(),
                bandwidth: rates(&a.segments).0,
                timescale: a.sample_rate.max(1),
                init: file_name(&a.init),
                segment_prefix: file_name(&a.segment_prefix),
                start: 0,
                segments: segments(&a.segments),
                adaptation: if labelled {
                    DashAdaptation { set: n, language: a.language.clone(), role: dash_role(a).into() }
                } else {
                    DashAdaptation::default()
                },
            });
        }
        let files = &self.videos[0].files;
        let texts: Vec<DashText> = self
            .subtitles
            .iter()
            .enumerate()
            .map(|(i, s)| DashText {
                id: format!("sub_{}", i + 1),
                language: s.language.clone(),
                file: file_name(&files.subtitle_file(i + 1)),
                bandwidth: sub_bandwidth.get(i).copied().unwrap_or(0),
            })
            .collect();
        let seconds: f64 = self.videos[0].segments.iter().map(|s| s.seconds).sum();
        dash_mpd_with_text(seconds, &reps, &texts)
    }

    fn multivariant_playlist(&self) -> String {
        // a variant's bandwidth counts the largest sound of the group (RFC 8216 §4.3.4.2)
        let (a_peak, a_avg) = self.audio.iter().map(|a| rates(&a.segments)).fold((0, 0), |(p, v), (q, w)| (p.max(q), v.max(w)));
        let fps = self.rate.as_f64();
        let mut m = String::from("#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-INDEPENDENT-SEGMENTS\n");
        for a in &self.audio {
            let _ = write!(m, "#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"{AUDIO_GROUP}\",NAME=\"{}\"", quoted(&a.name, "Audio"));
            if !a.language.is_empty() {
                let _ = write!(m, ",LANGUAGE=\"{}\"", quoted(&a.language, ""));
            }
            let _ = writeln!(m, ",DEFAULT={},AUTOSELECT=YES,CHANNELS=\"{}\",URI=\"{}\"", if a.default { "YES" } else { "NO" }, a.channels, file_name(&a.media));
        }
        for (i, s) in self.subtitles.iter().enumerate() {
            let _ = write!(m, "#EXT-X-MEDIA:TYPE=SUBTITLES,GROUP-ID=\"{SUBTITLE_GROUP}\",NAME=\"{}\"", quoted(&s.name, &format!("Subtitles {}", i + 1)));
            if !s.language.trim().is_empty() {
                let _ = write!(m, ",LANGUAGE=\"{}\"", quoted(&s.language, ""));
            }
            let _ =
                writeln!(m, ",DEFAULT={},AUTOSELECT=YES,URI=\"{}\"", if i == 0 { "YES" } else { "NO" }, file_name(&self.videos[0].files.subtitle_media(i + 1)));
        }
        // the variants by falling bandwidth (plan D7); each covers the picture plus the sound it
        // plays with (RFC 8216 §4.3.4.2)
        let mut variants: Vec<(u64, u64, &VideoRendition)> = self
            .videos
            .iter()
            .map(|v| {
                let (peak, avg) = rates(&v.segments);
                (peak.saturating_add(a_peak).max(1), avg.saturating_add(a_avg).max(1), v)
            })
            .collect();
        variants.sort_by(|a, b| b.0.cmp(&a.0).then(b.2.height.cmp(&a.2.height)));
        for (peak, avg, v) in variants {
            let _ = write!(
                m,
                "#EXT-X-STREAM-INF:BANDWIDTH={peak},AVERAGE-BANDWIDTH={avg},CODECS=\"{}\",RESOLUTION={}x{},FRAME-RATE={:.3}",
                if self.audio.is_empty() { v.codecs.clone() } else { format!("{},{AUDIO_CODECS}", v.codecs) },
                v.width,
                v.height,
                if fps.is_finite() { fps } else { 0.0 },
            );
            if !self.audio.is_empty() {
                let _ = write!(m, ",AUDIO=\"{AUDIO_GROUP}\"");
            }
            if !self.subtitles.is_empty() {
                let _ = write!(m, ",SUBTITLES=\"{SUBTITLE_GROUP}\"");
            }
            let _ = writeln!(m, "\n{}", file_name(&v.files.media));
        }
        m
    }
}

/// `GROUP-ID` of the sound rendition.
const AUDIO_GROUP: &str = "audio";

/// The DASH `Role` of a sound: `main` for the full mix, `commentary` when its name says so,
/// otherwise `alternate`.
fn dash_role(a: &AudioRendition) -> &'static str {
    if a.main {
        "main"
    } else if a.name.to_lowercase().contains("comment") {
        "commentary"
    } else {
        "alternate"
    }
}

/// `GROUP-ID` of the subtitle renditions.
const SUBTITLE_GROUP: &str = "subs";

/// A quoted-string attribute value (RFC 8216 §4.2): no double quote, CR or LF; `fallback` when
/// nothing is left.
fn quoted(text: &str, fallback: &str) -> String {
    let s: String = text.chars().filter(|c| !matches!(c, '"' | '\r' | '\n')).collect();
    let s = s.trim();
    if s.is_empty() { fallback.to_string() } else { s.to_string() }
}

/// A VOD media playlist of WebVTT segments (no init segment).
fn subtitle_playlist(segments: &[Segment]) -> String {
    let target = segments.iter().map(|s| s.seconds.round() as u64).max().unwrap_or(0).max(1);
    let mut m = format!("#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-TARGETDURATION:{target}\n#EXT-X-MEDIA-SEQUENCE:0\n#EXT-X-PLAYLIST-TYPE:VOD\n");
    for s in segments {
        let _ = write!(m, "#EXTINF:{:.5},\n{}\n", s.seconds, s.name);
    }
    m += "#EXT-X-ENDLIST\n";
    m
}

/// RFC 6381 codecs entry of the sound (AAC-LC).
const AUDIO_CODECS: &str = "mp4a.40.2";

/// Peak and average bits per second of a rendition's segments.
fn rates(segments: &[Segment]) -> (u64, u64) {
    let bits = |s: &Segment| if s.seconds > 0.0 { s.bytes as f64 * 8.0 / s.seconds } else { 0.0 };
    let peak = segments.iter().map(bits).fold(0.0, f64::max).ceil() as u64;
    let seconds: f64 = segments.iter().map(|s| s.seconds).sum();
    let bytes: u64 = segments.iter().map(|s| s.bytes).sum();
    let average = if seconds > 0.0 { (bytes as f64 * 8.0 / seconds).ceil() as u64 } else { 0 };
    (peak, average)
}

/// A VOD media playlist of `segments` after the init segment `init`.
fn media_playlist(segments: &[Segment], init: &str) -> String {
    // EXTINF durations rounded to the nearest second never exceed the target (RFC 8216 §4.3.3.1)
    let target = segments.iter().map(|s| s.seconds.round() as u64).max().unwrap_or(0).max(1);
    let mut m = format!(
        "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-TARGETDURATION:{target}\n#EXT-X-MEDIA-SEQUENCE:0\n#EXT-X-PLAYLIST-TYPE:VOD\n#EXT-X-INDEPENDENT-SEGMENTS\n#EXT-X-MAP:URI=\"{}\"\n",
        file_name(init)
    );
    for s in segments {
        let _ = write!(m, "#EXTINF:{:.5},\n{}\n", s.seconds, s.name);
    }
    m += "#EXT-X-ENDLIST\n";
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_next_to_the_playlist() {
        let f = hls_files("/out/Demo.m3u8", 720);
        assert_eq!(f.multivariant, "/out/Demo.m3u8");
        assert_eq!(f.media, "/out/Demo_720p.m3u8");
        assert_eq!(f.init, "/out/Demo_720p_init.mp4");
        assert_eq!(f.segment(3), "/out/Demo_720p_00003.m4s");
        assert_eq!((f.audio_media.as_str(), f.audio_init.as_str()), ("/out/Demo_audio.m3u8", "/out/Demo_audio_init.mp4"));
        assert_eq!(f.audio_segment(3), "/out/Demo_audio_00003.m4s");
        assert_eq!(hls_files("Demo.m3u8", 1080).media, "Demo_1080p.m3u8");
        assert_eq!(f.subtitle_media(2), "/out/Demo_sub_2.m3u8");
        assert_eq!(f.subtitle_segment(2, 7), "/out/Demo_sub_2_00007.vtt");
        assert_eq!(f.subtitle_file(1), "/out/Demo_sub_1.vtt");
    }

    /// An in-memory HLS export of `heights` (no sound): returns the mux and the written files.
    fn ladder(heights: &[u32], seconds: u32) -> (Result<HlsMux>, std::sync::Arc<std::sync::Mutex<std::collections::BTreeMap<String, Vec<u8>>>>) {
        let files = std::sync::Arc::new(std::sync::Mutex::new(std::collections::BTreeMap::new()));
        let sink = files.clone();
        let settings = ExportSettings {
            path: "/out/Demo.m3u8".into(),
            hls_segment_seconds: Some(seconds),
            dash_manifest: true,
            sink: Some(crate::OutputSink(std::sync::Arc::new(move |path: &str, data: Vec<u8>| {
                sink.lock().unwrap_or_else(|e| e.into_inner()).insert(path.to_string(), data);
                Ok(())
            }))),
            ..Default::default()
        };
        let videos = heights
            .iter()
            .map(|&h| {
                let mut c = cfa4_isobmff::AvcConfig::new(vec![vec![0x67, 0x64, 0, 0x28]], vec![vec![0x68]], 4);
                (c.profile, c.compatibility, c.level) = (100, 0, 40);
                HlsVideo {
                    width: h * 16 / 9,
                    height: h,
                    entry: SampleEntry::avc(c, u16::try_from(h * 16 / 9).unwrap(), u16::try_from(h).unwrap()),
                    timescale: 24,
                    delay: 0,
                }
            })
            .collect();
        let mux =
            HlsMux::new(HlsSetup { settings: &settings, rate: FrameRate::FPS_24, videos, chapters: Vec::new(), audio: Vec::new(), subtitles: Vec::new() });
        (mux, files)
    }

    /// `n` one-tick packets from frame `from`, a key frame every 24, `size` bytes each.
    fn packets(from: u32, n: u32, size: usize) -> Vec<EncodedPacket> {
        (from..from + n).map(|i| EncodedPacket { data: vec![0; size], key: i % 24 == 0, duration: 1, composition_offset: 0 }).collect()
    }

    #[test]
    fn a_ladder_cuts_every_rendition_at_the_same_times() {
        let (mux, files) = ladder(&[720, 360], 2);
        let mut mux = mux.unwrap();
        // five seconds in batches of 10 frames, the first rendition first
        for from in (0..120).step_by(10) {
            mux.write_video(0, packets(from, 10, 400)).unwrap();
            mux.write_video(1, packets(from, 10, 100)).unwrap();
        }
        let (bytes, extra) = mux.finish().unwrap();
        let files = files.lock().unwrap();
        assert_eq!(bytes, files.values().map(|d| d.len() as u64).sum::<u64>());
        for h in [720, 360] {
            let f = hls_files("/out/Demo.m3u8", h);
            let media = String::from_utf8(files[&f.media].clone()).unwrap();
            let durations: Vec<&str> = media.lines().filter_map(|l| l.strip_prefix("#EXTINF:")).collect();
            assert_eq!(durations, ["2.00000,", "2.00000,", "1.00000,"], "{media}");
            assert!(files.contains_key(&f.init) && files.contains_key(&f.segment(2)) && extra.contains(&f.segment(2)));
        }
        // one variant per rendition, the higher bandwidth first; no sound group
        let m = String::from_utf8(files["/out/Demo.m3u8"].clone()).unwrap();
        let variants: Vec<&str> = m.lines().filter(|l| !l.starts_with('#')).collect();
        assert_eq!(variants, ["Demo_720p.m3u8", "Demo_360p.m3u8"], "{m}");
        assert!(m.contains("RESOLUTION=1280x720") && m.contains("RESOLUTION=640x360") && !m.contains("AUDIO"), "{m}");
        // DASH: both in one AdaptationSet, named by height
        let mpd = String::from_utf8(files["/out/Demo.mpd"].clone()).unwrap();
        assert_eq!(mpd.matches("<AdaptationSet").count(), 1, "{mpd}");
        assert!(mpd.contains("id=\"video_720p\"") && mpd.contains("id=\"video_360p\""), "{mpd}");
        assert_eq!(mpd.matches("<S t=\"0\" d=\"48\" r=\"1\"/>").count(), 2, "{mpd}");
    }

    #[test]
    fn a_single_rendition_keeps_its_names() {
        let (mux, files) = ladder(&[36], 6);
        let mut mux = mux.unwrap();
        mux.write_video(0, packets(0, 48, 10)).unwrap();
        mux.finish().unwrap();
        let mpd = String::from_utf8(files.lock().unwrap()["/out/Demo.mpd"].clone()).unwrap();
        assert!(mpd.contains("<Representation id=\"video\""), "{mpd}");
    }

    #[test]
    fn renditions_that_do_not_line_up_are_errors() {
        assert!(ladder(&[], 2).0.is_err(), "no picture");
        assert!(ladder(&[720, 720], 2).0.is_err(), "the same height twice");
        let (mux, _) = ladder(&[720, 360], 2);
        let mut mux = mux.unwrap();
        assert!(mux.write_video(2, packets(0, 1, 1)).is_err(), "no such rendition");
        mux.write_video(0, packets(0, 60, 10)).unwrap();
        // the second rendition has no key frame at 48, where the first one cuts
        let mut late = packets(0, 60, 10);
        late[48].key = false;
        assert!(mux.write_video(1, late).is_err());
        // a rendition that skips the cut time altogether
        let (mux, _) = ladder(&[720, 360], 2);
        let mut mux = mux.unwrap();
        mux.write_video(0, packets(0, 60, 10)).unwrap();
        let mut skip = packets(0, 60, 10);
        skip[47].duration = 2;
        skip.remove(48);
        assert!(mux.write_video(1, skip).is_err());
    }

    #[test]
    fn automatic_ladder_bitrates() {
        let fps = |n| FrameRate { num: n, den: 1 };
        let kbps: Vec<u32> = AUTO_LADDER_HEIGHTS.iter().map(|&h| hls_rung_kbps(h, fps(30))).collect();
        assert_eq!(kbps, [6000, 3000, 1500, 800]);
        let kbps: Vec<u32> = AUTO_LADDER_HEIGHTS.iter().map(|&h| hls_rung_kbps(h, fps(60))).collect();
        assert_eq!(kbps, [9000, 4500, 2250, 1200], "1.5 times above 30 fps");
        assert_eq!(hls_rung_kbps(1080, FrameRate { num: 30_000, den: 1001 }), 6000, "29.97 fps is not above 30");
        assert_eq!(hls_rung_kbps(2160, fps(24)), 24_000, "scaled by the line count squared from 1080p");
        assert_eq!(hls_rung_kbps(16, fps(24)), 100, "never below 100 kbit/s");
        assert_eq!(hls_rung_kbps(u32::MAX, fps(1000)), 500_000, "never above 500 000 kbit/s");
        assert_eq!(hls_rung_kbps(0, FrameRate { num: 0, den: 0 }), 100);
    }

    #[test]
    fn ladders_as_text() {
        let r = |height, bitrate_kbps| crate::HlsRung { height, bitrate_kbps };
        assert_eq!(parse_hls_ladder("auto"), Ok(hls_auto_ladder()));
        assert_eq!(parse_hls_ladder(" AUTO "), Ok(hls_auto_ladder()));
        assert_eq!(parse_hls_ladder("off"), Ok(Vec::new()));
        assert_eq!(parse_hls_ladder(""), Ok(Vec::new()));
        assert_eq!(parse_hls_ladder("1080,720:2500, 480p"), Ok(vec![r(1080, 0), r(720, 2500), r(480, 0)]));
        for bad in ["tall", "720:", "720:fast", "720,,480", "-720", "99999999999"] {
            assert!(parse_hls_ladder(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn rungs_of_a_ladder() {
        use crate::HlsRung;
        let r = |height, bitrate_kbps| HlsRung { height, bitrate_kbps };
        let ladder = [r(480, 1500), r(1080, 6000), r(360, 800), r(720, 3000)];
        let size = |v: &[HlsRendition]| v.iter().map(|r| (r.width, r.height, r.bitrate_kbps)).collect::<Vec<_>>();
        // the tallest first; 854.6 lines wide at 480 rounds to an even 852
        assert_eq!(size(&hls_rungs(&ladder, 1920, 1080)), [(1920, 1080, 6000), (1280, 720, 3000), (852, 480, 1500), (640, 360, 800)]);
        // no upscaling: a 720p sequence drops 1080p
        assert_eq!(size(&hls_rungs(&ladder, 1280, 720)), [(1280, 720, 3000), (852, 480, 1500), (640, 360, 800)]);
        // other aspect ratios keep theirs (4:3, and 2.39:1 with an odd width rounded to even)
        assert_eq!(size(&hls_rungs(&[r(480, 1500)], 1440, 1080)), [(640, 480, 1500)]);
        assert_eq!(size(&hls_rungs(&[r(720, 3000)], 1920, 804)), [(1718, 720, 3000)]);
        // a sequence smaller than every rung: the tallest rung at the output size
        assert_eq!(size(&hls_rungs(&ladder, 320, 180)), [(320, 180, 6000)]);
        // nothing asked, nothing given; odd input does not panic
        assert!(hls_rungs(&[], 1920, 1080).is_empty());
        assert_eq!(size(&hls_rungs(&[r(0, 100), r(361, 900), r(360, 800)], 0, 0)), [(2, 2, 900)]);
        assert_eq!(size(&hls_rungs(&[r(361, 900), r(360, 800)], 1920, 1080)), [(640, 360, 900)], "361 rounds to 360, which is then taken");
        assert!(!hls_rungs(&[r(u32::MAX, 1)], u32::MAX, u32::MAX).is_empty());
    }

    #[test]
    fn codecs_of_an_avc_entry() {
        let mut c = cfa4_isobmff::AvcConfig::new(vec![vec![0x67, 0x64, 0, 0x28]], vec![vec![0x68]], 4);
        (c.profile, c.compatibility, c.level) = (100, 0, 40);
        assert_eq!(video_codecs(&SampleEntry::avc(c, 64, 36)), "avc1.640028");
    }
}
