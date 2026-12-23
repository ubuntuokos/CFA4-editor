//! Page styles, content styles and letter styles of a credits sequence.
//!
//! Sizes are in pixels of a 1080-pixel-high frame and scale with the sequence height. A
//! [`Styling`] is plain serde JSON (`camelCase`), so the UI, the CLI and agents can pass one as a
//! command parameter or keep it next to the spreadsheet. Missing fields take their defaults and
//! the built-in styles are always available unless a style of the same name replaces them.

use serde::{Deserialize, Serialize};

/// How a page is shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Behaviour {
    /// A still card: fades in, holds, fades out.
    Card,
    /// Rolls up from below the frame to above it at a constant speed.
    #[default]
    Scroll,
    /// A one-line ticker: the blocks stand side by side and run from right to left.
    Crawl,
    /// A title: each block fills a graphics template (`.fcgt`, default: the centred title) and
    /// stands as a card of its own.
    Title,
    /// An opening credit (*a film by …*): like [`Behaviour::Title`], one graphic per block.
    Opening,
    /// A chapter title between parts (default: the boxed title).
    Chapter,
    /// A lower third (name and role over the picture), one graphic per block.
    #[serde(alias = "lowerthird", alias = "lower_third")]
    LowerThird,
}

impl Behaviour {
    /// Rolls and crawls move at a constant speed; cards, titles and lower thirds stand still.
    pub fn moves(self) -> bool {
        matches!(self, Behaviour::Scroll | Behaviour::Crawl)
    }

    /// Shown, held and faded like a card (cards and the template pages).
    pub fn is_card(self) -> bool {
        !self.moves()
    }

    /// Each block fills a graphics template instead of being laid out as text.
    pub fn uses_template(self) -> bool {
        self.default_template().is_some()
    }

    /// The built-in graphics template a template page uses when its style names none.
    pub fn default_template(self) -> Option<&'static str> {
        match self {
            Behaviour::Title | Behaviour::Opening => Some("builtin:title-centered"),
            Behaviour::Chapter => Some("builtin:title-boxed"),
            Behaviour::LowerThird => Some("builtin:lower-third-slab"),
            Behaviour::Card | Behaviour::Scroll | Behaviour::Crawl => None,
        }
    }
}

/// What is behind a page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BackgroundKind {
    /// Nothing: whatever is on the tracks below shows through (black on an empty sequence).
    #[default]
    None,
    Color,
    /// From `color` to `color2` along `angle`.
    Gradient,
    /// A still picture (`file`).
    Image,
    /// A video (`file`), from its start.
    Video,
}

/// How a picture or video background meets the frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BackgroundFit {
    /// Covers the whole frame; the overhang is cut off.
    #[default]
    Fill,
    /// Fits inside the frame, whole; the rest stays empty.
    Fit,
}

/// A page's background. It becomes its own clip below the page (it does not roll).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Background {
    pub kind: BackgroundKind,
    /// `#rrggbb`: the colour, or where the gradient starts.
    pub color: String,
    /// `#rrggbb`: where the gradient ends.
    pub color2: String,
    /// Gradient direction in degrees (0 = left to right, 90 = top to bottom).
    pub angle: f64,
    /// Picture or video: relative to the picture folder, or absolute.
    pub file: String,
    pub fit: BackgroundFit,
    /// 0–100 %.
    pub opacity: f64,
    /// Blur radius in pixels of a 1080-high frame (0 = sharp).
    pub blur: f64,
    /// Video: start it again from the beginning until the page ends (for loops such as an
    /// animated line-art scene); without it a video shorter than the page ends early.
    #[serde(rename = "loop", skip_serializing_if = "std::ops::Not::not")]
    pub repeat: bool,
}

impl Default for Background {
    fn default() -> Self {
        Background {
            kind: BackgroundKind::None,
            color: "#000000".into(),
            color2: "#202020".into(),
            angle: 90.0,
            file: String::new(),
            fit: BackgroundFit::Fill,
            opacity: 100.0,
            blur: 0.0,
            repeat: false,
        }
    }
}

impl Background {
    pub fn is_none(&self) -> bool {
        self.kind == BackgroundKind::None
    }
}

