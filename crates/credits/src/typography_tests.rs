//! F10-C18d: letter styles reach the C18 typography (arc, perspective, glow, character
//! animation, reveal).

use cfa4_project::{EffectInstance, ParamValue};
use cfa4_time::{FrameRate, Tick};

use crate::layout::{Frame, Measure};
use crate::{LetterStyle, Styling, layout, read};

/// 0.5 em per character, 1.2 em lines, centred.
struct M;
impl Measure for M {
    fn bounds(&self, e: &EffectInstance) -> Option<[f64; 4]> {
        let size = match e.params.get("size").map(|p| &p.value) {
            Some(ParamValue::Float(v)) => *v,
            _ => 40.0,
        };
        let t = match e.params.get("text").map(|p| &p.value) {
            Some(ParamValue::Text(t)) => t.clone(),
            _ => String::new(),
        };
        let w = t.lines().map(|l| l.chars().count()).max().unwrap_or(0) as f64 * size * 0.5;
        Some([-w / 2.0, -size * 0.9, w / 2.0, -size * 0.9 + t.lines().count().max(1) as f64 * size * 1.2])
    }
}

const FRAME: Frame = Frame { width: 1920, height: 1080, rate: FrameRate::FPS_25 };

fn text_of(e: &EffectInstance) -> String {
    match e.params.get("text").map(|p| &p.value) {
        Some(ParamValue::Text(t)) => t.clone(),
        _ => String::new(),
    }
}

fn val(e: &EffectInstance, id: &str) -> Option<ParamValue> {
    e.params.get(id).map(|p| p.value.clone())
}

const STYLES: &str = r##"{"contentStyles":[{"name":"Fx","body":{"size":40,"arc":30,"perspectiveTilt":20,
  "glow":{"color":"#ff0000","size":5,"blur":10},
  "animate":{"unit":"words","order":"fromCenter","offset":[0,30],"frames":10},
  "reveal":{"direction":"bottomToTop","softness":8,"frames":20}}}],
  "pageStyles":[{"name":"In","behaviour":"card","staggerFrames":5}]}"##;

#[test]
fn letter_styles_set_the_text_layer_typography() {
    let st = Styling::from_json(STYLES).unwrap();
    let c = read("Body,Content Style,Page Style\nOne Two,Fx,In\n".as_bytes(), &st).unwrap();
    // a 2160-line frame doubles every pixel value
    let big = Frame { width: 3840, height: 2160, rate: FrameRate::FPS_25 };
    let l = layout(&c, &st, big, &M).unwrap();
    let e = l.pages[0].layers.iter().find(|e| text_of(e) == "One Two").unwrap();
    assert_eq!(val(e, "arc"), Some(ParamValue::Float(30.0)));
    assert_eq!(val(e, "persp_tilt"), Some(ParamValue::Float(20.0)));
    assert_eq!(val(e, "persp_distance"), Some(ParamValue::Float(2000.0)));
    assert_eq!(val(e, "glow"), Some(ParamValue::Bool(true)));
    assert_eq!(val(e, "glow_color"), Some(ParamValue::Color([1.0, 0.0, 0.0, 1.0])));
    assert_eq!(val(e, "glow_size"), Some(ParamValue::Float(10.0)));
    assert_eq!(val(e, "glow_blur"), Some(ParamValue::Float(20.0)));
    assert_eq!(val(e, "char_anim"), Some(ParamValue::Choice(2)));
    assert_eq!(val(e, "char_order"), Some(ParamValue::Choice(2)));
    assert_eq!(val(e, "char_offset"), Some(ParamValue::Vec2(cfa4_geom::Vec2::new(0.0, 60.0))));
    assert_eq!(val(e, "reveal"), Some(ParamValue::Choice(4)));
    assert_eq!(val(e, "reveal_softness"), Some(ParamValue::Float(16.0)));
    // the animations play from the clip start over their frames, then the text stays
    let fd = big.rate.frame_duration().0;
    let cp = &e.params["char_progress"];
    assert_eq!(cp.value_at(Tick::ZERO), ParamValue::Float(0.0));
    assert_eq!(cp.value_at(Tick(10 * fd)), ParamValue::Float(100.0));
    assert_eq!(cp.value_at(Tick(50 * fd)), ParamValue::Float(100.0));
    let rp = &e.params["reveal_progress"];
    assert_eq!(rp.value_at(Tick(10 * fd)), ParamValue::Float(50.0));
    assert_eq!(rp.value_at(Tick(20 * fd)), ParamValue::Float(100.0));
}

