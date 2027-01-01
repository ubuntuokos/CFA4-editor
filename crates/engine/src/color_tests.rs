use serde_json::json;

use crate::{Services, Session};
use cfa4_color::{Lut, Lut3d};
use cfa4_project::{ClipId, ParamValue};

fn demo() -> Session {
    let mut s = Session::default();
    s.execute("file.openDemoProject", json!({})).unwrap();
    s
}

/// The first V1 clip under the playhead, selected.
fn pick_clip(s: &mut Session) -> ClipId {
    let q = s.active_sequence().unwrap();
    let t = s.playhead();
    // the demo opens with the playhead inside the first V1 clip (its first frames fade from black)
    let id = q.video_tracks[0].item_at(t).unwrap().id;
    s.state.selection = vec![id];
    id
}

fn lumetri_text(s: &Session, clip: ClipId, p: &str) -> String {
    let q = s.active_sequence().unwrap();
    let (_, it) = q.find_item(clip).unwrap();
    let e = it.effects.iter().find(|e| e.effect == "lumetri").unwrap();
    match e.param(p).map(|v| &v.value) {
        Some(ParamValue::Text(t)) => t.clone(),
        _ => String::new(),
    }
}

fn mean(img: &cfa4_render::Image) -> [f32; 3] {
    assert!(img.px.iter().any(|v| *v > 0.01), "blank render");
    let mut m = [0f64; 3];
    for p in img.px.as_chunks::<4>().0 {
        for k in 0..3 {
            m[k] += p[k] as f64;
        }
    }
    let n = (img.px.len() / 4) as f64;
    m.map(|v| (v / n) as f32)
}

fn tmp(name: &str) -> String {
    let d = std::env::temp_dir().join(format!("cfa4-color-{}-{name}", std::process::id()));
    d.to_string_lossy().to_string()
}

#[test]
fn import_lut_set_input_and_look_then_undo() {
    let mut s = demo();
    let clip = pick_clip(&mut s);
    let before = mean(&s.render_program(0.125).unwrap());
    // a LUT that swaps red and blue
    let path = tmp("swap.cube");
    std::fs::write(&path, Lut::from_cube(Lut3d::from_fn(17, |c| [c[2], c[1], c[0]])).to_cube()).unwrap();
    let r = s.execute("lumetri.setInputLut", json!({"path": path})).unwrap();
    let lref = r["lut"].as_str().unwrap().to_string();
    assert!(lref.starts_with("lib:"));
    assert_eq!(s.project.luts.len(), 1);
    assert_eq!(lumetri_text(&s, clip, "input_lut"), lref);
    let after = mean(&s.render_program(0.125).unwrap());
    assert!((after[0] - before[2]).abs() < 0.02 && (after[2] - before[0]).abs() < 0.02, "{before:?} → {after:?}");
    // importing the same file again reuses the library entry
    let again = s.execute("lut.import", json!({"path": path})).unwrap();
    assert_eq!(again["reused"], true);
    // Input LUT section switch: Basic Correction off bypasses it
    s.execute("lumetri.setSection", json!({"section": "basic", "on": false})).unwrap();
    let off = mean(&s.render_program(0.125).unwrap());
    assert!((off[0] - before[0]).abs() < 0.01, "{off:?} vs {before:?}");
    s.execute("lumetri.setSection", json!({"section": "basic"})).unwrap();
    // built-in look by reference
    s.execute("lumetri.setLook", json!({"lut": "builtin:look-monochrome"})).unwrap();
    let mono = mean(&s.render_program(0.125).unwrap());
    assert!((mono[0] - mono[2]).abs() < 0.03, "{mono:?}");
    assert!(s.execute("lumetri.setLook", json!({"lut": "lib:nope"})).is_err());
    // the library and the references survive save/load
    let lib = s.execute("lut.list", json!({})).unwrap();
    assert_eq!(lib["library"].as_array().unwrap().len(), 1);
    assert!(lib["builtin"].as_array().unwrap().iter().any(|b| b["ref"] == "builtin:slog3-sgamut3cine-to-rec709"));
    let js = serde_json::to_string(&*s.project).unwrap();
    let back: cfa4_project::Project = serde_json::from_str(&js).unwrap();
    assert_eq!(back.luts, s.project.luts);
    // undo the look, the section toggles and the input LUT
    for _ in 0..4 {
        s.execute("edit.undo", json!({})).unwrap();
    }
    assert_eq!(lumetri_text(&s, clip, "look_lut"), "");
    let _ = std::fs::remove_file(&path);
}