/// A page style (`Page Style` column).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PageStyle {
    pub name: String,
    pub behaviour: Behaviour,
    /// Card: frames on screen, fades included.
    pub card_frames: u32,
    /// Card: fade-in and fade-out length in frames (0 = cut).
    pub fade_in_frames: u32,
    pub fade_out_frames: u32,
    /// Scroll: pixels per frame (1080-high frame). Whole numbers avoid shimmer.
    pub scroll_px_per_frame: f64,
    /// Frames of empty screen after the page (negative: the next page starts earlier).
    pub gap_after_frames: i32,
    /// Crawl: the line's centre, as a fraction of the frame height from the top (0–1).
    pub crawl_line: f64,
    /// Crawl: space between blocks (pixels), besides their own gaps.
    pub crawl_gap: f64,
    /// What is behind the page.
    #[serde(skip_serializing_if = "Background::is_none")]
    pub background: Background,
    /// Transition into the next page: a video transition id (`cross_dissolve`, `push`, …) or
    /// `dissolve` / `push` / `slide` / `wipe`; empty = a cut. Only where the pages touch
    /// (page gap 0); it replaces the cards' fades at that cut.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub transition: String,
    /// Transition length in frames.
    pub transition_frames: u32,
    /// Values for the transition's own parameters, by parameter id or name (`transitionParams`:
    /// a number, `true`/`false`, a text, `#rrggbb`, `[x, y]` pixels, or an option's name or
    /// index), e.g. `{"text": "THE END"}` for `text reveal`. Others keep their defaults; a Text
    /// Reveal without a `text` types the next page's first line (F10-C20c).
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub transition_params: std::collections::BTreeMap<String, serde_json::Value>,
    /// Card: how the content comes in, over `entranceFrames`, from `entranceDistance` pixels away.
    pub entrance: Entrance,
    pub entrance_frames: u32,
    pub entrance_distance: f64,
    /// Card: each block comes in this many frames after the one before (0 = all together).
    pub stagger_frames: u32,
    /// Title, opening, chapter and lower-third pages: the graphics template each block fills
    /// (id, name or `.fcgt` path; empty = the page type's built-in one).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub template: String,
    /// Which text control of the template takes which part of the block: control id → `head`,
    /// `body`, `tail` or `voice` (empty = by the controls' ids: the name or title takes the body,
    /// the role or subtitle the head, the next free one the tail, a `voice` control the voice;
    /// without one the voice joins the head).
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub fields: std::collections::BTreeMap<String, String>,
}

impl Default for PageStyle {
    fn default() -> Self {
        PageStyle {
            name: "Scroll".into(),
            behaviour: Behaviour::Scroll,
            card_frames: 120,
            fade_in_frames: 12,
            fade_out_frames: 12,
            scroll_px_per_frame: 3.0,
            gap_after_frames: 0,
            crawl_line: 0.85,
            crawl_gap: 120.0,
            background: Background::default(),
            transition: String::new(),
            transition_frames: 12,
            transition_params: Default::default(),
            entrance: Entrance::None,
            entrance_frames: 18,
            entrance_distance: 120.0,
            stagger_frames: 0,
            template: String::new(),
            fields: Default::default(),
        }
    }
}

/// Head and tail beside the body, or above and below it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Orientation {
    /// Head left of the spine, body right of it, tail right of the body.
    Horizontal,
    /// Head above the body, tail below it.
    #[default]
    Vertical,
}

/// How several body cells are arranged.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BodyLayout {
    /// Cells in `columns` columns, row by row.
    #[default]
    Grid,
    /// Cells run on in one wrapped paragraph, joined by `flowSeparator`.
    Flow,
    /// Each cell is a wrapped paragraph.
    Paragraphs,
}

/// Horizontal alignment.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Align {
    Left,
    #[default]
    Center,
    Right,
}

impl Align {
    /// The text layer's `align` choice index (Left, Center, Right, Justify).
    pub fn choice(self) -> u32 {
        match self {
            Align::Left => 0,
            Align::Center => 1,
            Align::Right => 2,
        }
    }
}

