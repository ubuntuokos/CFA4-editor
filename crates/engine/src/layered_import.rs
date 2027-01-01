//! Layered stills, PSD and OpenRaster (CFA4-IMAGE-INTELLIGENCE-001 K1): the merged picture or one
//! layer as a media source, and `file.import {"layered": "layers"}`, which builds a sequence with
//! one track per layer and one nested sequence per group.

use std::sync::Arc;

use cfa4_media::layered::{Document, Kind, Layer, Note, Pixels};
use cfa4_media::still::StillSource;
use cfa4_media::{MediaError, MediaInfo, MediaSource, SharedSource};
use cfa4_project::ParamValue;
use cfa4_project::effect::BLEND_MODES;
use cfa4_project::{BinId, ItemId, ItemKind, LayerRef, MediaClip, MediaRef, SequenceSettings, TrackKind};
use cfa4_render::blend::{Blend, composite, composite_at};
use cfa4_render::image::Image;
use cfa4_time::{FrameRate, Tick, TimeRange};
use serde_json::{Value, json};

use crate::{EngineError, Result, Session};

/// Most canvas pixels the reference composite builds (16 bytes each in the working image).
const MAX_COMPOSITE_PIXELS: u64 = 1 << 26;

// The report lines. They are fixed sentences: the Qt6 window translates them as they are, and the
// layer they are about goes into the entry's `location`.
const M_LINEAR: &str = "Layers are blended in linear light, so soft edges and half-transparent layers can differ from the drawing program. Import merged to match the file exactly.";
const M_NO_MERGED: &str = "The file stores no merged picture: it was built from the layers.";
const M_16_BIT: &str = "16 bits per channel were reduced to 8.";
const M_TEXT: &str = "Text came in as pixels and cannot be edited.";
const M_SMART: &str = "A smart object came in as its stored pixels.";
const M_EFFECTS: &str = "Layer effects were left out.";
const M_VECTOR_MASK: &str = "A vector mask was left out.";
const M_ADJUSTMENT: &str = "An adjustment or fill layer was left out.";
const M_UNKNOWN: &str = "Layer data that is not understood was skipped.";
const M_CLIPPED: &str = "A clipping mask was applied to the layer's transparency; moving the layer moves it away from its base.";
const M_CLIP_BASE: &str = "Clipping to a group is not supported: the layer was imported unclipped.";
const M_ADD: &str = "The svg:plus mode was imported as Linear Dodge (Add), which only approximates it.";
const M_MODE: &str = "The blend mode is not supported and was imported as Normal.";
const M_PASS: &str = "A pass-through group with less than full opacity can look different.";
const M_EMPTY: &str = "An empty layer was left out.";

/// Whether `path` names a layered still image.
pub(crate) fn is_layered(path: &str) -> bool {
    let ext = std::path::Path::new(path).extension().and_then(|e| e.to_str()).unwrap_or_default();
    ext.eq_ignore_ascii_case("psd") || ext.eq_ignore_ascii_case("ora")
}

/// `file.layeredInfo`: the layer count of each PSD / OpenRaster path, so a front end can ask how
/// to import it. Other paths are left out; a file that cannot be read counts as 0, and the import
/// then says why.
pub(crate) fn info(s: &mut Session, paths: &[&str]) -> Value {
    let files: Vec<Value> = paths
        .iter()
        .filter(|p| is_layered(p))
        .map(|p| {
            let layers = s.services.read_file(p).ok().and_then(|b| Document::open(&b).ok().map(|d| rasters(&d.layers).len())).unwrap_or(0);
            json!({"path": p, "layers": layers})
        })
        .collect();
    json!({ "files": files })
}

/// The media source of `layer` of the file `bytes`, or of its merged picture.
pub(crate) fn open(name: &str, bytes: &[u8], layer: Option<&LayerRef>) -> std::result::Result<SharedSource, MediaError> {
    let mut doc = Document::open(bytes)?;
    let pixels = match layer {
        Some(r) => {
            let all = rasters(&doc.layers);
            let e = find(&all, r).ok_or_else(|| MediaError::Offline(format!("{name}: the layer “{}” is no longer in the file", r.path.join(" / "))))?;
            clipped_pixels(&mut doc, e)?
        }
        None if doc.has_merged => doc.merged()?,
        None => build_merged(&mut doc)?,
    };
    if pixels.width == 0 || pixels.height == 0 {
        return Err(MediaError::Unsupported(format!("{name}: the layer is empty")));
    }
    let src: SharedSource = Arc::new(StillSource::from_rgba(name, pixels.width, pixels.height, pixels.data, true, bytes.len() as u64));
    Ok(src)
}

