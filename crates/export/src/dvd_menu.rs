//! The DVD-Video menus of an export (`dvdMenu`): a title menu with a Play button and, if asked,
//! a Chapters button that opens a chapter menu. The pictures and button graphics are drawn here
//! (flat gradient background, text from `cfa4-text`) and coded as one MPEG-2 I picture each; the
//! disc writer in `cfa4-dvd` turns them into the menu VOBs and the navigation.

use cfa4_dvd::{ColorSet, DiscMenus, MenuAction, MenuButton, MenuSpec, Overlay, Timing};
use cfa4_mpeg2v::encode::{AspectRatio, Config, Encoder, Input, Rate};
use cfa4_text::{Align, ParagraphStyle, TextStyle, layout, render};
use serde::{Deserialize, Serialize};

use crate::{ExportError, Result};

/// The most chapters a chapter menu lists: one column of buttons has to fit the 480-line picture.
pub const MAX_MENU_CHAPTERS: usize = 8;

/// The menu of a DVD-Video export. Absent (`None` in the settings): no menu, the disc plays the
/// title when it is inserted.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct DvdMenu {
    /// Heading of the title menu (empty: none).
    pub title: String,
    /// Label of the button that plays the title.
    pub play_label: String,
    /// A Chapters button and a chapter menu with one button per chapter marker (at most
    /// [`MAX_MENU_CHAPTERS`]).
    pub chapter_menu: bool,
    pub chapters_label: String,
    /// Word before the chapter number on the chapter menu's buttons.
    pub chapter_label: String,
    pub back_label: String,
    /// ISO 639-1 language of the menus (two letters).
    pub language: String,
}

impl Default for DvdMenu {
    fn default() -> Self {
        Self {
            title: String::new(),
            play_label: "Play".into(),
            chapter_menu: false,
            chapters_label: "Chapters".into(),
            chapter_label: "Chapter".into(),
            back_label: "Back".into(),
            language: "en".into(),
        }
    }
}

/// Button rows: height and distance of the rows, in pixels.
const BUTTON_H: usize = 36;
const ROW_PITCH: usize = 42;
const BUTTON_W: usize = 400;
const FONT_PX: f32 = 26.0;
const TITLE_PX: f32 = 40.0;

/// Palette (Y, Cr, Cb): transparent black, shadow, grey, white; three yellows; three reds.
const PALETTE: [[u8; 3]; 10] = [
    [16, 128, 128],
    [60, 128, 128],
    [150, 128, 128],
    [235, 128, 128],
    [100, 140, 70],
    [170, 150, 50],
    [215, 150, 30],
    [70, 190, 100],
    [110, 220, 90],
    [150, 240, 80],
];

fn color_set(base: u8, alpha: u8) -> ColorSet {
    // overlay value 0 is the transparent surround; 1..=3 are the edge, the soft and the solid ink
    ColorSet { index: [0, base, base + 1, base + 2], alpha: [0, alpha, alpha, alpha] }
}

/// Coverage (0..1) of `text` at `px` pixels, drawn with its ink box's centre at `(cx, cy)` of a
/// `w` x `h` canvas.
pub(crate) fn text_coverage(text: &str, px: f32, cx: f32, cy: f32, w: usize, h: usize) -> Vec<f32> {
    let mut out = vec![0f32; w * h];
    if text.is_empty() {
        return out;
    }
    let st = TextStyle { size: px, ..Default::default() };
    let l = layout(text, &st, &ParagraphStyle { align: Align::Left, ..Default::default() });
    let b = l.bounds;
    if !b.iter().all(|v| v.is_finite()) || b[2] - b[0] > 4.0 * w as f32 || b[3] - b[1] > 4.0 * h as f32 {
        return out;
    }
    let ox = (cx - (b[0] + b[2]) / 2.0).round();
    let oy = (cy - (b[1] + b[3]) / 2.0).round();
    let (m, x0, y0) = render::rasterize(&l, &render::at(ox, oy));
    for my in 0..m.h {
        let y = y0 + my as i32;
        if y < 0 || y as usize >= h {
            continue;
        }
        for mx in 0..m.w {
            let x = x0 + mx as i32;
            if x >= 0 && (x as usize) < w {
                let o = &mut out[y as usize * w + x as usize];
                *o = (*o).max(m.get(mx, my));
            }
        }
    }
    out
}

