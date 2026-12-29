use serde_json::{Value, json};

use crate::Session;
use crate::media_test_util::tmp_dir;
use crate::sequence_profiles::{SequenceProfile, builtin_profiles, description_key, display_aspect_for, file_stem, free_file, pixel_aspect_for};

fn session(name: &str) -> (Session, std::path::PathBuf) {
    let dir = tmp_dir(name);
    let s = Session { prefs_path: Some(dir.join("preferences.json")), ..Session::default() };
    (s, dir.join("sequence-profiles"))
}

fn profile(description: &str) -> Value {
    json!({"description": description, "width": 1440, "height": 1080, "displayAspect": [16, 9], "pixelAspect": [4, 3], "fps": [25, 1]})
}

fn descriptions(s: &mut Session) -> Vec<String> {
    let v = s.execute("sequenceProfiles.list", json!({})).unwrap();
    v["profiles"].as_array().unwrap().iter().map(|p| p["description"].as_str().unwrap().to_string()).collect()
}

fn user(s: &mut Session) -> Vec<(String, String)> {
    let v = s.execute("sequenceProfiles.list", json!({})).unwrap();
    v["profiles"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["builtin"] == json!(false))
        .map(|p| {
            let file = std::path::Path::new(p["file"].as_str().unwrap()).file_name().unwrap().to_string_lossy().into_owned();
            (p["description"].as_str().unwrap().to_string(), file)
        })
        .collect()
}

/// Either aspect follows from the other: 1440 x 1080 with 4:3 pixels shows 16:9, and a 720 x 576
/// frame shown 16:9 has 64:45 pixels. Sizes that overflow give `None`, never a wrapped ratio.
#[test]
fn aspects_follow_each_other() {
    assert_eq!(display_aspect_for(1920, 1080, (1, 1)), Some((16, 9)));
    assert_eq!(display_aspect_for(1440, 1080, (4, 3)), Some((16, 9)));
    assert_eq!(pixel_aspect_for(720, 576, (16, 9)), Some((64, 45)));
    assert_eq!(pixel_aspect_for(720, 480, (4, 3)), Some((8, 9)));
    assert_eq!(pixel_aspect_for(1920, 1080, (16, 9)), Some((1, 1)));
    assert_eq!(display_aspect_for(0, 1080, (1, 1)), None);
    assert_eq!(pixel_aspect_for(1920, 1080, (0, 9)), None);
    // u32::MAX x u32::MAX fits u64; the ratio of two primes near u32::MAX does not fit u32 once multiplied
    assert_eq!(display_aspect_for(u32::MAX, u32::MAX, (u32::MAX, u32::MAX)), Some((1, 1)));
    assert_eq!(display_aspect_for(4_294_967_291, 4_294_967_279, (4_294_967_291, 1)), None);
}

/// File names come from the description: ASCII letters and digits, other runs as `_`, capped.
#[test]
fn file_stems_are_safe() {
    assert_eq!(file_stem("HD 1080p 25 fps"), "hd_1080p_25_fps");
    assert_eq!(file_stem("  ../../etc/passwd "), "etc_passwd");
    assert_eq!(file_stem("360° 4K"), "360_4k");
    assert_eq!(file_stem("ÁÉŐ"), "profile");
    assert_eq!(file_stem(""), "profile");
    assert!(file_stem(&"a".repeat(500)).len() <= 64);
    assert_eq!(description_key("  HD   1080p "), "hd 1080p");
    let dir = tmp_dir("profile-stems");
    assert_eq!(free_file(&dir, "My Format", None).unwrap(), dir.join("my_format.json"));
    std::fs::write(dir.join("my_format.json"), b"{}").unwrap();
    assert_eq!(free_file(&dir, "My Format", None).unwrap(), dir.join("my_format_2.json"));
    assert_eq!(free_file(&dir, "My Format", Some(&dir.join("my_format.json"))).unwrap(), dir.join("my_format.json"));
}

/// The built-in profiles are valid, already tidy and have distinct descriptions.
#[test]
fn builtin_profiles_are_valid_and_distinct() {
    let b = builtin_profiles();
    for p in &b {
        assert_eq!(&p.validated().unwrap(), p, "{}", p.description);
    }
    let mut keys: Vec<String> = b.iter().map(|p| description_key(&p.description)).collect();
    keys.sort();
    keys.dedup();
    assert_eq!(keys.len(), b.len());
}

