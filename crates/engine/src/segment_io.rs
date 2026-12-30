//! Markers in and out of the Source clip (CFA4-LOSSLESS-MEDIA-TOOLS-001 1.1, K6): the pair of
//! `markers.exportCsv`, and CMX 3600 EDL events as segments.
//!
//! - `markers.importCsv {"path", "item"?}` reads a CSV written by `markers.exportCsv` and adds its
//!   rows as markers of the item's media (range markers are the segments), in one undo step.
//!   Positions are the exact `Start Ticks` / `Duration Ticks`. A file whose `Frame Rate` is not the
//!   media's is refused, never converted silently.
//! - `markers.importEdl {"path", "item"?, "reel"?}` adds the source in/out of every event as a
//!   segment, against the media's frame rate and timecode origin. An EDL that cannot have been
//!   written at that rate (frame field too large, drop frame at a rate without it) is refused.
//! - `markers.exportEdl {"path", "item"?, "title"?}` writes the item's segments as the events of a
//!   CMX 3600 EDL (source timecode = media time + the media's timecode origin, record side back to
//!   back from 01:00:00:00), so `markers.importEdl` reads them back unchanged.

use cfa4_project::{ItemId, ItemKind, Label, Marker, MarkerId, MarkerKind};
use cfa4_time::{FrameRate, Tick, format_timecode_frames};
use serde_json::{Value, json};

use crate::clip_ops::source_view;
use crate::commands::{CommandSpec, always, bad, marker_kind_p};
use crate::{EngineError, Result, Session};

const MAX_BYTES: usize = 16 * 1024 * 1024;
const MAX_ROWS: usize = 100_000;

fn item_of(s: &Session, p: &Value, cmd: &str) -> Result<ItemId> {
    match p.get("item") {
        None | Some(Value::Null) => s.state.source_item.ok_or_else(|| bad(cmd, "`item` is required when no Source clip is open")),
        Some(_) => crate::commands::item_p(p, "item").ok_or_else(|| bad(cmd, "`item` must be a project item id")),
    }
}

fn path_of<'a>(p: &'a Value, cmd: &str) -> Result<&'a str> {
    p.get("path")
        .and_then(Value::as_str)
        .filter(|v| !v.trim().is_empty() && !v.contains('\0'))
        .ok_or_else(|| bad(cmd, "need a non-empty `path` without NUL characters"))
}

fn read_text(s: &Session, path: &str, cmd: &str) -> Result<String> {
    let bytes = s.services.read_file(path).map_err(|e| EngineError::Other(format!("{path}: {e}")))?;
    if bytes.len() > MAX_BYTES {
        return Err(bad(cmd, "the file exceeds the 16 MiB limit"));
    }
    let text = String::from_utf8(bytes).map_err(|_| bad(cmd, "the file is not UTF-8 text"))?;
    Ok(text.strip_prefix('\u{feff}').map(str::to_string).unwrap_or(text))
}

/// The media (not subclip) item the markers belong to, its frame rate, its length and timecode origin.
fn media_of(s: &Session, item: ItemId, cmd: &str) -> Result<(ItemId, FrameRate, Tick, i64)> {
    let view = source_view(s, item).ok_or_else(|| bad(cmd, format!("no media item {}", item.0)))?;
    let origin = match s.project.item(view.media).map(|i| &i.kind) {
        Some(ItemKind::Media(m)) => m.info.start_timecode.unwrap_or(0),
        _ => return Err(bad(cmd, format!("item {} is not a media item", view.media.0))),
    };
    Ok((view.media, view.rate, view.end, origin))
}

/// RFC 4180 records: quoted fields may hold commas, quotes (doubled) and line breaks.
pub(crate) fn parse_csv(text: &str, cmd: &str) -> Result<Vec<Vec<String>>> {
    let mut rows = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    let mut any = false;
    while let Some(c) = chars.next() {
        any = true;
        if quoted {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    quoted = false;
                }
            } else {
                field.push(c);
            }
            continue;
        }
        match c {
            '"' if field.is_empty() => quoted = true,
            ',' => row.push(std::mem::take(&mut field)),
            '\r' => {}
            '\n' => {
                row.push(std::mem::take(&mut field));
                if !(row.len() == 1 && row[0].is_empty()) {
                    rows.push(std::mem::take(&mut row));
                } else {
                    row.clear();
                }
                if rows.len() > MAX_ROWS + 1 {
                    return Err(bad(cmd, format!("more than {MAX_ROWS} rows")));
                }
            }
            _ => field.push(c),
        }
    }
    if quoted {
        return Err(bad(cmd, "a quoted field is not closed"));
    }
    if any && (!field.is_empty() || !row.is_empty()) {
        row.push(field);
        rows.push(row);
    }
    Ok(rows)
}

/// Undo the apostrophe `markers.exportCsv` puts before text that could be read as a formula.
fn unescape(field: &str) -> String {
    match field.strip_prefix('\'') {
        Some(rest) if rest.trim_start().starts_with(['=', '+', '-', '@']) => rest.to_string(),
        _ => field.to_string(),
    }
}

