//! Credits sequences from a spreadsheet (`graphics.credits.*`), on [`cfa4_credits`].
//!
//! - `graphics.credits.import` reads a credits spreadsheet (CSV / TSV / `.xlsx` / `.ods` file, or
//!   inline CSV text),
//!   lays it out with the real text engine and places one graphic clip per page from the
//!   playhead (or `time`), one after another with the page gaps, as one undo step. Scroll pages
//!   roll (Roll, start and end off screen); card pages fade in and out. Every page stays an
//!   ordinary, editable graphic. Pictures (`{{Pic logo.png}}`) are their own clips above the
//!   page that move with its roll or fade with its card; the page keeps a transparent
//!   placeholder layer for each so its size and roll include them.
//! - `graphics.credits.preview` does the same without changing the project and reports pages,
//!   durations and warnings.
//! - `graphics.credits.select` selects placed credits as one object: every page with its
//!   backgrounds and pictures.
//! - `graphics.credits.validate` checks credits (names, fonts and missing letters, title-safe
//!   area, contrast, text size, scroll speed, card length, pictures); the preview reports the
//!   same `issues`.
//! - **Fit to music.** `graphics.credits.music` analyses a music clip (length, where the sound
//!   ends, beats) and offers lengths without changing anything; `graphics.credits.fit` fits
//!   placed credits to a length (cards keep theirs, rolls stretch their gaps), optionally with
//!   cards on the beat and the credits moved to where the music starts; the setting stays in the
//!   credits document, so refreshing keeps it.
//! - `graphics.credits.styles` lists the style names and returns a starter styling (JSON).
//! - **Linked credits.** Every placed page remembers its credits document (`.cfa4credits`:
//!   source, worksheet, styling, the accepted table) and a fingerprint of each layer it made.
//!   `graphics.credits.save` writes the document to a file (portable: the table is embedded);
//!   `graphics.credits.import` also opens such a file. `graphics.credits.diff` compares the
//!   spreadsheet as it is now with the accepted table, row by row, and lists layers edited by
//!   hand; `graphics.credits.refresh` applies the accepted changes, keeps the hand edits whose
//!   block is unchanged, and replaces the pages in place, as one undo step.

use cfa4_credits::doc::{CreditsDoc, ManualEdit, SourceRef};
use cfa4_credits::layout::{Frame, Measure};
use cfa4_credits::{Laid, Styling};
use cfa4_geom::Vec2;
use cfa4_project::graphic::eval_layer;
use cfa4_project::{ClipId, CreditsLink, EffectInstance, Interpolation, ItemId, Keyframe, LayerStamp, Param, ParamValue};
use cfa4_render::graphic_clip::layer_local_bounds;
use cfa4_time::Tick;
use serde_json::{Value, json};

use crate::commands::{CommandSpec, always, bad, has_seq, str_p, u64_p};
use crate::graphics::place_video_clip;
use crate::{EngineError, Result, Session};

/// Largest spreadsheet or styling file read from disk.
const MAX_FILE: u64 = 16 << 20;

/// Measures text layers with the text engine the renderer uses.
struct EngineMeasure {
    canvas: (u32, u32),
    /// Graphics templates the title, chapter and lower-third pages name, found beforehand.
    templates: Vec<(String, cfa4_project::gtemplate::GraphicsTemplate)>,
    /// Folder that relative picture names are read from.
    base: Option<std::path::PathBuf>,
    /// Picture sizes already looked up.
    sizes: std::cell::RefCell<Vec<(std::path::PathBuf, Option<(f64, f64)>)>>,
}

/// Fonts as the text engine finds them.
struct EngineFonts;

impl cfa4_credits::validate::FontInfo for EngineFonts {
    fn check(&self, family: &str, style: &str, text: &str) -> cfa4_credits::validate::FontCheck {
        let r = cfa4_text::resolve(family, style);
        let face = cfa4_text::fonts::face(r.face);
        let mut uncovered: Vec<char> = Vec::new();
        for c in text.chars().filter(|c| !c.is_whitespace() && !c.is_control()) {
            if !uncovered.contains(&c) && uncovered.len() < 32 && !face.has_char(c) {
                uncovered.push(c);
            }
        }
        cfa4_credits::validate::FontCheck { missing: r.missing, uncovered }
    }
}

/// Largest picture file read for credits.
const MAX_PICTURE: u64 = 256 << 20;

/// The file a picture tag names: absolute, or relative to `base`.
pub(crate) fn picture_path(base: Option<&std::path::Path>, file: &str) -> Option<std::path::PathBuf> {
    let f = std::path::Path::new(file.trim());
    let p = if f.is_absolute() { f.to_path_buf() } else { base?.join(f) };
    if p.is_file() {
        return Some(p);
    }
    // Cinecred lets a sheet leave the extension out
    if p.extension().is_none() {
        for ext in ["png", "jpg", "jpeg", "svg", "webp", "tif", "tiff", "gif", "mp4", "mov", "mkv", "webm"] {
            let c = p.with_extension(ext);
            if c.is_file() {
                return Some(c);
            }
        }
    }
    None
}

impl Measure for EngineMeasure {
    fn bounds(&self, layer: &EffectInstance) -> Option<[f64; 4]> {
        let spec = eval_layer(layer, Tick::ZERO, self.canvas)?;
        let b = layer_local_bounds(&spec);
        Some(b.map(f64::from))
    }

    fn file_exists(&self, file: &str) -> bool {
        picture_path(self.base.as_deref(), file).is_some()
    }

    fn template(&self, key: &str) -> Option<cfa4_project::gtemplate::GraphicsTemplate> {
        self.templates.iter().find(|(k, _)| k == key.trim()).map(|(_, t)| t.clone()).or_else(|| cfa4_credits::scene::builtin_template(key))
    }

    fn picture_size(&self, file: &str) -> Option<(f64, f64)> {
        let path = picture_path(self.base.as_deref(), file)?;
        let mut cache = self.sizes.borrow_mut();
        if let Some((_, sz)) = cache.iter().find(|(p, _)| *p == path) {
            return *sz;
        }
        // decoded with the same still decoder the import uses, so what is measured can be placed
        let sz = std::fs::metadata(&path)
            .ok()
            .filter(|m| m.len() <= MAX_PICTURE)
            .and_then(|_| std::fs::read(&path).ok())
            .and_then(|b| cfa4_media::still::decode_raster(file, &b).ok())
            .filter(|r| r.width > 0 && r.height > 0)
            .map(|r| (f64::from(r.width), f64::from(r.height)))
            .or_else(|| video_size(&path));
        cache.push((path, sz));
        sz
    }
}

/// Extensions read as video in the credits (`{{Video …}}`).
const VIDEO_EXT: [&str; 10] = ["mp4", "mov", "m4v", "mkv", "webm", "mxf", "avi", "mpg", "mpeg", "ts"];

/// A video's frame size: read from the file when it is small enough to open here, else (a long
/// video) assumed 16:9.
fn video_size(path: &std::path::Path) -> Option<(f64, f64)> {
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if !VIDEO_EXT.contains(&ext.as_str()) {
        return None;
    }
    let len = std::fs::metadata(path).ok()?.len();
    if len > MAX_PICTURE {
        return Some((1920.0, 1080.0));
    }
    let src = cfa4_media::open_path(path, &cfa4_codecs::openers()).ok()?;
    let v = src.info().video.as_ref()?;
    (v.width > 0 && v.height > 0).then(|| (f64::from(v.width), f64::from(v.height)))
}

fn read_file(cmd: &str, path: &str) -> Result<Vec<u8>> {
    read_file_max(cmd, path, MAX_FILE)
}

fn read_file_max(cmd: &str, path: &str, max: u64) -> Result<Vec<u8>> {
    let meta = std::fs::metadata(path).map_err(|e| bad(cmd, format!("{path}: {e}")))?;
    if meta.len() > max {
        return Err(bad(cmd, format!("{path} is larger than {} MiB", max >> 20)));
    }
    std::fs::read(path).map_err(|e| bad(cmd, format!("{path}: {e}")))
}

/// The largest file a credits command reads: a spreadsheet, or a credits document (which may be
/// larger, up to the document limit).
fn max_read() -> u64 {
    MAX_FILE.max(cfa4_credits::doc::MAX_DOC_BYTES as u64)
}

fn styling_p(cmd: &str, p: &Value) -> Result<Styling> {
    match p.get("styling") {
        None | Some(Value::Null) => Ok(Styling::default()),
        Some(Value::Object(_)) => serde_json::from_value(p.get("styling").cloned().unwrap_or(Value::Null)).map_err(|e| bad(cmd, format!("styling: {e}"))),
        Some(Value::String(s)) => {
            let text = if s.trim_start().starts_with('{') { s.clone() } else { String::from_utf8_lossy(&read_file(cmd, s)?).into_owned() };
            Styling::from_json(&text).map_err(|e| bad(cmd, e.to_string()))
        }
        Some(_) => Err(bad(cmd, "`styling` is an object, JSON text or the path of a .json file")),
    }
}

/// Information about the worksheets of the file that was read.
type SheetInfo = cfa4_credits::office::Sheet;

/// The credits document a command names: a `.cfa4credits` file, a spreadsheet (`path`, read
/// now) or inline CSV text (`csv`). `styling` and `pictureDir` override the document's.
/// Returns the document, the worksheet information and the folder pictures are read from.
pub(crate) fn doc_p(s: &Session, cmd: &str, p: &Value) -> Result<(CreditsDoc, SheetInfo, Option<std::path::PathBuf>)> {
    // `styling` wins over `template`; a template brings its styling (and its fitting, below)
    let template = match str_p(p, "template") {
        Some(id) if p.get("styling").is_none_or(Value::is_null) => Some(find_template(s, cmd, id)?),
        _ => None,
    };
    if let Some(t) = &template {
        install_carried_graphics(s, t);
    }
    let styling = if p.get("styling").is_some_and(|v| !v.is_null()) { Some(styling_p(cmd, p)?) } else { template.as_ref().map(|t| t.styling.clone()) };
    let (mut doc, info, file_dir) = match (str_p(p, "csv"), str_p(p, "path")) {
        (Some(text), _) => {
            let mut info = cfa4_credits::read_rows(text.as_bytes(), None).map_err(|e| bad(cmd, e.to_string()))?;
            let table = std::mem::take(&mut info.rows);
            (CreditsDoc { table, ..Default::default() }, info, None)
        }
        (None, Some(path)) if cinecred_dir(path).is_some() => {
            let dir = cinecred_dir(path).ok_or_else(|| bad(cmd, "not a Cinecred project"))?;
            cinecred_doc(cmd, &dir, str_p(p, "credits"), str_p(p, "sheet"))?
        }
        (None, Some(path)) => {
            if path.to_lowercase().ends_with(".numbers") {
                return Err(bad(cmd, "Apple Numbers files are not read; export the sheet as .xlsx or CSV"));
            }
            let bytes = read_file_max(cmd, path, max_read())?;
            let dir = std::path::Path::new(path).parent().map(std::path::Path::to_path_buf);
            if cfa4_credits::doc::is_doc(&bytes) {
                let mut d = CreditsDoc::from_bytes(&bytes).map_err(|e| bad(cmd, e.to_string()))?;
                // pictures are next to the document unless it says otherwise: remember that
                // folder, so a refresh (which starts from the spreadsheet) still finds them
                if d.picture_dir.is_none()
                    && let Some(dir) = &dir
                {
                    let abs = std::fs::canonicalize(dir).unwrap_or_else(|_| dir.clone());
                    d.picture_dir = Some(abs.to_string_lossy().into_owned());
                }
                (d, SheetInfo::default(), dir)
            } else if bytes.len() as u64 > MAX_FILE {
                return Err(bad(cmd, format!("{path} is larger than {} MiB", MAX_FILE >> 20)));
            } else {
                let mut info = cfa4_credits::read_rows(&bytes, str_p(p, "sheet")).map_err(|e| bad(cmd, e.to_string()))?;
                let table = std::mem::take(&mut info.rows);
                let abs = std::fs::canonicalize(path).map(|x| x.to_string_lossy().into_owned()).unwrap_or_else(|_| path.to_string());
                let name = std::path::Path::new(path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let sheet = (!info.chosen.is_empty()).then(|| info.chosen.clone());
                (CreditsDoc { table, source: Some(SourceRef { path: abs, name, sheet }), ..Default::default() }, info, dir)
            }
        }
        (None, None) => return Err(bad(cmd, "need `path` (.csv, .tsv, .xlsx, .ods or .cfa4credits) or `csv` (the table as text)")),
    };
    if let Some(st) = styling {
        doc.styling = st;
    }
    if let Some(d) = str_p(p, "pictureDir") {
        doc.picture_dir = Some(d.to_string());
    }
    if let Some(f) = template.and_then(|t| t.fit).filter(|_| doc.fit.is_none()) {
        doc.fit = Some(f);
    }
    match p.get("fit") {
        None => {}
        Some(Value::Null) => doc.fit = None,
        Some(v) => {
            let f: cfa4_credits::fit::Fit = serde_json::from_value(v.clone()).map_err(|e| bad(cmd, format!("fit: {e}")))?;
            doc.fit = (f.total > 0).then_some(f);
        }
    }
    let base = doc.picture_dir.as_ref().map(std::path::PathBuf::from).or(file_dir);
    Ok((doc, info, base))
}

/// The folder of a Cinecred project `path` names: the folder itself (holding `Styling.toml`) or
/// its `Styling.toml`.
fn cinecred_dir(path: &str) -> Option<std::path::PathBuf> {
    let p = std::path::Path::new(path);
    if p.is_dir() && p.join(cfa4_credits::cinecred::STYLING_FILE).is_file() {
        return Some(p.to_path_buf());
    }
    let is_styling = p.file_name().is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(cfa4_credits::cinecred::STYLING_FILE));
    // a bare `Styling.toml` is in the current folder
    if is_styling && p.is_file() { p.parent().map(|d| if d.as_os_str().is_empty() { std::path::PathBuf::from(".") } else { d.to_path_buf() }) } else { None }
}

/// A Cinecred project as a credits document: its `Styling.toml` as CFA4 styles and its credits
/// spreadsheet (`credits`: a file name in the folder; else the one called "credits…", else the
/// first). Pictures are found in the project folder.
fn cinecred_doc(cmd: &str, dir: &std::path::Path, credits: Option<&str>, sheet: Option<&str>) -> Result<(CreditsDoc, SheetInfo, Option<std::path::PathBuf>)> {
    let styling_path = dir.join(cfa4_credits::cinecred::STYLING_FILE);
    let text = String::from_utf8_lossy(&read_file_max(cmd, &styling_path.to_string_lossy(), cfa4_credits::cinecred::MAX_STYLING_BYTES as u64)?).into_owned();
    let imported = cfa4_credits::cinecred::read_styling(&text).map_err(|e| bad(cmd, e.to_string()))?;
    let mut sheets: Vec<String> = std::fs::read_dir(dir)
        .map_err(|e| bad(cmd, format!("{}: {e}", dir.display())))?
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_file())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| {
            let l = n.to_lowercase();
            !l.starts_with('.') && [".csv", ".tsv", ".ods", ".xlsx"].iter().any(|x| l.ends_with(x))
        })
        .take(1_000)
        .collect();
    sheets.sort();
    let chosen = match credits {
        Some(c) => sheets
            .iter()
            .find(|n| n.eq_ignore_ascii_case(c))
            .cloned()
            .ok_or_else(|| bad(cmd, format!("there is no credits spreadsheet `{c}` in the Cinecred project")))?,
        None => sheets
            .iter()
            .find(|n| n.to_lowercase().starts_with("credits"))
            .or(sheets.first())
            .cloned()
            .ok_or_else(|| bad(cmd, "the Cinecred project has no credits spreadsheet (.csv, .ods or .xlsx)"))?,
    };
    let path = dir.join(&chosen);
    let bytes = read_file(cmd, &path.to_string_lossy())?;
    let mut info = cfa4_credits::read_rows(&bytes, sheet).map_err(|e| bad(cmd, e.to_string()))?;
    let table = std::mem::take(&mut info.rows);
    let abs_dir = std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
    let abs = abs_dir.join(&chosen);
    let sheet_name = (!info.chosen.is_empty()).then(|| info.chosen.clone());
    info.notes = imported.notes.clone();
    if sheets.len() > 1 {
        info.notes.insert(0, format!("the Cinecred project has {} credits spreadsheets; `{chosen}` is used (choose another with `credits`)", sheets.len()));
    }
    let doc = CreditsDoc {
        table,
        styling: imported.styling,
        source: Some(SourceRef { path: abs.to_string_lossy().into_owned(), name: chosen, sheet: sheet_name }),
        picture_dir: Some(abs_dir.to_string_lossy().into_owned()),
        pixel_scale: imported.scale,
        ..Default::default()
    };
    Ok((doc, info, Some(abs_dir)))
}

/// Notes about reading the credits (before the layout's warnings), as warnings.
fn notes_json(info: &SheetInfo, l: &Laid) -> Value {
    let mut v: Vec<Value> = info.notes.iter().map(|n| json!({"row": 0, "message": n})).collect();
    if let Value::Array(w) = warnings_json(l) {
        v.extend(w);
    }
    Value::Array(v)
}

