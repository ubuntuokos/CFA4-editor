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
    /// Label of a chapter button; `{n}` is the chapter number.
    pub chapter_label: String,
    pub back_label: String,
    /// Background colour as `#rrggbb`.
    pub background: String,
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
            chapter_label: "Chapter {n}".into(),
            back_label: "Back".into(),
            background: "#102040".into(),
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

/// A flat 720 x `h` MPEG-2 I picture (sequence header, GOP header, picture).
fn flat_picture(h: u32, spec: &TitleSetSpec, ycbcr: [u8; 3]) -> Result<Vec<u8>> {
    let (num, den) = if spec.timing == Timing::Pal { (25, 1) } else { (30_000, 1_001) };
    let mut cfg = Config::new(720, h, num, den);
    cfg.gop = 1;
    cfg.b_frames = 0;
    cfg.scene_cut = false;
    cfg.threads = false;
    cfg.aspect = if spec.widescreen { AspectRatio::Dar16x9 } else { AspectRatio::Dar4x3 };
    let enc_err = |e: &dyn std::fmt::Display| ExportError::Encode(format!("DVD menu picture: {e}"));
    let mut enc = Encoder::new(cfg).map_err(|e| enc_err(&e))?;
    let (w, h) = (720usize, h as usize);
    let y = vec![ycbcr[0]; w * h];
    let cb = vec![ycbcr[1]; (w / 2) * (h / 2)];
    let cr = vec![ycbcr[2]; (w / 2) * (h / 2)];
    let input = Input { y: &y, cb: &cb, cr: &cr, y_stride: w, c_stride: w / 2 };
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
    let picture = flat_picture(h, spec, background_ycbcr(&menu.background)?)?;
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
}