/// Hostile profiles are refused with a message: empty or overlong descriptions, control
/// characters, zero or huge sizes, stretched or zero pixel aspects, a display aspect that does
/// not match, zero or absurd frame rates. Every truncation of a good file is refused cleanly.
#[test]
fn bad_profiles_are_refused() {
    let good: SequenceProfile = serde_json::from_value(profile("Anamorphic HDV")).unwrap();
    assert_eq!(good.validated().unwrap(), good);
    let tidy = SequenceProfile { description: "  Wide   one ".into(), fps: (50, 2), pixel_aspect: (8, 6), ..good.clone() }.validated().unwrap();
    assert_eq!((tidy.description.as_str(), tidy.fps, tidy.pixel_aspect), ("Wide one", (25, 1), (4, 3)));
    for (why, p) in [
        ("empty", SequenceProfile { description: "   ".into(), ..good.clone() }),
        ("long", SequenceProfile { description: "x".repeat(129), ..good.clone() }),
        ("control", SequenceProfile { description: "a\u{7}b".into(), ..good.clone() }),
        ("zero width", SequenceProfile { width: 0, display_aspect: (0, 1), ..good.clone() }),
        ("huge", SequenceProfile { width: 40_000, ..good.clone() }),
        ("zero par", SequenceProfile { pixel_aspect: (0, 1), ..good.clone() }),
        ("stretched par", SequenceProfile { pixel_aspect: (9, 1), ..good.clone() }),
        ("dar mismatch", SequenceProfile { display_aspect: (4, 3), ..good.clone() }),
        ("zero dar", SequenceProfile { display_aspect: (0, 0), ..good.clone() }),
        ("zero fps", SequenceProfile { fps: (0, 1), ..good.clone() }),
        ("zero fps den", SequenceProfile { fps: (25, 0), ..good.clone() }),
        ("fast", SequenceProfile { fps: (1001, 1), ..good.clone() }),
        ("slow", SequenceProfile { fps: (1, u32::MAX), ..good.clone() }),
    ] {
        assert!(p.validated().is_err(), "{why} should be refused");
    }
    let bytes = serde_json::to_vec(&json!({"format": "cfa4.sequence-profile", "version": 1, "description": "A", "width": 1920, "height": 1080, "displayAspect": [16, 9], "pixelAspect": [1, 1], "fps": [25, 1]})).unwrap();
    assert!(SequenceProfile::parse(&bytes).is_ok());
    for n in 0..bytes.len() {
        assert!(SequenceProfile::parse(&bytes[..n]).is_err());
    }
    let wrong_format = serde_json::to_vec(&json!({"format": "other", "version": 1, "description": "A"})).unwrap();
    assert!(SequenceProfile::parse(&wrong_format).is_err());
    let future = String::from_utf8(bytes.clone()).unwrap().replace("\"version\":1", "\"version\":99");
    assert!(SequenceProfile::parse(future.as_bytes()).is_err());
    assert!(SequenceProfile::parse(&[0xff, 0xfe]).is_err());
}