#[test]
fn plain_letter_styles_leave_the_layer_alone_and_old_files_unchanged() {
    let st = Styling::from_json(r#"{"pageStyles":[{"name":"In","behaviour":"card"}]}"#).unwrap();
    let c = read("Body,Page Style\nOne,In\n".as_bytes(), &st).unwrap();
    let l = layout(&c, &st, FRAME, &M).unwrap();
    let e = &l.pages[0].layers[0];
    for (id, v) in [
        ("arc", ParamValue::Float(0.0)),
        ("persp_tilt", ParamValue::Float(0.0)),
        ("glow", ParamValue::Bool(false)),
        ("char_anim", ParamValue::Choice(0)),
        ("reveal", ParamValue::Choice(0)),
    ] {
        assert_eq!(val(e, id), Some(v), "{id}");
    }
    for id in ["char_progress", "reveal_progress"] {
        assert!(!e.params.get(id).is_some_and(|p| p.is_animated()), "{id}");
    }
    // the new fields are left out of a saved letter style while unused
    let json = serde_json::to_string(&LetterStyle::default()).unwrap();
    for k in ["arc", "perspective", "glow", "animate", "reveal"] {
        assert!(!json.contains(k), "{json}");
    }
    let back: LetterStyle = serde_json::from_str(&json).unwrap();
    assert_eq!(back, LetterStyle::default());
}

#[test]
fn staggered_cards_start_each_block_when_it_comes_in() {
    let st = Styling::from_json(STYLES).unwrap();
    let c = read("Body,Content Style,Page Style\nOne,Fx,In\n,,\nTwo,Fx,\n".as_bytes(), &st).unwrap();
    let l = layout(&c, &st, FRAME, &M).unwrap();
    let fd = FRAME.rate.frame_duration().0;
    let two = l.pages[0].layers.iter().find(|e| text_of(e) == "Two").unwrap();
    let cp = &two.params["char_progress"];
    let times: Vec<i64> = cp.keyframes.iter().map(|k| k.time.0).collect();
    assert_eq!(times, vec![0, 5 * fd, 15 * fd]);
    assert_eq!(cp.value_at(Tick(4 * fd)), ParamValue::Float(0.0));
    let rp = &two.params["reveal_progress"];
    assert_eq!(rp.keyframes.last().map(|k| k.time.0), Some(25 * fd));
}

#[test]
fn rolling_text_animates_as_it_comes_into_the_frame() {
    let st = Styling::from_json(STYLES.replace(r#""behaviour":"card","staggerFrames":5"#, r#""behaviour":"scroll""#).as_str()).unwrap();
    let c = read("Body,Content Style,Page Style\nOne,Fx,In\n,,\n,,\n,,\n,,\nTwo,Fx,\n".as_bytes(), &st).unwrap();
    let l = layout(&c, &st, FRAME, &M).unwrap();
    let pg = &l.pages[0];
    let start = |t: &str| {
        let e = pg.layers.iter().find(|e| text_of(e) == t).unwrap();
        e.params["char_progress"]
            .keyframes
            .iter()
            .find(|k| k.value == ParamValue::Float(0.0) && k.interp != cfa4_project::Interpolation::Hold)
            .map(|k| k.time)
            .unwrap()
    };
    let (one, two) = (start("One"), start("Two"));
    // the first line enters at once (its top is at the frame's bottom edge), the second later,
    // by the gap between them at 3 px per frame, both on a frame
    let fd = FRAME.rate.frame_duration().0;
    assert!(one.0 <= fd, "{one:?}");
    assert!(two.0 > one.0 + 40 * fd, "{one:?} {two:?}");
    assert_eq!(two.0 % fd, 0);
    // it is still hidden before then
    let e = pg.layers.iter().find(|e| text_of(e) == "Two").unwrap();
    assert_eq!(e.params["char_progress"].value_at(Tick(two.0 - fd)), ParamValue::Float(0.0));
}

#[test]
fn hostile_typography_values_are_clamped() {
    let st = Styling::from_json(
        r##"{"contentStyles":[{"name":"X","body":{"arc":1e300,"perspectiveTurn":-1e9,"perspectiveDistance":0,
        "glow":{"color":"nope","opacity":-5,"size":1e30},"animate":{"overlap":900,"scale":-1,"frames":4000000000},
        "reveal":{"softness":-3,"frames":0}}}]}"##,
    )
    .unwrap();
    let c = read("Body,Content Style\nOne,X\n".as_bytes(), &st).unwrap();
    let l = layout(&c, &st, FRAME, &M).unwrap();
    let e = &l.pages[0].layers[0];
    assert_eq!(val(e, "arc"), Some(ParamValue::Float(360.0)));
    assert_eq!(val(e, "persp_turn"), Some(ParamValue::Float(-80.0)));
    assert_eq!(val(e, "persp_distance"), Some(ParamValue::Float(50.0)));
    assert_eq!(val(e, "glow_color"), Some(ParamValue::Color([1.0, 1.0, 1.0, 1.0])));
    assert_eq!(val(e, "glow_opacity"), Some(ParamValue::Float(0.0)));
    assert_eq!(val(e, "glow_size"), Some(ParamValue::Float(1000.0)));
    assert_eq!(val(e, "char_overlap"), Some(ParamValue::Float(100.0)));
    assert_eq!(val(e, "char_scale"), Some(ParamValue::Float(0.0)));
    assert_eq!(val(e, "reveal_softness"), Some(ParamValue::Float(0.0)));
    assert!(l.warnings.iter().any(|w| w.message.contains("`nope`")));
}