/// The look of a piece of text.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct LetterStyle {
    pub font: String,
    pub font_style: String,
    pub size: f64,
    /// `#rrggbb`.
    pub color: String,
    /// 1/1000 em.
    pub tracking: f64,
    pub all_caps: bool,
    /// Pixels added to the natural line height.
    pub leading: f64,
    /// F10-C18d: degrees of arc the text's width spans (positive arches upward; 0 = straight).
    #[serde(skip_serializing_if = "is_zero")]
    pub arc: f64,
    /// Degrees about the horizontal axis (positive leans the top away).
    #[serde(skip_serializing_if = "is_zero")]
    pub perspective_tilt: f64,
    /// Degrees about the vertical axis (positive turns the right side away).
    #[serde(skip_serializing_if = "is_zero")]
    pub perspective_turn: f64,
    /// Viewing distance of the perspective (pixels).
    #[serde(skip_serializing_if = "is_default_distance")]
    pub perspective_distance: f64,
    /// A soft light around the letters.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub glow: Option<GlowStyle>,
    /// Letters, words or lines coming in one after another.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub animate: Option<LetterAnimation>,
    /// A wipe that uncovers the text.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reveal: Option<RevealStyle>,
}

/// Default viewing distance of a letter style's perspective (pixels).
pub const PERSPECTIVE_DISTANCE: f64 = 1000.0;

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

fn is_default_distance(v: &f64) -> bool {
    *v == PERSPECTIVE_DISTANCE
}

impl Default for LetterStyle {
    fn default() -> Self {
        LetterStyle {
            font: "Inter".into(),
            font_style: "Regular".into(),
            size: 40.0,
            color: "#ffffff".into(),
            tracking: 0.0,
            all_caps: false,
            leading: 6.0,
            arc: 0.0,
            perspective_tilt: 0.0,
            perspective_turn: 0.0,
            perspective_distance: PERSPECTIVE_DISTANCE,
            glow: None,
            animate: None,
            reveal: None,
        }
    }
}

/// A letter style's glow (F10-C18d), as the text layer's *Glow*.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GlowStyle {
    /// `#rrggbb`.
    pub color: String,
    /// Percent.
    pub opacity: f64,
    /// Spread (pixels).
    pub size: f64,
    pub blur: f64,
}

impl Default for GlowStyle {
    fn default() -> Self {
        GlowStyle { color: "#ffe699".into(), opacity: 80.0, size: 4.0, blur: 24.0 }
    }
}

/// What comes in one after another.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AnimUnit {
    #[default]
    Letters,
    Words,
    Lines,
}

/// In which order the units come in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AnimOrder {
    #[default]
    Forward,
    Backward,
    FromCenter,
    /// Shuffled, the same way every time.
    Random,
}

/// A letter style's character animation (F10-C18d), as the text layer's *Character Animation*:
/// each unit eases from the start state (offset, scale, rotation, opacity) to its place.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct LetterAnimation {
    pub unit: AnimUnit,
    pub order: AnimOrder,
    /// Percent: 0 one unit after another, 100 all together.
    pub overlap: f64,
    /// Where each unit starts, relative to its place (pixels).
    pub offset: [f64; 2],
    /// Percent.
    pub scale: f64,
    /// Degrees.
    pub rotation: f64,
    /// Percent.
    pub opacity: f64,
    /// How long the whole text takes to come in.
    pub frames: u32,
}

impl Default for LetterAnimation {
    fn default() -> Self {
        LetterAnimation {
            unit: AnimUnit::Letters,
            order: AnimOrder::Forward,
            overlap: 50.0,
            offset: [0.0, 40.0],
            scale: 100.0,
            rotation: 0.0,
            opacity: 0.0,
            frames: 24,
        }
    }
}

/// Which way a reveal uncovers the text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RevealDirection {
    #[default]
    LeftToRight,
    RightToLeft,
    TopToBottom,
    BottomToTop,
    FromCenter,
}

/// A letter style's reveal (F10-C18d), as the text layer's *Reveal*.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct RevealStyle {
    pub direction: RevealDirection,
    /// Width of the soft edge (pixels).
    pub softness: f64,
    pub frames: u32,
}

impl Default for RevealStyle {
    fn default() -> Self {
        RevealStyle { direction: RevealDirection::LeftToRight, softness: 40.0, frames: 24 }
    }
}

impl LetterStyle {
    fn with(size: f64, style: &str) -> Self {
        LetterStyle { size, font_style: style.into(), ..Default::default() }
    }
}

/// Where a portrait stands next to its name.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PortraitSide {
    #[default]
    Above,
    Left,
}

/// How a card's content comes in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Entrance {
    /// Only the card's fade.
    #[default]
    None,
    /// From the right, moving left.
    SlideLeft,
    /// From the left, moving right.
    SlideRight,
    /// From below, moving up.
    SlideUp,
    /// From above, moving down.
    SlideDown,
}