/// Text measure for `doc` on a `canvas`: the graphics templates its title, chapter and
/// lower-third pages name are looked up (installed ones by id or name, `.fcgt` files next to
/// the spreadsheet or by path) once, before the layout.
fn engine_measure(s: &Session, doc: &CreditsDoc, canvas: (u32, u32), base: Option<std::path::PathBuf>) -> EngineMeasure {
    let mut templates = Vec::new();
    for ps in &doc.styling.page_styles {
        let key = ps.template.trim();
        if !ps.behaviour.uses_template() || key.is_empty() || templates.iter().any(|(k, _): &(String, _)| k == key) {
            continue;
        }
        let local = key.to_ascii_lowercase().ends_with(".fcgt").then(|| picture_path(base.as_deref(), key)).flatten();
        let found = match local {
            Some(path) => crate::graphic_templates::find_template(s, &path.to_string_lossy()),
            None => crate::graphic_templates::find_template(s, key),
        };
        if let Ok(e) = found {
            templates.push((key.to_string(), e.template));
        }
    }
    EngineMeasure { canvas, templates, base, sizes: Default::default() }
}

/// Lay out a credits document for the active sequence.
pub(crate) fn lay_doc(s: &Session, cmd: &str, doc: &CreditsDoc, base: Option<std::path::PathBuf>) -> Result<Laid> {
    lay_doc_report(s, cmd, doc, base).map(|(l, _)| l)
}

/// [`lay_doc`], with the fitting report when the document is fitted to a length.
fn lay_doc_report(s: &Session, cmd: &str, doc: &CreditsDoc, base: Option<std::path::PathBuf>) -> Result<(Laid, Option<cfa4_credits::fit::FitReport>)> {
    let credits = doc.credits().map_err(|e| bad(cmd, e.to_string()))?;
    let q = s.active_sequence().ok_or(EngineError::NoSequence)?;
    let frame = Frame { width: q.settings.width, height: q.settings.height, rate: q.settings.frame_rate };
    let measure = engine_measure(s, doc, (frame.width, frame.height), base);
    match doc.fit.as_ref().filter(|f| f.total > 0) {
        Some(fit) => {
            let (_, l, r) = cfa4_credits::fit::fit_layout(&credits, &doc.styling, frame, &measure, fit).map_err(|e| bad(cmd, e.to_string()))?;
            Ok((l, Some(r)))
        }
        None => cfa4_credits::layout(&credits, &doc.styling, frame, &measure).map(|l| (l, None)).map_err(|e| bad(cmd, e.to_string())),
    }
}

/// The checks on laid-out credits (`cfa4_credits::validate`), as JSON.
fn issues_json(s: &Session, cmd: &str, doc: &CreditsDoc, base: Option<std::path::PathBuf>, laid: &Laid) -> Result<Value> {
    let credits = doc.credits().map_err(|e| bad(cmd, e.to_string()))?;
    let q = s.active_sequence().ok_or(EngineError::NoSequence)?;
    let frame = Frame { width: q.settings.width, height: q.settings.height, rate: q.settings.frame_rate };
    let measure = engine_measure(s, doc, (frame.width, frame.height), base);
    let issues = cfa4_credits::validate::validate(&credits, laid, frame, &measure, &EngineFonts);
    Ok(serde_json::to_value(issues).unwrap_or(Value::Array(vec![])))
}

fn warnings_json(l: &Laid) -> Value {
    Value::Array(l.warnings.iter().map(|w| json!({"row": w.row, "message": w.message})).collect())
}

fn spine_point(p: cfa4_credits::sheet::SpinePoint) -> &'static str {
    use cfa4_credits::sheet::SpinePoint as P;
    match p {
        P::Top => "top",
        P::Middle => "middle",
        P::Bottom => "bottom",
    }
}

fn card_anchor(a: cfa4_credits::CardAnchor) -> &'static str {
    match a {
        cfa4_credits::CardAnchor::Middle => "middle",
        cfa4_credits::CardAnchor::Below => "below",
        cfa4_credits::CardAnchor::Above => "above",
    }
}

fn behaviour_name(b: cfa4_credits::Behaviour) -> &'static str {
    match b {
        cfa4_credits::Behaviour::Card => "card",
        cfa4_credits::Behaviour::Scroll => "scroll",
        cfa4_credits::Behaviour::Crawl => "crawl",
        cfa4_credits::Behaviour::Title => "title",
        cfa4_credits::Behaviour::Opening => "opening",
        cfa4_credits::Behaviour::Chapter => "chapter",
        cfa4_credits::Behaviour::LowerThird => "lowerThird",
    }
}

/// A page's background and transition, as JSON for the preview.
fn look_json(pg: &cfa4_credits::PageOut) -> (Value, Value) {
    let bg = pg.background.as_ref().map(|b| serde_json::to_value(b).unwrap_or(Value::Null)).unwrap_or(Value::Null);
    let params: serde_json::Map<String, Value> = pg.transition_params.iter().map(|(k, v)| (k.clone(), crate::commands::param_value_json(v))).collect();
    let tr = pg.transition.as_ref().map(|(id, d)| json!({"effect": id, "duration": d.0, "params": params})).unwrap_or(Value::Null);
    (bg, tr)
}

/// Most body cells of a block the preview lists (the rest are counted).
const PREVIEW_BODY_CELLS: usize = 40;
/// Longest text of a cell in the preview (characters).
const PREVIEW_CELL_CHARS: usize = 200;

fn cell_text(text: &str) -> String {
    let t = cfa4_credits::markup::plain(text);
    if t.chars().count() > PREVIEW_CELL_CHARS { t.chars().take(PREVIEW_CELL_CHARS - 1).chain(['…']).collect() } else { t }
}

/// A page's blocks for the Credits workspace: what each says, its style and rows, and the moment
/// of the page (0–1, as `graphics.credits.thumbnail`'s `at`) that shows it best.
fn blocks_json(page: Option<&cfa4_credits::Page>, out: &cfa4_credits::PageOut, frame_h: f64) -> Value {
    let Some(page) = page else { return Value::Array(vec![]) };
    let travel = frame_h + out.content_height.max(0.0);
    Value::Array(
        page.blocks
            .iter()
            .map(|b| {
                let top = out.block_tops.iter().find(|(r, _)| *r == b.row).map(|x| x.1);
                // a roll shows a block when its top reaches the middle of the frame
                let at = match (out.behaviour, top) {
                    (cfa4_credits::Behaviour::Scroll, Some(t)) if travel > 0.0 => ((frame_h / 2.0 + t) / travel).clamp(0.0, 1.0),
                    _ => 0.5,
                };
                json!({
                    "style": b.style,
                    "head": b.head.as_deref().map(cell_text),
                    "body": b.body.iter().take(PREVIEW_BODY_CELLS).map(|c| cell_text(c)).collect::<Vec<_>>(),
                    "bodyCount": b.body.len(),
                    "tails": b.tails.len(),
                    "voices": b.voices.len(),
                    "pictures": b.pictures.len() + b.portraits.iter().filter(|x| x.is_some()).count(),
                    "row": b.row,
                    "lastRow": b.body_rows.iter().copied().max().unwrap_or(b.row).max(b.row),
                    "spine": b.spine,
                    "parallel": b.parallel,
                    // a hooked spine: onto the spine `back` before, point `from` to `to`, moved by dx, dy
                    "hook": b.hook.map(|h| json!({"back": h.back, "from": spine_point(h.from), "to": spine_point(h.to), "dx": h.dx, "dy": h.dy})),
                    // a card spine's point: y below the frame centre and which part stands there
                    "cardPoint": b.card_point.filter(|_| b.hook.is_none()).map(|c| json!({"y": c.y, "anchor": card_anchor(c.anchor)})),
                    "at": at,
                })
            })
            .collect(),
    )
}

/// The credits a view command shows: what `path` / `csv` name ([`doc_p`]), or placed credits
/// (`clip`: any page of them) as they were accepted.
fn shown_doc_p(s: &Session, cmd: &str, p: &Value) -> Result<(CreditsDoc, SheetInfo, Option<std::path::PathBuf>)> {
    let given = |k: &str| p.get(k).is_some_and(|v| !v.is_null());
    if given("clip") && !given("path") && !given("csv") {
        let doc = group_doc(cmd, &group_p(s, cmd, p)?)?;
        let base = doc_base(&doc);
        return Ok((doc, SheetInfo::default(), base));
    }
    doc_p(s, cmd, p)
}

fn preview(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "graphics.credits.preview";
    let (doc, sheet, base) = shown_doc_p(s, CMD, p)?;
    let l = lay_doc(s, CMD, &doc, base.clone())?;
    let credits = doc.credits().map_err(|e| bad(CMD, e.to_string()))?;
    let frame_h = s.active_sequence().map(|q| f64::from(q.settings.height)).unwrap_or(1080.0);
    let issues = issues_json(s, CMD, &doc, base, &l)?;
    let total: i64 = l.pages.iter().fold(0i64, |a, pg| a.saturating_add(pg.duration.0).saturating_add(pg.gap_after.0));
    Ok(json!({
        "pages": l.pages.iter().enumerate().map(|(i, pg)| json!({
            "name": pg.name,
            "style": credits.pages.get(i).map(|x| x.style.clone()),
            "row": credits.pages.get(i).map(|x| x.row),
            "blocks": blocks_json(credits.pages.get(i), pg, frame_h),
            "behaviour": behaviour_name(pg.behaviour),
            "duration": pg.duration.0,
            "seconds": pg.duration.0 as f64 / cfa4_time::TICKS_PER_SECOND as f64,
            "gapAfter": pg.gap_after.0,
            "layers": pg.layers.len(),
            "contentHeight": pg.content_height,
            "contentWidth": pg.content_width,
            "spinePoints": pg.spine_points.iter().map(|(x, y)| json!([x, y])).collect::<Vec<_>>(),
            "background": look_json(pg).0,
            "transition": look_json(pg).1,
        })).collect::<Vec<_>>(),
        "duration": total.max(0),
        "sheets": sheet.sheets,
        "sheet": sheet.chosen,
        "warnings": notes_json(&sheet, &l),
        "issues": issues,
    }))
}

/// Check credits: the spreadsheet or file a command names, or placed credits (`clip` or the
/// selection, as they were accepted).
fn validate_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "graphics.credits.validate";
    let (doc, base) = if p.get("path").is_some() || p.get("csv").is_some() {
        let (d, _, b) = doc_p(s, CMD, p)?;
        (d, b)
    } else {
        let d = group_doc(CMD, &group_p(s, CMD, p)?)?;
        let b = d
            .picture_dir
            .as_ref()
            .map(std::path::PathBuf::from)
            .or_else(|| d.source.as_ref().and_then(|x| std::path::Path::new(&x.path).parent().map(std::path::Path::to_path_buf)));
        (d, b)
    };
    let l = lay_doc(s, CMD, &doc, base.clone())?;
    let issues = issues_json(s, CMD, &doc, base, &l)?;
    let count = |sev: &str| issues.as_array().map(|a| a.iter().filter(|i| i["severity"] == sev).count()).unwrap_or(0);
    Ok(json!({"errors": count("error"), "warnings": count("warning"), "infos": count("info"), "issues": issues}))
}

/// Layers edited by hand, carried into a refresh: key → the layer as the user left it, and the
/// layer as it was generated (when known), so only what the user changed is carried over.
type Overrides = Vec<(String, EffectInstance, Option<EffectInstance>)>;

/// The newly generated layer `new` with the user's changes to it: every parameter (and the
/// per-character styles, and on/off) the user changed from `base` (the layer as generated before)
/// is taken from `user`; the rest – where the layout put it, above all – stays new. Without
/// `base`, the user's layer as a whole.
fn rebase_edit(new: &EffectInstance, user: &EffectInstance, base: Option<&EffectInstance>) -> EffectInstance {
    let Some(base) = base else { return user.clone() };
    let mut out = new.clone();
    for (k, v) in &user.params {
        if base.params.get(k) != Some(v) {
            out.params.insert(k.clone(), v.clone());
        }
    }
    let runs = |e: &EffectInstance| e.layer.as_ref().map(|l| l.runs.clone()).unwrap_or_default();
    if runs(user) != runs(base) {
        out.layer.get_or_insert_with(Default::default).runs = runs(user);
    }
    if user.enabled != base.enabled {
        out.enabled = user.enabled;
    }
    out
}

/// Place laid-out pages one after another from `t` (each with its background below it and its
/// pictures above it), put the pages' transitions on the cuts, and link the pages to `doc`.
/// `track` is where the lowest clip of each page goes (its background, else the page). Returns
/// the placed pages as JSON and the end time.
fn place_pages(
    s: &mut Session,
    cmd: &str,
    label: &str,
    mut laid: Laid,
    doc: &CreditsDoc,
    base: Option<std::path::PathBuf>,
    start: Tick,
    track: Option<u64>,
    overrides: &Overrides,
) -> Result<(Vec<Value>, Tick)> {
    // F10-C21a: blocks that appear when a word is heard, a cue comes or a marker is reached
    let (start, appear_notes) = match doc.credits() {
        Ok(c) => crate::credits_appear::bind(s, &c, &mut laid, start),
        Err(_) => (start, Vec::new()),
    };
    let rate = s.sequence_rate();
    let (frame_w, frame_h) = s.active_sequence().map(|q| (f64::from(q.settings.width), f64::from(q.settings.height))).unwrap_or((1920.0, 1080.0));
    // without its hand edits: those of placed pages live on the timeline
    let doc_text = CreditsDoc { edits: Vec::new(), ..doc.clone() }.to_compact();
    let mut t = start;
    let mut placed = Vec::new();
    let mut items: Vec<(std::path::PathBuf, ItemId)> = Vec::new();
    let mut group = 0u64;
    // (page clip, background clips (first, last), transition into the next page)
    type Cut = (ClipId, Option<(ClipId, ClipId)>, Option<(String, Tick)>, Vec<(String, cfa4_project::ParamValue)>);
    let mut cuts: Vec<Cut> = Vec::new();
    // every page on one track (so transitions can join them), backgrounds on the one below:
    // the asked track, or the first above everything the credits cover
    let any_bg = laid.pages.iter().any(|p| p.background.is_some());
    let end = laid.pages.iter().fold(start.0, |a, p| a.saturating_add(p.duration.0).saturating_add(p.gap_after.0.max(0)));
    let lowest = match track {
        Some(tr) => tr,
        None => s
            .active_sequence()
            .map(|q| {
                let span = cfa4_time::TimeRange::new(start, Tick(end.saturating_sub(start.0).max(1)));
                q.video_tracks.iter().rposition(|tr| tr.items.iter().any(|i| i.range().overlaps(&span))).map_or(0, |k| k + 1) as u64
            })
            .unwrap_or(0),
    };
    let text_track = lowest + u64::from(any_bg);
    ensure_video_tracks(s, label, text_track as usize + 1)?;
    for (index, pg) in laid.pages.into_iter().enumerate() {
        // a looped video background is several clips one after another
        let bg_clips = match &pg.background {
            Some(b) => place_background(s, &base, &mut items, b, &pg, t, Some(lowest), (frame_w, frame_h))?,
            None => Vec::new(),
        };
        let bg = bg_clips.first().copied();
        let want = Some(text_track);
        let mut pp = json!({"time": t.0});
        if let Some(tr) = want {
            pp["track"] = json!(tr);
        }
        // fingerprints of the layers as generated, then the hand edits put back
        let mut layers = pg.layers.clone();
        let mut stamps = Vec::with_capacity(layers.len());
        let mut kept = 0usize;
        for e in &mut layers {
            let uid = cfa4_project::gtemplate::layer_uid(e);
            let key = pg.keys.iter().find(|(u, _)| *u == uid).map(|(_, k)| k.clone()).unwrap_or_default();
            stamps.push(LayerStamp { key: key.clone(), uid, fingerprint: cfa4_credits::doc::layer_fingerprint(e) });
            if let Some((_, old, base)) = overrides.iter().find(|(k, _, _)| !key.is_empty() && *k == key) {
                let mut o = rebase_edit(e, old, base.as_ref());
                o.layer.get_or_insert_with(Default::default).uid = uid;
                *e = o;
                kept += 1;
            }
        }
        let dur = pg.duration;
        let source =
            move |pr: &mut cfa4_project::Project, (w, h, rate): (u32, u32, cfa4_time::FrameRate)| (crate::graphics::graphic_source(pr, w, h, rate), dur);
        // the asked track if it is free there, else the first free one above
        let clip = match place_video_clip(s, cmd, &pg.name, &pp, label, layers.clone(), source) {
            Ok(c) => c,
            Err(_) if want.is_some() => place_video_clip(s, cmd, &pg.name, &json!({"time": t.0}), label, layers, source)?,
            Err(e) => return Err(e),
        };
        if group == 0 {
            group = clip.0;
        }
        let mut pics = Vec::new();
        for pic in &pg.pictures {
            pics.extend(place_picture(s, &base, &mut items, pic, &pg, t, (frame_w, frame_h))?.into_iter().map(|c| c.0));
        }
        // the background is replaced with the page on a refresh
        let mut owned = pics.clone();
        owned.extend(bg_clips.iter().map(|b| b.0));
        let mut meta = pg.meta.clone();
        meta.credits = Some(Box::new(CreditsLink { group, page: index as u32, doc: doc_text.clone(), pictures: owned, layers: stamps }));
        s.edit_sequence(label, move |q, _, _| {
            let (_, it) = q.find_item_mut(clip).ok_or(cfa4_edit::EditError::NoItem(clip))?;
            it.graphic = Some(Box::new(meta));
            Ok(())
        })?;
        placed.push(json!({
            "clip": clip.0,
            "name": pg.name,
            "start": t.0,
            "duration": dur.0,
            "behaviour": behaviour_name(pg.behaviour),
            "pictures": pics,
            "background": bg.map(|b| b.0),
            "backgroundClips": bg_clips.iter().map(|b| b.0).collect::<Vec<_>>(),
            "keptEdits": kept,
        }));
        cuts.push((clip, bg.zip(bg_clips.last().copied()), pg.transition.clone(), pg.transition_params.clone()));
        t = rate.snap(Tick(t.0.saturating_add(dur.0).saturating_add(pg.gap_after.0).max(0)));
    }
    let mut applied = vec![false; placed.len()];
    for (i, w) in cuts.windows(2).enumerate() {
        let (Some(a), Some(b)) = (w.first(), w.get(1)) else { continue };
        let Some((id, d)) = &a.2 else { continue };
        let done = add_cut_transition(s, label, a.0, b.0, (id, *d), &a.3)?;
        // the backgrounds follow the pages when both have one (from the last clip of a looped
        // video into the first of the next)
        if let (Some((_, x)), Some((y, _))) = (a.1, b.1) {
            add_cut_transition(s, label, x, y, (id, *d), &a.3)?;
        }
        if let Some(f) = applied.get_mut(i) {
            *f = done;
        }
    }
    for (v, done) in placed.iter_mut().zip(applied) {
        v["transition"] = json!(done);
    }
    if let Some(first) = placed.first_mut()
        && !appear_notes.is_empty()
    {
        first["appearWarnings"] = Value::Array(appear_notes.iter().map(|w| json!({"row": w.row, "message": w.message})).collect());
    }
    Ok((placed, t))
}

