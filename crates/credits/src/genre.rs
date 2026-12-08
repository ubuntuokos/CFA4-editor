//! Film genres for credits templates (F10-C17, CFA4-TITLE-CREDITS-001 3.2, Q17).
//!
//! The template browser filters by genre beside the ten content kinds
//! ([`crate::template::Kind`]). The built-in list ([`GENRES`]) can grow in later releases; the
//! user adds, renames and deletes genres of their own ([`GenrePrefs`], kept in the user
//! preferences) and hides built-in ones (never deletes them). A template names its genres by id
//! and carries the names of the user's own ones, so they travel with it to another machine.
//!
//! Every built-in genre has at least one built-in template ([`builtin_genre_templates`]):
//! original CFA4 designs in code (`MIT OR Apache-2.0`, as the other built-in templates), with the
//! bundled fonts only. Each is edited and saved under a new name as a user or project template;
//! the built-in one stays as it is.

use serde::{Deserialize, Serialize};

use crate::style::{Background, BackgroundKind, Behaviour, Entrance, PageStyle, Styling};
use crate::template::{CreditsTemplate, Kind, builtin};

/// A genre: a stable id and its English name (the GUI translates the built-in ones).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Genre {
    pub id: String,
    pub name: String,
}

/// The built-in genres: id and English name.
pub const GENRES: &[(&str, &str)] = &[
    ("drama", "Drama"),
    ("comedy", "Comedy"),
    ("action", "Action"),
    ("thriller", "Thriller and Crime"),
    ("horror", "Horror"),
    ("scifi", "Science Fiction"),
    ("fantasy", "Fantasy"),
    ("romance", "Romance"),
    ("animation", "Animation"),
    ("family", "Family and Children"),
    ("documentary", "Documentary"),
    ("historical", "Historical and Costume"),
    ("war", "War"),
    ("western", "Western"),
    ("musical", "Music and Musical"),
    ("dance", "Dance"),
    ("parody", "Parody"),
    ("short", "Short and Festival Film"),
    ("live", "Live Show and Broadcast"),
    ("news", "News"),
    ("reality", "Reality Show"),
];

/// Most genres of the user's own.
pub const MAX_USER_GENRES: usize = 200;
/// Longest genre name (characters).
pub const MAX_NAME_CHARS: usize = 80;

/// The user's genres: their own ones and the built-in ones they hid.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GenrePrefs {
    pub user: Vec<Genre>,
    /// Built-in genre ids the user hid.
    pub hidden: Vec<String>,
}

/// A genre as the browser lists it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GenreEntry {
    pub id: String,
    pub name: String,
    pub builtin: bool,
    pub hidden: bool,
}

/// Whether `id` is a built-in genre.
pub fn is_builtin(id: &str) -> bool {
    GENRES.iter().any(|(g, _)| g.eq_ignore_ascii_case(id.trim()))
}

/// The English name of built-in genre `id`.
pub fn builtin_name(id: &str) -> Option<&'static str> {
    GENRES.iter().find(|(g, _)| g.eq_ignore_ascii_case(id.trim())).map(|(_, n)| *n)
}

fn clean_name(name: &str) -> Result<String, String> {
    let n: String = name.trim().chars().filter(|c| !c.is_control()).take(MAX_NAME_CHARS).collect();
    if n.trim().is_empty() { Err("a genre needs a name".into()) } else { Ok(n.trim().to_string()) }
}

impl GenrePrefs {
    /// Every genre: the built-in ones (hidden ones marked), the user's, and those only `carried`
    /// by templates (genres of another machine's user).
    pub fn list(&self, carried: &[Genre]) -> Vec<GenreEntry> {
        let mut v: Vec<GenreEntry> = GENRES
            .iter()
            .map(|(id, name)| GenreEntry {
                id: (*id).into(),
                name: (*name).into(),
                builtin: true,
                hidden: self.hidden.iter().any(|h| h.eq_ignore_ascii_case(id)),
            })
            .collect();
        for g in self.user.iter().chain(carried) {
            if g.id.trim().is_empty() || v.iter().any(|e| e.id.eq_ignore_ascii_case(&g.id)) || v.len() >= GENRES.len() + 2 * MAX_USER_GENRES {
                continue;
            }
            v.push(GenreEntry { id: g.id.clone(), name: g.name.clone(), builtin: false, hidden: false });
        }
        v
    }

