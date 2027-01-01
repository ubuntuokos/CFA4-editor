//! Photoshop PSD (version 1), after Adobe's public "Photoshop File Formats Specification":
//! RGB and grayscale, 8 and 16 bits, raw, PackBits and ZIP channels.

use super::{Document, Kind, Layer, MAX_DEPTH, MAX_LAYERS, MAX_SIDE, MAX_TOTAL_BYTES, Note, Pixels, Source, bad, buffer, check_size};
use crate::MediaError;
use crate::still::exr::inflate;

/// A bounds-checked big-endian reader over a slice.
#[derive(Clone, Copy)]
struct Cur<'a>(&'a [u8]);

impl<'a> Cur<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], MediaError> {
        let (head, tail) = self.0.split_at_checked(n).ok_or_else(|| bad("truncated PSD"))?;
        self.0 = tail;
        Ok(head)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], MediaError> {
        self.take(N)?.try_into().map_err(|_| bad("truncated PSD"))
    }

    fn u8(&mut self) -> Result<u8, MediaError> {
        Ok(self.array::<1>()?[0])
    }

    fn u16(&mut self) -> Result<u16, MediaError> {
        Ok(u16::from_be_bytes(self.array()?))
    }

    fn i16(&mut self) -> Result<i16, MediaError> {
        Ok(i16::from_be_bytes(self.array()?))
    }

    fn u32(&mut self) -> Result<u32, MediaError> {
        Ok(u32::from_be_bytes(self.array()?))
    }

    fn i32(&mut self) -> Result<i32, MediaError> {
        Ok(i32::from_be_bytes(self.array()?))
    }

    /// A 32-bit length and that many bytes.
    fn block(&mut self) -> Result<Cur<'a>, MediaError> {
        let n = self.u32()? as usize;
        Ok(Cur(self.take(n)?))
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct Rect {
    left: i32,
    top: i32,
    width: u32,
    height: u32,
}

/// Read `top, left, bottom, right`.
fn rect(c: &mut Cur<'_>) -> Result<Rect, MediaError> {
    let (top, left, bottom, right) = (c.i32()?, c.i32()?, c.i32()?, c.i32()?);
    let side = |a: i32, b: i32| {
        let d = i64::from(b) - i64::from(a);
        u32::try_from(d).ok().filter(|&d| d <= MAX_SIDE).ok_or_else(|| bad("PSD layer rectangle out of range"))
    };
    Ok(Rect { left, top, width: side(left, right)?, height: side(top, bottom)? })
}

#[derive(Clone, Copy)]
struct Mask {
    rect: Rect,
    default: u8,
    disabled: bool,
}

struct Raster<'a> {
    rect: Rect,
    /// (channel id, compressed data including the compression word)
    channels: Vec<(i16, &'a [u8])>,
    mask: Option<Mask>,
    /// Masks of the enclosing groups, with their channel data.
    group_masks: Vec<(Mask, &'a [u8])>,
}

pub(super) struct Psd<'a> {
    width: u32,
    height: u32,
    depth: u16,
    gray: bool,
    channels: u16,
    merged_alpha: bool,
    has_merged: bool,
    image_data: &'a [u8],
    rasters: Vec<Raster<'a>>,
}

struct Record<'a> {
    layer: Layer,
    raster: Raster<'a>,
    lengths: Vec<(i16, u32)>,
    section: u32,
    section_blend: Option<String>,
}

fn key(k: [u8; 4]) -> String {
    k.iter().map(|&b| if b.is_ascii_graphic() || b == b' ' { char::from(b) } else { '?' }).collect()
}