#[test]
fn export_builtin_and_library_luts() {
    let mut s = demo();
    for (fmt, ext) in [("cube", "cube"), ("3dl", "3dl"), ("clf", "clf")] {
        let path = tmp(&format!("slog3.{ext}"));
        s.execute("lut.export", json!({"lut": "builtin:slog3-sgamut3cine-to-rec709", "path": path, "format": fmt})).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        let back = Lut::parse(&text, cfa4_color::LutFormat::from_path(&path)).unwrap();
        let orig = cfa4_render::luts::resolve(None, "builtin:slog3-sgamut3cine-to-rec709").unwrap();
        for c in [[0.4, 0.4, 0.4], [0.6, 0.3, 0.2]] {
            let (a, b) = (orig.apply(c), back.apply(c));
            assert!((0..3).all(|k| (a[k] - b[k]).abs() < 2e-3), "{fmt}: {a:?} vs {b:?}");
        }
        // round trip through the library
        let r = s.execute("lut.import", json!({"path": path})).unwrap();
        assert!(r["ref"].as_str().unwrap().starts_with("lib:"));
        let _ = std::fs::remove_file(&path);
    }
    assert_eq!(s.project.luts.len(), 3);
    let id = s.project.luts[0].id.clone();
    s.execute("lut.remove", json!({"id": id})).unwrap();
    assert_eq!(s.project.luts.len(), 2);
    assert!(s.execute("lut.import", json!({"path": "/nonexistent.cube"})).is_err());
}

#[test]
fn set_param_fills_in_parameters_missing_from_old_instances() {
    let mut s = demo();
    let clip = pick_clip(&mut s);
    s.execute("effects.apply", json!({"clips": [clip.0], "effect": "lumetri"})).unwrap();
    // simulate an instance saved before the section switches existed
    s.edit_sequence("strip", |q, _, _| {
        let (_, it) = q.find_item_mut(clip).unwrap();
        let e = it.effects.iter_mut().find(|e| e.effect == "lumetri").unwrap();
        e.params.remove("vignette_on");
        Ok(())
    })
    .unwrap();
    s.execute("effects.setParam", json!({"clip": clip.0, "effect": "lumetri", "param": "vignette_on", "value": false})).unwrap();
}

#[test]
fn apply_match_grades_the_clip_towards_the_reference() {
    let mut s = demo();
    let clip = pick_clip(&mut s);
    let q = s.active_sequence().unwrap();
    // reference: the middle of the last clip on V1 (a different shot)
    let other = q.video_tracks[0].items.iter().rfind(|i| i.id != clip).unwrap();
    let reference = other.start + cfa4_time::Tick(other.duration.0 / 2);
    let r = s.execute("lumetri.applyMatch", json!({"referenceTime": reference.0, "faceDetection": true})).unwrap();
    let (before, after) = (r["distanceBefore"].as_f64().unwrap(), r["distanceAfter"].as_f64().unwrap());
    assert!(after < before * 0.8, "match improves the statistics distance: {r}");
    let q = s.active_sequence().unwrap();
    let e = q.find_item(clip).unwrap().1.effects.iter().find(|e| e.effect == "lumetri").unwrap().clone();
    let moved = ["wheel_shadows", "wheel_midtones", "wheel_highlights"]
        .iter()
        .any(|w| e.param(w).and_then(|p| p.value.as_vec2()).is_some_and(|v| v.x.abs() + v.y.abs() > 1e-3));
    assert!(moved, "{r}");
    // one undo step
    s.execute("edit.undo", json!({})).unwrap();
    let q = s.active_sequence().unwrap();
    let e = q.find_item(clip).unwrap().1.effects.iter().find(|e| e.effect == "lumetri").unwrap();
    assert_eq!(e.param("wheel_midtones").and_then(|p| p.value.as_vec2()).map(|v| v.x), Some(0.0));
    // a reference inside the clip itself is refused
    let inside = s.playhead();
    assert!(s.execute("lumetri.applyMatch", json!({"referenceTime": inside.0})).is_err());
    assert!(s.execute("lumetri.applyMatch", json!({})).is_err());
}

