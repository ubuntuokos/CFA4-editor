//! HLS output of the stepped exporter (RFC 8216): H.264 + AAC in CMAF fragmented-MP4 segments.
//! The output path is the multivariant playlist; next to it go the picture's media playlist, init
//! segment (`ftyp` + `moov`) and numbered `moof` + `mdat` segments, and, with sound, the same set
//! for the sound ([`hls_files`]): one track per file, as CMAF and DASH expect, so the segments
//! serve a DASH manifest too. The multivariant playlist declares the sound as an `EXT-X-MEDIA`
//! audio group that the variant refers to. A segment starts at a video key frame once the
//! previous one holds [`SEGMENT_SECONDS`], so every segment decodes on its own
//! (`EXT-X-INDEPENDENT-SEGMENTS`). Sound segment `n` holds the AAC access units starting before
//! the end of picture segment `n`; a segment is cut only once the sound has caught up with it.
//! With [`ExportSettings::dash_manifest`] a DASH manifest (`<stem>.mpd`) over the same segments
//! goes next to the playlists.

use std::collections::VecDeque;
use std::fmt::Write as _;

use cfa4_isobmff::{Brand, CodecConfig, FragmentedWriter, SampleEntry, TrackConfig, WriteSample, WriterOptions};
use cfa4_time::FrameRate;

use crate::dash_out::{DashMedia, DashRepresentation, DashText, dash_files, dash_mpd_with_text};
use crate::hls_vtt::{SubtitleTrack, segment_text, subtitle_files, whole_text};
use crate::{EncodedPacket, ExportError, ExportSettings, Result, write_output};

/// Target segment length (Apple's HLS authoring guidance).
pub const SEGMENT_SECONDS: u64 = 6;

/// The keyframe distance (pictures) for segments of `seconds` at `fps`: `keyint` when it divides the
/// segment length in pictures, else the whole segment, so every segment starts on a keyframe.
pub(crate) fn segment_keyint(keyint: u32, seconds: u32, fps: f64) -> u32 {
    let segment = (fps * f64::from(seconds)).round().clamp(1.0, f64::from(u32::MAX)) as u32;
    if keyint >= 1 && keyint <= segment && segment.is_multiple_of(keyint) { keyint } else { segment }
}

/// The renditions of a ladder for a sequence of `width` by `height`: (width, height, kbit/s), largest
/// first. Taller renditions are dropped; the width keeps the aspect ratio, cut down to an even
/// number. When every rendition is taller, the largest is made at the sequence size.
pub(crate) fn ladder_sizes(ladder: &[crate::HlsRung], width: u32, height: u32) -> Vec<(u32, u32, u32)> {
    let mut rungs: Vec<crate::HlsRung> = ladder.iter().copied().filter(|r| r.height <= height).collect();
    rungs.sort_by_key(|r| std::cmp::Reverse(r.height));
    if rungs.is_empty() {
        return ladder.iter().max_by_key(|r| r.height).map(|r| vec![(width, height, r.bitrate_kbps)]).unwrap_or_default();
    }
    rungs
        .iter()
        .map(|r| {
            let w = if r.height == height {
                width
            } else {
                ((u64::from(r.height) * u64::from(width) + u64::from(height.max(1)) / 2) / u64::from(height.max(1))) as u32 & !1
            };
            (w.max(2), r.height, r.bitrate_kbps)
        })
        .collect()
}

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
}

impl HlsFiles {
    pub fn segment(&self, n: usize) -> String {
        format!("{}{n:05}.m4s", self.segment_prefix)
    }
    pub fn audio_segment(&self, n: usize) -> String {
        format!("{}{n:05}.m4s", self.audio_segment_prefix)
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
    }
}

/// The playlist, init segment and segment prefix of sound `n` of an export to `path`: 0 is the
/// main mix (`<stem>_audio…`), `n` the n-th alternative (`<stem>_audio_<n>…`).
pub(crate) fn audio_files(path: &str, n: usize) -> (String, String, String) {
    let f = hls_files(path, 0);
    if n == 0 {
        return (f.audio_media, f.audio_init, f.audio_segment_prefix);
    }
    let p = std::path::Path::new(path);
    let stem = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "export".into());
    let at = |name: String| match p.parent().filter(|d| !d.as_os_str().is_empty()) {
        Some(d) => d.join(name).to_string_lossy().to_string(),
        None => name,
    };
    (at(format!("{stem}_audio_{n}.m3u8")), at(format!("{stem}_audio_{n}_init.mp4")), at(format!("{stem}_audio_{n}_")))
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

/// Everything the HLS muxer needs from the export.
pub(crate) struct HlsSetup<'a> {
    pub settings: &'a ExportSettings,
    pub width: u32,
    pub height: u32,
    pub rate: FrameRate,
    pub video: SampleEntry,
    pub video_timescale: u32,
    /// The B-frame delay in the video timescale: subtracted from composition offsets so that the
    /// first picture is presented at 0.
    pub video_delay: i64,
    /// Chapters written to the init segments (`moov/udta/chpl`).
    pub chapters: Vec<cfa4_isobmff::Chapter>,
    /// The audio sample entry, sample rate and encoder delay (priming) in samples.
    pub audio: Option<(SampleEntry, u32, u32)>,
    /// The alternative sounds (`hls_audio_renditions`), in order; the main mix stays `audio`.
    pub alt_audio: Vec<HlsAudioSetup>,
    /// The renditions after the first (the largest), smaller ones; empty for one rendition.
    pub ladder: Vec<HlsVariantSetup>,
    /// The WebVTT subtitle renditions.
    pub subtitles: Vec<SubtitleTrack>,
}