/// One raster layer of the tree with what is needed to name and clip it.
struct Entry {
    r: LayerRef,
    layer: Layer,
    /// The raster layer it is clipped to.
    base: Option<Layer>,
}

fn rasters(layers: &[Layer]) -> Vec<Entry> {
    fn walk(layers: &[Layer], prefix: &[String], out: &mut Vec<Entry>) {
        let mut base: Option<&Layer> = None;
        for l in layers {
            let mut path = prefix.to_vec();
            path.push(l.name.clone());
            match &l.kind {
                Kind::Group { layers, .. } => walk(layers, &path, out),
                Kind::Raster(_) => {
                    let index = out.iter().filter(|e| e.r.path == path).count() as u32;
                    let base = if l.clipped { base.filter(|b| matches!(b.kind, Kind::Raster(_))).cloned() } else { None };
                    out.push(Entry { r: LayerRef { id: l.id, path, index }, layer: l.clone(), base });
                }
            }
            if !l.clipped {
                base = Some(l);
            }
        }
    }
    let mut out = Vec::new();
    walk(layers, &[], &mut out);
    out
}

/// The entry `r` names. A layer known by id is never replaced by another that has its name.
fn find<'e>(all: &'e [Entry], r: &LayerRef) -> Option<&'e Entry> {
    match r.id {
        Some(id) => all.iter().find(|e| e.r.id == Some(id)),
        None => all.iter().find(|e| e.r.path == r.path && e.r.index == r.index),
    }
}

/// The layer's pixels with the alpha of its clipping base multiplied in.
fn clipped_pixels(doc: &mut Document<'_>, e: &Entry) -> std::result::Result<Pixels, MediaError> {
    let Kind::Raster(i) = e.layer.kind else { return Err(MediaError::Decode("not a pixel layer".into())) };
    let mut p = doc.layer(i)?;
    let Some(base) = &e.base else { return Ok(p) };
    let Kind::Raster(b) = base.kind else { return Ok(p) };
    let under = doc.layer(b)?;
    let width = p.width.max(1) as usize;
    for (y, row) in p.data.chunks_exact_mut(width * 4).enumerate() {
        let by = i64::from(e.layer.top) + y as i64 - i64::from(base.top);
        for (x, px) in row.chunks_exact_mut(4).enumerate() {
            let bx = i64::from(e.layer.left) + x as i64 - i64::from(base.left);
            let inside = bx >= 0 && by >= 0 && bx < i64::from(under.width) && by < i64::from(under.height);
            let a = if inside { under.data.get((by as usize * under.width as usize + bx as usize) * 4 + 3).copied().unwrap_or(0) } else { 0 };
            if let [_, _, _, alpha] = px {
                *alpha = ((u32::from(*alpha) * u32::from(a) + 127) / 255) as u8;
            }
        }
    }
    Ok(p)
}

/// The CFA4 blend mode for a PSD key or an OpenRaster operator, with a report line when it is not
/// the same thing.
fn blend_of(name: &str) -> (Blend, Option<&'static str>) {
    let mode = match name {
        "norm" | "pass" | "svg:src-over" | "svg:src-atop" => Blend::Normal,
        "diss" => Blend::Dissolve,
        "dark" | "svg:darken" => Blend::Darken,
        "mul " | "svg:multiply" => Blend::Multiply,
        "idiv" | "svg:color-burn" => Blend::ColorBurn,
        "lbrn" => Blend::LinearBurn,
        "dkCl" => Blend::DarkerColor,
        "lite" | "svg:lighten" => Blend::Lighten,
        "scrn" | "svg:screen" => Blend::Screen,
        "div " | "svg:color-dodge" => Blend::ColorDodge,
        "lddg" => Blend::LinearDodge,
        "svg:plus" => return (Blend::LinearDodge, Some(M_ADD)),
        "lgCl" => Blend::LighterColor,
        "over" | "svg:overlay" => Blend::Overlay,
        "sLit" | "svg:soft-light" => Blend::SoftLight,
        "hLit" | "svg:hard-light" => Blend::HardLight,
        "vLit" => Blend::VividLight,
        "lLit" => Blend::LinearLight,
        "pLit" => Blend::PinLight,
        "hMix" => Blend::HardMix,
        "diff" | "svg:difference" => Blend::Difference,
        "smud" => Blend::Exclusion,
        "fsub" => Blend::Subtract,
        "fdiv" => Blend::Divide,
        "hue " | "svg:hue" => Blend::Hue,
        "sat " | "svg:saturation" => Blend::Saturation,
        "colr" | "svg:color" => Blend::Color,
        "lum " | "svg:luminosity" => Blend::Luminosity,
        _ => return (Blend::Normal, Some(M_MODE)),
    };
    (mode, None)
}

