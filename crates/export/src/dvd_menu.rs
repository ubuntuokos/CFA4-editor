//! DVD-Video menus of an export (CFA4-DVD-MENU-001, D1, 3.5): the settings the user gives
//! (`dvdMenu`) are turned into the [`cfa4_dvd::DiscMenus`] the disc writer takes: a flat
//! background coded as an MPEG-2 I picture, the button labels rendered with `cfa4-text` into the
//! 2-bit sub-picture, and one rectangle and action per button.

use cfa4_dvd::{ColorSet, DiscMenus, MenuAction, MenuButton, MenuSpec, Overlay, Timing, TitleSetSpec};
use cfa4_mpeg2v::encode::{AspectRatio, Config, Encoder, Input};
use cfa4_text::{ParagraphStyle, TextStyle, layout, render};
use serde::{Deserialize, Serialize};

use crate::{ExportError, Result};

/// Most chapters the chapter menu lists (one button each, besides "Back").
pub const MAX_MENU_CHAPTERS: usize = 12;

/// The menu of a DVD-Video export. Without it the disc has no menu and plays the title at once.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct DvdMenu {
    /// Heading of the title menu (empty: none).
    pub title: String,
    pub play_label: String,
    pub chapters_label: String,
    /// Label of a title button on a disc with several titles; `{n}` is the title number and
    /// `{name}` its sequence name.
    pub title_label: String,
    /// Label of a chapter button; `{n}` is the chapter number.
    pub chapter_label: String,
    pub back_label: String,
    /// Background colour as `#rrggbb`.
    pub background: String,
    /// A still image (PNG, JPEG, GIF, BMP, TIFF or WebP) as the background instead of the flat
    /// colour. It is stretched to the whole 720-wide picture, so give it the disc's display
    /// aspect (4:3, or 16:9 for a widescreen title). Empty: the flat colour.
    pub background_image: String,
    /// ISO 639-1 language of the menu (two letters).
    pub language: String,
    /// Also write a chapter menu when the title has more than one chapter.
    pub chapter_menu: bool,
}

impl Default for DvdMenu {
    fn default() -> Self {
        DvdMenu {
            title: String::new(),
            play_label: "Play".into(),
            chapters_label: "Chapters".into(),
            title_label: "{name}".into(),
            chapter_label: "Chapter {n}".into(),
            back_label: "Back".into(),
            background: "#102040".into(),
            background_image: String::new(),
            language: "en".into(),
            chapter_menu: true,
        }
    }
}

fn bad(msg: impl Into<String>) -> ExportError {
    ExportError::Unsupported(format!("DVD menu: {}", msg.into()))
}

/// `#rrggbb` as (Y, Cb, Cr), BT.601 limited range.
fn background_ycbcr(s: &str) -> Result<[u8; 3]> {
    let h = s.trim().strip_prefix('#').unwrap_or(s.trim());
    if h.len() != 6 || !h.is_ascii() {
        return Err(bad(format!("background {s:?}: write it as #rrggbb")));
    }
    let c = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).map(f32::from).map_err(|_| bad(format!("background {s:?}: write it as #rrggbb")));
    let (r, g, b) = (c(0)?, c(2)?, c(4)?);
    let q = |v: f32| v.round().clamp(16.0, 240.0) as u8;
    let y = 16.0 + (65.481 * r + 128.553 * g + 24.966 * b) / 255.0;
    let cb = 128.0 + (-37.797 * r - 74.203 * g + 112.0 * b) / 255.0;
    let cr = 128.0 + (112.0 * r - 93.786 * g - 18.214 * b) / 255.0;
    Ok([y.round().clamp(16.0, 235.0) as u8, q(cb), q(cr)])
}

/// Largest background image file and decoded size accepted (a hostile file cannot make us allocate more).
const MAX_IMAGE_BYTES: u64 = 64 << 20;
const MAX_IMAGE_SIDE: u32 = 16_384;