#[test]
fn interpret_footage_and_sequence_colour_settings() {
    let mut s = demo();
    let clip = pick_clip(&mut s);
    let item = s.active_sequence().unwrap().find_item(clip).unwrap().1.item;
    let sdr = mean(&s.render_program(0.125).unwrap());
    // metadata: the demo footage is SDR
    let info = s.execute("media.colorInfo", json!({"item": item.0})).unwrap();
    assert_eq!(info["override"], serde_json::Value::Null);
    assert_eq!(info["hdr"], false);
    // interpret it as S-Log3: decoded as log (lifted signal → brighter scene light), tone mapped
    let r = s.execute("clip.interpretFootage", json!({"colorSpace": "slog3-sgamut3cine"})).unwrap();
    assert_eq!(r["items"][0], item.0);
    let info = s.execute("media.colorInfo", json!({"item": item.0})).unwrap();
    assert_eq!(info["effective"], "slog3-sgamut3cine");
    assert_eq!(info["hdr"], true);
    let log = mean(&s.render_program(0.125).unwrap());
    assert!((log[0] - sdr[0]).abs() + (log[1] - sdr[1]).abs() > 0.02, "{sdr:?} vs {log:?}");
    assert!(log.iter().all(|v| *v <= 1.0 + 1e-3), "tone mapped into SDR: {log:?}");
    assert!(s.execute("clip.interpretFootage", json!({"colorSpace": "nope"})).is_err());
    s.execute("edit.undo", json!({})).unwrap();
    let back = mean(&s.render_program(0.125).unwrap());
    assert!((back[0] - sdr[0]).abs() < 1e-4, "undo restores the metadata interpretation");
    // a PQ sequence: SDR media keeps its values in working space; the monitor shows the same SDR
    let r = s.execute("sequence.colorSettings", json!({"workingSpace": "Rec. 2100 PQ"})).unwrap();
    assert_eq!(r["workingSpace"], "rec2100-pq");
    assert_eq!(s.active_sequence().unwrap().settings.working_space, "Rec. 2100 PQ");
    let work = mean(&s.render_program_working(0.125).unwrap());
    let disp = mean(&s.render_program(0.125).unwrap());
    assert!(work.iter().zip(&sdr).all(|(a, b)| (a - b).abs() < 0.08), "BT.2020 working values ≈ BT.709 SDR values: {work:?} vs {sdr:?}");
    assert!(disp.iter().zip(&sdr).all(|(a, b)| (a - b).abs() < 0.08), "display transform: {disp:?} vs {sdr:?}");
    let spaces = s.execute("color.spaces", json!({})).unwrap();
    assert_eq!(spaces["colorSpaces"].as_array().unwrap().len(), cfa4_color::ColorSpace::ALL.len());
    assert!(s.execute("sequence.colorSettings", json!({"workingSpace": "xyz"})).is_err());
}

/// Camera metadata (Sony NonRealTimeMeta) is offered by `media.colorInfo`, changes nothing by
/// itself, and accepting it is one Interpret Footage undo step.
#[test]
fn camera_log_metadata_is_suggested_and_not_applied() {
    let mut s = demo();
    let clip = pick_clip(&mut s);
    let item = s.active_sequence().unwrap().find_item(clip).unwrap().1.item;
    let xml = br#"<NonRealTimeMeta><AcquisitionRecord><Group name="CameraUnitMetadata"><Item name="CaptureGammaEquation" value="s-log3-cine"/><Item name="CaptureColorPrimaries" value="s-gamut3-cine"/></Group></AcquisitionRecord></NonRealTimeMeta>"#;
    let boxed = |kind: &[u8; 4], payload: &[u8]| [&((payload.len() + 8) as u32).to_be_bytes()[..], kind, payload].concat();
    let hdlr = boxed(b"hdlr", &[&[0u8; 8][..], b"nrtm", &[0u8; 13]].concat());
    let meta = [&[0u8; 4][..], &hdlr, &boxed(b"xml ", &[&[0u8; 4][..], xml].concat())].concat();
    let path = tmp("camera-log.mp4");
    std::fs::write(&path, [boxed(b"ftyp", b"XAVC\0\0\0\0mp42"), boxed(b"meta", &meta)].concat()).unwrap();
    // nothing to suggest for the demo's own footage
    assert!(s.execute("media.colorInfo", json!({"item": item.0})).unwrap()["suggestion"].is_null());
    s.edit("test media", |pr, _| {
        if let Some(cfa4_project::ItemKind::Media(m)) = pr.item_mut(item).map(|i| &mut i.kind) {
            m.media = cfa4_project::MediaRef::File { path: path.clone() };
        }
        Ok(())
    })
    .unwrap();
    let info = s.execute("media.colorInfo", json!({"item": item.0})).unwrap();
    assert_eq!(info["suggestion"]["colorSpace"], "slog3-sgamut3cine", "{info}");
    assert_eq!(info["suggestion"]["source"], "Sony NonRealTimeMeta");
    assert!(info["override"].is_null() && info["effective"] == info["detected"], "not applied: {info}");
    s.execute("clip.interpretFootage", json!({"items": [item.0], "colorSpace": info["suggestion"]["colorSpace"]})).unwrap();
    assert_eq!(s.execute("media.colorInfo", json!({"item": item.0})).unwrap()["effective"], "slog3-sgamut3cine");
    s.execute("edit.undo", json!({})).unwrap();
    assert!(s.execute("media.colorInfo", json!({"item": item.0})).unwrap()["override"].is_null());
}

