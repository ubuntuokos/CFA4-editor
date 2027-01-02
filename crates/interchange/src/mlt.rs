//! MLT XML import: Kdenlive projects (`.kdenlive`) and, on the same core, Shotcut projects
//! (`.mlt`, SC-5). Import only: there is no export (owner decision 2026-10-25, 2026-11-22), and no
//! MLT library is involved; `melt` is a test oracle only.
//!
//! The core reads the dialect-independent part of the format: profile, clock-time values,
//! producers and chains, playlists (`entry` and `blank`), tractors and their tracks. The
//! dialect parts (`kdenlive:*`, `shotcut:*` properties) only decide how tracks are typed. What
//! the importer does not map yet (effect parameters other than Kdenlive's Volume, compositions, nested
//! sequences, unknown generators) is listed in the [`Report`]; it never makes the import fail.
//!
//! Facts about the format are those confirmed in
//! `docs/plans/CFA4-SHOTCUT-CAPABILITY-ADAPTATION-001-SC5-0-REPORT.md`:
//! - a clock value `HH:MM:SS.mmm` is read as `floor(fps·h·3600) + floor(fps·min·60) +
//!   lrint(fps·s)` frames (T3), a plain number is a frame count;
//! - `in` / `out` of an `entry` are frame indices and `out` is the last frame included, so the
//!   length is `out − in + 1`; the length of a `blank` is a frame count (T4);
//! - the importer understands both `<producer>` and `<chain>` (T14).
//!
//! The XML is parsed with the shared safe parser ([`crate::xml::parse`]): no internal DTD
//! subsets, no external entities.

use std::collections::{HashMap, HashSet};

use cfa4_media::Generator;
use cfa4_project::{
    ClipId, Interpolation, ItemId, ItemKind, Keyframe, Label, Marker, MarkerId, MarkerKind, Param, ParamValue, Sequence, TrackItem, TrackKind, Transition,
    TransitionAlign, TransitionId,
};
use cfa4_time::{FrameRate, Tick};
use roxmltree::Node;

mod params;
mod shotcut;

use crate::common::{Builder, MediaSpec, file_name, resolve_path, settings_for, transition_effect};
use crate::xml::{child, children, elements, parse, text};
use crate::{Error, Format, ImportOptions, Imported, Report, Result};

/// Most playlist entries read from one document.
const MAX_ENTRIES: usize = 200_000;
/// Deepest producer / tractor nesting followed.
const MAX_DEPTH: usize = 16;
/// Most guides and groups read from one sequence.
const MAX_GUIDES: usize = 100_000;
/// Deepest nested timeline (Shotcut tractor used as a clip) followed.
const MAX_NEST: usize = 8;
/// Most clip markers read from one producer.
const MAX_MARKERS: usize = 100_000;

/// Whether `text` is an MLT XML document (root element `mlt`).
pub(crate) fn sniff(head: &str) -> bool {
    let mut rest = head;
    // skip the XML declaration, comments and a doctype, then look at the root element
    loop {
        rest = rest.trim_start();
        if let Some(after) = rest.strip_prefix("<?") {
            match after.find("?>") {
                Some(i) => rest = &after[i + 2..],
                None => return false,
            }
        } else if let Some(after) = rest.strip_prefix("<!--") {
            match after.find("-->") {
                Some(i) => rest = &after[i + 3..],
                None => return false,
            }
        } else if rest.starts_with("<!") {
            match rest.find('>') {
                Some(i) => rest = &rest[i + 1..],
                None => return false,
            }
        } else {
            break;
        }
    }
    rest.strip_prefix("<mlt").is_some_and(|r| r.starts_with(|c: char| c.is_whitespace() || c == '>' || c == '/'))
}

/// Which program wrote the document.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Dialect {
    Kdenlive,
    Shotcut,
    Plain,
}

/// A property by name: a `<property name=…>` child, else an attribute of the same name.
fn prop<'a>(n: Node<'a, '_>, name: &str) -> Option<&'a str> {
    children(n, "property").find(|p| p.attribute("name") == Some(name)).map(text).or_else(|| n.attribute(name))
}

/// The `hide` attribute of a `<track>`: `(picture hidden, sound hidden)`. Shotcut writes the words
/// `video`, `audio`, `both`; MLT's own numbers are 1 (video), 2 (audio), 3 (both).
fn hide_flags(hide: Option<&str>) -> (bool, bool) {
    match hide.map(str::trim) {
        Some("video" | "1") => (true, false),
        Some("audio" | "2") => (false, true),
        Some("both" | "3") => (true, true),
        _ => (false, false),
    }
}

/// Whether a playlist entry's producer is a Shotcut clip transition: a small tractor of two tracks
/// with a `luma` (or `movit.luma_mix`) transition, or marked `shotcut:transition` (C1).
fn is_mix(prod: Node<'_, '_>) -> bool {
    prod.tag_name().name() == "tractor"
        && (prop(prod, "shotcut:transition").is_some()
            // a nested timeline (`shotcut`=1, `mix` transitions on its tracks) is not a clip transition
            || (prop(prod, "shotcut").is_none()
                && children(prod, "track").count() == 2
                && children(prod, "transition").any(|t| matches!(prop(t, "mlt_service"), Some("luma" | "movit.luma_mix")))))
}

/// Whether `n` (a producer or a playlist entry) is marked as a Shotcut Adjustment Clip: the property
/// `meta.fx_cut` is a non-zero whole number (SC-5.7). Anything else, a missing or broken value
/// included, is not.
fn is_fx_cut(n: Node<'_, '_>) -> bool {
    prop(n, "meta.fx_cut").and_then(|v| v.trim().parse::<i64>().ok()).is_some_and(|v| v != 0)
}

/// Whether any element below `n` has a property whose name starts with `prefix`.
fn has_prefixed_property(n: Node<'_, '_>, prefix: &str) -> bool {
    n.descendants().any(|d| d.is_element() && d.tag_name().name() == "property" && d.attribute("name").is_some_and(|k| k.starts_with(prefix)))
}

struct Imp<'a, 'd, 'r> {
    b: Builder,
    opts: &'r ImportOptions,
    report: &'r mut Report,
    rate: FrameRate,
    fps: f64,
    dialect: Dialect,
    /// The `root` attribute of `<mlt>`: the directory relative resources are stored against.
    root: Option<String>,
    /// Producers and chains, playlists and tractors by `id`.
    ids: HashMap<&'a str, Node<'a, 'd>>,
    /// Media items already made, by producer id.
    media: HashMap<String, Option<(ItemId, f64)>>,
    /// Network resources already reported (KDN-46), so each is warned about once.
    remote_seen: HashSet<String>,
    entries: usize,
    /// The MLT track (index in the sequence tractor, the background track being 0) being read.
    cur_mlt: usize,
    /// Where the track being read is, for the report ("track V1").
    cur_track: String,
    /// Clips placed so far in the sequence being read, to resolve Kdenlive's groups.
    placed: Vec<Placed>,
    /// The clip transitions (mix entries) met while laying out a Shotcut playlist (SC-5.2).
    pending: Vec<PendingMix<'a, 'd>>,
    /// Frames added to the key positions of the filter being read: Shotcut counts them from the
    /// filter's `in`, CFA4 from the start of the clip (SC-5.3). 0 for Kdenlive.
    key_shift: i64,
    /// An animation string read since the last filter ended in `;loop` (MLT 7.43, SC-5.8).
    loop_seen: bool,
    /// Nested timelines being read (their tractor ids), to stop a cycle and to bound the depth.
    nest: Vec<String>,
    /// Index of the top-level sequence being read, for the report's machine-readable places.
    seq_no: usize,
    /// Proxy copies by producer id (SC-5.4), set as the media's proxy once it exists.
    proxies: HashMap<String, String>,
    /// Width and height of the sequence being read, in pixels.
    dim: (f64, f64),
    /// The sequences of a Kdenlive project (KDN-1): the sequence tractor's XML node, and the item
    /// reserved for it, so a clip that uses another sequence finds it.
    seqs: Vec<(roxmltree::NodeId, ItemId)>,
    /// The sequence being read, for the nesting check.
    cur_seq: Option<roxmltree::NodeId>,
}

/// A clip placed on the sequence: where Kdenlive's group data finds it.
struct Placed {
    mlt: usize,
    start: i64,
    kind: TrackKind,
    track: usize,
    clip: ClipId,
}

/// A Shotcut clip transition: an entry of the track playlist whose frames lie between the two clips
/// (the clips are already shortened by `frames`, so the mix occupies `start..start + frames`).
struct PendingMix<'a, 'd> {
    start: i64,
    frames: i64,
    prod: Node<'a, 'd>,
}

/// A clip read from a playlist, not yet placed: the frames it covered in the document stay the same
/// when a mix later trims it.
struct Laid {
    ti: TrackItem,
    /// First frame and one past the last frame in the document.
    start: i64,
    end: i64,
}