/// One more picture rendition of a ladder.
pub(crate) struct HlsVariantSetup {
    pub width: u32,
    pub height: u32,
    pub video: SampleEntry,
    pub video_delay: i64,
}

/// One written segment.
struct Segment {
    name: String,
    seconds: f64,
    /// Duration in the track's timescale (the DASH `SegmentTimeline`).
    duration: u64,
    bytes: u64,
}

/// The sound rendition: its own fragmented MP4 (CMAF: one track per file), cut at the same times
/// as the picture.
struct AudioRendition {
    frag: FragmentedWriter<Vec<u8>>,
    track: usize,
    channels: u32,
    sample_rate: u32,
    segments: Vec<Segment>,
    /// Decode time where the next sound segment starts.
    seg_start: u64,
    /// The `NAME`, `LANGUAGE` (may be empty) and `DEFAULT` of the rendition.
    name: String,
    language: String,
    default: bool,
    /// Media playlist, init segment and segment name prefix.
    media: String,
    init: String,
    prefix: String,
    /// AAC access units not in a segment yet: decode time, data, duration.
    aq: VecDeque<(u64, Vec<u8>, u32)>,
    a_end: u64,
}

impl AudioRendition {
    fn segment_path(&self, n: usize) -> String {
        format!("{}{n:05}.m4s", self.prefix)
    }

    /// Write the sound before video time `end` (timescale `v_ts`) as the next sound segment.
    fn cut(&mut self, settings: &ExportSettings, end: u64, v_ts: u64) -> Result<u64> {
        let (v, a_ts) = (u128::from(v_ts), u128::from(self.sample_rate.max(1)));
        let mut last = self.seg_start;
        while self.aq.front().is_some_and(|(dts, ..)| u128::from(*dts) * v < u128::from(end) * a_ts) {
            let Some((dts, au, d)) = self.aq.pop_front() else { break };
            last = dts.saturating_add(u64::from(d));
            self.frag.write_sample(self.track, WriteSample { data: &au, duration: d, composition_offset: 0, is_sync: true }).map_err(mux_err)?;
        }
        self.frag.flush_fragment().map_err(mux_err)?;
        let data = std::mem::take(self.frag.get_mut());
        if data.is_empty() {
            return Ok(0);
        }
        let path = self.segment_path(self.segments.len());
        let n = write_output(settings, &path, data)?;
        let duration = last.saturating_sub(self.seg_start);
        let seconds = duration as f64 / a_ts as f64;
        self.segments.push(Segment { name: file_name(&path), seconds, duration, bytes: n });
        self.seg_start = last;
        Ok(n)
    }
}

/// One sound of an HLS export: the main mix or an alternative one.
pub(crate) struct HlsAudioSetup {
    /// The sample entry, sample rate and encoder delay (priming) in samples.
    pub entry: SampleEntry,
    pub sample_rate: u32,
    pub priming: u32,
    pub name: String,
    pub language: String,
    pub default: bool,
}

/// One picture rendition (a ladder rung): its own fragmented MP4, segments and media playlist.
struct VideoRendition {
    files: HlsFiles,
    frag: FragmentedWriter<Vec<u8>>,
    vt: usize,
    video_delay: i64,
    /// Video packets not in a segment yet, with their decode times.
    vq: VecDeque<(u64, EncodedPacket)>,
    v_end: u64,
    /// Decode times of the key frames that start the next segments.
    cuts: VecDeque<u64>,
    last_cut: u64,
    seg_start: u64,
    segments: Vec<Segment>,
    /// `CODECS` of the picture alone (the sound is `mp4a.40.2`).
    codecs: String,
    width: u32,
    height: u32,
}

impl VideoRendition {
    fn new(settings: &ExportSettings, opts: &WriterOptions, v: HlsVariantSetup, video_timescale: u32) -> Result<(Self, u64)> {
        let files = hls_files(&settings.path, v.height);
        let mut frag = FragmentedWriter::new(Vec::new(), opts.clone());
        let codecs = video_codecs(&v.video);
        let vt = frag.add_track(TrackConfig::new(v.video, video_timescale)).map_err(mux_err)?;
        frag.write_init_segment().map_err(mux_err)?;
        let init = std::mem::take(frag.get_mut());
        let bytes = write_output(settings, &files.init, init)?;
        let r = VideoRendition {
            files,
            frag,
            vt,
            video_delay: v.video_delay,
            vq: VecDeque::new(),
            v_end: 0,
            cuts: VecDeque::new(),
            last_cut: 0,
            seg_start: 0,
            segments: Vec::new(),
            codecs,
            width: v.width,
            height: v.height,
        };
        Ok((r, bytes))
    }

