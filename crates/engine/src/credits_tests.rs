use serde_json::{Value, json};

use crate::Session;
use crate::media_test_util::tmp_dir;
use cfa4_project::graphic::LayerContent;
use cfa4_project::{ClipId, ParamValue, RollMode, TrackItem};
use cfa4_render::graphic_clip::item_layer_specs;
use cfa4_time::Tick;

const SHEET: &str = "Head,Body,Tail,Content Style,Page Style,Page Runtime\n\
                     ,THE LONG WAY HOME,,Heading,Card,4s\n\
                     Directed by,Jordan Lee,,Centered,Scroll,\n\
                     ,,,,,\n\
                     Cast,Ann Smith,as Ann,Gutter,,\n\
                     ,Bob Jones,,,,\n";

fn demo(dir: &str) -> Session {
    let mut s = Session::default();
    s.execute("file.openDemoProject", json!({})).unwrap();
    s.prefs_path = Some(tmp_dir(dir).join("prefs.json"));
    s.execute("playhead.set", json!({"seconds": 600})).unwrap();
    s
}

fn item(s: &Session, clip: ClipId) -> TrackItem {
    s.active_sequence().unwrap().find_item(clip).unwrap().1.clone()
}

fn texts(s: &Session, clip: ClipId) -> Vec<String> {
    let q = s.active_sequence().unwrap();
    let canvas = (q.settings.width, q.settings.height);
    let it = item(s, clip);
    item_layer_specs(&it, it.source_in, canvas)
        .into_iter()
        .filter_map(|(_, sp)| match sp.content {
            LayerContent::Text(t) => Some(t.text),
            _ => None,
        })
        .collect()
}

fn clips(v: &Value) -> Vec<ClipId> {
    v["clips"].as_array().unwrap().iter().map(|c| ClipId(c["clip"].as_u64().unwrap())).collect()
}

#[test]
fn import_places_a_card_then_a_roll_in_one_undo_step() {
    let mut s = demo("credits-import");
    let undo_before = s.history.undo.len();
    let v = s.execute("graphics.credits.import", json!({"csv": SHEET})).unwrap();
    assert_eq!(v["warnings"].as_array().unwrap().len(), 0, "{v}");
    let c = clips(&v);
    assert_eq!(c.len(), 2);
    assert_eq!(s.history.undo.len(), undo_before + 1);

    let card = item(&s, c[0]);
    assert_eq!(card.graphic.as_ref().map(|g| g.roll.mode).unwrap_or_default(), RollMode::Off);
    assert_eq!(texts(&s, c[0]), vec!["THE LONG WAY HOME"]);
    let start = Tick(v["clips"][0]["start"].as_i64().unwrap());
    let dur = Tick(v["clips"][0]["duration"].as_i64().unwrap());
    assert_eq!(dur, s.sequence_rate().snap_nearest(Tick::from_seconds_f64(4.0)));

    let roll = item(&s, c[1]);
    assert_eq!(roll.graphic.as_ref().unwrap().roll.mode, RollMode::Roll);
    assert_eq!(Tick(v["clips"][1]["start"].as_i64().unwrap()), start + dur, "pages follow each other");
    let t = texts(&s, c[1]);
    assert!(t.contains(&"Directed by".to_string()) && t.contains(&"Ann Smith\nBob Jones".to_string()) && t.contains(&"as Ann".to_string()), "{t:?}");

    s.execute("edit.undo", json!({})).unwrap();
    assert!(s.active_sequence().unwrap().find_item(c[0]).is_none());
    assert!(s.active_sequence().unwrap().find_item(c[1]).is_none());
}

#[test]
fn preview_reports_without_changing_the_project() {
    let mut s = demo("credits-preview");
    let undo_before = s.history.undo.len();
    let v = s.execute("graphics.credits.preview", json!({"csv": SHEET})).unwrap();
    assert_eq!(v["pages"].as_array().unwrap().len(), 2);
    assert_eq!(v["pages"][0]["behaviour"], "card");
    assert_eq!(v["pages"][1]["behaviour"], "scroll");
    assert!(v["pages"][1]["contentHeight"].as_f64().unwrap() > 100.0);
    assert_eq!(s.history.undo.len(), undo_before);
}

