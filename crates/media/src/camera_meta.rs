//! Camera recording metadata that says how a file was shot, beyond the CICP codes of the stream
//! (CFA4-PROFESSIONAL-COLOR-SUITE-001 C3). The first vendor is Sony: the `NonRealTimeMeta` XML of
//! XAVC clips, embedded in MP4 (a top-level `meta` box with handler `nrtm`) or in MXF.
//!
//! The result is only a *suggestion* for Interpret Footage: an unknown, missing or contradictory
//! value gives none, and nothing is applied by itself. The file is untrusted: every read is
//! bounded, and anything unreadable simply gives no metadata.

use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::SystemTime;

use cfa4_color::ColorSpace;

/// Where a suggestion comes from, as shown to the user.
pub const SONY_SOURCE: &str = "Sony NonRealTimeMeta";

/// Largest XML document (and MP4 `meta` box) read.
const MAX_XML: u64 = 2 << 20;
const MAX_XML_NODES: u32 = 100_000;
/// Most top-level MP4 boxes walked.
const MAX_BOXES: usize = 10_000;
/// MXF: the XML is looked for in this much of the start and of the end of the file.
const MXF_HEAD: u64 = 4 << 20;
const MXF_TAIL: u64 = 8 << 20;
const CACHE_ENTRIES: usize = 256;

/// The capture gamma and primaries a Sony clip records about itself, as written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CameraColor {
    pub gamma: String,
    pub primaries: String,
}

impl CameraColor {
    /// The CFA4 colour space of the pair, or `None` when CFA4 does not know the pair (for example
    /// S-Log2 or S-Cinetone): then there is nothing to suggest.
    pub fn color_space(&self) -> Option<ColorSpace> {
        // vendors write "s-gamut3-cine", "S-Gamut3.Cine", …
        let norm = |x: &str| x.chars().filter(char::is_ascii_alphanumeric).collect::<String>().to_ascii_lowercase();
        match (norm(&self.gamma).as_str(), norm(&self.primaries).as_str()) {
            ("slog3" | "slog3cine", "sgamut3cine") => Some(ColorSpace::SLog3SGamut3Cine),
            ("slog3" | "slog3cine", "sgamut3") => Some(ColorSpace::SLog3SGamut3),
            ("rec2100hlg", "rec2020") => Some(ColorSpace::Rec2100Hlg),
            ("rec709", "rec709") => Some(ColorSpace::Rec709),
            _ => None,
        }
    }
}

type Entry = (u64, Option<SystemTime>, Option<CameraColor>);
static CACHE: LazyLock<Mutex<HashMap<PathBuf, Entry>>> = LazyLock::new(Mutex::default);

/// [`read`], remembered until the file's size or modification time changes (panels ask again on
/// every repaint).
pub fn read_cached(path: &Path) -> Option<CameraColor> {
    let meta = std::fs::metadata(path).ok()?;
    let stamp = (meta.len(), meta.modified().ok());
    if let Some((len, time, found)) = CACHE.lock().unwrap_or_else(|e| e.into_inner()).get(path)
        && (*len, *time) == stamp
    {
        return found.clone();
    }
    let found = read(path);
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if cache.len() >= CACHE_ENTRIES {
        cache.clear();
    }
    cache.insert(path.to_path_buf(), (stamp.0, stamp.1, found.clone()));
    found
}

/// The camera colour metadata of the file at `path`, if it is a readable MP4 / MOV / MXF file
/// that carries it.
pub fn read(path: &Path) -> Option<CameraColor> {
    // only regular files: opening a pipe or a device could block
    if !std::fs::metadata(path).ok()?.is_file() {
        return None;
    }
    let mut file = File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    read_from(&mut file, len)
}

/// [`read`] from an open stream of `len` bytes.
pub fn read_from<R: Read + Seek>(r: &mut R, len: u64) -> Option<CameraColor> {
    let head = read_at(r, len, 0, 16)?;
    if head.starts_with(&[0x06, 0x0E, 0x2B, 0x34]) {
        read_mxf(r, len)
    } else if matches!(head.get(4..8), Some(b"ftyp" | b"moov" | b"mdat" | b"wide" | b"free")) {
        read_mp4(r, len)
    } else {
        None
    }
}

/// Up to `max` bytes at `offset` (fewer at the end of the file).
fn read_at<R: Read + Seek>(r: &mut R, len: u64, offset: u64, max: u64) -> Option<Vec<u8>> {
    let n = len.checked_sub(offset)?.min(max);
    r.seek(SeekFrom::Start(offset)).ok()?;
    let mut out = Vec::new();
    r.take(n).read_to_end(&mut out).ok()?;
    Some(out)
}

/// A box at the start of `data`: kind, header length, whole size (`None` = to the end).
fn box_header(data: &[u8]) -> Option<([u8; 4], u64, Option<u64>)> {
    let size = u32::from_be_bytes(data.get(..4)?.try_into().ok()?);
    let kind: [u8; 4] = data.get(4..8)?.try_into().ok()?;
    match size {
        0 => Some((kind, 8, None)),
        1 => {
            let large = u64::from_be_bytes(data.get(8..16)?.try_into().ok()?);
            (large >= 16).then_some((kind, 16, Some(large)))
        }
        s => (s >= 8).then_some((kind, 8, Some(u64::from(s)))),
    }
}