/// Make sure the active sequence has at least `n` video tracks (at most 99).
fn ensure_video_tracks(s: &mut Session, label: &str, n: usize) -> Result<()> {
    let n = n.min(99);
    if s.active_sequence().is_none_or(|q| q.video_tracks.len() >= n) {
        return Ok(());
    }
    s.edit_sequence(label, move |q, ctx, _| {
        while q.video_tracks.len() < n {
            let k = q.video_tracks.len() + 1;
            q.video_tracks.push(cfa4_project::Track::new(cfa4_project::TrackId(ctx.alloc()), cfa4_project::TrackKind::Video, format!("Video {k}")).into());
        }
        Ok(())
    })?;
    Ok(())
}

/// Video-track index of a clip.
fn clip_track(s: &Session, c: ClipId) -> Option<usize> {
    let q = s.active_sequence()?;
    q.video_tracks.iter().position(|tr| tr.items.iter().any(|it| it.id == c))
}

/// Put transition `id` on the cut between `from` and `to`, centred, when they are adjacent on
/// one track, with the page style's values for its parameters (`params`, already checked).
/// Returns whether it was placed.
fn add_cut_transition(
    s: &mut Session,
    label: &str,
    from: ClipId,
    to: ClipId,
    (id, d): (&str, Tick),
    params: &[(String, cfa4_project::ParamValue)],
) -> Result<bool> {
    let Some(def) = cfa4_project::vtransition::find_transition(id, cfa4_project::EffectKind::VideoTransition) else { return Ok(false) };
    let rate = s.sequence_rate();
    let Some(q) = s.active_sequence() else { return Ok(false) };
    let found = q.video_tracks.iter().find_map(|tr| {
        let a = tr.items.iter().find(|it| it.id == from)?;
        let b = tr.items.iter().find(|it| it.id == to)?;
        (a.end() == b.start).then_some((tr.id, b.start, a.duration.min(b.duration)))
    });
    let Some((track, cut, room)) = found else { return Ok(false) };
    let d = rate.snap(d.min(room)).max(rate.frame_duration());
    let mut effect = def.instance();
    for (k, v) in params {
        if let Some(p) = effect.params.get_mut(k) {
            *p = cfa4_project::Param::new(v.clone());
        }
    }
    let tr = cfa4_project::Transition {
        id: cfa4_project::TransitionId(0),
        effect,
        start: rate.snap(cut - d.mul_ratio(1, 2)),
        duration: d,
        from: Some(from),
        to: Some(to),
        align: Default::default(),
        reverse: false,
        interchange: Default::default(),
    };
    s.edit_sequence(label, move |q, ctx, _| Ok(cfa4_edit::add_transition(q, track, tr, ctx)?))?;
    Ok(true)
}

/// Place a page's background as its own clip at `t`, below the page: a colour or gradient is a
/// full-frame shape in a graphic clip; a picture or video fills or fits the frame. Opacity and
/// blur are the clip's own effects, so they stay editable. A looped video shorter than the page
/// is several clips of it one after another; the clips are returned in order (none: no
/// background).
#[allow(clippy::too_many_arguments)]
fn place_background(
    s: &mut Session,
    base: &Option<std::path::PathBuf>,
    items: &mut Vec<(std::path::PathBuf, ItemId)>,
    bg: &cfa4_credits::Background,
    pg: &cfa4_credits::PageOut,
    t: Tick,
    track: Option<u64>,
    (fw, fh): (f64, f64),
) -> Result<Vec<ClipId>> {
    use cfa4_credits::{BackgroundFit, BackgroundKind as K};
    const CMD: &str = "graphics.credits.import";
    const LABEL: &str = "Import Credits";
    let dur = pg.duration;
    let mut pp = json!({"time": t.0});
    if let Some(tr) = track {
        pp["track"] = json!(tr);
    }
    let s1 = fh / 1080.0;
    let clips = match bg.kind {
        K::None => return Ok(Vec::new()),
        K::Color | K::Gradient => {
            let layer = background_layer(bg, (fw, fh));
            let source =
                move |pr: &mut cfa4_project::Project, (w, h, rate): (u32, u32, cfa4_time::FrameRate)| (crate::graphics::graphic_source(pr, w, h, rate), dur);
            let name = format!("{} – background", pg.name);
            vec![match place_video_clip(s, CMD, &name, &pp, LABEL, vec![layer.clone()], source) {
                Ok(c) => c,
                Err(_) if track.is_some() => place_video_clip(s, CMD, &name, &json!({"time": t.0}), LABEL, vec![layer], source)?,
                Err(e) => return Err(e),
            }]
        }
        K::Image | K::Video => {
            let Some(path) = picture_path(base.as_deref(), &bg.file) else { return Ok(Vec::new()) };
            let item = match items.iter().find(|(p, _)| *p == path) {
                Some((_, i)) => *i,
                None => {
                    let r = s.execute("file.import", json!({"paths": [path.to_string_lossy()]}))?;
                    let Some(i) = r["items"].as_array().and_then(|a| a.first()).and_then(Value::as_u64).map(ItemId) else { return Ok(Vec::new()) };
                    items.push((path.clone(), i));
                    i
                }
            };
            // a video shorter than the page ends early, unless it loops: then it starts again
            // from the beginning (each run its own clip, on frame boundaries) until the page ends
            let media = s.project.item(item).map(|x| x.duration()).filter(|d| d.0 > 0 && bg.kind == K::Video);
            let runs = video_runs(s.sequence_rate(), t, dur, media, bg.repeat);
            let name = std::path::Path::new(&bg.file).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| bg.file.clone());
            let (sw, sh) = s.project.source_size(item).map(|(w, h)| (f64::from(w), f64::from(h))).filter(|(w, h)| *w > 0.0 && *h > 0.0).unwrap_or((fw, fh));
            let k = match bg.fit {
                BackgroundFit::Fill => (fw / sw).max(fh / sh),
                BackgroundFit::Fit => (fw / sw).min(fh / sh),
            };
            let scale = (k * 100.0).clamp(0.0, 10_000.0);
            let mut placed = Vec::with_capacity(runs.len());
            for (at, d) in runs {
                let mut pp = json!({"time": at.0});
                // the later runs go on the track of the first, right after it
                match (placed.first(), track) {
                    (Some(first), _) => {
                        if let Some(tr) = s.active_sequence().and_then(|q| q.video_tracks.iter().position(|tr| tr.items.iter().any(|i| i.id == *first))) {
                            pp["track"] = json!(tr as u64);
                        }
                    }
                    (None, Some(tr)) => pp["track"] = json!(tr),
                    (None, None) => {}
                }
                let c = match place_video_clip(s, CMD, &name, &pp, LABEL, Vec::new(), move |_, _| (item, d)) {
                    Ok(c) => c,
                    Err(_) if pp.get("track").is_some() => place_video_clip(s, CMD, &name, &json!({"time": at.0}), LABEL, Vec::new(), move |_, _| (item, d))?,
                    Err(e) => return Err(e),
                };
                s.edit_sequence(LABEL, move |q, _, _| {
                    let (_, it) = q.find_item_mut(c).ok_or(cfa4_edit::EditError::NoItem(c))?;
                    if let Some(m) = it.effects.iter_mut().find(|e| e.effect == "motion") {
                        m.params.insert("position".into(), Param::new(ParamValue::Vec2(Vec2::new(fw / 2.0, fh / 2.0))));
                        m.params.insert("scale".into(), Param::new(ParamValue::Float(scale)));
                    }
                    Ok(())
                })?;
                placed.push(c);
            }
            placed
        }
    };
    let opacity = (if bg.opacity.is_finite() { bg.opacity } else { 100.0 }).clamp(0.0, 100.0);
    let blur = (if bg.blur.is_finite() { bg.blur } else { 0.0 }).clamp(0.0, 1_000.0) * s1;
    for &clip in &clips {
        s.edit_sequence(LABEL, move |q, _, _| {
            let (_, it) = q.find_item_mut(clip).ok_or(cfa4_edit::EditError::NoItem(clip))?;
            if opacity < 100.0
                && let Some(o) = it.effects.iter_mut().find(|e| e.effect == "opacity")
            {
                o.params.insert("opacity".into(), Param::new(ParamValue::Float(opacity)));
            }
            if blur > 0.0
                && let Some(def) = cfa4_project::find_effect("gaussian_blur")
            {
                let mut e = def.instance();
                e.params.insert("blurriness".into(), Param::new(ParamValue::Float(blur.min(3_000.0))));
                e.params.insert("repeat_edge".into(), Param::new(ParamValue::Bool(true)));
                it.effects.push(e);
            }
            Ok(())
        })?;
    }
    Ok(clips)
}

/// A full-frame shape layer with a background's colour or gradient.
fn background_layer(bg: &cfa4_credits::Background, (fw, fh): (f64, f64)) -> EffectInstance {
    let black = [0.0, 0.0, 0.0, 1.0];
    let colour = |c: &str| cfa4_credits::style::parse_color(c).unwrap_or(black);
    let mut e = cfa4_project::graphic::new_shape_layer(0, Vec2::new(fw / 2.0, fh / 2.0), Vec2::new(fw, fh), vec![]);
    let mut set = |k: &str, v: ParamValue| {
        e.params.insert(k.into(), Param::new(v));
    };
    set("name", ParamValue::Text("Background".into()));
    set("fill", ParamValue::Bool(true));
    set("fill_color", ParamValue::Color(colour(&bg.color)));
    if bg.kind == cfa4_credits::BackgroundKind::Gradient {
        set("fill_kind", ParamValue::Choice(1));
        set("gradient_start", ParamValue::Color(colour(&bg.color)));
        set("gradient_end", ParamValue::Color(colour(&bg.color2)));
        set("gradient_angle", ParamValue::Float(if bg.angle.is_finite() { bg.angle.rem_euclid(360.0) } else { 0.0 }));
    }
    e
}

fn import(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "graphics.credits.import";
    let (doc, info, base) = doc_p(s, CMD, p)?;
    let l = lay_doc(s, CMD, &doc, base.clone())?;
    let warnings = notes_json(&info, &l);
    let t = crate::commands::time_p(s, p, "").unwrap_or_else(|| s.playhead());
    // one undo step, and nothing left behind if a page cannot be placed
    let track = u64_p(p, "track");
    let (overrides, lost) = doc_overrides(&doc, &l);
    let out = s.edit_group("Import Credits", |s| place_pages(s, CMD, "Import Credits", l, &doc, base, t, track, &overrides))?;
    s.state.graphic_layers.clear();
    let group = out.0.first().and_then(|v| v["clip"].as_u64());
    let warnings = with_appear_notes(warnings, &out.0);
    Ok(json!({
        "clips": out.0, "end": out.1.0, "group": group, "sheet": info.chosen, "warnings": warnings,
        "keptEdits": overrides.len(), "lostEdits": lost,
    }))
}

/// `warnings` (a JSON array) with the `Appear At` notes of the placed pages (F10-C21a).
fn with_appear_notes(warnings: Value, placed: &[Value]) -> Value {
    let mut all = warnings.as_array().cloned().unwrap_or_default();
    for v in placed {
        if let Some(a) = v.get("appearWarnings").and_then(Value::as_array) {
            all.extend(a.iter().cloned());
        }
    }
    Value::Array(all)
}

/// The layers of laid-out pages by key.
fn keyed_layers(l: &Laid) -> Vec<(&str, &EffectInstance)> {
    l.pages
        .iter()
        .flat_map(|pg| {
            pg.layers.iter().filter_map(|e| {
                let uid = cfa4_project::gtemplate::layer_uid(e);
                pg.keys.iter().find(|(u, _)| *u == uid).map(|(_, k)| (k.as_str(), e))
            })
        })
        .collect()
}

/// A document's hand edits as overrides of the laid-out pages `l`, and how many were left out (no
/// layer of their key any more, or a layer of another kind). The layer as generated is the base
/// only when it is the one the edit was made on; otherwise the user's layer is taken whole.
fn doc_overrides(doc: &CreditsDoc, l: &Laid) -> (Overrides, usize) {
    let generated = keyed_layers(l);
    let mut out: Overrides = Vec::new();
    let mut lost = 0usize;
    for ed in doc.edits.iter().take(cfa4_credits::doc::MAX_EDITS) {
        let Some((_, g)) = generated.iter().find(|(k, _)| !ed.key.is_empty() && *k == ed.key) else {
            lost += 1;
            continue;
        };
        if g.effect != ed.layer.effect || out.iter().any(|(k, _, _)| *k == ed.key) {
            lost += 1;
            continue;
        }
        let base = (ed.base != 0 && cfa4_credits::doc::layer_fingerprint(g) == ed.base).then(|| (*g).clone());
        out.push((ed.key.clone(), ed.layer.clone(), base));
    }
    (out, lost)
}

// ------------------------------------------------------------------------------------------------
// Linked credits: save, diff, refresh
// ------------------------------------------------------------------------------------------------

/// A placed credits group: its pages in time order (clip, page link, start, track index).
struct Group {
    id: u64,
    pages: Vec<(ClipId, CreditsLink, Tick, usize)>,
}

pub(crate) fn link_of(it: &cfa4_project::TrackItem) -> Option<&CreditsLink> {
    it.graphic.as_ref().and_then(|g| g.credits.as_deref())
}

/// The credits group of `clip` (default: the first selected credits page).
fn group_p(s: &Session, cmd: &str, p: &Value) -> Result<Group> {
    let q = s.active_sequence().ok_or(EngineError::NoSequence)?;
    let pick = |c: ClipId| q.find_item(c).and_then(|(_, it)| link_of(it)).map(|l| l.group);
    let gid = match u64_p(p, "clip") {
        Some(c) => pick(ClipId(c)).ok_or_else(|| bad(cmd, format!("clip {c} is not a credits page")))?,
        None => s.state.selection.iter().find_map(|c| pick(*c)).ok_or_else(|| bad(cmd, "select a credits page (or give `clip`)"))?,
    };
    let mut pages = Vec::new();
    for (ti, tr) in q.video_tracks.iter().enumerate() {
        for it in &tr.items {
            if let Some(l) = link_of(it).filter(|l| l.group == gid) {
                pages.push((it.id, l.clone(), it.start, ti));
            }
        }
    }
    pages.sort_by_key(|(_, l, t, _)| (*t, l.page));
    Ok(Group { id: gid, pages })
}

fn group_doc(cmd: &str, g: &Group) -> Result<CreditsDoc> {
    let first = g.pages.first().ok_or_else(|| bad(cmd, "the credits have no pages left"))?;
    CreditsDoc::from_bytes(first.1.doc.as_bytes()).map_err(|e| bad(cmd, e.to_string()))
}

fn has_credits_selection(s: &Session) -> std::result::Result<(), String> {
    has_seq(s)?;
    let q = s.active_sequence().ok_or("no sequence is open")?;
    if s.state.selection.iter().any(|c| q.find_item(*c).is_some_and(|(_, it)| link_of(it).is_some())) { Ok(()) } else { Err("select a credits page".into()) }
}

/// Select placed credits as one object: every page of the group (`clip`, default the selection)
/// with its backgrounds and pictures, so they move, copy and delete together.
fn select(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "graphics.credits.select";
    let group = group_p(s, CMD, p)?;
    let q = s.active_sequence().ok_or(EngineError::NoSequence)?;
    // the pages first: the commands on the selection take its first credits page
    let mut clips: Vec<u64> = group.pages.iter().map(|x| x.0.0).collect();
    let pages = clips.len();
    let owned = group.pages.iter().flat_map(|(_, link, _, _)| link.pictures.iter().copied());
    clips.extend(owned.filter(|c| q.find_item(ClipId(*c)).is_some()));
    let r = s.execute("timeline.select", json!({"clips": clips}))?;
    Ok(json!({"group": group.id, "clip": clips.first(), "pages": pages, "selection": r["selection"]}))
}

