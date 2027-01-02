//! OpenRaster (`.ora`): a ZIP with `mimetype`, `stack.xml`, layer PNGs and `mergedimage.png`.
//! Entries are only ever read into memory, never written out.

use std::io::{Cursor, Read};

use super::{Document, Kind, Layer, MAX_DEPTH, MAX_LAYERS, MAX_SIDE, MAX_TOTAL_BYTES, Note, Pixels, Source, bad, check_size};
use crate::MediaError;

const MIMETYPE: &[u8] = b"image/openraster";
const MAX_STACK_XML: u64 = 4 << 20;
/// A layer PNG may not be larger than its pixels stored uncompressed, plus headroom.
const MAX_PNG: u64 = 1 << 30;

type Zip<'a> = zip::ZipArchive<Cursor<&'a [u8]>>;

pub(super) struct Ora<'a> {
    zip: Zip<'a>,
    width: u32,
    height: u32,
    /// The PNG entry of each raster layer.
    sources: Vec<String>,
}

fn entry(zip: &mut Zip<'_>, name: &str, limit: u64) -> Result<Vec<u8>, MediaError> {
    let file = zip.by_name(name).map_err(|e| bad(format!("OpenRaster entry {name}: {e}")))?;
    let mut out = Vec::new();
    file.take(limit + 1).read_to_end(&mut out).map_err(|e| bad(format!("OpenRaster entry {name}: {e}")))?;
    if out.len() as u64 > limit {
        return Err(MediaError::Unsupported(format!("OpenRaster entry {name} is too large")));
    }
    Ok(out)
}

fn png(data: &[u8]) -> Result<Pixels, MediaError> {
    let mut reader = image::ImageReader::with_format(Cursor::new(data), image::ImageFormat::Png);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    // Room for a 16-bit RGBA picture of the largest size.
    limits.max_alloc = Some(super::MAX_PIXELS * 8);
    reader.limits(limits);
    let img = reader.decode().map_err(|e| bad(format!("OpenRaster PNG: {e}")))?;
    check_size(img.width(), img.height())?;
    let (width, height) = (img.width(), img.height());
    Ok(Pixels { width, height, data: img.into_rgba8().into_raw() })
}

/// Width and height from a PNG header, without decoding.
fn png_size(head: &[u8]) -> Result<(u32, u32), MediaError> {
    let field = |at: usize| head.get(at..at + 4).and_then(|b| b.try_into().ok()).map(u32::from_be_bytes);
    match (head.get(..8), field(16), field(20)) {
        (Some(b"\x89PNG\r\n\x1a\n"), Some(w), Some(h)) => Ok((w, h)),
        _ => Err(bad("OpenRaster layer is not a PNG")),
    }
}

struct Walk<'a, 'b> {
    zip: &'b mut Zip<'a>,
    sources: Vec<String>,
    nodes: usize,
    total: u64,
}