/// The payload of the first child box `kind` among the boxes in `data`.
fn child<'a>(mut data: &'a [u8], kind: &[u8; 4]) -> Option<&'a [u8]> {
    for _ in 0..MAX_BOXES {
        let (k, header, size) = box_header(data)?;
        let end = match size {
            Some(s) => usize::try_from(s).ok()?,
            None => data.len(),
        };
        if &k == kind {
            return data.get(usize::try_from(header).ok()?..end);
        }
        data = data.get(end..)?;
    }
    None
}

fn read_mp4<R: Read + Seek>(r: &mut R, len: u64) -> Option<CameraColor> {
    let mut offset = 0u64;
    let mut found = Agreement::default();
    for _ in 0..MAX_BOXES {
        let Some((kind, header, size)) = read_at(r, len, offset, 16).as_deref().and_then(box_header) else { break };
        let size = size.unwrap_or_else(|| len.saturating_sub(offset));
        let body = size.saturating_sub(header);
        if &kind == b"meta"
            && body <= MAX_XML
            && let Some(meta) = read_at(r, len, offset.saturating_add(header), body)
        {
            found.add(nrtm_meta(&meta));
        }
        offset = offset.checked_add(size)?;
        if offset >= len {
            break;
        }
    }
    found.result()
}

/// The XML of a `meta` box whose handler is `nrtm`.
fn nrtm_meta(p: &[u8]) -> Option<CameraColor> {
    // ISO `meta` is a full box; QuickTime's is a plain one
    let body = if p.get(4..8) == Some(b"hdlr") { p } else { p.get(4..)? };
    // hdlr: version and flags, pre_defined, handler_type
    if child(body, b"hdlr")?.get(8..12) != Some(b"nrtm") {
        return None;
    }
    // `xml ` is a full box; `idat` holds the bytes as they are
    let xml = child(body, b"xml ").and_then(|x| x.get(4..)).or_else(|| child(body, b"idat"))?;
    parse_xml(xml)
}

fn read_mxf<R: Read + Seek>(r: &mut R, len: u64) -> Option<CameraColor> {
    let mut found = Agreement::default();
    let head = read_at(r, len, 0, MXF_HEAD)?;
    scan(&head, &mut found);
    if len > MXF_HEAD {
        // overlap the head window so a document across its end is still seen whole
        let start = len.saturating_sub(MXF_TAIL).max(MXF_HEAD.saturating_sub(MAX_XML));
        scan(&read_at(r, len, start, MXF_TAIL)?, &mut found);
    }
    found.result()
}

/// Every complete `NonRealTimeMeta` document in `data`.
fn scan(mut data: &[u8], found: &mut Agreement) {
    const OPEN: &[u8] = b"<NonRealTimeMeta";
    const CLOSE: &[u8] = b"</NonRealTimeMeta>";
    let position = |hay: &[u8], needle: &[u8]| {
        let first = needle.first().copied()?;
        hay.iter().enumerate().filter(|(_, b)| **b == first).map(|(i, _)| i).find(|&i| hay.get(i..).is_some_and(|h| h.starts_with(needle)))
    };
    for _ in 0..16 {
        let Some(from) = position(data, OPEN).and_then(|i| data.get(i..)) else { return };
        let limit = from.get(..from.len().min(MAX_XML as usize)).unwrap_or(from);
        if let Some(end) = position(limit, CLOSE)
            && let Some(doc) = limit.get(..end + CLOSE.len())
        {
            found.add(parse_xml(doc));
        }
        let Some(rest) = from.get(OPEN.len()..) else { return };
        data = rest;
    }
}

/// Several copies of the metadata must say the same, or there is none.
#[derive(Default)]
struct Agreement {
    value: Option<CameraColor>,
    conflict: bool,
}

impl Agreement {
    fn add(&mut self, c: Option<CameraColor>) {
        let Some(c) = c else { return };
        match &self.value {
            Some(v) if *v != c => self.conflict = true,
            _ => self.value = Some(c),
        }
    }

    fn result(self) -> Option<CameraColor> {
        if self.conflict { None } else { self.value }
    }
}

/// `CaptureGammaEquation` and `CaptureColorPrimaries` of the `CameraUnitMetadata` group.
fn parse_xml(bytes: &[u8]) -> Option<CameraColor> {
    if bytes.len() as u64 > MAX_XML {
        return None;
    }
    let text = std::str::from_utf8(bytes).ok()?.trim_matches(|c: char| c == '\0' || c == '\u{feff}' || c.is_whitespace());
    let options = roxmltree::ParsingOptions { allow_dtd: false, nodes_limit: MAX_XML_NODES, entity_resolver: None };
    let doc = roxmltree::Document::parse_with_options(text, options).ok()?;
    if doc.root_element().tag_name().name() != "NonRealTimeMeta" {
        return None;
    }
    // one value, however often it is written; two different ones are no value
    let item = |name: &str| -> Option<String> {
        let mut values = doc
            .descendants()
            .filter(|n| n.tag_name().name() == "Group" && n.attribute("name") == Some("CameraUnitMetadata"))
            .flat_map(|g| g.children())
            .filter(|n| n.tag_name().name() == "Item" && n.attribute("name") == Some(name))
            .filter_map(|n| n.attribute("value"));
        let first = values.next()?;
        (first.len() <= 64 && values.all(|v| v == first)).then(|| first.to_string())
    };
    Some(CameraColor { gamma: item("CaptureGammaEquation")?, primaries: item("CaptureColorPrimaries")? })
}

#[cfg(test)]
#[path = "camera_meta_tests.rs"]
mod tests;