/// The image at `path` as 720 x `h` planes (Y, Cb, Cr; BT.601 limited range, 4:2:0).
fn image_planes(path: &str, h: u32) -> Result<[Vec<u8>; 3]> {
    let meta = std::fs::metadata(path).map_err(|e| bad(format!("backgroundImage {path:?}: {e}")))?;
    if !meta.is_file() || meta.len() > MAX_IMAGE_BYTES {
        return Err(bad(format!("backgroundImage {path:?}: not a file, or larger than {} MiB", MAX_IMAGE_BYTES >> 20)));
    }
    let mut reader = image::ImageReader::open(path)
        .map_err(|e| bad(format!("backgroundImage {path:?}: {e}")))?
        .with_guessed_format()
        .map_err(|e| bad(format!("backgroundImage {path:?}: {e}")))?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_IMAGE_SIDE);
    limits.max_image_height = Some(MAX_IMAGE_SIDE);
    limits.max_alloc = Some(1 << 29);
    reader.limits(limits);
    let img = reader.decode().map_err(|e| bad(format!("backgroundImage {path:?}: {e}")))?;
    let rgb = image::imageops::resize(&img.to_rgb8(), 720, h, image::imageops::FilterType::Lanczos3);
    let (w, h) = (720usize, h as usize);
    let mut y = vec![0u8; w * h];
    let (mut cb, mut cr) = (vec![0u8; (w / 2) * (h / 2)], vec![0u8; (w / 2) * (h / 2)]);
    let conv = |p: &image::Rgb<u8>| -> (f32, f32, f32) {
        let (r, g, b) = (f32::from(p.0[0]), f32::from(p.0[1]), f32::from(p.0[2]));
        (
            16.0 + (65.481 * r + 128.553 * g + 24.966 * b) / 255.0,
            128.0 + (-37.797 * r - 74.203 * g + 112.0 * b) / 255.0,
            128.0 + (112.0 * r - 93.786 * g - 18.214 * b) / 255.0,
        )
    };
    for (i, p) in rgb.pixels().enumerate() {
        if let Some(o) = y.get_mut(i) {
            *o = conv(p).0.round().clamp(16.0, 235.0) as u8;
        }
    }
    for cy in 0..h / 2 {
        for cx in 0..w / 2 {
            let (mut sb, mut sr) = (0.0f32, 0.0f32);
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let p = rgb.get_pixel((2 * cx + dx) as u32, (2 * cy + dy) as u32);
                let (_, b, r) = conv(p);
                sb += b;
                sr += r;
            }
            if let (Some(ob), Some(or)) = (cb.get_mut(cy * (w / 2) + cx), cr.get_mut(cy * (w / 2) + cx)) {
                *ob = (sb / 4.0).round().clamp(16.0, 240.0) as u8;
                *or = (sr / 4.0).round().clamp(16.0, 240.0) as u8;
            }
        }
    }
    Ok([y, cb, cr])
}

/// A flat 720 x `h` MPEG-2 I picture (sequence header, GOP header, picture).
fn flat_picture(h: u32, spec: &TitleSetSpec, ycbcr: [u8; 3]) -> Result<Vec<u8>> {
    let (w, h) = (720usize, h as usize);
    let planes = [vec![ycbcr[0]; w * h], vec![ycbcr[1]; (w / 2) * (h / 2)], vec![ycbcr[2]; (w / 2) * (h / 2)]];
    coded_picture(h as u32, spec, &planes)
}

/// Codes 720 x `h` planes (Y, Cb, Cr) as one MPEG-2 I picture.
fn coded_picture(h: u32, spec: &TitleSetSpec, planes: &[Vec<u8>; 3]) -> Result<Vec<u8>> {
    let (num, den) = if spec.timing == Timing::Pal { (25, 1) } else { (30_000, 1_001) };
    let mut cfg = Config::new(720, h, num, den);
    cfg.gop = 1;
    cfg.b_frames = 0;
    cfg.scene_cut = false;
    cfg.threads = false;
    cfg.aspect = if spec.widescreen { AspectRatio::Dar16x9 } else { AspectRatio::Dar4x3 };
    let enc_err = |e: &dyn std::fmt::Display| ExportError::Encode(format!("DVD menu picture: {e}"));
    let mut enc = Encoder::new(cfg).map_err(|e| enc_err(&e))?;
    let w = 720usize;
    let input = Input { y: &planes[0], cb: &planes[1], cr: &planes[2], y_stride: w, c_stride: w / 2 };
    let mut packets = enc.encode(&input).map_err(|e| enc_err(&e))?;
    packets.extend(enc.flush().map_err(|e| enc_err(&e))?);
    let data: Vec<u8> = packets.into_iter().flat_map(|p| p.data).collect();
    if data.is_empty() {
        return Err(ExportError::Encode("DVD menu picture: the encoder wrote nothing".into()));
    }
    Ok(data)
}