    fn name_taken(&self, name: &str, except: Option<&str>) -> bool {
        GENRES.iter().any(|(_, n)| n.eq_ignore_ascii_case(name)) || self.user.iter().any(|g| g.name.eq_ignore_ascii_case(name) && Some(g.id.as_str()) != except)
    }

    /// Add a genre of the user's own; its id.
    pub fn add(&mut self, name: &str) -> Result<String, String> {
        let name = clean_name(name)?;
        if self.user.len() >= MAX_USER_GENRES {
            return Err(format!("there can be at most {MAX_USER_GENRES} genres of your own"));
        }
        if self.name_taken(&name, None) {
            return Err(format!("there is a genre `{name}` already"));
        }
        let base = format!("user-{}", crate::template::slug(&name));
        let mut id = base.clone();
        let mut n = 2;
        while self.user.iter().any(|g| g.id == id) && n < 10_000 {
            id = format!("{base}-{n}");
            n += 1;
        }
        self.user.push(Genre { id: id.clone(), name });
        Ok(id)
    }

    /// Rename a genre of the user's own (the built-in ones keep their names).
    pub fn rename(&mut self, id: &str, name: &str) -> Result<(), String> {
        let name = clean_name(name)?;
        if is_builtin(id) {
            return Err("a built-in genre keeps its name".into());
        }
        if self.name_taken(&name, Some(id)) {
            return Err(format!("there is a genre `{name}` already"));
        }
        let g = self.user.iter_mut().find(|g| g.id == id).ok_or_else(|| format!("there is no genre `{id}` of your own"))?;
        g.name = name;
        Ok(())
    }

    /// Delete a genre of the user's own, or hide a built-in one; whether it was built in.
    pub fn remove(&mut self, id: &str) -> Result<bool, String> {
        if let Some((g, _)) = GENRES.iter().find(|(g, _)| g.eq_ignore_ascii_case(id.trim())) {
            if !self.hidden.iter().any(|h| h == g) {
                self.hidden.push((*g).to_string());
            }
            return Ok(true);
        }
        let before = self.user.len();
        self.user.retain(|g| g.id != id);
        if self.user.len() == before { Err(format!("there is no genre `{id}` of your own")) } else { Ok(false) }
    }

    /// Show a hidden built-in genre again.
    pub fn show(&mut self, id: &str) {
        self.hidden.retain(|h| !h.eq_ignore_ascii_case(id.trim()));
    }

    /// The name of a genre (built in, the user's, or carried by a template).
    pub fn name_of(&self, id: &str, carried: &[Genre]) -> Option<String> {
        builtin_name(id).map(str::to_string).or_else(|| self.user.iter().chain(carried).find(|g| g.id == id).map(|g| g.name.clone()))
    }
}

// ------------------------------------------------------------------------------------------------
// Built-in genre templates
// ------------------------------------------------------------------------------------------------

/// How a genre's design differs from the others.
struct Design {
    genre: &'static str,
    description: &'static str,
    /// Gradient from top to bottom (`#rrggbb`); empty = no background.
    colors: (&'static str, &'static str),
    /// The graphics template the title page fills.
    title: &'static str,
    /// Transition between the pages (`dissolve`, `push`, `slide`, `wipe`; empty = a cut).
    transition: &'static str,
    transition_frames: u32,
    /// Card fades in frames.
    fade: u32,
    /// The roll's speed (pixels per frame of a 1080-high frame).
    roll: f64,
    /// The roll's content style.
    roll_style: &'static str,
    /// How the opening credits come in.
    entrance: Entrance,
    /// A chapter title page.
    chapter: bool,
    /// An end card after the roll.
    end: bool,
}

const fn film(genre: &'static str, description: &'static str, colors: (&'static str, &'static str)) -> Design {
    Design {
        genre,
        description,
        colors,
        title: "builtin:title-centered",
        transition: "dissolve",
        transition_frames: 18,
        fade: 12,
        roll: 2.0,
        roll_style: "Gutter",
        entrance: Entrance::None,
        chapter: false,
        end: true,
    }
}