/// Keys whose absence of support changes nothing visible, or that are read elsewhere.
const QUIET_KEYS: &[&[u8; 4]] = &[
    b"luni", b"lyid", b"lsct", b"lsdk", b"lyvr", b"clbl", b"infx", b"knko", b"lspf", b"lclr", b"fxrp", b"shmd", b"lnsr", b"lsnm", b"cust", b"artb", b"tsly",
    b"vmgm", b"vogk", b"PlLd", b"PlAd", b"FMsk", b"sn2P",
];
const ADJUSTMENTS: &[&[u8; 4]] = &[
    b"levl", b"curv", b"brit", b"hue2", b"blnc", b"blwh", b"phfl", b"mixr", b"clrL", b"nvrt", b"post", b"thrs", b"grdm", b"selc", b"expA", b"vibA", b"SoCo",
    b"GdFl", b"PtFl", b"hue ",
];

fn record<'a>(c: &mut Cur<'a>) -> Result<Record<'a>, MediaError> {
    let r = rect(c)?;
    check_size(r.width, r.height)?;
    let count = c.u16()?;
    if count > 56 {
        return Err(bad("PSD layer with too many channels"));
    }
    let mut lengths = Vec::with_capacity(usize::from(count));
    for _ in 0..count {
        lengths.push((c.i16()?, c.u32()?));
    }
    if c.take(4)? != b"8BIM" {
        return Err(bad("bad PSD layer signature"));
    }
    let blend = key(c.array()?);
    let opacity = f32::from(c.u8()?) / 255.0;
    let clipped = c.u8()? != 0;
    let flags = c.u8()?;
    let _filler = c.u8()?;
    let mut extra = c.block()?;

    let mut mask_block = extra.block()?;
    let mut mask = None;
    if !mask_block.0.is_empty() {
        let mrect = rect(&mut mask_block)?;
        check_size(mrect.width, mrect.height)?;
        let default = mask_block.u8()?;
        let mflags = mask_block.u8()?;
        // Bit 0: the position is relative to the layer.
        let mrect = if mflags & 1 != 0 { Rect { left: mrect.left.saturating_add(r.left), top: mrect.top.saturating_add(r.top), ..mrect } } else { mrect };
        mask = Some(Mask { rect: mrect, default, disabled: mflags & 2 != 0 });
    }
    let _blending_ranges = extra.block()?;
    let name_len = usize::from(extra.u8()?);
    let name_bytes = extra.take(name_len)?;
    // The Pascal name (length byte included) is padded to a multiple of 4.
    let pad = (4 - (name_len + 1) % 4) % 4;
    extra.take(pad.min(extra.0.len()))?;
    let mut name = String::from_utf8_lossy(name_bytes).into_owned();

    let mut notes = Vec::new();
    let (mut id, mut section, mut section_blend) = (None, 0, None);
    while extra.0.len() >= 12 {
        let sig = extra.take(4)?;
        if sig != b"8BIM" && sig != b"8B64" {
            return Err(bad("bad PSD layer information block"));
        }
        let k: [u8; 4] = extra.array()?;
        let mut data = extra.block()?;
        if data.0.len() % 2 == 1 && !extra.0.is_empty() {
            extra.take(1)?;
        }
        match &k {
            b"luni" => {
                let units = data.u32()? as usize;
                let raw = data.take(units.checked_mul(2).ok_or_else(|| bad("PSD name too long"))?)?;
                let utf16 = raw.chunks_exact(2).map(|p| u16::from_be_bytes([p[0], p[1]]));
                name = char::decode_utf16(utf16).map(|c| c.unwrap_or('\u{FFFD}')).filter(|&c| c != '\0').collect();
            }
            b"lyid" => id = Some(data.u32()?),
            b"lsct" | b"lsdk" => {
                section = data.u32()?;
                if data.0.len() >= 8 && data.take(4)? == b"8BIM" {
                    section_blend = Some(key(data.array()?));
                }
            }
            b"TySh" => notes.push(Note::Text),
            b"SoLd" | b"SoLE" => notes.push(Note::SmartObject),
            b"lfx2" | b"lrFX" | b"lmfx" => notes.push(Note::LayerEffects),
            b"vmsk" | b"vsms" => notes.push(Note::VectorMask),
            k if ADJUSTMENTS.contains(&k) => notes.push(Note::Adjustment(key(*k))),
            k if QUIET_KEYS.contains(&k) => {}
            k => notes.push(Note::UnknownKey(key(*k))),
        }
    }

    let layer = Layer {
        name,
        id,
        left: r.left,
        top: r.top,
        width: r.width,
        height: r.height,
        visible: flags & 2 == 0,
        opacity,
        blend,
        clipped,
        notes,
        kind: Kind::Raster(0),
    };
    Ok(Record { layer, raster: Raster { rect: r, channels: Vec::new(), mask, group_masks: Vec::new() }, lengths, section, section_blend })
}

