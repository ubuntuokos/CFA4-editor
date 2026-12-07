//! Credits templates (`.cfa4credtpl`): a look for credits – the styling (page and content styles,
//! backgrounds, transitions, entrances, inline styles), an optional fitting length, and a sample
//! sheet that shows the page structure the styles are made for.
//!
//! Versioned JSON (`format: "cfa4.credits-template"`, `version: 1`; newer versions are refused,
//! unknown fields are ignored). A template names itself (`id`, `name`, `description`), where it
//! came from (`source`) and under what licence it may be used (`license`). Templates come in three
//! kinds: **built in** (original CFA4 designs in code, `MIT OR Apache-2.0` by the owner's
//! decision), **user** (files in the data directory) and **project** (kept with a project).
//!
//! F10-C17 (CFA4-TITLE-CREDITS-001 3.2, Q7, Q16, Q17): beside where it is kept, a template says
//! what it is made for ([`Kind`], the plan's ten content kinds; inferred from its page styles
//! when it names none) and for which film genres ([`crate::genre`]); it carries the graphics
//! templates (`.fcgt`) its title, chapter and lower-third pages fill, so it works on another
//! machine; and a template saved from finished credits keeps their structure but not their
//! content: the names become placeholders ([`sample_from_table`]).

use serde::{Deserialize, Serialize};

use cfa4_project::gtemplate::GraphicsTemplate;

use crate::sheet::Column;
use crate::style::{Background, BackgroundKind, Behaviour, Entrance, PageStyle, Styling};
use crate::{ContentStyle, CreditsError};

pub const FORMAT: &str = "cfa4.credits-template";
pub const VERSION: u32 = 1;
pub const EXTENSION: &str = "cfa4credtpl";
/// Largest template accepted.
pub const MAX_TEMPLATE_BYTES: usize = 8 << 20;
/// The licence of the built-in templates.
pub const BUILTIN_LICENSE: &str = "MIT OR Apache-2.0";
/// Most rows a sample keeps.
pub const MAX_SAMPLE_ROWS: usize = 200;
/// Most graphics templates one credits template carries.
pub const MAX_GRAPHICS: usize = 32;
/// Most kinds and genres one template names.
const MAX_TAGS: usize = 64;

/// What a template is made for: the ten content kinds of CFA4-TITLE-CREDITS-001 3.2 (Q7).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Kind {
    /// Film openings: main title and opening credits.
    Opening,
    /// Film endings: end cards and the end roll.
    Closing,
    /// Classic credits: still cards one after another.
    Classic,
    /// Rolling credits.
    Roll,
    /// Cast introductions: faces, characters and voices.
    CastIntro,
    /// Documentary titles: speakers, places, chapters.
    Documentary,
    /// Lower thirds.
    LowerThird,
    /// Chapter titles.
    Chapter,
    /// Animated text: words and lines that come in one by one.
    AnimatedText,
    /// Show and broadcast graphics: tickers, bands, show titles.
    Broadcast,
}

impl Kind {
    pub const ALL: [Kind; 10] = [
        Kind::Opening,
        Kind::Closing,
        Kind::Classic,
        Kind::Roll,
        Kind::CastIntro,
        Kind::Documentary,
        Kind::LowerThird,
        Kind::Chapter,
        Kind::AnimatedText,
        Kind::Broadcast,
    ];