impl Walk<'_, '_> {
    /// The children of a `stack`, bottom to top (the file lists the topmost first).
    fn stack(&mut self, node: roxmltree::Node<'_, '_>, x: i32, y: i32, depth: usize) -> Result<Vec<Layer>, MediaError> {
        if depth > MAX_DEPTH {
            return Err(MediaError::Unsupported("OpenRaster groups nested too deeply".into()));
        }
        let mut out = Vec::new();
        for child in node.children().filter(roxmltree::Node::is_element) {
            let tag = child.tag_name().name();
            if tag != "layer" && tag != "stack" {
                continue;
            }
            self.nodes += 1;
            if self.nodes > MAX_LAYERS {
                return Err(MediaError::Unsupported(format!("OpenRaster with more than {MAX_LAYERS} layers")));
            }
            let int = |name: &str| child.attribute(name).and_then(|v| v.trim().parse::<i32>().ok()).unwrap_or(0);
            let (left, top) = (x.saturating_add(int("x")), y.saturating_add(int("y")));
            let blend = child.attribute("composite-op").unwrap_or("svg:src-over").to_owned();
            let opacity = child.attribute("opacity").and_then(|v| v.trim().parse::<f32>().ok()).filter(|v| v.is_finite()).unwrap_or(1.0).clamp(0.0, 1.0);
            let mut layer = Layer {
                name: child.attribute("name").unwrap_or_default().to_owned(),
                id: None,
                left,
                top,
                width: 0,
                height: 0,
                visible: child.attribute("visibility") != Some("hidden"),
                opacity,
                clipped: blend == "svg:src-atop",
                blend,
                notes: Vec::new(),
                kind: Kind::Raster(self.sources.len()),
            };
            if tag == "stack" {
                let pass_through = child.attribute("isolation") == Some("auto") && layer.opacity >= 1.0 && layer.blend == "svg:src-over";
                let layers = self.stack(child, left, top, depth + 1)?;
                layer.kind = Kind::Group { layers, pass_through };
            } else {
                let src = child.attribute("src").ok_or_else(|| bad("OpenRaster layer without a source"))?;
                let mut head = [0u8; 24];
                self.zip
                    .by_name(src)
                    .map_err(|e| bad(format!("OpenRaster entry {src}: {e}")))?
                    .read_exact(&mut head)
                    .map_err(|_| bad("OpenRaster layer is not a PNG"))?;
                (layer.width, layer.height) = png_size(&head)?;
                self.total = self.total.saturating_add(check_size(layer.width, layer.height)? * 4);
                if self.total > MAX_TOTAL_BYTES {
                    return Err(MediaError::Unsupported("OpenRaster layers hold too much data".into()));
                }
                self.sources.push(src.to_owned());
            }
            out.push(layer);
        }
        out.reverse();
        Ok(out)
    }
}

pub(super) fn open(data: &[u8]) -> Result<Document<'_>, MediaError> {
    let mut zip = zip::ZipArchive::new(Cursor::new(data)).map_err(|e| bad(format!("OpenRaster: {e}")))?;
    let mime = entry(&mut zip, "mimetype", 64)?;
    if mime.trim_ascii() != MIMETYPE {
        return Err(MediaError::Unsupported("not an OpenRaster file".into()));
    }
    let xml = entry(&mut zip, "stack.xml", MAX_STACK_XML)?;
    let xml = std::str::from_utf8(&xml).map_err(|_| bad("OpenRaster stack.xml is not UTF-8"))?;
    // roxmltree rejects DTDs by default, so there is no entity expansion.
    let tree = roxmltree::Document::parse(xml).map_err(|e| bad(format!("OpenRaster stack.xml: {e}")))?;
    let image = tree.root_element();
    let side = |name: &str| image.attribute(name).and_then(|v| v.trim().parse::<u32>().ok()).filter(|&v| v > 0);
    let (Some(width), Some(height)) = (side("w"), side("h")) else {
        return Err(bad("OpenRaster image without a size"));
    };
    check_size(width, height)?;
    let root = image.children().find(|n| n.has_tag_name("stack")).ok_or_else(|| bad("OpenRaster image without a stack"))?;
    let mut walk = Walk { zip: &mut zip, sources: Vec::new(), nodes: 0, total: 0 };
    let layers = walk.stack(root, 0, 0, 1)?;
    let sources = walk.sources;
    let has_merged = zip.index_for_name("mergedimage.png").is_some();
    let notes = if has_merged { Vec::new() } else { vec![Note::NoMerged] };
    let ora = Ora { zip, width, height, sources };
    Ok(Document { width, height, layers, notes, has_merged, source: Source::Ora(ora) })
}

impl Ora<'_> {
    pub(super) fn layer(&mut self, index: usize) -> Result<Pixels, MediaError> {
        let name = self.sources.get(index).ok_or_else(|| bad("no such OpenRaster layer"))?.clone();
        png(&entry(&mut self.zip, &name, MAX_PNG)?)
    }

    pub(super) fn merged(&mut self) -> Result<Pixels, MediaError> {
        let out = png(&entry(&mut self.zip, "mergedimage.png", MAX_PNG)?)?;
        if (out.width, out.height) != (self.width, self.height) {
            return Err(bad("OpenRaster merged picture has another size than the canvas"));
        }
        Ok(out)
    }
}