impl Entrance {
    /// Where the content starts, relative to where it ends (unit vector).
    pub fn from(self) -> (f64, f64) {
        match self {
            Entrance::None => (0.0, 0.0),
            Entrance::SlideLeft => (1.0, 0.0),
            Entrance::SlideRight => (-1.0, 0.0),
            Entrance::SlideUp => (0.0, 1.0),
            Entrance::SlideDown => (0.0, -1.0),
        }
    }
}

/// A content style (`Content Style` column).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ContentStyle {
    pub name: String,
    pub orientation: Orientation,
    pub layout: BodyLayout,
    /// Grid columns (1–16).
    pub columns: u32,
    /// Alignment of the block on the spine (vertical orientation) and of its text.
    pub align: Align,
    pub body: LetterStyle,
    pub head: LetterStyle,
    pub tail: LetterStyle,
    /// Gap between head and body (and body and tail).
    pub head_gap: f64,
    pub tail_gap: f64,
    /// Gap between grid columns.
    pub column_gap: f64,
    /// Gap between paragraphs.
    pub paragraph_gap: f64,
    /// Wrap width of flow and paragraphs layouts.
    pub wrap_width: f64,
    pub flow_separator: String,
    /// Minimum space above and below the block.
    pub margin: f64,
    /// Horizontal orientation: how heads stand in their column (`right`: against the body).
    pub head_align: Align,
    /// Horizontal orientation: every head of this style on a page gets the widest one's width,
    /// so with `headAlign: left` the heads form one even column.
    pub harmonize_heads: bool,
    /// Grid layout: every body column of this style on a page gets the widest column's width
    /// (Cinecred's "Harmonize Column Widths"), so tails and multi-column grids line up across
    /// blocks.
    pub harmonize_body: bool,
    /// Horizontal orientation: a leader (e.g. `.` or ` .`) repeated from the end of the head to
    /// the body; empty = none.
    pub leader: String,
    /// Space between the leader and the text on either side.
    pub leader_gap: f64,
    /// Portraits (`{{Pic face.jpg}} Name`): their height, side and gap to the name.
    pub portrait_height: f64,
    pub portrait_side: PortraitSide,
    pub portrait_gap: f64,
    /// Voices (`Voice` column, F10-C16): their letter style, a label before each name (e.g.
    /// `voice: `, `hangja: `; empty = none) and the space between them and the body: beside it
    /// (horizontal orientation, a column of their own) or below it (vertical).
    pub voice: LetterStyle,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub voice_label: String,
    pub voice_gap: f64,
}

impl Default for ContentStyle {
    fn default() -> Self {
        ContentStyle {
            name: "Centered".into(),
            orientation: Orientation::Vertical,
            layout: BodyLayout::Grid,
            columns: 1,
            align: Align::Center,
            body: LetterStyle::default(),
            head: LetterStyle { size: 30.0, color: "#c8c8c8".into(), tracking: 80.0, all_caps: true, ..Default::default() },
            tail: LetterStyle { size: 30.0, color: "#c8c8c8".into(), ..Default::default() },
            head_gap: 12.0,
            tail_gap: 12.0,
            column_gap: 64.0,
            paragraph_gap: 24.0,
            wrap_width: 1200.0,
            flow_separator: "  •  ".into(),
            margin: 0.0,
            head_align: Align::Right,
            harmonize_heads: false,
            harmonize_body: false,
            leader: String::new(),
            leader_gap: 16.0,
            portrait_height: 220.0,
            portrait_side: PortraitSide::Above,
            portrait_gap: 16.0,
            voice: LetterStyle { size: 34.0, color: "#c8c8c8".into(), font_style: "Italic".into(), ..Default::default() },
            voice_label: String::new(),
            voice_gap: 48.0,
        }
    }
}

/// Everything that styles a credits sequence.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Styling {
    /// Pixels of one gap unit (an empty row).
    pub unit_px: f64,
    /// Used when the spreadsheet names no page style.
    pub default_page_style: String,
    /// Used when the spreadsheet names no content style.
    pub default_content_style: String,
    pub page_styles: Vec<PageStyle>,
    pub content_styles: Vec<ContentStyle>,
    /// Letter styles for parts of a cell (`{{Style Name}}`), see [`crate::markup`].
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub inline_styles: Vec<crate::markup::InlineStyle>,
}

impl Default for Styling {
    fn default() -> Self {
        Styling {
            unit_px: 32.0,
            default_page_style: "Scroll".into(),
            default_content_style: "Gutter".into(),
            page_styles: vec![],
            content_styles: vec![],
            inline_styles: vec![],
        }
    }
}