    /// The id in a template file.
    pub fn id(self) -> &'static str {
        match self {
            Kind::Opening => "opening",
            Kind::Closing => "closing",
            Kind::Classic => "classic",
            Kind::Roll => "roll",
            Kind::CastIntro => "castIntro",
            Kind::Documentary => "documentary",
            Kind::LowerThird => "lowerThird",
            Kind::Chapter => "chapter",
            Kind::AnimatedText => "animatedText",
            Kind::Broadcast => "broadcast",
        }
    }

    /// The English name (the GUI translates it).
    pub fn name(self) -> &'static str {
        match self {
            Kind::Opening => "Film Openings",
            Kind::Closing => "Film Endings",
            Kind::Classic => "Classic Credits",
            Kind::Roll => "Rolling Credits",
            Kind::CastIntro => "Cast Introductions",
            Kind::Documentary => "Documentary Titles",
            Kind::LowerThird => "Lower Thirds",
            Kind::Chapter => "Chapter Titles",
            Kind::AnimatedText => "Animated Text",
            Kind::Broadcast => "Show and Broadcast Graphics",
        }
    }

    /// From an id (case and `-` / `_` / spaces ignored).
    pub fn from_id(s: &str) -> Option<Kind> {
        let n: String = s.chars().filter(|c| !matches!(c, ' ' | '-' | '_')).flat_map(char::to_lowercase).collect();
        Kind::ALL.into_iter().find(|k| k.id().to_lowercase() == n)
    }
}

/// Where a template is kept.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Category {
    Builtin,
    #[default]
    User,
    Project,
}

/// A credits template.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct CreditsTemplate {
    pub format: String,
    pub version: u32,
    /// Stable identifier (lower case, `-`): built-in ids start with `cfa4-`.
    pub id: String,
    pub name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub description: String,
    pub category: Category,
    /// Who made it, or where it came from.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub source: String,
    /// The licence it may be used under (SPDX expression or free text).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub license: String,
    pub styling: Styling,
    /// A sample sheet (rows, header first) showing the pages and blocks the styles are made for.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub sample: Vec<Vec<String>>,
    /// Optional total length (ticks) the credits are fitted to when made from the template.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fit: Option<crate::fit::Fit>,
    /// What it is made for ([`Kind`] ids); empty = inferred from the page styles ([`Self::kinds`]).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub kinds: Vec<String>,
    /// The film genres it suits (genre ids, [`crate::genre`]).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub genres: Vec<String>,
    /// Names of the genres it names that are not built in (the user's own), so they travel with it.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub genre_names: Vec<crate::genre::Genre>,
    /// The graphics templates its title, chapter and lower-third pages fill (their `template`
    /// names one of these by id), so the template works where those files are not installed.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub graphics: Vec<GraphicsTemplate>,
}

impl Default for CreditsTemplate {
    fn default() -> Self {
        CreditsTemplate {
            format: FORMAT.into(),
            version: VERSION,
            id: String::new(),
            name: String::new(),
            description: String::new(),
            category: Category::User,
            source: String::new(),
            license: String::new(),
            styling: Styling::default(),
            sample: Vec::new(),
            fit: None,
            kinds: Vec::new(),
            genres: Vec::new(),
            genre_names: Vec::new(),
            graphics: Vec::new(),
        }
    }
}

/// An identifier from a name: lower case letters and digits, `-` between words.
pub fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.trim().chars().flat_map(char::to_lowercase) {
        if c.is_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
        if out.len() > 64 {
            break;
        }
    }
    let out = out.trim_end_matches('-').to_string();
    if out.is_empty() { "template".into() } else { out }
}