/// Premultiplied linear working image of straight sRGB pixels.
fn working(p: &Pixels) -> Image {
    let lut: [f32; 256] = std::array::from_fn(|i| cfa4_color::to_linear(i as f32 / 255.0, cfa4_color::Transfer::Srgb));
    let mut out = Image::new(p.width as usize, p.height as usize);
    for (dst, src) in out.px.chunks_exact_mut(4).zip(p.data.chunks_exact(4)) {
        if let ([r, g, b, a], [sr, sg, sb, sa]) = (dst, src) {
            *a = f32::from(*sa) / 255.0;
            (*r, *g, *b) = (lut[usize::from(*sr)] * *a, lut[usize::from(*sg)] * *a, lut[usize::from(*sb)] * *a);
        }
    }
    out
}

fn canvas(width: u32, height: u32) -> std::result::Result<Image, MediaError> {
    let image = Image::new(width as usize, height as usize);
    if image.w == width as usize && image.h == height as usize {
        Ok(image)
    } else {
        Err(MediaError::Unsupported(format!("not enough memory for a {width} × {height} picture")))
    }
}

/// The merged picture of a file that stores none.
pub(crate) fn build_merged(doc: &mut Document<'_>) -> std::result::Result<Pixels, MediaError> {
    let (width, height) = (doc.width, doc.height);
    if u64::from(width) * u64::from(height) > MAX_COMPOSITE_PIXELS {
        return Err(MediaError::Unsupported(format!("{width} × {height} is too large to build from layers; import the layers instead")));
    }
    let mut out = canvas(width, height)?;
    let all = rasters(&doc.layers);
    let layers = doc.layers.clone();
    draw(doc, &all, &layers, &[], &mut out, 1.0)?;
    Ok(Pixels { width, height, data: out.to_rgba8() })
}

fn draw(doc: &mut Document<'_>, all: &[Entry], layers: &[Layer], prefix: &[String], out: &mut Image, mul: f32) -> std::result::Result<(), MediaError> {
    let mut base_visible = true;
    let mut seen = std::collections::HashMap::<String, u32>::new();
    for l in layers {
        if !l.clipped {
            base_visible = l.visible;
        }
        let mut path = prefix.to_vec();
        path.push(l.name.clone());
        let nth = match l.kind {
            Kind::Raster(_) => {
                let n = seen.entry(l.name.clone()).or_default();
                *n += 1;
                *n - 1
            }
            Kind::Group { .. } => 0,
        };
        if !l.visible || (l.clipped && !base_visible) {
            continue;
        }
        let (mode, _) = blend_of(&l.blend);
        match &l.kind {
            Kind::Raster(i) => {
                // by raster index first: names need not be unique
                let Some(e) = all.iter().find(|e| e.layer.kind == Kind::Raster(*i)) else { continue };
                debug_assert!(e.r.path == path || nth > 0);
                let p = clipped_pixels(doc, e)?;
                let (x, y) = (i64::from(l.left), i64::from(l.top));
                let cut = crop(&p, x, y, out.w, out.h);
                if let Some((cut, x, y)) = cut {
                    composite_at(out, &working(&cut), x, y, l.opacity * mul, mode);
                }
            }
            Kind::Group { layers, pass_through: true } => draw(doc, all, layers, &path, out, mul * l.opacity)?,
            Kind::Group { layers, .. } => {
                let mut group = canvas(out.w as u32, out.h as u32)?;
                draw(doc, all, layers, &path, &mut group, 1.0)?;
                composite(out, &group, l.opacity * mul, mode);
            }
        }
    }
    Ok(())
}