fn norm(s: &str) -> String {
    s.trim().to_lowercase()
}

/// The built-in page styles: `Scroll`, `Card` and `Crawl` (4 px per frame, near the bottom), and
/// the template pages `Title`, `Opening`, `Chapter` and `LowerThird` (a second apart).
pub fn builtin_page_styles() -> Vec<PageStyle> {
    let tpl = |name: &str, behaviour: Behaviour, card_frames: u32, fade: u32, gap: i32| PageStyle {
        name: name.into(),
        behaviour,
        card_frames,
        fade_in_frames: fade,
        fade_out_frames: fade,
        gap_after_frames: gap,
        ..PageStyle::default()
    };
    vec![
        PageStyle::default(),
        PageStyle { name: "Card".into(), behaviour: Behaviour::Card, ..PageStyle::default() },
        PageStyle { name: "Crawl".into(), behaviour: Behaviour::Crawl, scroll_px_per_frame: 4.0, ..PageStyle::default() },
        tpl("Title", Behaviour::Title, 150, 18, 0),
        tpl("Opening", Behaviour::Opening, 120, 12, 12),
        tpl("Chapter", Behaviour::Chapter, 96, 12, 0),
        tpl("LowerThird", Behaviour::LowerThird, 150, 9, 25),
    ]
}

/// The built-in page style a Hungarian, other-language or spaced name stands for (`Alsó sáv`,
/// `Lower Third`, `Bauchbinde`).
fn builtin_page_alias(n: &str) -> Option<&'static str> {
    let k: String = n.chars().filter(|c| !matches!(c, ' ' | '-' | '_')).collect();
    Some(match k.as_str() {
        "cím" | "főcím" => "Title",
        "nyitó" | "nyitóképsor" | "openingcredits" | "openingtitles" => "Opening",
        "fejezet" | "fejezetcím" | "chaptertitle" => "Chapter",
        "lowerthird" | "alsósáv" | "alsóharmad" => "LowerThird",
        // F10-C25b: the built-in page styles in every finished CFA4 language
        _ => return crate::lexicon::page(&k),
    })
}

/// The video transition a page style's `transition` names, or `None` for a cut.
pub fn transition_id(name: &str) -> Option<String> {
    let n = norm(name);
    let id = match n.as_str() {
        "" | "none" | "cut" => return None,
        "dissolve" | "crossdissolve" | "cross dissolve" | "áttűnés" => "cross_dissolve",
        "push" | "eltolás" => "push",
        "slide" => "slide",
        "wipe" => "wipe",
        "dip" | "dip to black" => "dip_to_black",
        // F10-C20c: the light, blur, camera, mask and typographic transitions by a short or
        // Hungarian name (English names and ids work as they are)
        "villanás" | "vaku" => "flash",
        "fényszivárgás" | "fényfolt" => "light_leak",
        "ragyogás" => "glow",
        "elmosás" | "elmosásos áttűnés" | "blur" => "blur_dissolve",
        "zoom" | "kamera" | "ráközelítés" => "cross_zoom",
        "kameramozgás" | "camera" | "camera move" => "motion_camera",
        "mask" | "maszk" | "maszkos feltárás" => "mask_reveal",
        "text" | "typography" | "szöveg" | "szöveges feltárás" | "tipográfia" | "tipográfiai" => "text_reveal",
        // F10-C25b: the transitions in every finished CFA4 language
        _ => match crate::lexicon::transition(&crate::lexicon::compact(&n)) {
            Some(None) => return None,
            Some(Some(id)) => id,
            None => n.as_str(),
        },
    };
    Some(id.to_string())
}

/// Most `transitionParams` entries read, and longest text value kept.
const MAX_TRANSITION_PARAMS: usize = 32;
const MAX_TRANSITION_TEXT: usize = 256;