pub(crate) fn import(text: &str, opts: &ImportOptions, report: &mut Report) -> Result<Imported> {
    let doc = parse(text).map_err(|e| Error::parse(Format::Mlt, e))?;
    let root = doc.root_element();
    if root.tag_name().name() != "mlt" {
        return Err(Error::parse(Format::Mlt, "the root element is not <mlt>"));
    }
    let profile = child(root, "profile").ok_or_else(|| Error::parse(Format::Mlt, "no <profile> element"))?;
    let num: i64 = profile.attribute("frame_rate_num").and_then(|v| v.trim().parse().ok()).unwrap_or(0);
    let den: i64 = profile.attribute("frame_rate_den").and_then(|v| v.trim().parse().ok()).unwrap_or(1);
    if num <= 0 || den <= 0 {
        return Err(Error::parse(Format::Mlt, "the profile has no valid frame rate"));
    }
    let rate = FrameRate::new(num, den);
    let size = |name: &str| profile.attribute(name).and_then(|v| v.trim().parse::<u32>().ok()).filter(|v| *v > 0);
    let (width, height) = (size("width").unwrap_or(1920), size("height").unwrap_or(1080));

    // Shotcut first: its tractor carries `shotcut=1`; a Kdenlive file never has a `shotcut*` property,
    // while a file edited by hand may carry stray `kdenlive:` ones (SC-5.1)
    let dialect = if has_prefixed_property(root, "shotcut") || root.attribute("title").is_some_and(|t| t.starts_with("Shotcut version")) {
        Dialect::Shotcut
    } else if has_prefixed_property(root, "kdenlive:") {
        Dialect::Kdenlive
    } else {
        Dialect::Plain
    };
    let mut ids = HashMap::new();
    for n in elements(root) {
        if matches!(n.tag_name().name(), "producer" | "chain" | "playlist" | "tractor")
            && let Some(id) = n.attribute("id")
        {
            ids.insert(id, n);
        }
    }
    // Shotcut writes its own version string as the title: that is not the project's name
    let name = root
        .attribute("title")
        .map(str::trim)
        .filter(|t| !t.is_empty() && !(dialect == Dialect::Shotcut && t.starts_with("Shotcut version")))
        .map(str::to_string)
        .or_else(|| opts.name.clone())
        .unwrap_or_else(|| "Imported MLT".into());
    let mut imp = Imp {
        b: Builder::new(&name),
        opts,
        report,
        rate,
        fps: rate.as_f64(),
        dialect,
        root: root.attribute("root").map(str::trim).filter(|r| !r.is_empty()).map(str::to_string),
        ids,
        media: HashMap::new(),
        remote_seen: HashSet::new(),
        entries: 0,
        cur_mlt: 0,
        cur_track: String::new(),
        placed: Vec::new(),
        pending: Vec::new(),
        key_shift: 0,
        loop_seen: false,
        nest: Vec::new(),
        seq_no: 0,
        proxies: HashMap::new(),
        dim: (f64::from(width), f64::from(height)),
        seqs: Vec::new(),
        cur_seq: None,
    };
    if has_prefixed_property(root, "duck_") {
        imp.report.unsupported("automatic audio ducking settings (duck_*) are not imported: the audio plays without ducking");
    }
    imp.report.info(match dialect {
        Dialect::Kdenlive => format!("Kdenlive project (MLT {})", root.attribute("version").unwrap_or("?")),
        Dialect::Shotcut => format!("Shotcut project (MLT {})", root.attribute("version").unwrap_or("?")),
        Dialect::Plain => format!("MLT project (MLT {})", root.attribute("version").unwrap_or("?")),
    });

    // Sequences: tractors no other tractor uses as a track and no playlist places as a clip.
    let mut used: Vec<&str> = Vec::new();
    for n in elements(root) {
        match n.tag_name().name() {
            "tractor" => used.extend(children(n, "track").filter_map(|t| t.attribute("producer"))),
            "playlist" if n.attribute("id") != Some("main_bin") => used.extend(children(n, "entry").filter_map(|e| e.attribute("producer"))),
            _ => {}
        }
    }
    let roots: Vec<Node<'_, '_>> =
        elements(root).filter(|n| n.tag_name().name() == "tractor" && n.attribute("id").is_none_or(|id| !used.contains(&id))).collect();
    // Kdenlive 22.12 and later wrap the timeline in a project tractor whose only track is the sequence
    let mut roots: Vec<Node<'_, '_>> = roots.into_iter().map(|r| imp.unwrap_project_tractor(r)).collect();
    // Kdenlive 25 and later keep several sequences; one that another sequence uses as a clip is no root
    // (nothing uses the others), so the sequence tractors (`kdenlive:uuid`) are added too (KDN-1)
    if dialect == Dialect::Kdenlive {
        let all: Vec<Node<'_, '_>> = elements(root)
            .filter(|n| n.tag_name().name() == "tractor" && prop(*n, "kdenlive:uuid").is_some() && prop(*n, "kdenlive:producer_type") == Some("17"))
            .map(|n| imp.unwrap_project_tractor(n))
            .collect();
        for n in all {
            if !roots.iter().any(|r| r.id() == n.id()) {
                roots.push(n);
            }
        }
        // the sequence open in the editor comes first
        let active = root
            .descendants()
            .filter(|n| n.tag_name().name() == "property" && n.attribute("name") == Some("kdenlive:docproperties.activetimeline"))
            .find_map(|n| n.text())
            .map(str::trim)
            .filter(|a| !a.is_empty());
        if let Some(a) = active
            && let Some(i) = roots.iter().position(|r| prop(*r, "kdenlive:uuid") == Some(a))
        {
            let first = roots.remove(i);
            roots.insert(0, first);
        }
    }
    if roots.is_empty() {
        return Err(Error::Empty);
    }
    let mut named: Vec<(Node<'_, '_>, String)> = Vec::new();
    for (i, tractor) in roots.iter().enumerate() {
        let seq_name = prop(*tractor, "kdenlive:sequenceproperties.sequencename")
            .or_else(|| prop(*tractor, "shotcut:name"))
            .filter(|n| !n.is_empty())
            .map(str::to_string)
            .or_else(|| if roots.len() > 1 { prop(*tractor, "kdenlive:clipname").filter(|n| !n.is_empty()).map(str::to_string) } else { None })
            .unwrap_or_else(|| if i == 0 { name.clone() } else { format!("{name} {}", i + 1) });
        let id = imp.b.reserve_sequence(&seq_name, settings_for(rate, width, height, false), None);
        imp.seqs.push((tractor.id(), id));
        named.push((*tractor, seq_name));
    }
    for (i, ((tractor, seq_name), (_, id))) in named.iter().zip(imp.seqs.clone()).enumerate() {
        imp.cur_seq = Some(tractor.id());
        imp.seq_no = i;
        imp.sequence(*tractor, seq_name, id, width, height);
        imp.b.top.push(id);
    }
    Ok(imp.b.finish())
}