#[test]
fn reads_files_and_styling_and_reports_errors() {
    let mut s = demo("credits-files");
    let dir = tmp_dir("credits-files");
    let csv = dir.join("credits.tsv");
    std::fs::write(&csv, "Body\tStyle\nNames\tBig\n").unwrap();
    let sty = dir.join("styling.json");
    std::fs::write(&sty, r#"{"contentStyles":[{"name":"Big","body":{"size":90}}]}"#).unwrap();
    let v = s.execute("graphics.credits.import", json!({"path": csv, "styling": sty})).unwrap();
    assert_eq!(v["warnings"].as_array().unwrap().len(), 0, "{v}");

    for bad in [
        json!({}),
        json!({"path": dir.join("missing.csv")}),
        json!({"path": "credits.numbers"}),
        json!({"csv": "no header here"}),
        json!({"csv": "Body\nA\n", "styling": "{broken"}),
        json!({"csv": "Body\nA\n", "styling": 7}),
    ] {
        assert!(s.execute("graphics.credits.import", bad.clone()).is_err(), "{bad}");
    }
}

#[test]
fn styles_lists_builtins_and_a_starter() {
    let mut s = Session::default();
    let v = s.execute("graphics.credits.styles", json!({})).unwrap();
    let names: Vec<&str> = v["contentStyles"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
    assert!(names.contains(&"Gutter") && names.contains(&"Grid"));
    let starter: cfa4_credits::Styling = serde_json::from_value(v["starter"].clone()).unwrap();
    assert!(starter.content_styles.len() >= 5);
}

#[test]
fn pictures_become_clips_that_roll_with_the_page() {
    let mut s = demo("credits-pictures");
    let dir = tmp_dir("credits-pictures");
    image::RgbaImage::from_pixel(400, 200, image::Rgba([200, 30, 30, 255])).save(dir.join("logo.png")).unwrap();
    let csv = "Head,Body,Page Style\nSupported by,{{Pic logo.png 100}},Scroll\n,Names,\n,{{Pic nope.png}},\nTHE END,{{Logo logo.png}},Card\n";
    let v = s.execute("graphics.credits.import", json!({"csv": csv, "pictureDir": dir})).unwrap();
    assert_eq!(v["warnings"].as_array().unwrap().len(), 1, "{v}");
    let roll_page = ClipId(v["clips"][0]["clip"].as_u64().unwrap());
    let pic = ClipId(v["clips"][0]["pictures"][0].as_u64().unwrap());
    let card_pic = ClipId(v["clips"][1]["pictures"][0].as_u64().unwrap());

    // the picture sits on a track above its page and lasts as long
    let q = s.active_sequence().unwrap();
    let track_of = |c: ClipId| q.video_tracks.iter().position(|t| t.items.iter().any(|i| i.id == c)).unwrap();
    assert!(track_of(pic) > track_of(roll_page));
    let (page, p) = (item(&s, roll_page), item(&s, pic));
    assert_eq!(p.start, page.start);
    assert_eq!(p.duration, page.duration);

    // 100 px high: a 400×200 picture is scaled to 50 %
    let motion = p.effects.iter().find(|e| e.effect == "motion").unwrap();
    assert_eq!(motion.params["scale"].value, ParamValue::Float(50.0));

    // at any time the picture's centre is where the page's placeholder layer has rolled to
    let canvas = (q.settings.width, q.settings.height);
    for k in [0i64, 1, 5, 9, 10] {
        let u = Tick(page.duration.0 * k / 10);
        let specs = item_layer_specs(&page, page.source_in + u, canvas);
        let holder = specs.iter().find(|(_, sp)| matches!(sp.content, LayerContent::Shape(_))).unwrap();
        let ParamValue::Vec2(at) = motion.params["position"].value_at(u) else { panic!() };
        let want = holder.1.transform.position;
        assert!((at.x - want.x).abs() < 1e-6 && (at.y - want.y).abs() < 1e-6, "t={k}/10: {at:?} vs {want:?}");
    }

    // the card's picture fades with the card
    let c = item(&s, card_pic);
    let op = c.effects.iter().find(|e| e.effect == "opacity").unwrap();
    assert_eq!(op.params["opacity"].keyframes.len(), 4);
    assert!(!c.effects.iter().find(|e| e.effect == "motion").unwrap().params["position"].is_animated());

    // one undo removes pages and pictures
    s.execute("edit.undo", json!({})).unwrap();
    assert!(s.active_sequence().unwrap().find_item(pic).is_none());
}

#[test]
fn thumbnail_renders_a_page_without_changing_the_project() {
    let mut s = demo("credits-thumb");
    let undo = s.history.undo.len();
    let v = s.execute("graphics.credits.thumbnail", json!({"csv": SHEET, "page": 0, "width": 320})).unwrap();
    assert_eq!((v["width"].as_u64(), v["height"].as_u64(), v["pages"].as_u64()), (Some(320), Some(180), Some(2)));
    let png = cfa4_project::gtemplate::base64_decode(v["pngBase64"].as_str().unwrap()).unwrap();
    let img = image::load_from_memory(&png).unwrap().to_rgba8();
    // the title card shows white text in the middle
    assert!(img.pixels().any(|p| p[0] > 200 && p[3] > 200));
    assert_eq!(s.history.undo.len(), undo);
    assert!(s.execute("graphics.credits.thumbnail", json!({"csv": SHEET, "page": 9})).is_err());
}

// ----- linked credits: save, diff, refresh -----

fn group_pages(s: &Session, group: u64) -> Vec<TrackItem> {
    let q = s.active_sequence().unwrap();
    let mut v: Vec<TrackItem> = q
        .video_tracks
        .iter()
        .flat_map(|t| t.items.iter())
        .filter(|it| it.graphic.as_ref().and_then(|g| g.credits.as_ref()).is_some_and(|l| l.group == group))
        .map(|c| (**c).clone())
        .collect();
    v.sort_by_key(|it| it.start);
    v
}

/// Set the text of the layer whose text is `from` on clip `clip`, as a user would by hand.
fn hand_edit(s: &mut Session, clip: ClipId, from: &str, to: &str) {
    let (from, to) = (from.to_string(), to.to_string());
    s.edit_sequence("Edit Text", move |q, _, _| {
        let (_, it) = q.find_item_mut(clip).unwrap();
        let e = it.effects.iter_mut().find(|e| matches!(e.params.get("text").map(|p| &p.value), Some(ParamValue::Text(t)) if *t == from)).unwrap();
        e.params.insert("text".into(), cfa4_project::Param::new(ParamValue::Text(to)));
        Ok(())
    })
    .unwrap();
}

#[test]
fn linked_credits_diff_and_refresh_keep_hand_edits() {
    let mut s = demo("credits-linked");
    let dir = tmp_dir("credits-linked");
    let sheet = dir.join("credits.csv");
    std::fs::write(&sheet, SHEET).unwrap();
    let v = s.execute("graphics.credits.import", json!({"path": sheet})).unwrap();
    let group = v["group"].as_u64().unwrap();
    let roll = ClipId(v["clips"][1]["clip"].as_u64().unwrap());
    let link = item(&s, roll).graphic.unwrap().credits.unwrap();
    assert_eq!((link.group, link.page), (group, 1));
    assert!(!link.layers.is_empty() && link.doc.contains("cfa4.credits"));

    // nothing changed yet
    s.execute("timeline.select", json!({"clips": [roll.0]})).unwrap();
    let d = s.execute("graphics.credits.diff", json!({})).unwrap();
    assert_eq!(d["changes"].as_array().unwrap().len(), 0, "{d}");
    assert_eq!(d["manual"].as_array().unwrap().len(), 0);

    // a hand edit on the Cast block, then the sheet changes: the director is renamed, Bob leaves,
    // Cyd joins
    hand_edit(&mut s, roll, "Cast", "Szereplők");
    let new_sheet = SHEET.replace("Jordan Lee", "Jordan Lee-Park").replace(",Bob Jones,,,,\n", ",Cyd Park,,,,\n");
    std::fs::write(&sheet, &new_sheet).unwrap();
    let d = s.execute("graphics.credits.diff", json!({"clip": roll.0})).unwrap();
    let changes = d["changes"].as_array().unwrap();
    assert_eq!(changes.len(), 2, "{d}");
    assert_eq!(changes[0]["kind"], "changed");
    assert_eq!(changes[0]["oldRows"], json!([3, 3]));
    assert_eq!(changes[0]["after"][0][1], "Jordan Lee-Park");
    let manual = d["manual"].as_array().unwrap();
    assert_eq!(manual.len(), 1, "{d}");
    assert_eq!(manual[0]["text"], "Szereplők");
    // the Cast block changes when Bob is replaced: the hand edit would not survive accepting all
    assert_eq!(manual[0]["survivesAll"], false);

    // accept only the director's new name: the Cast block stays, and so does the hand edit
    let undo = s.history.undo.len();
    let r = s.execute("graphics.credits.refresh", json!({"clip": roll.0, "accept": [0]})).unwrap();
    assert_eq!((r["accepted"].as_u64(), r["keptEdits"].as_u64(), r["lostEdits"].as_u64()), (Some(1), Some(1), Some(0)), "{r}");
    assert_eq!(s.history.undo.len(), undo + 1, "one undo step");
    let pages = group_pages(&s, r["clips"][0]["clip"].as_u64().unwrap());
    assert_eq!(pages.len(), 2);
    assert!(s.active_sequence().unwrap().find_item(roll).is_none(), "the old pages are replaced");
    let t = texts(&s, pages[1].id);
    assert!(t.contains(&"Jordan Lee-Park".to_string()) && t.contains(&"Szereplők".to_string()) && t.contains(&"Ann Smith\nBob Jones".to_string()), "{t:?}");
    // the same place on the timeline
    assert_eq!(pages[0].start.0, v["clips"][0]["start"].as_i64().unwrap());

    // the rejected change is still offered; the kept hand edit is still recognised as one
    let new_roll = pages[1].id;
    let d = s.execute("graphics.credits.diff", json!({"clip": new_roll.0})).unwrap();
    assert_eq!(d["changes"].as_array().unwrap().len(), 1, "{d}");
    assert_eq!(d["manual"].as_array().unwrap().len(), 1);

    // undo brings the earlier pages back
    s.execute("edit.undo", json!({})).unwrap();
    assert!(s.active_sequence().unwrap().find_item(roll).is_some());
}

#[test]
fn credits_file_saves_reopens_without_the_sheet_and_reports_a_missing_source() {
    let mut s = demo("credits-file");
    let dir = tmp_dir("credits-file");
    let sheet = dir.join("credits.csv");
    std::fs::write(&sheet, SHEET).unwrap();
    // save straight from the spreadsheet, then from placed credits
    let a = dir.join("from-sheet.cfa4credits");
    s.execute("graphics.credits.save", json!({"to": a, "from": {"path": sheet}})).unwrap();
    let v = s.execute("graphics.credits.import", json!({"path": sheet})).unwrap();
    let page = v["clips"][0]["clip"].as_u64().unwrap();
    let b = dir.join("placed");
    let r = s.execute("graphics.credits.save", json!({"to": b, "clip": page})).unwrap();
    assert!(r["path"].as_str().unwrap().ends_with(".cfa4credits"));
    let text = std::fs::read_to_string(dir.join("placed.cfa4credits")).unwrap();
    assert!(text.contains("\"format\": \"cfa4.credits\"") && text.contains("Jordan Lee"));

    // the file opens on another machine: the table is embedded, the sheet is not needed
    std::fs::remove_file(&sheet).unwrap();
    let p = s.execute("graphics.credits.preview", json!({"path": a})).unwrap();
    assert_eq!(p["pages"].as_array().unwrap().len(), 2);
    let v2 = s.execute("graphics.credits.import", json!({"path": a, "time": 0})).unwrap();
    // but refreshing needs the spreadsheet: a clear error, and its new place can be given
    let page2 = v2["clips"][0]["clip"].as_u64().unwrap();
    let e = s.execute("graphics.credits.diff", json!({"clip": page2})).unwrap_err().to_string();
    assert!(e.contains("gone"), "{e}");
    let moved = dir.join("moved.csv");
    std::fs::write(&moved, SHEET.replace("Ann Smith", "Ann Smyth")).unwrap();
    let d = s.execute("graphics.credits.diff", json!({"clip": page2, "source": moved})).unwrap();
    assert_eq!(d["changes"].as_array().unwrap().len(), 1);

    // hostile documents are errors, not crashes
    for bad in [r#"{"format":"cfa4.credits","version":99}"#, r#"{"format":"cfa4.credits","table":"x"}"#, "{\"format\":\"cfa4.credits\""] {
        let f = dir.join("bad.cfa4credits");
        std::fs::write(&f, bad).unwrap();
        assert!(s.execute("graphics.credits.import", json!({"path": f})).is_err(), "{bad}");
    }
    // diff and refresh need a credits page
    assert!(s.execute("graphics.credits.diff", json!({"clip": 999_999})).is_err());
}

// ----- review fixes (C1) -----

fn layer_with_text(s: &Session, clip: ClipId, text: &str) -> cfa4_project::EffectInstance {
    item(s, clip).effects.into_iter().find(|e| matches!(e.params.get("text").map(|p| &p.value), Some(ParamValue::Text(t)) if t == text)).unwrap()
}

fn position(e: &cfa4_project::EffectInstance) -> (f64, f64) {
    match e.params.get("position").map(|p| &p.value) {
        Some(ParamValue::Vec2(v)) => (v.x, v.y),
        _ => (f64::NAN, f64::NAN),
    }
}

#[test]
fn a_full_undo_history_still_makes_import_and_refresh_one_step() {
    let mut s = demo("credits-undo-limit");
    let dir = tmp_dir("credits-undo-limit");
    let sheet = dir.join("credits.csv");
    std::fs::write(&sheet, SHEET).unwrap();
    // the history is at its limit: every new step pushes the oldest out
    s.history.limit = s.history.undo.len().max(1);
    let v = s.execute("graphics.credits.import", json!({"path": sheet})).unwrap();
    let first = clips(&v)[0];
    s.execute("edit.undo", json!({})).unwrap();
    assert!(s.active_sequence().unwrap().find_item(first).is_none(), "one undo removes every page");
    s.execute("edit.redo", json!({})).unwrap();
    std::fs::write(&sheet, SHEET.replace("Jordan Lee", "Jordan Lee-Park")).unwrap();
    let r = s.execute("graphics.credits.refresh", json!({"clip": first.0})).unwrap();
    assert!(s.active_sequence().unwrap().find_item(first).is_none());
    s.execute("edit.undo", json!({})).unwrap();
    assert!(s.active_sequence().unwrap().find_item(first).is_some(), "one undo brings the old pages back");
    assert!(s.active_sequence().unwrap().find_item(clips(&r)[0]).is_none());
    // a refresh that cannot read its spreadsheet changes nothing
    std::fs::remove_file(&sheet).unwrap();
    let n = s.active_sequence().unwrap().video_tracks.iter().map(|t| t.items.len()).sum::<usize>();
    assert!(s.execute("graphics.credits.refresh", json!({"clip": first.0})).is_err());
    assert_eq!(s.active_sequence().unwrap().video_tracks.iter().map(|t| t.items.len()).sum::<usize>(), n);
}

#[test]
fn a_hand_edit_moves_with_the_new_layout() {
    let mut s = demo("credits-rebase");
    let dir = tmp_dir("credits-rebase");
    let sheet = dir.join("credits.csv");
    std::fs::write(&sheet, SHEET).unwrap();
    let v = s.execute("graphics.credits.import", json!({"path": sheet})).unwrap();
    let roll = clips(&v)[1];
    hand_edit(&mut s, roll, "Cast", "Szereplők");
    let before = position(&layer_with_text(&s, roll, "Szereplők"));
    // a new block above the Cast block pushes it down
    std::fs::write(&sheet, SHEET.replace(",,,,,\n", ",,,,,\nProduced by,Pat Doe,,Centered,,\n,,,,,\n")).unwrap();
    let r = s.execute("graphics.credits.refresh", json!({"clip": roll.0})).unwrap();
    assert_eq!(r["keptEdits"].as_u64(), Some(1), "{r}");
    let new_roll = clips(&r)[1];
    let after = position(&layer_with_text(&s, new_roll, "Szereplők"));
    assert!(after.1 > before.1 + 10.0, "the edited head moved down with its block: {before:?} → {after:?}");
    // the names next to it moved by as much
    let names = position(&layer_with_text(&s, new_roll, "Ann Smith\nBob Jones"));
    let old_names = {
        let e = s.execute("edit.undo", json!({})).map(|_| layer_with_text(&s, roll, "Ann Smith\nBob Jones")).unwrap();
        position(&e)
    };
    assert!(((after.1 - before.1) - (names.1 - old_names.1)).abs() < 1e-6);
}

#[test]
fn repeated_blocks_and_pasted_copies_are_their_own() {
    let mut s = demo("credits-repeat");
    let dir = tmp_dir("credits-repeat");
    let sheet = dir.join("credits.csv");
    std::fs::write(&sheet, "Body,Page Style\nTHANK YOU,Card\nTHANK YOU,Card\n").unwrap();
    let v = s.execute("graphics.credits.import", json!({"path": sheet})).unwrap();
    let (a, b) = (clips(&v)[0], clips(&v)[1]);
    hand_edit(&mut s, a, "THANK YOU", "KÖSZÖNJÜK");
    let r = s.execute("graphics.credits.refresh", json!({"clip": a.0})).unwrap();
    let t: Vec<Vec<String>> = clips(&r).into_iter().map(|c| texts(&s, c)).collect();
    assert_eq!(t, vec![vec!["KÖSZÖNJÜK".to_string()], vec!["THANK YOU".to_string()]], "only the edited occurrence changed");
    let _ = b;

    // copy the pages and paste them later: refreshing the copy leaves the original alone
    let pages: Vec<u64> = clips(&r).iter().map(|c| c.0).collect();
    s.execute("timeline.select", json!({"clips": pages})).unwrap();
    s.execute("edit.copy", json!({})).unwrap();
    s.execute("playhead.set", json!({"seconds": 1200})).unwrap();
    s.execute("edit.paste", json!({})).unwrap();
    let pasted: Vec<ClipId> = s.state.selection.clone();
    assert_eq!(pasted.len(), 2);
    let link = |c: ClipId| item(&s, c).graphic.unwrap().credits.unwrap();
    assert_ne!(link(pasted[0]).group, link(clips(&r)[0]).group);
    assert_eq!(link(pasted[0]).group, link(pasted[1]).group);
    s.execute("graphics.credits.refresh", json!({"clip": pasted[0].0})).unwrap();
    for c in clips(&r) {
        assert!(s.active_sequence().unwrap().find_item(c).is_some(), "the original pages stay");
    }
}

#[test]
fn a_credits_file_elsewhere_keeps_its_picture_folder_and_big_sheets_save() {
    let mut s = demo("credits-docdir");
    let dir = tmp_dir("credits-docdir");
    let (sheets, docs) = (dir.join("sheets"), dir.join("docs"));
    std::fs::create_dir_all(&sheets).unwrap();
    std::fs::create_dir_all(&docs).unwrap();
    image::RgbaImage::from_pixel(40, 20, image::Rgba([1, 2, 3, 255])).save(docs.join("logo.png")).unwrap();
    let sheet = sheets.join("credits.csv");
    std::fs::write(&sheet, "Body\n{{Pic logo.png}}\nAnna\n").unwrap();
    let doc = docs.join("credits.cfa4credits");
    s.execute("graphics.credits.save", json!({"to": doc, "from": {"path": sheet}})).unwrap();
    let v = s.execute("graphics.credits.import", json!({"path": doc})).unwrap();
    assert_eq!(v["clips"][0]["pictures"].as_array().unwrap().len(), 1, "{v}");
    let r = s.execute("graphics.credits.refresh", json!({"clip": v["clips"][0]["clip"]})).unwrap();
    assert_eq!(r["clips"][0]["pictures"].as_array().unwrap().len(), 1, "the refresh finds the pictures too: {r}");

    // a sheet with many empty columns saves small enough to open again
    let mut wide = String::from("Body");
    wide.push_str(&",".repeat(250));
    wide.push('\n');
    for i in 0..2000 {
        wide.push_str(&format!("Name {i}{}\n", ",".repeat(250)));
    }
    std::fs::write(&sheet, wide).unwrap();
    let big = dir.join("big.cfa4credits");
    s.execute("graphics.credits.save", json!({"to": big, "from": {"path": sheet}})).unwrap();
    assert!(std::fs::metadata(&big).unwrap().len() < 1 << 20);
    assert!(s.execute("graphics.credits.preview", json!({"path": big})).is_ok());
}

#[test]
fn validate_reports_issues_for_sheets_and_placed_credits() {
    let mut s = demo("credits-validate");
    let sheet = "Head,Body,Content Style,Page Style\nCast,Kiss Anna,Gutter,Scroll\n,Kiss Ánna,,\n,{{Blank}},,\n,Bob,,\n";
    let v = s
        .execute("graphics.credits.validate", json!({"csv": sheet, "styling": {"contentStyles": [{"name": "Gutter", "body": {"font": "No Such Font"}}]}}))
        .unwrap();
    let codes: Vec<&str> = v["issues"].as_array().unwrap().iter().filter_map(|i| i["code"].as_str()).collect();
    assert!(codes.contains(&"missing-font") && codes.contains(&"name-spelling"), "{v}");
    assert!(v["errors"].as_u64().unwrap() >= 1);
    // the bundled font has Hungarian letters: no missing-glyphs for ő/ű in the default style
    let v = s.execute("graphics.credits.preview", json!({"csv": "Head,Body\nZeneszerző,Hegedűs Hanna\n"})).unwrap();
    let codes: Vec<&str> = v["issues"].as_array().unwrap().iter().filter_map(|i| i["code"].as_str()).collect();
    assert!(!codes.contains(&"missing-glyphs") && !codes.contains(&"missing-font"), "{v}");
    // placed credits: checked as accepted
    let placed = s.execute("graphics.credits.import", json!({"csv": SHEET})).unwrap();
    let page = placed["clips"][0]["clip"].as_u64().unwrap();
    let v = s.execute("graphics.credits.validate", json!({"clip": page})).unwrap();
    assert!(v["issues"].is_array(), "{v}");
    assert!(s.execute("graphics.credits.validate", json!({"clip": 999_999})).is_err());
}

#[test]
fn the_example_credits_pass_the_checks() {
    let mut s = demo("credits-validate-example");
    let v = s.execute("graphics.credits.validate", json!({"csv": include_str!("../../credits/examples/credits.csv")})).unwrap();
    let serious: Vec<&Value> = v["issues"].as_array().unwrap().iter().filter(|i| i["severity"] != "info").collect();
    assert!(serious.is_empty(), "{serious:#?}");
}

// ----- fit to music -----

/// A sequence with 32 s of generated 120 BPM music on A1 (the last 4 s silent), at 0 s.
fn with_music() -> (Session, ClipId) {
    use cfa4_audio_dsp::remix as dsp;
    const SR: u32 = 48_000;
    let (mut m, _) = dsp::test_music(SR, 120.0, 16, 3);
    // silence the last 4 seconds: the sound ends at 28 s
    for ch in &mut m {
        let n = ch.len();
        for v in ch.iter_mut().skip(n - 4 * SR as usize) {
            *v = 0.0;
        }
    }
    let mut s = Session::default();
    s.execute("file.newSequence", json!({"name": "credits", "audio": 1, "video": 2})).unwrap();
    let inter: Vec<f32> = (0..m[0].len()).flat_map(|i| [m[0][i], m[1][i]]).collect();
    let bytes: std::sync::Arc<[u8]> = crate::previews::write_wav_f32(&inter, SR).into();
    let item = crate::commands::import_bytes(&mut s, "/music.wav", bytes, None).unwrap();
    let r = s.execute("timeline.place", json!({"item": item.0, "audioTrack": "A1", "seconds": 0.0})).unwrap();
    (s, ClipId(r["clips"][0].as_u64().unwrap()))
}

fn total(s: &Session, group: u64) -> Tick {
    let p = group_pages(s, group);
    let (first, last) = (p.first().unwrap(), p.last().unwrap());
    Tick(last.start.0 + last.duration.0 - first.start.0)
}

#[test]
fn music_analysis_offers_lengths_and_changes_nothing() {
    let (mut s, music) = with_music();
    let undo = s.history.undo.len();
    let v = s.execute("graphics.credits.music", json!({"audio": music.0})).unwrap();
    let sec = |k: &str| v[k].as_i64().unwrap() as f64 / cfa4_time::TICKS_PER_SECOND as f64;
    assert!((sec("duration") - 32.0).abs() < 0.01, "{v}");
    assert!((sec("soundEnd") - 28.0).abs() < 0.1, "{v}");
    assert!((v["bpm"].as_f64().unwrap() - 120.0).abs() < 2.0, "{v}");
    let ids: Vec<&str> = v["suggestions"].as_array().unwrap().iter().filter_map(|x| x["id"].as_str()).collect();
    assert_eq!(&ids[..2], &["musicLength", "soundEnd"], "{v}");
    assert_eq!(s.history.undo.len(), undo, "analysis changes nothing");
}

#[test]
fn fit_to_music_in_place_keeps_cards_and_survives_a_refresh() {
    let (mut s, music) = with_music();
    let dir = tmp_dir("credits-fit");
    let sheet = dir.join("credits.csv");
    std::fs::write(&sheet, "Body,Page Style,Vertical Gap\nTITLE,Card,\nA,Scroll,\nB,,4\nC,,4\nD,,4\nEND,Card,\n").unwrap();
    s.execute("playhead.set", json!({"seconds": 3})).unwrap();
    let v = s.execute("graphics.credits.import", json!({"path": sheet})).unwrap();
    let group = v["group"].as_u64().unwrap();
    let card = Tick(v["clips"][0]["duration"].as_i64().unwrap());

    // fit to where the sound ends, with the credits moved to the start of the music
    let undo = s.history.undo.len();
    let r = s.execute("graphics.credits.fit", json!({"clip": group, "audio": music.0, "use": "soundEnd", "alignToAudio": true})).unwrap();
    assert_eq!(s.history.undo.len(), undo + 1, "one undo step");
    let g = r["clips"][0]["clip"].as_u64().unwrap();
    let want = r["report"]["target"].as_i64().unwrap();
    assert_eq!(total(&s, g).0, want, "exact to the frame: {r}");
    assert!((want as f64 / cfa4_time::TICKS_PER_SECOND as f64 - 28.0).abs() < 0.1);
    let pages = group_pages(&s, g);
    assert_eq!(pages[0].start, Tick::ZERO, "moved to the music's start");
    assert_eq!(pages[0].duration, card, "cards keep their length");

    // cards on the beat: whole beats of 0.5 s
    let r = s.execute("graphics.credits.fit", json!({"clip": g, "audio": music.0, "use": "musicLength", "cardsOnBeat": true})).unwrap();
    let g = r["clips"][0]["clip"].as_u64().unwrap();
    let pages = group_pages(&s, g);
    let beat = r["fit"]["cardBeat"].as_i64().unwrap() as f64 / cfa4_time::TICKS_PER_SECOND as f64;
    assert!((beat - 0.5).abs() < 0.02, "{r}");
    let card_beats = pages[0].duration.0 as f64 / r["fit"]["cardBeat"].as_f64().unwrap();
    assert!((card_beats - card_beats.round()).abs() < 0.05, "{card_beats}");
    assert_eq!(total(&s, g).0, r["report"]["target"].as_i64().unwrap());

    // a refresh from the sheet keeps the fit
    std::fs::write(&sheet, "Body,Page Style,Vertical Gap\nTITLE,Card,\nA,Scroll,\nB,,4\nC,,4\nD,,4\nE,,4\nEND,Card,\n").unwrap();
    let rr = s.execute("graphics.credits.refresh", json!({"clip": g})).unwrap();
    let g2 = rr["clips"][0]["clip"].as_u64().unwrap();
    assert_eq!(total(&s, g2).0, r["report"]["target"].as_i64().unwrap(), "{rr}");

    // and it can be undone, or switched off
    let off = s.execute("graphics.credits.fit", json!({"clip": g2, "off": true})).unwrap();
    assert!(off["fit"].is_null());
    assert!(s.execute("graphics.credits.fit", json!({"clip": g2, "seconds": -5})).is_err());
}

#[test]
fn the_music_under_the_credits_is_found_even_a_frame_off() {
    let (mut s, music) = with_music();
    // the credits start a little before the music
    s.execute("timeline.move", json!({"clips": [music.0], "delta": cfa4_time::TICKS_PER_SECOND / 50})).ok();
    let v = s.execute("graphics.credits.import", json!({"csv": "Body\nA\n", "time": 0})).unwrap();
    let page = v["clips"][0]["clip"].as_u64().unwrap();
    s.execute("timeline.select", json!({"clips": [page]})).unwrap();
    let m = s.execute("graphics.credits.music", json!({})).unwrap();
    assert_eq!(m["audio"].as_u64(), Some(music.0), "{m}");
    assert_eq!(m["credits"].as_u64(), Some(v["group"].as_u64().unwrap()));
}

#[test]
fn music_is_heard_as_the_timeline_plays_it_and_fitting_works_without_music() {
    let (mut s, audio) = with_music();
    let v = s.execute("graphics.credits.import", json!({"csv": SHEET, "time": 0})).unwrap();
    let credits = clips(&v)[0];
    let normal = s.execute("graphics.credits.music", json!({"clip": credits.0, "audio": audio.0})).unwrap();
    // twice as fast: the sound ends twice as early on the timeline
    s.execute("timeline.select", json!({"clips": [audio.0]})).unwrap();
    s.execute("clip.speedDuration", json!({"speed": 200.0})).unwrap();
    let fast = s.execute("graphics.credits.music", json!({"clip": credits.0, "audio": audio.0})).unwrap();
    let (a, b) = (normal["soundEnd"].as_i64().unwrap(), fast["soundEnd"].as_i64().unwrap());
    assert!((b * 2 - a).abs() < cfa4_time::TICKS_PER_SECOND / 5, "{a} vs {b}");
    // no music at all: the credits are still offered for a typed length
    s.execute("edit.clear", json!({"clips": [audio.0]})).unwrap();
    let none = s.execute("graphics.credits.music", json!({"clip": credits.0})).unwrap();
    assert!(none["audio"].is_null() && none["natural"].as_i64().unwrap() > 0, "{none}");
    s.execute("timeline.select", json!({"clips": [credits.0]})).unwrap();
    let r = s.execute("graphics.credits.fit", json!({"clip": none["credits"], "seconds": 30.0})).unwrap();
    // the asked length to the frame
    assert_eq!(r["report"]["result"], r["report"]["target"], "{r}");
    assert!((r["report"]["result"].as_i64().unwrap() - 30 * cfa4_time::TICKS_PER_SECOND).abs() < cfa4_time::TICKS_PER_SECOND / 20);
}

// ----- C4: backgrounds, transitions, crawls, guides -----

const LOOK: &str = r##"{"pageStyles":[
    {"name":"Night","behaviour":"card","transition":"dissolve","transitionFrames":10,
     "background":{"kind":"gradient","color":"#101030","color2":"#000000","opacity":80,"blur":4}},
    {"name":"Sky","behaviour":"card","background":{"kind":"image","file":"sky.png","fit":"fill"}}
]}"##;