    /// Queue `packets`; a key frame after at least `target` since the last cut starts a segment.
    fn push(&mut self, packets: Vec<EncodedPacket>, target: u64) {
        for p in packets {
            if p.key && self.v_end > self.last_cut && self.v_end - self.last_cut >= target {
                self.cuts.push_back(self.v_end);
                self.last_cut = self.v_end;
            }
            let dts = self.v_end;
            self.v_end = self.v_end.saturating_add(u64::from(p.duration));
            self.vq.push_back((dts, p));
        }
    }

    /// Write the samples before video time `end` as the next segment; returns the bytes written.
    fn cut(&mut self, settings: &ExportSettings, end: u64, v_ts: u64) -> Result<u64> {
        let mut last = self.seg_start;
        while self.vq.front().is_some_and(|(dts, _)| *dts < end) {
            let Some((dts, p)) = self.vq.pop_front() else { break };
            last = dts.saturating_add(u64::from(p.duration));
            let cto = i64::from(p.composition_offset).saturating_sub(self.video_delay);
            let cto = i32::try_from(cto).unwrap_or(0);
            self.frag.write_sample(self.vt, WriteSample { data: &p.data, duration: p.duration, composition_offset: cto, is_sync: p.key }).map_err(mux_err)?;
        }
        self.frag.flush_fragment().map_err(mux_err)?;
        let data = std::mem::take(self.frag.get_mut());
        if data.is_empty() {
            return Ok(0);
        }
        let path = self.files.segment(self.segments.len());
        let n = write_output(settings, &path, data)?;
        let duration = last.saturating_sub(self.seg_start);
        let seconds = duration as f64 / v_ts as f64;
        self.segments.push(Segment { name: file_name(&path), seconds, duration, bytes: n });
        self.seg_start = last;
        Ok(n)
    }
}

/// An HLS export in progress: picture renditions and sound in separate segments (one track per
/// fragmented MP4), each with a media playlist; the multivariant playlist lists every picture
/// rendition and declares the sound as an `EXT-X-MEDIA` audio group they all refer to. The first
/// rendition (the largest) decides where the sound is cut; all renditions must be cut at the same
/// times, which [`HlsMux::finish`] checks.
pub(crate) struct HlsMux {
    settings: ExportSettings,
    renditions: Vec<VideoRendition>,
    /// The sounds: the main mix first, then the alternative ones.
    audio: Vec<AudioRendition>,
    v_ts: u64,
    /// Bytes written (playlists included at the end).
    bytes: u64,
    rate: FrameRate,
    subtitles: Vec<SubtitleTrack>,
    /// The subtitle renditions written: (name, language, playlist file), for the multivariant playlist.
    subtitle_playlists: Vec<(String, String, String)>,
}

impl HlsMux {
    pub fn new(s: HlsSetup<'_>) -> Result<Self> {
        let mut opts = WriterOptions::new(Brand::Mp4);
        opts.metadata = s.settings.metadata.udta();
        opts.chapters = s.chapters;
        let first = HlsVariantSetup { width: s.width, height: s.height, video: s.video, video_delay: s.video_delay };
        let (first, mut bytes) = VideoRendition::new(s.settings, &opts, first, s.video_timescale)?;
        let mut renditions = vec![first];
        for v in s.ladder {
            if renditions.iter().any(|r| r.height == v.height) {
                return Err(ExportError::Unsupported(format!("the HLS ladder has two {}-line renditions", v.height)));
            }
            let (r, n) = VideoRendition::new(s.settings, &opts, v, s.video_timescale)?;
            bytes = bytes.saturating_add(n);
            renditions.push(r);
        }
        let files = &renditions[0].files;
        let mut audio = Vec::new();
        let mut setups = Vec::new();
        if let Some((entry, sample_rate, priming)) = s.audio {
            let name = if s.alt_audio.is_empty() { "Audio".to_string() } else { "Main".to_string() };
            let language = s.settings.hls_audio_language.clone();
            let default = !s.alt_audio.iter().any(|a| a.default);
            setups.push((HlsAudioSetup { entry, sample_rate, priming, name, language, default }, 0usize));
            for (i, a) in s.alt_audio.into_iter().enumerate() {
                setups.push((a, i + 1));
            }
        }
        for (a, n) in setups {
            let (media, init, prefix) = audio_files(&files.multivariant, n);
            let channels = a.entry.audio.as_ref().map_or(2, |x| x.channels);
            let mut c = TrackConfig::new(a.entry, a.sample_rate);
            c.media_start = Some(i64::from(a.priming));
            let mut frag = FragmentedWriter::new(Vec::new(), opts.clone());
            let track = frag.add_track(c).map_err(mux_err)?;
            frag.write_init_segment().map_err(mux_err)?;
            let init_bytes = std::mem::take(frag.get_mut());
            bytes = bytes.saturating_add(write_output(s.settings, &init, init_bytes)?);
            audio.push(AudioRendition {
                frag,
                track,
                channels,
                sample_rate: a.sample_rate,
                segments: Vec::new(),
                seg_start: 0,
                name: a.name,
                language: a.language,
                default: a.default,
                media,
                init,
                prefix,
                aq: VecDeque::new(),
                a_end: 0,
            });
        }
        Ok(HlsMux {
            settings: s.settings.clone(),
            renditions,
            audio,
            v_ts: u64::from(s.video_timescale.max(1)),
            bytes,
            rate: s.rate,
            subtitles: s.subtitles,
            subtitle_playlists: Vec::new(),
        })
    }