impl<'a, 'd> Imp<'a, 'd, '_> {
    /// Frames of a clock value or frame count (T3).
    fn frames(&mut self, v: &str) -> Option<i64> {
        let v = v.trim();
        if v.is_empty() {
            return None;
        }
        if let Some((hms, ms)) = v.split_once('.').or(Some((v, ""))).filter(|_| v.contains(':')) {
            let mut parts = hms.split(':');
            let (h, m, s) = (parts.next()?, parts.next()?, parts.next()?);
            if parts.next().is_some() {
                // HH:MM:SS:FF timecode
                let f: i64 = hms.rsplit(':').next()?.parse().ok()?;
                let (h, m, s): (i64, i64, i64) = (h.parse().ok()?, m.parse().ok()?, s.parse().ok()?);
                return Some(((self.fps * (h * 3600) as f64).floor() + (self.fps * (m * 60) as f64).floor() + (self.fps * s as f64).round()) as i64 + f);
            }
            let (h, m): (f64, f64) = (h.parse().ok()?, m.parse().ok()?);
            let secs: f64 = format!("{s}.{}", if ms.is_empty() { "0" } else { ms }).parse().ok()?;
            let total = (self.fps * h * 3600.0).floor() + (self.fps * m * 60.0).floor() + (self.fps * secs).round();
            return (total.is_finite() && total.abs() < 1e12).then_some(total as i64);
        }
        v.parse::<i64>().ok().or_else(|| v.parse::<f64>().ok().filter(|f| f.is_finite()).map(|f| f.round() as i64))
    }

    fn frames_attr(&mut self, n: Node<'a, 'd>, name: &str) -> Option<i64> {
        let v = n.attribute(name)?;
        let f = self.frames(v);
        if f.is_none() {
            self.report.unsupported(format!("a time value {v:?} could not be read"));
        }
        f
    }

    /// The sequence inside a project tractor: a tractor with one track, itself a tractor of tracks
    /// that are tractors (Kdenlive's track containers), is only a wrapper.
    fn unwrap_project_tractor(&self, mut tractor: Node<'a, 'd>) -> Node<'a, 'd> {
        for _ in 0..MAX_DEPTH {
            let mut tracks = children(tractor, "track");
            let (Some(only), None) = (tracks.next(), tracks.next()) else { break };
            let inner = only.attribute("producer").and_then(|p| self.ids.get(p)).copied().filter(|n| n.tag_name().name() == "tractor");
            match inner {
                Some(i)
                    if children(i, "track")
                        .any(|t| t.attribute("producer").and_then(|p| self.ids.get(p)).is_some_and(|n| n.tag_name().name() == "tractor")) =>
                {
                    tractor = i
                }
                _ => break,
            }
        }
        tractor
    }

    fn sequence(&mut self, tractor: Node<'a, 'd>, _name: &str, id: ItemId, width: u32, height: u32) {
        let mut seq = crate::common::empty_sequence(settings_for(self.rate, width, height, false));
        let mut index = [0usize; 2]; // video, audio
        self.placed.clear();
        for (mlt, t) in children(tractor, "track").enumerate() {
            self.cur_mlt = mlt;
            let Some(pid) = t.attribute("producer") else { continue };
            let Some(&node) = self.ids.get(pid) else {
                self.report.unsupported(format!("a track refers to the missing producer {pid:?}"));
                continue;
            };
            match node.tag_name().name() {
                // a Kdenlive track: a tractor of two playlists (the second holds the partner of a mix)
                "tractor" => {
                    let kind = if prop(node, "kdenlive:audio_track") == Some("1") { TrackKind::Audio } else { TrackKind::Video };
                    let track_name = prop(node, "kdenlive:track_name").filter(|n| !n.is_empty()).map(str::to_string);
                    let at = self.next_track(&mut seq, kind, &mut index, track_name);
                    self.at_track(kind, at);
                    let mut lists: Vec<Vec<Laid>> = Vec::new();
                    for inner in children(node, "track") {
                        let Some(inner_id) = inner.attribute("producer") else { continue };
                        match self.ids.get(inner_id) {
                            Some(&p) if p.tag_name().name() == "playlist" => lists.push(self.lay(p, kind)),
                            _ => self.report.unsupported(format!("a track refers to the missing playlist {inner_id:?}")),
                        }
                    }
                    // a mix between two clips of one track lives in the track's own tractor
                    let mixes = self.kdenlive_mixes(node, &mut lists, kind);
                    let mut placed = Vec::new();
                    for list in lists {
                        placed.extend(self.put(list, &mut seq, kind, at));
                    }
                    for x in mixes {
                        let on = |id: Option<ClipId>| id.is_some_and(|c| placed.iter().any(|(p, t)| *p == c && *t == at));
                        if on(x.from) && on(x.to) {
                            if let Some(tr) = seq.tracks_mut(kind).get_mut(at) {
                                tr.transitions.push(x);
                                tr.sort();
                            }
                        } else {
                            self.report.unsupported(format!("{}: a mix could not be kept: its clips are not on one track", self.cur_track));
                        }
                    }
                    self.transitions(node, true);
                }
                // a Shotcut track, or any plain MLT track: one playlist
                "playlist" => {
                    if pid == "main_bin" {
                        continue;
                    }
                    let typed = prop(node, "shotcut:video") == Some("1") || prop(node, "shotcut:audio") == Some("1");
                    // Shotcut's background track (the first one, a black producer) is not a timeline track (C3)
                    if self.dialect == Dialect::Shotcut && !typed && (mlt == 0 || pid == "background") {
                        continue;
                    }
                    let (hide_video, hide_audio) = hide_flags(t.attribute("hide"));
                    let hidden_picture = hide_video && prop(node, "shotcut:video") != Some("1");
                    let kind = if prop(node, "shotcut:audio") == Some("1") || prop(node, "kdenlive:audio_track") == Some("1") || hidden_picture {
                        TrackKind::Audio
                    } else {
                        TrackKind::Video
                    };
                    let track_name = prop(node, "shotcut:name").filter(|n| !n.is_empty()).map(str::to_string);
                    let at = self.next_track(&mut seq, kind, &mut index, track_name);
                    self.at_track(kind, at);
                    if let Some(tr) = seq.tracks_mut(kind).get_mut(at) {
                        tr.locked = prop(node, "shotcut:lock") == Some("1");
                        match kind {
                            // a video track whose picture is hidden is switched off; an audio track whose sound is hidden is muted
                            TrackKind::Video => tr.enabled = !hide_video,
                            TrackKind::Audio => tr.muted = hide_audio && !hidden_picture,
                        }
                    }
                    self.playlist(node, &mut seq, kind, at);
                }
                // the black background track of both programs
                _ => {}
            }
        }
        self.report.context = None;
        self.transitions(tractor, false);
        self.guides(tractor, &mut seq);
        self.groups(tractor, &mut seq);
        self.b.put_sequence(id, seq);
    }

    /// The report's machine-readable place is now track `at` of `kind` in the sequence being read
    /// (not inside a nested timeline, which has no top-level index).
    fn at_track(&mut self, kind: TrackKind, at: usize) {
        self.report.context = if self.nest.is_empty() {
            Some(crate::Target { sequence: self.seq_no, video: kind == TrackKind::Video, track: at, time: Tick::ZERO })
        } else {
            None
        };
    }

    fn at_time(&mut self, time: Tick) {
        if let Some(c) = &mut self.report.context {
            c.time = time;
        }
    }

    /// Kdenlive's guides (`kdenlive:sequenceproperties.guides`, older: `kdenlive:docproperties.guides`
    /// on the bin) as sequence markers.
    fn guides(&mut self, tractor: Node<'a, 'd>, seq: &mut Sequence) {
        let json =
            prop(tractor, "kdenlive:sequenceproperties.guides").or_else(|| self.ids.get("main_bin").and_then(|b| prop(*b, "kdenlive:docproperties.guides")));
        let Some(json) = json.map(str::trim).filter(|j| !j.is_empty()) else { return };
        let Ok(serde_json::Value::Array(list)) = serde_json::from_str::<serde_json::Value>(json) else {
            self.report.unsupported("the guides could not be read");
            return;
        };
        for g in list.iter().take(MAX_GUIDES) {
            let Some(pos) = g.get("pos").and_then(serde_json::Value::as_i64).filter(|p| *p >= 0) else { continue };
            let comment = g.get("comment").and_then(serde_json::Value::as_str).unwrap_or("").to_string();
            seq.markers.push(Marker {
                shot_ref: None,
                id: MarkerId(self.b.alloc()),
                start: self.rate.tick_of(pos),
                duration: Tick::ZERO,
                name: comment,
                comment: String::new(),
                kind: MarkerKind::Comment,
                color: Label::Violet,
            });
        }
        seq.markers.sort_by_key(|m| m.start);
    }

    /// Kdenlive's clip groups (`kdenlive:sequenceproperties.groups`, older:
    /// `kdenlive:docproperties.groups`): an `AVSplit` group is a picture clip with its sound (linked),
    /// any other group is a group of clips. A leaf is `<track>:<start frame>`, the track counted
    /// without the background track.
    fn groups(&mut self, tractor: Node<'a, 'd>, seq: &mut Sequence) {
        let json =
            prop(tractor, "kdenlive:sequenceproperties.groups").or_else(|| self.ids.get("main_bin").and_then(|b| prop(*b, "kdenlive:docproperties.groups")));
        let Some(json) = json.map(str::trim).filter(|j| !j.is_empty()) else { return };
        let Ok(serde_json::Value::Array(list)) = serde_json::from_str::<serde_json::Value>(json) else {
            self.report.unsupported("the clip groups could not be read");
            return;
        };
        for g in list.iter().take(MAX_GUIDES) {
            let mut leaves = Vec::new();
            collect_leaves(g, &mut leaves, 0);
            let clips: Vec<(TrackKind, usize, ClipId)> = leaves
                .iter()
                .filter_map(|(track, start)| self.placed.iter().find(|p| p.mlt == track + 1 && p.start == *start).map(|p| (p.kind, p.track, p.clip)))
                .collect();
            if clips.len() < 2 {
                continue;
            }
            let av = g.get("type").and_then(serde_json::Value::as_str) == Some("AVSplit");
            let tag = if av { self.b.link_id() } else { self.b.alloc() };
            for (kind, at, clip) in clips {
                if let Some(ti) = seq.tracks_mut(kind).get_mut(at).and_then(|t| t.items.iter_mut().find(|i| i.id == clip)) {
                    if av {
                        ti.link = Some(tag);
                    } else {
                        ti.group = Some(tag);
                    }
                }
            }
        }
    }

    fn next_track(&mut self, seq: &mut Sequence, kind: TrackKind, index: &mut [usize; 2], name: Option<String>) -> usize {
        let slot = if kind == TrackKind::Video { 0 } else { 1 };
        let at = *index.get(slot).unwrap_or(&0);
        if let Some(c) = index.get_mut(slot) {
            *c += 1;
        }
        if !self.b.ensure_tracks(seq, kind, at + 1) {
            self.report.unsupported("tracks past the supported track count were not imported");
        }
        if let (Some(name), Some(t)) = (name, seq.tracks_mut(kind).get_mut(at)) {
            t.name = name;
        }
        let label = seq.tracks(kind).get(at).map(|t| t.name.clone()).unwrap_or_default();
        self.cur_track = if kind == TrackKind::Video { format!("video track {} {label:?}", at + 1) } else { format!("audio track {} {label:?}", at + 1) };
        at
    }

    /// Lay the entries of a playlist on track `at` of `kind`.
    fn playlist(&mut self, playlist: Node<'a, 'd>, seq: &mut Sequence, kind: TrackKind, at: usize) {
        let mut list = self.lay(playlist, kind);
        let mixes = std::mem::take(&mut self.pending);
        let made = self.mixes(&mut list, mixes, kind);
        let placed = self.put(list, seq, kind, at);
        for (x, o, i) in made {
            let on = |id: ClipId| placed.iter().any(|(p, t)| *p == id && *t == at);
            if on(o) && on(i) {
                if let Some(tr) = seq.tracks_mut(kind).get_mut(at) {
                    tr.transitions.push(x);
                    tr.sort();
                }
            } else {
                self.report.unsupported(format!("{}: a transition could not be kept: its clips are not on one track", self.cur_track));
            }
        }
    }

    /// Shotcut's clip transitions as CFA4 transitions (SC-5.2). The playlist holds the first clip
    /// shortened by the mix, the mix, and the second clip shortened by the mix; the mix shows the frames
    /// after the first clip's last frame and the frames before the second clip's `in` (checked against
    /// `melt`: the clip resumes at `in`, the mix covers the `frames` source frames before it). CFA4
    /// keeps the clips one after the other with the transition around the cut, so the first clip is
    /// extended to the middle of the mix and the second one starts there with an earlier source start:
    /// every frame of the mix shows the same source frames as in Shotcut.
    /// A transition with no clip on both sides, or without the source frames to extend into, is reported
    /// and left as a gap. Returns each transition with its outgoing and incoming clip.
    fn mixes(&mut self, list: &mut [Laid], mixes: Vec<PendingMix<'a, 'd>>, kind: TrackKind) -> Vec<(Transition, ClipId, ClipId)> {
        let mut out = Vec::new();
        for m in mixes {
            let at = format!("{}, frame {}", self.cur_track, m.start);
            self.at_time(self.rate.tick_of(m.start));
            let end = m.start.saturating_add(m.frames);
            let o = list.iter().position(|l| l.end == m.start);
            let i = list.iter().position(|l| l.start == end);
            let (Some(o), Some(i)) = (o, i) else {
                self.report.unsupported_at(at, format!("the {}-frame transition is not between two clips and was not imported", m.frames));
                continue;
            };
            if m.frames < 2 {
                self.report.unsupported_at(at, "a transition shorter than two frames was not imported");
                continue;
            }
            let cut = m.start.saturating_add(m.frames.saturating_add(1) / 2);
            let cut_t = self.rate.tick_of(cut);
            let back = list[i].ti.start - cut_t;
            let need = crate::common::scaled(back, list[i].ti.speed);
            if list[i].ti.source_in < need {
                self.report
                    .unsupported_at(at, format!("the {}-frame transition was not imported: the clip after it has no source frames before its start", m.frames));
                continue;
            }
            let (out_id, in_id) = (list[o].ti.id, list[i].ti.id);
            list[o].ti.duration = cut_t - list[o].ti.start;
            let inc = &mut list[i].ti;
            inc.source_in -= need;
            inc.duration = inc.end() - cut_t;
            inc.start = cut_t;
            let audio = kind == TrackKind::Audio;
            let luma = children(m.prod, "transition").find(|t| matches!(prop(t.to_owned(), "mlt_service"), Some("luma" | "movit.luma_mix")));
            let shaped = luma.is_some_and(|t| prop(t, "resource").is_some_and(|r| !r.is_empty()));
            let name = if shaped && !audio { "wipe" } else { "dissolve" };
            if shaped {
                self.report.converted_at(at, "a luma wipe shape is not imported: the transition is the nearest CFA4 transition");
            }
            out.push((
                Transition {
                    id: TransitionId(self.b.alloc()),
                    effect: transition_effect(name, audio, self.report),
                    start: self.rate.tick_of(m.start),
                    duration: self.rate.tick_of(m.frames),
                    from: Some(out_id),
                    to: Some(in_id),
                    align: TransitionAlign::CenterAtCut,
                    reverse: false,
                    interchange: Default::default(),
                },
                out_id,
                in_id,
            ));
        }
        out
    }

    /// Read the entries of a playlist as clips, without placing them.
    fn lay(&mut self, playlist: Node<'a, 'd>, kind: TrackKind) -> Vec<Laid> {
        let mut out = Vec::new();
        let mut cursor: i64 = 0;
        for e in elements(playlist) {
            match e.tag_name().name() {
                "blank" => {
                    let len = e.attribute("length").and_then(|v| self.frames(v)).unwrap_or(0);
                    cursor = cursor.saturating_add(len.max(0));
                }
                "entry" => {
                    self.entries += 1;
                    if self.entries > MAX_ENTRIES {
                        self.report.unsupported(format!("more than {MAX_ENTRIES} playlist entries: the rest was not imported"));
                        return out;
                    }
                    let Some(pid) = e.attribute("producer") else { continue };
                    let Some(&prod) = self.ids.get(pid) else {
                        self.report.unsupported(format!("an entry refers to the missing producer {pid:?}"));
                        continue;
                    };
                    if self.dialect != Dialect::Kdenlive && is_mix(prod) {
                        // a clip transition: the neighbours are already shortened by its length, so it
                        // moves the cursor; `mixes` turns it into a CFA4 transition once the clips are laid
                        let first = self.frames_attr(e, "in").unwrap_or(0).max(0);
                        let last = self.frames_attr(e, "out").or_else(|| self.frames_attr(prod, "out")).unwrap_or(first - 1);
                        let frames = last.saturating_sub(first).saturating_add(1).max(0);
                        self.pending.push(PendingMix { start: cursor, frames, prod });
                        cursor = cursor.saturating_add(frames);
                        continue;
                    }
                    let first = self.frames_attr(e, "in").unwrap_or(0).max(0);
                    let last = match self.frames_attr(e, "out") {
                        Some(o) => Some(o),
                        None => self.frames_attr(prod, "out"),
                    };
                    let Some(last) = last.filter(|l| *l >= first) else {
                        self.report.unsupported(format!("the entry of {pid:?} has no usable in/out range"));
                        continue;
                    };
                    let frames = last.saturating_sub(first).saturating_add(1);
                    let start = cursor;
                    cursor = cursor.saturating_add(frames);
                    // a Shotcut Adjustment Clip (`meta.fx_cut`) is a CFA4 Adjustment Layer (SC-5.7)
                    let fx_cut = self.dialect == Dialect::Shotcut && kind == TrackKind::Video && (is_fx_cut(prod) || is_fx_cut(e));
                    let made = if fx_cut { Some((self.adjustment_layer(pid, prod, frames), 1.0)) } else { self.media_of(pid, prod, kind, 0) };
                    let Some((item, speed)) = made else { continue };
                    let name = self.clip_name(prod, item);
                    let mut ti = self.b.clip(item, kind, &name, self.rate.tick_of(start), self.rate.tick_of(frames), Tick::ZERO);
                    ti.source_in = crate::common::scaled(self.rate.tick_of(first), speed);
                    if (speed - 1.0).abs() > 1e-9 {
                        ti.speed = speed;
                    }
                    let before = ti.effects.len();
                    self.effects(e, prod, kind, &mut ti);
                    if fx_cut {
                        self.adjustment_report(&ti, before, start);
                    }
                    out.push(Laid { ti, start, end: cursor });
                }
                // nested playlists are not mixes, only the entry and blank elements place clips
                _ => {}
            }
        }
        out
    }

    /// The Adjustment Layer item of a Shotcut Adjustment Clip: one item per producer, as long as the
    /// producer (or the longest entry that uses it), the size and rate of the sequence (SC-5.7). The
    /// producer's own picture is not imported: Shotcut hides it too.
    fn adjustment_layer(&mut self, pid: &str, prod: Node<'a, 'd>, frames: i64) -> ItemId {
        let key = format!("fx_cut:{pid}");
        if let Some(id) = self.b.find_media(&key) {
            return id;
        }
        let length = self.frames_attr(prod, "out").map(|o| o.saturating_add(1)).unwrap_or(0).max(frames).max(1);
        let name = prop(prod, "shotcut:caption").filter(|n| !n.is_empty()).unwrap_or("Adjustment Layer").to_string();
        let kind = ItemKind::AdjustmentLayer { width: self.dim.0 as u32, height: self.dim.1 as u32, rate: self.rate, duration: self.rate.tick_of(length) };
        let id = self.b.p.add_item(&name, Label::Lavender, kind, None);
        self.b.register_media(&key, id);
        id
    }

    /// What the importer says about an Adjustment Clip: that it became a layer, and when the layer
    /// would do nothing (no filter CFA4 knows, or no video track below it).
    fn adjustment_report(&mut self, ti: &TrackItem, effects_before: usize, start: i64) {
        let at = format!("{}, clip {:?}, frame {start}", self.cur_track, ti.name);
        self.report.info("a Shotcut Adjustment Clip was imported as an Adjustment Layer: its filters apply to the tracks below it");
        if ti.effects.len() == effects_before {
            self.report.warn_at(at.clone(), "the Adjustment Layer has no filter CFA4 knows and changes nothing");
        }
        if self.report.context.as_ref().is_some_and(|c| c.video && c.track == 0) {
            self.report.warn_at(at, "the Adjustment Layer is on the lowest video track: there is nothing below it to adjust");
        }
    }

    /// Place laid clips on track `at` (or the next free one); the track each clip got.
    fn put(&mut self, list: Vec<Laid>, seq: &mut Sequence, kind: TrackKind, at: usize) -> Vec<(ClipId, usize)> {
        let mut done = Vec::new();
        for Laid { ti, start, .. } in list {
            let clip = ti.id;
            match self.b.place(seq, kind, at, ti) {
                None => self.report.unsupported("a clip past the supported track count was not imported"),
                Some(placed) => {
                    if placed != at {
                        self.report.converted("clips that overlap on one track (a mix) were placed on an extra track");
                    }
                    self.placed.push(Placed { mlt: self.cur_mlt, start, kind, track: placed, clip });
                    done.push((clip, placed));
                }
            }
        }
        done
    }

    fn clip_name(&self, prod: Node<'a, 'd>, item: ItemId) -> String {
        prop(prod, "kdenlive:clipname")
            .or_else(|| prop(prod, "shotcut:caption"))
            .filter(|n| !n.is_empty())
            .map(str::to_string)
            .or_else(|| self.b.p.item(item).map(|i| i.name.clone()))
            .unwrap_or_else(|| "Clip".into())
    }

    /// The media item behind a producer, and its playback speed (a `timewarp` producer).
    fn media_of(&mut self, pid: &str, prod: Node<'a, 'd>, kind: TrackKind, depth: usize) -> Option<(ItemId, f64)> {
        if let Some(found) = self.media.get(pid) {
            return *found;
        }
        let made = self.make_media(pid, prod, kind, depth);
        if let Some((item, speed)) = made
            && self.dialect == Dialect::Shotcut
        {
            self.clip_markers(prod, item, speed);
        }
        self.media.insert(pid.to_string(), made);
        made
    }

    fn make_media(&mut self, pid: &str, prod: Node<'a, 'd>, kind: TrackKind, depth: usize) -> Option<(ItemId, f64)> {
        if depth > MAX_DEPTH {
            self.report.unsupported("producers nested too deeply: a clip was not imported");
            return None;
        }
        if let Some(&(_, item)) = self.seqs.iter().find(|(n, _)| prod.tag_name().name() == "tractor" && *n == prod.id()) {
            // a clip that plays another sequence (Kdenlive 25: a sequence in the bin used on a track)
            return match self.cur_seq {
                Some(cur) if cur != prod.id() && !self.reaches(prod, cur) => Some((item, 1.0)),
                _ => {
                    self.report.unsupported(format!("the sequence {pid:?} contains itself: its clip was not imported"));
                    None
                }
            };
        }
        if prod.tag_name().name() == "tractor" && self.dialect == Dialect::Shotcut {
            return self.nested(pid, prod);
        }
        let service = prop(prod, "mlt_service").unwrap_or("").to_string();
        let mut resource = prop(prod, "resource").unwrap_or("").to_string();
        // a Shotcut proxy clip plays a small copy: the project keeps the original (`shotcut:resource`)
        // and the copy as the item's proxy, which CFA4 switches on by itself
        let proxy = (self.dialect == Dialect::Shotcut && prop(prod, "shotcut:proxy").is_some())
            .then(|| prop(prod, "shotcut:resource").filter(|r| !r.is_empty()).map(str::to_string))
            .flatten()
            .filter(|orig| *orig != resource && service != "timewarp");
        if let Some(orig) = &proxy {
            self.report.converted(format!("the proxy clip {pid:?} points back to its original {orig:?}"));
            let copy = std::mem::replace(&mut resource, orig.clone());
            self.proxies.insert(pid.to_string(), copy);
        }
        let length =
            self.frames_attr(prod, "out").map(|o| o.saturating_add(1)).or_else(|| prop(prod, "length").and_then(|l| l.parse::<i64>().ok())).unwrap_or(0).max(0);
        let spec = MediaSpec { duration: Some(self.rate.tick_of(length)), ..Default::default() };
        match service.as_str() {
            "avformat" | "avformat-novalidate" | "qimage" | "pixbuf" | "" if !resource.is_empty() && image_pattern(&resource).is_some() => {
                self.image_sequence(pid, prod, &resource, length)
            }
            "avformat" | "avformat-novalidate" | "qimage" | "pixbuf" | "" if !resource.is_empty() => {
                let path = self.media_path(&resource);
                let name = file_name(&path).to_string();
                Some((self.b.file_media(&path, &name, &path, &spec, None), 1.0))
            }
            "timewarp" => {
                let speed = prop(prod, "warp_speed").and_then(|s| s.parse::<f64>().ok()).filter(|s| s.is_finite() && s.abs() > 1e-6);
                let source =
                    prop(prod, "warp_resource").map(str::to_string).or_else(|| resource.split_once(':').map(|(_, r)| r.to_string())).filter(|r| !r.is_empty());
                match (speed, source) {
                    (Some(speed), Some(source)) => {
                        let path = self.media_path(&source);
                        let name = file_name(&path).to_string();
                        let full = MediaSpec { duration: Some(self.rate.tick_of((length as f64 * speed.abs()).round() as i64)), ..Default::default() };
                        Some((self.b.file_media(&path, &name, &path, &full, None), speed.abs()))
                    }
                    _ => {
                        self.report.unsupported(format!("the speed clip {pid:?} has no usable speed or source"));
                        None
                    }
                }
            }
            "count" if self.dialect == Dialect::Shotcut => {
                let g = Generator::CountingLeader;
                let name = g.label();
                Some((self.b.generator_media("count", &name, g, &spec, None), 1.0))
            }
            "color" | "colour" => {
                let g = color_generator(&resource);
                let name = g.label();
                Some((self.b.generator_media(&format!("color:{resource}"), &name, g, &spec, None), 1.0))
            }
            other => {
                let label = if other.is_empty() { "an unknown producer".to_string() } else { format!("the producer service {other:?}") };
                if kind == TrackKind::Audio {
                    self.report.unsupported(format!("{label} is not supported: its clip was left out"));
                    return None;
                }
                self.report.converted(format!("{label} is not supported: a transparent placeholder was used"));
                let g = Generator::TransparentVideo;
                let name = format!("{} (unsupported)", if other.is_empty() { "Producer" } else { other });
                Some((self.b.generator_media(&format!("unsupported:{pid}"), &name, g, &spec, None), 1.0))
            }
        }
    }

    /// A Shotcut clip that is itself a timeline (a tractor used as a clip): a nested sequence, up to
    /// [`MAX_NEST`] deep; a cycle is reported and the clip left out.
    fn nested(&mut self, pid: &str, prod: Node<'a, 'd>) -> Option<(ItemId, f64)> {
        if self.nest.len() >= MAX_NEST || self.nest.iter().any(|n| n == pid) {
            self.report.unsupported(format!("the nested timeline {pid:?} is too deep or contains itself: its clip was not imported"));
            return None;
        }
        let name = prop(prod, "shotcut:caption").or_else(|| prop(prod, "shotcut:name")).filter(|n| !n.is_empty()).unwrap_or(pid).to_string();
        // the nested timeline is read with its own track state; the outer one is put back afterwards
        let (placed, mlt, track, pending, shift) =
            (std::mem::take(&mut self.placed), self.cur_mlt, std::mem::take(&mut self.cur_track), std::mem::take(&mut self.pending), self.key_shift);
        let context = self.report.context.take();
        self.nest.push(pid.to_string());
        let (w, h) = (self.dim.0 as u32, self.dim.1 as u32);
        let id = self.b.reserve_sequence(&name, settings_for(self.rate, w, h, false), None);
        self.sequence(prod, &name, id, w, h);
        self.nest.pop();
        self.report.context = context;
        (self.placed, self.cur_mlt, self.cur_track, self.pending, self.key_shift) = (placed, mlt, track, pending, shift);
        self.report.info(format!("the nested timeline {name:?} was imported as a nested sequence"));
        Some((id, 1.0))
    }

    /// A numbered image sequence (`img%04d.png`): the media is the first image, as CFA4 reads a
    /// sequence; `ttl` (frames each image is held) is not imported.
    fn image_sequence(&mut self, pid: &str, prod: Node<'a, 'd>, resource: &str, length: i64) -> Option<(ItemId, f64)> {
        let begin = prop(prod, "begin").and_then(|b| b.trim().parse::<u64>().ok()).unwrap_or(0);
        let first = image_pattern(resource).map(|(pre, width, post)| format!("{pre}{begin:0width$}{post}"))?;
        if prop(prod, "ttl").and_then(|t| t.trim().parse::<i64>().ok()).is_some_and(|t| t > 1) {
            self.report.converted(format!("each image of the sequence {pid:?} is held for several frames in Shotcut: that is not imported"));
        }
        let path = self.media_path(&first);
        let name = file_name(&path).to_string();
        let spec = MediaSpec {
            duration: Some(self.rate.tick_of(length)),
            kind: Some(cfa4_media::MediaKind::ImageSequence),
            video: Some((self.dim.0 as u32, self.dim.1 as u32, self.rate)),
            ..Default::default()
        };
        Some((self.b.file_media(&path, &name, &path, &spec, None), 1.0))
    }

    /// Shotcut's clip markers (`shotcut:markers`: a group per marker with `text`, `start`, `end`,
    /// `color`) on the media item; a marker with `start` = `end` is a point. Times count in the
    /// producer's own time, so a speed clip's are scaled to the media's.
    fn clip_markers(&mut self, prod: Node<'a, 'd>, item: ItemId, speed: f64) {
        let group = children(prod, "properties").find(|g| g.attribute("name") == Some("shotcut:markers"));
        if let Some(copy) = self.proxies.remove(prod.attribute("id").unwrap_or("")) {
            let path = self.media_path(&copy);
            if let Some(ItemKind::Media(m)) = self.b.p.item_mut(item).map(|i| &mut i.kind) {
                m.proxy = Some(cfa4_project::MediaRef::File { path });
            }
        }
        let Some(group) = group else { return };
        let mut found = Vec::new();
        for g in children(group, "properties").take(MAX_MARKERS) {
            let get = |n: &str| children(g, "property").find(|p| p.attribute("name") == Some(n)).map(|p| p.text().unwrap_or("").trim());
            let Some(start) = get("start").and_then(|v| self.frames(v)).filter(|f| *f >= 0) else { continue };
            let end = get("end").and_then(|v| self.frames(v)).filter(|e| *e >= start).unwrap_or(start);
            let scale = |f: i64| crate::common::scaled(self.rate.tick_of(f), speed);
            found.push((scale(start), scale(end) - scale(start), get("text").unwrap_or("").to_string(), nearest_label(get("color").unwrap_or(""))));
        }
        for (start, duration, name, color) in found {
            let marker =
                Marker { shot_ref: None, id: MarkerId(self.b.alloc()), start, duration, name, comment: String::new(), kind: MarkerKind::Comment, color };
            if let Some(ItemKind::Media(m)) = self.b.p.item_mut(item).map(|i| &mut i.kind) {
                m.markers.push(marker);
            }
        }
        if let Some(ItemKind::Media(m)) = self.b.p.item_mut(item).map(|i| &mut i.kind) {
            m.markers.sort_by_key(|m| m.start);
        }
    }

    /// Whether the sequence `from` plays the sequence `target`, however deep: a sequence must not contain
    /// itself. The walk is bounded, and a document too deep or too wide to follow counts as a cycle.
    fn reaches(&self, from: Node<'a, 'd>, target: roxmltree::NodeId) -> bool {
        let mut seen: HashSet<roxmltree::NodeId> = HashSet::new();
        let mut todo = vec![(from, 0usize)];
        let mut budget = 100_000usize;
        while let Some((n, depth)) = todo.pop() {
            if depth > MAX_DEPTH || budget == 0 {
                return true;
            }
            budget -= 1;
            if !seen.insert(n.id()) {
                continue;
            }
            let refs: Vec<&str> = match n.tag_name().name() {
                "tractor" => children(n, "track").filter_map(|t| t.attribute("producer")).collect(),
                "playlist" => children(n, "entry").filter_map(|e| e.attribute("producer")).collect(),
                _ => Vec::new(),
            };
            for r in refs {
                let Some(&next) = self.ids.get(r) else { continue };
                if next.id() == target {
                    return true;
                }
                todo.push((next, depth + 1));
            }
        }
        false
    }

    /// The path of a producer's media (KDN-46): a network resource (`http://`, `rtsp://`, …) is never
    /// opened or joined to the document's directory; it is kept verbatim (so the clip stays offline until
    /// it is relinked to a local file) and reported once.
    fn media_path(&mut self, resource: &str) -> String {
        if is_remote(resource) {
            let url = resource.trim().to_string();
            if self.remote_seen.insert(url.clone()) {
                self.report.converted(format!(
                    "the media {url:?} is a network resource that CFA4 does not open: its clip stays offline until it is relinked to a local file"
                ));
            }
            return url;
        }
        self.path(resource)
    }

    /// A media path as the program stores it: absolute, or relative to the `root` attribute or the
    /// document's directory.
    fn path(&self, resource: &str) -> String {
        let base = self.root.as_deref().filter(|r| crate::common::is_absolute(r)).or(self.opts.base_dir.as_deref());
        resolve_path(resource, base)
    }

    /// The effects of a clip: Kdenlive's Volume is mapped ([`Self::volume`]), the others through the
    /// KDN-20 table ([`Self::table_effect`]); what neither maps is reported.
    fn effects(&mut self, entry: Node<'a, 'd>, prod: Node<'a, 'd>, kind: TrackKind, ti: &mut TrackItem) {
        let first = self.frames_attr(entry, "in").unwrap_or(0).max(0);
        self.at_time(ti.start);
        for (on_entry, f) in children(entry, "filter").map(|f| (true, f)).chain(children(prod, "filter").map(|f| (false, f))) {
            self.loop_report(ti);
            if prop(f, "internal_added").is_some() {
                continue;
            }
            let disabled = prop(f, "disable") == Some("1");
            if self.dialect == Dialect::Shotcut {
                // Shotcut counts key positions from the filter's `in`; a filter of the producer starts
                // at the producer's frame `in`, the clip at `first`
                self.key_shift = if on_entry { 0 } else { self.frames_attr(f, "in").unwrap_or(first).saturating_sub(first) };
                let done = self.shotcut_filter(f, kind, ti, disabled);
                self.key_shift = 0;
                if done {
                    continue;
                }
            } else if disabled {
                continue;
            }
            let service = prop(f, "kdenlive_id").or_else(|| prop(f, "shotcut:filter")).or_else(|| prop(f, "mlt_service")).unwrap_or("?");
            if self.dialect == Dialect::Kdenlive
                && ((service == "volume" && self.volume(f, ti)) || self.mapped_effect(service, f, kind, ti) || self.table_effect(service, kind, ti))
            {
                continue;
            }
            let at = format!("{}, clip {:?}, frame {}", self.cur_track, ti.name, self.rate.frame_at(ti.start));
            if self.dialect == Dialect::Shotcut {
                let service = prop(f, "mlt_service").unwrap_or("?");
                let named = prop(f, "shotcut:filter").map_or_else(|| format!("{service:?}"), |n| format!("{n:?} ({service})"));
                self.report.unsupported_at(at, format!("the filter {named} has no CFA4 equivalent yet and was not imported"));
                // a marker on the clip shows on the timeline where something is missing (D3)
                let label = prop(f, "shotcut:filter").unwrap_or(service);
                ti.markers.push(Marker {
                    shot_ref: None,
                    id: MarkerId(self.b.alloc()),
                    start: Tick::ZERO,
                    duration: Tick::ZERO,
                    name: format!("Shotcut filter not imported: {label}"),
                    comment: String::new(),
                    kind: MarkerKind::Comment,
                    color: Label::Mango,
                });
            } else {
                self.report.unsupported_at(at, format!("the effect {service:?} is not imported yet"));
            }
        }
        self.loop_report(ti);
    }

    /// Report a `;loop` the last filter's animation ended in (SC-5.8): CFA4 has no repeating keys, so
    /// the keys that were imported play once.
    fn loop_report(&mut self, ti: &TrackItem) {
        if std::mem::take(&mut self.loop_seen) {
            let at = format!("{}, clip {:?}, frame {}", self.cur_track, ti.name, self.rate.frame_at(ti.start));
            self.report.warn_at(at, "an animation ends in \"loop\": CFA4 does not repeat keys, so an imported filter plays its keys once");
        }
    }

    /// A Kdenlive effect through the KDN-20 table (`data/kdenlive-effect-map.csv`): the CFA4 effect the
    /// table names is added to the clip with its default settings (the table has no parameter mapping
    /// yet) and the substitution is reported. An effect the table lists as having no CFA4 equivalent
    /// is reported as dropped. `false` when the table does not decide it (an id it lacks, a stand-in
    /// that is a built-in clip property or of the other track kind), so the caller reports it.
    fn table_effect(&mut self, service: &str, kind: TrackKind, ti: &mut TrackItem) -> bool {
        let Some(entry) = crate::kdenlive_map::effect(service) else { return false };
        if entry.fit == crate::kdenlive_map::Fit::Missing {
            self.report.unsupported(format!("the Kdenlive effect {service:?} has no CFA4 equivalent and was not imported"));
            return true;
        }
        let Some(def) = cfa4_project::effect::find_effect(&entry.cfa4) else { return false };
        let on_track = match def.kind {
            cfa4_project::effect::EffectKind::Video => kind == TrackKind::Video,
            cfa4_project::effect::EffectKind::Audio => kind == TrackKind::Audio,
            _ => false,
        };
        if def.intrinsic || !on_track {
            return false;
        }
        ti.effects.push(def.instance());
        let approx = if entry.fit == crate::kdenlive_map::Fit::Close { " (a similar effect, not an identical one)" } else { "" };
        self.report.converted(format!(
            "the Kdenlive effect {service:?} was imported as CFA4's {:?}{approx} with default settings: its parameters are not imported yet",
            def.name
        ));
        true
    }

    /// Kdenlive's Volume effect (`kdenlive_id` `volume`, animated `level` in dB; the effect
    /// description is `data/effects/volume.xml`, CC0) as the audio clip's Volume level. `false`
    /// when it cannot be mapped (the caller reports it).
    fn volume(&mut self, f: Node<'a, 'd>, ti: &mut TrackItem) -> bool {
        if ti.effect("volume").is_none() {
            return false;
        }
        let Some(level) = prop(f, "level") else { return false };
        let Some(keys) = self.animation(level) else { return false };
        // CFA4's Volume level runs from -287.5 to +15 dB
        let clamp = |v: f64| v.clamp(-287.5, 15.0);
        if keys.iter().any(|(_, v, _)| *v > 15.0) {
            self.report.converted("a Volume gain above +15 dB was limited to +15 dB");
        }
        let first = keys.first().map(|k| clamp(k.1)).unwrap_or(0.0);
        let mut param = Param::new(ParamValue::Float(first));
        if keys.len() > 1 {
            for (frame, v, interp) in &keys {
                let mut kf = Keyframe::new(self.rate.tick_of(frame.saturating_add(self.key_shift)), ParamValue::Float(clamp(*v)));
                kf.interp = *interp;
                param.keyframes.push(kf);
            }
            param.keyframes.sort_by_key(|k| k.time);
        }
        crate::common::set_param(ti, "volume", "level", param);
        true
    }

    /// An MLT animation string (`0=1;00:00:01.000~=2;50|=0`: a position (frames or a clock value),
    /// the operator and the value, separated by `;`) or a plain number, as `(frame, value,
    /// interpolation)` in position order. `=` is linear, `|=` a hold, `~=` a smooth curve; other
    /// operators read as linear. `None` for anything else, a negative position (counted from the
    /// end) included, or more than 10 000 keyframes.
    fn animation(&mut self, s: &str) -> Option<Vec<(i64, f64, Interpolation)>> {
        let num = |v: &str| v.trim().trim_end_matches("dB").trim().parse::<f64>().ok().filter(|f| f.is_finite());
        if let Some(v) = num(s) {
            return Some(vec![(0, v, Interpolation::Linear)]);
        }
        let mut out = Vec::new();
        for part in s.split(';').map(str::trim).filter(|p| !p.is_empty()) {
            if out.len() >= 10_000 {
                return None;
            }
            // MLT 7.43 ends an animation with `;loop` to repeat it: the keys still load, the repeat is reported
            if part == "loop" {
                self.loop_seen = true;
                continue;
            }
            let (pos, interp, value) = if let Some((p, v)) = part.split_once("~=") {
                (p, Interpolation::AutoBezier, v)
            } else if let Some((p, v)) = part.split_once("|=") {
                (p, Interpolation::Hold, v)
            } else if let Some((p, v)) = part.split_once('=') {
                // an operator other than `=` (`$=`, `-=`, …) ends the position with that character
                let p = p.trim_end_matches(['$', '-', '+', '*', '/', '%']);
                (p, Interpolation::Linear, v)
            } else {
                return None;
            };
            let frame = self.frames(pos.trim())?;
            if frame < 0 {
                return None;
            }
            out.push((frame, num(value)?, interp));
        }
        out.sort_by_key(|k| k.0);
        (!out.is_empty()).then_some(out)
    }

    /// Report the compositions and transitions of a sequence that are not mapped. `mixes_done`: the
    /// `luma` and `mix` transitions of a Kdenlive track were read by [`Self::kdenlive_mixes`].
    fn transitions(&mut self, tractor: Node<'a, 'd>, mixes_done: bool) {
        for t in children(tractor, "transition") {
            if prop(t, "internal_added").is_some() || prop(t, "disable") == Some("1") {
                continue;
            }
            let service = prop(t, "kdenlive_id").or_else(|| prop(t, "mlt_service")).unwrap_or("?");
            if matches!(service, "mix" | "qtblend" | "frei0r.cairoblend" | "movit.overlay" | "composite") && self.dialect != Dialect::Kdenlive {
                continue;
            }
            if mixes_done && matches!(prop(t, "mlt_service"), Some("luma" | "mix")) {
                continue;
            }
            self.report.unsupported(format!("the transition {service:?} is not imported yet"));
        }
    }

    /// The mixes (`luma` for the picture, `mix` for the sound) of a Kdenlive track tractor as CFA4
    /// transitions. Kdenlive keeps the two clips of a mix overlapped, the first on the track's first
    /// playlist and the second on the other (`reverse` swaps them); CFA4 keeps them one after the other
    /// with the transition around the cut. Both clips are cut in the middle of the mix and the later
    /// clip's source start moves with its start, so every frame of the mix shows the same source
    /// frames as in Kdenlive (where the cut lies does not change the picture). A mix whose clips do not
    /// have the expected geometry is reported and left as it is.
    fn kdenlive_mixes(&mut self, tractor: Node<'a, 'd>, lists: &mut [Vec<Laid>], kind: TrackKind) -> Vec<Transition> {
        let mut out = Vec::new();
        for t in children(tractor, "transition") {
            if prop(t, "internal_added").is_some() || prop(t, "disable") == Some("1") || !matches!(prop(t, "mlt_service"), Some("luma" | "mix")) {
                continue;
            }
            if let Some(x) = self.one_mix(t, lists, kind) {
                out.push(x);
            }
        }
        out
    }

    fn one_mix(&mut self, t: Node<'a, 'd>, lists: &mut [Vec<Laid>], kind: TrackKind) -> Option<Transition> {
        let (Some(m0), Some(m1)) = (self.frames_attr(t, "in"), self.frames_attr(t, "out")) else {
            self.report.unsupported(format!("{}: a mix has no usable range and was not imported", self.cur_track));
            return None;
        };
        let at = format!("{}, frame {m0}", self.cur_track);
        if lists.len() < 2 || m1.saturating_sub(m0) < 2 {
            self.report.unsupported_at(at, "a mix that is not between two playlists, or shorter than two frames, was not imported");
            return None;
        }
        let swap = prop(t, "reverse") == Some("1");
        let (oi, ii) = if swap { (1, 0) } else { (0, 1) };
        // the clip of a playlist that the mix covers most
        let pick = |list: &Vec<Laid>| -> Option<usize> {
            let cover = |l: &Laid| l.end.min(m1).saturating_sub(l.start.max(m0));
            list.iter().enumerate().filter(|(_, l)| cover(l) > 0).max_by_key(|(_, l)| cover(l)).map(|(i, _)| i)
        };
        let (Some(o), Some(i)) = (lists.get(oi).and_then(pick), lists.get(ii).and_then(pick)) else {
            self.report.unsupported_at(at, "a mix has no clip on both of its sides and was not imported");
            return None;
        };
        let (os, oe) = (lists[oi][o].start, lists[oi][o].end);
        let (is, ie) = (lists[ii][i].start, lists[ii][i].end);
        // the outgoing clip is there from before the mix to its end, the incoming one from its start on
        if !(os <= is && is <= m0 && m1 <= oe && oe <= ie) {
            self.report.unsupported_at(at, "a mix between clips that are not laid out like a Kdenlive mix was not imported");
            return None;
        }
        let cut = m0 + (m1 - m0 + 1) / 2;
        let cut_t = self.rate.tick_of(cut);
        let (out_start, in_end) = (lists[oi][o].ti.start, lists[ii][i].ti.end());
        if cut_t <= out_start || cut_t >= in_end {
            self.report.unsupported_at(at, "a mix whose clips another mix already trimmed too short was not imported");
            return None;
        }
        let (out_id, in_id) = (lists[oi][o].ti.id, lists[ii][i].ti.id);
        lists[oi][o].ti.duration = cut_t - out_start;
        let inc = &mut lists[ii][i].ti;
        let moved = cut_t - inc.start;
        inc.source_in += crate::common::scaled(moved, inc.speed);
        inc.duration = in_end - cut_t;
        inc.start = cut_t;
        let audio = kind == TrackKind::Audio;
        if prop(t, "mlt_service") == Some("luma") && prop(t, "resource").is_some_and(|r| !r.is_empty()) {
            self.report.converted_at(at, "a luma wipe shape is not imported: the transition is a cross dissolve");
        }
        Some(Transition {
            id: TransitionId(self.b.alloc()),
            effect: transition_effect("dissolve", audio, self.report),
            start: self.rate.tick_of(m0),
            duration: self.rate.tick_of(m1 - m0),
            from: Some(out_id),
            to: Some(in_id),
            align: TransitionAlign::CenterAtCut,
            reverse: false,
            interchange: Default::default(),
        })
    }
}