/// The layer records and their channel data, as a tree (bottom to top) and a list of rasters.
fn layers<'a>(mut info: Cur<'a>, rasters: &mut Vec<Raster<'a>>) -> Result<(Vec<Layer>, bool), MediaError> {
    if info.0.is_empty() {
        return Ok((Vec::new(), false));
    }
    let count = info.i16()?;
    let merged_alpha = count < 0;
    let count = usize::from(count.unsigned_abs());
    // Each group also has a bounding divider record.
    if count > MAX_LAYERS * 2 {
        return Err(MediaError::Unsupported(format!("PSD with more than {MAX_LAYERS} layers")));
    }
    let mut records = Vec::with_capacity(count);
    for _ in 0..count {
        records.push(record(&mut info)?);
    }
    let mut total = 0u64;
    let mut nodes = 0usize;
    // The open groups, innermost last; a group opens with its divider (the bottom of the group).
    let mut stack: Vec<Vec<Layer>> = vec![Vec::new()];
    for mut rec in records {
        for &(id, len) in &rec.lengths {
            rec.raster.channels.push((id, info.take(len as usize)?));
        }
        let mut layer = rec.layer;
        match rec.section {
            3 => {
                if stack.len() > MAX_DEPTH {
                    return Err(MediaError::Unsupported("PSD groups nested too deeply".into()));
                }
                stack.push(Vec::new());
                continue;
            }
            1 | 2 => {
                if stack.len() < 2 {
                    return Err(bad("PSD group without a start"));
                }
                let children = stack.pop().unwrap_or_default();
                if let Some(b) = rec.section_blend {
                    layer.blend = b;
                }
                let pass_through = layer.blend == "pass";
                // A group mask is baked into every layer of the group.
                if let Some(mask) = rec.raster.mask.filter(|m| !m.disabled)
                    && let Some(&(_, data)) = rec.raster.channels.iter().find(|c| c.0 == -2)
                {
                    mask_members(&children, rasters, mask, data);
                }
                layer.kind = Kind::Group { layers: children, pass_through };
            }
            _ => {
                total = total.saturating_add(u64::from(layer.width) * u64::from(layer.height) * 4);
                if total > MAX_TOTAL_BYTES {
                    return Err(MediaError::Unsupported("PSD layers hold too much data".into()));
                }
                layer.kind = Kind::Raster(rasters.len());
                rasters.push(rec.raster);
            }
        }
        nodes += 1;
        if nodes > MAX_LAYERS {
            return Err(MediaError::Unsupported(format!("PSD with more than {MAX_LAYERS} layers")));
        }
        stack.last_mut().ok_or_else(|| bad("PSD group stack"))?.push(layer);
    }
    if stack.len() != 1 {
        return Err(bad("PSD group without an end"));
    }
    Ok((stack.pop().unwrap_or_default(), merged_alpha))
}

fn mask_members<'a>(layers: &[Layer], rasters: &mut [Raster<'a>], mask: Mask, data: &'a [u8]) {
    for layer in layers {
        match &layer.kind {
            Kind::Raster(i) => {
                if let Some(r) = rasters.get_mut(*i) {
                    r.group_masks.push((mask, data));
                }
            }
            Kind::Group { layers, .. } => mask_members(layers, rasters, mask, data),
        }
    }
}