    /// Picture packets of rendition `variant` (0 = the first, largest one).
    pub fn write_video(&mut self, variant: usize, packets: Vec<EncodedPacket>) -> Result<()> {
        let target = u64::from(self.settings.hls_segment_seconds.unwrap_or(SEGMENT_SECONDS as u32)).saturating_mul(self.v_ts);
        let Some(r) = self.renditions.get_mut(variant) else {
            return Err(ExportError::Encode(format!("internal: HLS rendition {variant} does not exist")));
        };
        r.push(packets, target);
        if variant == 0 {
            return self.pump();
        }
        // the other renditions do not wait for the sound
        while let Some(t) = self.renditions[variant].cuts.pop_front() {
            let n = self.renditions[variant].cut(&self.settings, t, self.v_ts)?;
            self.bytes = self.bytes.saturating_add(n);
        }
        Ok(())
    }

    /// AAC access units with their durations (samples) of sound `idx` (0 = the main mix).
    pub fn write_audio(&mut self, idx: usize, units: Vec<(Vec<u8>, u32)>) -> Result<()> {
        let Some(a) = self.audio.get_mut(idx) else {
            return Err(ExportError::Encode(format!("internal: HLS sound {idx} does not exist")));
        };
        for (au, d) in units {
            a.aq.push_back((a.a_end, au, d));
            a.a_end = a.a_end.saturating_add(u64::from(d));
        }
        self.pump()
    }

    /// Whether every sound has reached video time `t`.
    fn audio_reached(&self, t: u64) -> bool {
        self.audio.iter().all(|a| u128::from(a.a_end) * u128::from(self.v_ts) >= u128::from(t) * u128::from(a.sample_rate.max(1)))
    }

    fn pump(&mut self) -> Result<()> {
        while let Some(&t) = self.renditions[0].cuts.front() {
            if !self.audio_reached(t) {
                break;
            }
            self.renditions[0].cuts.pop_front();
            self.segment(t)?;
        }
        Ok(())
    }

    /// Write the first rendition's samples before video time `end` as the next segment, and the sound.
    fn segment(&mut self, end: u64) -> Result<()> {
        let n = self.renditions[0].cut(&self.settings, end, self.v_ts)?;
        self.bytes = self.bytes.saturating_add(n);
        for a in &mut self.audio {
            let n = a.cut(&self.settings, end, self.v_ts)?;
            self.bytes = self.bytes.saturating_add(n);
        }
        Ok(())
    }

    /// Write the last segments and the playlists; returns (total bytes, files besides the path).
    pub fn finish(mut self) -> Result<(u64, Vec<String>)> {
        // every cut, then everything left
        while let Some(t) = self.renditions[0].cuts.pop_front() {
            self.segment(t)?;
        }
        self.segment(u64::MAX)?;
        for i in 1..self.renditions.len() {
            while let Some(t) = self.renditions[i].cuts.pop_front() {
                let n = self.renditions[i].cut(&self.settings, t, self.v_ts)?;
                self.bytes = self.bytes.saturating_add(n);
            }
            let n = self.renditions[i].cut(&self.settings, u64::MAX, self.v_ts)?;
            self.bytes = self.bytes.saturating_add(n);
        }
        // the renditions share their segment boundaries, or players cannot switch between them
        let lengths = |r: &VideoRendition| r.segments.iter().map(|s| s.duration).collect::<Vec<u64>>();
        let reference = lengths(&self.renditions[0]);
        if self.renditions.iter().skip(1).any(|r| lengths(r) != reference) {
            return Err(ExportError::Encode("internal: the HLS renditions are not cut at the same key frames".into()));
        }
        let mut extra = Vec::new();
        for r in &self.renditions {
            let media = media_playlist(&r.segments, Some(&r.files.init));
            self.bytes = self.bytes.saturating_add(write_output(&self.settings, &r.files.media, media.into_bytes())?);
            extra.extend([r.files.media.clone(), r.files.init.clone()]);
            extra.extend((0..r.segments.len()).map(|n| r.files.segment(n)));
        }
        let files = self.renditions[0].files.clone();
        for a in &self.audio {
            let media = media_playlist(&a.segments, Some(&a.init));
            self.bytes = self.bytes.saturating_add(write_output(&self.settings, &a.media, media.into_bytes())?);
            extra.extend([a.media.clone(), a.init.clone()]);
            extra.extend((0..a.segments.len()).map(|n| a.segment_path(n)));
        }
        let subtitle_texts = self.write_subtitles(&mut extra)?;
        if self.settings.dash_manifest {
            let mpd = self.dash_manifest(&subtitle_texts);
            let path = dash_files(&files.multivariant);
            self.bytes = self.bytes.saturating_add(write_output(&self.settings, &path, mpd.into_bytes())?);
            extra.push(path);
        }
        let multivariant = self.multivariant_playlist();
        self.bytes = self.bytes.saturating_add(write_output(&self.settings, &files.multivariant, multivariant.into_bytes())?);
        Ok((self.bytes, extra))
    }