/// The transition parameter values `raw` gives for the video transition `id` on page `page`
/// (1-based; its spreadsheet row is `row`), checked against its parameters, with a warning for
/// each one left out (no such parameter, or a value of the wrong kind). Numbers are kept within
/// the parameter's range.
pub fn transition_params(
    id: &str,
    raw: &std::collections::BTreeMap<String, serde_json::Value>,
    (page, row): (usize, usize),
    warn: &mut dyn FnMut(usize, String),
) -> Vec<(String, cfa4_project::ParamValue)> {
    use cfa4_project::{ParamKind, ParamValue};
    use serde_json::Value;
    let mut out = Vec::new();
    let Some(def) = cfa4_project::vtransition::find_transition(id, cfa4_project::EffectKind::VideoTransition) else { return out };
    for (key, v) in raw.iter().take(MAX_TRANSITION_PARAMS) {
        let k = norm(key);
        let Some(p) = def.params.iter().find(|p| p.id == k || p.label.to_lowercase() == k) else {
            warn(row, format!("page {page}: transition `{}` has no parameter `{}`; it is left out", def.name, shown(key)));
            continue;
        };
        let value = match (&p.kind, v) {
            (ParamKind::Float { min, max, .. }, Value::Number(n)) => n.as_f64().filter(|x| x.is_finite()).map(|x| ParamValue::Float(x.clamp(*min, *max))),
            (ParamKind::Angle, Value::Number(n)) => n.as_f64().filter(|x| x.is_finite() && x.abs() <= 1e6).map(ParamValue::Float),
            (ParamKind::Bool, Value::Bool(b)) => Some(ParamValue::Bool(*b)),
            (ParamKind::Choice(opts), Value::Number(n)) => {
                n.as_u64().filter(|i| *i < opts.len() as u64).and_then(|i| u32::try_from(i).ok()).map(ParamValue::Choice)
            }
            (ParamKind::Choice(opts), Value::String(s)) => {
                opts.iter().position(|o| o.to_lowercase() == norm(s)).and_then(|i| u32::try_from(i).ok()).map(ParamValue::Choice)
            }
            (ParamKind::Text, Value::String(s)) => Some(ParamValue::Text(s.chars().take(MAX_TRANSITION_TEXT).collect())),
            (ParamKind::Color, Value::String(s)) => parse_color(s).map(ParamValue::Color),
            (ParamKind::Point, Value::Array(a)) => match (a.first().and_then(Value::as_f64), a.get(1).and_then(Value::as_f64), a.len()) {
                (Some(x), Some(y), 2) if x.is_finite() && y.is_finite() && x.abs() <= 1e6 && y.abs() <= 1e6 => {
                    Some(ParamValue::Vec2(cfa4_geom::Vec2::new(x, y)))
                }
                _ => None,
            },
            _ => None,
        };
        match value {
            Some(v) => out.push((p.id.to_string(), v)),
            None => warn(
                row,
                format!(
                    "page {page}: transition `{}`: `{}` cannot be `{}`; it keeps its default",
                    def.name,
                    shown(key),
                    shown(&v.as_str().map_or_else(|| v.to_string(), str::to_string))
                ),
            ),
        }
    }
    if raw.len() > MAX_TRANSITION_PARAMS {
        warn(row, format!("page {page}: transition `{}`: only the first {MAX_TRANSITION_PARAMS} parameters are read", def.name));
    }
    out
}

/// A value from a styling file as a note shows it: trimmed, at most 40 characters, no backticks.
fn shown(s: &str) -> String {
    s.trim().chars().take(40).map(|c| if c == '`' { '\'' } else { c }).collect()
}

/// The built-in content styles (original CFA4 designs).
pub fn builtin_content_styles() -> Vec<ContentStyle> {
    let base = ContentStyle::default();
    vec![
        // Role left of the spine, names right of it.
        ContentStyle {
            name: "Gutter".into(),
            orientation: Orientation::Horizontal,
            head: LetterStyle { size: 34.0, color: "#c8c8c8".into(), ..Default::default() },
            head_gap: 40.0,
            tail_gap: 40.0,
            ..base.clone()
        },
        ContentStyle { name: "Centered".into(), ..base.clone() },
        // Faces above names, four to a row.
        ContentStyle { name: "Portraits".into(), columns: 4, body: LetterStyle::with(32.0, "Regular"), column_gap: 48.0, paragraph_gap: 40.0, ..base.clone() },
        // Roles in an even left column, dots to the names.
        ContentStyle {
            name: "Leaders".into(),
            orientation: Orientation::Horizontal,
            head: LetterStyle { size: 34.0, color: "#c8c8c8".into(), ..Default::default() },
            head_gap: 120.0,
            tail_gap: 40.0,
            head_align: Align::Left,
            harmonize_heads: true,
            leader: " .".into(),
            ..base.clone()
        },
        // Character left of the spine, actor right of it, the voice in a third column (F10-C16).
        ContentStyle {
            name: "Voices".into(),
            orientation: Orientation::Horizontal,
            head: LetterStyle { size: 34.0, color: "#c8c8c8".into(), ..Default::default() },
            head_gap: 40.0,
            tail_gap: 40.0,
            voice_gap: 56.0,
            ..base.clone()
        },
        ContentStyle {
            name: "Heading".into(),
            body: LetterStyle { tracking: 120.0, all_caps: true, ..LetterStyle::with(64.0, "Bold") },
            margin: 24.0,
            ..base.clone()
        },
        ContentStyle { name: "Title".into(), body: LetterStyle::with(96.0, "SemiBold"), head: LetterStyle::with(36.0, "Regular"), ..base.clone() },
        ContentStyle { name: "Grid".into(), columns: 3, body: LetterStyle::with(36.0, "Regular"), ..base.clone() },
        ContentStyle { name: "Bullets".into(), layout: BodyLayout::Flow, body: LetterStyle::with(36.0, "Regular"), ..base.clone() },
        ContentStyle {
            name: "Paragraphs".into(),
            layout: BodyLayout::Paragraphs,
            body: LetterStyle { leading: 10.0, ..LetterStyle::with(34.0, "Regular") },
            wrap_width: 1100.0,
            ..base
        },
    ]
}