/// Save writes `<data dir>/sequence-profiles/<stem>.json`; descriptions are unique against
/// built-in and user profiles; a clashing file name is numbered; editing renames the file;
/// editing a built-in profile makes a user copy; delete removes user profiles only.
#[test]
fn save_edit_duplicate_and_delete() {
    let (mut s, dir) = session("sequence-profiles");
    let builtins = descriptions(&mut s).len();
    assert_eq!(builtins, builtin_profiles().len());

    let r = s.execute("sequenceProfiles.save", json!({"profile": profile("My HDV")})).unwrap();
    assert_eq!(r["profile"]["description"], "My HDV");
    assert!(dir.join("my_hdv.json").is_file());
    // the same description (any case or spacing) is taken; so is a built-in one
    for taken in [" my  hdv ", "HD 1080p 25 FPS"] {
        let e = s.execute("sequenceProfiles.save", json!({"profile": profile(taken)})).unwrap_err().to_string();
        assert!(e.contains("already called"), "{e}");
    }
    // another description with the same file stem gets a numbered file
    s.execute("sequenceProfiles.save", json!({"profile": profile("My-HDV")})).unwrap();
    assert_eq!(user(&mut s), [("My HDV".to_string(), "my_hdv.json".to_string()), ("My-HDV".into(), "my_hdv_2.json".into())]);

    // edit: same description keeps the file, a new one renames it
    let mut changed = profile("My HDV");
    changed["fps"] = json!([50, 1]);
    s.execute("sequenceProfiles.save", json!({"profile": changed, "original": "my hdv"})).unwrap();
    assert_eq!(SequenceProfile::read(&dir.join("my_hdv.json")).unwrap().fps, (50, 1));
    s.execute("sequenceProfiles.save", json!({"profile": profile("Studio HDV"), "original": "My HDV"})).unwrap();
    assert!(!dir.join("my_hdv.json").exists());
    assert!(dir.join("studio_hdv.json").is_file());
    // renaming onto another profile's description is refused and changes nothing
    assert!(s.execute("sequenceProfiles.save", json!({"profile": profile("My-HDV"), "original": "Studio HDV"})).is_err());
    assert!(dir.join("studio_hdv.json").is_file());
    // editing a built-in profile keeps it and saves a user profile
    let mut hd = profile("HD 1080p 25 fps (mine)");
    hd["width"] = json!(1920);
    hd["pixelAspect"] = json!([1, 1]);
    s.execute("sequenceProfiles.save", json!({"profile": hd, "original": "HD 1080p 25 fps"})).unwrap();
    assert!(descriptions(&mut s).contains(&"HD 1080p 25 fps".to_string()));
    assert!(s.execute("sequenceProfiles.save", json!({"profile": profile("X"), "original": "nobody"})).is_err());

    // duplicate: "<description> copy", then "copy 2"; built-in ones too
    let r = s.execute("sequenceProfiles.duplicate", json!({"description": "Studio HDV"})).unwrap();
    assert_eq!(r["profile"]["description"], "Studio HDV copy");
    let r = s.execute("sequenceProfiles.duplicate", json!({"description": "Studio HDV"})).unwrap();
    assert_eq!(r["profile"]["description"], "Studio HDV copy 2");
    let r = s.execute("sequenceProfiles.duplicate", json!({"description": "UHD 2160p 24 fps"})).unwrap();
    assert_eq!(r["profile"]["builtin"], false);
    assert!(s.execute("sequenceProfiles.duplicate", json!({"description": "nobody"})).is_err());

    // delete: user profiles only
    s.execute("sequenceProfiles.delete", json!({"description": "studio hdv copy"})).unwrap();
    assert!(!descriptions(&mut s).contains(&"Studio HDV copy".to_string()));
    let e = s.execute("sequenceProfiles.delete", json!({"description": "HD 1080p 25 fps"})).unwrap_err().to_string();
    assert!(e.contains("can't be deleted"), "{e}");
    assert!(s.execute("sequenceProfiles.delete", json!({})).is_err());
    assert!(s.execute("sequenceProfiles.save", json!({"profile": "nonsense"})).is_err());
    assert!(s.execute("sequenceProfiles.save", json!({"profile": profile("Y"), "original": 5})).is_err());
}

/// Damaged files and files whose description is already taken are left out of the list; a
/// session without a data directory lists the built-in profiles and refuses to save.
#[test]
fn listing_skips_bad_and_duplicate_files() {
    let (mut s, dir) = session("sequence-profiles-bad");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("broken.json"), b"{\"format\":").unwrap();
    std::fs::write(dir.join("big.json"), vec![b' '; 70 * 1024]).unwrap();
    let mut dup = serde_json::from_value::<Value>(profile("HD 1080p 25 fps")).unwrap();
    dup["format"] = json!("cfa4.sequence-profile");
    dup["version"] = json!(1);
    dup["width"] = json!(1920);
    dup["pixelAspect"] = json!([1, 1]);
    std::fs::write(dir.join("dup.json"), serde_json::to_vec(&dup).unwrap()).unwrap();
    assert_eq!(descriptions(&mut s).len(), builtin_profiles().len());
    assert!(user(&mut s).is_empty());

    let mut bare = Session::default();
    assert_eq!(descriptions(&mut bare).len(), builtin_profiles().len());
    assert!(bare.execute("sequenceProfiles.save", json!({"profile": profile("Z")})).is_err());
}

/// Apply sets the active sequence's frame size, rate and pixel aspect in one undo step, and says
/// which parts CFA4 sequences can't take yet (interlaced scan, 360°).
#[test]
fn apply_sets_the_sequence() {
    let (mut s, _dir) = session("sequence-profiles-apply");
    assert!(s.execute("sequenceProfiles.apply", json!({"description": "HD 720p 50 fps"})).is_err(), "no sequence yet");
    s.execute("file.newSequence", json!({})).unwrap();
    s.execute("sequenceProfiles.save", json!({"profile": profile("My HDV")})).unwrap();
    let r = s.execute("sequenceProfiles.apply", json!({"description": "my hdv"})).unwrap();
    assert_eq!(r["notApplied"], json!([]));
    let q = &s.active_sequence().unwrap().settings;
    assert_eq!((q.width, q.height, q.par, q.frame_rate.num, q.frame_rate.den), (1440, 1080, (4, 3), 25, 1));
    assert_eq!(q.preset, "My HDV");
    let r = s.execute("sequenceProfiles.apply", json!({"description": "SD PAL 16:9 interlaced 25 fps"})).unwrap();
    assert_eq!(r["notApplied"], json!(["interlaced"]));
    assert_eq!(s.active_sequence().unwrap().settings.par, (64, 45));
    s.execute("edit.undo", json!({})).unwrap();
    assert_eq!(s.active_sequence().unwrap().settings.width, 1440);
    assert!(s.execute("sequenceProfiles.apply", json!({"description": "nobody"})).is_err());
    assert!(s.execute("sequenceProfiles.apply", json!({})).is_err());
}