/// RED Log3G10 / REDWideGamutRGB (REDCINE-X exports, #252): offered in the colour space list,
/// interpretable, rendered as tone-mapped log, and as a built-in camera conversion LUT.
#[test]
fn red_log3g10_interpretation() {
    let mut s = demo();
    let clip = pick_clip(&mut s);
    let item = s.active_sequence().unwrap().find_item(clip).unwrap().1.item;
    let spaces = s.execute("color.spaces", json!({})).unwrap();
    let red = spaces["colorSpaces"].as_array().unwrap().iter().find(|c| c["id"] == "log3g10-rwg").cloned().unwrap();
    assert_eq!(
        (red["label"].as_str(), red["log"].as_bool(), red["gamut"].as_str()),
        (Some("RED Log3G10 / REDWideGamutRGB"), Some(true), Some("RedWideGamutRgb"))
    );
    let sdr = mean(&s.render_program(0.125).unwrap());
    s.execute("clip.interpretFootage", json!({"colorSpace": "RED Log3G10 / REDWideGamutRGB"})).unwrap();
    let info = s.execute("media.colorInfo", json!({"item": item.0})).unwrap();
    assert_eq!((info["effective"].as_str(), info["hdr"].as_bool()), (Some("log3g10-rwg"), Some(true)));
    let log = mean(&s.render_program(0.125).unwrap());
    assert!(log.iter().all(|v| v.is_finite() && *v <= 1.0 + 1e-3), "tone mapped into SDR: {log:?}");
    assert!((log[0] - sdr[0]).abs() + (log[1] - sdr[1]).abs() > 0.02, "{sdr:?} vs {log:?}");
    let lib = s.execute("lut.list", json!({})).unwrap();
    assert!(lib["builtin"].as_array().unwrap().iter().any(|b| b["ref"] == "builtin:log3g10-rwg-to-rec709"));
}

#[test]
fn lumetri_presets_list_apply_and_thumbnails() {
    let mut s = demo();
    let clip = pick_clip(&mut s);
    let r = s.execute("lumetri.presets", json!({})).unwrap();
    assert_eq!(r["folders"], json!(["Cinematic", "Film Emulation", "Monochrome", "Technical"]));
    let mono = s.execute("lumetri.presets", json!({"folder": "monochrome"})).unwrap();
    assert!(mono["presets"].as_array().unwrap().iter().all(|p| p["folder"] == "Monochrome"));
    // apply: one undo step adding a configured Lumetri Color before the intrinsic effects
    let before = s.active_sequence().unwrap().find_item(clip).unwrap().1.effects.len();
    let r = s.execute("lumetri.applyPreset", json!({"name": "Neutral Mono"})).unwrap();
    assert_eq!(r["clips"], 1);
    let it = s.active_sequence().unwrap().find_item(clip).unwrap().1.clone();
    assert_eq!(it.effects.len(), before + 1);
    let k = it.effects.iter().position(|e| e.effect == "lumetri").unwrap();
    assert!(it.effects[k + 1..].iter().all(|e| e.def().is_some_and(|d| d.intrinsic)) || k + 1 == it.effects.len());
    assert_eq!(it.effects[k].param("saturation").unwrap().value, ParamValue::Float(0.0));
    let img = s.render_program(0.25).unwrap();
    let grey = img.px.as_chunks::<4>().0.iter().filter(|p| p[3] > 0.5).all(|p| (p[0] - p[1]).abs() < 0.01 && (p[1] - p[2]).abs() < 0.01);
    assert!(grey, "the program is black and white");
    s.execute("edit.undo", json!({})).unwrap();
    assert_eq!(s.active_sequence().unwrap().find_item(clip).unwrap().1.effects.len(), before);
    assert!(s.execute("lumetri.applyPreset", json!({"name": "No Such Look"})).is_err());
    // thumbnails of a folder, written as a PNG
    let path = tmp("lumetri-presets.png");
    let r = s.execute("lumetri.presetThumbnails", json!({"folder": "Technical", "width": 64, "columns": 3, "path": path})).unwrap();
    let n = r["presets"].as_array().unwrap().len();
    assert_eq!((r["width"].as_u64(), r["height"].as_u64()), (Some(3 * 68 + 4), Some((n.div_ceil(3) * 40 + 4) as u64)));
    assert!(std::fs::read(&path).unwrap().starts_with(b"\x89PNG"));
}