/// Write a credits document: of a placed group (`clip` or the selection), or of a spreadsheet
/// (`path`/`csv` and the other import parameters given as `from`).
fn save(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "graphics.credits.save";
    let out = str_p(p, "to").or_else(|| str_p(p, "file")).ok_or_else(|| bad(CMD, "need `to` (the .cfa4credits file to write)"))?.to_string();
    let doc = match p.get("from") {
        Some(from) if from.is_object() => doc_p(s, CMD, from)?.0,
        _ => {
            let group = group_p(s, CMD, p)?;
            let mut doc = group_doc(CMD, &group)?;
            // the hand edits go with it (version 2), each with the layer it was made from
            let manual = manual_edits(s, &group)?;
            doc.edits = baselined(s, CMD, &doc, &manual)
                .into_iter()
                .take(cfa4_credits::doc::MAX_EDITS)
                .map(|(key, layer, base)| ManualEdit { key, base: base.as_ref().map_or(0, cfa4_credits::doc::layer_fingerprint), layer })
                .collect();
            // the placed pages found their pictures next to the spreadsheet: the file says so,
            // or a credits file saved elsewhere (Edit in CFA4 Credits, F10-C23c) would look
            // beside itself and lose them
            if doc.picture_dir.is_none()
                && let Some(dir) = doc.source.as_ref().and_then(|src| std::path::Path::new(&src.path).parent().filter(|d| d.is_dir()))
            {
                doc.picture_dir = Some(dir.to_string_lossy().into_owned());
            }
            doc
        }
    };
    let out = if std::path::Path::new(&out).extension().is_some() { out } else { format!("{out}.{}", cfa4_credits::doc::EXTENSION) };
    let text = doc.to_file_text().map_err(|e| bad(CMD, e.to_string()))?;
    s.services.write_file(&out, text.as_bytes()).map_err(|e| EngineError::Other(format!("{out}: {e}")))?;
    Ok(json!({"path": out, "rows": doc.table.len(), "edits": doc.edits.len()}))
}

/// The spreadsheet a document came from, as it is now.
fn source_rows(cmd: &str, doc: &CreditsDoc, alt_dir: Option<&std::path::Path>) -> Result<Vec<Vec<String>>> {
    let src = doc.source.as_ref().ok_or_else(|| bad(cmd, "these credits were not made from a spreadsheet file, so there is nothing to refresh from"))?;
    let mut candidates = vec![std::path::PathBuf::from(&src.path)];
    if let Some(d) = alt_dir {
        candidates.push(d.join(&src.name));
    }
    let path = candidates
        .into_iter()
        .find(|c| c.is_file())
        .ok_or_else(|| bad(cmd, format!("the spreadsheet is gone: {} (give `source` with its new place)", src.path)))?;
    let bytes = read_file(cmd, &path.to_string_lossy())?;
    let info = cfa4_credits::read_rows(&bytes, src.sheet.as_deref()).map_err(|e| bad(cmd, e.to_string()))?;
    Ok(info.rows)
}

/// What differs: the row changes and the layers edited by hand.
struct Pending {
    group: Group,
    doc: CreditsDoc,
    new_rows: Vec<Vec<String>>,
    changes: Vec<cfa4_credits::diff::Change>,
    /// (key, page, layer name, text, the edited layer)
    manual: Vec<(String, u32, String, String, EffectInstance)>,
}

fn pending(s: &Session, cmd: &str, p: &Value) -> Result<Pending> {
    let group = group_p(s, cmd, p)?;
    let mut doc = group_doc(cmd, &group)?;
    if let Some(src) = str_p(p, "source") {
        let name = std::path::Path::new(src).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let sheet = doc.source.as_ref().and_then(|x| x.sheet.clone());
        doc.source = Some(SourceRef { path: src.to_string(), name, sheet });
    }
    let alt = s.path.as_ref().and_then(|p| std::path::Path::new(p).parent().map(std::path::Path::to_path_buf));
    let new_rows = source_rows(cmd, &doc, alt.as_deref())?;
    let changes = cfa4_credits::diff::diff(&doc.table, &new_rows);
    let manual = manual_edits(s, &group)?;
    Ok(Pending { group, doc, new_rows, changes, manual })
}

/// Layers of a group edited by hand: (key, page, layer name, text, the edited layer).
fn manual_edits(s: &Session, group: &Group) -> Result<Vec<(String, u32, String, String, EffectInstance)>> {
    let q = s.active_sequence().ok_or(EngineError::NoSequence)?;
    let mut manual = Vec::new();
    for (clip, link, _, _) in &group.pages {
        let Some((_, it)) = q.find_item(*clip) else { continue };
        for st in &link.layers {
            let Some(e) = it.effects.iter().find(|e| cfa4_project::gtemplate::layer_uid(e) == st.uid) else { continue };
            if cfa4_credits::doc::layer_fingerprint(e) != st.fingerprint {
                let txt = |k: &str| match e.params.get(k).map(|x| &x.value) {
                    Some(ParamValue::Text(t)) => t.clone(),
                    _ => String::new(),
                };
                manual.push((st.key.clone(), link.page, txt("name"), txt("text"), e.clone()));
            }
        }
    }
    Ok(manual)
}

/// The folder a document's pictures are read from.
fn doc_base(doc: &CreditsDoc) -> Option<std::path::PathBuf> {
    doc.picture_dir
        .as_ref()
        .map(std::path::PathBuf::from)
        .or_else(|| doc.source.as_ref().and_then(|x| std::path::Path::new(&x.path).parent().map(std::path::Path::to_path_buf)))
}

/// Replace a placed group with `doc` laid out anew, from `start` (default: where it was), keeping
/// `overrides`; one undo step under `label`. Returns the placed pages and the end.
fn replace_group(
    s: &mut Session,
    cmd: &str,
    label: &str,
    group: &Group,
    doc: &CreditsDoc,
    laid: Laid,
    overrides: &Overrides,
    start: Option<Tick>,
) -> Result<(Vec<Value>, Tick)> {
    let start = start.or_else(|| group.pages.first().map(|x| x.2)).unwrap_or_else(|| s.playhead());
    let mut old: Vec<u64> = Vec::new();
    for (clip, link, _, _) in &group.pages {
        old.push(clip.0);
        old.extend(link.pictures.iter().copied());
    }
    let q = s.active_sequence().ok_or(EngineError::NoSequence)?;
    old.retain(|c| q.find_item(ClipId(*c)).is_some());
    // the first page's lowest clip (its background, if it has one) keeps its track
    let track = group.pages.first().and_then(|(_, link, _, ti)| {
        let mut own = vec![*ti];
        own.extend(link.pictures.iter().filter_map(|x| clip_track(s, ClipId(*x))));
        own.into_iter().min().map(|i| i as u64)
    });
    // one undo step; on any failure the old pages are back as they were
    let out = s.edit_group(label, |s| {
        s.execute("edit.clear", json!({"clips": old}))?;
        place_pages(s, cmd, label, laid, doc, doc_base(doc), start, track, overrides)
    })?;
    s.state.graphic_layers.clear();
    Ok(out)
}