/// The profile commands all need a parameter, so none is offered in Keyboard Shortcuts (whose
/// labels the interface would have to translate).
#[test]
fn profile_commands_are_not_bindable() {
    let s = Session::default();
    let ids: Vec<String> = s.shortcuts.commands().iter().map(|c| c.id.clone()).filter(|id| id.starts_with("sequenceProfiles.")).collect();
    assert!(ids.is_empty(), "{ids:?}");
}

/// The valid file the hostile ones below are made from.
fn valid_file() -> Value {
    json!({"format": "cfa4.sequence-profile", "version": 1, "description": "A", "width": 1920, "height": 1080, "displayAspect": [16, 9], "pixelAspect": [1, 1], "fps": [25, 1]})
}

/// Hostile profile files (CFA4-SEQUENCE-PROFILES-001, P1): every shape of wrong content is refused
/// with an error, never a panic, and a profile that fails to read never reaches the list.
#[test]
fn hostile_profile_files_are_refused() {
    let with = |key: &str, value: Value| {
        let mut f = valid_file();
        f[key] = value;
        serde_json::to_vec(&f).unwrap()
    };
    let without = |key: &str| {
        let mut f = valid_file();
        f.as_object_mut().unwrap().remove(key);
        serde_json::to_vec(&f).unwrap()
    };
    assert!(SequenceProfile::parse(&serde_json::to_vec(&valid_file()).unwrap()).is_ok());
    // unknown extra fields are ignored (a later version may add some), the rest is checked
    assert!(SequenceProfile::parse(&with("comment", json!("hi"))).is_ok());
    let nested = format!("{}1{}", "[".repeat(5000), "]".repeat(5000));
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("empty file", Vec::new()),
        ("not json", b"width=1920".to_vec()),
        ("json null", b"null".to_vec()),
        ("json array", b"[1,2,3]".to_vec()),
        ("json string", b"\"cfa4.sequence-profile\"".to_vec()),
        ("deeply nested", nested.into_bytes()),
        ("version 0", with("version", json!(0))),
        ("version negative", with("version", json!(-1))),
        ("version huge", with("version", json!(u64::MAX))),
        ("version text", with("version", json!("1"))),
        ("version missing", without("version")),
        ("format missing", without("format")),
        ("format number", with("format", json!(1))),
        ("description number", with("description", json!(7))),
        ("description null", with("description", Value::Null)),
        ("description nul", with("description", json!("a\u{0}b"))),
        ("description missing", without("description")),
        ("width string", with("width", json!("1920"))),
        ("width float", with("width", json!(1920.5))),
        ("width negative", with("width", json!(-1920))),
        ("width beyond u32", with("width", json!(u64::MAX))),
        ("width null", with("width", Value::Null)),
        ("height missing", without("height")),
        ("height zero", with("height", json!(0))),
        ("aspect wrong length", with("displayAspect", json!([16]))),
        ("aspect too long", with("displayAspect", json!([16, 9, 1]))),
        ("aspect object", with("displayAspect", json!({"w": 16, "h": 9}))),
        ("par zero", with("pixelAspect", json!([0, 0]))),
        ("par negative", with("pixelAspect", json!([-1, 1]))),
        ("fps zero", with("fps", json!([0, 0]))),
        ("fps float", with("fps", json!([24.5, 1]))),
        ("fps beyond u32", with("fps", json!([u64::MAX, 1]))),
        ("fps scalar", with("fps", json!(25))),
        ("interlaced text", with("interlaced", json!("yes"))),
        ("spherical number", with("spherical", json!(1))),
    ];
    for (why, bytes) in &cases {
        assert!(SequenceProfile::parse(bytes).is_err(), "{why} should be refused");
    }
    // and the same through the folder: none of them is listed, whatever it is called
    let (mut s, dir) = session("sequence-profiles-hostile");
    std::fs::create_dir_all(&dir).unwrap();
    for (i, (_, bytes)) in cases.iter().enumerate() {
        std::fs::write(dir.join(format!("bad{i}.json")), bytes).unwrap();
    }
    std::fs::create_dir_all(dir.join("folder.json")).unwrap();
    std::fs::write(dir.join("notes.txt"), serde_json::to_vec(&valid_file()).unwrap()).unwrap();
    // a file of exactly the size limit is read (and refused as not json), one byte more is not
    std::fs::write(dir.join("limit.json"), vec![b' '; 64 * 1024]).unwrap();
    std::fs::write(dir.join("over.json"), vec![b' '; 64 * 1024 + 1]).unwrap();
    assert!(SequenceProfile::read(&dir.join("limit.json")).is_err());
    assert!(SequenceProfile::read(&dir.join("over.json")).unwrap_err().contains("too large"));
    assert!(SequenceProfile::read(&dir.join("folder.json")).is_err());
    assert!(SequenceProfile::read(&dir.join("missing.json")).is_err());
    assert_eq!(descriptions(&mut s).len(), builtin_profiles().len());
    assert!(user(&mut s).is_empty());
    // a good file next to the bad ones is still listed
    std::fs::write(dir.join("good.json"), serde_json::to_vec(&valid_file()).unwrap()).unwrap();
    assert_eq!(user(&mut s), vec![("A".to_string(), "good.json".to_string())]);
}