impl CreditsTemplate {
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<CreditsTemplate, CreditsError> {
        if bytes.len() > MAX_TEMPLATE_BYTES {
            return Err(CreditsError::TooLarge(format!("the credits template is larger than {} MiB", MAX_TEMPLATE_BYTES >> 20)));
        }
        let t: CreditsTemplate = serde_json::from_slice(bytes).map_err(|e| CreditsError::Format(format!("damaged credits template: {e}")))?;
        if t.format != FORMAT {
            return Err(CreditsError::Format(format!("not a credits template (format `{}`)", t.format)));
        }
        if t.version > VERSION {
            return Err(CreditsError::Format(format!("the credits template is version {}; this CFA4 reads up to {VERSION}", t.version)));
        }
        if t.name.trim().is_empty() {
            return Err(CreditsError::Format("the credits template has no name".into()));
        }
        let limits = crate::table::Limits::default();
        if t.sample.len() > limits.max_rows || t.sample.iter().any(|r| r.len() > limits.max_cols) {
            return Err(CreditsError::TooLarge("the template's sample exceeds the row or column limit".into()));
        }
        if t.kinds.len() > MAX_TAGS || t.genres.len() > MAX_TAGS || t.genre_names.len() > MAX_TAGS {
            return Err(CreditsError::TooLarge(format!("the credits template names more than {MAX_TAGS} kinds or genres")));
        }
        if t.graphics.len() > MAX_GRAPHICS {
            return Err(CreditsError::TooLarge(format!("the credits template carries more than {MAX_GRAPHICS} graphics templates")));
        }
        for g in &t.graphics {
            g.validate().map_err(|e| CreditsError::Format(format!("the credits template's graphics template `{}`: {e}", g.name)))?;
        }
        Ok(t)
    }

    /// What the template is made for: the kinds it names, or else what its page styles show.
    pub fn kinds(&self) -> Vec<Kind> {
        let mut named: Vec<Kind> = self.kinds.iter().filter_map(|k| Kind::from_id(k)).collect();
        if named.is_empty() {
            named = infer_kinds(&self.styling);
        }
        named.sort();
        named.dedup();
        named
    }

    /// Whether the template suits genre `id`.
    pub fn has_genre(&self, id: &str) -> bool {
        self.genres.iter().any(|g| g.eq_ignore_ascii_case(id.trim()))
    }

    /// The sample sheet as CSV text (for a new spreadsheet to start from).
    pub fn sample_csv(&self) -> String {
        let quote = |c: &str| if c.contains([',', '"', '\n', '\r']) { format!("\"{}\"", c.replace('"', "\"\"")) } else { c.to_string() };
        let mut s = String::new();
        for r in &self.sample {
            s.push_str(&r.iter().map(|c| quote(c)).collect::<Vec<_>>().join(","));
            s.push('\n');
        }
        s
    }
}

/// The kinds a styling's page styles show: titles and opening credits open a film, a roll is
/// rolling credits that usually end one, cards are classic credits, a crawl is a broadcast
/// ticker, faces or voices introduce the cast, and blocks that come in one by one are animated.
pub fn infer_kinds(styling: &Styling) -> Vec<Kind> {
    let mut v = Vec::new();
    for ps in &styling.page_styles {
        match ps.behaviour {
            Behaviour::Title | Behaviour::Opening => v.push(Kind::Opening),
            Behaviour::Scroll => v.extend([Kind::Roll, Kind::Closing]),
            Behaviour::Card => v.push(Kind::Classic),
            Behaviour::Crawl => v.push(Kind::Broadcast),
            Behaviour::LowerThird => v.push(Kind::LowerThird),
            Behaviour::Chapter => v.push(Kind::Chapter),
        }
        if ps.behaviour.is_card() && (ps.entrance != Entrance::None || ps.stagger_frames > 0) {
            v.push(Kind::AnimatedText);
        }
    }
    let faces = |name: &str| name.eq_ignore_ascii_case("Portraits") || name.eq_ignore_ascii_case("Voices");
    if faces(&styling.default_content_style) || styling.content_styles.iter().any(|c| faces(&c.name)) {
        v.push(Kind::CastIntro);
    }
    v.sort();
    v.dedup();
    v
}