/// The `(track, start frame)` of every clip leaf in a Kdenlive group tree.
fn collect_leaves(g: &serde_json::Value, out: &mut Vec<(usize, i64)>, depth: usize) {
    if depth > MAX_DEPTH {
        return;
    }
    if g.get("type").and_then(serde_json::Value::as_str) == Some("Leaf") {
        if g.get("leaf").and_then(serde_json::Value::as_str) == Some("clip")
            && let Some((track, start)) = g.get("data").and_then(serde_json::Value::as_str).and_then(|d| d.split_once(':'))
            && let (Ok(track), Ok(start)) = (track.trim().parse::<usize>(), start.trim().parse::<i64>())
        {
            out.push((track, start));
        }
        return;
    }
    for c in g.get("children").and_then(serde_json::Value::as_array).into_iter().flatten() {
        collect_leaves(c, out, depth + 1);
    }
}

/// A colour producer's resource (`#rrggbb`, `#aarrggbb`, `0xrrggbbaa`, a few names) as a generator.
/// Whether a producer resource is a network or other non-file URL (`scheme://…`, a scheme of at least two
/// letters so a Windows drive such as `C://` is not one; `file://` is a local file).
fn is_remote(resource: &str) -> bool {
    let r = resource.trim();
    let Some((scheme, rest)) = r.split_once("://") else { return false };
    scheme.len() >= 2
        && !rest.is_empty()
        && scheme.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
        && scheme.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
        && !scheme.eq_ignore_ascii_case("file")
}