fn track_of(s: &Session, c: ClipId) -> usize {
    s.active_sequence().unwrap().video_tracks.iter().position(|t| t.items.iter().any(|i| i.id == c)).unwrap()
}

#[test]
fn backgrounds_sit_below_their_pages_and_transitions_join_the_pages() {
    let mut s = demo("credits-look");
    let dir = tmp_dir("credits-look");
    image::RgbaImage::from_pixel(960, 400, image::Rgba([40, 90, 200, 255])).save(dir.join("sky.png")).unwrap();
    let undo = s.history.undo.len();
    std::fs::write(dir.join("look.csv"), "Body,Page Style\nFIRST,Night\nSECOND,Night\nTHIRD,Sky\n").unwrap();
    let v = s.execute("graphics.credits.import", json!({"path": dir.join("look.csv"), "styling": LOOK})).unwrap();
    assert_eq!(v["warnings"].as_array().unwrap().len(), 0, "{v}");
    assert_eq!(s.history.undo.len(), undo + 1, "one undo step");
    let pages = clips(&v);
    let bgs: Vec<ClipId> = v["clips"].as_array().unwrap().iter().map(|c| ClipId(c["background"].as_u64().unwrap())).collect();
    for (p, b) in pages.iter().zip(&bgs) {
        assert_eq!(track_of(&s, *b) + 1, track_of(&s, *p), "the background is just below its page");
        let (pi, bi) = (item(&s, *p), item(&s, *b));
        assert_eq!((pi.start, pi.duration), (bi.start, bi.duration));
    }
    // a gradient behind the first page, at 80 % and blurred
    let b0 = item(&s, bgs[0]);
    let shape = b0.effects.iter().find(|e| e.effect == "graphic_shape").unwrap();
    assert_eq!(shape.params["fill_kind"].value, ParamValue::Choice(1));
    assert_eq!(b0.effects.iter().find(|e| e.effect == "opacity").unwrap().params["opacity"].value, ParamValue::Float(80.0));
    assert!(b0.effects.iter().any(|e| e.effect == "gaussian_blur"));
    // the picture fills the 16:9 frame: 960×400 → scale by the height, 1080 / 400
    let q = s.active_sequence().unwrap();
    let fh = f64::from(q.settings.height);
    let b2 = item(&s, bgs[2]);
    let ParamValue::Float(scale) = b2.effects.iter().find(|e| e.effect == "motion").unwrap().params["scale"].value else { panic!() };
    assert!((scale - fh / 400.0 * 100.0).abs() < 1e-6, "{scale}");
    // a dissolve on the cuts out of the Night pages, and between their backgrounds; none out of
    // the last page
    let on = |c: ClipId| {
        let q = s.active_sequence().unwrap();
        q.video_tracks.iter().flat_map(|t| t.transitions.iter()).filter(|x| x.from == Some(c)).map(|x| x.effect.effect.clone()).collect::<Vec<_>>()
    };
    assert_eq!(on(pages[0]), vec!["cross_dissolve"]);
    assert_eq!(on(bgs[0]), vec!["cross_dissolve"]);
    assert_eq!(on(pages[1]), vec!["cross_dissolve"]);
    assert_eq!(on(bgs[1]), vec!["cross_dissolve"]);
    assert!(on(pages[2]).is_empty());
    assert_eq!(v["clips"][0]["transition"], json!(true));
    // the dissolve replaces the fades at its cut
    let fades = |c: ClipId| {
        let it = item(&s, c);
        let e = it.effects.iter().find(|e| e.effect == "graphic_text").unwrap();
        e.params["opacity"].keyframes.iter().map(|k| (k.time, k.value.clone())).collect::<Vec<_>>()
    };
    let f0 = fades(pages[0]);
    assert_eq!(f0.last().map(|k| k.1.clone()), Some(ParamValue::Float(100.0)), "no fade out into the dissolve: {f0:?}");

    // a refresh with nothing changed puts everything back on the same tracks
    let tracks: Vec<usize> = pages.iter().chain(&bgs).map(|c| track_of(&s, *c)).collect();
    let r = s.execute("graphics.credits.refresh", json!({"clip": pages[0].0})).unwrap();
    let pages2 = clips(&r);
    let bgs2: Vec<ClipId> = r["clips"].as_array().unwrap().iter().map(|c| ClipId(c["background"].as_u64().unwrap())).collect();
    let tracks2: Vec<usize> = pages2.iter().chain(&bgs2).map(|c| track_of(&s, *c)).collect();
    assert_eq!(tracks, tracks2);
    for c in &bgs {
        assert!(s.active_sequence().unwrap().find_item(*c).is_none(), "old backgrounds are gone");
    }
    s.execute("edit.undo", json!({})).unwrap();
    s.execute("edit.undo", json!({})).unwrap();
    assert!(s.active_sequence().unwrap().find_item(bgs[0]).is_none());
}