impl Styling {
    /// Parse a styling from JSON.
    pub fn from_json(s: &str) -> Result<Styling, crate::CreditsError> {
        if s.len() > 4 << 20 {
            return Err(crate::CreditsError::TooLarge("the styling is larger than 4 MiB".into()));
        }
        serde_json::from_str(s).map_err(|e| crate::CreditsError::Styling(e.to_string()))
    }

    /// The page style called `name` (case-insensitive): the styling's own first, then a built-in.
    pub fn page_style(&self, name: &str) -> Option<PageStyle> {
        let n = norm(name);
        let builtin = builtin_page_alias(&n).map(str::to_lowercase).unwrap_or_else(|| n.clone());
        self.page_styles.iter().find(|p| norm(&p.name) == n).cloned().or_else(|| builtin_page_styles().into_iter().find(|p| norm(&p.name) == builtin))
    }

    /// The inline style called `name` (case-insensitive; built-ins also by their Hungarian name):
    /// the styling's own first, then a built-in.
    pub fn inline_style(&self, name: &str) -> Option<crate::markup::InlineStyle> {
        let n = norm(name);
        self.inline_styles
            .iter()
            .find(|c| norm(&c.name) == n)
            .cloned()
            .or_else(|| crate::markup::builtin_inline_styles().into_iter().find(|(c, hu)| norm(&c.name) == n || *hu == n).map(|(c, _)| c))
    }

    /// The content style called `name` (case-insensitive): the styling's own first, then a built-in.
    pub fn content_style(&self, name: &str) -> Option<ContentStyle> {
        let n = norm(name);
        self.content_styles.iter().find(|c| norm(&c.name) == n).cloned().or_else(|| builtin_content_styles().into_iter().find(|c| norm(&c.name) == n))
    }

    /// Every style name a spreadsheet can use.
    pub fn names(&self) -> (Vec<String>, Vec<String>) {
        let mut pages: Vec<String> = self.page_styles.iter().map(|p| p.name.clone()).collect();
        for p in builtin_page_styles() {
            if !pages.iter().any(|n| norm(n) == norm(&p.name)) {
                pages.push(p.name);
            }
        }
        let mut contents: Vec<String> = self.content_styles.iter().map(|c| c.name.clone()).collect();
        for c in builtin_content_styles() {
            if !contents.iter().any(|n| norm(n) == norm(&c.name)) {
                contents.push(c.name);
            }
        }
        (pages, contents)
    }
}

/// Parse `#rrggbb` (or `rrggbb`, `#rgb`) into linear-agnostic sRGB floats; `None` if malformed.
pub fn parse_color(s: &str) -> Option<[f32; 4]> {
    let h = s.trim().trim_start_matches('#');
    let digits: Vec<u32> = h.chars().map(|c| c.to_digit(16)).collect::<Option<Vec<_>>>()?;
    let (r, g, b) = match digits.as_slice() {
        [r, g, b] => (r * 17, g * 17, b * 17),
        [r1, r2, g1, g2, b1, b2] => (r1 * 16 + r2, g1 * 16 + g2, b1 * 16 + b2),
        _ => return None,
    };
    Some([r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, 1.0])
}