/// `(before, digit count, after)` of a printf-style frame number in a resource (`a/img%04d.png`);
/// `%d` has no padding. `None` when the resource has no such pattern.
fn image_pattern(resource: &str) -> Option<(String, usize, String)> {
    let at = resource.find('%')?;
    let rest = &resource[at + 1..];
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    let after = rest.get(digits.len()..)?.strip_prefix('d')?;
    let width = digits.trim_start_matches('0').parse::<usize>().ok().filter(|_| digits.starts_with('0')).or(Some(0))?;
    Some((resource[..at].to_string(), width.min(20), after.to_string()))
}

/// The label colour nearest to a `#rrggbb` marker colour; Violet when it cannot be read.
fn nearest_label(color: &str) -> Label {
    let hex = color.trim().trim_start_matches('#');
    let byte = |i: usize| hex.get(i..i + 2).and_then(|h| u8::from_str_radix(h, 16).ok());
    let (Some(r), Some(g), Some(b)) = (byte(0), byte(2), byte(4)) else { return Label::Violet };
    let d = |l: &Label| {
        let c = l.rgb();
        let sq = |a: u8, b: u8| (i32::from(a) - i32::from(b)).pow(2);
        sq(c[0], r) + sq(c[1], g) + sq(c[2], b)
    };
    Label::ALL.iter().copied().min_by_key(d).unwrap_or(Label::Violet)
}

