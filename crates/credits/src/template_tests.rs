//! C6: credits templates.

use cfa4_project::{EffectInstance, ParamValue};
use cfa4_time::FrameRate;

use crate::layout::{Frame, Measure};
use crate::template::{BUILTIN_LICENSE, Category, CreditsTemplate, builtin_templates, slug};
use crate::{layout, read};

struct M;
impl Measure for M {
    fn bounds(&self, e: &EffectInstance) -> Option<[f64; 4]> {
        let size = match e.params.get("size").map(|p| &p.value) {
            Some(ParamValue::Float(v)) => *v,
            _ => 40.0,
        };
        Some([-100.0, -size * 0.9, 100.0, size * 0.3])
    }
    fn picture_size(&self, _file: &str) -> Option<(f64, f64)> {
        Some((300.0, 400.0))
    }
}

const FRAME: Frame = Frame { width: 1920, height: 1080, rate: FrameRate::FPS_25 };

#[test]
fn builtin_templates_are_original_licensed_and_lay_out_their_samples() {
    let all = builtin_templates();
    assert!(all.len() >= 4);
    let mut ids: Vec<&str> = all.iter().map(|t| t.id.as_str()).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), all.len(), "ids are unique");
    for t in &all {
        assert!(t.id.starts_with("cfa4-") && t.category == Category::Builtin);
        assert_eq!(t.license, BUILTIN_LICENSE);
        assert!(!t.description.is_empty());
        // the sample uses the template's own styles, and lays out cleanly
        let csv = t.sample_csv();
        let c = read(csv.as_bytes(), &t.styling).unwrap();
        let l = layout(&c, &t.styling, FRAME, &M).unwrap();
        assert!(c.warnings.is_empty() && l.warnings.is_empty(), "{}: {:?} {:?}", t.id, c.warnings, l.warnings);
        // and survives a round trip
        let back = CreditsTemplate::from_bytes(t.to_json().as_bytes()).unwrap();
        assert_eq!(&back, t);
    }
}