/// The part of `p`, placed at (`x`, `y`), that lies on a `w` × `h` canvas, with its new place.
fn crop(p: &Pixels, x: i64, y: i64, w: usize, h: usize) -> Option<(Pixels, usize, usize)> {
    let (x0, y0) = (x.max(0), y.max(0));
    let x1 = (x + i64::from(p.width)).min(w as i64);
    let y1 = (y + i64::from(p.height)).min(h as i64);
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    let (cw, ch) = ((x1 - x0) as usize, (y1 - y0) as usize);
    let mut data = Vec::with_capacity(cw * ch * 4);
    for row in 0..ch {
        let start = ((y0 - y) as usize + row) * p.width as usize + (x0 - x) as usize;
        data.extend_from_slice(p.data.get(start * 4..(start + cw) * 4)?);
    }
    Some((Pixels { width: cw as u32, height: ch as u32, data }, x0 as usize, y0 as usize))
}

/// Report entries in the shape of the interchange importers', one per message and place.
#[derive(Default)]
struct Report(Vec<(&'static str, &'static str, Option<String>, u32)>);

impl Report {
    fn add(&mut self, class: &'static str, message: &'static str, location: Option<String>) {
        match self.0.iter_mut().find(|e| e.1 == message && e.2 == location) {
            Some(e) => e.3 = e.3.saturating_add(1),
            None => self.0.push((class, message, location, 1)),
        }
    }

    fn notes(&mut self, notes: &[Note], location: Option<&str>) {
        for n in notes {
            let (class, message, extra) = match n {
                Note::Text => ("converted", M_TEXT, None),
                Note::SmartObject => ("converted", M_SMART, None),
                Note::LayerEffects => ("unsupported", M_EFFECTS, None),
                Note::VectorMask => ("unsupported", M_VECTOR_MASK, None),
                Note::Adjustment(k) => ("unsupported", M_ADJUSTMENT, Some(k)),
                Note::UnknownKey(k) => ("skipped", M_UNKNOWN, Some(k)),
                Note::SixteenBit => ("converted", M_16_BIT, None),
                Note::NoMerged => ("converted", M_NO_MERGED, None),
            };
            let location = match (location, extra) {
                (Some(l), Some(k)) => Some(format!("{l} ({k})")),
                (Some(l), None) => Some(l.to_string()),
                (None, k) => k.cloned(),
            };
            self.add(class, message, location);
        }
    }

    fn document(&self, sequences: &[ItemId]) -> Value {
        let entries: Vec<Value> = self
            .0
            .iter()
            .map(|(class, message, location, count)| {
                json!({"level": "warning", "class": class, "message": message, "location": location, "count": count, "target": Value::Null})
            })
            .collect();
        json!({"format": "layered", "sequences": sequences.iter().map(|i| i.0).collect::<Vec<_>>(), "reportEntries": entries})
    }
}

/// The report of a merged import; None when there is nothing to say.
pub(crate) fn merged_report(bytes: &[u8]) -> Option<Value> {
    let doc = Document::open(bytes).ok()?;
    let mut report = Report::default();
    // the merged picture already shows what the layers do; only how it was read is reported
    report.notes(&doc.notes, None);
    (!report.0.is_empty()).then(|| report.document(&[]))
}

/// A layer (or group) of one sequence of the plan.
struct PlanClip {
    content: Content,
    name: String,
    visible: bool,
    opacity: f32,
    blend: Blend,
}

enum Content {
    Layer { info: Box<MediaInfo>, r: LayerRef, src: SharedSource, centre: (f64, f64) },
    Group(Vec<PlanClip>),
}

struct Planner<'d, 'a> {
    doc: &'d mut Document<'a>,
    all: Vec<Entry>,
    name: String,
    file_size: u64,
    still_rate: FrameRate,
    report: Report,
}