fn label_of(s: &Session, name: &str) -> Option<Label> {
    Label::from_name(name).or_else(|| {
        Label::ALL
            .iter()
            .copied()
            .find(|l| s.prefs.labels.colors.get(&crate::settings::label_id(*l)).is_some_and(|c| c.name.trim().eq_ignore_ascii_case(name.trim())))
    })
}

fn add_markers(s: &mut Session, media: ItemId, planned: Vec<(Tick, Tick, String, String, MarkerKind, Label)>, label: &str, cmd: &str) -> Result<Value> {
    let ids = s.edit(label, |pr, _| {
        if pr.next_id.checked_add(planned.len() as u64).is_none() {
            return Err(bad(cmd, "project ids are exhausted"));
        }
        let ids: Vec<u64> = planned.iter().map(|_| pr.alloc_id()).collect();
        let m = pr.item_mut(media).and_then(|i| i.as_media_mut()).ok_or_else(|| bad(cmd, format!("no media item {}", media.0)))?;
        let mut added = Vec::new();
        for ((start, duration, name, comment, kind, color), id) in planned.iter().zip(ids) {
            if m.markers.iter().any(|x| x.start == *start && x.duration == *duration && x.name == *name) {
                continue;
            }
            m.markers.push(Marker {
                shot_ref: None,
                id: MarkerId(id),
                start: *start,
                duration: *duration,
                name: name.clone(),
                comment: comment.clone(),
                kind: *kind,
                color: *color,
            });
            added.push(id);
        }
        m.markers.sort_by_key(|x| (x.start, x.id.0));
        Ok(added)
    })?;
    Ok(json!({"item": media.0, "markers": ids, "skipped": planned.len() - ids.len()}))
}

fn import_csv(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "markers.importCsv";
    let path = path_of(p, cmd)?;
    let item = item_of(s, p, cmd)?;
    let (media, rate, end, _) = media_of(s, item, cmd)?;
    let text = read_text(s, path, cmd)?;
    let rows = parse_csv(&text, cmd)?;
    let (head, body) = rows.split_first().ok_or_else(|| bad(cmd, "the file is empty"))?;
    let col = |name: &str| head.iter().position(|h| h.trim().eq_ignore_ascii_case(name));
    let need = |name: &str| col(name).ok_or_else(|| bad(cmd, format!("the file has no `{name}` column: it is not a `markers.exportCsv` file")));
    let (c_start, c_dur, c_rate) = (need("Start Ticks")?, need("Duration Ticks")?, need("Frame Rate")?);
    let (c_name, c_comment, c_kind, c_color) = (col("Name"), col("Comment"), col("Kind"), col("Color"));
    let mut planned = Vec::with_capacity(body.len());
    let mut recolored = 0usize;
    for (i, r) in body.iter().enumerate() {
        let n = i + 2;
        let get = |c: usize| r.get(c).map(String::as_str).unwrap_or("");
        let file_rate = get(c_rate).trim();
        let ours = format!("{}/{}", rate.num, rate.den);
        if file_rate != ours {
            return Err(bad(
                cmd,
                format!("row {n}: the markers were written at {file_rate} fps, the media runs at {ours}: they are not converted; nothing was imported"),
            ));
        }
        let num = |c: usize, what: &str| get(c).trim().parse::<i64>().map_err(|_| bad(cmd, format!("row {n}: `{what}` is not a whole number")));
        let (start, dur) = (num(c_start, "Start Ticks")?, num(c_dur, "Duration Ticks")?);
        if start < 0 || dur < 0 || start.checked_add(dur).is_none_or(|e| e > end.0) {
            return Err(bad(cmd, format!("row {n}: the marker lies outside the media (0 … {} ticks)", end.0)));
        }
        let text = |c: Option<usize>| c.map(|c| unescape(get(c)).chars().take(1000).collect::<String>()).unwrap_or_default();
        let kind = match c_kind.map(get).filter(|k| !k.trim().is_empty()) {
            None => MarkerKind::Comment,
            Some(k) => marker_kind_p(&json!({"kind": k.trim()}), cmd)?.unwrap_or_default(),
        };
        let color_name = unescape(c_color.map(get).unwrap_or(""));
        let color = if color_name.trim().is_empty() {
            Label::Green
        } else {
            label_of(s, &color_name).unwrap_or_else(|| {
                recolored += 1;
                Label::Green
            })
        };
        planned.push((Tick(start), Tick(dur), text(c_name), text(c_comment), kind, color));
    }
    if planned.is_empty() {
        return Err(bad(cmd, "the file has no marker rows"));
    }
    let mut r = add_markers(s, media, planned, "Import Markers", cmd)?;
    r["recolored"] = json!(recolored);
    Ok(r)
}