/// Whether the merged picture is real (image resource 1057, "version info").
fn has_real_merged_data(mut resources: Cur<'_>) -> bool {
    let mut read = || -> Result<Option<bool>, MediaError> {
        while resources.0.len() >= 12 {
            if resources.take(4)? != b"8BIM" {
                return Ok(None);
            }
            let id = resources.u16()?;
            let name = usize::from(resources.u8()?);
            // Pascal name, length byte included, padded to even.
            resources.take(name + (name + 1) % 2)?;
            let mut data = resources.block()?;
            if data.0.len() % 2 == 1 && !resources.0.is_empty() {
                resources.take(1)?;
            }
            if id == 1057 {
                let _version = data.u32()?;
                return Ok(Some(data.u8()? != 0));
            }
        }
        Ok(None)
    };
    read().ok().flatten().unwrap_or(true)
}

pub(super) fn open(data: &[u8]) -> Result<Document<'_>, MediaError> {
    let mut c = Cur(data);
    c.take(4)?;
    let version = c.u16()?;
    if version != 1 {
        return Err(MediaError::Unsupported("PSB (large document) files are not supported".into()));
    }
    c.take(6)?;
    let channels = c.u16()?;
    let height = c.u32()?;
    let width = c.u32()?;
    let depth = c.u16()?;
    let mode = c.u16()?;
    if width == 0 || height == 0 {
        return Err(bad("empty PSD canvas"));
    }
    check_size(width, height)?;
    let gray = match mode {
        1 => true,
        3 => false,
        _ => return Err(MediaError::Unsupported("only RGB and grayscale PSD files are supported".into())),
    };
    if depth != 8 && depth != 16 {
        return Err(MediaError::Unsupported(format!("{depth}-bit PSD files are not supported")));
    }
    if channels == 0 || channels > 56 || (!gray && channels < 3) {
        return Err(bad("PSD channel count"));
    }
    let _color_mode = c.block()?;
    let resources = c.block()?;
    let mut section = c.block()?;
    let image_data = c.0;

    let mut rasters = Vec::new();
    let mut tree = Vec::new();
    let mut merged_alpha = false;
    if !section.0.is_empty() {
        let info = section.block()?;
        (tree, merged_alpha) = layers(info, &mut rasters)?;
        if tree.is_empty() && section.0.len() >= 4 {
            // 16-bit files keep the layers in an `Lr16` block after the global layer mask.
            let _global_mask = section.block()?;
            while section.0.len() >= 12 {
                let sig = section.take(4)?;
                if sig != b"8BIM" && sig != b"8B64" {
                    break;
                }
                let k: [u8; 4] = section.array()?;
                let block = section.block()?;
                let pad = (4 - block.0.len() % 4) % 4;
                section.take(pad.min(section.0.len()))?;
                if &k == b"Lr16" {
                    (tree, merged_alpha) = layers(block, &mut rasters)?;
                    break;
                }
            }
        }
    }

    let has_merged = !image_data.is_empty() && has_real_merged_data(resources);
    let mut notes = Vec::new();
    if depth == 16 {
        notes.push(Note::SixteenBit);
    }
    if !has_merged {
        notes.push(Note::NoMerged);
    }
    let psd = Psd { width, height, depth, gray, channels, merged_alpha, has_merged, image_data, rasters };
    Ok(Document { width, height, layers: tree, notes, has_merged, source: Source::Psd(psd) })
}

/// PackBits: decode one row into `out`, which it must fill exactly.
fn unpack_bits(mut src: &[u8], out: &mut [u8]) -> Result<(), MediaError> {
    let short = || bad("bad PSD run-length data");
    let mut at = 0usize;
    while at < out.len() {
        let (&n, rest) = src.split_first().ok_or_else(short)?;
        src = rest;
        let n = n as i8;
        if n >= 0 {
            let len = n as usize + 1;
            let (lit, rest) = src.split_at_checked(len).ok_or_else(short)?;
            src = rest;
            out.get_mut(at..at + len).ok_or_else(short)?.copy_from_slice(lit);
            at += len;
        } else if n != -128 {
            let len = usize::from(n.unsigned_abs()) + 1;
            let (&v, rest) = src.split_first().ok_or_else(short)?;
            src = rest;
            out.get_mut(at..at + len).ok_or_else(short)?.fill(v);
            at += len;
        }
    }
    Ok(())
}