fn designs() -> Vec<Design> {
    vec![
        Design {
            roll_style: "Gutter",
            ..film("drama", "A quiet title, opening cards that dissolve, a slow roll and an end card, on a deep blue.", ("#1b2340", "#05060b"))
        },
        Design {
            transition: "push",
            transition_frames: 12,
            fade: 6,
            roll: 3.0,
            roll_style: "Centered",
            entrance: Entrance::SlideUp,
            end: false,
            ..film("comedy", "Bright and quick: the title pushes in, the opening credits slide up, the roll moves briskly.", ("#ffb347", "#ff6f61"))
        },
        Design {
            title: "builtin:title-boxed",
            transition: "slide",
            transition_frames: 8,
            fade: 4,
            roll: 4.0,
            entrance: Entrance::SlideLeft,
            ..film("action", "Hard and fast: a boxed title, opening credits that slide in from the right, a fast roll.", ("#2b2b2b", "#000000"))
        },
        Design {
            fade: 18,
            roll: 2.0,
            roll_style: "Leaders",
            ..film("thriller", "Cold and tense: long fades on a steel-blue dark, names joined to their roles by leaders.", ("#14202b", "#020304"))
        },
        Design {
            transition: "",
            fade: 30,
            roll: 1.0,
            ..film("horror", "Slow fades out of black on a blood-dark red, a creeping roll, cuts between the pages.", ("#2a0000", "#000000"))
        },
        Design {
            title: "builtin:title-boxed",
            transition: "wipe",
            transition_frames: 15,
            entrance: Entrance::SlideDown,
            chapter: true,
            ..film("scifi", "A boxed title, wipes between the pages and chapter titles, on a night-sky gradient.", ("#0a1f3c", "#000814"))
        },
        Design {
            fade: 20,
            roll_style: "Centered",
            chapter: true,
            ..film("fantasy", "Gentle fades, chapter titles between the parts and a centred roll, on a dusk purple.", ("#3c1f4f", "#0b0614"))
        },
        Design { fade: 24, roll_style: "Centered", ..film("romance", "Soft and warm: long dissolves on a rose dusk, a centred roll.", ("#5a2a3a", "#1a0a10")) },
        Design {
            transition: "push",
            transition_frames: 12,
            fade: 8,
            roll: 3.0,
            roll_style: "Centered",
            entrance: Entrance::SlideUp,
            ..film("animation", "Playful: everything bounces in from below and pushes on, on a sky blue.", ("#4fa3ff", "#1d4ed8"))
        },
        Design {
            transition: "slide",
            transition_frames: 12,
            fade: 8,
            roll_style: "Centered",
            entrance: Entrance::SlideUp,
            end: true,
            ..film("family", "Friendly and clear: big centred names that slide up, on a fresh green.", ("#3fae6a", "#14532d"))
        },
        Design {
            roll_style: "Leaders",
            chapter: true,
            ..film("historical", "Stately: a classic title, chapter titles for the periods, names joined by leaders, on sepia.", ("#4a3520", "#120c06"))
        },
        Design {
            title: "builtin:title-boxed",
            transition: "",
            fade: 18,
            chapter: true,
            ..film("war", "Plain and grave: a boxed title, cuts, chapter titles for the places and dates, on dark olive.", ("#2f3324", "#0a0b07"))
        },
        Design {
            transition: "wipe",
            transition_frames: 20,
            roll: 2.0,
            roll_style: "Centered",
            ..film("western", "Wide and dusty: wipes across a sunset brown, a slow centred roll.", ("#8a4b1f", "#2a1205"))
        },
        Design {
            transition: "dissolve",
            transition_frames: 24,
            fade: 12,
            roll: 2.0,
            entrance: Entrance::SlideRight,
            ..film("musical", "On the beat: opening credits that sweep in from the left, long dissolves, on a stage magenta.", ("#5b1a5e", "#140516"))
        },
        Design {
            transition: "slide",
            transition_frames: 12,
            fade: 6,
            roll: 3.0,
            roll_style: "Centered",
            entrance: Entrance::SlideLeft,
            ..film("dance", "In motion: names that slide in one after another, a lively roll, on a deep teal.", ("#0f4c5c", "#03161b"))
        },
        Design {
            title: "builtin:title-boxed",
            transition: "push",
            transition_frames: 10,
            fade: 6,
            roll: 3.0,
            roll_style: "Leaders",
            entrance: Entrance::SlideDown,
            ..film("parody", "Over the top: a boxed title, pushes, names that drop in, on a loud orange.", ("#ff8c00", "#7a2e00"))
        },
        Design {
            roll: 2.0,
            end: false,
            ..film("short", "Short and clean: a title, a few opening cards and a compact roll, for festival prints.", ("#202020", "#080808"))
        },
    ]
}