#[test]
fn a_crawl_runs_left_and_its_pictures_go_with_it() {
    let mut s = demo("credits-crawl");
    let dir = tmp_dir("credits-crawl");
    image::RgbaImage::from_pixel(200, 100, image::Rgba([200, 200, 30, 255])).save(dir.join("logo.png")).unwrap();
    let csv = "Head,Body,Page Style\nMusic,Kiss Anna,Crawl\n,{{Pic logo.png 80}},\nThanks,Everyone,\n";
    let v = s.execute("graphics.credits.import", json!({"csv": csv, "pictureDir": dir})).unwrap();
    assert_eq!(v["warnings"].as_array().unwrap().len(), 0, "{v}");
    assert_eq!(v["clips"][0]["behaviour"], "crawl");
    let page = item(&s, clips(&v)[0]);
    assert_eq!(page.graphic.as_ref().unwrap().roll.mode, RollMode::CrawlLeft);
    let pic = item(&s, ClipId(v["clips"][0]["pictures"][0].as_u64().unwrap()));
    let motion = pic.effects.iter().find(|e| e.effect == "motion").unwrap();
    let q = s.active_sequence().unwrap();
    let canvas = (q.settings.width, q.settings.height);
    for k in [0i64, 3, 7, 10] {
        let u = Tick(page.duration.0 * k / 10);
        let specs = item_layer_specs(&page, page.source_in + u, canvas);
        let holder = specs.iter().find(|(_, sp)| matches!(sp.content, LayerContent::Shape(_))).unwrap();
        let ParamValue::Vec2(at) = motion.params["position"].value_at(u) else { panic!() };
        let want = holder.1.transform.position;
        assert!((at.x - want.x).abs() < 1e-6 && (at.y - want.y).abs() < 1e-6, "t={k}/10: {at:?} vs {want:?}");
    }
}

#[test]
fn a_looped_video_background_runs_until_its_page_ends() {
    use crate::media_test_util::make_movie;
    let mut s = demo("credits-loop");
    let dir = tmp_dir("credits-loop");
    // a 12-frame loop at 24 fps (half a second), behind a 4-second card and a 2-second card
    make_movie(&dir.join("walk.mp4"), cfa4_media::DemoScene::Aurora, 320, 180, 12);
    let styling = r##"{"pageStyles":[
        {"name":"Loop","behaviour":"card","cardFrames":100,"transition":"dissolve","transitionFrames":6,
         "background":{"kind":"video","file":"walk.mp4","loop":true}},
        {"name":"Once","behaviour":"card","cardFrames":50,"background":{"kind":"video","file":"walk.mp4"}}
    ]}"##;
    let undo = s.history.undo.len();
    std::fs::write(dir.join("loop.csv"), "Body,Page Style\nFIRST,Loop\n,\n,\nSECOND,Once\n").unwrap();
    let v = s.execute("graphics.credits.import", json!({"path": dir.join("loop.csv"), "styling": styling})).unwrap();
    assert_eq!(v["warnings"].as_array().unwrap().len(), 0, "{v}");
    assert_eq!(s.history.undo.len(), undo + 1, "one undo step");
    let pages = clips(&v);
    let runs = |i: usize| -> Vec<ClipId> { v["clips"][i]["backgroundClips"].as_array().unwrap().iter().map(|c| ClipId(c.as_u64().unwrap())).collect() };
    let (looped, once) = (runs(0), runs(1));
    assert_eq!(v["clips"][0]["background"].as_u64(), Some(looped[0].0), "the first run is the page's background");
    // the loop runs back to back below its page, on one track, and ends with the page
    let page = item(&s, pages[0]);
    let media = cfa4_time::TICKS_PER_SECOND / 2;
    assert!(looped.len() >= 7, "{} runs", looped.len());
    let mut at = page.start;
    for c in &looped {
        let it = item(&s, *c);
        assert_eq!(track_of(&s, *c) + 1, track_of(&s, pages[0]), "below its page");
        assert_eq!(it.start, at, "back to back");
        assert!(it.duration.0 > 0 && it.duration.0 <= media, "no run is longer than the video");
        at = Tick(it.start.0 + it.duration.0);
    }
    assert_eq!(at, Tick(page.start.0 + page.duration.0), "the loop ends with its page");
    // without `loop` the video plays once and ends early
    assert_eq!(once.len(), 1);
    assert!(item(&s, once[0]).duration < item(&s, pages[1]).duration);
    // the dissolve joins the last run of the loop to the next page's background
    let from = |c: ClipId| {
        let q = s.active_sequence().unwrap();
        q.video_tracks.iter().flat_map(|t| t.transitions.iter()).filter(|x| x.from == Some(c)).map(|x| x.effect.effect.clone()).collect::<Vec<_>>()
    };
    assert_eq!(from(*looped.last().unwrap()), vec!["cross_dissolve"]);
    assert!(looped[..looped.len() - 1].iter().all(|c| from(*c).is_empty()));
    // a refresh replaces every run
    let r = s.execute("graphics.credits.refresh", json!({"clip": pages[0].0})).unwrap();
    for c in looped.iter().chain(&once) {
        assert!(s.active_sequence().unwrap().find_item(*c).is_none(), "old runs are gone");
    }
    assert_eq!(r["clips"][0]["backgroundClips"].as_array().unwrap().len(), looped.len());
}

#[test]
fn thumbnail_shows_the_background_and_guides() {
    let mut s = demo("credits-thumb-look");
    let styling = r##"{"pageStyles":[{"name":"Red","behaviour":"card","background":{"kind":"color","color":"#c00000"}}]}"##;
    let csv = "Body,Page Style,Spine Position\nA,Red,\nB,,-400\n";
    let shot = |s: &mut Session, extra: Value| {
        let mut p = json!({"csv": csv, "styling": styling, "width": 384});
        for (k, v) in extra.as_object().unwrap() {
            p[k] = v.clone();
        }
        let v = s.execute("graphics.credits.thumbnail", p).unwrap();
        let png = cfa4_project::gtemplate::base64_decode(v["pngBase64"].as_str().unwrap()).unwrap();
        image::load_from_memory(&png).unwrap().to_rgba8()
    };
    let plain = shot(&mut s, json!({}));
    // red in the corner: the background is behind the whole frame
    let c = plain.get_pixel(2, 2);
    assert!(c[0] > 150 && c[1] < 40 && c[3] > 250, "{c:?}");
    let guided = shot(&mut s, json!({"guides": true, "grid": true}));
    // the title-safe line is 5 % in (yellow over red), the centre line in the middle
    let (w, h) = guided.dimensions();
    let y = (f64::from(h) * 0.05).round() as u32;
    let g = guided.get_pixel(w / 2 + 20, y);
    assert!(g[1] > 150, "title safe at y={y}: {g:?}");
    assert_ne!(plain.get_pixel(w / 2, h / 4), guided.get_pixel(w / 2, h / 4), "centre line");
    // a spine 400 px left of the centre (on a 1080 frame) is drawn too
    let x = ((960.0 - 400.0 * f64::from(h) / 1080.0 * 1080.0 / f64::from(h)) * f64::from(w) / 1920.0).round() as u32;
    assert_ne!(plain.get_pixel(x, h / 3), guided.get_pixel(x, h / 3), "spine at x={x}");
}

#[test]
fn card_spine_points_are_previewed_and_drawn_as_diamonds() {
    let mut s = demo("credits-card-points");
    let csv = "Body,Page Style,Spine Position\nA,Card,-400 -200\nB,,300 100 Below\nC,,\n";
    let v = s.execute("graphics.credits.preview", json!({"csv": csv})).unwrap();
    assert_eq!(v["warnings"].as_array().unwrap().len(), 0, "{v}");
    let page = &v["pages"][0];
    let blocks = page["blocks"].as_array().unwrap();
    assert_eq!(blocks[0]["cardPoint"], json!({"y": -200.0, "anchor": "middle"}));
    assert_eq!(blocks[1]["cardPoint"], json!({"y": 100.0, "anchor": "below"}));
    assert_eq!(page["spinePoints"].as_array().unwrap().len(), 2);
    // on a scroll page the point is a warning
    let v = s.execute("graphics.credits.preview", json!({"csv": "Body,Spine Position\nA,0 50 Above\n"})).unwrap();
    assert_eq!(v["warnings"][0]["message"], "page 1: a spine's vertical position works on card pages only; it is ignored", "{v}");
    assert_eq!(v["pages"][0]["spinePoints"], json!([]));
    // the guides mark each point with a diamond: its tip, 12 px above the point
    let shot = |s: &mut Session, guides: bool| {
        let v = s.execute("graphics.credits.thumbnail", json!({"csv": csv, "width": 960, "guides": guides})).unwrap();
        let png = cfa4_project::gtemplate::base64_decode(v["pngBase64"].as_str().unwrap()).unwrap();
        image::load_from_memory(&png).unwrap().to_rgba8()
    };
    let (plain, guided) = (shot(&mut s, false), shot(&mut s, true));
    let (w, h) = guided.dimensions();
    let k = f64::from(h) / 1080.0;
    let tip = |x: f64, y: f64| (((960.0 + x) * k).round() as u32, ((540.0 + y - 12.0) * k).round() as u32);
    for (x, y) in [(-400.0, -200.0), (300.0, 100.0)] {
        let (px, py) = tip(x, y);
        assert!(px < w && py < h);
        assert_ne!(plain.get_pixel(px, py), guided.get_pixel(px, py), "diamond tip at ({px}, {py})");
    }
}

#[test]
fn transitions_join_pages_with_and_without_backgrounds_and_take_their_pictures_along() {
    let mut s = demo("credits-look-mixed");
    let dir = tmp_dir("credits-look-mixed");
    image::RgbaImage::from_pixel(200, 100, image::Rgba([200, 30, 30, 255])).save(dir.join("logo.png")).unwrap();
    let styling = r##"{"pageStyles":[
        {"name":"Lit","behaviour":"card","transition":"dissolve","transitionFrames":10,"background":{"kind":"color","color":"#202040"}},
        {"name":"Plain","behaviour":"card","transition":"dissolve","transitionFrames":10}
    ]}"##;
    let csv = "Body,Page Style\nFIRST,Lit\n{{Pic logo.png}},Plain\nTHIRD,Lit\n";
    let v = s.execute("graphics.credits.import", json!({"csv": csv, "styling": styling, "pictureDir": dir, "track": 0})).unwrap();
    assert_eq!(v["warnings"].as_array().unwrap().len(), 0, "{v}");
    let pages = clips(&v);
    // all pages on one track, the backgrounds on the one below
    let tracks: Vec<usize> = pages.iter().map(|c| track_of(&s, *c)).collect();
    assert!(tracks.iter().all(|t| *t == tracks[0]), "{tracks:?}");
    let bg = ClipId(v["clips"][0]["background"].as_u64().unwrap());
    assert_eq!(track_of(&s, bg) + 1, tracks[0]);
    for c in &pages[..2] {
        let q = s.active_sequence().unwrap();
        assert!(q.video_tracks.iter().flat_map(|t| t.transitions.iter()).any(|x| x.from == Some(*c)), "a transition out of every page but the last");
    }
    // the middle page's picture fades in and out across half of each transition
    let pic = item(&s, ClipId(v["clips"][1]["pictures"][0].as_u64().unwrap()));
    let op = &pic.effects.iter().find(|e| e.effect == "opacity").unwrap().params["opacity"];
    assert_eq!(op.value_at(Tick::ZERO), ParamValue::Float(0.0));
    assert_eq!(op.value_at(pic.duration), ParamValue::Float(0.0));
    assert_eq!(op.value_at(Tick(pic.duration.0 / 2)), ParamValue::Float(100.0));
}

// ----- C5: inline letter styles, leaders, parallel columns -----

#[test]
fn inline_styles_leaders_and_parallel_columns_with_the_real_text_engine() {
    let mut s = demo("credits-rich");
    let csv = "Head,Body,Content Style,Spine Position\n\
               Director,{{Style Bold}}Kiss{{Style}} Anna,Leaders,\n\
               Director of photography,Nagy Béla,,\n\
               Camera,Tóth Cili,Centered,-450\n\
               Sound,Szabó Dóra,,450 parallel\n";
    let v = s.execute("graphics.credits.import", json!({"csv": csv})).unwrap();
    assert_eq!(v["warnings"].as_array().unwrap().len(), 0, "{v}");
    let page = item(&s, clips(&v)[0]);
    let name = |e: &cfa4_project::EffectInstance| match e.params.get("name").map(|p| &p.value) {
        Some(ParamValue::Text(t)) => t.clone(),
        _ => String::new(),
    };
    let body = page.effects.iter().find(|e| matches!(e.params.get("text").map(|p| &p.value), Some(ParamValue::Text(t)) if t == "Kiss Anna")).unwrap();
    let runs = &body.layer.as_ref().unwrap().runs;
    assert_eq!((runs[0].start, runs[0].end, runs[0].style.font_style.as_deref()), (0, 4, Some("Bold")));
    let leaders: Vec<usize> = page
        .effects
        .iter()
        .filter(|e| name(e) == "Leader")
        .filter_map(|e| match e.params.get("text").map(|p| &p.value) {
            Some(ParamValue::Text(t)) => Some(t.len()),
            _ => None,
        })
        .collect();
    // both heads get dots across the gap; the short head's run on through its column
    assert_eq!(leaders.len(), 2);
    assert!(leaders[0] > leaders[1] * 3, "{leaders:?}");
    let t = texts(&s, clips(&v)[0]);
    assert!(t.iter().any(|x| x.contains(" . . .")), "{t:?}");
    // the parallel heads stand at the same height
    let y = |text: &str| {
        page.effects
            .iter()
            .find(|e| matches!(e.params.get("text").map(|p| &p.value), Some(ParamValue::Text(t)) if t == text))
            .and_then(|e| match e.params.get("position").map(|p| &p.value) {
                Some(ParamValue::Vec2(v)) => Some(v.y),
                _ => None,
            })
            .unwrap()
    };
    assert!((y("Camera") - y("Sound")).abs() < 1e-6);
    // the styles command lists the inline styles
    let st = s.execute("graphics.credits.styles", json!({})).unwrap();
    assert!(st["inlineStyles"].as_array().unwrap().iter().any(|n| n == "Bold"));
    assert!(st["contentStyles"].as_array().unwrap().iter().any(|n| n == "Leaders"));
}