/// Hostile command parameters: wrong types and sizes are errors, nothing is written, and the
/// list stays as it was.
#[test]
fn hostile_profile_command_params_are_errors() {
    let (mut s, dir) = session("sequence-profiles-params");
    let before = descriptions(&mut s);
    for p in [
        json!({}),
        json!({"profile": null}),
        json!({"profile": "text"}),
        json!({"profile": []}),
        json!({"profile": {"description": 5}}),
        json!({"profile": {"description": "X", "width": "1", "height": 1, "displayAspect": [1, 1], "pixelAspect": [1, 1], "fps": [25, 1]}}),
        json!({"profile": {"description": "X", "width": u64::MAX, "height": 1, "displayAspect": [1, 1], "pixelAspect": [1, 1], "fps": [25, 1]}}),
        json!({"profile": profile(&"x".repeat(100_000))}),
        json!({"profile": profile("ok"), "original": 5}),
        json!({"profile": profile("ok"), "original": "No such profile"}),
    ] {
        assert!(s.execute("sequenceProfiles.save", p.clone()).is_err(), "save {p} should fail");
    }
    for cmd in ["sequenceProfiles.duplicate", "sequenceProfiles.delete"] {
        for p in [
            json!({}),
            json!({"description": 5}),
            json!({"description": null}),
            json!({"description": "No such profile"}),
            json!({"description": "x".repeat(100_000)}),
        ] {
            assert!(s.execute(cmd, p.clone()).is_err(), "{cmd} {p} should fail");
        }
    }
    // a built-in profile can't be deleted, and applying an unknown one or without a sequence fails
    assert!(s.execute("sequenceProfiles.delete", json!({"description": builtin_profiles()[0].description})).is_err());
    assert!(s.execute("sequenceProfiles.apply", json!({"description": "No such profile"})).is_err());
    assert!(s.execute("sequenceProfiles.apply", json!({})).is_err());
    assert_eq!(descriptions(&mut s), before);
    assert!(!dir.exists() || std::fs::read_dir(&dir).unwrap().next().is_none(), "nothing written");
}

/// Share profiles (CFA4-SEQUENCE-PROFILES-001, P3): export writes one bundle, import reads it back
/// on another machine, never overwrites, and says what it skipped, renamed or refused.
#[test]
fn export_and_import_share_profiles() {
    let (mut a, _) = session("sequence-profiles-share-a");
    a.execute("sequenceProfiles.save", json!({"profile": profile("My HDV")})).unwrap();
    a.execute("sequenceProfiles.save", json!({"profile": profile("Other")})).unwrap();
    let out = tmp_dir("sequence-profiles-share-out").join("profiles.json");
    // by default the user's own profiles, not the built-in ones
    let r = a.execute("sequenceProfiles.export", json!({"path": out.to_string_lossy()})).unwrap();
    assert_eq!(r["exported"], json!(["My HDV", "Other"]));
    // the file is not replaced unless asked
    let e = a.execute("sequenceProfiles.export", json!({"path": out.to_string_lossy()})).unwrap_err().to_string();
    assert!(e.contains("exists"), "{e}");
    a.execute("sequenceProfiles.export", json!({"path": out.to_string_lossy(), "descriptions": ["my  hdv", "HD 1080p 25 fps"], "overwrite": true})).unwrap();

    // another machine: the same bundle, with one profile already there
    let (mut b, _) = session("sequence-profiles-share-b");
    a.execute("sequenceProfiles.export", json!({"path": out.to_string_lossy(), "overwrite": true})).unwrap();
    b.execute(
        "sequenceProfiles.save",
        json!({"profile": {"description": "Other", "width": 640, "height": 480, "displayAspect": [4, 3], "pixelAspect": [1, 1], "fps": [30, 1]}}),
    )
    .unwrap();
    let r = b.execute("sequenceProfiles.import", json!({"path": out.to_string_lossy()})).unwrap();
    assert_eq!(r["imported"], json!(["My HDV"]));
    assert_eq!(r["skipped"], json!(["Other"]));
    assert_eq!(r["failed"], json!([]));
    // the one already there is untouched
    let kept = b.execute("sequenceProfiles.list", json!({})).unwrap();
    let other = kept["profiles"].as_array().unwrap().iter().find(|p| p["description"] == "Other").unwrap();
    assert_eq!(other["width"], 640);
    // renaming keeps both
    let r = b.execute("sequenceProfiles.import", json!({"path": out.to_string_lossy(), "onConflict": "rename"})).unwrap();
    assert_eq!(r["imported"], json!(["My HDV (imported)", "Other (imported)"]));
    // both renamed copies are listed
    assert!(descriptions(&mut b).contains(&"Other (imported)".to_string()));
}