fn page(name: &str, behaviour: Behaviour) -> PageStyle {
    PageStyle { name: name.into(), behaviour, ..PageStyle::default() }
}

fn film_template(d: &Design) -> CreditsTemplate {
    let bg = if d.colors.0.is_empty() {
        Background::default()
    } else {
        Background { kind: BackgroundKind::Gradient, color: d.colors.0.into(), color2: d.colors.1.into(), angle: 90.0, ..Background::default() }
    };
    let card = |name: &str, behaviour: Behaviour, frames: u32| PageStyle {
        card_frames: frames,
        fade_in_frames: d.fade,
        fade_out_frames: d.fade,
        transition: d.transition.into(),
        transition_frames: d.transition_frames,
        background: bg.clone(),
        ..page(name, behaviour)
    };
    let mut pages = vec![
        PageStyle { template: d.title.into(), ..card("Title", Behaviour::Title, 150) },
        PageStyle { entrance: d.entrance, stagger_frames: if d.entrance == Entrance::None { 0 } else { 6 }, ..card("Opening", Behaviour::Opening, 100) },
    ];
    if d.chapter {
        pages.push(card("Chapter", Behaviour::Chapter, 96));
    }
    pages.push(PageStyle {
        scroll_px_per_frame: d.roll,
        background: bg.clone(),
        transition: d.transition.into(),
        transition_frames: d.transition_frames,
        ..page("Roll", Behaviour::Scroll)
    });
    if d.end {
        pages.push(card("End", Behaviour::Card, 150));
    }
    let styling = Styling { default_page_style: "Roll".into(), default_content_style: d.roll_style.into(), page_styles: pages, ..Styling::default() };
    let header: &[&str] = &["Head", "Body", "Tail", "Content Style", "Page Style", "Vertical Gap"];
    let cast: [&str; 6] = ["Cast", "First Actor", "as the Hero", d.roll_style, "", ""];
    let mut sample: Vec<&[&str]> = vec![
        header,
        &["", "THE TITLE", "", "", "Title", ""],
        &["a film by", "Name Surname", "", "", "Opening", ""],
        &["starring", "First Actor", "", "", "", ""],
    ];
    if d.chapter {
        sample.push(&["", "Chapter One", "", "", "Chapter", ""]);
    }
    sample.push(&["Directed by", "Name Surname", "", "Centered", "Roll", ""]);
    sample.push(&["", "", "", "", "", ""]);
    sample.push(&cast);
    sample.push(&["", "Second Actor", "as the Friend", "", "", ""]);
    sample.push(&["", "", "", "", "", "2"]);
    sample.push(&["Music", "Composer Name", "", "", "", ""]);
    if d.end {
        sample.push(&["", "THE END", "", "Heading", "End", ""]);
    }
    let name = builtin_name(d.genre).unwrap_or(d.genre);
    let mut t = builtin(&format!("genre-{}", d.genre), name, d.description, styling, &sample);
    t.genres = vec![d.genre.into()];
    let mut kinds = vec![Kind::Opening, Kind::Closing, Kind::Roll];
    if d.chapter {
        kinds.push(Kind::Chapter);
    }
    if d.entrance != Entrance::None {
        kinds.push(Kind::AnimatedText);
    }
    t.kinds = kinds.iter().map(|k| k.id().to_string()).collect();
    t
}