fn color_generator(resource: &str) -> Generator {
    let r = resource.trim();
    let hex = r.strip_prefix('#').or_else(|| r.strip_prefix("0x")).or_else(|| r.strip_prefix("0X"));
    let named = match r.to_ascii_lowercase().as_str() {
        "black" => Some([0.0, 0.0, 0.0, 1.0]),
        "white" => Some([1.0, 1.0, 1.0, 1.0]),
        "red" => Some([1.0, 0.0, 0.0, 1.0]),
        "green" => Some([0.0, 0.5, 0.0, 1.0]),
        "blue" => Some([0.0, 0.0, 1.0, 1.0]),
        _ => None,
    };
    if let Some(c) = named {
        return if c == [0.0, 0.0, 0.0, 1.0] { Generator::BlackVideo } else { Generator::ColorMatte { color: c } };
    }
    let Some(hex) = hex else { return Generator::BlackVideo };
    let byte = |i: usize| hex.get(i..i + 2).and_then(|h| u8::from_str_radix(h, 16).ok()).map(|v| f32::from(v) / 255.0);
    // 0xRRGGBBAA (MLT) or #RRGGBB / #AARRGGBB (Kdenlive, Qt)
    let color = match hex.len() {
        6 => (|| Some([byte(0)?, byte(2)?, byte(4)?, 1.0]))(),
        8 if r.starts_with('#') => (|| Some([byte(2)?, byte(4)?, byte(6)?, byte(0)?]))(),
        8 => (|| Some([byte(0)?, byte(2)?, byte(4)?, byte(6)?]))(),
        _ => None,
    };
    match color {
        Some(color) => Generator::ColorMatte { color },
        None => Generator::BlackVideo,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sniffs_the_root_element() {
        assert!(sniff("<?xml version='1.0' encoding='utf-8'?>\n<mlt LC_NUMERIC=\"C\">"));
        assert!(sniff("<mlt>"));
        assert!(!sniff("<mlt-other>"));
        assert!(!sniff("<xmeml version=\"4\"><mlt>"));
        assert!(!sniff("<?xml version='1.0'"));
    }

    fn imp_with_fps(num: i64, den: i64) -> (FrameRate, f64) {
        let r = FrameRate::new(num, den);
        (r, r.as_f64())
    }

    #[test]
    fn clock_values_follow_the_mlt_formula() {
        // T3: floor(fps·h·3600) + floor(fps·min·60) + lrint(fps·s)
        let (rate, fps) = imp_with_fps(30000, 1001);
        let mut report = Report::default();
        let opts = ImportOptions::default();
        let mut imp = Imp {
            b: Builder::new("t"),
            opts: &opts,
            report: &mut report,
            rate,
            fps,
            dialect: Dialect::Plain,
            root: None,
            ids: HashMap::new(),
            media: HashMap::new(),
            remote_seen: HashSet::new(),
            entries: 0,
            cur_mlt: 0,
            cur_track: String::new(),
            placed: Vec::new(),
            pending: Vec::new(),
            key_shift: 0,
            loop_seen: false,
            nest: Vec::new(),
            seq_no: 0,
            proxies: HashMap::new(),
            dim: (1920.0, 1080.0),
            seqs: Vec::new(),
            cur_seq: None,
        };
        assert_eq!(imp.frames("00:00:01.000"), Some(30));
        assert_eq!(imp.frames("00:01:00.000"), Some(1798));
        assert_eq!(imp.frames("25"), Some(25));
        assert_eq!(imp.frames("  "), None);
        assert_eq!(imp.frames("nonsense"), None);
        assert_eq!(imp.frames("1:2"), None);
    }

    #[test]
    fn color_resources() {
        assert!(matches!(color_generator("black"), Generator::BlackVideo));
        assert!(matches!(color_generator("#ff0000"), Generator::ColorMatte { color } if color == [1.0, 0.0, 0.0, 1.0]));
        assert!(matches!(color_generator("0x00ff00ff"), Generator::ColorMatte { color } if color == [0.0, 1.0, 0.0, 1.0]));
        assert!(matches!(color_generator("gibberish"), Generator::BlackVideo));
    }
}