/// Decode `rows` rows of `row` bytes whose 16-bit run lengths are in `counts`.
fn unpack_rows(counts: &[u8], data: &mut Cur<'_>, row: usize, out: &mut [u8]) -> Result<(), MediaError> {
    for (count, dst) in counts.chunks_exact(2).zip(out.chunks_exact_mut(row)) {
        let n = usize::from(u16::from_be_bytes([count[0], count[1]]));
        unpack_bits(data.take(n)?, dst)?;
    }
    Ok(())
}

/// Reduce big-endian 16-bit samples to 8 bits, or return 8-bit samples as they are.
fn to_eight(plane: Vec<u8>, depth: u16) -> Vec<u8> {
    if depth != 16 {
        return plane;
    }
    plane.chunks_exact(2).map(|p| ((u32::from(u16::from_be_bytes([p[0], p[1]])) * 255 + 32_767) / 65_535) as u8).collect()
}

/// One channel of `width` × `height` as 8-bit samples; `data` starts with the compression word.
fn channel(data: &[u8], width: u32, height: u32, depth: u16) -> Result<Vec<u8>, MediaError> {
    let pixels = check_size(width, height)?;
    if pixels == 0 {
        return Ok(Vec::new());
    }
    let mut c = Cur(data);
    let compression = c.u16()?;
    let row = width as usize * usize::from(depth / 8);
    let len = row as u64 * u64::from(height);
    let plane = match compression {
        0 => {
            let src = c.take(usize::try_from(len).map_err(|_| bad("PSD channel too large"))?)?;
            src.to_vec()
        }
        1 => {
            let counts = c.take(height as usize * 2)?;
            // PackBits gives at most 128 bytes for 2, so a tiny stream cannot claim a huge channel.
            if len / 64 > c.0.len() as u64 {
                return Err(bad("PSD channel data too short"));
            }
            let mut out = buffer(len)?;
            unpack_rows(counts, &mut c, row, &mut out)?;
            out
        }
        2 | 3 => {
            // Deflate expands at most about 1032 times.
            if len / 1032 > c.0.len() as u64 {
                return Err(bad("PSD channel data too short"));
            }
            let expected = usize::try_from(len).map_err(|_| bad("PSD channel too large"))?;
            let mut out = inflate::zlib(c.0, expected).map_err(bad)?;
            if out.len() != expected {
                return Err(bad("PSD channel has the wrong size"));
            }
            if compression == 3 {
                for line in out.chunks_exact_mut(row) {
                    if depth == 16 {
                        let mut previous = 0u16;
                        for p in line.chunks_exact_mut(2) {
                            previous = previous.wrapping_add(u16::from_be_bytes([p[0], p[1]]));
                            p.copy_from_slice(&previous.to_be_bytes());
                        }
                    } else {
                        let mut previous = 0u8;
                        for v in line {
                            previous = previous.wrapping_add(*v);
                            *v = previous;
                        }
                    }
                }
            }
            out
        }
        other => return Err(MediaError::Unsupported(format!("PSD compression {other}"))),
    };
    Ok(to_eight(plane, depth))
}

fn put(rgba: &mut [u8], offset: usize, plane: &[u8]) {
    for (px, &v) in rgba.chunks_exact_mut(4).zip(plane) {
        if let Some(c) = px.get_mut(offset) {
            *c = v;
        }
    }
}