/// Hostile import files and parameters: errors, nothing written, and one bad profile in a bundle
/// does not stop the good ones.
#[test]
fn hostile_import_files_are_errors() {
    let (mut s, _) = session("sequence-profiles-import-bad");
    let dir = tmp_dir("sequence-profiles-import-bad-files");
    let write = |name: &str, bytes: &[u8]| {
        let p = dir.join(name);
        std::fs::write(&p, bytes).unwrap();
        p.to_string_lossy().into_owned()
    };
    let good = profile("Good");
    let bundle =
        |version: Value, profiles: Value| serde_json::to_vec(&json!({"format": "cfa4.sequence-profiles", "version": version, "profiles": profiles})).unwrap();
    let bad = [
        ("empty", write("empty.json", b"")),
        ("not json", write("text.json", b"hello")),
        ("array", write("array.json", b"[1]")),
        ("format number", write("fmt.json", br#"{"format": 1}"#)),
        ("unknown format", write("other.json", br#"{"format": "something.else"}"#)),
        ("no profiles", write("noprof.json", &serde_json::to_vec(&json!({"format": "cfa4.sequence-profiles", "version": 1})).unwrap())),
        ("profiles not a list", write("notlist.json", &bundle(json!(1), json!({"a": 1})))),
        ("version 0", write("v0.json", &bundle(json!(0), json!([good])))),
        ("version future", write("v9.json", &bundle(json!(9), json!([good])))),
        ("version text", write("vt.json", &bundle(json!("1"), json!([good])))),
        ("too large", write("big.json", &vec![b' '; 2 * 1024 * 1024 + 1])),
        ("missing", dir.join("nothing.json").to_string_lossy().into_owned()),
        ("a folder", dir.to_string_lossy().into_owned()),
    ];
    for (why, path) in &bad {
        assert!(s.execute("sequenceProfiles.import", json!({"path": path})).is_err(), "{why} should be refused");
    }
    assert!(user(&mut s).is_empty(), "nothing was written");
    // wrong parameters
    let ok = write("ok.json", &bundle(json!(1), json!([good])));
    for p in [json!({}), json!({"path": 7}), json!({"path": ok.clone(), "onConflict": "overwrite"}), json!({"path": ok.clone(), "onConflict": 1})] {
        assert!(s.execute("sequenceProfiles.import", p.clone()).is_err(), "{p}");
    }
    for p in [
        json!({}),
        json!({"path": ""}),
        json!({"path": 3}),
        json!({"path": dir.join("x.json").to_string_lossy(), "descriptions": "a"}),
        json!({"path": dir.join("x.json").to_string_lossy(), "descriptions": [1]}),
        json!({"path": dir.join("x.json").to_string_lossy(), "descriptions": ["no such profile"]}),
        json!({"path": dir.join("x.json").to_string_lossy()}),
    ] {
        assert!(s.execute("sequenceProfiles.export", p.clone()).is_err(), "{p}");
    }
    assert!(!dir.join("x.json").exists());
    // one bad profile among good ones: the good ones come in, the bad one is reported
    let mixed = write("mixed.json", &bundle(json!(1), json!([good, {"description": "Bad", "width": 0}, 5])));
    let r = s.execute("sequenceProfiles.import", json!({"path": mixed})).unwrap();
    assert_eq!(r["imported"], json!(["Good"]));
    assert_eq!(r["failed"].as_array().unwrap().len(), 2);
    // a single profile file is accepted too
    let single = write("single.json", &serde_json::to_vec(&json!({"format": "cfa4.sequence-profile", "version": 1, "description": "Single", "width": 1920, "height": 1080, "displayAspect": [16, 9], "pixelAspect": [1, 1], "fps": [25, 1]})).unwrap());
    let r = s.execute("sequenceProfiles.import", json!({"path": single})).unwrap();
    assert_eq!(r["imported"], json!(["Single"]));
    // a session without a profiles folder says so
    let mut bare = Session::default();
    assert!(bare.execute("sequenceProfiles.import", json!({"path": ok})).unwrap()["failed"].as_array().unwrap().len() == 1);
}

fn profile_v2(description: &str, extra: Value) -> Value {
    let mut p = profile(description);
    if let (Some(o), Some(e)) = (p.as_object_mut(), extra.as_object()) {
        o.extend(e.clone());
    }
    p
}

fn file_json(dir: &std::path::Path, name: &str) -> Value {
    serde_json::from_slice(&std::fs::read(dir.join(name)).unwrap()).unwrap()
}

/// P5: a profile may name the audio sample rate and the working colour space. A profile with
/// neither is written as version 1 (older builds read it), one with either as version 2; applying
/// sets what the profile names and leaves the rest of the sequence alone, in one undo step.
#[test]
fn sample_rate_and_working_space_are_saved_applied_and_undone() {
    let (mut s, dir) = session("sequence-profiles-p5");
    s.execute("file.newSequence", json!({})).unwrap();
    s.execute("sequenceProfiles.save", json!({"profile": profile("Plain")})).unwrap();
    s.execute("sequenceProfiles.save", json!({"profile": profile_v2("HDR 44k", json!({"sampleRate": 44_100, "workingSpace": "rec2100-pq"}))})).unwrap();
    let plain = file_json(&dir, "plain.json");
    assert_eq!(plain["version"], 1);
    assert!(plain.get("sampleRate").is_none() && plain.get("workingSpace").is_none(), "{plain}");
    let hdr = file_json(&dir, "hdr_44k.json");
    assert_eq!((hdr["version"].clone(), hdr["sampleRate"].clone(), hdr["workingSpace"].clone()), (json!(2), json!(44_100), json!("rec2100-pq")));
    let before = s.active_sequence().unwrap().settings.clone();
    assert_eq!((before.sample_rate, before.working_space.as_str()), (48_000, "Rec. 709"));
    // the plain profile changes neither
    s.execute("sequenceProfiles.apply", json!({"description": "Plain"})).unwrap();
    let q = &s.active_sequence().unwrap().settings;
    assert_eq!((q.sample_rate, q.color.working), (48_000, cfa4_color::WorkingSpace::Rec709));
    // the v2 profile sets both, and keeps the other colour switches
    let wide = s.active_sequence().unwrap().settings.color.wide_gamut;
    s.execute("sequenceProfiles.apply", json!({"description": "HDR 44k"})).unwrap();
    let q = &s.active_sequence().unwrap().settings;
    assert_eq!(
        (q.sample_rate, q.color.working, q.working_space.as_str(), q.color.wide_gamut),
        (44_100, cfa4_color::WorkingSpace::Rec2100Pq, "Rec. 2100 PQ", wide)
    );
    assert_eq!(q.preset, "HDR 44k");
    s.execute("edit.undo", json!({})).unwrap();
    let q = &s.active_sequence().unwrap().settings;
    assert_eq!((q.sample_rate, q.color.working), (48_000, cfa4_color::WorkingSpace::Rec709));
    // the listing carries the two fields
    let listed = s.execute("sequenceProfiles.list", json!({})).unwrap();
    let mine = listed["profiles"].as_array().unwrap().iter().find(|p| p["description"] == "HDR 44k").unwrap();
    assert_eq!((mine["sampleRate"].clone(), mine["workingSpace"].clone()), (json!(44_100), json!("rec2100-pq")));
    // the built-in profiles name neither
    assert!(builtin_profiles().iter().all(|p| p.sample_rate.is_none() && p.working_space.is_none()));
}

/// Hostile values are refused (and nothing is written): sample rates outside 8 kHz..384 kHz or not
/// whole numbers, unknown or mistyped colour spaces.
#[test]
fn hostile_sample_rates_and_working_spaces_are_refused() {
    let (mut s, dir) = session("sequence-profiles-p5-hostile");
    for (why, extra) in [
        ("zero", json!({"sampleRate": 0})),
        ("too low", json!({"sampleRate": 7_999})),
        ("too high", json!({"sampleRate": 384_001})),
        ("negative", json!({"sampleRate": -48_000})),
        ("fraction", json!({"sampleRate": 44_100.5})),
        ("text", json!({"sampleRate": "48000"})),
        ("huge", json!({"sampleRate": 4_294_967_296u64})),
        ("unknown space", json!({"workingSpace": "aces"})),
        ("empty space", json!({"workingSpace": ""})),
        ("number space", json!({"workingSpace": 709})),
    ] {
        assert!(s.execute("sequenceProfiles.save", json!({"profile": profile_v2("Bad", extra)})).is_err(), "{why} should be refused");
    }
    assert!(!dir.exists() || std::fs::read_dir(&dir).unwrap().next().is_none(), "nothing was written");
    // the edges are fine
    for hz in [8_000, 384_000] {
        s.execute("sequenceProfiles.save", json!({"profile": profile_v2(&format!("Edge {hz}"), json!({"sampleRate": hz}))})).unwrap();
    }
}

/// Reading: a version-1 file ignores the new fields (it never had them), version 2 honours them,
/// anything newer is refused; a bundle follows the same rules, and its bad profile skips alone.
#[test]
fn version_one_files_and_bundles_ignore_the_new_fields_and_version_two_keeps_them() {
    let body = |version: u32| {
        serde_json::to_vec(&json!({"format": "cfa4.sequence-profile", "version": version, "description": "A", "width": 1920, "height": 1080,
            "displayAspect": [16, 9], "pixelAspect": [1, 1], "fps": [25, 1], "sampleRate": 96_000, "workingSpace": "rec2100-hlg"}))
        .unwrap()
    };
    let v1 = SequenceProfile::parse(&body(1)).unwrap();
    assert_eq!((v1.sample_rate, v1.working_space), (None, None));
    let v2 = SequenceProfile::parse(&body(2)).unwrap();
    assert_eq!((v2.sample_rate, v2.working_space.as_deref()), (Some(96_000), Some("rec2100-hlg")));
    assert!(SequenceProfile::parse(&body(3)).is_err());
    assert!(SequenceProfile::parse(&body(0)).is_err());

    let (mut s, dir) = session("sequence-profiles-p5-bundle");
    let bundle = |version: u32| {
        json!({"format": "cfa4.sequence-profiles", "version": version, "profiles": [
            profile_v2("Good", json!({"sampleRate": 96_000, "workingSpace": "rec2100-hlg"})),
            profile_v2("Bad rate", json!({"sampleRate": 1})),
            profile("Old style")
        ]})
    };
    let path = dir.join("..").join("bundle-v2.json");
    std::fs::create_dir_all(dir.join("..")).unwrap();
    std::fs::write(&path, serde_json::to_vec(&bundle(2)).unwrap()).unwrap();
    let r = s.execute("sequenceProfiles.import", json!({"path": path.to_string_lossy()})).unwrap();
    assert_eq!(r["imported"].as_array().unwrap().len(), 2, "{r}");
    assert_eq!(r["failed"].as_array().unwrap().len(), 1, "{r}");
    let good = file_json(&dir, "good.json");
    assert_eq!((good["version"].clone(), good["sampleRate"].clone(), good["workingSpace"].clone()), (json!(2), json!(96_000), json!("rec2100-hlg")));
    assert_eq!(file_json(&dir, "old_style.json")["version"], 1);
    // a version-1 bundle never had the fields: they are dropped, and "Bad rate" is then fine
    let path1 = dir.join("..").join("bundle-v1.json");
    std::fs::write(&path1, serde_json::to_vec(&bundle(1)).unwrap()).unwrap();
    let r = s.execute("sequenceProfiles.import", json!({"path": path1.to_string_lossy(), "onConflict": "rename"})).unwrap();
    assert_eq!(r["failed"].as_array().unwrap().len(), 0, "{r}");
    let renamed = s.execute("sequenceProfiles.list", json!({})).unwrap()["profiles"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["description"].as_str().unwrap().starts_with("Good (imported"))
        .map(|p| p["sampleRate"].clone())
        .collect::<Vec<_>>();
    assert_eq!(renamed, vec![Value::Null]);
    // version 3 bundles are refused as a whole
    let path3 = dir.join("..").join("bundle-v3.json");
    std::fs::write(&path3, serde_json::to_vec(&bundle(3)).unwrap()).unwrap();
    assert!(s.execute("sequenceProfiles.import", json!({"path": path3.to_string_lossy()})).is_err());
    // export: a v2 profile makes a v2 bundle, only v1 profiles a v1 bundle
    let out = dir.join("..").join("out.json");
    s.execute("sequenceProfiles.export", json!({"path": out.to_string_lossy(), "descriptions": ["Good", "Old style"]})).unwrap();
    assert_eq!(serde_json::from_slice::<Value>(&std::fs::read(&out).unwrap()).unwrap()["version"], 2);
    let out1 = dir.join("..").join("out1.json");
    s.execute("sequenceProfiles.export", json!({"path": out1.to_string_lossy(), "descriptions": ["Old style"]})).unwrap();
    assert_eq!(serde_json::from_slice::<Value>(&std::fs::read(&out1).unwrap()).unwrap()["version"], 1);
}