// ----- C5 (2): portraits, videos, card entrances -----

#[test]
fn portraits_videos_and_card_entrances_with_the_real_engine() {
    use crate::media_test_util::make_movie;
    let mut s = demo("credits-portraits");
    let dir = tmp_dir("credits-portraits");
    image::RgbaImage::from_pixel(300, 400, image::Rgba([90, 120, 200, 255])).save(dir.join("anna.png")).unwrap();
    make_movie(&dir.join("intro.mp4"), cfa4_media::DemoScene::Aurora, 320, 180, 12);
    let styling = r#"{"pageStyles":[{"name":"In","behaviour":"card","cardFrames":150,"entrance":"slideLeft","staggerFrames":6}]}"#;
    let csv = "Body,Content Style,Page Style\n{{Pic anna.png}} Kiss Anna,Portraits,In\nNagy Béla,,\n,,\n{{Video intro.mp4 180}},,\n";
    let v = s.execute("graphics.credits.import", json!({"csv": csv, "styling": styling, "pictureDir": dir})).unwrap();
    assert_eq!(v["warnings"].as_array().unwrap().len(), 0, "{v}");
    let pics: Vec<ClipId> = v["clips"][0]["pictures"].as_array().unwrap().iter().map(|c| ClipId(c.as_u64().unwrap())).collect();
    assert_eq!(pics.len(), 2, "a portrait and a video: {v}");
    let page = item(&s, clips(&v)[0]);
    let (portrait, video) = (item(&s, pics[0]), item(&s, pics[1]));
    // the video is 12 frames at 24 fps: half a second, shorter than the card, so it ends early
    assert!(video.duration < page.duration && video.duration.0 > 0);
    // the portrait slides in with its block; the video comes later (the next block)
    let pos = |it: &TrackItem| it.effects.iter().find(|e| e.effect == "motion").unwrap().params["position"].clone();
    assert!(pos(&portrait).is_animated() && pos(&video).is_animated());
    let arrives = |it: &TrackItem| pos(it).keyframes.iter().map(|k| k.time).max().unwrap();
    assert!(arrives(&video) > arrives(&portrait));
    // the name is under its portrait
    let name = page.effects.iter().find(|e| matches!(e.params.get("text").map(|p| &p.value), Some(ParamValue::Text(t)) if t == "Kiss Anna")).unwrap();
    let ParamValue::Vec2(at) = name.params["position"].value.clone() else { panic!() };
    let ParamValue::Vec2(face) = pos(&portrait).value else { panic!() };
    assert!((at.x - face.x).abs() < 1e-6 && face.y < at.y);
}

#[test]
fn a_looped_video_in_a_cell_rolls_and_fades_as_one_clip_would() {
    use crate::media_test_util::make_movie;
    let mut s = demo("credits-cell-loop");
    let dir = tmp_dir("credits-cell-loop");
    // a half-second loop (12 frames at 24 fps) on a scroll page and on a card with an entrance
    make_movie(&dir.join("walk.mp4"), cfa4_media::DemoScene::Aurora, 320, 180, 12);
    let styling = r#"{"pageStyles":[{"name":"In","behaviour":"card","cardFrames":100,"entrance":"slideLeft","fadeInFrames":12,"fadeOutFrames":12}]}"#;
    let csv = "Body,Page Style\n{{Video walk.mp4 120 loop}},Scroll\nNagy Béla,\nKiss Anna,\n,\n,\n{{Videó walk.mp4 ismétlés}},In\n";
    let undo = s.history.undo.len();
    let v = s.execute("graphics.credits.import", json!({"csv": csv, "styling": styling, "pictureDir": dir})).unwrap();
    assert_eq!(v["warnings"].as_array().unwrap().len(), 0, "{v}");
    assert_eq!(s.history.undo.len(), undo + 1, "one undo step");
    let media = cfa4_time::TICKS_PER_SECOND / 2;
    for (k, behaviour) in [(0usize, "scroll"), (1, "card")] {
        assert_eq!(v["clips"][k]["behaviour"], behaviour);
        let page = item(&s, clips(&v)[k]);
        let runs: Vec<TrackItem> = v["clips"][k]["pictures"].as_array().unwrap().iter().map(|c| item(&s, ClipId(c.as_u64().unwrap()))).collect();
        assert!(runs.len() >= 4, "{behaviour}: {} runs", runs.len());
        // back to back on one track above the page, never longer than the video, ending with the page
        let track = track_of(&s, runs[0].id);
        assert!(track > track_of(&s, page.id));
        let mut at = page.start;
        for r in &runs {
            assert_eq!((track_of(&s, r.id), r.start), (track, at), "{behaviour}: back to back");
            assert!(r.duration.0 > 0 && r.duration.0 <= media);
            at = Tick(r.start.0 + r.duration.0);
        }
        assert_eq!(at, Tick(page.start.0 + page.duration.0), "{behaviour}: the loop ends with its page");
        // across the page the runs move and fade as one clip over the page: at each run's ends,
        // the same values as the run before ends with and the next starts with
        let param = |r: &TrackItem, fx: &str, id: &str| r.effects.iter().find(|e| e.effect == fx).unwrap().params[id].clone();
        for w in runs.windows(2) {
            let (a, b) = (&w[0], &w[1]);
            let (ParamValue::Vec2(end), ParamValue::Vec2(start)) =
                (param(a, "motion", "position").value_at(a.duration), param(b, "motion", "position").value_at(Tick::ZERO))
            else {
                panic!()
            };
            assert!((end.x - start.x).abs() < 1e-6 && (end.y - start.y).abs() < 1e-6, "{behaviour}: {end:?} then {start:?}");
            let (oa, ob) =
                (param(a, "opacity", "opacity").value_at(a.duration).as_f64().unwrap(), param(b, "opacity", "opacity").value_at(Tick::ZERO).as_f64().unwrap());
            assert!((oa - ob).abs() < 1e-6, "{behaviour}: opacity {oa} then {ob}");
        }
        let first = param(&runs[0], "opacity", "opacity");
        let last = runs.last().unwrap();
        match behaviour {
            // the roll: from below the frame at the page's start to above it at its end
            "scroll" => {
                let (ParamValue::Vec2(a), ParamValue::Vec2(b)) =
                    (param(&runs[0], "motion", "position").value_at(Tick::ZERO), param(last, "motion", "position").value_at(last.duration))
                else {
                    panic!()
                };
                assert!(a.y > b.y, "{a:?} rolls up to {b:?}");
            }
            // the card: fades in on the first run, out on the last
            _ => {
                assert_eq!(first.value_at(Tick::ZERO).as_f64(), Some(0.0));
                assert_eq!(param(last, "opacity", "opacity").value_at(last.duration).as_f64(), Some(0.0));
            }
        }
    }
}

// ----- C6: templates -----

#[test]
fn templates_list_save_apply_and_delete() {
    let mut s = demo("credits-templates");
    let dir = tmp_dir("credits-templates");
    // built-in ones are listed with their licence
    let list = s.execute("graphics.credits.templates", json!({})).unwrap();
    let ids: Vec<String> = list["templates"].as_array().unwrap().iter().map(|t| t["id"].as_str().unwrap().to_string()).collect();
    assert!(ids.contains(&"cfa4-cards-and-roll".to_string()), "{ids:?}");
    assert!(list["templates"].as_array().unwrap().iter().all(|t| t["category"] == "builtin" && t["license"] == "MIT OR Apache-2.0"));
    // a new spreadsheet from a template, imported with it
    let sheet = dir.join("new.csv");
    s.execute("graphics.credits.template.newSheet", json!({"id": "cfa4-cards-and-roll", "to": sheet})).unwrap();
    let v = s.execute("graphics.credits.import", json!({"path": sheet, "template": "Cards and Roll"})).unwrap();
    assert_eq!(v["warnings"].as_array().unwrap().len(), 0, "{v}");
    assert!(v["clips"][0]["background"].is_u64(), "the template's background came along: {v}");
    let page = clips(&v)[0];

    // save the placed credits as a project template and as a user template
    s.execute("timeline.select", json!({"clips": [page.0]})).unwrap();
    let undo = s.history.undo.len();
    let r = s.execute("graphics.credits.template.save", json!({"name": "Fesztivál", "where": "project", "license": "CC-BY-4.0"})).unwrap();
    assert_eq!(r["id"], "fesztivál");
    assert_eq!(s.history.undo.len(), undo + 1);
    let r = s.execute("graphics.credits.template.save", json!({"name": "Saját", "styling": {"defaultPageStyle": "Card"}})).unwrap();
    assert!(std::path::Path::new(r["path"].as_str().unwrap()).is_file());
    let list = s.execute("graphics.credits.templates", json!({})).unwrap();
    let cats: Vec<(String, String)> =
        list["templates"].as_array().unwrap().iter().map(|t| (t["id"].as_str().unwrap().to_string(), t["category"].as_str().unwrap().to_string())).collect();
    assert!(cats.contains(&("fesztivál".into(), "project".into())) && cats.contains(&("saját".into(), "user".into())), "{cats:?}");
    // the project template travels with the project
    assert_eq!(s.project.credits_templates.len(), 1);

    // apply another template to the placed credits: one undo step, same rows
    let before = texts(&s, page);
    let r = s.execute("graphics.credits.template.apply", json!({"id": "cfa4-classic-roll"})).unwrap();
    let new_page = clips(&r)[0];
    assert_eq!(texts(&s, new_page), before);
    assert!(r["clips"][0]["background"].is_null(), "the classic roll has no background: {r}");
    s.execute("edit.undo", json!({})).unwrap();
    assert!(s.active_sequence().unwrap().find_item(page).is_some());

    // built-in templates stay; user and project ones go
    assert!(s.execute("graphics.credits.template.delete", json!({"id": "cfa4-classic-roll"})).is_err());
    s.execute("graphics.credits.template.delete", json!({"id": "saját"})).unwrap();
    s.execute("graphics.credits.template.delete", json!({"id": "fesztivál"})).unwrap();
    assert!(s.project.credits_templates.is_empty());
    assert!(s.execute("graphics.credits.template.get", json!({"id": "saját"})).is_err());
    // a damaged template file is refused, not a crash
    let bad = dir.join("bad.cfa4credtpl");
    std::fs::write(&bad, b"{not json").unwrap();
    assert!(s.execute("graphics.credits.template.get", json!({"id": bad})).is_err());
}

#[test]
fn template_review_fixes_big_files_style_changes_and_background_paths() {
    let mut s = demo("credits-templates-fixes");
    let dir = tmp_dir("credits-templates-fixes");
    // a huge file in the user's templates is skipped without being read
    let lib = s.prefs_path.as_ref().unwrap().parent().unwrap().join("Credits Templates");
    std::fs::create_dir_all(&lib).unwrap();
    let f = std::fs::File::create(lib.join("huge.cfa4credtpl")).unwrap();
    f.set_len(64 << 20).unwrap();
    let list = s.execute("graphics.credits.templates", json!({})).unwrap();
    assert!(list["templates"].as_array().unwrap().iter().all(|t| t["path"].is_null()), "{list}");

    // a template that changes the blocks' default style keeps the hand edits
    let sheet = dir.join("plain.csv");
    std::fs::write(&sheet, "Body,Page Style\nAnna Kiss,Card\n").unwrap();
    let v = s.execute("graphics.credits.import", json!({"path": sheet})).unwrap();
    let page = clips(&v)[0];
    hand_edit(&mut s, page, "Anna Kiss", "Kiss Anna");
    s.execute("timeline.select", json!({"clips": [page.0]})).unwrap();
    let styling = r#"{"defaultContentStyle":"Centered","pageStyles":[{"name":"Card","behaviour":"card","cardFrames":90}]}"#;
    s.execute("graphics.credits.template.save", json!({"name": "Other", "styling": styling})).unwrap();
    let r = s.execute("graphics.credits.template.apply", json!({"id": "other"})).unwrap();
    assert_eq!(texts(&s, clips(&r)[0]), vec!["Kiss Anna".to_string()], "{r}");

    // a background picture is named where it was found
    image::RgbaImage::from_pixel(16, 9, image::Rgba([1, 2, 3, 255])).save(dir.join("sky.png")).unwrap();
    let st = r#"{"pageStyles":[{"name":"Card","behaviour":"card","background":{"kind":"image","file":"sky.png"}}]}"#;
    s.execute("graphics.credits.template.save", json!({"name": "Sky", "from": {"path": sheet, "styling": st}})).unwrap();
    let t = s.execute("graphics.credits.template.get", json!({"id": "sky"})).unwrap();
    let file = t["template"]["styling"]["pageStyles"][0]["background"]["file"].as_str().unwrap().to_string();
    assert!(std::path::Path::new(&file).is_absolute() && file.ends_with("sky.png"), "{file}");
}

// ----- C17: template manager -----