impl Planner<'_, '_> {
    /// The clips of one sequence, bottom first. A pass-through group's layers join their parent.
    fn plan(&mut self, layers: &[Layer], prefix: &[String], mul: f32, shown: bool, out: &mut Vec<PlanClip>) -> Result<()> {
        let mut base_visible = true;
        for l in layers {
            if !l.clipped {
                base_visible = l.visible;
            }
            let mut path = prefix.to_vec();
            path.push(l.name.clone());
            let location = path.join(" / ");
            self.report.notes(&l.notes, Some(&location));
            let visible = shown && l.visible && (!l.clipped || base_visible);
            let (blend, note) = blend_of(&l.blend);
            if let Some(m) = note {
                self.report.add("converted", m, Some(location.clone()));
            }
            match &l.kind {
                Kind::Group { layers, pass_through: true } => {
                    if l.opacity < 1.0 {
                        self.report.add("converted", M_PASS, Some(location));
                    }
                    self.plan(layers, &path, mul * l.opacity, visible, out)?;
                }
                Kind::Group { layers, .. } => {
                    let mut clips = Vec::new();
                    self.plan(layers, &path, 1.0, true, &mut clips)?;
                    out.push(PlanClip { content: Content::Group(clips), name: l.name.clone(), visible, opacity: l.opacity * mul, blend });
                }
                Kind::Raster(i) => {
                    if l.width == 0 || l.height == 0 {
                        self.report.add("skipped", M_EMPTY, Some(location));
                        continue;
                    }
                    let Some(e) = self.all.iter().find(|e| e.layer.kind == Kind::Raster(*i)) else { continue };
                    if l.clipped {
                        let m = if e.base.is_some() { M_CLIPPED } else { M_CLIP_BASE };
                        self.report.add("converted", m, Some(location.clone()));
                    }
                    let p = clipped_pixels(self.doc, e).map_err(|err| EngineError::Other(format!("{}: {location}: {err}", self.name)))?;
                    let name = if l.name.is_empty() { self.name.clone() } else { l.name.clone() };
                    let still = StillSource::from_rgba(&self.name, p.width, p.height, p.data, true, self.file_size);
                    let mut info = still.info().clone();
                    info.name = name.clone();
                    if let Some(v) = info.video.as_mut() {
                        v.frame_rate = self.still_rate;
                    }
                    let centre = (f64::from(l.left) + f64::from(p.width) / 2.0, f64::from(l.top) + f64::from(p.height) / 2.0);
                    let content = Content::Layer { info: Box::new(info), r: e.r.clone(), src: Arc::new(still), centre };
                    out.push(PlanClip { content, name, visible, opacity: l.opacity * mul, blend });
                }
            }
        }
        Ok(())
    }
}

struct Builder {
    path: String,
    settings: SequenceSettings,
    duration: Tick,
    bin: BinId,
    identity: cfa4_project::MediaIdentity,
    label: cfa4_project::Label,
    sources: Vec<(ItemId, SharedSource)>,
    items: Vec<ItemId>,
}

impl Builder {
    fn sequence(&mut self, p: &mut cfa4_project::Project, name: &str, clips: Vec<PlanClip>) -> Result<ItemId> {
        let id = p.new_sequence(name, self.settings.clone(), clips.len().max(1), 1, Some(self.bin));
        let rate = self.settings.frame_rate;
        let frame = (self.settings.width, self.settings.height);
        for (track, c) in clips.into_iter().enumerate() {
            let (item, size, centre) = match c.content {
                Content::Layer { info, r, src, centre } => {
                    let size = info.video.as_ref().map_or(frame, |v| (v.width, v.height));
                    let interpret = cfa4_project::Interpretation { layer: Some(r), ..Default::default() };
                    let media = MediaClip {
                        media: MediaRef::File { path: self.path.clone() },
                        info: *info,
                        interpret,
                        mark_in: None,
                        mark_out: None,
                        markers: vec![],
                        offline: false,
                        proxy: None,
                        proxy_source: None,
                        identity: Some(self.identity),
                    };
                    let item = p.add_item(&c.name, self.label, ItemKind::Media(media), Some(self.bin));
                    self.sources.push((item, src));
                    self.items.push(item);
                    (item, size, Some(centre))
                }
                Content::Group(children) => (self.sequence(p, &c.name, children)?, frame, None),
            };
            let mut clip = p
                .make_track_item(item, TrackKind::Video, Tick::ZERO, TimeRange::new(Tick::ZERO, self.duration), rate)
                .ok_or_else(|| EngineError::Other(format!("{name}: a layer clip could not be made")))?;
            clip.enabled = c.visible;
            if let Some((x, y)) = centre
                && let Some(pos) = clip.effect_mut("motion").and_then(|m| m.params.get_mut("position"))
            {
                pos.value = ParamValue::Vec2(cfa4_geom::Vec2::new(x, y));
            }
            if let Some(o) = clip.effect_mut("opacity") {
                if let Some(v) = o.params.get_mut("opacity") {
                    v.value = ParamValue::Float(f64::from(c.opacity.clamp(0.0, 1.0)) * 100.0);
                }
                if let Some(v) = o.params.get_mut("blend") {
                    let index = c.blend.index();
                    debug_assert!((index as usize) < BLEND_MODES.len());
                    v.value = ParamValue::Choice(index);
                }
            }
            for e in &mut clip.effects {
                cfa4_project::resolve_auto_points(e, frame, size);
            }
            let seq = p.sequence_mut(id).ok_or(EngineError::NoSequence)?;
            if let Some(t) = seq.video_tracks.get_mut(track) {
                t.items.push(clip.into());
            }
        }
        Ok(id)
    }
}