/// Overlay area: the 720-wide picture minus a margin.
const MARGIN_X: i32 = 60;
const MARGIN_Y: i32 = 48;

/// One menu page being laid out: labels drawn into the 2-bit overlay, a rectangle per button.
struct Page {
    w: usize,
    h: usize,
    pixels: Vec<u8>,
    px: f32,
    y: f32,
    buttons: Vec<MenuButton>,
}

impl Page {
    fn new(picture_h: u32) -> Page {
        let h = picture_h as i32 - 2 * MARGIN_Y;
        let (w, h) = ((720 - 2 * MARGIN_X) as usize, h.max(1) as usize);
        Page { w, h, pixels: vec![0; w * h], px: picture_h as f32 / 18.0, y: 0.0, buttons: Vec::new() }
    }

    /// Draws `text` on the next row; returns its rectangle in picture pixels, if it fits.
    fn row(&mut self, text: &str) -> Option<(u16, u16, u16, u16)> {
        let st = TextStyle { family: cfa4_text::fonts::DEFAULT_FAMILY.into(), style: "Regular".into(), size: self.px, ..Default::default() };
        let l = layout(text, &st, &ParagraphStyle::default());
        let (mask, mx, my) = render::rasterize(&l, &render::at(0.0, self.y));
        let (mut x0, mut y0, mut x1, mut y1) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
        for yy in 0..mask.h {
            for xx in 0..mask.w {
                if mask.get(xx, yy) < 0.5 {
                    continue;
                }
                let (px, py) = (mx + xx as i32, my + yy as i32);
                let Some(cell) =
                    usize::try_from(py).ok().filter(|&r| r < self.h).and_then(|r| usize::try_from(px).ok().filter(|&c| c < self.w).map(|c| r * self.w + c))
                else {
                    continue;
                };
                if let Some(p) = self.pixels.get_mut(cell) {
                    *p = 1;
                }
                (x0, y0, x1, y1) = (x0.min(px), y0.min(py), x1.max(px), y1.max(py));
            }
        }
        self.y += self.px * 1.7;
        if x1 < x0 {
            return None;
        }
        let pad = 4;
        let abs = |v: i32, off: i32, hi: i32| u16::try_from((v + off).clamp(0, hi)).unwrap_or(0);
        Some((abs(x0 - pad, MARGIN_X, 719), abs(y0 - pad, MARGIN_Y, 575), abs(x1 + pad, MARGIN_X, 719), abs(y1 + pad, MARGIN_Y, 575)))
    }

    fn button(&mut self, text: &str, action: MenuAction) -> Result<()> {
        let rect = self.row(text).ok_or_else(|| bad(format!("the label {text:?} is empty or does not fit the menu")))?;
        self.buttons.push(MenuButton { rect, action });
        Ok(())
    }
}

fn finish_page(page: Page, picture: Vec<u8>, language: [u8; 2]) -> MenuSpec {
    let mut palette = [[16u8, 128, 128]; 16];
    palette[1] = [235, 128, 128]; // white
    palette[2] = [210, 146, 16]; // yellow (Y, Cr, Cb)
    palette[3] = [81, 240, 90]; // red
    MenuSpec {
        picture,
        overlay: Overlay { x: MARGIN_X as u16, y: MARGIN_Y as u16, w: page.w, h: page.h, pixels: page.pixels },
        palette,
        normal: ColorSet { index: [0, 1, 1, 1], alpha: [0, 15, 15, 15] },
        select: ColorSet { index: [0, 2, 2, 2], alpha: [0, 15, 15, 15] },
        activate: ColorSet { index: [0, 3, 3, 3], alpha: [0, 15, 15, 15] },
        buttons: page.buttons,
        language,
    }
}

