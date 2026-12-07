//! F10-C17: film genres and their built-in templates (Q17).

use crate::genre::{GENRES, GenrePrefs, MAX_USER_GENRES, builtin_genre_templates, builtin_name, is_builtin};
use crate::template::builtin_templates;

#[test]
fn every_built_in_genre_has_a_built_in_template() {
    assert_eq!(GENRES.len(), 21);
    let all = builtin_templates();
    for (id, name) in GENRES {
        assert!(all.iter().any(|t| t.has_genre(id)), "genre `{id}` has no template");
        assert!(is_builtin(id) && builtin_name(id) == Some(*name));
    }
    let genre = builtin_genre_templates();
    assert_eq!(genre.len(), GENRES.len(), "one design per genre");
    for t in &genre {
        assert!(t.id.starts_with("cfa4-genre-"));
        // named after its genre (the GUI translates the genre names)
        assert!(GENRES.iter().any(|(id, name)| t.has_genre(id) && t.name == *name), "{}", t.id);
        // the sample only names page styles the template has
        for r in t.sample.iter().skip(1) {
            if let Some(p) = r.get(4).filter(|p| !p.is_empty()) {
                assert!(t.styling.page_styles.iter().any(|s| &s.name == p), "{}: page style `{p}`", t.id);
            }
        }
    }
}

#[test]
fn the_users_genres_are_added_renamed_deleted_and_built_in_ones_hidden() {
    let mut p = GenrePrefs::default();
    let noir = p.add("  Film noir ").unwrap();
    assert_eq!(noir, "user-film-noir");
    assert!(p.add("film NOIR").is_err(), "names are unique");
    assert!(p.add("Drama").is_err(), "a built-in name is taken");
    assert!(p.add("   ").is_err());
    let list = p.list(&[]);
    assert_eq!(list.len(), GENRES.len() + 1);
    assert!(list.iter().any(|g| g.id == noir && g.name == "Film noir" && !g.builtin));
    p.rename(&noir, "Noir").unwrap();
    assert_eq!(p.name_of(&noir, &[]).as_deref(), Some("Noir"));
    assert!(p.rename("drama", "Tragedy").is_err(), "built-in genres keep their names");
    assert!(p.rename("user-nope", "X").is_err());
    // a built-in genre is hidden, never deleted, and shown again
    assert!(p.remove("horror").unwrap());
    let horror = p.list(&[]).into_iter().find(|g| g.id == "horror").unwrap();
    assert!(horror.hidden && horror.builtin);
    p.show("HORROR");
    assert!(!p.list(&[]).into_iter().find(|g| g.id == "horror").unwrap().hidden);
    assert!(!p.remove(&noir).unwrap());
    assert!(p.remove(&noir).is_err());
    // a genre another machine's template carries is listed too
    let carried = [crate::genre::Genre { id: "user-giallo".into(), name: "Giallo".into() }];
    assert!(p.list(&carried).iter().any(|g| g.id == "user-giallo"));
    assert_eq!(p.name_of("user-giallo", &carried).as_deref(), Some("Giallo"));
    // bounded
    for i in 0..MAX_USER_GENRES {
        p.add(&format!("Genre {i}")).unwrap();
    }
    assert!(p.add("One more").is_err());
    assert!(p.add(&"x".repeat(500)).is_err() || p.user.iter().all(|g| g.name.chars().count() <= 80));
}