/// `file.import {"layered": "layers"}` for one file: returns its report document.
pub(crate) fn import_layers(s: &mut Session, path: &str, bin: Option<BinId>) -> Result<Value> {
    let name = std::path::Path::new(path).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| path.to_string());
    let fail = |e: MediaError| EngineError::Other(format!("{path}: {e}"));
    let bytes = s.services.read_file(path).map_err(|e| EngineError::Other(format!("{path}: {e}")))?;
    let identity = crate::relink::identity_of_bytes(&bytes);
    let mut doc = Document::open(&bytes).map_err(fail)?;
    cfa4_project::validate_frame_size(doc.width, doc.height).map_err(EngineError::Other)?;

    let rate = s.sequence_rate();
    let still_rate = crate::settings::timebase_rate(&s.prefs.media.indeterminate_timebase);
    let all = rasters(&doc.layers);
    let layers = doc.layers.clone();
    let mut report = Report::default();
    report.notes(&doc.notes.iter().filter(|n| **n != Note::NoMerged).cloned().collect::<Vec<_>>(), None);
    report.add("converted", M_LINEAR, None);
    let (width, height) = (doc.width, doc.height);
    let mut planner = Planner { doc: &mut doc, all, name: name.clone(), file_size: bytes.len() as u64, still_rate, report };
    let mut clips = Vec::new();
    planner.plan(&layers, &[], 1.0, true, &mut clips)?;
    let report = planner.report;
    if clips.is_empty() {
        return Err(EngineError::Other(format!("{path}: the file has no layers with pixels; import it merged")));
    }

    let settings = SequenceSettings { width, height, frame_rate: rate, preset: format!("{width}x{height} {}", rate.label()), ..Default::default() };
    settings.validate().map_err(EngineError::Other)?;
    let duration = s.prefs.timeline.still_duration(rate);
    let label = s.prefs.labels.for_media(cfa4_media::MediaKind::Still, true, false);
    s.media.allow(path);
    let (root, sources, items) = s.edit(&format!("Import {name}"), |p, st| {
        let folder = p.add_bin(&name, bin);
        let mut b = Builder { path: path.to_string(), settings, duration, bin: folder, identity, label, sources: Vec::new(), items: Vec::new() };
        let root = b.sequence(p, &name, clips)?;
        st.active_sequence = Some(root);
        if !st.open_sequences.contains(&root) {
            st.open_sequences.push(root);
        }
        Ok((root, b.sources, b.items))
    })?;
    for (item, src) in sources {
        if let Some(m) = s.project.item(item).and_then(|i| i.as_media()) {
            s.media.insert_keyed(item, crate::media_pool::media_key(m, s.project.settings.still_icc), src);
        }
    }
    s.events.push(crate::Event::OpenSequence(root));
    let mut out = report.document(&[root]);
    out["items"] = json!(items.iter().map(|i| i.0).collect::<Vec<_>>());
    Ok(out)
}