#[test]
fn hdr_lumetri_and_mastering_metadata_through_commands() {
    let mut s = demo();
    let clip = pick_clip(&mut s);
    s.execute("sequence.colorSettings", json!({"workingSpace": "rec2100-pq"})).unwrap();
    s.execute("effects.apply", json!({"clips": [clip.0], "effect": "lumetri"})).unwrap();
    let idx = s.active_sequence().unwrap().find_item(clip).unwrap().1.effects.iter().position(|e| e.effect == "lumetri").unwrap();
    // +1 stop doubles the light of the (SDR) clip in the PQ working space: no clipping at
    // 203 cd/m², the HDR working output keeps the values above reference white
    let base = s.render_program_working(0.25).unwrap();
    s.execute("effects.setParam", json!({"clip": clip.0, "effect": idx, "param": "exposure", "value": 1.0})).unwrap();
    let up = s.render_program_working(0.25).unwrap();
    let (m0, m1) = (mean(&base), mean(&up));
    for k in 0..3 {
        assert!((m1[k] / m0[k] - 2.0).abs() < 0.08, "channel {k}: {m0:?} → {m1:?}");
    }
    assert!(up.px.as_chunks::<4>().0.iter().any(|p| p[1] > 1.2), "values above reference white survive");
    // HDR White / HDR Specular / HDR Range are ordinary Lumetri parameters
    s.execute("effects.setParam", json!({"clip": clip.0, "effect": idx, "param": "hdr_white", "value": 2000.0})).unwrap();
    s.execute("effects.setParam", json!({"clip": clip.0, "effect": idx, "param": "hdr_specular", "value": -50.0})).unwrap();
    s.execute("effects.setParam", json!({"clip": clip.0, "effect": idx, "param": "curves_hdr_range", "value": 4000.0})).unwrap();
    let it = s.active_sequence().unwrap().find_item(clip).unwrap().1.clone();
    assert_eq!(it.effects[idx].param("hdr_white").unwrap().value, ParamValue::Float(2000.0));
    // media.colorInfo reports the HDR metadata (none for the demo's generated media)
    let item = it.item;
    let r = s.execute("media.colorInfo", json!({"item": item.0})).unwrap();
    assert!(r["hdrMetadata"].is_null() && r["toneMapPeakNits"].is_null(), "{r}");
}

#[test]
fn export_format_must_match_the_file_extension() {
    let mut s = demo();
    let path = tmp("mismatch.clf");
    let r = s.execute("lut.export", json!({"lut": "builtin:slog3-sgamut3cine-to-rec709", "path": path, "format": "cube"}));
    assert!(r.is_err(), "a cube body in a .clf file must be refused");
    assert!(!std::path::Path::new(&path).exists());
    assert!(s.execute("lut.export", json!({"lut": "builtin:slog3-sgamut3cine-to-rec709", "path": path, "format": "bogus"})).is_err());
    // without `format` the extension decides
    let ok = tmp("by-extension.clf");
    s.execute("lut.export", json!({"lut": "builtin:slog3-sgamut3cine-to-rec709", "path": ok})).unwrap();
    let text = std::fs::read_to_string(&ok).unwrap();
    assert!(text.contains("ProcessList"), "{text}");
    let _ = std::fs::remove_file(&ok);
}

#[test]
fn cube_to_clf_to_cube_is_stable() {
    let mut s = demo();
    let (a, b, c) = (tmp("rt-a.cube"), tmp("rt-b.clf"), tmp("rt-c.cube"));
    s.execute("lut.export", json!({"lut": "builtin:slog3-sgamut3cine-to-rec709", "path": a})).unwrap();
    let r = s.execute("lut.import", json!({"path": a})).unwrap();
    let lib = r["ref"].as_str().unwrap().to_string();
    s.execute("lut.export", json!({"lut": lib, "path": b})).unwrap();
    let r = s.execute("lut.import", json!({"path": b})).unwrap();
    let lib = r["ref"].as_str().unwrap().to_string();
    s.execute("lut.export", json!({"lut": lib, "path": c})).unwrap();
    assert_eq!(std::fs::read_to_string(&a).unwrap(), std::fs::read_to_string(&c).unwrap());
    for p in [a, b, c] {
        let _ = std::fs::remove_file(p);
    }
}