    /// Cut the subtitle tracks at the picture's segment boundaries and write their segments and
    /// playlists (and, for DASH, the whole files); returns the DASH text entries.
    fn write_subtitles(&mut self, extra: &mut Vec<String>) -> Result<Vec<DashText>> {
        let mut texts = Vec::new();
        let tracks = std::mem::take(&mut self.subtitles);
        // the boundaries are the first rendition's, in ticks
        let mut bounds = Vec::new();
        let mut at = 0u64;
        for s in &self.renditions[0].segments {
            let next = at.saturating_add(s.duration);
            let tick = |units: u64| {
                cfa4_time::Tick(i64::try_from(u128::from(units) * cfa4_time::TICKS_PER_SECOND as u128 / u128::from(self.v_ts.max(1))).unwrap_or(i64::MAX))
            };
            bounds.push((tick(at), tick(next), s.seconds, s.duration));
            at = next;
        }
        let seconds_total: f64 = self.renditions[0].segments.iter().map(|s| s.seconds).sum();
        for (n, t) in tracks.iter().enumerate() {
            let (media, prefix, whole) = subtitle_files(&self.settings.path, n);
            let mut segments = Vec::new();
            for (k, (from, to, seconds, duration)) in bounds.iter().enumerate() {
                // the last segment holds the cues up to the end of the export
                let to = if k + 1 == bounds.len() { cfa4_time::Tick(i64::MAX) } else { *to };
                let path = format!("{prefix}{k:05}.vtt");
                let n_bytes = write_output(&self.settings, &path, segment_text(&t.doc, *from, to).into_bytes())?;
                self.bytes = self.bytes.saturating_add(n_bytes);
                segments.push(Segment { name: file_name(&path), seconds: *seconds, duration: *duration, bytes: n_bytes });
                extra.push(path);
            }
            let playlist = media_playlist(&segments, None);
            self.bytes = self.bytes.saturating_add(write_output(&self.settings, &media, playlist.into_bytes())?);
            extra.push(media.clone());
            if self.settings.dash_manifest {
                let text = whole_text(&t.doc);
                let bits = if seconds_total > 0.0 { (text.len() as f64 * 8.0 / seconds_total).ceil() as u64 } else { 0 };
                self.bytes = self.bytes.saturating_add(write_output(&self.settings, &whole, text.into_bytes())?);
                texts.push(DashText { id: format!("sub_{n}"), language: t.language.clone(), file: file_name(&whole), bandwidth: bits });
                extra.push(whole);
            }
            self.subtitle_playlists.push((t.name.clone(), t.language.clone(), media));
        }
        Ok(texts)
    }

    /// The DASH manifest over the same init and media segments as the playlists.
    fn dash_manifest(&self, texts: &[DashText]) -> String {
        let segments = |s: &[Segment]| s.iter().map(|s| s.duration).collect::<Vec<u64>>();
        let ladder = self.renditions.len() > 1;
        let mut reps: Vec<DashRepresentation> = self
            .renditions
            .iter()
            .map(|r| DashRepresentation {
                id: if ladder { format!("video_{}p", r.height) } else { "video".into() },
                media: DashMedia::Video { width: r.width, height: r.height, frame_rate: (self.rate.num, self.rate.den) },
                codecs: r.codecs.clone(),
                bandwidth: rates(&r.segments).0,
                timescale: u32::try_from(self.v_ts).unwrap_or(u32::MAX),
                init: file_name(&r.files.init),
                segment_prefix: file_name(&r.files.segment_prefix),
                start: 0,
                segments: segments(&r.segments),
                language: String::new(),
                role: String::new(),
            })
            .collect();
        for (i, a) in self.audio.iter().enumerate() {
            let lower = a.name.to_lowercase();
            let role = if i == 0 {
                "main"
            } else if lower.contains("comment") {
                "commentary"
            } else {
                "alternate"
            };
            reps.push(DashRepresentation {
                id: if self.audio.len() == 1 { "audio".into() } else { format!("audio_{i}") },
                media: DashMedia::Audio { sample_rate: a.sample_rate, channels: u16::try_from(a.channels).unwrap_or(2) },
                codecs: AUDIO_CODECS.into(),
                bandwidth: rates(&a.segments).0,
                timescale: a.sample_rate.max(1),
                init: file_name(&a.init),
                segment_prefix: file_name(&a.prefix),
                start: 0,
                segments: segments(&a.segments),
                language: a.language.clone(),
                role: if self.audio.len() == 1 { String::new() } else { role.into() },
            });
        }
        let seconds: f64 = self.renditions[0].segments.iter().map(|s| s.seconds).sum();
        dash_mpd_with_text(seconds, &reps, texts)
    }