/// Hand edits with the layer each was generated as: `doc` (as accepted before) laid out again.
fn baselined(s: &Session, cmd: &str, doc: &CreditsDoc, manual: &[(String, u32, String, String, EffectInstance)]) -> Overrides {
    let generated: Vec<(String, EffectInstance)> = lay_doc(s, cmd, doc, doc_base(doc))
        .map(|l| {
            l.pages
                .into_iter()
                .flat_map(|pg| {
                    let keys = pg.keys;
                    pg.layers.into_iter().filter_map(move |e| {
                        let uid = cfa4_project::gtemplate::layer_uid(&e);
                        keys.iter().find(|(u, _)| *u == uid).map(|(_, k)| (k.clone(), e))
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    manual
        .iter()
        .map(|(k, _, _, _, e)| {
            let base = generated.iter().find(|(gk, _)| gk == k).map(|(_, g)| g.clone());
            (k.clone(), e.clone(), base)
        })
        .collect()
}

/// Row changes as JSON, with 1-based spreadsheet rows, as people count them.
fn changes_json(changes: &[cfa4_credits::diff::Change]) -> Value {
    Value::Array(
        changes
            .iter()
            .map(|c| {
                json!({
                    "id": c.id,
                    "kind": c.kind,
                    "oldRows": [c.old_rows.0 + 1, c.old_rows.1],
                    "newRows": [c.new_rows.0 + 1, c.new_rows.1],
                    "before": rows_json(&c.before),
                    "after": rows_json(&c.after),
                })
            })
            .collect(),
    )
}

fn rows_json(rows: &[Vec<String>]) -> Value {
    Value::Array(rows.iter().map(|r| json!(r)).collect())
}

fn diff_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "graphics.credits.diff";
    let pd = pending(s, CMD, p)?;
    // which hand edits survive when every change is accepted (their block is unchanged)
    let all: Vec<usize> = pd.changes.iter().map(|c| c.id).collect();
    let merged = cfa4_credits::diff::merge(&pd.doc.table, &pd.new_rows, &pd.changes, &all);
    let keys_after: Vec<String> = {
        let d2 = CreditsDoc { table: merged, ..pd.doc.clone() };
        let base = d2.picture_dir.as_ref().map(std::path::PathBuf::from);
        lay_doc(s, CMD, &d2, base).map(|l| l.pages.into_iter().flat_map(|pg| pg.keys.into_iter().map(|(_, k)| k)).collect()).unwrap_or_default()
    };
    Ok(json!({
        "group": pd.group.id,
        // a page of the group, so a later refresh can name exactly these credits
        "clip": pd.group.pages.first().map(|x| x.0.0),
        "source": pd.doc.source.as_ref().map(|x| x.path.clone()),
        "changes": changes_json(&pd.changes),
        "manual": pd.manual.iter().map(|(k, page, name, text, _)| json!({
            "key": k, "page": page, "layer": name, "text": text, "survivesAll": keys_after.contains(k),
        })).collect::<Vec<_>>(),
    }))
}

fn refresh(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "graphics.credits.refresh";
    let pd = pending(s, CMD, p)?;
    let accept: Vec<usize> = match p.get("accept") {
        None | Some(Value::Null) => pd.changes.iter().map(|c| c.id).collect(),
        Some(Value::String(a)) if a == "all" => pd.changes.iter().map(|c| c.id).collect(),
        Some(Value::String(a)) if a == "none" => Vec::new(),
        Some(Value::Array(ids)) => ids.iter().filter_map(Value::as_u64).map(|v| v as usize).collect(),
        Some(_) => return Err(bad(CMD, "`accept` is \"all\", \"none\" or a list of change ids")),
    };
    let keep_manual = p.get("keepManual").and_then(Value::as_bool).unwrap_or(true);
    let table = cfa4_credits::diff::merge(&pd.doc.table, &pd.new_rows, &pd.changes, &accept);
    let mut doc = CreditsDoc { table, ..pd.doc.clone() };
    if let Some(st) = p.get("styling").filter(|v| !v.is_null()) {
        doc.styling = styling_p(CMD, &json!({"styling": st}))?;
    }
    let laid = lay_doc(s, CMD, &doc, doc_base(&doc))?;
    let warnings = warnings_json(&laid);
    let overrides: Overrides = if keep_manual { baselined(s, CMD, &pd.doc, &pd.manual) } else { Vec::new() };
    let out = replace_group(s, CMD, "Refresh Credits", &pd.group, &doc, laid, &overrides, None)?;
    let kept: u64 = out.0.iter().filter_map(|v| v["keptEdits"].as_u64()).sum();
    // the pages are new clips: the group is named again by its first page, as on import
    let new_group = out.0.first().and_then(|v| v["clip"].as_u64());
    Ok(json!({
        "clips": out.0,
        "group": new_group,
        "end": out.1.0,
        "accepted": accept.len(),
        "changes": pd.changes.len(),
        "keptEdits": kept,
        "lostEdits": if keep_manual { overrides.len() as u64 - kept.min(overrides.len() as u64) } else { pd.manual.len() as u64 },
        "warnings": with_appear_notes(warnings, &out.0),
    }))
}

/// Text edited by hand on the pages, written back into the credits' table (C22c): which rows
/// it would change, and – with `accept` – those rows taken into the document (and, with
/// `toSource`, into the spreadsheet: a CSV is written over, any other kind gets a new CSV next to
/// it, which the credits then refresh from). The pages are laid out anew from the changed table,
/// keeping the other hand edits; one undo step.
fn write_back(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "graphics.credits.writeBack";
    let group = group_p(s, CMD, p)?;
    let doc = group_doc(CMD, &group)?;
    let manual = manual_edits(s, &group)?;
    let laid_old = lay_doc(s, CMD, &doc, doc_base(&doc))?;
    // every layer as generated, by key, with its block's first row (1-based)
    let mut generated: Vec<(&str, &EffectInstance, usize)> = Vec::new();
    for pg in &laid_old.pages {
        for (e, row) in pg.layers.iter().zip(&pg.layer_rows) {
            let uid = cfa4_project::gtemplate::layer_uid(e);
            if let Some((_, k)) = pg.keys.iter().find(|(u, _)| *u == uid) {
                generated.push((k.as_str(), e, *row));
            }
        }
    }
    let mut starts: Vec<usize> = generated.iter().map(|g| g.2).collect();
    starts.sort_unstable();
    starts.dedup();
    let text_of = |e: &EffectInstance| match e.params.get("text").map(|x| &x.value) {
        Some(ParamValue::Text(t)) => Some(t.clone()),
        _ => None,
    };
    let mut table = doc.table.clone();
    let (mut written, mut unresolved) = (Vec::new(), Vec::new());
    for (key, page, name, text, user) in &manual {
        let Some((_, made, row)) = generated.iter().find(|(k, _, _)| !key.is_empty() && k == key) else { continue };
        let (Some(old), Some(new)) = (text_of(made), text_of(user)) else { continue };
        if old == new {
            continue; // not a text edit: it stays on the page
        }
        let first = row.saturating_sub(1);
        let end = starts.iter().find(|r| **r > *row).map_or(table.len(), |r| r.saturating_sub(1));
        match cfa4_credits::writeback::cell_edits(&table, first..end, &old, &new) {
            Some(cells) => {
                for (r, c, v) in cells {
                    if let Some(cell) = table.get_mut(r).and_then(|x| x.get_mut(c)) {
                        *cell = v;
                    }
                }
                written.push(json!({"key": key, "page": page, "layer": name, "text": text}));
            }
            None => unresolved.push(json!({"key": key, "page": page, "layer": name, "text": text})),
        }
    }
    let changes = cfa4_credits::diff::diff(&doc.table, &table);
    let source = doc.source.as_ref().map(|x| x.path.clone());
    let first_clip = group.pages.first().map(|x| x.0.0);
    let Some(accept) = p.get("accept").filter(|v| !v.is_null()) else {
        return Ok(json!({
            "group": group.id, "clip": first_clip, "source": source,
            "changes": changes_json(&changes), "written": written, "unresolved": unresolved,
        }));
    };
    let accept: Vec<usize> = match accept {
        Value::String(a) if a == "all" => changes.iter().map(|c| c.id).collect(),
        Value::String(a) if a == "none" => Vec::new(),
        Value::Array(ids) => ids.iter().filter_map(Value::as_u64).map(|v| v as usize).collect(),
        _ => return Err(bad(CMD, "`accept` is \"all\", \"none\" or a list of change ids")),
    };
    let merged = cfa4_credits::diff::merge(&doc.table, &table, &changes, &accept);
    let mut new_doc = CreditsDoc { table: merged, ..doc.clone() };
    let mut file = None;
    if p.get("toSource").and_then(Value::as_bool).unwrap_or(false) && !accept.is_empty() {
        let alt = s.path.as_ref().and_then(|x| std::path::Path::new(x).parent().map(std::path::Path::to_path_buf));
        // never over what the spreadsheet says now: what changed there comes in by a refresh
        if source_rows(CMD, &doc, alt.as_deref())? != doc.table {
            return Err(bad(CMD, "the spreadsheet has changed since the credits were placed; refresh the credits from it first"));
        }
        let (path, delim) = source_target(CMD, &doc)?;
        let text = cfa4_credits::writeback::to_text(&new_doc.table, delim);
        s.services.write_file(&path.to_string_lossy(), text.as_bytes()).map_err(|e| EngineError::Other(format!("{}: {e}", path.display())))?;
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        new_doc.source = Some(SourceRef { path: path.to_string_lossy().into_owned(), name, sheet: None });
        file = Some(path.to_string_lossy().into_owned());
    }
    let laid = lay_doc(s, CMD, &new_doc, doc_base(&new_doc))?;
    let warnings = warnings_json(&laid);
    // a written-back block gets a new key: its other hand edits follow it there
    let overrides = rekey_blocks(&doc, &new_doc, baselined(s, CMD, &doc, &manual));
    let out = replace_group(s, CMD, "Write Back Credits", &group, &new_doc, laid, &overrides, None)?;
    let kept: u64 = out.0.iter().filter_map(|v| v["keptEdits"].as_u64()).sum();
    let new_group = out.0.first().and_then(|v| v["clip"].as_u64());
    Ok(json!({
        "clips": out.0, "group": new_group, "end": out.1.0,
        "accepted": accept.len(), "changes": changes.len(),
        "written": written, "unresolved": unresolved, "file": file,
        "keptEdits": kept, "warnings": with_appear_notes(warnings, &out.0),
    }))
}

/// Hand edits keyed by the blocks of `old`, keyed by the same blocks of `new` instead: a block
/// whose cells changed has a new key. Only when both have the same blocks in the same order
/// (a write-back changes cell text, not the sheet's shape); otherwise the edits as they are.
fn rekey_blocks(old: &CreditsDoc, new: &CreditsDoc, overrides: Overrides) -> Overrides {
    let (Ok(a), Ok(b)) = (old.credits(), new.credits()) else { return overrides };
    let (pa, pb) = (cfa4_credits::layout::block_prefixes(&a), cfa4_credits::layout::block_prefixes(&b));
    if pa.len() != pb.len() {
        return overrides;
    }
    overrides
        .into_iter()
        .map(|(key, user, base)| {
            let moved = key.split_once('/').and_then(|(prefix, rest)| {
                let i = pa.iter().position(|x| x == prefix)?;
                pb.get(i).map(|n| format!("{n}/{rest}"))
            });
            (moved.unwrap_or(key), user, base)
        })
        .collect()
}

/// Where written-back rows go: the spreadsheet itself when it is a CSV (with its delimiter),
/// else a new CSV beside it (`<name>-cfa4.csv`, numbered when taken), never over the original.
fn source_target(cmd: &str, doc: &CreditsDoc) -> Result<(std::path::PathBuf, char)> {
    let src = doc.source.as_ref().ok_or_else(|| bad(cmd, "these credits were not made from a spreadsheet file, so there is nothing to write back to"))?;
    let path = std::path::PathBuf::from(&src.path);
    let is_csv = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("csv")) && path.is_file();
    if is_csv {
        let bytes = read_file(cmd, &src.path)?;
        let text = String::from_utf8_lossy(&bytes);
        return Ok((path, cfa4_credits::table::detect_delimiter(text.strip_prefix('\u{feff}').unwrap_or(&text))));
    }
    let dir = path.parent().map(std::path::Path::to_path_buf).unwrap_or_default();
    let stem = path.file_stem().map(|x| x.to_string_lossy().into_owned()).filter(|x| !x.is_empty()).unwrap_or_else(|| "credits".into());
    for n in 1..=100u32 {
        let name = if n == 1 { format!("{stem}-cfa4.csv") } else { format!("{stem}-cfa4-{n}.csv") };
        let c = dir.join(name);
        if !c.exists() {
            return Ok((c, ','));
        }
    }
    Err(bad(cmd, format!("no free name for a new CSV beside {}", src.path)))
}

/// A looped video stops repeating after this many clips (a 2 s loop covers over 30 minutes).
const MAX_REPEATS: usize = 1000;

/// Where the clips of a video go on a page that starts at `t` and lasts `dur` (`media`: the
/// video's length): one clip, ending early when the video is shorter; or, when it loops, one clip
/// per run, back to back on frame boundaries until the page ends (at most [`MAX_REPEATS`]).
fn video_runs(rate: cfa4_time::FrameRate, t: Tick, dur: Tick, media: Option<Tick>, repeat: bool) -> Vec<(Tick, Tick)> {
    let mut runs = Vec::new();
    if let Some(m) = media.filter(|m| repeat && *m < dur) {
        let end = t.0.saturating_add(dur.0);
        let mut at = t;
        while at.0 < end && runs.len() < MAX_REPEATS {
            let next = rate.snap(Tick(at.0.saturating_add(m.0).min(end))).min(Tick(end));
            if next <= at {
                break;
            }
            runs.push((at, Tick(next.0 - at.0)));
            at = next;
        }
    }
    // not looped, or a video shorter than a frame: one clip, ending early when short
    if runs.is_empty() {
        runs.push((t, media.map_or(dur, |m| m.min(dur))));
    }
    runs
}

/// The part of a clip-time parameter from `off` for `len`, as clip time of a clip starting at
/// `off`: the values at both ends and the keyframes between them (a looped video's runs move and
/// fade exactly as one clip over the page would).
fn slice_param(p: &Param, off: Tick, len: Tick) -> Param {
    if p.keyframes.is_empty() {
        return p.clone();
    }
    let end = Tick(off.0.saturating_add(len.0));
    let at = |time: Tick, rel: Tick| {
        // the segment leaving `time` keeps the interpolation of the keyframe it lies in
        let from = p.keyframes.iter().rev().find(|k| k.time <= time).or(p.keyframes.first());
        Keyframe {
            time: rel,
            value: p.value_at(time),
            interp: from.map_or(Interpolation::Linear, |k| k.interp),
            out_influence: from.map_or(1.0 / 3.0, |k| k.out_influence),
            in_influence: from.map_or(1.0 / 3.0, |k| k.in_influence),
        }
    };
    let mut keyframes = vec![at(off, Tick::ZERO)];
    keyframes.extend(p.keyframes.iter().filter(|k| k.time > off && k.time < end).map(|k| Keyframe { time: Tick(k.time.0 - off.0), ..k.clone() }));
    keyframes.push(at(end, len));
    Param { value: p.value_at(off), keyframes }
}

/// Place one picture of a page as its own clip above the page: it rolls with a scroll page
/// (linear Motion position keyframes that match the graphic's Roll exactly) or fades with a card.
fn place_picture(
    s: &mut Session,
    base: &Option<std::path::PathBuf>,
    items: &mut Vec<(std::path::PathBuf, ItemId)>,
    pic: &cfa4_credits::PicturePlace,
    pg: &cfa4_credits::PageOut,
    t: Tick,
    (frame_w, frame_h): (f64, f64),
) -> Result<Vec<ClipId>> {
    const CMD: &str = "graphics.credits.import";
    let Some(path) = picture_path(base.as_deref(), &pic.file) else { return Ok(Vec::new()) };
    let item = match items.iter().find(|(p, _)| *p == path) {
        Some((_, i)) => *i,
        None => {
            let r = s.execute("file.import", json!({"paths": [path.to_string_lossy()]}))?;
            let Some(i) = r["items"].as_array().and_then(|a| a.first()).and_then(Value::as_u64).map(ItemId) else { return Ok(Vec::new()) };
            items.push((path.clone(), i));
            i
        }
    };
    let dur = pg.duration;
    // a video shorter than its page ends early, unless it loops: then one clip per run
    let media = pic.video.then(|| s.project.item(item).map(|x| x.duration()).filter(|d| d.0 > 0)).flatten();
    let runs = video_runs(s.sequence_rate(), t, dur, media, pic.repeat);
    let name = std::path::Path::new(&pic.file).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| pic.file.clone());
    let src_h = s.project.source_size(item).map(|(_, h)| f64::from(h)).filter(|h| *h > 0.0).unwrap_or(pic.size.1);
    let scale = pic.size.1 / src_h * 100.0;
    let (cx, cy) = pic.center;
    let kf = |time: Tick, v: ParamValue| Keyframe { time, value: v, interp: Interpolation::Linear, out_influence: 1.0 / 3.0, in_influence: 1.0 / 3.0 };
    let position = match pg.behaviour {
        // the Roll moves the content from just below the frame (offset = frame height − content
        // top, which is 0) to just above it (offset = −content bottom), at constant speed
        cfa4_credits::Behaviour::Scroll => Param {
            value: ParamValue::Vec2(Vec2::new(cx, cy + frame_h)),
            keyframes: vec![kf(Tick::ZERO, ParamValue::Vec2(Vec2::new(cx, cy + frame_h))), kf(dur, ParamValue::Vec2(Vec2::new(cx, cy - pg.content_height)))],
        },
        // the Crawl moves the line from just right of the frame (offset = frame width − line
        // start, which is 0) to just left of it (offset = −line end)
        cfa4_credits::Behaviour::Crawl => Param {
            value: ParamValue::Vec2(Vec2::new(cx + frame_w, cy)),
            keyframes: vec![kf(Tick::ZERO, ParamValue::Vec2(Vec2::new(cx + frame_w, cy))), kf(dur, ParamValue::Vec2(Vec2::new(cx - pg.content_width, cy)))],
        },
        _ => Param::new(ParamValue::Vec2(Vec2::new(cx, cy))),
    };
    let card = pg.behaviour.is_card();
    // on a card the picture comes in and goes like the text: with the entrance, its delay and the
    // fades (or half of a transition)
    let (card_opacity, card_position) = if card {
        let half = |d: Tick| Tick(d.0 / 2);
        let fin = pg.fade_in.max(half(pg.transition_in));
        let fout = pg.fade_out.max(half(pg.transition.as_ref().map(|(_, d)| *d).unwrap_or(Tick::ZERO)));
        cfa4_credits::layout::card_params(dur, pic.delay, fin, fout, pg.entrance, (cx, cy))
    } else {
        (None, None)
    };
    let position = card_position.unwrap_or(position);
    // a picture fades with its card, and across half of a transition at either end (it is a clip
    // of its own, so the page's transition does not reach it)
    let half = |d: Tick| Tick(d.0 / 2);
    let tr_in = half(pg.transition_in);
    let tr_out = half(pg.transition.as_ref().map(|(_, d)| *d).unwrap_or(Tick::ZERO));
    let (fin, fout) = if card { (Tick::ZERO, Tick::ZERO) } else { (tr_in, tr_out) };
    // the opacity over the whole page: the card's, or the fades across half of a transition
    let mut opacity = card_opacity;
    if fin.0 > 0 || fout.0 > 0 {
        let mut k = vec![];
        k.push(kf(Tick::ZERO, ParamValue::Float(if fin.0 > 0 { 0.0 } else { 100.0 })));
        if fin.0 > 0 {
            k.push(kf(fin, ParamValue::Float(100.0)));
        }
        if fout.0 > 0 {
            let start = Tick(dur.0.saturating_sub(fout.0));
            if start > fin {
                k.push(kf(start, ParamValue::Float(100.0)));
            }
            k.push(kf(dur, ParamValue::Float(0.0)));
        }
        k.dedup_by_key(|x| x.time);
        opacity = Some(Param { value: ParamValue::Float(100.0), keyframes: k });
    }
    let looped = runs.len() > 1;
    let mut clips: Vec<ClipId> = Vec::with_capacity(runs.len());
    for (at, len) in runs {
        let mut pp = json!({"time": at.0});
        // the later runs go on the track of the first, right after it
        if let Some(tr) = clips.first().and_then(|c| clip_track(s, *c)) {
            pp["track"] = json!(tr as u64);
        }
        let clip = match place_video_clip(s, CMD, &name, &pp, "Import Credits", Vec::new(), move |_, _| (item, len)) {
            Ok(c) => c,
            Err(_) if pp.get("track").is_some() => {
                place_video_clip(s, CMD, &name, &json!({"time": at.0}), "Import Credits", Vec::new(), move |_, _| (item, len))?
            }
            Err(e) => return Err(e),
        };
        // each run moves and fades as its part of the page
        let off = Tick(at.0 - t.0);
        let position = if looped { slice_param(&position, off, len) } else { position.clone() };
        let opacity = opacity.as_ref().map(|o| if looped { slice_param(o, off, len) } else { o.clone() });
        s.edit_sequence("Import Credits", move |q, _, _| {
            let (_, it) = q.find_item_mut(clip).ok_or(cfa4_edit::EditError::NoItem(clip))?;
            if let Some(m) = it.effects.iter_mut().find(|e| e.effect == "motion") {
                m.params.insert("position".into(), position);
                m.params.insert("scale".into(), Param::new(ParamValue::Float(scale.clamp(0.0, 10_000.0))));
            }
            if let Some(op) = opacity
                && let Some(o) = it.effects.iter_mut().find(|e| e.effect == "opacity")
            {
                o.params.insert("opacity".into(), op);
            }
            Ok(())
        })?;
        clips.push(clip);
    }
    Ok(clips)
}

/// A picture of one page at a moment, without changing the project: its background (a picture
/// or video background is a grey stand-in), the page's text layers with the roll, crawl or fades
/// applied, and each picture's place outlined (pictures themselves are clips of their own after
/// the import). `guides` draws the action-safe (93 %) and title-safe (90 %) areas, the centre
/// and the page's spines; `grid` the baseline grid (one gap unit apart, moving with the page).
/// A laid-out credits page drawn at `t` (page time) into straight-alpha RGBA8, `w` pixels wide
/// (the height follows the sequence), transparent where nothing is: the background (pictures and
/// videos as grey when `stand_in`, else left to the caller), then the text with its roll, crawl or
/// fades. `outline_pictures` draws the picture placeholders as grey frames (the Credits window).
/// Returns the pixels, their size and the scale from frame pixels.
pub(crate) fn render_page(
    s: &Session,
    cmd: &str,
    pg: &cfa4_credits::PageOut,
    t: Tick,
    w: u32,
    stand_in: bool,
    outline_pictures: bool,
) -> Result<(Vec<u8>, u32, u32, f64)> {
    let (cw, ch) = s.active_sequence().map(|q| (q.settings.width, q.settings.height)).ok_or(EngineError::NoSequence)?;
    let rate = s.sequence_rate();
    let h = ((f64::from(w) * f64::from(ch) / f64::from(cw.max(1))).round() as u32).max(1);
    let mut layers = pg.layers.clone();
    if outline_pictures {
        for e in &mut layers {
            if e.effect == "graphic_shape" {
                e.params.insert("stroke".into(), Param::new(ParamValue::Bool(true)));
                e.params.insert("stroke_color".into(), Param::new(ParamValue::Color([0.6, 0.6, 0.6, 1.0])));
                e.params.insert("stroke_width".into(), Param::new(ParamValue::Float(f64::from(ch) / 360.0)));
            }
        }
    }
    let mut img = cfa4_render::image::Image::new(w as usize, h as usize);
    let k = f64::from(w) / f64::from(cw.max(1));
    let mut pr = cfa4_project::Project::new("credits preview");
    let g = pr.add_item("G", cfa4_project::Label::Rose, cfa4_project::ItemKind::Graphic { width: cw, height: ch, rate }, None);
    let range = cfa4_time::TimeRange::new(Tick::ZERO, pg.duration.max(rate.frame_duration()));
    let mut render = |layers: Vec<EffectInstance>, meta: cfa4_project::GraphicMeta, img: &mut cfa4_render::image::Image| -> Result<()> {
        let mut it = pr.make_track_item(g, cfa4_project::TrackKind::Video, Tick::ZERO, range, rate).ok_or_else(|| bad(cmd, "bad preview item"))?;
        it.effects.extend(layers);
        it.graphic = Some(Box::new(meta));
        cfa4_render::graphic_clip::render_graphic(&it, it.source_in + t, (cw, ch), &cfa4_geom::Affine::scale(k, k), img);
        Ok(())
    };
    // the background stands still behind the page
    if let Some(bg) = &pg.background {
        let file_kind = matches!(bg.kind, cfa4_credits::BackgroundKind::Image | cfa4_credits::BackgroundKind::Video);
        if !file_kind || stand_in {
            let mut stand = bg.clone();
            if file_kind {
                stand.kind = cfa4_credits::BackgroundKind::Color;
                stand.color = "#3a3a3a".into();
            }
            let mut e = background_layer(&stand, (f64::from(cw), f64::from(ch)));
            let opacity = (if bg.opacity.is_finite() { bg.opacity } else { 100.0 }).clamp(0.0, 100.0);
            e.params.insert("opacity".into(), Param::new(ParamValue::Float(opacity)));
            render(vec![e], cfa4_project::GraphicMeta::default(), &mut img)?;
        }
    }
    render(layers, pg.meta.clone(), &mut img)?;
    Ok((img.to_rgba8(), w, h, k))
}

fn thumbnail(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "graphics.credits.thumbnail";
    let (doc, _, base) = shown_doc_p(s, CMD, p)?;
    let l = lay_doc(s, CMD, &doc, base)?;
    let index = u64_p(p, "page").unwrap_or(0) as usize;
    let pages = l.pages.len();
    let pg = l.pages.into_iter().nth(index).ok_or_else(|| bad(CMD, format!("there is no page {index} (pages: {pages})")))?;
    let (cw, ch) = s.active_sequence().map(|q| (q.settings.width, q.settings.height)).ok_or(EngineError::NoSequence)?;
    let rate = s.sequence_rate();
    let at = p.get("at").and_then(Value::as_f64).filter(|v| v.is_finite()).unwrap_or(0.5).clamp(0.0, 1.0);
    let w = u64_p(p, "width").unwrap_or(480).clamp(16, 1920) as u32;
    let t = rate.snap(Tick((pg.duration.0 as f64 * at) as i64)).min(Tick(pg.duration.0.saturating_sub(rate.frame_duration().0).max(0)));
    let (mut rgba, w, h, k) = render_page(s, CMD, &pg, t, w, true, true)?;
    let roll = pg.meta.roll.clone();
    let mut lines: Vec<Guide> = Vec::new();
    let (fw, fh) = (f64::from(cw), f64::from(ch));
    if p.get("grid").and_then(Value::as_bool).unwrap_or(false) && pg.behaviour != cfa4_credits::Behaviour::Crawl {
        let unit = (if doc.styling.unit_px.is_finite() { doc.styling.unit_px } else { 32.0 }).clamp(0.0, 10_000.0) * fh / 1080.0;
        // where the content's top is now
        let top = pg.content_top + cfa4_project::graphic_design::roll_offset(&roll, t, pg.duration, (cw, ch), [0.0, 0.0, fw, pg.content_height.max(0.0)]).1;
        if unit * k >= 3.0 {
            let first = top - ((top / unit).floor() * unit);
            let mut y = first;
            while y < fh && lines.len() < 2_000 {
                lines.push(Guide::H(y, GRID));
                y += unit;
            }
        }
    }
    if p.get("guides").and_then(Value::as_bool).unwrap_or(false) {
        for (m, colour) in [(0.035, ACTION_SAFE), (0.05, TITLE_SAFE)] {
            let (x0, x1, y0, y1) = (fw * m, fw * (1.0 - m), fh * m, fh * (1.0 - m));
            lines.push(Guide::Rect(x0, y0, x1, y1, colour));
        }
        lines.push(Guide::H(fh / 2.0, CENTRE));
        lines.push(Guide::V(fw / 2.0, CENTRE));
        for x in pg.spines.iter().filter(|x| (*x - fw / 2.0).abs() > 0.5) {
            lines.push(Guide::V(*x, SPINE));
        }
        // a card spine's point: a small diamond (not at the frame centre, where the centre lines
        // already cross)
        for &(x, y) in pg.spine_points.iter().filter(|(x, y)| (x - fw / 2.0).abs() > 0.5 || (y - fh / 2.0).abs() > 0.5) {
            lines.push(Guide::Diamond(x, y, 12.0 * fh / 1080.0, SPINE));
        }
    }
    draw_guides(&mut rgba, w as usize, h as usize, k, &lines);
    let png = cfa4_export::encode_png(rgba, w, h).map_err(|x| EngineError::Other(x.to_string()))?;
    Ok(json!({"width": w, "height": h, "page": index, "pages": pages, "time": t.0, "pngBase64": cfa4_project::gtemplate::base64_encode(&png)}))
}

/// A guide line in frame pixels.
enum Guide {
    H(f64, [u8; 4]),
    V(f64, [u8; 4]),
    Rect(f64, f64, f64, f64, [u8; 4]),
    /// A diamond's centre and radius.
    Diamond(f64, f64, f64, [u8; 4]),
}

const ACTION_SAFE: [u8; 4] = [80, 200, 255, 200];
const TITLE_SAFE: [u8; 4] = [255, 210, 60, 220];
const CENTRE: [u8; 4] = [200, 200, 200, 140];
const SPINE: [u8; 4] = [255, 90, 200, 200];
const GRID: [u8; 4] = [120, 160, 255, 90];

/// Blend one straight-RGBA8 pixel over another.
fn blend(px: &mut [u8], c: [u8; 4]) {
    let a = u32::from(c[3]);
    for (d, s) in px.iter_mut().zip(c).take(3) {
        *d = ((u32::from(s) * a + u32::from(*d) * (255 - a)) / 255) as u8;
    }
    if let Some(alpha) = px.get_mut(3) {
        *alpha = (*alpha).max(c[3]);
    }
}

/// Draw guides (frame pixels, scaled by `k`) on a straight-RGBA8 image `w`×`h`.
fn draw_guides(rgba: &mut [u8], w: usize, h: usize, k: f64, guides: &[Guide]) {
    let mut hline = |y: f64, x0: f64, x1: f64, c: [u8; 4]| {
        let y = (y * k).round();
        if !(0.0..h as f64).contains(&y) {
            return;
        }
        let (a, b) = (((x0 * k).round().max(0.0)) as usize, ((x1 * k).round().min(w as f64 - 1.0)).max(0.0) as usize);
        for x in a..=b.min(w.saturating_sub(1)) {
            let i = (y as usize * w + x) * 4;
            if let Some(px) = rgba.get_mut(i..i + 4) {
                blend(px, c);
            }
        }
    };
    let mut vlines: Vec<(f64, f64, f64, [u8; 4])> = Vec::new();
    let mut diamonds: Vec<(f64, f64, f64, [u8; 4])> = Vec::new();
    let fw = w as f64 / k.max(1e-9);
    let fh = h as f64 / k.max(1e-9);
    for g in guides {
        match *g {
            Guide::H(y, c) => hline(y, 0.0, fw, c),
            Guide::V(x, c) => vlines.push((x, 0.0, fh, c)),
            Guide::Rect(x0, y0, x1, y1, c) => {
                hline(y0, x0, x1, c);
                hline(y1, x0, x1, c);
                vlines.push((x0, y0, y1, c));
                vlines.push((x1, y0, y1, c));
            }
            Guide::Diamond(x, y, r, c) => diamonds.push((x, y, r, c)),
        }
    }
    for (x, y, r, c) in diamonds {
        let (cx, cy, r) = ((x * k).round(), (y * k).round(), (r * k).round().clamp(3.0, 200.0) as i64);
        if !(cx.is_finite() && cy.is_finite()) || cx.abs() > 1e6 || cy.abs() > 1e6 {
            continue;
        }
        let (cx, cy) = (cx as i64, cy as i64);
        for dy in -r..=r {
            let dx = r - dy.abs();
            for px_x in if dx == 0 { vec![cx] } else { vec![cx - dx, cx + dx] } {
                let py = cy + dy;
                if (0..w as i64).contains(&px_x) && (0..h as i64).contains(&py) {
                    let i = (py as usize * w + px_x as usize) * 4;
                    if let Some(px) = rgba.get_mut(i..i + 4) {
                        blend(px, c);
                    }
                }
            }
        }
    }
    for (x, y0, y1, c) in vlines {
        let x = (x * k).round();
        if !(0.0..w as f64).contains(&x) {
            continue;
        }
        let (a, b) = (((y0 * k).round().max(0.0)) as usize, ((y1 * k).round().min(h as f64 - 1.0)).max(0.0) as usize);
        for y in a..=b.min(h.saturating_sub(1)) {
            let i = (y * w + x as usize) * 4;
            if let Some(px) = rgba.get_mut(i..i + 4) {
                blend(px, c);
            }
        }
    }
}

// ------------------------------------------------------------------------------------------------
// Fit to music
// ------------------------------------------------------------------------------------------------

/// Longest music analysed for beats (longer music still gives its length and where it ends).
const MAX_BEAT_SECONDS: i64 = 15 * 60;
/// Below this level (−50 dBFS RMS over 50 ms) the music counts as silent.
const SILENCE_RMS: f32 = 0.003_16;

/// The audio clip a command means: `audio`, else the first selected audio clip, else the audio
/// clip that overlaps the credits most (without credits: the one at the playhead).
fn audio_clip(s: &Session, cmd: &str, p: &Value, group: Option<&Group>) -> Result<ClipId> {
    let q = s.active_sequence().ok_or(EngineError::NoSequence)?;
    let is_audio = |c: ClipId| q.find_item(c).and_then(|(t, _)| q.track(t)).is_some_and(|t| t.kind == cfa4_project::TrackKind::Audio);
    if let Some(c) = u64_p(p, "audio") {
        let c = ClipId(c);
        return if is_audio(c) { Ok(c) } else { Err(bad(cmd, format!("clip {} is not an audio clip", c.0))) };
    }
    if let Some(c) = s.state.selection.iter().copied().find(|c| is_audio(*c)) {
        return Ok(c);
    }
    // the audio clip that overlaps the credits most (or plays at the playhead)
    let (a, b) = match group {
        Some(g) => {
            let a = g.pages.first().map(|x| x.2).unwrap_or_else(|| s.playhead());
            let b = g.pages.iter().filter_map(|(c, _, _, _)| q.find_item(*c).map(|(_, it)| it.start + it.duration)).max().unwrap_or(a);
            (a, b.max(a + q.settings.frame_rate.frame_duration()))
        }
        None => {
            let t = s.playhead();
            (t, t + q.settings.frame_rate.frame_duration())
        }
    };
    q.audio_tracks
        .iter()
        .flat_map(|t| t.items.iter())
        .map(|it| (it.id, (it.start + it.duration).min(b).0 - it.start.max(a).0))
        .filter(|(_, overlap)| *overlap > 0)
        .max_by_key(|(c, overlap)| (*overlap, std::cmp::Reverse(c.0)))
        .map(|(c, _)| c)
        .ok_or_else(|| bad(cmd, "select the music (an audio clip), or give `audio`"))
}

/// What the music clip is like: its length, where its sound ends, its beats (clip time).
fn music_info(s: &Session, cmd: &str, clip: ClipId) -> Result<(String, Tick, cfa4_credits::fit::Music, f64)> {
    let q = s.active_sequence().ok_or(EngineError::NoSequence)?;
    let (_, it) = q.find_item(clip).ok_or_else(|| bad(cmd, "no such clip"))?;
    let it = it.clone();
    let (dur, start, name) = (it.duration, it.start, it.name.clone());
    let sr = q.settings.sample_rate.max(1);
    let provider = s.media.provider(s.project.clone(), s.services.clone());
    if cfa4_render::SourceProvider::source(&provider, it.item).is_none() {
        return Err(bad(cmd, "the music's media is offline"));
    }
    // the music as it plays on the timeline: speed, reverse, Remix and clip effects applied
    let x0 = start.to_units_floor(i64::from(sr));
    let len = dur.to_units_floor(i64::from(sr)).max(0);
    let read = |off: i64, n: i64| -> Result<[Vec<f32>; 2]> {
        cfa4_render::audio::clip_signal(&it, x0 + off, n.max(0) as usize, sr, &provider).ok_or_else(|| bad(cmd, "the music clip has no sound"))
    };
    // where the sound ends: RMS over 50 ms windows, read in 10-second pieces
    let win = (sr / 20).max(1) as i64;
    let chunk = i64::from(sr) * 10;
    let mut last_loud: Option<i64> = None;
    let mut off = 0i64;
    while off < len {
        let n = chunk.min(len - off);
        let buf = read(off, n)?;
        let mut w0 = 0i64;
        while w0 < n {
            let w1 = (w0 + win).min(n);
            let mut sum = 0f64;
            let mut cnt = 0usize;
            for ch in &buf {
                for v in ch.get(w0 as usize..w1 as usize).unwrap_or(&[]) {
                    sum += f64::from(*v) * f64::from(*v);
                    cnt += 1;
                }
            }
            if cnt > 0 && (sum / cnt as f64).sqrt() as f32 > SILENCE_RMS {
                last_loud = Some(off + w1);
            }
            w0 = w1;
        }
        off += n;
    }
    let to_tick = |samples: i64| Tick::from_units(samples, i64::from(sr));
    let sound_end = last_loud.map(to_tick);
    // beats, as Remix finds them
    let mut beats = Vec::new();
    let mut bpm = 0.0;
    if len > 0
        && len <= MAX_BEAT_SECONDS * i64::from(sr)
        && let Ok(buf) = read(0, len)
    {
        let refs: Vec<&[f32]> = buf.iter().map(Vec::as_slice).collect();
        if let Ok(a) = cfa4_audio_dsp::remix::analyze(&refs, sr) {
            beats = a.beats.iter().map(|b| to_tick(*b)).collect();
            bpm = a.bpm;
        }
    }
    Ok((name, start, cfa4_credits::fit::Music { duration: dur, sound_end, beats }, bpm))
}

fn group_or_none(s: &Session, cmd: &str, p: &Value) -> Option<Group> {
    if u64_p(p, "clip").is_some()
        || s.state.selection.iter().any(|c| s.active_sequence().and_then(|q| q.find_item(*c)).is_some_and(|(_, it)| link_of(it).is_some()))
    {
        group_p(s, cmd, p).ok()
    } else {
        None
    }
}

/// F10-C21a: the length that ends the credits with the narration (from where they start), when
/// there is narration after their start.
fn narration_suggestion(s: &Session, group: Option<&Group>) -> Option<Value> {
    let from = group?.pages.first()?.2;
    let end = crate::credits_appear::narration_end(s)?;
    (end > from).then(|| json!({"id": "narrationEnd", "total": end.0 - from.0}))
}

/// Analyse the music and offer lengths. Changes nothing.
fn music(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "graphics.credits.music";
    let group = group_or_none(s, CMD, p);
    // without usable music the credits can still be fitted to a typed length: say so, and what
    // the credits are, instead of failing
    let found = audio_clip(s, CMD, p, group.as_ref()).and_then(|a| music_info(s, CMD, a).map(|m| (a, m)));
    let (audio, (name, start, m, bpm)) = match found {
        Ok(x) => x,
        Err(e) if group.is_some() && p.get("audio").is_none() => {
            let g = group.as_ref();
            let natural = g.and_then(|g| group_doc(CMD, g).ok()).and_then(|mut d| {
                d.fit = None;
                lay_doc(s, CMD, &d, doc_base(&d)).ok().map(|l| cfa4_credits::fit::total_length(&l).0)
            });
            let fit = g.and_then(|g| group_doc(CMD, g).ok()).and_then(|d| d.fit);
            return Ok(json!({
                "audio": Value::Null,
                "problem": e.to_string(),
                "suggestions": narration_suggestion(s, g).into_iter().collect::<Vec<_>>(),
                "credits": g.and_then(|g| g.pages.first()).map(|x| x.0.0),
                "natural": natural,
                "fit": fit,
            }));
        }
        Err(e) => return Err(e),
    };
    let mut suggestions: Vec<Value> = cfa4_credits::fit::suggestions(&m).iter().map(|x| json!(x)).collect();
    suggestions.extend(narration_suggestion(s, group.as_ref()));
    let beat = cfa4_credits::fit::beat_period(&m.beats).map(|t| t.0);
    let (natural, fit) = match &group {
        Some(g) => {
            let mut doc = group_doc(CMD, g)?;
            let fit = doc.fit.take();
            let l = lay_doc(s, CMD, &doc, doc_base(&doc))?;
            (Some(cfa4_credits::fit::total_length(&l).0), fit)
        }
        None => (None, None),
    };
    Ok(json!({
        "audio": audio.0,
        "name": name,
        "start": start.0,
        "duration": m.duration.0,
        "soundEnd": m.sound_end.map(|t| t.0),
        "bpm": if bpm > 0.0 { json!((bpm * 10.0).round() / 10.0) } else { Value::Null },
        "beat": beat,
        "beats": m.beats.len(),
        "suggestions": suggestions,
        "credits": group.as_ref().and_then(|g| g.pages.first()).map(|x| x.0.0),
        "natural": natural,
        "fit": fit,
    }))
}

/// Fit placed credits to a length – the music's, or one given – in place, as one undo step.
fn fit_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "graphics.credits.fit";
    let group = group_p(s, CMD, p)?;
    let mut doc = group_doc(CMD, &group)?;
    let off = p.get("off").and_then(Value::as_bool).unwrap_or(false);
    let mut start = None;
    if off {
        doc.fit = None;
    } else {
        let use_narration = str_p(p, "use") == Some("narrationEnd");
        let wants_music = (p.get("use").is_some() && !use_narration)
            || p.get("audio").is_some()
            || p.get("cardsOnBeat").and_then(Value::as_bool).unwrap_or(false)
            || p.get("alignToAudio").and_then(Value::as_bool).unwrap_or(false);
        let music = if wants_music || (p.get("total").is_none() && p.get("seconds").is_none()) {
            let audio = audio_clip(s, CMD, p, Some(&group))?;
            Some(music_info(s, CMD, audio)?)
        } else {
            None
        };
        let total = if let Some(t) = p.get("total").and_then(Value::as_i64) {
            Tick(t)
        } else if use_narration {
            // F10-C21a: until the narration ends, counted from where the credits start
            let from = start.or_else(|| group.pages.first().map(|x| x.2)).unwrap_or_default();
            let end = crate::credits_appear::narration_end(s).ok_or_else(|| bad(CMD, "there is no narration on the sequence"))?;
            Tick(end.0.saturating_sub(from.0))
        } else if let Some(sec) = p.get("seconds").and_then(Value::as_f64).filter(|v| v.is_finite()) {
            Tick::from_seconds_f64(sec)
        } else {
            let (_, _, m, _) = music.as_ref().ok_or_else(|| bad(CMD, "need `total`, `seconds` or music"))?;
            let want = str_p(p, "use").unwrap_or("musicLength");
            let sug = cfa4_credits::fit::suggestions(m);
            Tick(
                sug.iter()
                    .find(|x| x.id == want)
                    .ok_or_else(|| {
                        bad(CMD, format!("no `{want}` length for this music (offered: {})", sug.iter().map(|x| x.id).collect::<Vec<_>>().join(", ")))
                    })?
                    .total,
            )
        };
        if total.0 <= 0 || total.0 > 24 * 3600 * cfa4_time::TICKS_PER_SECOND {
            return Err(bad(CMD, "the length must be between one frame and 24 hours"));
        }
        let card_beat = if p.get("cardsOnBeat").and_then(Value::as_bool).unwrap_or(false) {
            let (_, _, m, _) = music.as_ref().ok_or_else(|| bad(CMD, "cards on the beat need music"))?;
            cfa4_credits::fit::beat_period(&m.beats).ok_or_else(|| bad(CMD, "no beat was found in the music"))?.0
        } else {
            0
        };
        if p.get("alignToAudio").and_then(Value::as_bool).unwrap_or(false)
            && let Some((_, st, _, _)) = &music
        {
            start = Some(*st);
        }
        // where the beats fall, counted from where the credits will start
        let credits_start = start.or_else(|| group.pages.first().map(|x| x.2)).unwrap_or_default();
        let beat_offset = match (&music, card_beat) {
            (Some((_, music_start, m, _)), period) if period > 0 => {
                m.beats.first().map(|b| (music_start.0.saturating_add(b.0).saturating_sub(credits_start.0)).rem_euclid(period)).unwrap_or(0)
            }
            _ => 0,
        };
        let name = music.as_ref().map(|m| m.0.clone()).unwrap_or_default();
        doc.fit = Some(cfa4_credits::fit::Fit { total: total.0, card_beat, music: name, beat_offset });
    }
    let (laid, report) = lay_doc_report(s, CMD, &doc, doc_base(&doc))?;
    let warnings = warnings_json(&laid);
    let manual = manual_edits(s, &group)?;
    let overrides: Overrides = baselined(s, CMD, &group_doc(CMD, &group)?, &manual);
    let label = if off { "Unfit Credits" } else { "Fit Credits to Music" };
    let out = replace_group(s, CMD, label, &group, &doc, laid, &overrides, start)?;
    let group = out.0.first().and_then(|v| v["clip"].as_u64());
    Ok(json!({"clips": out.0, "group": group, "end": out.1.0, "fit": doc.fit, "report": report, "warnings": with_appear_notes(warnings, &out.0)}))
}

fn styles(_: &mut Session, p: &Value) -> Result<Value> {
    let styling = styling_p("graphics.credits.styles", p)?;
    let (pages, contents) = styling.names();
    let mut inline: Vec<String> = styling.inline_styles.iter().map(|x| x.name.clone()).collect();
    for (b, _) in cfa4_credits::markup::builtin_inline_styles() {
        if !inline.iter().any(|n| n.eq_ignore_ascii_case(&b.name)) {
            inline.push(b.name);
        }
    }
    let starter = Styling {
        page_styles: cfa4_credits::style::builtin_page_styles(),
        content_styles: cfa4_credits::style::builtin_content_styles(),
        inline_styles: vec![cfa4_credits::markup::InlineStyle {
            name: "Gold".into(),
            font_style: Some("SemiBold".into()),
            color: Some("#d4af37".into()),
            ..Default::default()
        }],
        ..Styling::default()
    };
    Ok(json!({
        "pageStyles": pages,
        "contentStyles": contents,
        "inlineStyles": inline,
        "starter": serde_json::to_value(&starter).unwrap_or(Value::Null),
        "columns": ["Head", "Body", "Tail", "Vertical Gap", "Content Style", "Spine Position", "Page Style", "Page Runtime", "Page Gap", "Voice"],
    }))
}

// ------------------------------------------------------------------------------------------------
// Templates
// ------------------------------------------------------------------------------------------------

use cfa4_credits::template::{Category, CreditsTemplate};

/// Where user credits templates live: `<data dir>/Credits Templates` (the data directory of the
/// app's settings, or the headless engine's `--data-dir`).
fn user_templates_dir(s: &Session) -> Option<std::path::PathBuf> {
    s.prefs_path.as_ref().and_then(|p| p.parent()).or_else(|| s.export_presets.dir()).map(|d| d.join("Credits Templates"))
}

/// Every template: built in, the user's (files that fail to read are skipped) and the project's.
/// With the file each user template was read from.
fn template_library(s: &Session) -> Vec<(CreditsTemplate, Option<String>)> {
    let mut v: Vec<(CreditsTemplate, Option<String>)> = cfa4_credits::template::builtin_templates().into_iter().map(|t| (t, None)).collect();
    if let Some(dir) = user_templates_dir(s)
        && let Some(Ok(mut names)) = s.services.list_dir(&dir.to_string_lossy())
    {
        names.sort();
        let ext = format!(".{}", cfa4_credits::template::EXTENSION);
        for n in names.into_iter().filter(|n| n.to_lowercase().ends_with(&ext)).take(1_000) {
            let path = dir.join(&n).to_string_lossy().into_owned();
            // a file too large to be a template is skipped without reading it
            if s.services.file_size(&path).map_or(true, |n| n > cfa4_credits::template::MAX_TEMPLATE_BYTES as u64) {
                continue;
            }
            if let Ok(b) = s.services.read_file(&path)
                && let Ok(mut t) = CreditsTemplate::from_bytes(&b)
            {
                t.category = Category::User;
                v.push((t, Some(path)));
            }
        }
    }
    for text in &s.project.credits_templates {
        if let Ok(mut t) = CreditsTemplate::from_bytes(text.as_bytes()) {
            t.category = Category::Project;
            v.push((t, None));
        }
    }
    v
}

/// A template by id or name (case-insensitive), or a `.cfa4credtpl` path. The project's and the
/// user's come before the built-in ones of the same id.
fn find_template(s: &Session, cmd: &str, id: &str) -> Result<CreditsTemplate> {
    if id.to_lowercase().ends_with(&format!(".{}", cfa4_credits::template::EXTENSION)) {
        let b = read_file_max(cmd, id, cfa4_credits::template::MAX_TEMPLATE_BYTES as u64)?;
        return CreditsTemplate::from_bytes(&b).map_err(|e| bad(cmd, e.to_string()));
    }
    let lib = template_library(s);
    let want = id.trim().to_lowercase();
    lib.iter()
        .rev()
        .find(|(t, _)| t.id.to_lowercase() == want)
        .or_else(|| lib.iter().rev().find(|(t, _)| t.name.trim().to_lowercase() == want))
        .map(|(t, _)| t.clone())
        .ok_or_else(|| bad(cmd, format!("there is no credits template `{id}`")))
}

fn template_json(t: &CreditsTemplate, path: Option<&String>) -> Value {
    json!({
        "id": t.id,
        "name": t.name,
        "description": t.description,
        "category": t.category,
        "source": t.source,
        "license": t.license,
        "path": path,
        "pages": t.styling.page_styles.iter().map(|p| p.name.clone()).collect::<Vec<_>>(),
        "fit": t.fit,
        // F10-C17: what it is made for, its genres and the graphics templates it carries
        "kinds": t.kinds().iter().map(|k| k.id()).collect::<Vec<_>>(),
        "genres": t.genres,
        "genreNames": t.genre_names,
        "graphics": t.graphics.iter().map(|g| json!({"id": g.id, "name": g.name})).collect::<Vec<_>>(),
    })
}

/// The templates, optionally only those of a content `kind`, a `genre`, a `category` or with
/// `query` in their name or description.
fn templates_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "graphics.credits.templates";
    let kind = match str_p(p, "kind").map(str::trim).filter(|k| !k.is_empty()) {
        Some(k) => Some(cfa4_credits::template::Kind::from_id(k).ok_or_else(|| bad(CMD, format!("there is no template kind `{k}`")))?),
        None => None,
    };
    let genre = str_p(p, "genre").map(str::trim).filter(|g| !g.is_empty());
    let category = str_p(p, "category").map(str::trim).filter(|c| !c.is_empty());
    let query = str_p(p, "query").map(|q| q.trim().to_lowercase()).filter(|q| !q.is_empty());
    let list: Vec<Value> = template_library(s)
        .iter()
        .filter(|(t, _)| kind.is_none_or(|k| t.kinds().contains(&k)))
        .filter(|(t, _)| genre.is_none_or(|g| t.has_genre(g)))
        .filter(|(t, _)| {
            category.is_none_or(|c| serde_json::to_value(t.category).ok().and_then(|v| v.as_str().map(|v| v.eq_ignore_ascii_case(c))).unwrap_or(false))
        })
        .filter(|(t, _)| query.as_ref().is_none_or(|q| t.name.to_lowercase().contains(q) || t.description.to_lowercase().contains(q)))
        .map(|(t, p)| template_json(t, p.as_ref()))
        .collect();
    Ok(json!({"templates": list}))
}

/// The ten content kinds, with their English names (the GUI translates them).
fn template_kinds(_s: &mut Session, _p: &Value) -> Result<Value> {
    Ok(json!({"kinds": cfa4_credits::template::Kind::ALL.iter().map(|k| json!({"id": k.id(), "name": k.name()})).collect::<Vec<_>>()}))
}

/// One template in full, with its sample sheet as CSV.
fn template_get(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "graphics.credits.template.get";
    let id = str_p(p, "id").ok_or_else(|| bad(CMD, "need `id`"))?;
    let t = find_template(s, CMD, id)?;
    Ok(json!({"template": serde_json::to_value(&t).unwrap_or(Value::Null), "sampleCsv": t.sample_csv()}))
}

/// Save a template: from placed credits (`clip` or the selection: their styling, table and
/// fitting) or from `styling` (and an optional `sample` table) – to the user's templates
/// (`where: "user"`, the default), the project (`"project"`, one undo step) or a file (`to`).
///
/// F10-C17: a template made from credits keeps their structure, not their content (Q16: the
/// names become placeholders); `basedOn` starts from another template (a built-in one is
/// edited and saved under a new name, and stays as it is); `kinds` and `genres` say what it is
/// made for; the graphics templates its pages fill travel inside it.
fn template_save(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "graphics.credits.template.save";
    let name = str_p(p, "name").map(str::trim).filter(|n| !n.is_empty()).ok_or_else(|| bad(CMD, "need `name`"))?.to_string();
    let based = match str_p(p, "basedOn").map(str::trim).filter(|b| !b.is_empty()) {
        Some(id) => Some(find_template(s, CMD, id)?),
        None => None,
    };
    let mut t = CreditsTemplate {
        id: cfa4_credits::template::slug(&name),
        name: name.clone(),
        description: str_p(p, "description").map(str::to_string).or_else(|| based.as_ref().map(|b| b.description.clone())).unwrap_or_default(),
        source: str_p(p, "source").unwrap_or("").to_string(),
        license: str_p(p, "license").map(str::to_string).or_else(|| based.as_ref().map(|b| b.license.clone())).unwrap_or_default(),
        ..Default::default()
    };
    if let Some(b) = &based {
        t.styling = b.styling.clone();
        t.sample = b.sample.clone();
        t.fit = b.fit.clone();
        t.kinds = b.kinds.clone();
        t.genres = b.genres.clone();
        t.genre_names = b.genre_names.clone();
        t.graphics = b.graphics.clone();
        if t.source.is_empty() {
            t.source = format!("based on {}", b.name);
        }
    }
    let mut base: Option<std::path::PathBuf> = None;
    if let Some(from) = p.get("from").filter(|f| f.is_object()) {
        // a spreadsheet with its styling or template, as the Credits window has them
        let (doc, _, b) = doc_p(s, CMD, from)?;
        base = b;
        t.sample = cfa4_credits::template::sample_from_table(&doc.table, &doc.styling);
        t.styling = doc.styling;
        t.fit = doc.fit;
    } else if p.get("styling").is_some_and(|v| !v.is_null()) {
        t.styling = styling_p(CMD, p)?;
        if let Some(rows) = p.get("sample").and_then(Value::as_array) {
            t.sample = rows
                .iter()
                .take(1_000)
                .filter_map(Value::as_array)
                .map(|r| r.iter().take(256).map(|c| c.as_str().unwrap_or("").to_string()).collect())
                .collect();
        }
    } else if based.is_none() {
        let doc = group_doc(CMD, &group_p(s, CMD, p)?)?;
        base = doc_base(&doc);
        t.sample = cfa4_credits::template::sample_from_table(&doc.table, &doc.styling);
        t.styling = doc.styling;
        t.fit = doc.fit;
    }
    if let Some(kinds) = p.get("kinds").and_then(Value::as_array) {
        t.kinds = Vec::new();
        for k in kinds.iter().take(16) {
            let id = k.as_str().unwrap_or("");
            let kind = cfa4_credits::template::Kind::from_id(id).ok_or_else(|| bad(CMD, format!("there is no template kind `{id}`")))?;
            t.kinds.push(kind.id().to_string());
        }
    }
    if let Some(genres) = p.get("genres").and_then(Value::as_array) {
        t.genres = genres.iter().take(32).filter_map(Value::as_str).map(|g| g.trim().to_string()).filter(|g| !g.is_empty()).collect();
    }
    // the names of the user's own genres travel with the template
    let carried = t.genre_names.clone();
    t.genre_names = t
        .genres
        .iter()
        .filter(|g| !cfa4_credits::genre::is_builtin(g))
        .filter_map(|g| s.prefs.credits_genres.name_of(g, &carried).map(|name| cfa4_credits::genre::Genre { id: g.clone(), name }))
        .collect();
    if t.id.starts_with("cfa4-") {
        t.id = format!("user-{}", t.id);
    }
    // a background picture or video is named where it was found, so the template finds it from
    // any spreadsheet
    absolute_backgrounds(&mut t.styling, base.as_deref());
    carry_graphics(s, &mut t, base.as_deref());
    let place = str_p(p, "where").unwrap_or(if p.get("to").is_some() { "file" } else { "user" });
    store_template(s, CMD, t, place, str_p(p, "to"))
}

/// Keep `t` in the user's templates, the project (one undo step) or a file (`to`).
fn store_template(s: &mut Session, cmd: &str, mut t: CreditsTemplate, place: &str, to: Option<&str>) -> Result<Value> {
    match place {
        "project" => {
            t.category = Category::Project;
            let text = t.to_json();
            let id = t.id.clone();
            s.edit("Save Credits Template", move |pr, _| {
                pr.credits_templates.retain(|x| CreditsTemplate::from_bytes(x.as_bytes()).map(|o| o.id != id).unwrap_or(true));
                pr.credits_templates.push(text);
                Ok(())
            })?;
            Ok(json!({"id": t.id, "category": "project"}))
        }
        "user" | "file" => {
            let path = match to {
                Some(to) => to.to_string(),
                None => {
                    let dir = user_templates_dir(s).ok_or_else(|| bad(cmd, "there is no data directory for user templates (give `to`)"))?;
                    std::fs::create_dir_all(&dir).map_err(|e| EngineError::Other(format!("{}: {e}", dir.display())))?;
                    dir.join(format!("{}.{}", t.id, cfa4_credits::template::EXTENSION)).to_string_lossy().into_owned()
                }
            };
            t.category = Category::User;
            s.services.write_file(&path, t.to_json().as_bytes()).map_err(|e| EngineError::Other(format!("{path}: {e}")))?;
            Ok(json!({"id": t.id, "category": "user", "path": path}))
        }
        other => Err(bad(cmd, format!("`where` is user, project or file, not `{other}`"))),
    }
}

/// The graphics templates `t`'s title, chapter and lower-third pages fill go inside it (the
/// built-in ones are in every CFA4 and stay named); each page then names its graphic by id.
fn carry_graphics(s: &Session, t: &mut CreditsTemplate, base: Option<&std::path::Path>) {
    for ps in &mut t.styling.page_styles {
        let key = ps.template.trim().to_string();
        if !ps.behaviour.uses_template() || key.is_empty() || cfa4_credits::scene::builtin_template(&key).is_some() {
            continue;
        }
        if let Some(g) = t.graphics.iter().find(|g| g.id == key) {
            ps.template = g.id.clone();
            continue;
        }
        let local = key.to_ascii_lowercase().ends_with(".fcgt").then(|| picture_path(base, &key)).flatten();
        let found = match local {
            Some(path) => crate::graphic_templates::find_template(s, &path.to_string_lossy()),
            None => crate::graphic_templates::find_template(s, &key),
        };
        let Ok(e) = found else { continue };
        let mut g = e.template;
        if !g.id.starts_with("user:") && !g.id.starts_with("builtin:") {
            g.id = format!("user:{}", cfa4_project::gtemplate::slug(&g.name));
        }
        ps.template = g.id.clone();
        if !t.graphics.iter().any(|x| x.id == g.id) && t.graphics.len() < cfa4_credits::template::MAX_GRAPHICS {
            t.graphics.push(g);
        }
    }
    // only what the pages still use
    let used: Vec<String> = t.styling.page_styles.iter().map(|p| p.template.trim().to_string()).collect();
    t.graphics.retain(|g| used.contains(&g.id));
}

/// The graphics templates `t` carries that are not installed here are installed among the
/// user's graphics templates (so placed credits find them again later). Without a data
/// directory nothing is written; the pages then fall back to their built-in graphic.
fn install_carried_graphics(s: &Session, t: &CreditsTemplate) {
    let Some(dir) = crate::graphic_templates::user_templates_dir(s) else { return };
    for g in &t.graphics {
        if crate::graphic_templates::find_template(s, &g.id).is_ok() {
            continue;
        }
        if std::fs::create_dir_all(&dir).is_err() {
            return;
        }
        let stem = cfa4_project::gtemplate::slug(&g.name);
        let ext = cfa4_project::gtemplate::TEMPLATE_EXTENSION;
        // never over another file of the same name
        let path = (1..100).map(|n| if n == 1 { dir.join(format!("{stem}.{ext}")) } else { dir.join(format!("{stem}-{n}.{ext}")) }).find(|p| !p.exists());
        if let Some(path) = path {
            let _ = s.services.write_file(&path.to_string_lossy(), g.to_json().as_bytes());
        }
    }
}

/// Write any template (a built-in one too) to a `.cfa4credtpl` file, to give to someone or keep.
fn template_export(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "graphics.credits.template.export";
    let id = str_p(p, "id").ok_or_else(|| bad(CMD, "need `id`"))?;
    let to = str_p(p, "to").ok_or_else(|| bad(CMD, "need `to` (the .cfa4credtpl file to write)"))?.to_string();
    let mut t = find_template(s, CMD, id)?;
    // a copy of a built-in template is the user's: it must not hide the built-in one
    if t.id.starts_with("cfa4-") {
        t.id = format!("user-{}", t.id);
    }
    t.category = Category::User;
    s.services.write_file(&to, t.to_json().as_bytes()).map_err(|e| EngineError::Other(format!("{to}: {e}")))?;
    Ok(json!({"id": t.id, "path": to}))
}

/// Take a `.cfa4credtpl` file among the user's templates (default) or the project's; the
/// graphics templates it carries are installed where missing.
fn template_import(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "graphics.credits.template.import";
    let path = str_p(p, "path").ok_or_else(|| bad(CMD, "need `path`"))?;
    let b = read_file_max(CMD, path, cfa4_credits::template::MAX_TEMPLATE_BYTES as u64)?;
    let mut t = CreditsTemplate::from_bytes(&b).map_err(|e| bad(CMD, e.to_string()))?;
    t.id = cfa4_credits::template::slug(if t.id.trim().is_empty() { &t.name } else { &t.id });
    if t.id.starts_with("cfa4-") {
        t.id = format!("user-{}", t.id);
    }
    install_carried_graphics(s, &t);
    let place = str_p(p, "where").unwrap_or("user");
    if place == "file" {
        return Err(bad(CMD, "`where` is user or project"));
    }
    store_template(s, CMD, t, place, None)
}

// F10-C17: film genres (built in, the user's own; Q17)

fn genre_names_carried(s: &Session) -> Vec<cfa4_credits::genre::Genre> {
    template_library(s).into_iter().flat_map(|(t, _)| t.genre_names).collect()
}

/// Every genre: built in (hidden ones marked), the user's own and those templates carry.
fn genres_cmd(s: &mut Session, _p: &Value) -> Result<Value> {
    let carried = genre_names_carried(s);
    Ok(json!({"genres": s.prefs.credits_genres.list(&carried)}))
}

fn edit_genres<T>(s: &mut Session, cmd: &str, f: impl FnOnce(&mut cfa4_credits::genre::GenrePrefs) -> std::result::Result<T, String>) -> Result<T> {
    let mut prefs = s.prefs.clone();
    let out = f(&mut prefs.credits_genres).map_err(|m| bad(cmd, m))?;
    s.set_prefs(prefs).map_err(|e| EngineError::Other(format!("preferences: {e}")))?;
    Ok(out)
}

fn genre_add(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "graphics.credits.genre.add";
    let name = str_p(p, "name").ok_or_else(|| bad(CMD, "need `name`"))?.to_string();
    let id = edit_genres(s, CMD, |g| g.add(&name))?;
    Ok(json!({"id": id}))
}

fn genre_rename(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "graphics.credits.genre.rename";
    let id = str_p(p, "id").ok_or_else(|| bad(CMD, "need `id`"))?.to_string();
    let name = str_p(p, "name").ok_or_else(|| bad(CMD, "need `name`"))?.to_string();
    edit_genres(s, CMD, |g| g.rename(&id, &name))?;
    Ok(json!({"id": id}))
}

/// Delete a genre of the user's own, or hide a built-in one (`show: true` shows it again).
fn genre_remove(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "graphics.credits.genre.remove";
    let id = str_p(p, "id").ok_or_else(|| bad(CMD, "need `id`"))?.to_string();
    if p.get("show").and_then(Value::as_bool).unwrap_or(false) {
        edit_genres(s, CMD, |g| {
            g.show(&id);
            Ok(())
        })?;
        return Ok(json!({"id": id, "hidden": false}));
    }
    let builtin = edit_genres(s, CMD, |g| g.remove(&id))?;
    Ok(json!({"id": id, "hidden": builtin, "deleted": !builtin}))
}

/// Background files of `styling` named relative to `base` become absolute where they exist.
fn absolute_backgrounds(styling: &mut Styling, base: Option<&std::path::Path>) {
    for ps in &mut styling.page_styles {
        let bg = &mut ps.background;
        if matches!(bg.kind, cfa4_credits::BackgroundKind::Image | cfa4_credits::BackgroundKind::Video)
            && !std::path::Path::new(bg.file.trim()).is_absolute()
            && let Some(p) = picture_path(base, &bg.file)
        {
            bg.file = std::fs::canonicalize(&p).unwrap_or(p).to_string_lossy().into_owned();
        }
    }
}

/// Delete a user or project template (built-in ones stay).
fn template_delete(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "graphics.credits.template.delete";
    let id = str_p(p, "id").ok_or_else(|| bad(CMD, "need `id`"))?.to_string();
    let lib = template_library(s);
    let (t, path) = lib.iter().rev().find(|(t, _)| t.id == id).ok_or_else(|| bad(CMD, format!("there is no credits template `{id}`")))?;
    match t.category {
        Category::Builtin => Err(bad(CMD, "built-in templates cannot be deleted")),
        Category::User => {
            let path = path.clone().ok_or_else(|| bad(CMD, "the template has no file"))?;
            std::fs::remove_file(&path).map_err(|e| EngineError::Other(format!("{path}: {e}")))?;
            Ok(json!({"deleted": id}))
        }
        Category::Project => {
            s.edit("Delete Credits Template", move |pr, _| {
                pr.credits_templates.retain(|x| CreditsTemplate::from_bytes(x.as_bytes()).map(|o| o.id != id).unwrap_or(true));
                Ok(())
            })?;
            Ok(json!({"deleted": str_p(p, "id")}))
        }
    }
}

/// Give placed credits a template's look: its styling (and fitting, unless they are fitted
/// already), keeping their rows and hand edits; one undo step.
fn template_apply(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "graphics.credits.template.apply";
    let id = str_p(p, "id").ok_or_else(|| bad(CMD, "need `id`"))?;
    let t = find_template(s, CMD, id)?;
    install_carried_graphics(s, &t);
    let group = group_p(s, CMD, p)?;
    let old = group_doc(CMD, &group)?;
    let mut doc = old.clone();
    doc.styling = t.styling.clone();
    if doc.fit.is_none() {
        doc.fit = t.fit.clone();
    }
    let laid = lay_doc(s, CMD, &doc, doc_base(&doc))?;
    let warnings = warnings_json(&laid);
    let manual = manual_edits(s, &group)?;
    let mut overrides = baselined(s, CMD, &old, &manual);
    // a template can change the blocks' (default) style, and with it their keys: follow each
    // block by its place in the sheet, which a new look does not change
    if let (Ok(a), Ok(b)) = (old.credits(), doc.credits()) {
        let (from, to) = (cfa4_credits::layout::block_prefixes(&a), cfa4_credits::layout::block_prefixes(&b));
        if from.len() == to.len() {
            for (k, _, _) in &mut overrides {
                let (prefix, rest) = k.split_once('/').unwrap_or((k.as_str(), ""));
                if let Some(i) = from.iter().position(|x| x == prefix)
                    && let Some(new) = to.get(i)
                {
                    *k = format!("{new}/{rest}");
                }
            }
        }
    }
    let out = replace_group(s, CMD, "Apply Credits Template", &group, &doc, laid, &overrides, None)?;
    let group = out.0.first().and_then(|v| v["clip"].as_u64());
    Ok(json!({"clips": out.0, "group": group, "end": out.1.0, "template": t.id, "warnings": with_appear_notes(warnings, &out.0)}))
}

/// Write a template's sample sheet as a CSV file to start new credits from.
fn template_sheet(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "graphics.credits.template.newSheet";
    let id = str_p(p, "id").ok_or_else(|| bad(CMD, "need `id`"))?;
    let to = str_p(p, "to").ok_or_else(|| bad(CMD, "need `to` (the .csv file to write)"))?.to_string();
    let t = find_template(s, CMD, id)?;
    install_carried_graphics(s, &t);
    s.services.write_file(&to, t.sample_csv().as_bytes()).map_err(|e| EngineError::Other(format!("{to}: {e}")))?;
    Ok(json!({"path": to, "rows": t.sample.len()}))
}

pub fn commands() -> Vec<CommandSpec> {
    const P: &str = r#"{"path":str (.csv, .tsv, .xlsx, .ods, .cfa4credits)?,"sheet":name|number (a worksheet of an .xlsx / .ods; default the first)?,"pictureDir":str (folder of {{Pic file}} pictures; default the spreadsheet's folder)?,"csv":str (the table as text)?,"styling":object|JSON text|path of a .json?,"template":id|name|path (its styling and fitting; `styling` wins)?,"time":ticks?,"track":index?}"#;
    vec![
        CommandSpec {
            id: "graphics.credits.import",
            label: "Import Credits Spreadsheet…",
            menu: &["Graphics and Titles"],
            shortcut: None,
            params: P,
            enabled: has_seq,
            run: import,
            journal: true,
        },
        CommandSpec {
            id: "graphics.credits.preview",
            label: "Preview Credits",
            menu: &[],
            shortcut: None,
            params: r#"as graphics.credits.import, or {"clip":id (a credits page)} for placed credits"#,
            enabled: has_seq,
            run: preview,
            journal: false,
        },
        CommandSpec {
            id: "graphics.credits.thumbnail",
            label: "Credits Page Picture",
            menu: &[],
            shortcut: None,
            params: r#"as graphics.credits.preview, plus {"page":index=0,"at":0..1=0.5 (moment in the page),"width":px=480}"#,
            enabled: has_seq,
            run: thumbnail,
            journal: false,
        },
        CommandSpec {
            id: "graphics.credits.validate",
            label: "Check Credits",
            menu: &[],
            shortcut: None,
            params: r#"as graphics.credits.preview, or {"clip":id?} for placed credits (default the selection) → {errors, warnings, infos, issues:[{code, severity, page?, row?, values, message}]}"#,
            enabled: has_seq,
            run: validate_cmd,
            journal: false,
        },
        CommandSpec {
            id: "graphics.credits.music",
            label: "Analyse Music for Credits",
            menu: &[],
            shortcut: None,
            params: r#"{"audio":clip? (default: the selected audio clip, else the one under the credits),"clip":credits page?} → {audio, name, start, duration, soundEnd, bpm, beat, beats, suggestions:[{id: musicLength|soundEnd|lastBar, total}], natural, fit}; changes nothing"#,
            enabled: has_seq,
            run: music,
            journal: false,
        },
        CommandSpec {
            id: "graphics.credits.fit",
            label: "Fit Credits to Music…",
            menu: &["Graphics and Titles"],
            shortcut: None,
            params: r#"{"clip":credits page?,"total":ticks?|"seconds":n?|"use":"musicLength|soundEnd|lastBar"="musicLength","audio":clip?,"cardsOnBeat":bool=false,"alignToAudio":bool=false,"off":bool=false}"#,
            enabled: has_credits_selection,
            run: fit_cmd,
            journal: true,
        },
        CommandSpec {
            id: "graphics.credits.select",
            label: "Select Entire Credits",
            menu: &[],
            shortcut: None,
            params: r#"{"clip":id? (a credits page; default the selection)} → {group, clip, pages, selection:[id]} (every page with its backgrounds and pictures)"#,
            enabled: has_credits_selection,
            run: select,
            journal: true,
        },
        CommandSpec {
            id: "graphics.credits.save",
            label: "Save Credits File…",
            menu: &[],
            shortcut: None,
            params: r#"{"to":path (.cfa4credits),"clip":id? (a page of placed credits; default the selection),"from":{import parameters}? (save a spreadsheet instead)}"#,
            enabled: has_seq,
            run: save,
            journal: false,
        },
        CommandSpec {
            id: "graphics.credits.diff",
            label: "Compare Credits with Spreadsheet",
            menu: &[],
            shortcut: None,
            params: r#"{"clip":id? (a page of the credits; default the selection),"source":path? (the spreadsheet's new place)}"#,
            enabled: has_credits_selection,
            run: diff_cmd,
            journal: false,
        },
        CommandSpec {
            id: "graphics.credits.refresh",
            label: "Refresh Credits from Spreadsheet…",
            menu: &["Graphics and Titles"],
            shortcut: None,
            params: r#"{"clip":id?,"source":path?,"accept":"all"|"none"|[change id]="all","keepManual":bool=true,"styling":object|JSON text|path?}"#,
            enabled: has_credits_selection,
            run: refresh,
            journal: true,
        },
        CommandSpec {
            id: "graphics.credits.writeBack",
            label: "Write Back Edits to Spreadsheet…",
            menu: &["Graphics and Titles"],
            shortcut: None,
            params: r#"{"clip":id?,"accept":"all"|"none"|[change id]? (absent: only what would change),"toSource":bool=false}"#,
            enabled: has_credits_selection,
            run: write_back,
            journal: true,
        },
        CommandSpec {
            id: "graphics.credits.templates",
            label: "Credits Templates",
            menu: &[],
            shortcut: None,
            params: r#"{"kind":opening|closing|classic|roll|castIntro|documentary|lowerThird|chapter|animatedText|broadcast?,"genre":id?,"category":"builtin"|"user"|"project"?,"query":str?} → {templates:[{id, name, description, category, source, license, path, pages, fit, kinds, genres, genreNames, graphics}]}"#,
            enabled: always,
            run: templates_cmd,
            journal: false,
        },
        CommandSpec {
            id: "graphics.credits.template.get",
            label: "Credits Template",
            menu: &[],
            shortcut: None,
            params: r#"{"id":id|name|.cfa4credtpl path}"#,
            enabled: always,
            run: template_get,
            journal: false,
        },
        CommandSpec {
            id: "graphics.credits.template.save",
            label: "Save Credits Template…",
            menu: &[],
            shortcut: None,
            params: r#"{"name":str,"description":str?,"license":str?,"source":str?,"where":"user"|"project"|"file"?,"to":path?,"clip":id? (placed credits; default the selection),"from":{import parameters}? (a spreadsheet with its styling or template),"styling":object|JSON|path? (instead of placed credits),"sample":[[str]]?,"basedOn":id|name|path? (start from another template),"kinds":[kind]?,"genres":[genre id]?} (names from credits become placeholders)"#,
            enabled: always,
            run: template_save,
            journal: true,
        },
        CommandSpec {
            id: "graphics.credits.template.delete",
            label: "Delete Credits Template",
            menu: &[],
            shortcut: None,
            params: r#"{"id":id}"#,
            enabled: always,
            run: template_delete,
            journal: true,
        },
        CommandSpec {
            id: "graphics.credits.template.apply",
            label: "Apply Credits Template…",
            menu: &["Graphics and Titles"],
            shortcut: None,
            params: r#"{"id":id|name|path,"clip":id? (default the selection)}"#,
            enabled: has_credits_selection,
            run: template_apply,
            journal: true,
        },
        CommandSpec {
            id: "graphics.credits.template.newSheet",
            label: "New Credits Spreadsheet from Template",
            menu: &[],
            shortcut: None,
            params: r#"{"id":id|name|path,"to":path (.csv)}"#,
            enabled: always,
            run: template_sheet,
            journal: false,
        },
        CommandSpec {
            id: "graphics.credits.template.kinds",
            label: "Credits Template Kinds",
            menu: &[],
            shortcut: None,
            params: "{} → {kinds:[{id, name}]}",
            enabled: always,
            run: template_kinds,
            journal: false,
        },
        CommandSpec {
            id: "graphics.credits.template.export",
            label: "Export Credits Template…",
            menu: &[],
            shortcut: None,
            params: r#"{"id":id|name|path,"to":path (.cfa4credtpl)}"#,
            enabled: always,
            run: template_export,
            journal: false,
        },
        CommandSpec {
            id: "graphics.credits.template.import",
            label: "Import Credits Template…",
            menu: &[],
            shortcut: None,
            params: r#"{"path":path (.cfa4credtpl),"where":"user"|"project"="user"}"#,
            enabled: always,
            run: template_import,
            journal: true,
        },
        CommandSpec {
            id: "graphics.credits.genres",
            label: "Credits Template Genres",
            menu: &[],
            shortcut: None,
            params: "{} → {genres:[{id, name, builtin, hidden}]}",
            enabled: always,
            run: genres_cmd,
            journal: false,
        },
        CommandSpec {
            id: "graphics.credits.genre.add",
            label: "Add Genre…",
            menu: &[],
            shortcut: None,
            params: r#"{"name":str} → {id}"#,
            enabled: always,
            run: genre_add,
            journal: true,
        },
        CommandSpec {
            id: "graphics.credits.genre.rename",
            label: "Rename Genre…",
            menu: &[],
            shortcut: None,
            params: r#"{"id":id (one of your own),"name":str}"#,
            enabled: always,
            run: genre_rename,
            journal: true,
        },
        CommandSpec {
            id: "graphics.credits.genre.remove",
            label: "Delete or Hide Genre",
            menu: &[],
            shortcut: None,
            params: r#"{"id":id,"show":bool=false} (your own genre is deleted, a built-in one hidden; show: true shows it again)"#,
            enabled: always,
            run: genre_remove,
            journal: true,
        },
        CommandSpec {
            id: "graphics.credits.styles",
            label: "Credits Styles",
            menu: &[],
            shortcut: None,
            params: r#"{"styling":object|JSON text|path?}"#,
            enabled: always,
            run: styles,
            journal: false,
        },
    ]
}

#[cfg(test)]
#[path = "credits_tests.rs"]
mod tests;