/// Multiply the layer mask into the alpha; outside the mask rectangle its default colour applies.
fn apply_mask(rgba: &mut [u8], layer: Rect, mask: Mask, plane: &[u8]) {
    let width = layer.width.max(1) as usize;
    for (y, row) in rgba.chunks_exact_mut(width * 4).enumerate() {
        let my = i64::from(layer.top) + y as i64 - i64::from(mask.rect.top);
        for (x, px) in row.chunks_exact_mut(4).enumerate() {
            let mx = i64::from(layer.left) + x as i64 - i64::from(mask.rect.left);
            let inside = mx >= 0 && my >= 0 && mx < i64::from(mask.rect.width) && my < i64::from(mask.rect.height);
            let m = if inside { plane.get(my as usize * mask.rect.width as usize + mx as usize).copied().unwrap_or(mask.default) } else { mask.default };
            px[3] = ((u32::from(px[3]) * u32::from(m) + 127) / 255) as u8;
        }
    }
}

impl Psd<'_> {
    pub(super) fn layer(&mut self, index: usize) -> Result<Pixels, MediaError> {
        let r = self.rasters.get(index).ok_or_else(|| bad("no such PSD layer"))?;
        let (width, height) = (r.rect.width, r.rect.height);
        let pixels = check_size(width, height)?;
        if pixels == 0 {
            return Ok(Pixels::default());
        }
        let find = |id: i16| r.channels.iter().find(|c| c.0 == id).map(|c| c.1);
        let color = |id: i16| channel(find(id).ok_or_else(|| bad("PSD layer is missing a channel"))?, width, height, self.depth);
        let mut data = buffer(pixels * 4)?;
        for offset in 0..3usize {
            let plane = color(if self.gray { 0 } else { offset as i16 })?;
            put(&mut data, offset, &plane);
        }
        match find(-1) {
            Some(src) => put(&mut data, 3, &channel(src, width, height, self.depth)?),
            None => data.chunks_exact_mut(4).for_each(|px| px[3] = 255),
        }
        if let Some(mask) = r.mask.filter(|m| !m.disabled)
            && let Some(src) = find(-2)
        {
            let plane = channel(src, mask.rect.width, mask.rect.height, self.depth)?;
            apply_mask(&mut data, r.rect, mask, &plane);
        }
        for &(mask, src) in &r.group_masks {
            let plane = channel(src, mask.rect.width, mask.rect.height, self.depth)?;
            apply_mask(&mut data, r.rect, mask, &plane);
        }
        Ok(Pixels { width, height, data })
    }

    pub(super) fn merged(&mut self) -> Result<Pixels, MediaError> {
        if !self.has_merged {
            return Err(bad("the PSD stores no merged picture"));
        }
        let (width, height) = (self.width, self.height);
        let pixels = check_size(width, height)?;
        let color = if self.gray { 1usize } else { 3 };
        let alpha = self.merged_alpha && usize::from(self.channels) > color;
        let used = color + usize::from(alpha);
        let row = width as usize * usize::from(self.depth / 8);
        let len = row as u64 * u64::from(height);

        let mut c = Cur(self.image_data);
        let compression = c.u16()?;
        // All run lengths of all channels come before the data.
        let counts = if compression == 1 { c.take(usize::from(self.channels) * height as usize * 2)? } else { &[] };
        let mut data = buffer(pixels * 4)?;
        data.chunks_exact_mut(4).for_each(|px| px[3] = 255);
        for i in 0..used {
            let plane = match compression {
                0 => c.take(usize::try_from(len).map_err(|_| bad("PSD image too large"))?)?.to_vec(),
                1 => {
                    if len / 64 > c.0.len() as u64 {
                        return Err(bad("PSD image data too short"));
                    }
                    let mut out = buffer(len)?;
                    let start = i * height as usize * 2;
                    let counts = counts.get(start..start + height as usize * 2).ok_or_else(|| bad("truncated PSD"))?;
                    unpack_rows(counts, &mut c, row, &mut out)?;
                    out
                }
                other => return Err(MediaError::Unsupported(format!("PSD merged picture compression {other}"))),
            };
            let plane = to_eight(plane, self.depth);
            if i >= color {
                put(&mut data, 3, &plane);
            } else if self.gray {
                (0..3).for_each(|o| put(&mut data, o, &plane));
            } else {
                put(&mut data, i, &plane);
            }
        }
        Ok(Pixels { width, height, data })
    }
}