/// The background of a menu coded as one I picture: a gradient with the heading on it.
fn background(title: &str, w: usize, h: usize, timing: Timing, widescreen: bool) -> Result<Vec<u8>> {
    let mut y = vec![0u8; w * h];
    for (r, row) in y.chunks_mut(w).enumerate() {
        row.fill((30 + 50 * r / h) as u8);
    }
    let ink = text_coverage(title, TITLE_PX, w as f32 / 2.0, 44.0, w, h);
    for (p, c) in y.iter_mut().zip(&ink) {
        *p = (f32::from(*p) + (235.0 - f32::from(*p)) * c).round() as u8;
    }
    let (cw, ch) = (w / 2, h / 2);
    let cb = vec![150u8; cw * ch];
    let cr = vec![110u8; cw * ch];
    let (num, den) = match timing {
        Timing::Pal => (25, 1),
        Timing::Ntsc => (30_000, 1001),
    };
    let mut cfg = Config::new(w as u32, h as u32, num, den);
    cfg.rate = Rate::Quantizer(3);
    cfg.gop = 1;
    cfg.aspect = if widescreen { AspectRatio::Dar16x9 } else { AspectRatio::Dar4x3 };
    let mut enc = Encoder::new(cfg).map_err(|e| ExportError::Encode(format!("DVD menu picture: {e}")))?;
    let mut data = Vec::new();
    let input = Input { y: &y, cb: &cb, cr: &cr, y_stride: w, c_stride: cw };
    for p in enc.encode(&input).map_err(|e| ExportError::Encode(format!("DVD menu picture: {e}")))? {
        data.extend_from_slice(&p.data);
    }
    for p in enc.flush().map_err(|e| ExportError::Encode(format!("DVD menu picture: {e}")))? {
        data.extend_from_slice(&p.data);
    }
    Ok(data)
}

/// One menu: `labels` as a column of buttons below the heading.
fn menu(title: &str, labels: &[(String, MenuAction)], language: [u8; 2], timing: Timing, widescreen: bool) -> Result<MenuSpec> {
    let w = 720usize;
    let h = if timing == Timing::Pal { 576 } else { 480 };
    let picture = background(title, w, h, timing, widescreen)?;
    let top = 100 + if title.is_empty() { 0 } else { 20 };
    let (bx, by) = ((w - BUTTON_W) / 2, top);
    let (ow, oh) = (BUTTON_W, ROW_PITCH * labels.len());
    let mut ink = vec![0f32; ow * oh];
    let mut buttons = Vec::new();
    for (i, (label, action)) in labels.iter().enumerate() {
        let cy = (i * ROW_PITCH + BUTTON_H / 2) as f32;
        let row = text_coverage(label, FONT_PX, ow as f32 / 2.0, cy, ow, oh);
        for (o, c) in ink.iter_mut().zip(&row) {
            *o = o.max(*c);
        }
        let y0 = by + i * ROW_PITCH;
        buttons.push(MenuButton { rect: (bx as u16, y0 as u16, (bx + BUTTON_W - 1) as u16, (y0 + BUTTON_H - 1) as u16), action: *action });
    }
    let pixels = ink
        .iter()
        .map(|c| match *c {
            c if c > 0.75 => 3,
            c if c > 0.4 => 2,
            c if c > 0.08 => 1,
            _ => 0,
        })
        .collect();
    let mut palette = [[16u8, 128, 128]; 16];
    palette[..PALETTE.len()].copy_from_slice(&PALETTE);
    Ok(MenuSpec {
        picture,
        overlay: Overlay { x: bx as u16, y: by as u16, w: ow, h: oh, pixels },
        palette,
        normal: color_set(1, 15),
        select: color_set(4, 15),
        activate: color_set(7, 15),
        buttons,
        language,
    })
}

