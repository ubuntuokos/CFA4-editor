//! `PKG.META.*` and `PKG.SUB.*` (PV-3): the package declares its master's metadata and its
//! subtitle files in one `cfa4-pkg-meta/1` JSON file; the validator measures the master with the
//! `cfa4-qc` inspection (no decoding) and compares. Everything is read-only and bounded.
//!
//! A declaration that cannot be compared (no metadata file, master cannot be opened, subtitle
//! unreadable) leaves the dependent rule `UNCHECKED`, never `PASS`.

use std::sync::Arc;
use std::sync::atomic::Ordering;

use cfa4_media::SharedReader;
use cfa4_media::reader::FileReader;
use cfa4_time::Tick;
use serde::Deserialize;

use crate::rules::*;
use crate::walk::{Entry, Walk};
use crate::{Finding, Location, Status, ValidationControl, ValidationRequest, glob};

pub const FORMAT: &str = "cfa4-pkg-meta/1";
/// Subtitle files are read whole; anything larger is refused rather than loaded.
const MAX_SUBTITLE_BYTES: u64 = 16 << 20;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Duration {
    pub ticks: i64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rate {
    pub num: i64,
    pub den: i64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AudioDecl {
    pub channels: u32,
    #[serde(default)]
    pub layout: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SubtitleDecl {
    pub file: String,
    pub language: String,
    #[serde(default)]
    pub format: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PkgMeta {
    pub format: String,
    pub master: String,
    pub duration: Duration,
    pub width: u32,
    pub height: u32,
    pub frame_rate: Rate,
    #[serde(default)]
    pub audio: Vec<AudioDecl>,
    #[serde(default)]
    pub subtitles: Vec<SubtitleDecl>,
}

/// What the inspection of the master found.
struct Measured {
    duration: Tick,
    size: Option<(u32, u32)>,
    frame_rate: Option<(i64, i64)>,
    audio_channels: Vec<u32>,
    /// The loudspeaker of each channel per stream, empty where the source does not know its layout.
    audio_speakers: Vec<Vec<String>>,
}

enum Doc {
    NotRequired,
    Missing,
    Ambiguous(Vec<String>),
    Unreadable { path: String, why: String },
    Found { path: String, parsed: Result<PkgMeta, String> },
}

pub(crate) struct MetaState {
    doc: Doc,
    /// `None`: not measured yet.
    measured: Option<Result<Measured, String>>,
}

pub(crate) fn load(req: &ValidationRequest, w: &Walk) -> MetaState {
    let doc = (|| {
        let Some(spec) = &req.profile.meta else { return Doc::NotRequired };
        let hits: Vec<&Entry> = w.files.iter().filter(|e| glob::matches(&spec.file, &e.path)).collect();
        let entry = match hits.as_slice() {
            [] => return Doc::Missing,
            [one] => *one,
            many => return Doc::Ambiguous(many.iter().map(|e| e.path.clone()).collect()),
        };
        if entry.size > req.limits.max_report_bytes {
            return Doc::Unreadable { path: entry.path.clone(), why: format!("larger than {} bytes", req.limits.max_report_bytes) };
        }
        let text = match std::fs::read(req.root.join(&entry.path))
            .map_err(|e| e.to_string())
            .and_then(|b| String::from_utf8(b).map_err(|_| "not UTF-8".to_string()))
        {
            Ok(t) => t,
            Err(why) => return Doc::Unreadable { path: entry.path.clone(), why },
        };
        let parsed = serde_json::from_str::<PkgMeta>(&text)
            .map_err(|e| e.to_string())
            .and_then(|m| if m.format == FORMAT { Ok(m) } else { Err(format!("format {:?}, expected {FORMAT}", m.format)) });
        Doc::Found { path: entry.path.clone(), parsed }
    })();
    MetaState { doc, measured: None }
}

fn loc(path: &str) -> Location {
    Location::file(path)
}

fn find<'a>(w: &'a Walk, path: &str) -> Option<&'a Entry> {
    w.files.iter().find(|e| e.path == path)
}

fn measure(req: &ValidationRequest, control: &ValidationControl, path: &str) -> Result<Measured, String> {
    let reader = FileReader::open(&req.root.join(path)).map_err(|e| e.to_string())?;
    let reader: SharedReader = Arc::new(reader);
    let facts = cfa4_qc::inspect::inspect(path, reader, false, &control.cancel);
    if facts.cancelled {
        return Err("cancelled".into());
    }
    let Some(info) = facts.info else { return Err(facts.open_error.unwrap_or_else(|| "the master file could not be opened".into())) };
    Ok(Measured {
        duration: info.duration,
        size: info.video.as_ref().map(|v| (v.width, v.height)),
        frame_rate: info.video.as_ref().map(|v| (v.frame_rate.num, v.frame_rate.den)),
        audio_channels: info.audio_streams.iter().map(|a| a.channels).collect(),
        audio_speakers: info.audio_streams.iter().map(|a| a.speakers.clone()).collect(),
    })
}

/// `a/b == c/d` without division, in 128 bits so a hostile value cannot overflow.
fn same_rate(a: (i64, i64), b: (i64, i64)) -> bool {
    a.1 != 0 && b.1 != 0 && i128::from(a.0) * i128::from(b.1) == i128::from(b.0) * i128::from(a.1)
}

/// One BCP 47 language tag, checked for its shape only (RFC 5646 §2.1): subtags of 1–8 ASCII
/// letters or digits, the first of 2–3 letters (or 4–8 for a reserved/registered one).
fn language_ok(tag: &str) -> bool {
    let mut parts = tag.split('-');
    let Some(first) = parts.next() else { return false };
    if !(2..=8).contains(&first.len()) || !first.bytes().all(|b| b.is_ascii_alphabetic()) {
        return false;
    }
    parts.all(|p| (1..=8).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_alphanumeric()))
}

fn tolerance(req: &ValidationRequest, m: &Measured, declared_rate: Option<(i64, i64)>) -> Tick {
    let frames = req.profile.meta.as_ref().map_or(1, |s| s.tolerance_frames);
    let rate = m.frame_rate.or(declared_rate).filter(|r| r.0 > 0 && r.1 > 0);
    match rate {
        Some((n, d)) => {
            let one = cfa4_time::FrameRate::new(n, d).frame_duration();
            Tick(one.0.saturating_mul(i64::from(frames)))
        }
        None => Tick(0),
    }
}

pub(crate) fn check(rule: &str, req: &ValidationRequest, w: &Walk, st: &mut MetaState, control: &ValidationControl, push: &mut dyn FnMut(Finding)) {
    let unchecked = |why: &str| Finding::new(rule, Status::Unchecked, why.to_string());
    match &st.doc {
        Doc::NotRequired => return push(Finding::new(rule, Status::NotApplicable, "the profile asks for no package metadata")),
        Doc::Missing => {
            let pat = req.profile.meta.as_ref().map_or("", |s| s.file.as_str());
            return push(if rule == META_PRESENT {
                Finding::new(rule, Status::Fail, format!("no package metadata file ({pat})"))
            } else {
                unchecked("there is no package metadata file")
            });
        }
        Doc::Ambiguous(p) => {
            return push(if rule == META_PRESENT {
                Finding::new(rule, Status::Fail, format!("{} metadata files: exactly one is expected", p.len())).evidence(p.join(", "))
            } else {
                unchecked("there is no single metadata file")
            });
        }
        Doc::Unreadable { path, why } => {
            return push(if rule == META_PRESENT {
                Finding::new(rule, Status::Fail, "the package metadata file cannot be read").at(loc(path)).evidence(why.clone())
            } else {
                unchecked("the metadata file cannot be read").at(loc(path))
            });
        }
        Doc::Found { .. } => {}
    }
    let Doc::Found { path, parsed } = &st.doc else { return };
    let path = path.clone();
    let meta = match parsed {
        Err(e) => {
            return push(if rule == META_PRESENT {
                Finding::new(rule, Status::Fail, "the package metadata file is invalid").at(loc(&path)).evidence(e.clone())
            } else {
                unchecked("the metadata file is not valid, see PKG.META.001").at(loc(&path))
            });
        }
        Ok(m) => m,
    };
    if rule == META_PRESENT {
        return push(Finding::new(rule, Status::Pass, "one well-formed package metadata file").at(loc(&path)));
    }
    let master = find(w, &meta.master);
    if rule == META_MASTER {
        return push(match master {
            Some(e) => Finding::new(rule, Status::Pass, "the declared master is in the package").at(loc(&e.path)),
            None => Finding::new(rule, Status::Fail, "the declared master is not a file of the package").at(loc(&path)).evidence(meta.master.clone()),
        });
    }
    if matches!(rule, SUB_PRESENT | SUB_FORMAT | SUB_LANGUAGE) {
        return subtitles(rule, req, w, meta, &path, None, control, push);
    }
    // everything else needs the measured master
    let Some(master) = master else { return push(unchecked("the declared master is not in the package, see PKG.META.002").at(loc(&path))) };
    if st.measured.is_none() {
        st.measured = Some(measure(req, control, &master.path));
    }
    let m = match &st.measured {
        Some(Ok(m)) => m,
        Some(Err(e)) if e == "cancelled" => return push(Finding::new(rule, Status::Interrupted, "validation cancelled")),
        Some(Err(e)) => return push(unchecked("the master file could not be measured").at(loc(&master.path)).evidence(e.clone())),
        None => return,
    };
    let at = loc(&master.path);
    let declared_rate = Some((meta.frame_rate.num, meta.frame_rate.den));
    match rule {
        META_DURATION => {
            let tol = tolerance(req, m, declared_rate);
            let diff = (i128::from(meta.duration.ticks) - i128::from(m.duration.0)).abs();
            let evidence = format!("declared {} ticks, measured {} ticks, tolerance {} ticks", meta.duration.ticks, m.duration.0, tol.0);
            push(if diff <= i128::from(tol.0) {
                Finding::new(rule, Status::Pass, "the declared duration matches the master").at(at).evidence(evidence)
            } else {
                Finding::new(rule, Status::Fail, "the declared duration differs from the master").at(at).evidence(evidence)
            });
        }
        META_RESOLUTION => push(match m.size {
            None => Finding::new(rule, Status::Unchecked, "the master has no picture to measure").at(at),
            Some((w_, h_)) if (w_, h_) == (meta.width, meta.height) => {
                Finding::new(rule, Status::Pass, "the declared resolution matches the master").at(at).evidence(format!("{w_}x{h_}"))
            }
            Some((w_, h_)) => Finding::new(rule, Status::Fail, "the declared resolution differs from the master")
                .at(at)
                .evidence(format!("declared {}x{}, measured {w_}x{h_}", meta.width, meta.height)),
        }),
        META_FRAME_RATE => push(match m.frame_rate {
            None => Finding::new(rule, Status::Unchecked, "the master has no picture to measure").at(at),
            Some(r) if same_rate(r, (meta.frame_rate.num, meta.frame_rate.den)) => {
                Finding::new(rule, Status::Pass, "the declared frame rate matches the master").at(at).evidence(format!("{}/{}", r.0, r.1))
            }
            Some(r) => Finding::new(rule, Status::Fail, "the declared frame rate differs from the master")
                .at(at)
                .evidence(format!("declared {}/{}, measured {}/{}", meta.frame_rate.num, meta.frame_rate.den, r.0, r.1)),
        }),
        META_AUDIO => {
            let declared: Vec<u32> = meta.audio.iter().map(|a| a.channels).collect();
            let mut evidence = format!("declared {declared:?}, measured {:?}", m.audio_channels);
            // a declared layout (`"L,R"`) is compared only where the file itself knows its layout
            let layout_wrong =
                meta.audio.iter().zip(&m.audio_speakers).find(|(d, sp)| d.layout.as_deref().is_some_and(|l| !sp.is_empty() && l != sp.join(",")));
            if let Some((d, sp)) = layout_wrong {
                evidence = format!("declared layout {:?}, measured {:?}", d.layout.as_deref().unwrap_or(""), sp.join(","));
            }
            push(if declared == m.audio_channels && layout_wrong.is_none() {
                Finding::new(rule, Status::Pass, "the declared audio streams match the master").at(at).evidence(evidence)
            } else {
                Finding::new(rule, Status::Fail, "the declared audio streams differ from the master").at(at).evidence(evidence)
            });
        }
        SUB_DURATION => subtitles(rule, req, w, meta, &path, Some(m), control, push),
        other => push(Finding::new(other, Status::Unchecked, "rule is not implemented by this validator")),
    }
}

#[allow(clippy::too_many_arguments)]
fn subtitles(
    rule: &str,
    req: &ValidationRequest,
    w: &Walk,
    meta: &PkgMeta,
    meta_path: &str,
    measured: Option<&Measured>,
    control: &ValidationControl,
    push: &mut dyn FnMut(Finding),
) {
    if meta.subtitles.is_empty() {
        return push(Finding::new(rule, Status::NotApplicable, "the package declares no subtitles").at(loc(meta_path)));
    }
    if rule == SUB_LANGUAGE {
        let mut seen: Vec<(String, String)> = Vec::new();
        for s in &meta.subtitles {
            let key = (s.language.to_ascii_lowercase(), s.format.clone().unwrap_or_default().to_ascii_lowercase());
            let f = if !language_ok(&s.language) {
                Finding::new(rule, Status::Fail, "the language code is not a valid BCP 47 tag").at(loc(&s.file)).evidence(s.language.clone())
            } else if seen.contains(&key) {
                Finding::new(rule, Status::Fail, "two subtitles have the same language and format").at(loc(&s.file)).evidence(s.language.clone())
            } else {
                Finding::new(rule, Status::Pass, "valid language code").at(loc(&s.file)).evidence(s.language.clone())
            };
            seen.push(key);
            push(f);
        }
        return;
    }
    for s in &meta.subtitles {
        if control.cancel.load(Ordering::Relaxed) {
            return push(Finding::new(rule, Status::Interrupted, "validation cancelled"));
        }
        let Some(entry) = find(w, &s.file) else {
            push(if rule == SUB_PRESENT {
                Finding::new(rule, Status::Fail, "the declared subtitle file is not in the package").at(loc(meta_path)).evidence(s.file.clone())
            } else {
                Finding::new(rule, Status::Unchecked, "the subtitle file is not in the package, see PKG.SUB.001").at(loc(&s.file))
            });
            continue;
        };
        if rule == SUB_PRESENT {
            push(if entry.size == 0 {
                Finding::new(rule, Status::Fail, "the subtitle file is empty").at(loc(&entry.path))
            } else {
                Finding::new(rule, Status::Pass, "the subtitle file is present").at(loc(&entry.path))
            });
            continue;
        }
        if entry.size == 0 || entry.size > MAX_SUBTITLE_BYTES {
            push(Finding::new(rule, Status::Unchecked, "the subtitle file is empty or too large to read").at(loc(&entry.path)));
            continue;
        }
        let bytes = match std::fs::read(req.root.join(&entry.path)) {
            Ok(b) => b,
            Err(e) => {
                push(Finding::new(rule, Status::Unchecked, "the subtitle file could not be read").at(loc(&entry.path)).evidence(e.to_string()));
                continue;
            }
        };
        let ext = entry.path.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase());
        let Some(format) = cfa4_captions::detect(&bytes, ext.as_deref()) else {
            push(Finding::new(rule, Status::Fail, "the subtitle format is not recognised").at(loc(&entry.path)));
            continue;
        };
        let doc = match cfa4_captions::parse(&bytes, format) {
            Ok(d) => d,
            Err(e) => {
                push(Finding::new(rule, Status::Fail, "the subtitle file cannot be parsed").at(loc(&entry.path)).evidence(e.to_string()));
                continue;
            }
        };
        if rule == SUB_FORMAT {
            let name = format!("{format:?}");
            let f = match &s.format {
                Some(d) if !d.eq_ignore_ascii_case(&name) => Finding::new(rule, Status::Fail, "the subtitle format differs from the declared one")
                    .at(loc(&entry.path))
                    .evidence(format!("declared {d}, found {name}")),
                _ => {
                    Finding::new(rule, Status::Pass, "the subtitle file is readable").at(loc(&entry.path)).evidence(format!("{name}, {} cues", doc.cues.len()))
                }
            };
            push(f);
            continue;
        }
        // SUB_DURATION
        let Some(m) = measured else { continue };
        let end = doc.cues.iter().map(|c| c.end.0).max().unwrap_or(0);
        let tol = tolerance(req, m, Some((meta.frame_rate.num, meta.frame_rate.den)));
        let over = i128::from(end) - i128::from(m.duration.0);
        let evidence = format!("last cue ends at {end} ticks, master is {} ticks, tolerance {} ticks", m.duration.0, tol.0);
        push(if over <= i128::from(tol.0) {
            Finding::new(rule, Status::Pass, "the subtitle ends within the master").at(loc(&entry.path)).evidence(evidence)
        } else {
            Finding::new(rule, Status::Fail, "the subtitle runs past the end of the master").at(loc(&entry.path)).evidence(evidence)
        });
    }
}