#[test]
fn templates_refuse_what_they_cannot_read() {
    assert!(CreditsTemplate::from_bytes(b"{}").is_err());
    assert!(CreditsTemplate::from_bytes(br#"{"format":"cfa4.credits-template","version":99,"name":"x"}"#).is_err());
    assert!(CreditsTemplate::from_bytes(br#"{"format":"cfa4.credits-template","version":1,"name":"  "}"#).is_err());
    assert!(CreditsTemplate::from_bytes(br#"{"format":"cfa4.credits","name":"x"}"#).is_err());
    assert!(CreditsTemplate::from_bytes(&vec![b' '; 9 << 20]).is_err());
    let ok = CreditsTemplate::from_bytes(br#"{"format":"cfa4.credits-template","version":1,"name":"Mine","future":true}"#).unwrap();
    assert_eq!(ok.category, Category::User);
}

#[test]
fn slugs_and_sample_quoting() {
    assert_eq!(slug("Saját Stáblista – 2026!"), "saját-stáblista-2026");
    assert_eq!(slug("   "), "template");
    assert!(slug(&"x".repeat(500)).len() <= 66);
    let t = CreditsTemplate { sample: vec![vec!["Head".into(), "Body".into()], vec!["a,b".into(), "say \"hi\"\nthere".into()]], ..Default::default() };
    let csv = t.sample_csv();
    let rows = crate::table::read_table(csv.as_bytes(), crate::table::Limits::default()).unwrap();
    assert_eq!(rows[1], vec!["a,b".to_string(), "say \"hi\"\nthere".to_string()]);
}

// F10-C17: kinds, genres, a sample without content, carried graphics templates

use crate::template::{Kind, MAX_GRAPHICS, MAX_SAMPLE_ROWS, infer_kinds, sample_from_table};

fn rows(cells: &[&[&str]]) -> Vec<Vec<String>> {
    cells.iter().map(|r| r.iter().map(|c| (*c).to_string()).collect()).collect()
}

#[test]
fn every_template_says_what_it_is_made_for() {
    for t in builtin_templates() {
        assert!(!t.kinds().is_empty(), "{}", t.id);
        for k in &t.kinds {
            assert!(Kind::from_id(k).is_some(), "{}: kind `{k}`", t.id);
        }
    }
    // the ten kinds of the plan, each with an id that reads back and an English name
    assert_eq!(Kind::ALL.len(), 10);
    for k in Kind::ALL {
        assert_eq!(Kind::from_id(k.id()), Some(k));
        assert!(!k.name().is_empty());
    }
    assert_eq!(Kind::from_id("Lower-Third"), Some(Kind::LowerThird));
    assert_eq!(Kind::from_id("cast_intro"), Some(Kind::CastIntro));
    assert_eq!(Kind::from_id("weather"), None);
    // without named kinds: what the page styles show
    let roll = builtin_templates().into_iter().find(|t| t.id == "cfa4-classic-roll").unwrap();
    assert!(roll.kinds.is_empty());
    assert_eq!(roll.kinds(), vec![Kind::Closing, Kind::Classic, Kind::Roll]);
    let portraits = builtin_templates().into_iter().find(|t| t.id == "cfa4-cast-portraits").unwrap();
    assert_eq!(infer_kinds(&portraits.styling), vec![Kind::Classic, Kind::CastIntro, Kind::AnimatedText]);
    // unknown kinds in a file are kept but not counted
    let t =
        CreditsTemplate::from_bytes(br#"{"format":"cfa4.credits-template","version":1,"name":"x","kinds":["weather","chapter"],"genres":["drama"]}"#).unwrap();
    assert_eq!(t.kinds(), vec![Kind::Chapter]);
    assert!(t.has_genre("Drama") && !t.has_genre("horror"));
}

#[test]
fn a_sample_from_finished_credits_keeps_the_structure_but_not_the_names() {
    let styling = builtin_templates().into_iter().find(|t| t.id == "cfa4-documentary").unwrap().styling;
    let table = rows(&[
        &["Our film – notes", "", "", "", "", "", ""],
        &["Head", "Body", "Tail", "Voice", "Page Style", "Vertical Gap", "Comment"],
        &["", "A KÖD", "", "", "Title", "", "secret"],
        &["Történész", "Kiss Anna", "", "", "LowerThird", "", ""],
        &["", "Első fejezet", "", "", "Chapter", "", ""],
        &["Rendező", "Nagy Péter\nKovács Éva\n{{Blank}}", "(1950–2020)", "", "Roll", "", ""],
        &["", "", "", "", "", "2", ""],
        &["Detektív", "{{Pic kiss.jpg}} Kiss Anna", "", "Szabó Gábor", "", "", ""],
        &["", "{{Pic logo.png}}", "", "", "", "", ""],
    ]);
    let s = sample_from_table(&table, &styling);
    // the header is the first row; a column the reader does not know is emptied
    assert_eq!(s[0], vec!["Head", "Body", "Tail", "Voice", "Page Style", "Vertical Gap", ""]);
    assert_eq!(s.len(), 8);
    assert_eq!(s[1][1], "THE TITLE");
    assert_eq!(s[1][6], "", "unknown columns lose their content");
    assert_eq!((s[2][0].as_str(), s[2][1].as_str(), s[2][4].as_str()), ("Role", "Name Surname", "LowerThird"));
    assert_eq!(s[3][1], "Chapter Title");
    assert_eq!(s[4][1], "Name Surname\nName Surname\n{{Blank}}", "line for line");
    assert_eq!(s[4][2], "Note");
    assert_eq!(s[5][5], "2", "layout columns stay");
    assert_eq!(s[6][1], "{{Pic picture.jpg}} Name Surname");
    assert_eq!(s[6][3], "Voice Name");
    assert_eq!(s[7][1], "{{Pic picture.jpg}}");
    let all = s.concat().join(" ");
    for secret in ["KÖD", "Kiss", "Nagy", "Kovács", "Szabó", "Történész", "fejezet", "secret", "notes", "1950", "kiss.jpg", "logo"] {
        assert!(!all.contains(secret), "`{secret}` is content");
    }
    // a long sheet keeps its first rows; a table without a header gives nothing
    let mut long = rows(&[&["Head", "Body"]]);
    long.extend((0..1_000).map(|i| vec![String::new(), format!("Name {i}")]));
    assert_eq!(sample_from_table(&long, &styling).len(), MAX_SAMPLE_ROWS + 1);
    assert!(sample_from_table(&rows(&[&["a", "b"], &["c", "d"]]), &styling).is_empty());
    assert!(sample_from_table(&[], &styling).is_empty());
}

#[test]
fn a_template_carries_its_graphics_templates() {
    let g = cfa4_project::gtemplate::builtin_templates().into_iter().next().unwrap();
    let t = CreditsTemplate {
        name: "With graphics".into(),
        graphics: vec![g.clone()],
        genres: vec!["user-noir".into()],
        genre_names: vec![crate::genre::Genre { id: "user-noir".into(), name: "Noir".into() }],
        ..Default::default()
    };
    let back = CreditsTemplate::from_bytes(t.to_json().as_bytes()).unwrap();
    assert_eq!(back.graphics, vec![g.clone()]);
    assert_eq!(back.genre_names[0].name, "Noir");
    // too many, or a damaged one, is refused
    let many = CreditsTemplate { name: "Many".into(), graphics: vec![g.clone(); MAX_GRAPHICS + 1], ..Default::default() };
    assert!(CreditsTemplate::from_bytes(many.to_json().as_bytes()).is_err());
    let mut bad = g;
    bad.layers.clear();
    let broken = CreditsTemplate { name: "Broken".into(), graphics: vec![bad], ..Default::default() };
    assert!(broken.graphics[0].validate().is_err() == CreditsTemplate::from_bytes(broken.to_json().as_bytes()).is_err());
    let tags = format!(r#"{{"format":"cfa4.credits-template","version":1,"name":"x","genres":[{}]}}"#, vec!["\"g\""; 65].join(","));
    assert!(CreditsTemplate::from_bytes(tags.as_bytes()).is_err());
}