/// A sample sheet from finished credits (Q16: a template carries the structure, not the
/// content): the header and up to [`MAX_SAMPLE_ROWS`] rows below it, with every name, role, note
/// and voice replaced by a placeholder line for line, pictures by a placeholder picture, and the
/// layout columns (styles, gaps, spines, runtimes) kept. Rows above the header and columns the
/// reader does not know are left out.
pub fn sample_from_table(table: &[Vec<String>], styling: &Styling) -> Vec<Vec<String>> {
    let Some(h) = table.iter().take(50).position(|r| r.iter().any(|c| Column::from_header(c) == Some(Column::Body))) else {
        return Vec::new();
    };
    let Some(header) = table.get(h) else { return Vec::new() };
    let cols: Vec<Option<Column>> = header.iter().map(|c| Column::from_header(c)).collect();
    let page_col = cols.iter().position(|c| *c == Some(Column::Page));
    let mut page = styling.default_page_style.clone();
    let mut out: Vec<Vec<String>> = vec![header.iter().zip(&cols).map(|(c, k)| if k.is_some() { c.clone() } else { String::new() }).collect()];
    for r in table.iter().skip(h + 1).take(MAX_SAMPLE_ROWS) {
        if let Some(name) = page_col.and_then(|j| r.get(j)).map(|c| c.trim()).filter(|c| !c.is_empty()) {
            page = name.to_string();
        }
        let behaviour = styling.page_styles.iter().find(|p| p.name.trim().eq_ignore_ascii_case(page.trim())).map(|p| p.behaviour).unwrap_or_default();
        let row = r
            .iter()
            .enumerate()
            .map(|(j, c)| match cols.get(j).copied().flatten() {
                Some(Column::Head) => placeholder(c, "Role"),
                Some(Column::Body) => body_placeholder(c, behaviour),
                Some(Column::Tail) => placeholder(c, "Note"),
                Some(Column::Voice) => placeholder(c, "Voice Name"),
                Some(_) => c.clone(),
                None => String::new(),
            })
            .collect();
        out.push(row);
    }
    out
}