/// The menus of `menu` for the title set `spec` (chapters from `spec.chapters`).
pub fn build(menu: &DvdMenu, spec: &TitleSetSpec) -> Result<DiscMenus> {
    let lang = menu.language.trim().to_ascii_lowercase();
    let language = match lang.as_bytes() {
        [a, b] if a.is_ascii_lowercase() && b.is_ascii_lowercase() => [*a, *b],
        _ => return Err(bad(format!("language {:?}: two letters, for example en", menu.language))),
    };
    let h: u32 = if spec.timing == Timing::Pal { 576 } else { 480 };
    let picture = if menu.background_image.trim().is_empty() {
        flat_picture(h, spec, background_ycbcr(&menu.background)?)?
    } else {
        coded_picture(h, spec, &image_planes(menu.background_image.trim(), h)?)?
    };
    let chapters = spec.chapters.len();
    let with_chapters = menu.chapter_menu && chapters > 1;
    if with_chapters && chapters > MAX_MENU_CHAPTERS {
        return Err(bad(format!(
            "the chapter menu lists at most {MAX_MENU_CHAPTERS} chapters, the title has {chapters}: switch the chapter menu off or set fewer chapter markers"
        )));
    }

    let mut main = Page::new(h);
    if !menu.title.trim().is_empty() {
        main.row(menu.title.trim());
    }
    main.button(&menu.play_label, MenuAction::PlayTitle(1))?;
    if with_chapters {
        main.button(&menu.chapters_label, MenuAction::ShowChapterMenu)?;
    }
    let main = finish_page(main, picture.clone(), language);

    let chapter_page = if with_chapters {
        let mut p = Page::new(h);
        for n in 1..=chapters {
            p.button(&menu.chapter_label.replace("{n}", &n.to_string()), MenuAction::PlayChapter(u16::try_from(n).unwrap_or(u16::MAX)))?;
        }
        p.button(&menu.back_label, MenuAction::ShowMainMenu)?;
        Some(finish_page(p, picture, language))
    } else {
        None
    };
    Ok(DiscMenus { main, chapters: chapter_page })
}

/// Rows (a heading and buttons) one menu page holds: the overlay is as high as the picture
/// minus its margins, a row takes 1.7 times the text size.
pub const MAX_MENU_ROWS: usize = 8;