fn import_edl(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "markers.importEdl";
    let path = path_of(p, cmd)?;
    let item = item_of(s, p, cmd)?;
    let (media, rate, end, origin) = media_of(s, item, cmd)?;
    let text = read_text(s, path, cmd)?;
    let reel = p.get("reel").and_then(Value::as_str).map(str::to_string);
    let ranges = cfa4_interchange::edl_source_ranges(&text, rate).map_err(|e| bad(cmd, e))?;
    let mut planned = Vec::new();
    for r in ranges.iter().filter(|r| reel.as_deref().is_none_or(|w| r.reel.eq_ignore_ascii_case(w))) {
        let (a, b) = (r.src_in.saturating_sub(origin), r.src_out.saturating_sub(origin));
        let (ta, tb) = (rate.tick_of(a), rate.tick_of(b));
        if a < 0 || b <= a || tb > end {
            return Err(bad(cmd, format!("event {}: the source range lies outside the media (timecode origin {origin} frames)", r.event)));
        }
        let name = r.clip.clone().unwrap_or_else(|| format!("{} {}", r.reel, r.event));
        planned.push((ta, tb - ta, name, String::new(), MarkerKind::Comment, Label::Green));
        if planned.len() > MAX_ROWS {
            return Err(bad(cmd, format!("more than {MAX_ROWS} events")));
        }
    }
    if planned.is_empty() {
        return Err(bad(cmd, "the EDL has no event for this media"));
    }
    add_markers(s, media, planned, "Import EDL as Segments", cmd)
}

fn export_edl(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "markers.exportEdl";
    let path = path_of(p, cmd)?;
    let item = item_of(s, p, cmd)?;
    let (media, rate, _, origin) = media_of(s, item, cmd)?;
    let view = source_view(s, media).ok_or_else(|| bad(cmd, format!("no media item {}", media.0)))?;
    let mut segs: Vec<&Marker> = view.markers.iter().filter(|m| m.duration.0 > 0).collect();
    if segs.is_empty() {
        return Err(bad(cmd, format!("item {} has no segments (range markers)", item.0)));
    }
    segs.sort_by_key(|m| (m.start, m.id.0));
    let name = s.project.item(media).map(|i| i.name.clone()).unwrap_or_default();
    let title = p.get("title").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| name.clone());
    let df = rate.supports_drop_frame();
    let reel: String = {
        let r: String = name.chars().filter(|c| c.is_ascii_alphanumeric()).take(8).collect::<String>().to_ascii_uppercase();
        if r.is_empty() { "AX".into() } else { r }
    };
    let tc = |f: i64| format_timecode_frames(f, rate, df);
    let clean = |t: &str| t.replace(['\r', '\n'], " ");
    let mut out = format!("TITLE: {}\r\nFCM: {}\r\n\r\n", clean(&title), if df { "DROP FRAME" } else { "NON-DROP FRAME" });
    let mut rec = 3600 * rate.timecode_base();
    for (i, m) in segs.iter().enumerate() {
        let a = rate.frame_at(m.start).checked_add(origin).ok_or_else(|| bad(cmd, "timecode overflows"))?;
        let len = (rate.frame_at(m.start + m.duration) - rate.frame_at(m.start)).max(1);
        let b = a.checked_add(len).ok_or_else(|| bad(cmd, "timecode overflows"))?;
        out.push_str(&format!("{:03}  {:<8} V     C        {} {} {} {}\r\n", i + 1, reel, tc(a), tc(b), tc(rec), tc(rec + len)));
        let label = if m.name.trim().is_empty() { name.as_str() } else { m.name.as_str() };
        out.push_str(&format!("* FROM CLIP NAME: {}\r\n\r\n", clean(label)));
        rec += len;
    }
    s.services.write_file(path, out.as_bytes()).map_err(|e| EngineError::Other(format!("{path}: {e}")))?;
    Ok(json!({"path": path, "item": media.0, "events": segs.len(), "bytes": out.len()}))
}

pub(crate) fn commands() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            id: "markers.importCsv",
            label: "Import Markers from CSV…",
            menu: &["Markers"],
            shortcut: None,
            params: r#"{"path":str,"item"?:id} (a `markers.exportCsv` file → markers of the item's media, one undo step; refused when its frame rate is not the media's) → {item, markers:[id], skipped, recolored}"#,
            enabled: always,
            run: import_csv,
            journal: true,
            named: crate::commands::NamedKeys::NONE,
        },
        CommandSpec {
            id: "markers.importEdl",
            label: "Import EDL as Segments…",
            menu: &["Markers"],
            shortcut: None,
            params: r#"{"path":str,"item"?:id,"reel"?:str} (CMX 3600 events → range markers of the item's media against its frame rate and timecode origin, one undo step) → {item, markers:[id], skipped}"#,
            enabled: always,
            run: import_edl,
            journal: true,
            named: crate::commands::NamedKeys::NONE,
        },
        CommandSpec {
            id: "markers.exportEdl",
            label: "Export Segments as EDL…",
            menu: &["Markers"],
            shortcut: None,
            params: r#"{"path":str,"item"?:id,"title"?:str} (the item's segments as CMX 3600 events) → {path, item, events, bytes}"#,
            enabled: always,
            run: export_edl,
            journal: false,
            named: crate::commands::NamedKeys::NONE,
        },
    ]
}
