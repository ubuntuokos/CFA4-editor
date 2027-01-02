//! F10-C21a: the `Appear At` column – a spoken word, a narration cue or a timeline marker that
//! makes a block appear.

use super::*;
use crate::sheet::{Appear, MAX_APPEAR_CHARS};

#[test]
fn the_appear_column_reads_words_cues_and_markers_in_any_language() {
    for header in ["Appear At", "Megjelenés", "Erscheinen"] {
        let csv = format!("Head,Body,{header}\n,Jordan Lee,\"\"\"Jordan\"\"\"\n,Ann Smith,\n,,\nCrew,Bob,[cue crew]\n,,\nCast,Cy,#Cast\n,,\n,Di,„Di”\n");
        let c = read(csv.as_bytes(), &Styling::default()).unwrap();
        assert!(c.warnings.is_empty(), "{header}: {:?}", c.warnings);
        let a: Vec<Option<Appear>> = c.pages[0].blocks.iter().map(|b| b.appear.as_ref().map(|x| x.1.clone())).collect();
        assert_eq!(
            a,
            vec![Some(Appear::Words("Jordan".into())), Some(Appear::Cue("crew".into())), Some(Appear::Marker("Cast".into())), Some(Appear::Words("Di".into())),],
            "{header}"
        );
    }
}

#[test]
fn a_bad_or_second_moment_is_ignored_with_a_note() {
    let csv = "Head,Body,Appear At\n,Jordan,soon\n,,\n,Ann,#A\n,Bob,#B\n,,\n,,[x]\n";
    let c = read(csv.as_bytes(), &Styling::default()).unwrap();
    let m: Vec<&str> = c.warnings.iter().map(|w| w.message.as_str()).collect();
    assert!(m.iter().any(|w| w.starts_with("`soon` is not a moment to appear at")), "{m:?}");
    assert!(m.iter().any(|w| w.contains("already has a moment")), "{m:?}");
    assert!(m.iter().any(|w| w.contains("without a name or picture")), "{m:?}");
    assert_eq!(c.pages[0].blocks[0].appear, None);
    assert_eq!(c.pages[0].blocks[1].appear.as_ref().map(|x| x.1.clone()), Some(Appear::Marker("A".into())));
}

#[test]
fn hostile_moments_are_bounded() {
    let long = "x".repeat(10_000);
    for cell in [format!("\"\"\"{long}\"\"\""), "\"\"\"\"\"\"".into(), "[]".into(), "#".into(), "„".into(), format!("#{long}")] {
        let csv = format!("Head,Body,Appear At\n,Jordan,{cell}\n");
        let c = read(csv.as_bytes(), &Styling::default()).unwrap();
        if let Some((_, a)) = &c.pages[0].blocks[0].appear {
            let n = match a {
                Appear::Words(s) | Appear::Cue(s) | Appear::Marker(s) => s.chars().count(),
            };
            assert!(n > 0 && n <= MAX_APPEAR_CHARS, "{n}");
        }
        assert!(c.warnings.iter().all(|w| w.message.chars().count() < MAX_APPEAR_CHARS + 200));
    }
}