    fn multivariant_playlist(&self) -> String {
        // the variant's sound is the largest of the renditions (the player picks one)
        let (a_peak, a_avg) = self.audio.iter().map(|a| rates(&a.segments)).fold((0, 0), |(p, v), (ap, av)| (p.max(ap), v.max(av)));
        let fps = self.rate.as_f64();
        let mut m = String::from("#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-INDEPENDENT-SEGMENTS\n");
        for a in &self.audio {
            let lang = if a.language.is_empty() { String::new() } else { format!(",LANGUAGE=\"{}\"", quoted(&a.language)) };
            let _ = writeln!(
                m,
                "#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"{AUDIO_GROUP}\",NAME=\"{}\"{lang},DEFAULT={},AUTOSELECT=YES,CHANNELS=\"{}\",URI=\"{}\"",
                quoted(&a.name),
                if a.default { "YES" } else { "NO" },
                a.channels,
                file_name(&a.media)
            );
        }
        for (i, (name, language, file)) in self.subtitle_playlists.iter().enumerate() {
            let lang = if language.is_empty() { String::new() } else { format!(",LANGUAGE=\"{}\"", quoted(language)) };
            let default = if i == 0 { "YES" } else { "NO" };
            let _ = writeln!(
                m,
                "#EXT-X-MEDIA:TYPE=SUBTITLES,GROUP-ID=\"{SUBTITLE_GROUP}\",NAME=\"{}\"{lang},DEFAULT={default},AUTOSELECT=YES,URI=\"{}\"",
                quoted(name),
                file_name(file)
            );
        }
        let subs = !self.subtitle_playlists.is_empty();
        // one variant per rendition, the highest bandwidth first
        let mut order: Vec<(&VideoRendition, u64, u64)> = self
            .renditions
            .iter()
            .map(|r| {
                let (peak, avg) = rates(&r.segments);
                // the variant's bandwidth covers the picture plus the sound it plays with (RFC 8216 §4.3.4.2)
                (r, peak.saturating_add(a_peak).max(1), avg.saturating_add(a_avg).max(1))
            })
            .collect();
        order.sort_by_key(|(_, peak, _)| std::cmp::Reverse(*peak));
        for (r, peak, avg) in order {
            let _ = write!(
                m,
                "#EXT-X-STREAM-INF:BANDWIDTH={peak},AVERAGE-BANDWIDTH={avg},CODECS=\"{}\",RESOLUTION={}x{},FRAME-RATE={:.3}",
                {
                    let mut codecs = r.codecs.clone();
                    if !self.audio.is_empty() {
                        codecs = format!("{codecs},{AUDIO_CODECS}");
                    }
                    if subs {
                        codecs.push_str(",wvtt");
                    }
                    codecs
                },
                r.width,
                r.height,
                if fps.is_finite() { fps } else { 0.0 },
            );
            if !self.audio.is_empty() {
                let _ = write!(m, ",AUDIO=\"{AUDIO_GROUP}\"");
            }
            if subs {
                let _ = write!(m, ",SUBTITLES=\"{SUBTITLE_GROUP}\"");
            }
            let _ = writeln!(m, "\n{}", file_name(&r.files.media));
        }
        m
    }
}

/// `GROUP-ID` of the subtitle renditions.
const SUBTITLE_GROUP: &str = "subs";

/// An attribute value without the quote and the line breaks that would end it.
fn quoted(s: &str) -> String {
    s.chars().filter(|c| !matches!(c, '"' | '\n' | '\r')).collect()
}