/// `word` for every written line of `cell` (an empty line and `{{Blank}}` stay as they are).
fn placeholder(cell: &str, word: &str) -> String {
    if cell.trim().is_empty() {
        return String::new();
    }
    cell.lines()
        .take(50)
        .map(|l| {
            let t = l.trim();
            if t.is_empty() || t.eq_ignore_ascii_case("{{blank}}") { t.to_string() } else { word.to_string() }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// A body cell's placeholder: a title on a title page, a chapter title on a chapter page, a name
/// elsewhere; a picture stays a (placeholder) picture.
fn body_placeholder(cell: &str, behaviour: Behaviour) -> String {
    let (rest, pics) = crate::sheet::take_pictures(cell);
    let word = match behaviour {
        Behaviour::Title => "THE TITLE",
        Behaviour::Chapter => "Chapter Title",
        _ => "Name Surname",
    };
    let pic = if pics.is_empty() { "" } else { "{{Pic picture.jpg}}" };
    if rest.trim().is_empty() {
        return if pics.is_empty() { placeholder(cell, word) } else { vec![pic; pics.len().min(64)].join(" ") };
    }
    let text = placeholder(&rest, word);
    if pic.is_empty() { text } else { format!("{pic} {text}") }
}

fn row(cells: &[&str]) -> Vec<String> {
    cells.iter().map(|c| (*c).to_string()).collect()
}

pub(crate) fn builtin(id: &str, name: &str, description: &str, styling: Styling, sample: &[&[&str]]) -> CreditsTemplate {
    CreditsTemplate {
        id: format!("cfa4-{id}"),
        name: name.into(),
        description: description.into(),
        category: Category::Builtin,
        source: "CFA4 (original design)".into(),
        license: BUILTIN_LICENSE.into(),
        styling,
        sample: sample.iter().map(|r| row(r)).collect(),
        ..Default::default()
    }
}

/// The built-in templates: original CFA4 designs.
pub fn builtin_templates() -> Vec<CreditsTemplate> {
    let page = |name: &str, behaviour: Behaviour| PageStyle { name: name.into(), behaviour, ..PageStyle::default() };
    let dark = Background { kind: BackgroundKind::Gradient, color: "#1b2340".into(), color2: "#05060b".into(), angle: 90.0, ..Background::default() };
    let header = ["Head", "Body", "Tail", "Content Style", "Page Style", "Vertical Gap"];
    let mut v = vec![
        builtin(
            "classic-roll",
            "Classic Roll",
            "A title card, then one roll: roles left of the centre, names right of it, at 2 px per frame.",
            Styling {
                default_page_style: "Roll".into(),
                page_styles: vec![PageStyle { scroll_px_per_frame: 2.0, ..page("Roll", Behaviour::Scroll) }, page("Title", Behaviour::Card)],
                ..Styling::default()
            },
            &[
                &header,
                &["", "THE TITLE", "", "Title", "Title", ""],
                &["Directed by", "Name Surname", "", "Centered", "Roll", ""],
                &["", "", "", "", "", ""],
                &["Cast", "First Actor", "as the Hero", "Gutter", "", ""],
                &["", "Second Actor", "as the Friend", "", "", ""],
                &["", "", "", "", "", "2"],
                &["Music", "Composer Name", "", "", "", ""],
            ],
        ),
        builtin(
            "cards-and-roll",
            "Cards and Roll",
            "Title and end cards that dissolve, a roll between them, on a dark gradient.",
            Styling {
                default_page_style: "Roll".into(),
                page_styles: vec![
                    PageStyle { transition: "dissolve".into(), transition_frames: 18, background: dark.clone(), ..page("Card", Behaviour::Card) },
                    PageStyle { transition: "dissolve".into(), transition_frames: 18, background: dark.clone(), ..page("Roll", Behaviour::Scroll) },
                    PageStyle { background: dark.clone(), card_frames: 150, ..page("End", Behaviour::Card) },
                ],
                ..Styling::default()
            },
            &[
                &header,
                &["", "THE TITLE", "", "Title", "Card", ""],
                &["Directed by", "Name Surname", "", "Centered", "Roll", ""],
                &["", "", "", "", "", ""],
                &["Cast", "First Actor", "", "Leaders", "", ""],
                &["", "Second Actor", "", "", "", ""],
                &["", "THE END", "", "Heading", "End", ""],
            ],
        ),
        builtin(
            "news-crawl",
            "News Crawl",
            "One line running along the bottom on a dark band, for thanks and sponsors.",
            Styling {
                default_page_style: "Crawl".into(),
                page_styles: vec![PageStyle {
                    scroll_px_per_frame: 4.0,
                    crawl_line: 0.9,
                    background: Background { kind: BackgroundKind::Color, color: "#101418".into(), opacity: 85.0, ..Background::default() },
                    ..page("Crawl", Behaviour::Crawl)
                }],
                ..Styling::default()
            },
            &[&header, &["Thanks to", "Everyone who helped", "", "Gutter", "Crawl", ""], &["Supported by", "The Film Fund", "", "", "", ""]],
        ),
        builtin(
            "cast-portraits",
            "Cast Portraits",
            "Faces above the names, four to a row, sliding up one block after another.",
            Styling {
                default_page_style: "Cast".into(),
                default_content_style: "Portraits".into(),
                page_styles: vec![PageStyle {
                    card_frames: 175,
                    entrance: Entrance::SlideUp,
                    stagger_frames: 8,
                    background: dark,
                    ..page("Cast", Behaviour::Card)
                }],
                content_styles: vec![ContentStyle {
                    name: "Portraits".into(),
                    columns: 4,
                    column_gap: 48.0,
                    paragraph_gap: 40.0,
                    ..crate::style::builtin_content_styles().into_iter().find(|c| c.name == "Portraits").unwrap_or_default()
                }],
                ..Styling::default()
            },
            &[
                &header,
                &["CAST", "{{Pic first.jpg}} First Actor", "", "Portraits", "Cast", ""],
                &["", "{{Pic second.jpg}} Second Actor", "", "", "", ""],
                &["", "{{Pic third.jpg}} Third Actor", "", "", "", ""],
                &["", "{{Pic fourth.jpg}} Fourth Actor", "", "", "", ""],
            ],
        ),
        // F10-C16: a whole film in one sheet: the main title, opening credits, a lower third
        // for each person who speaks, a chapter title and the end roll
        builtin(
            "documentary",
            "Documentary",
            "Main title, opening credits, a lower third per speaker, chapter titles and the end roll, all from one sheet.",
            Styling {
                default_page_style: "Roll".into(),
                page_styles: vec![
                    PageStyle { transition: "dissolve".into(), transition_frames: 18, ..page("Title", Behaviour::Title) },
                    PageStyle { card_frames: 100, ..page("Opening", Behaviour::Opening) },
                    PageStyle { card_frames: 150, fade_in_frames: 9, fade_out_frames: 9, gap_after_frames: 50, ..page("LowerThird", Behaviour::LowerThird) },
                    PageStyle { card_frames: 96, ..page("Chapter", Behaviour::Chapter) },
                    PageStyle { scroll_px_per_frame: 2.0, ..page("Roll", Behaviour::Scroll) },
                ],
                ..Styling::default()
            },
            &[
                &header,
                &["", "THE TITLE", "", "", "Title", ""],
                &["a film by", "Name Surname", "", "", "Opening", ""],
                &["Historian", "First Speaker", "", "", "LowerThird", ""],
                &["Archivist", "Second Speaker", "", "", "", ""],
                &["", "Chapter One", "", "", "Chapter", ""],
                &["Directed by", "Name Surname", "", "Centered", "Roll", ""],
                &["", "", "", "", "", ""],
                &["Music", "Composer Name", "", "Gutter", "", ""],
            ],
        ),
        // F10-C16 (Q18): the cast with their voices, and the dubbing crew under its own heading
        builtin(
            "dubbed-version",
            "Dubbed Version",
            "Character, actor and voice in three columns, then the dubbing crew under its own heading.",
            Styling {
                default_page_style: "Roll".into(),
                default_content_style: "Voices".into(),
                page_styles: vec![PageStyle { scroll_px_per_frame: 2.0, ..page("Roll", Behaviour::Scroll) }],
                ..Styling::default()
            },
            &[
                &["Head", "Body", "Voice", "Content Style", "Page Style", "Vertical Gap"],
                &["", "CAST", "", "Heading", "Roll", ""],
                &["The Detective", "First Actor", "First Voice", "Voices", "", ""],
                &["The Friend", "Second Actor", "Second Voice", "", "", ""],
                &["The Narrator", "Third Voice", "", "", "", ""],
                &["", "DUBBED VERSION", "", "Heading", "", "2"],
                &["Dubbing Director", "Name Surname", "", "Gutter", "", ""],
                &["Translator", "Name Surname", "", "", "", ""],
                &["Sound Engineer", "Name Surname", "", "", "", ""],
                &["Dubbing Studio", "Studio Name", "", "", "", ""],
            ],
        ),
    ];
    // F10-C17: the genres the older designs suit, then one design per film genre (Q17)
    for t in &mut v {
        let genres: &[&str] = match t.id.as_str() {
            "cfa4-documentary" => &["documentary"],
            "cfa4-news-crawl" => &["news", "live"],
            "cfa4-cards-and-roll" => &["drama", "short"],
            "cfa4-classic-roll" => &["drama", "historical"],
            "cfa4-cast-portraits" => &["family", "reality"],
            _ => &[],
        };
        t.genres = genres.iter().map(|g| (*g).to_string()).collect();
        if t.id == "cfa4-documentary" {
            t.kinds = [Kind::Documentary, Kind::Opening, Kind::LowerThird, Kind::Chapter, Kind::Roll].iter().map(|k| k.id().to_string()).collect();
        }
    }
    v.extend(crate::genre::builtin_genre_templates());
    v
}