/// The menus of a disc with `chapters` chapters (the first starts at 0).
pub(crate) fn build_menus(m: &DvdMenu, timing: Timing, widescreen: bool, chapters: usize) -> Result<DiscMenus> {
    let language: [u8; 2] = match m.language.as_bytes() {
        [a, b] if a.is_ascii_lowercase() && b.is_ascii_lowercase() => [*a, *b],
        _ => return Err(ExportError::Unsupported(format!("DVD menu language \"{}\": use two lower-case letters (ISO 639-1)", m.language))),
    };
    let mut main = vec![(m.play_label.clone(), MenuAction::PlayTitle(1))];
    if m.chapter_menu {
        if chapters > MAX_MENU_CHAPTERS {
            return Err(ExportError::Unsupported(format!(
                "the DVD chapter menu lists at most {MAX_MENU_CHAPTERS} chapters, the sequence has {chapters}: remove markers or turn the chapter menu off"
            )));
        }
        main.push((m.chapters_label.clone(), MenuAction::ShowChapterMenu));
    }
    let main_menu = menu(&m.title, &main, language, timing, widescreen)?;
    let chapter_menu = if m.chapter_menu {
        let mut rows: Vec<(String, MenuAction)> =
            (1..=chapters.max(1)).map(|n| (format!("{} {n}", m.chapter_label).trim().to_string(), MenuAction::PlayChapter(n as u16))).collect();
        rows.push((m.back_label.clone(), MenuAction::ShowMainMenu));
        Some(menu(&m.chapters_label, &rows, language, timing, widescreen)?)
    } else {
        None
    };
    Ok(DiscMenus { main: main_menu, chapters: chapter_menu })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The menu pictures decode as intra pictures of the title's size, the buttons stack inside
    /// them and use the colour sets. With `CFA4_DVD_MENU_PNG=<dir>` the menus are also written as
    /// PNG files (the picture with the buttons in their normal and selected colours) to look at.
    #[test]
    fn menus_are_pictures_with_stacked_buttons() {
        let m = DvdMenu { title: "Summer film".into(), chapter_menu: true, ..Default::default() };
        for (timing, h) in [(Timing::Pal, 576u32), (Timing::Ntsc, 480)] {
            let menus = build_menus(&m, timing, true, 3).unwrap();
            let chapters = menus.chapters.as_ref().unwrap();
            assert_eq!((menus.main.buttons.len(), chapters.buttons.len()), (2, 4));
            for (name, spec) in [("main", &menus.main), ("chapters", chapters)] {
                let mut dec = cfa4_mpeg2v::Decoder::new();
                let mut pics = dec.decode(&spec.picture, 0).unwrap();
                pics.extend(dec.flush());
                assert_eq!(pics.len(), 1, "{name}");
                let pic = &pics[0];
                assert_eq!((pic.width, pic.height), (720, h), "{name}");
                assert_eq!(pic.picture_type, cfa4_mpeg2v::PictureType::I);
                let mut last = 0;
                for b in &spec.buttons {
                    assert!(b.rect.1 > last || last == 0, "{name}: buttons stack downwards");
                    last = b.rect.3;
                    assert!(u32::from(b.rect.3) < h && b.rect.2 < 720);
                }
                assert!(spec.overlay.pixels.contains(&3), "{name}: the labels have ink");
                if let Ok(dir) = std::env::var("CFA4_DVD_MENU_PNG") {
                    for (state, set) in [("normal", spec.normal), ("select", spec.select)] {
                        let mut img = image::RgbImage::new(720, h);
                        let rgb = |y: u8, cr: u8, cb: u8| {
                            let (y, cb, cr) = (1.164 * (f32::from(y) - 16.0), f32::from(cb) - 128.0, f32::from(cr) - 128.0);
                            [(y + 1.596 * cr), (y - 0.392 * cb - 0.813 * cr), (y + 2.017 * cb)].map(|v| v.clamp(0.0, 255.0) as u8)
                        };
                        for (i, px) in img.pixels_mut().enumerate() {
                            let (x, yy) = (i % 720, i / 720);
                            *px = image::Rgb(rgb(pic.y[yy * 720 + x], pic.cr[yy / 2 * 360 + x / 2], pic.cb[yy / 2 * 360 + x / 2]));
                        }
                        let o = &spec.overlay;
                        for oy in 0..o.h {
                            for ox in 0..o.w {
                                let v = usize::from(o.pixels[oy * o.w + ox]);
                                if set.alpha[v] > 0 {
                                    let p = spec.palette[usize::from(set.index[v])];
                                    img.put_pixel(u32::from(o.x) + ox as u32, u32::from(o.y) + oy as u32, image::Rgb(rgb(p[0], p[1], p[2])));
                                }
                            }
                        }
                        let tag = if timing == Timing::Pal { "pal" } else { "ntsc" };
                        img.save(format!("{dir}/menu-{tag}-{name}-{state}.png")).unwrap();
                    }
                }
            }
        }
    }
}