/// The menus of a disc with several titles: the title menu (a button per title, and one that
/// opens the chapter menu of each title that has one) and each title's chapter menu. `titles`
/// are the sequence names and title sets in title order.
pub fn build_titles(menu: &DvdMenu, titles: &[(&str, &TitleSetSpec)]) -> Result<(MenuSpec, Vec<Option<MenuSpec>>)> {
    let Some((_, first)) = titles.first() else { return Err(bad("a disc needs at least one title")) };
    let lang = menu.language.trim().to_ascii_lowercase();
    let language = match lang.as_bytes() {
        [a, b] if a.is_ascii_lowercase() && b.is_ascii_lowercase() => [*a, *b],
        _ => return Err(bad(format!("language {:?}: two letters, for example en", menu.language))),
    };
    let h: u32 = if first.timing == Timing::Pal { 576 } else { 480 };
    let picture = if menu.background_image.trim().is_empty() {
        flat_picture(h, first, background_ycbcr(&menu.background)?)?
    } else {
        coded_picture(h, first, &image_planes(menu.background_image.trim(), h)?)?
    };
    let has_heading = !menu.title.trim().is_empty();
    let with_chapters: Vec<bool> = titles.iter().map(|(_, s)| menu.chapter_menu && s.chapters.len() > 1).collect();
    let rows = usize::from(has_heading) + titles.len() + with_chapters.iter().filter(|c| **c).count();
    if rows > MAX_MENU_ROWS {
        return Err(bad(format!(
            "the title menu holds {MAX_MENU_ROWS} rows (heading and buttons), this disc needs {rows}: use fewer titles, or switch the chapter menu off"
        )));
    }
    let mut main = Page::new(h);
    if has_heading {
        main.row(menu.title.trim());
    }
    for (i, (name, _)) in titles.iter().enumerate() {
        let n = u8::try_from(i + 1).unwrap_or(u8::MAX);
        main.button(&menu.title_label.replace("{n}", &n.to_string()).replace("{name}", name), MenuAction::PlayTitle(n))?;
        if with_chapters[i] {
            main.button(&format!("{}: {}", name, menu.chapters_label), MenuAction::ShowTitleChapterMenu(n))?;
        }
    }
    let main = finish_page(main, picture.clone(), language);
    let mut pages = Vec::with_capacity(titles.len());
    for ((name, spec), with) in titles.iter().zip(&with_chapters) {
        let chapters = spec.chapters.len();
        if !with {
            pages.push(None);
            continue;
        }
        if chapters > MAX_MENU_CHAPTERS {
            return Err(bad(format!("the chapter menu of {name:?} lists at most {MAX_MENU_CHAPTERS} chapters, it has {chapters}")));
        }
        let mut p = Page::new(h);
        for n in 1..=chapters {
            p.button(&menu.chapter_label.replace("{n}", &n.to_string()), MenuAction::PlayChapter(u16::try_from(n).unwrap_or(u16::MAX)))?;
        }
        p.button(&menu.back_label, MenuAction::ShowMainMenu)?;
        pages.push(Some(finish_page(p, picture.clone(), language)));
    }
    Ok((main, pages))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(chapters: usize) -> TitleSetSpec {
        TitleSetSpec {
            timing: Timing::Pal,
            widescreen: false,
            width: 720,
            audio: Vec::new(),
            subtitles: Vec::new(),
            chapters: (0..chapters as u64).map(|c| c * 90_000).collect(),
            region_mask: 0,
            parental_level: 0,
            parental_country: *b"XX",
        }
    }

    #[test]
    fn a_menu_has_a_play_button_and_a_chapter_menu_for_several_chapters() {
        let m = build(&DvdMenu { title: "Film".into(), ..Default::default() }, &spec(3)).unwrap();
        assert_eq!(m.main.buttons.len(), 2);
        assert_eq!(m.main.buttons[0].action, MenuAction::PlayTitle(1));
        assert_eq!(m.main.buttons[1].action, MenuAction::ShowChapterMenu);
        let c = m.chapters.unwrap();
        assert_eq!(c.buttons.len(), 4);
        assert_eq!(c.buttons[2].action, MenuAction::PlayChapter(3));
        assert_eq!(c.buttons[3].action, MenuAction::ShowMainMenu);
        assert_eq!(&m.main.picture[..4], &[0, 0, 1, 0xB3], "starts with a sequence header");
        assert!(m.main.overlay.pixels.contains(&1));
    }

    #[test]
    fn the_buttons_do_not_overlap_and_lie_in_the_picture() {
        let m = build(&DvdMenu::default(), &spec(5)).unwrap();
        for page in [&m.main, m.chapters.as_ref().unwrap()] {
            for (i, a) in page.buttons.iter().enumerate() {
                assert!(a.rect.0 <= a.rect.2 && a.rect.1 <= a.rect.3 && a.rect.2 < 720 && a.rect.3 < 576, "{:?}", a.rect);
                for b in &page.buttons[i + 1..] {
                    assert!(a.rect.3 < b.rect.1 || b.rect.3 < a.rect.1, "{:?} overlaps {:?}", a.rect, b.rect);
                }
            }
        }
    }

    #[test]
    fn a_disc_with_several_titles_lists_them_and_the_chapter_menus_of_those_that_have_one() {
        let (a, b) = (spec(3), spec(1));
        let (main, pages) = build_titles(&DvdMenu { title: "Disc".into(), ..Default::default() }, &[("Film", &a), ("Extra", &b)]).unwrap();
        let actions: Vec<MenuAction> = main.buttons.iter().map(|b| b.action).collect();
        assert_eq!(actions, [MenuAction::PlayTitle(1), MenuAction::ShowTitleChapterMenu(1), MenuAction::PlayTitle(2)]);
        assert!(pages[0].is_some() && pages[1].is_none());
        assert_eq!(pages[0].as_ref().unwrap().buttons.len(), 4);
    }

    #[test]
    fn too_many_rows_for_one_title_menu_are_refused_with_a_reason() {
        let s = spec(1);
        let many: Vec<(&str, &TitleSetSpec)> = (0..9).map(|_| ("T", &s)).collect();
        let e = build_titles(&DvdMenu::default(), &many).unwrap_err().to_string();
        assert!(e.contains("8 rows"), "{e}");
    }

    #[test]
    fn one_chapter_or_no_chapter_menu_gives_the_title_menu_only() {
        assert!(build(&DvdMenu::default(), &spec(1)).unwrap().chapters.is_none());
        assert!(build(&DvdMenu { chapter_menu: false, ..Default::default() }, &spec(4)).unwrap().chapters.is_none());
    }

    #[test]
    fn bad_settings_are_refused_with_a_reason() {
        let err = |m: DvdMenu, n| build(&m, &spec(n)).unwrap_err().to_string();
        assert!(err(DvdMenu { background: "blue".into(), ..Default::default() }, 1).contains("#rrggbb"));
        assert!(err(DvdMenu { language: "eng".into(), ..Default::default() }, 1).contains("two letters"));
        assert!(err(DvdMenu::default(), MAX_MENU_CHAPTERS + 1).contains("at most"));
        assert!(err(DvdMenu { play_label: " ".into(), ..Default::default() }, 1).contains("empty"));
    }

    #[test]
    fn the_background_colour_is_bt601_limited_range() {
        assert_eq!(background_ycbcr("#000000").unwrap(), [16, 128, 128]);
        assert_eq!(background_ycbcr("#ffffff").unwrap(), [235, 128, 128]);
    }

    #[test]
    fn settings_round_trip_and_missing_fields_take_defaults() {
        let m: DvdMenu = serde_json::from_str(r##"{"title":"A","chapterMenu":false}"##).unwrap();
        assert_eq!(m.title, "A");
        assert!(!m.chapter_menu);
        assert_eq!(m.play_label, "Play");
        assert_eq!(serde_json::from_str::<DvdMenu>(&serde_json::to_string(&m).unwrap()).unwrap(), m);
    }

    fn two_colour_png(name: &str) -> String {
        let dir = std::env::temp_dir().join(format!("cfa4-dvdmenu-bg-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name);
        let img = image::RgbImage::from_fn(64, 48, |x, _| if x < 32 { image::Rgb([220, 20, 20]) } else { image::Rgb([20, 20, 220]) });
        img.save(&path).unwrap();
        path.to_string_lossy().into_owned()
    }

    #[test]
    fn an_image_becomes_the_background_picture() {
        let png = two_colour_png("rb.png");
        let [y, cb, cr] = image_planes(&png, 576).unwrap();
        assert_eq!((y.len(), cb.len(), cr.len()), (720 * 576, 360 * 288, 360 * 288));
        let (l, r) = (100 + 100 * 720, 600 + 100 * 720);
        assert!(y[l] > 16 && y[l] < 235 && y[l] != y[r], "red and blue differ in luma");
        let (lc, rc) = (50 + 50 * 360, 300 + 50 * 360);
        assert!(cr[lc] > 128 && cr[rc] < 128, "red leans to Cr, blue away from it");
        assert!(cb[rc] > 128 && cb[lc] < 128, "blue leans to Cb");
        let flat = build(&DvdMenu::default(), &spec(1)).unwrap();
        let with = build(&DvdMenu { background_image: png.clone(), ..Default::default() }, &spec(1)).unwrap();
        assert_eq!(&with.main.picture[..4], &[0, 0, 1, 0xB3]);
        assert_ne!(with.main.picture, flat.main.picture);
        // ffmpeg as the oracle: the coded picture decodes to a red left and a blue right
        let Ok(ff) = std::process::Command::new("ffmpeg").arg("-version").output() else { return };
        let _ = ff;
        let m2v = std::path::Path::new(&png).with_extension("m2v");
        std::fs::write(&m2v, &with.main.picture).unwrap();
        let out = std::process::Command::new("ffmpeg")
            .args(["-v", "error", "-y", "-nostdin", "-i"])
            .arg(&m2v)
            .args(["-frames:v", "1", "-vf", "scale=720:576", "-pix_fmt", "rgb24", "-f", "rawvideo", "-"])
            .output()
            .unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        let px = |x: usize, y: usize| &out.stdout[(y * 720 + x) * 3..(y * 720 + x) * 3 + 3];
        let (a, b) = (px(100, 100), px(600, 100));
        assert!(a[0] > 150 && a[2] < 90, "left is red: {a:?}");
        assert!(b[2] > 150 && b[0] < 90, "right is blue: {b:?}");
    }

    #[test]
    fn a_missing_oversized_or_non_image_background_is_refused_by_name() {
        let err = |p: &str| build(&DvdMenu { background_image: p.into(), ..Default::default() }, &spec(1)).unwrap_err().to_string();
        assert!(err("/does/not/exist.png").contains("backgroundImage"));
        let dir = std::env::temp_dir().join(format!("cfa4-dvdmenu-bg-bad-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let junk = dir.join("junk.png");
        std::fs::write(&junk, b"not an image").unwrap();
        assert!(err(&junk.to_string_lossy()).contains("backgroundImage"));
        assert!(err(&dir.to_string_lossy()).contains("backgroundImage"), "a folder");
    }
}