#[test]
fn templates_by_kind_and_genre_saved_without_content_with_their_graphics() {
    let mut s = demo("credits-c17");
    let dir = tmp_dir("credits-c17");
    // the ten kinds; filters by kind, genre, category and text
    let kinds = s.execute("graphics.credits.template.kinds", json!({})).unwrap();
    assert_eq!(kinds["kinds"].as_array().unwrap().len(), 10);
    let lt = s.execute("graphics.credits.templates", json!({"kind": "lowerThird"})).unwrap();
    let lt = lt["templates"].as_array().unwrap();
    assert!(!lt.is_empty() && lt.iter().all(|t| t["kinds"].as_array().unwrap().iter().any(|k| k == "lowerThird")), "{lt:?}");
    assert!(s.execute("graphics.credits.templates", json!({"kind": "weather"})).is_err());
    let horror = s.execute("graphics.credits.templates", json!({"genre": "horror"})).unwrap();
    assert_eq!(horror["templates"][0]["id"], "cfa4-genre-horror");
    assert_eq!(horror["templates"][0]["name"], "Horror");
    let q = s.execute("graphics.credits.templates", json!({"query": "TICKER", "category": "builtin"})).unwrap();
    assert!(!q["templates"].as_array().unwrap().is_empty());
    assert!(s.execute("graphics.credits.templates", json!({"category": "user"})).unwrap()["templates"].as_array().unwrap().is_empty());

    // a graphics template of the user's, next to the spreadsheet, on the title page
    let mut g = cfa4_project::gtemplate::builtin_templates().into_iter().find(|t| t.id == "builtin:title-centered").unwrap();
    g.id = "x".into();
    g.name = "Festival Title".into();
    std::fs::write(dir.join("festival.fcgt"), g.to_json()).unwrap();
    let sheet = dir.join("film.csv");
    std::fs::write(&sheet, "Head,Body,Page Style\n,A KÖD,Title\nRendező,Nagy Péter,Roll\n,Kiss Anna,\n").unwrap();
    let st =
        r#"{"defaultPageStyle":"Roll","pageStyles":[{"name":"Title","behaviour":"title","template":"festival.fcgt"},{"name":"Roll","behaviour":"scroll"}]}"#;
    let v = s.execute("graphics.credits.import", json!({"path": sheet, "styling": st})).unwrap();
    s.execute("timeline.select", json!({"clips": [clips(&v)[0].0]})).unwrap();

    // saved as a template: the structure, not the names (Q16); the graphic goes inside
    let r = s.execute("graphics.credits.template.save", json!({"name": "Fesztivál", "genres": ["drama"], "kinds": ["opening", "roll"]})).unwrap();
    assert_eq!(r["category"], "user");
    let t = s.execute("graphics.credits.template.get", json!({"id": "fesztivál"})).unwrap();
    let csv = t["sampleCsv"].as_str().unwrap();
    assert!(!csv.contains("KÖD") && !csv.contains("Nagy") && !csv.contains("Kiss") && !csv.contains("Rendező"), "{csv}");
    assert!(csv.contains("THE TITLE") && csv.contains("Name Surname"), "{csv}");
    assert_eq!(t["template"]["kinds"], json!(["opening", "roll"]));
    assert_eq!(t["template"]["graphics"][0]["name"], "Festival Title");
    assert_eq!(t["template"]["styling"]["pageStyles"][0]["template"], "user:festival-title");
    assert_eq!(s.execute("graphics.credits.templates", json!({"genre": "drama", "category": "user"})).unwrap()["templates"].as_array().unwrap().len(), 1);

    // exported and imported elsewhere: the graphic is installed where it is missing
    let file = dir.join("fesztival.cfa4credtpl");
    s.execute("graphics.credits.template.export", json!({"id": "fesztivál", "to": file})).unwrap();
    let mut other = demo("credits-c17-other");
    let r = other.execute("graphics.credits.template.import", json!({"path": file, "where": "project"})).unwrap();
    assert_eq!(r["category"], "project");
    assert!(other.execute("graphics.template.list", json!({"source": "user"})).unwrap().as_array().unwrap().iter().any(|e| e["name"] == "Festival Title"));
    // a built-in template exported is a user copy that does not hide the built-in one
    let copy = dir.join("horror.cfa4credtpl");
    let r = s.execute("graphics.credits.template.export", json!({"id": "cfa4-genre-horror", "to": copy})).unwrap();
    assert_eq!(r["id"], "user-cfa4-genre-horror");

    // a built-in template edited and saved under a new name; the built-in one stays
    let r = s.execute("graphics.credits.template.save", json!({"name": "My Horror", "basedOn": "cfa4-genre-horror", "where": "project"})).unwrap();
    let mine = s.execute("graphics.credits.template.get", json!({"id": r["id"]})).unwrap();
    assert_eq!(mine["template"]["genres"], json!(["horror"]));
    assert_eq!(mine["template"]["source"], "based on Horror");
    assert!(s.execute("graphics.credits.template.get", json!({"id": "cfa4-genre-horror"})).is_ok());
}

#[test]
fn genres_of_your_own_are_kept_in_the_preferences_and_travel_with_templates() {
    let mut s = demo("credits-c17-genres");
    let all = s.execute("graphics.credits.genres", json!({})).unwrap();
    assert_eq!(all["genres"].as_array().unwrap().len(), 21);
    let id = s.execute("graphics.credits.genre.add", json!({"name": "Film noir"})).unwrap()["id"].as_str().unwrap().to_string();
    assert!(s.execute("graphics.credits.genre.add", json!({"name": "film noir"})).is_err());
    s.execute("graphics.credits.genre.rename", json!({"id": id, "name": "Noir"})).unwrap();
    assert!(s.execute("graphics.credits.genre.rename", json!({"id": "drama", "name": "X"})).is_err());
    // saved in the preferences file
    let prefs = std::fs::read_to_string(s.prefs_path.as_ref().unwrap()).unwrap();
    assert!(prefs.contains("Noir"), "{prefs}");
    // a template names it and carries its name
    s.execute("graphics.credits.template.save", json!({"name": "Shadows", "styling": {"defaultPageStyle": "Card"}, "genres": [id], "where": "project"}))
        .unwrap();
    let t = s.execute("graphics.credits.template.get", json!({"id": "shadows"})).unwrap();
    assert_eq!(t["template"]["genreNames"][0]["name"], "Noir");
    // a built-in genre is hidden and shown again; the user's own is deleted
    let r = s.execute("graphics.credits.genre.remove", json!({"id": "western"})).unwrap();
    assert_eq!(r["hidden"], true);
    let g = s.execute("graphics.credits.genres", json!({})).unwrap();
    assert!(g["genres"].as_array().unwrap().iter().any(|x| x["id"] == "western" && x["hidden"] == true));
    s.execute("graphics.credits.genre.remove", json!({"id": "western", "show": true})).unwrap();
    let r = s.execute("graphics.credits.genre.remove", json!({"id": id})).unwrap();
    assert_eq!(r["deleted"], true);
    // still listed: the project's template carries it
    let g = s.execute("graphics.credits.genres", json!({})).unwrap();
    assert!(g["genres"].as_array().unwrap().iter().any(|x| x["id"] == json!(id) && x["builtin"] == false));
    assert!(s.execute("graphics.credits.genre.remove", json!({"id": "user-nope"})).is_err());
}

// ----- C7: Cinecred projects -----

#[test]
fn a_cinecred_project_folder_opens_as_credits() {
    let mut s = demo("credits-cinecred");
    let dir = tmp_dir("credits-cinecred");
    let proj = dir.join("Film");
    std::fs::create_dir_all(&proj).unwrap();
    std::fs::write(
        proj.join("Styling.toml"),
        "version = \"1.9.1\"\n[global]\nresolution = \"1920x1080\"\nunitVGapPx = 32.0\n\
         [[pageStyle]]\nname = \"Card\"\nbehavior = \"CARD\"\ncardRuntimeFrames = 100\n\
         [[pageStyle]]\nname = \"Scroll\"\nbehavior = \"SCROLL\"\nscrollPxPerFrame = 3.0\n\
         [[contentStyle]]\nname = \"Gutter\"\nblockOrientation = \"HORIZONTAL\"\nbodyLetterStyleName = \"Name\"\n\
         [[letterStyle]]\nname = \"Name\"\nfont = \"Inter Bold\"\nheightPx = 48.0\n\
         [[transitionStyle]]\nname = \"Linear\"\n",
    )
    .unwrap();
    image::RgbaImage::from_pixel(80, 40, image::Rgba([10, 200, 10, 255])).save(proj.join("logo.png")).unwrap();
    std::fs::write(
        proj.join("Credits.csv"),
        "@Head,@Body,@Tail,@Vertical Gap,@Content Style,@Break Harmonization,@Spine Position,@Page Style,@Page Runtime,@Page Gap\n\
         ,A FILM,,,Gutter,,,Card,,\n\
         Director,Anna Kiss,,,,,,Scroll,,\n\
         ,{{Pic logo}},,,,,,,,\n",
    )
    .unwrap();
    std::fs::write(proj.join("other.csv"), "Body\nX\n").unwrap();
    let pv = s.execute("graphics.credits.preview", json!({"path": proj})).unwrap();
    let warnings: Vec<String> = pv["warnings"].as_array().unwrap().iter().map(|w| w["message"].as_str().unwrap().to_string()).collect();
    assert!(warnings.iter().any(|w| w.contains("Credits.csv") && w.contains("2 credits spreadsheets")), "{warnings:?}");
    assert!(warnings.iter().any(|w| w.contains("transition curves")), "{warnings:?}");
    assert_eq!(pv["pages"].as_array().unwrap().len(), 2);
    // the Styling.toml file names the project too; import places the pages and the logo
    let v = s.execute("graphics.credits.import", json!({"path": proj.join("Styling.toml")})).unwrap();
    assert_eq!(v["clips"][1]["pictures"].as_array().unwrap().len(), 1, "{v}");
    let card = item(&s, clips(&v)[0]);
    let title = card.effects.iter().find(|e| matches!(e.params.get("text").map(|p| &p.value), Some(ParamValue::Text(t)) if t == "A FILM")).unwrap();
    assert_eq!(title.params["font_style"].value, ParamValue::Text("Bold".into()));
    assert_eq!(card.duration, s.sequence_rate().tick_of(100));
    // linked like any credits: the spreadsheet is the source to refresh from
    std::fs::write(proj.join("Credits.csv"), std::fs::read_to_string(proj.join("Credits.csv")).unwrap().replace("Anna Kiss", "Anna Kiss-Nagy")).unwrap();
    let d = s.execute("graphics.credits.diff", json!({"clip": clips(&v)[0].0})).unwrap();
    assert_eq!(d["changes"].as_array().unwrap().len(), 1, "{d}");
    // the other spreadsheet on request; a missing one is an error
    assert!(s.execute("graphics.credits.preview", json!({"path": proj, "credits": "other.csv"})).is_ok());
    assert!(s.execute("graphics.credits.preview", json!({"path": proj, "credits": "nope.csv"})).is_err());
}

#[test]
fn preview_lists_each_pages_blocks_and_where_a_roll_shows_them() {
    let mut s = demo("credits-preview-blocks");
    let v = s.execute("graphics.credits.preview", json!({"csv": SHEET})).unwrap();
    let pages = v["pages"].as_array().unwrap();
    assert_eq!(pages.len(), 2);
    let card = &pages[0];
    assert_eq!(card["blocks"][0]["body"][0], "THE LONG WAY HOME");
    assert_eq!(card["blocks"][0]["at"], 0.5);
    let roll = pages[1]["blocks"].as_array().unwrap();
    assert_eq!(roll.len(), 2);
    assert_eq!(roll[0]["head"], "Directed by");
    assert_eq!(roll[1]["head"], "Cast");
    assert_eq!(roll[1]["bodyCount"], 2);
    assert_eq!(roll[1]["tails"], 1);
    assert_eq!(roll[1]["row"], 5);
    assert_eq!(roll[1]["lastRow"], 6);
    assert!(pages[1]["row"].as_u64().unwrap() >= 3);
    // the later block comes into view later in the roll
    let (a, b) = (roll[0]["at"].as_f64().unwrap(), roll[1]["at"].as_f64().unwrap());
    assert!(0.0 < a && a < b && b < 1.0, "{a} {b}");
}

#[test]
fn preview_blocks_survive_hostile_cells() {
    let mut s = demo("credits-preview-blocks-hostile");
    let long = "é".repeat(5_000);
    let many: String = (0..200).map(|i| format!(",Name {i}\n")).collect();
    let csv = format!("Head,Body\n{long},{long}\n{many}");
    let v = s.execute("graphics.credits.preview", json!({"csv": csv})).unwrap();
    let b = &v["pages"][0]["blocks"][0];
    assert!(b["head"].as_str().unwrap().chars().count() <= 200);
    assert_eq!(b["body"].as_array().unwrap().len(), 40);
    assert_eq!(b["bodyCount"], 201);
}

#[test]
fn preview_names_a_hooked_spine() {
    let mut s = demo("credits-preview-hook");
    let csv = "Head,Body,Spine Position\nCamera,Anna,-300\nSound,Emil,Hook 1 Middle-Top 600 10\n";
    let v = s.execute("graphics.credits.preview", json!({"csv": csv})).unwrap();
    let blocks = v["pages"][0]["blocks"].as_array().unwrap();
    assert!(blocks[0]["hook"].is_null());
    assert_eq!(blocks[1]["hook"], json!({"back": 1, "from": "middle", "to": "top", "dx": 600.0, "dy": 10.0}));
}