/// A LUT33-profile CLF built the way `cfa4-color`'s own test builds it (narrow-range Range nodes, a 33^3 LUT3D).
fn broadcast_lut33_clf() -> String {
    const NS: &str = "http://www.smpte-ra.org/ns/2136-1/2024";
    const PNS: &str = "http://www.smpte-ra.org/ns/2136-10/2026";
    const ID: &str = "urn:uuid:11111111-2222-4333-8444-555555555555";
    let range = |a: &str, b: &str, c: &str, d: &str| {
        format!(
            r#"<Range inBitDepth="32f" outBitDepth="32f" style="noClamp"><minInValue>{a}</minInValue><maxInValue>{b}</maxInValue><minOutValue>{c}</minOutValue><maxOutValue>{d}</maxOutValue></Range>"#
        )
    };
    let mut cube = String::from(r#"<LUT3D interpolation="tetrahedral" inBitDepth="32f" outBitDepth="32f"><Array dim="33 33 33 3">"#);
    for r in 0..33 {
        for g in 0..33 {
            for b in 0..33 {
                cube.push_str(&format!("{:.6} {:.6} {:.6}\n", r as f64 / 32.0, g as f64 / 32.0, b as f64 / 32.0));
            }
        }
    }
    cube.push_str("</Array></LUT3D>");
    let info = format!(
        r#"<Info><Profile>{PNS}#Live_Broadcast_LUT33</Profile><clfbp:InputCharacteristics><clfbp:ColorPrimaries>ColorPrimaries_ITU709</clfbp:ColorPrimaries><clfbp:TransferCharacteristic>TransferCharacteristic_ITU709</clfbp:TransferCharacteristic><clfbp:CodingEquations>CodingEquations_ITU709</clfbp:CodingEquations></clfbp:InputCharacteristics><clfbp:OutputCharacteristics><clfbp:ColorPrimaries>ColorPrimaries_ITU2020</clfbp:ColorPrimaries><clfbp:TransferCharacteristic>TransferCharacteristic_ITU709</clfbp:TransferCharacteristic><clfbp:CodingEquations>CodingEquations_ITU2020</clfbp:CodingEquations></clfbp:OutputCharacteristics><clfbp:OutputVideoSignalClipping>sdiClip</clfbp:OutputVideoSignalClipping></Info>"#
    );
    format!(
        r#"<ProcessList xmlns="{NS}" xmlns:clfbp="{PNS}" id="{ID}"><Id>{ID}</Id><Description>test</Description>{info}{}{cube}{}</ProcessList>"#,
        range("0.0", "1.0", "0.06256109481915934", "0.91886608015640270"),
        range("0.06256109481915934", "0.91886608015640270", "0.0", "1.0"),
    )
}

#[test]
fn check_profile_reports_conformance_and_findings_without_touching_the_project() {
    let mut s = demo();
    let before = s.project.clone();
    let good = tmp("good33.clf");
    std::fs::write(&good, broadcast_lut33_clf()).unwrap();
    let r = s.execute("lut.checkProfile", json!({"path": good})).unwrap();
    assert_eq!(r["profile"], json!("Live_Broadcast_LUT33"), "{r}");
    assert_eq!(r["conforms"], json!(true), "{r}");
    assert_eq!(r["findings"].as_array().unwrap().len(), 0, "{r}");
    // the same file forced to the 65-point profile: the cube size does not fit
    let r = s.execute("lut.checkProfile", json!({"path": good, "profile": "Live_Broadcast_LUT65"})).unwrap();
    assert_eq!(r["conforms"], json!(false), "{r}");
    assert!(r["findings"].as_array().unwrap().iter().any(|f| f["severity"] == json!("error")), "{r}");
    // an ordinary exported CLF names no profile
    let plain = tmp("plain.clf");
    s.execute("lut.export", json!({"lut": "builtin:slog3-sgamut3cine-to-rec709", "path": plain})).unwrap();
    let r = s.execute("lut.checkProfile", json!({"path": plain})).unwrap();
    assert_eq!(r["conforms"], json!(false), "{r}");
    assert!(r["findings"].as_array().unwrap().iter().any(|f| f["message"].as_str().unwrap_or("").contains("Info")), "{r}");
    assert!(std::sync::Arc::ptr_eq(&before, &s.project), "the project is untouched");
    for p in [good, plain] {
        let _ = std::fs::remove_file(p);
    }
}

#[test]
fn check_profile_refuses_bad_input() {
    let mut s = demo();
    let bad = |s: &mut Session, v: serde_json::Value| s.execute("lut.checkProfile", v).is_err();
    assert!(bad(&mut s, json!({})), "no path");
    assert!(bad(&mut s, json!({"path": "/nonexistent.clf"})));
    assert!(bad(&mut s, json!({"path": tmp("x.cube")})), "not a .clf");
    let garbage = tmp("garbage.clf");
    std::fs::write(&garbage, "not xml at all").unwrap();
    assert!(bad(&mut s, json!({"path": garbage})), "unreadable XML is an error, not a panic");
    assert!(bad(&mut s, json!({"path": garbage, "profile": "Nope"})));
    assert!(bad(&mut s, json!({"path": garbage, "profile": 3})));
    let _ = std::fs::remove_file(garbage);
}

/// The warnings of `clip` as (slot, code).
fn lut_warnings(s: &Session, clip: ClipId) -> Vec<(&'static str, &'static str)> {
    let q = s.active_sequence().unwrap();
    let (_, it) = q.find_item(clip).unwrap();
    cfa4_render::luts::check_clip(&s.project, q, it).iter().map(|w| (w.slot, w.code.id())).collect()
}

/// An identity LUT file imported with `params` and set as the Input LUT.
fn input_lut(s: &mut Session, name: &str, mut params: serde_json::Value) -> String {
    let path = tmp(name);
    std::fs::write(&path, Lut::from_cube(Lut3d::identity(9)).to_cube()).unwrap();
    params["path"] = json!(path);
    s.execute("lumetri.setInputLut", params).unwrap()["lut"].as_str().unwrap().to_string()
}

#[test]
fn a_rec709_lut_on_an_hdr_signal_warns_and_leaves_the_picture_alone() {
    let mut s = demo();
    let clip = pick_clip(&mut s);
    input_lut(&mut s, "meta.cube", json!({}));
    s.execute("sequence.colorSettings", json!({"workingSpace": "rec2100-pq"})).unwrap();
    // unknown metadata: no claim, no warning
    assert_eq!(lut_warnings(&s, clip), []);
    let unknown = s.render_program(0.125).unwrap().px;
    // the same file again, now with its spaces: the entry is updated, not duplicated
    input_lut(&mut s, "meta.cube", json!({"inputSpace": "rec709", "outputSpace": "rec709", "kind": "technical"}));
    assert_eq!(s.project.luts.len(), 1);
    assert_eq!(lut_warnings(&s, clip), [("input_lut", "space_mismatch")]);
    assert_eq!(s.render_program(0.125).unwrap().px, unknown, "a warning must not change the picture");
    let lib = s.execute("lut.list", json!({})).unwrap();
    assert_eq!((lib["library"][0]["inputSpace"].as_str(), lib["library"][0]["kind"].as_str()), (Some("rec709"), Some("technical")));
    // no warning while the section that applies the LUT is off, or once the signal fits
    s.execute("lumetri.setSection", json!({"section": "basic", "on": false})).unwrap();
    assert_eq!(lut_warnings(&s, clip), []);
    s.execute("lumetri.setSection", json!({"section": "basic", "on": true})).unwrap();
    s.execute("sequence.colorSettings", json!({"workingSpace": "rec709"})).unwrap();
    assert_eq!(lut_warnings(&s, clip), []);
    // the metadata is an undoable edit
    s.execute("sequence.colorSettings", json!({"workingSpace": "rec2100-hlg"})).unwrap();
    assert_eq!(lut_warnings(&s, clip), [("input_lut", "space_mismatch")]);
    s.execute("edit.undo", json!({})).unwrap();
    s.execute("edit.undo", json!({})).unwrap();
    assert!(s.project.luts[0].input_space.is_some(), "the undone edits are the working space changes");
    assert!(s.execute("lut.import", json!({"path": tmp("meta.cube"), "inputSpace": "nope"})).is_err());
    assert!(s.execute("lut.import", json!({"path": tmp("meta.cube"), "kind": 3})).is_err());
}

#[test]
fn a_log_to_rec709_lut_on_a_clip_already_decoded_from_log_warns() {
    let mut s = demo();
    let clip = pick_clip(&mut s);
    s.execute("lumetri.setInputLut", json!({"lut": "builtin:slog3-sgamut3cine-to-rec709"})).unwrap();
    // log footage is often tagged as plain Rec. 709: that is how these LUTs are normally used
    assert_eq!(lut_warnings(&s, clip), []);
    let item = s.active_sequence().unwrap().find_item(clip).unwrap().1.item;
    s.execute("clip.interpretFootage", json!({"items": [item.0], "colorSpace": "slog3-sgamut3cine"})).unwrap();
    assert_eq!(lut_warnings(&s, clip), [("input_lut", "double_log")]);
    // told that the clip is Rec. 709, the log LUT does not fit it
    s.execute("clip.interpretFootage", json!({"items": [item.0], "colorSpace": "rec709"})).unwrap();
    assert_eq!(lut_warnings(&s, clip), [("input_lut", "space_mismatch")]);
    // a Rec. 709 look on it is fine
    s.execute("lumetri.setInputLut", json!({"lut": ""})).unwrap();
    s.execute("lumetri.setLook", json!({"lut": "builtin:cc0-cinematic"})).unwrap();
    assert_eq!(lut_warnings(&s, clip), []);
}

/// `media.colorInfo` says which `metadata` values no tag in the file gave. An untagged ffmpeg H.264
/// file and one tagged BT.709 give the same `metadata`; `assumed` tells them apart.
#[test]
fn color_info_says_which_values_no_tag_gave() {
    let Some(ffmpeg) = cfa4_testkit::oracle::ffmpeg_or_skip("color_info_assumed") else { return };
    let dir = cfa4_testkit::fixtures_dir("engine/color-assumed");
    let make = |name: &str, filter: &[&str]| {
        cfa4_testkit::fixtures::generate(&dir.join(name), |tmp| {
            std::process::Command::new(&ffmpeg)
                .args(["-y", "-loglevel", "error", "-f", "lavfi", "-i", "testsrc2=size=1920x1080:rate=25:duration=0.2"])
                .args(filter)
                .args(["-c:v", "libx264", "-preset", "ultrafast", "-pix_fmt", "yuv420p"])
                .arg(tmp)
                .status()
                .is_ok_and(|s| s.success())
        })
    };
    let Some(untagged) = make("untagged.mp4", &[]) else { return };
    let Some(tagged) = make("tagged.mp4", &["-vf", "setparams=color_primaries=bt709:color_trc=bt709:colorspace=bt709:range=tv"]) else { return };
    let mut s = Session::default();
    let mut info = |path: &std::path::Path| {
        let r = s.execute("file.import", json!({"paths": [path.to_string_lossy()]})).unwrap();
        s.execute("media.colorInfo", json!({"item": r["items"][0]})).unwrap()
    };
    let (untagged, tagged) = (info(&untagged), info(&tagged));
    assert_eq!(untagged["metadata"], tagged["metadata"], "the same values for decoding");
    assert_eq!(untagged["assumed"], json!({"matrix": true, "transfer": true, "primaries": true}), "{untagged}");
    assert_eq!(tagged["assumed"], json!({"matrix": false, "transfer": false, "primaries": false}), "{tagged}");
    // generated media doesn't say
    let mut s = demo();
    let clip = pick_clip(&mut s);
    let item = s.active_sequence().unwrap().find_item(clip).unwrap().1.item;
    assert_eq!(s.execute("media.colorInfo", json!({"item": item.0})).unwrap()["assumed"], serde_json::Value::Null);
}

/// Records the files a session writes, and has no others.
#[derive(Default)]
struct WrittenFiles(std::sync::Mutex<std::collections::BTreeMap<String, Vec<u8>>>);

impl Services for WrittenFiles {
    fn read_file(&self, path: &str) -> std::io::Result<Vec<u8>> {
        self.0.lock().unwrap().get(path).cloned().ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, path.to_string()))
    }
    fn write_file(&self, path: &str, data: &[u8]) -> std::io::Result<()> {
        self.0.lock().unwrap().insert(path.into(), data.to_vec());
        Ok(())
    }
}

#[test]
fn preset_thumbnails_are_written_through_the_host_and_no_wider_than_the_presets() {
    let files = std::sync::Arc::new(WrittenFiles::default());
    let mut s = Session::new(files.clone());
    s.execute("file.openDemoProject", json!({})).unwrap();
    // The PNG goes through `Services`, not straight to the disk.
    let path = "/virtual/lumetri-grid.png";
    s.execute("lumetri.presetThumbnails", json!({"folder": "Technical", "width": 64, "path": path})).unwrap();
    assert!(files.read_file(path).unwrap().starts_with(b"\x89PNG"));
    assert!(!std::path::Path::new(path).exists());
    // Asking for more columns than there are presets lays them out in one row.
    let n = cfa4_render::lumetri_presets::presets().len();
    let r = s.execute("lumetri.presetThumbnails", json!({"width": 16, "columns": 32})).unwrap();
    assert_eq!(r["columns"].as_u64(), Some(n as u64));
    assert_eq!(r["width"].as_u64(), Some((n * (16 + 4) + 4) as u64));
}