/// `GROUP-ID` of the sound rendition.
const AUDIO_GROUP: &str = "audio";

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
fn media_playlist(segments: &[Segment], init: Option<&str>) -> String {
    // EXTINF durations rounded to the nearest second never exceed the target (RFC 8216 §4.3.3.1)
    let target = segments.iter().map(|s| s.seconds.round() as u64).max().unwrap_or(0).max(1);
    let mut m =
        format!("#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-TARGETDURATION:{target}\n#EXT-X-MEDIA-SEQUENCE:0\n#EXT-X-PLAYLIST-TYPE:VOD\n#EXT-X-INDEPENDENT-SEGMENTS\n");
    if let Some(init) = init {
        let _ = writeln!(m, "#EXT-X-MAP:URI=\"{}\"", file_name(init));
    }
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
    }

    #[test]
    fn codecs_of_an_avc_entry() {
        let mut c = cfa4_isobmff::AvcConfig::new(vec![vec![0x67, 0x64, 0, 0x28]], vec![vec![0x68]], 4);
        (c.profile, c.compatibility, c.level) = (100, 0, 40);
        assert_eq!(video_codecs(&SampleEntry::avc(c, 64, 36)), "avc1.640028");
    }

    use std::sync::{Arc, Mutex};

    #[test]
    fn ladder_sizes_follow_the_sequence() {
        use crate::HlsRung;
        let rung = |height, bitrate_kbps| HlsRung { height, bitrate_kbps };
        let l = [rung(360, 800), rung(1080, 6000), rung(480, 1500), rung(720, 3000)];
        assert_eq!(ladder_sizes(&l, 1920, 1080), [(1920, 1080, 6000), (1280, 720, 3000), (852, 480, 1500), (640, 360, 800)]);
        // no enlarging: a 720p sequence drops the 1080p rendition
        assert_eq!(ladder_sizes(&l, 1280, 720)[0], (1280, 720, 3000));
        // every rendition taller: the largest at the sequence size
        assert_eq!(ladder_sizes(&[rung(720, 3000), rung(1080, 6000)], 640, 360), [(640, 360, 6000)]);
        assert!(ladder_sizes(&[], 640, 360).is_empty());
    }

    use crate::OutputSink;

    fn entry(w: u16, h: u16) -> SampleEntry {
        let mut c = cfa4_isobmff::AvcConfig::new(vec![vec![0x67, 0x64, 0, 0x28]], vec![vec![0x68]], 4);
        (c.profile, c.compatibility, c.level) = (100, 0, 40);
        SampleEntry::avc(c, w, h)
    }

    /// `n` pictures of 1/24 s (timescale 24), a key frame every `gop`, `size` bytes each.
    fn packets(n: usize, gop: usize, size: usize) -> Vec<EncodedPacket> {
        (0..n)
            .map(|i| EncodedPacket {
                data: vec![0, 0, 0, 2, 0x65, i as u8].into_iter().chain(std::iter::repeat_n(0, size)).collect(),
                key: i % gop == 0,
                duration: 1,
                composition_offset: 0,
            })
            .collect()
    }

    type Files = Arc<Mutex<Vec<(String, Vec<u8>)>>>;

    fn mux(heights: &[u32], dash: bool, seconds: Option<u32>) -> (HlsMux, Files) {
        mux_with_sound(heights, dash, seconds, false, 0)
    }

    fn mux_with_sound(heights: &[u32], dash: bool, seconds: Option<u32>, audio: bool, alts: usize) -> (HlsMux, Files) {
        let files: Files = Arc::default();
        let sink = files.clone();
        let settings = ExportSettings {
            format: crate::Format::Hls,
            path: "/o/Demo.m3u8".into(),
            dash_manifest: dash,
            hls_segment_seconds: seconds,
            sink: Some(OutputSink(Arc::new(move |p: &str, d: Vec<u8>| {
                sink.lock().unwrap().push((p.to_string(), d));
                Ok(())
            }))),
            ..Default::default()
        };
        let variant = |h: u32| HlsVariantSetup { width: h * 16 / 9, height: h, video: entry((h * 16 / 9) as u16, h as u16), video_delay: 0 };
        let first = variant(heights[0]);
        let mux = HlsMux::new(HlsSetup {
            settings: &settings,
            width: first.width,
            height: first.height,
            rate: FrameRate::FPS_24,
            video: first.video,
            video_timescale: 24,
            video_delay: 0,
            chapters: Vec::new(),
            audio: audio.then(|| (SampleEntry::aac(vec![0x12, 0x10], 2, 48000), 48000, 1024)),
            alt_audio: (0..alts)
                .map(|i| HlsAudioSetup {
                    entry: SampleEntry::aac(vec![0x12, 0x10], 2, 48000),
                    sample_rate: 48000,
                    priming: 1024,
                    name: if i == 0 { "Commentary".into() } else { format!("Dub {i}") },
                    language: if i == 0 { "en".into() } else { "hu".into() },
                    default: false,
                })
                .collect(),
            ladder: heights[1..].iter().map(|h| variant(*h)).collect(),
            subtitles: Vec::new(),
        })
        .unwrap();
        (mux, files)
    }

    fn text(files: &Files, name: &str) -> String {
        let f = files.lock().unwrap();
        String::from_utf8(f.iter().find(|(p, _)| p == name).unwrap_or_else(|| panic!("no {name}")).1.clone()).unwrap()
    }

    #[test]
    fn a_ladder_is_cut_at_the_same_key_frames_and_listed_by_bandwidth() {
        let (mut m, files) = mux(&[1080, 720, 360], true, Some(2));
        // 7 s at 24 fps, a key frame every 2 s: every rendition gets segments of 2, 2, 2 and 1 s
        for (v, size) in [(0, 900), (1, 400), (2, 100)] {
            m.write_video(v, packets(168, 48, size)).unwrap();
        }
        let (_, extra) = m.finish().unwrap();
        for h in [1080, 720, 360] {
            let media = text(&files, &format!("/o/Demo_{h}p.m3u8"));
            assert_eq!(media.matches("#EXTINF:").count(), 4, "{media}");
            assert!(media.contains("#EXTINF:2.00000,\nDemo_{h}p_00000.m4s".replace("{h}", &h.to_string()).as_str()), "{media}");
            assert!(media.contains("#EXTINF:1.00000,"), "{media}");
            assert!(extra.contains(&format!("/o/Demo_{h}p_init.mp4")) && extra.contains(&format!("/o/Demo_{h}p_00003.m4s")));
        }
        let m3u8 = text(&files, "/o/Demo.m3u8");
        let order: Vec<&str> = m3u8.lines().filter(|l| l.ends_with(".m3u8")).collect();
        assert_eq!(order, ["Demo_1080p.m3u8", "Demo_720p.m3u8", "Demo_360p.m3u8"], "{m3u8}");
        assert!(m3u8.contains("RESOLUTION=1920x1080") && m3u8.contains("RESOLUTION=640x360"), "{m3u8}");
        let bandwidth: Vec<u64> = m3u8.lines().filter_map(|l| l.split("BANDWIDTH=").nth(1)?.split(',').next()?.parse().ok()).collect();
        assert!(bandwidth.windows(2).all(|w| w[0] > w[1]), "{bandwidth:?}");
        // DASH: one Representation per rendition in one AdaptationSet, with the same segments
        let mpd = text(&files, "/o/Demo.mpd");
        for h in [1080, 720, 360] {
            assert!(mpd.contains(&format!("<Representation id=\"video_{h}p\"")), "{mpd}");
            assert!(mpd.contains(&format!("media=\"Demo_{h}p_$Number%05d$.m4s\"")), "{mpd}");
        }
        assert_eq!(mpd.matches("<AdaptationSet").count(), 1, "{mpd}");
    }

    #[test]
    fn renditions_cut_elsewhere_are_an_error() {
        let (mut m, _) = mux(&[720, 360], false, Some(2));
        m.write_video(0, packets(168, 48, 100)).unwrap();
        // the smaller rendition has its key frames every 3 s
        m.write_video(1, packets(168, 72, 100)).unwrap();
        let Err(e) = m.finish() else { panic!("segments that do not line up must be refused") };
        assert!(e.to_string().contains("not cut at the same key frames"), "{e}");
        // an unknown rendition is an error, not a panic
        let (mut m, _) = mux(&[720], false, None);
        assert!(m.write_video(1, packets(2, 1, 1)).is_err());
    }

    #[test]
    fn one_rendition_keeps_the_single_variant_output() {
        let (mut m, files) = mux(&[720], true, None);
        m.write_video(0, packets(48, 24, 50)).unwrap();
        m.finish().unwrap();
        let m3u8 = text(&files, "/o/Demo.m3u8");
        assert_eq!(m3u8.matches("#EXT-X-STREAM-INF").count(), 1, "{m3u8}");
        assert!(text(&files, "/o/Demo.mpd").contains("<Representation id=\"video\""));
    }

    #[test]
    fn two_renditions_of_one_height_are_refused() {
        let settings = ExportSettings {
            format: crate::Format::Hls,
            path: "/o/Demo.m3u8".into(),
            sink: Some(OutputSink(Arc::new(|_: &str, _: Vec<u8>| Ok(())))),
            ..Default::default()
        };
        let r = HlsMux::new(HlsSetup {
            settings: &settings,
            width: 1280,
            height: 720,
            rate: FrameRate::FPS_24,
            video: entry(1280, 720),
            video_timescale: 24,
            video_delay: 0,
            chapters: Vec::new(),
            audio: None,
            alt_audio: Vec::new(),
            ladder: vec![HlsVariantSetup { width: 1280, height: 720, video: entry(1280, 720), video_delay: 0 }],
            subtitles: Vec::new(),
        });
        assert!(r.is_err());
    }

    /// 1024-sample AAC units covering `seconds` at 48 kHz.
    fn aac_units(seconds: u32) -> Vec<(Vec<u8>, u32)> {
        (0..seconds * 48000 / 1024 + 1).map(|i| (vec![i as u8; 20], 1024)).collect()
    }

    #[test]
    fn alternative_sounds_have_their_own_files_and_playlist_entries() {
        let (mut m, files) = mux_with_sound(&[720], true, Some(2), true, 2);
        m.write_video(0, packets(96, 48, 100)).unwrap();
        for i in 0..3 {
            m.write_audio(i, aac_units(4)).unwrap();
        }
        let (_, extra) = m.finish().unwrap();
        let m3u8 = text(&files, "/o/Demo.m3u8");
        let media: Vec<&str> = m3u8.lines().filter(|l| l.starts_with("#EXT-X-MEDIA:TYPE=AUDIO")).collect();
        assert_eq!(media.len(), 3, "{m3u8}");
        assert!(media[0].contains("NAME=\"Main\"") && media[0].contains("DEFAULT=YES") && media[0].contains("URI=\"Demo_audio.m3u8\""), "{}", media[0]);
        assert!(media[1].contains("NAME=\"Commentary\"") && media[1].contains("LANGUAGE=\"en\"") && media[1].contains("DEFAULT=NO"), "{}", media[1]);
        assert!(media[2].contains("LANGUAGE=\"hu\"") && media[2].contains("URI=\"Demo_audio_2.m3u8\""), "{}", media[2]);
        for n in 1..=2 {
            let p = text(&files, &format!("/o/Demo_audio_{n}.m3u8"));
            assert_eq!(p.matches("#EXTINF:").count(), 2, "{p}");
            assert!(p.contains(&format!("#EXT-X-MAP:URI=\"Demo_audio_{n}_init.mp4\"")), "{p}");
            assert!(extra.contains(&format!("/o/Demo_audio_{n}_00001.m4s")));
        }
        let mpd = text(&files, "/o/Demo.mpd");
        assert!(
            mpd.contains("lang=\"en\"") && mpd.contains("value=\"commentary\"") && mpd.contains("value=\"alternate\"") && mpd.contains("value=\"main\""),
            "{mpd}"
        );
        assert_eq!(mpd.matches("<AdaptationSet").count(), 4, "{mpd}");
    }

    #[test]
    fn the_cut_waits_for_the_slowest_sound() {
        let (mut m, files) = mux_with_sound(&[720], false, Some(2), true, 1);
        m.write_video(0, packets(96, 48, 100)).unwrap();
        m.write_audio(0, aac_units(4)).unwrap();
        // the alternative sound has not arrived: nothing is cut yet
        assert!(files.lock().unwrap().iter().all(|(p, _)| !p.ends_with("_00000.m4s")));
        m.write_audio(1, aac_units(4)).unwrap();
        assert!(files.lock().unwrap().iter().any(|(p, _)| p == "/o/Demo_audio_1_00000.m4s"));
    }
}