#[test]
fn refresh_fit_and_template_name_the_new_group() {
    let mut s = demo("credits-new-group");
    let dir = tmp_dir("credits-new-group-sheet");
    let sheet = dir.join("credits.csv");
    std::fs::write(&sheet, "Head,Body,Page Style\nDirected by,Jordan Lee,Card\n").unwrap();
    let v = s.execute("graphics.credits.import", json!({"path": sheet})).unwrap();
    let g = v["group"].as_u64().unwrap();
    std::fs::write(&sheet, "Head,Body,Page Style\nDirected by,Jordan Lee,Card\nMusic,Ann Smith,Card\n").unwrap();
    let r = s.execute("graphics.credits.refresh", json!({"clip": g})).unwrap();
    let g2 = r["group"].as_u64().unwrap();
    assert_eq!(Some(g2), r["clips"][0]["clip"].as_u64());
    // the new group goes on to the next command
    let f = s.execute("graphics.credits.fit", json!({"clip": g2, "seconds": 12})).unwrap();
    let g3 = f["group"].as_u64().unwrap();
    assert_eq!(Some(g3), f["clips"][0]["clip"].as_u64());
    let id = s.execute("graphics.credits.templates", json!({})).unwrap()["templates"][0]["id"].as_str().unwrap().to_string();
    let t = s.execute("graphics.credits.template.apply", json!({"clip": g3, "id": id})).unwrap();
    assert_eq!(t["group"].as_u64(), t["clips"][0]["clip"].as_u64());
}

/// F10-C16: one sheet holds the main title, lower thirds and the roll; each title or lower third
/// is a graphic filled from its row, linked to its template, and a refresh keeps hand edits.
#[test]
fn title_and_lower_third_pages_fill_graphics_templates() {
    let mut s = demo("credits-scenes");
    let dir = tmp_dir("credits-scenes");
    // a template next to the sheet, by file name: the built-in rule lower third under a new id
    let mut mine = cfa4_project::gtemplate::builtin_templates().into_iter().find(|t| t.id == "builtin:lower-third-rule").unwrap();
    mine.id = "user:mine".into();
    mine.name = "Mine".into();
    std::fs::write(dir.join("mine.fcgt"), mine.to_json()).unwrap();
    let sheet = dir.join("scenes.csv");
    let csv = "Head,Body,Page Style\n\
               a film by,THE LONG WAY HOME,Title\n\
               Historian,Anna Kovács,Names\n\
               Archivist,Ben Ode,\n\
               Directed by,Jordan Lee,Scroll\n";
    std::fs::write(&sheet, csv).unwrap();
    let styling = json!({"pageStyles": [{"name": "Names", "behaviour": "lowerThird", "template": "mine.fcgt", "gapAfterFrames": 0}]});
    let v = s.execute("graphics.credits.import", json!({"path": sheet, "styling": styling})).unwrap();
    assert_eq!(v["warnings"].as_array().unwrap().len(), 0, "{v}");
    let kinds: Vec<&str> = v["clips"].as_array().unwrap().iter().map(|c| c["behaviour"].as_str().unwrap()).collect();
    assert_eq!(kinds, vec!["title", "lowerThird", "lowerThird", "scroll"]);
    let c = clips(&v);
    assert_eq!(texts(&s, c[0]), vec!["THE LONG WAY HOME", "a film by"]);
    assert_eq!(texts(&s, c[1]), vec!["Anna Kovács", "Historian"]);
    assert_eq!(texts(&s, c[2]), vec!["Ben Ode", "Archivist"]);
    let g = item(&s, c[1]).graphic.unwrap();
    assert_eq!(g.template.as_ref().map(|t| t.id.as_str()), Some("user:mine"));
    assert_eq!(g.credits.as_ref().map(|l| l.page), Some(1));
    // the lower thirds follow each other without a gap
    assert_eq!(v["clips"][2]["start"].as_i64().unwrap(), v["clips"][1]["start"].as_i64().unwrap() + v["clips"][1]["duration"].as_i64().unwrap());

    // a hand edit on Anna's lower third survives when only Ben's row changes
    hand_edit(&mut s, c[1], "Historian", "Történész");
    std::fs::write(&sheet, csv.replace("Archivist", "Curator")).unwrap();
    let r = s.execute("graphics.credits.refresh", json!({"clip": c[1].0})).unwrap();
    assert_eq!((r["keptEdits"].as_u64(), r["lostEdits"].as_u64()), (Some(1), Some(0)), "{r}");
    let pages = group_pages(&s, r["clips"][0]["clip"].as_u64().unwrap());
    assert_eq!(pages.len(), 4);
    assert_eq!(texts(&s, pages[1].id), vec!["Anna Kovács", "Történész"]);
    assert_eq!(texts(&s, pages[2].id), vec!["Ben Ode", "Curator"]);
}

// ----- F10-C20c: the light, blur, camera, mask and typographic transitions from a page style -----

#[test]
fn a_page_styles_transition_takes_its_parameters_onto_the_timeline() {
    let mut s = demo("credits-c20c");
    let dir = tmp_dir("credits-c20c");
    let styling = r##"{"pageStyles":[
        {"name":"Typed","behaviour":"card","transition":"szöveges feltárás","transitionFrames":12,
         "background":{"kind":"color","color":"#202040"}},
        {"name":"Hole","behaviour":"card","transition":"maszkos feltárás","transitionFrames":12,"transitionParams":{"start":30}},
        {"name":"Flash","behaviour":"card","transition":"villanás","transitionFrames":12,"background":{"kind":"color","color":"#000000"}}
    ]}"##;
    std::fs::write(dir.join("c20c.csv"), "Body,Page Style\nFIRST,Typed\nCAST,Hole\nCREW,Flash\nEND,Flash\n").unwrap();
    let v = s.execute("graphics.credits.import", json!({"path": dir.join("c20c.csv"), "styling": styling})).unwrap();
    assert_eq!(v["warnings"].as_array().unwrap().len(), 0, "{v}");
    let pages = clips(&v);
    let bgs: Vec<Option<ClipId>> = v["clips"].as_array().unwrap().iter().map(|c| c["background"].as_u64().map(ClipId)).collect();
    let on = |c: ClipId| {
        let q = s.active_sequence().unwrap();
        q.video_tracks.iter().flat_map(|t| t.transitions.iter()).find(|x| x.from == Some(c)).map(|x| x.effect.clone())
    };
    // Text Reveal types the next page's first line; its background gets the same
    let t = on(pages[0]).unwrap();
    assert_eq!(t.effect, "text_reveal");
    assert_eq!(t.params["text"].value, ParamValue::Text("CAST".into()));
    let b = on(bgs[0].unwrap());
    assert_eq!(b.map(|b| b.effect), None, "the next page has no background to go into");
    // Mask Reveal starts from 30 % of its shape
    let t = on(pages[1]).unwrap();
    assert_eq!(t.effect, "mask_reveal");
    assert_eq!(t.params["start"].value, ParamValue::Float(30.0));
    // a Hungarian name for a light transition, between the pages and between their backgrounds
    assert_eq!(on(pages[2]).unwrap().effect, "flash");
    assert_eq!(on(bgs[2].unwrap()).unwrap().effect, "flash");
    for c in v["clips"].as_array().unwrap().iter().take(3) {
        assert_eq!(c["transition"], json!(true));
    }
    // the preview names the parameters too
    let p = s.execute("graphics.credits.preview", json!({"path": dir.join("c20c.csv"), "styling": styling})).unwrap();
    let tr = &p["pages"][0]["transition"];
    assert_eq!(tr["effect"], json!("text_reveal"), "{p}");
    assert_eq!(tr["params"]["text"], json!("CAST"), "{tr}");
}

// ----- every built-in genre template with names in many scripts (CFA4-TITLE-CREDITS-001 1.1 §18, C25d) -----

/// Latin with ő/ű, Cyrillic, Greek, Japanese, Korean, Chinese, Georgian and Telugu names in every
/// built-in genre template: each page lays out and renders; a script the installed fonts lack is
/// reported as `missing-glyphs` (logged here: it depends on the machine's fonts), never a crash.
#[test]
fn genre_templates_render_names_in_many_scripts() {
    const NAMES: &[&str] = &["Hegedűs Őrsi Ünige", "Алексей Смирнов", "Γιώργος Παπαδόπουλος", "山田 太郎", "김민준", "王小明", "ნინო ბერიძე", "వెంకట రావు"];
    let mut csv = String::from("Head,Body\n");
    for (i, name) in NAMES.iter().enumerate() {
        csv.push_str(if i == 0 { "Cast" } else { "" });
        csv.push(',');
        csv.push_str(name);
        csv.push('\n');
    }
    let mut s = demo("credits-genre-scripts");
    let templates = cfa4_credits::genre::builtin_genre_templates();
    assert!(templates.len() >= 20, "{}", templates.len());
    for t in &templates {
        let v = s.execute("graphics.credits.preview", json!({"csv": csv, "template": t.id})).unwrap_or_else(|e| panic!("{}: {e}", t.id));
        let pages = v["pages"].as_array().map_or(0, Vec::len);
        assert!(pages >= 1, "{}: {v}", t.id);
        for issue in v["issues"].as_array().into_iter().flatten() {
            if issue["code"] == "missing-glyphs" {
                eprintln!("{}: {}", t.id, issue["message"]);
            }
        }
        for page in 0..pages {
            let thumb = s
                .execute("graphics.credits.thumbnail", json!({"csv": csv, "template": t.id, "page": page, "width": 160}))
                .unwrap_or_else(|e| panic!("{} page {page}: {e}", t.id));
            let png = cfa4_project::gtemplate::base64_decode(thumb["pngBase64"].as_str().unwrap()).unwrap();
            assert!(image::load_from_memory(&png).is_ok(), "{} page {page}", t.id);
        }
    }
}

#[test]
fn a_credits_file_keeps_hand_edits_into_a_new_project() {
    let mut s = demo("credits-doc-edits");
    let dir = tmp_dir("credits-doc-edits");
    let sheet = dir.join("credits.csv");
    std::fs::write(&sheet, SHEET).unwrap();
    let v = s.execute("graphics.credits.import", json!({"path": sheet})).unwrap();
    let roll = ClipId(v["clips"][1]["clip"].as_u64().unwrap());
    // without hand edits the file stays version 1, which every CFA4 reads
    let plain = dir.join("plain.cfa4credits");
    let r = s.execute("graphics.credits.save", json!({"to": plain, "clip": roll.0})).unwrap();
    assert_eq!(r["edits"].as_u64(), Some(0), "{r}");
    let d: Value = serde_json::from_slice(&std::fs::read(&plain).unwrap()).unwrap();
    assert_eq!((d["version"].as_u64(), d.get("edits")), (Some(1), None), "{d}");

    hand_edit(&mut s, roll, "Cast", "Szereplők");
    let file = dir.join("edited.cfa4credits");
    let r = s.execute("graphics.credits.save", json!({"to": file, "clip": roll.0})).unwrap();
    assert_eq!(r["edits"].as_u64(), Some(1), "{r}");
    let d: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    assert_eq!(d["version"].as_u64(), Some(2), "{d}");
    assert_eq!(d["edits"].as_array().unwrap().len(), 1);
    assert_ne!(d["edits"][0]["base"].as_u64(), Some(0), "the layer it was made on is known");

    // a new project: the hand edit is back, and the pages see it as one
    std::fs::remove_file(&sheet).unwrap();
    let mut n = demo("credits-doc-edits-new");
    let v = n.execute("graphics.credits.import", json!({"path": file})).unwrap();
    assert_eq!((v["keptEdits"].as_u64(), v["lostEdits"].as_u64()), (Some(1), Some(0)), "{v}");
    let roll = ClipId(v["clips"][1]["clip"].as_u64().unwrap());
    let t = texts(&n, roll);
    assert!(t.contains(&"Szereplők".to_string()) && !t.contains(&"Cast".to_string()), "{t:?}");
    assert!(!item(&n, roll).graphic.unwrap().credits.unwrap().doc.contains("\"edits\""), "the pages keep it on the timeline only");
    let again = n.execute("graphics.credits.save", json!({"to": dir.join("again.cfa4credits"), "clip": roll.0})).unwrap();
    assert_eq!(again["edits"].as_u64(), Some(1), "saved again, the edit goes with it: {again}");
}

#[test]
fn hostile_hand_edits_in_a_credits_file_are_left_out_or_refused() {
    let mut s = demo("credits-doc-hostile");
    let dir = tmp_dir("credits-doc-hostile");
    let sheet = dir.join("credits.csv");
    std::fs::write(&sheet, SHEET).unwrap();
    let v = s.execute("graphics.credits.import", json!({"path": sheet})).unwrap();
    let roll = ClipId(v["clips"][1]["clip"].as_u64().unwrap());
    hand_edit(&mut s, roll, "Cast", "Szereplők");
    let file = dir.join("edited.cfa4credits");
    s.execute("graphics.credits.save", json!({"to": file, "clip": roll.0})).unwrap();
    let mut d: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    let edit = d["edits"][0].clone();
    // an unknown key, a layer of another kind, the same key twice
    let mut unknown = edit.clone();
    unknown["key"] = json!("no such key");
    let mut other = edit.clone();
    other["layer"]["effect"] = json!("graphic_shape");
    d["edits"] = json!([edit.clone(), edit, unknown, other]);
    let bad = dir.join("bad.cfa4credits");
    write_doc(&bad, &d);
    let mut n = demo("credits-doc-hostile-new");
    let v = n.execute("graphics.credits.import", json!({"path": bad})).unwrap();
    assert_eq!((v["keptEdits"].as_u64(), v["lostEdits"].as_u64()), (Some(1), Some(3)), "{v}");

    // damaged edits, or too many: an error, nothing placed
    d["edits"] = json!([{"key": 7}]);
    write_doc(&bad, &d);
    assert!(n.execute("graphics.credits.import", json!({"path": bad})).is_err());
    let one = first_edit(&file);
    d["edits"] = Value::Array(vec![one; cfa4_credits::doc::MAX_EDITS + 1]);
    write_doc(&bad, &d);
    assert!(n.execute("graphics.credits.import", json!({"path": bad})).is_err());
}