/// A show or broadcast design: show title, lower thirds, a ticker and a short roll (also for
/// the live graphics: each page is a cue).
fn broadcast_template(genre: &str, description: &str, colors: (&str, &str), lower: &str) -> CreditsTemplate {
    let band = Background { kind: BackgroundKind::Color, color: colors.1.into(), opacity: 85.0, ..Background::default() };
    let full = Background { kind: BackgroundKind::Gradient, color: colors.0.into(), color2: colors.1.into(), angle: 90.0, ..Background::default() };
    let styling = Styling {
        default_page_style: "Roll".into(),
        page_styles: vec![
            PageStyle {
                template: "builtin:title-boxed".into(),
                card_frames: 125,
                fade_in_frames: 6,
                fade_out_frames: 6,
                background: full.clone(),
                ..page("Title", Behaviour::Title)
            },
            PageStyle {
                template: lower.into(),
                card_frames: 150,
                fade_in_frames: 9,
                fade_out_frames: 9,
                gap_after_frames: 50,
                ..page("LowerThird", Behaviour::LowerThird)
            },
            PageStyle { scroll_px_per_frame: 4.0, crawl_line: 0.9, background: band, ..page("Ticker", Behaviour::Crawl) },
            PageStyle { scroll_px_per_frame: 3.0, background: full, ..page("Roll", Behaviour::Scroll) },
        ],
        ..Styling::default()
    };
    let sample: &[&[&str]] = &[
        &["Head", "Body", "Tail", "Content Style", "Page Style", "Vertical Gap"],
        &["", "SHOW TITLE", "", "", "Title", ""],
        &["Host", "Name Surname", "", "", "LowerThird", ""],
        &["Guest", "Name Surname", "", "", "", ""],
        &["Coming up", "The next item", "", "Gutter", "Ticker", ""],
        &["Producer", "Name Surname", "", "Gutter", "Roll", ""],
        &["Director", "Name Surname", "", "", "", ""],
    ];
    let name = builtin_name(genre).unwrap_or(genre);
    let mut t = builtin(&format!("genre-{genre}"), name, description, styling, sample);
    t.genres = vec![genre.into()];
    t.kinds = [Kind::Broadcast, Kind::Opening, Kind::LowerThird, Kind::Roll].iter().map(|k| k.id().to_string()).collect();
    t
}

/// A documentary design: the title, speakers' lower thirds, chapters and the roll.
fn documentary_template() -> CreditsTemplate {
    let bg = Background { kind: BackgroundKind::Gradient, color: "#2c3a2e".into(), color2: "#0b100c".into(), angle: 90.0, ..Background::default() };
    let styling = Styling {
        default_page_style: "Roll".into(),
        page_styles: vec![
            PageStyle { transition: "dissolve".into(), transition_frames: 18, background: bg.clone(), ..page("Title", Behaviour::Title) },
            PageStyle {
                template: "builtin:lower-third-rule".into(),
                card_frames: 150,
                fade_in_frames: 9,
                fade_out_frames: 9,
                gap_after_frames: 50,
                ..page("LowerThird", Behaviour::LowerThird)
            },
            PageStyle { card_frames: 96, background: bg.clone(), ..page("Chapter", Behaviour::Chapter) },
            PageStyle { scroll_px_per_frame: 2.0, background: bg, ..page("Roll", Behaviour::Scroll) },
        ],
        ..Styling::default()
    };
    let sample: &[&[&str]] = &[
        &["Head", "Body", "Tail", "Content Style", "Page Style", "Vertical Gap"],
        &["", "THE TITLE", "", "", "Title", ""],
        &["Witness", "First Speaker", "", "", "LowerThird", ""],
        &["Researcher", "Second Speaker", "", "", "", ""],
        &["", "Chapter One", "", "", "Chapter", ""],
        &["Directed by", "Name Surname", "", "Centered", "Roll", ""],
        &["", "", "", "", "", ""],
        &["Archive footage", "Archive Name", "", "Gutter", "", ""],
    ];
    let mut t = builtin(
        "genre-documentary",
        "Documentary",
        "Speakers in a thin-rule lower third, chapter titles and an archive roll, on a field green.",
        styling,
        sample,
    );
    t.genres = vec!["documentary".into()];
    t.kinds = [Kind::Documentary, Kind::Opening, Kind::LowerThird, Kind::Chapter, Kind::Roll].iter().map(|k| k.id().to_string()).collect();
    t
}

/// One built-in template for every built-in genre.
pub fn builtin_genre_templates() -> Vec<CreditsTemplate> {
    let mut v: Vec<CreditsTemplate> = designs().iter().map(film_template).collect();
    v.push(documentary_template());
    v.push(broadcast_template(
        "live",
        "A show title, presenters' lower thirds, a ticker for what comes next and a short roll.",
        ("#0b3d91", "#04142f"),
        "builtin:lower-third-slab",
    ));
    v.push(broadcast_template(
        "news",
        "A news look: a boxed title, a solid lower third for each speaker, a running ticker.",
        ("#8b0000", "#1a0000"),
        "builtin:lower-third-slab",
    ));
    v.push(broadcast_template(
        "reality",
        "Names and roles in a thin-rule lower third, a ticker and the crew roll, on a vivid purple.",
        ("#6a0dad", "#1c0330"),
        "builtin:lower-third-rule",
    ));
    v
}

#[cfg(test)]
#[path = "genre_tests.rs"]
mod tests;