/// Write a document as CFA4 does: its format first (a reader looks for it at the start).
fn write_doc(path: &std::path::Path, d: &Value) {
    let mut rest = d.clone();
    rest.as_object_mut().unwrap().remove("format");
    let text = serde_json::to_string(&rest).unwrap().replacen('{', "{\"format\":\"cfa4.credits\",", 1);
    std::fs::write(path, text).unwrap();
}

fn first_edit(file: &std::path::Path) -> Value {
    let d: Value = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
    d["edits"][0].clone()
}

#[test]
fn select_takes_the_whole_credits_which_move_and_delete_as_one() {
    let mut s = demo("credits-select");
    let dir = tmp_dir("credits-select");
    image::RgbaImage::from_pixel(64, 32, image::Rgba([40, 90, 200, 255])).save(dir.join("sky.png")).unwrap();
    image::RgbaImage::from_pixel(64, 32, image::Rgba([200, 90, 40, 255])).save(dir.join("logo.png")).unwrap();
    let sheet = dir.join("look.csv");
    std::fs::write(&sheet, "Body,Page Style\nFIRST,Night\nSECOND,Night\n{{Pic logo.png}},Sky\n").unwrap();
    let v = s.execute("graphics.credits.import", json!({"path": sheet, "styling": LOOK})).unwrap();
    let pages = clips(&v);
    let mut all: Vec<ClipId> = pages.clone();
    for c in v["clips"].as_array().unwrap() {
        for k in ["pictures", "backgroundClips"] {
            all.extend(c[k].as_array().unwrap().iter().map(|x| ClipId(x.as_u64().unwrap())));
        }
    }
    assert_eq!(all.len(), 7, "three pages, three backgrounds and a picture: {v}");
    // a second import is credits of its own
    s.execute("playhead.set", json!({"seconds": 1200})).unwrap();
    let other = clips(&s.execute("graphics.credits.import", json!({"csv": SHEET})).unwrap());

    // from any page, given or selected; no undo step
    let undo = s.history.undo.len();
    let sorted = |v: &[ClipId]| {
        let mut v = v.to_vec();
        v.sort_by_key(|c| c.0);
        v
    };
    s.execute("timeline.select", json!({"clips": [pages[1].0]})).unwrap();
    let r = s.execute("graphics.credits.select", json!({})).unwrap();
    assert_eq!((r["clip"].as_u64(), r["pages"].as_u64(), r["group"].as_u64()), (Some(pages[0].0), Some(3), v["group"].as_u64()));
    assert_eq!(sorted(&s.state.selection), sorted(&all));
    s.execute("timeline.select", json!({"clips": []})).unwrap();
    s.execute("graphics.credits.select", json!({"clip": pages[2].0})).unwrap();
    assert_eq!(sorted(&s.state.selection), sorted(&all));
    assert!(!s.state.selection.contains(&other[0]));
    assert_eq!(s.history.undo.len(), undo);

    // one move takes everything, one undo brings it back
    let starts = |s: &Session| all.iter().map(|c| item(s, *c).start).collect::<Vec<_>>();
    let before = starts(&s);
    let by = s.sequence_rate().snap(Tick::from_seconds_f64(100.0));
    let moves: Vec<Value> = s
        .state
        .selection
        .iter()
        .map(|c| json!({"clip": c.0, "track": s.active_sequence().unwrap().video_tracks[track_of(&s, *c)].id.0, "time": (item(&s, *c).start + by).0}))
        .collect();
    s.execute("timeline.move", json!({"moves": moves})).unwrap();
    assert_eq!(starts(&s), before.iter().map(|t| *t + by).collect::<Vec<_>>());
    assert_eq!(s.history.undo.len(), undo + 1);
    s.execute("edit.undo", json!({})).unwrap();
    assert_eq!(starts(&s), before);

    // a copy is credits of its own, whole again
    s.execute("graphics.credits.select", json!({"clip": pages[0].0})).unwrap();
    s.execute("edit.copy", json!({})).unwrap();
    s.execute("playhead.set", json!({"seconds": 1800})).unwrap();
    s.execute("edit.paste", json!({})).unwrap();
    let pasted = s.state.selection.clone();
    assert_eq!(pasted.len(), all.len());
    let page = *pasted.iter().find(|c| item(&s, **c).graphic.is_some_and(|g| g.credits.is_some())).unwrap();
    s.execute("graphics.credits.select", json!({"clip": page.0})).unwrap();
    assert_eq!(sorted(&s.state.selection), sorted(&pasted));

    // deleting the selection leaves nothing of the first credits; a missing picture is no error
    s.execute("edit.clear", json!({"clips": [all[6].0]})).unwrap();
    s.execute("graphics.credits.select", json!({"clip": pages[0].0})).unwrap();
    assert_eq!(s.state.selection.len(), all.len() - 1);
    s.execute("edit.clear", json!({})).unwrap();
    assert!(all.iter().all(|c| s.active_sequence().unwrap().find_item(*c).is_none()));
    assert!(s.active_sequence().unwrap().find_item(other[0]).is_some());

    // no page of credits: an error, nothing selected
    s.execute("timeline.select", json!({"clips": []})).unwrap();
    assert!(!s.is_enabled("graphics.credits.select"));
    assert!(s.execute("graphics.credits.select", json!({})).is_err());
    assert!(s.execute("graphics.credits.select", json!({"clip": pages[0].0})).is_err());
    assert!(s.execute("graphics.credits.select", json!({"clip": u64::MAX})).is_err());
}

#[test]
fn placed_credits_are_previewed_from_their_clip() {
    let mut s = demo("credits-preview-placed");
    let v = s.execute("graphics.credits.import", json!({"csv": SHEET})).unwrap();
    let c = clips(&v);
    let sheet = s.execute("graphics.credits.preview", json!({"csv": SHEET})).unwrap();
    let placed = s.execute("graphics.credits.preview", json!({"clip": c[1].0})).unwrap();
    assert_eq!(placed["pages"], sheet["pages"]);
    let t = s.execute("graphics.credits.thumbnail", json!({"clip": c[0].0, "page": 1, "width": 64})).unwrap();
    assert_eq!((t["page"].as_u64(), t["pages"].as_u64()), (Some(1), Some(2)));
    // the sequence names the credits' pages
    let q = s.execute("sequence.inspect", json!({})).unwrap();
    let marked: Vec<u64> = q["video"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|t| t["items"].as_array().unwrap())
        .filter(|i| i["credits"] == v["group"])
        .map(|i| i["clip"].as_u64().unwrap())
        .collect();
    assert_eq!(marked, vec![c[0].0, c[1].0]);
    assert!(s.execute("graphics.credits.preview", json!({"clip": u64::MAX})).is_err());
    assert!(s.execute("graphics.credits.preview", json!({})).is_err());
}

#[test]
fn edited_text_writes_back_to_the_table_and_the_csv() {
    let mut s = demo("credits-writeback");
    let dir = tmp_dir("credits-writeback");
    let sheet = dir.join("credits.csv");
    std::fs::write(&sheet, SHEET).unwrap();
    let v = s.execute("graphics.credits.import", json!({"path": sheet})).unwrap();
    let roll = ClipId(v["clips"][1]["clip"].as_u64().unwrap());
    hand_edit(&mut s, roll, "Cast", "Szereplők");
    // a line added: it cannot be one cell, so it stays on the page only
    hand_edit(&mut s, roll, "Ann Smith\nBob Jones", "Ann Smith\nBob Jones\nCyd Park");

    // first only what would change
    let undo = s.history.undo.len();
    let w = s.execute("graphics.credits.writeBack", json!({"clip": roll.0})).unwrap();
    assert_eq!(w["changes"].as_array().unwrap().len(), 1, "{w}");
    assert_eq!(w["changes"][0]["after"][0][0], "Szereplők");
    assert_eq!((w["written"].as_array().unwrap().len(), w["unresolved"].as_array().unwrap().len()), (1, 1), "{w}");
    assert_eq!(s.history.undo.len(), undo, "a preview changes nothing");
    assert_eq!(std::fs::read_to_string(&sheet).unwrap(), SHEET);

    // accepted, into the CSV too: one undo step, the page keeps the text, the other edit stays
    let r = s.execute("graphics.credits.writeBack", json!({"clip": roll.0, "accept": "all", "toSource": true})).unwrap();
    assert_eq!((r["accepted"].as_u64(), r["file"].as_str()), (Some(1), sheet.to_str()), "{r}");
    assert_eq!(s.history.undo.len(), undo + 1);
    let csv = std::fs::read_to_string(&sheet).unwrap();
    assert!(csv.contains("Szereplők,Ann Smith") && !csv.contains("Cast,"), "{csv}");
    let pages = group_pages(&s, r["group"].as_u64().unwrap());
    let t = texts(&s, pages[1].id);
    assert!(t.contains(&"Szereplők".to_string()) && t.contains(&"Ann Smith\nBob Jones\nCyd Park".to_string()), "{t:?}");
    // the refresh finds nothing to change, and only the edit that could not be written is left
    let d = s.execute("graphics.credits.diff", json!({"clip": pages[1].id.0})).unwrap();
    assert_eq!(d["changes"].as_array().unwrap().len(), 0, "{d}");
    assert_eq!(d["manual"].as_array().unwrap().len(), 1, "{d}");

    // the spreadsheet changed meanwhile: it is not written over
    hand_edit(&mut s, pages[1].id, "Szereplők", "Cast");
    std::fs::write(&sheet, csv.replace("Jordan Lee", "Jordan Lee-Park")).unwrap();
    assert!(s.execute("graphics.credits.writeBack", json!({"clip": pages[1].id.0, "accept": "all", "toSource": true})).is_err());
    assert!(std::fs::read_to_string(&sheet).unwrap().contains("Jordan Lee-Park,"));
}

#[test]
fn a_spreadsheet_that_is_not_csv_gets_a_new_csv_beside_it() {
    let mut s = demo("credits-writeback-tsv");
    let dir = tmp_dir("credits-writeback-tsv");
    let sheet = dir.join("credits.tsv");
    let tsv = SHEET.replace(',', "\t");
    std::fs::write(&sheet, &tsv).unwrap();
    let v = s.execute("graphics.credits.import", json!({"path": sheet})).unwrap();
    let roll = ClipId(v["clips"][1]["clip"].as_u64().unwrap());
    hand_edit(&mut s, roll, "Cast", "Szereplők");
    let r = s.execute("graphics.credits.writeBack", json!({"clip": roll.0, "accept": [0], "toSource": true})).unwrap();
    let file = dir.join("credits-cfa4.csv");
    assert_eq!(r["file"].as_str(), file.to_str(), "{r}");
    assert_eq!(std::fs::read_to_string(&sheet).unwrap(), tsv, "the original is not written over");
    assert!(std::fs::read_to_string(&file).unwrap().contains("Szereplők,Ann Smith"));
    // the credits now refresh from the new CSV, which has nothing new
    let pages = group_pages(&s, r["group"].as_u64().unwrap());
    let d = s.execute("graphics.credits.diff", json!({"clip": pages[1].id.0})).unwrap();
    assert_eq!((d["changes"].as_array().unwrap().len(), d["source"].as_str()), (0, file.to_str()), "{d}");
    // the table only (no file): the document changes, the CSV stays as it is
    hand_edit(&mut s, pages[1].id, "Szereplők", "Cast");
    let r = s.execute("graphics.credits.writeBack", json!({"clip": pages[1].id.0, "accept": "all"})).unwrap();
    assert_eq!((r["accepted"].as_u64(), r["file"].is_null()), (Some(1), true), "{r}");
    assert!(std::fs::read_to_string(&file).unwrap().contains("Szereplők,"));
    assert!(s.execute("graphics.credits.writeBack", json!({"clip": pages[1].id.0, "accept": 7})).is_err());
}

#[test]
fn placed_credits_saved_elsewhere_keep_their_pictures() {
    // F10-C23c: Edit in CFA4 Credits saves placed credits where the user says; the pictures
    // next to the spreadsheet must still be found when the file comes back
    let mut s = demo("credits-elsewhere");
    let dir = tmp_dir("credits-elsewhere");
    let (sheets, out) = (dir.join("sheets"), dir.join("out"));
    std::fs::create_dir_all(&sheets).unwrap();
    std::fs::create_dir_all(&out).unwrap();
    image::RgbaImage::from_pixel(40, 20, image::Rgba([1, 2, 3, 255])).save(sheets.join("logo.png")).unwrap();
    let sheet = sheets.join("credits.csv");
    std::fs::write(&sheet, "Body\n{{Pic logo.png}}\nAnna\n").unwrap();
    let v = s.execute("graphics.credits.import", json!({"path": sheet})).unwrap();
    assert_eq!(v["clips"][0]["pictures"].as_array().unwrap().len(), 1, "{v}");
    let file = out.join("film.cfa4credits");
    s.execute("graphics.credits.save", json!({"to": file, "clip": v["clips"][0]["clip"]})).unwrap();
    let mut n = demo("credits-elsewhere-new");
    let w = n.execute("graphics.credits.import", json!({"path": file})).unwrap();
    assert_eq!(w["clips"][0]["pictures"].as_array().unwrap().len(), 1, "the picture is found: {w}");
    let d: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    let pinned = std::fs::canonicalize(d["pictureDir"].as_str().unwrap()).unwrap();
    assert_eq!(pinned, std::fs::canonicalize(&sheets).unwrap());
}
