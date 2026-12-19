//! L1 acceptance: the Rust port reproduces the original's numbers to 1e-6 (plan V, L1).
//! Reference: docs/plans/CFA4-LINEART-001/lineart-reference.json, generated from the original
//! TypeScript by scripts/dev/lineart-reference/gen.mjs.

use cfa4_lineart::daynight::{self, Ramp};
use cfa4_lineart::gait::{Gait, GaitKind, Params};
use cfa4_lineart::ink;
use cfa4_lineart::motion::{self, Curve, FIXED_DT, Pendulum, Seeded, Spring};
use serde_json::Value;

const EPS: f64 = 1e-6;

fn reference() -> Value {
    let p = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/plans/CFA4-LINEART-001/lineart-reference.json");
    let s = std::fs::read_to_string(p).expect("reference JSON");
    serde_json::from_str(&s).expect("valid JSON")
}
fn n(v: &Value) -> f64 {
    v.as_f64().expect("number")
}
fn v2(v: &Value) -> [f64; 2] {
    [n(&v[0]), n(&v[1])]
}
fn v3(v: &Value) -> [f64; 3] {
    [n(&v[0]), n(&v[1]), n(&v[2])]
}
fn near(a: f64, b: f64, what: &str) {
    assert!((a - b).abs() <= EPS, "{what}: rust {a} vs reference {b}");
}
fn near2(a: [f64; 2], b: [f64; 2], what: &str) {
    near(a[0], b[0], what);
    near(a[1], b[1], what);
}
fn near3(a: [f64; 3], b: [f64; 3], what: &str) {
    for i in 0..3 {
        near(a[i], b[i], what);
    }
}
fn arr(v: &Value) -> &Vec<Value> {
    v.as_array().expect("array")
}

#[test]
fn source_is_pinned() {
    let d = reference();
    assert_eq!(d["source"]["commit"], "f9be468823ce9efa763be038dca1a90077d2404e");
    assert_eq!(d["tolerance"].as_f64(), Some(EPS));
}

#[test]
fn motion_scalars() {
    let m = &reference()["motion"];
    for s in arr(&m["scalars"]["smooth"]) {
        near(motion::smooth(0.0, 1.0, n(&s["x"])), n(&s["v"]), "smooth");
    }
    for s in arr(&m["scalars"]["ease"]) {
        near(motion::ease(n(&s["x"])), n(&s["v"]), "ease");
    }
    for s in arr(&m["scalars"]["minJerk"]) {
        near(motion::min_jerk(n(&s["x"])), n(&s["v"]), "minJerk");
    }
    for s in arr(&m["scalars"]["lerp"]) {
        near(motion::lerp(n(&s["a"]), n(&s["b"]), n(&s["t"])), n(&s["v"]), "lerp");
    }
    for s in arr(&m["scalars"]["clamp"]) {
        near(motion::clamp(n(&s["x"]), n(&s["a"]), n(&s["b"])), n(&s["v"]), "clamp");
    }
    for s in arr(&m["wobble"]) {
        near(motion::wobble(n(&s["t"]), n(&s["k"])), n(&s["v"]), "wobble");
    }
}

#[test]
fn seeded_random() {
    for c in arr(&reference()["motion"]["seeded"]) {
        let mut r = Seeded::new(c["seed"].as_u64().expect("seed"));
        for v in arr(&c["values"]) {
            near(r.range(n(&c["a"]), n(&c["b"])), n(v), "seeded");
        }
    }
    // a zero seed does not get stuck
    let mut z = Seeded::new(0);
    assert!(z.next() > 0.0);
}

#[test]
fn springs_and_pendulums() {
    let m = &reference()["motion"];
    // forcing terms and kicks are those of gen.mjs
    let targets: [Box<dyn Fn(f64) -> f64>; 3] = [Box::new(|_| 1.0), Box::new(|t| (3.0 * t).sin()), Box::new(|_| -0.5)];
    let kicks: [&[(usize, f64)]; 3] = [&[], &[(100, 2.5)], &[(0, -4.0), (200, 3.0)]];
    for (i, c) in arr(&m["springs"]).iter().enumerate() {
        assert_eq!(n(&c["dt"]), FIXED_DT);
        let mut s = Spring::new(n(&c["stiffness"]), n(&c["damping"]), n(&c["x0"]));
        let mut samples = arr(&c["samples"]).iter();
        for step in 0..c["steps"].as_u64().expect("steps") as usize {
            for &(at, k) in kicks[i] {
                if at == step {
                    s.kick(k);
                }
            }
            let x = s.step(targets[i](step as f64 * FIXED_DT), FIXED_DT);
            if step % 24 == 23 {
                let r = samples.next().expect("sample");
                near(x, n(&r["x"]), "spring x");
                near(s.v, n(&r["v"]), "spring v");
            }
        }
    }
    let forces: [Box<dyn Fn(f64) -> f64>; 3] = [Box::new(|_| 0.0), Box::new(|t| 2.0 * (2.0 * t).sin()), Box::new(|_| 0.8)];
    let kicks: [&[(usize, f64)]; 3] = [&[], &[(240, 1.5)], &[(60, -2.0)]];
    for (i, c) in arr(&m["pendulums"]).iter().enumerate() {
        let mut p = Pendulum::new(n(&c["stiffness"]), n(&c["damping"]), n(&c["a0"]));
        let mut samples = arr(&c["samples"]).iter();
        for step in 0..c["steps"].as_u64().expect("steps") as usize {
            for &(at, k) in kicks[i] {
                if at == step {
                    p.kick(k);
                }
            }
            let a = p.step(forces[i](step as f64 * FIXED_DT), FIXED_DT);
            if step % 36 == 35 {
                let r = samples.next().expect("sample");
                near(a, n(&r["a"]), "pendulum a");
                near(p.v, n(&r["v"]), "pendulum v");
            }
        }
    }
}

#[test]
fn sequences_and_curves() {
    let m = &reference()["motion"];
    let names: Vec<(String, f64)> = arr(&m["sequence"]["steps"]).iter().map(|s| (s[0].as_str().expect("name").to_string(), n(&s[1]))).collect();
    let steps: Vec<(&str, f64)> = names.iter().map(|(a, b)| (a.as_str(), *b)).collect();
    for s in arr(&m["sequence"]["samples"]) {
        let got = motion::sequence(&steps, n(&s["t"]));
        match (&s["v"], got) {
            (Value::Null, None) => {}
            (v, Some(g)) => {
                assert_eq!(v["from"], g.from);
                assert_eq!(v["to"], g.to);
                near(n(&v["u"]), g.u, "sequence u");
            }
            (v, g) => panic!("sequence mismatch {v:?} vs {g:?}"),
        }
    }
    for c in arr(&m["curve"]) {
        let keys: Vec<[f64; 2]> = arr(&c["keys"]).iter().map(v2).collect();
        let curve = Curve::new(&keys, n(&c["period"]));
        for s in arr(&c["samples"]) {
            near(curve.at(n(&s["x"])), n(&s["v"]), "curve");
        }
    }
}

fn kind(s: &str) -> GaitKind {
    match s {
        "walk" => GaitKind::Walk,
        "shuffle" => GaitKind::Shuffle,
        "run" => GaitKind::Run,
        other => panic!("kind {other}"),
    }
}

#[test]
fn gait_matches_the_original() {
    let d = reference();
    for c in arr(&d["gait"]["cases"]) {
        let o = &c["options"];
        let k = kind(o["kind"].as_str().expect("kind"));
        let params = Params {
            period: n(&o["period"]),
            duty: n(&o["duty"]),
            stride: n(&o["stride"]),
            lift: n(&o["lift"]),
            heel_off: n(&o["heelOff"]),
            heel_kick: n(&o["heelKick"]),
            thigh: n(&o["thigh"]),
            shin: n(&o["shin"]),
            ankle_y: n(&o["ankleY"]),
            ground: n(&o["ground"]),
            toe: n(&o["toe"]),
        };
        let g = Gait::with_params(k, params);
        near(g.speed, n(&c["speed"]), "speed");
        for p in arr(&c["poses"]) {
            let got = g.pose(n(&p["phase"]), n(&p["go"]));
            let w = format!("{k:?} phase {} go {}", p["phase"], p["go"]);
            near2(got.hip, v2(&p["hip"]), &w);
            near(got.bob, n(&p["bob"]), &w);
            assert_eq!(got.front as u64, p["front"].as_u64().expect("front"), "{w} front");
            for (i, f) in arr(&p["feet"]).iter().enumerate() {
                near2(got.feet[i].ankle, v2(&f["ankle"]), &w);
                near2(got.feet[i].knee, v2(&f["knee"]), &w);
                near(got.feet[i].pitch, n(&f["pitch"]), &w);
                assert_eq!(got.feet[i].stance, f["stance"].as_bool().expect("stance"), "{w} stance");
            }
        }
    }
}

#[test]
fn presets_match_the_original() {
    let d = reference();
    for (name, k) in [("walk", GaitKind::Walk), ("shuffle", GaitKind::Shuffle), ("run", GaitKind::Run)] {
        let o = &d["gait"]["presets"][name];
        let p = Params::preset(k);
        near(p.period, n(&o["period"]), name);
        near(p.duty, n(&o["duty"]), name);
        near(p.stride, n(&o["stride"]), name);
        near(p.lift, n(&o["lift"]), name);
        near(p.heel_off, n(&o["heelOff"]), name);
        near(p.heel_kick, n(&o["heelKick"]), name);
        near(p.thigh, n(&o["thigh"]), name);
        near(p.shin, n(&o["shin"]), name);
        near(p.ankle_y, n(&o["ankleY"]), name);
        near(p.ground, n(&o["ground"]), name);
        near(p.toe, n(&o["toe"]), name);
    }
}

/// Plan L1: "the foot on the ground moves at the travel speed" (independent of the reference).
#[test]
fn planted_foot_speed_equals_travel_speed() {
    for k in [GaitKind::Walk, GaitKind::Shuffle, GaitKind::Run] {
        let g = Gait::new(k);
        let d = 1.0 / 256.0;
        let mut checked = 0;
        for i in 0..256 {
            let ph = f64::from(i) * d;
            let (a, b) = (g.pose(ph, 1.0), g.pose(ph + d, 1.0));
            let u = ph % 1.0;
            if u + d < g.params.duty - 0.14 {
                let v = (b.feet[0].ankle[0] - a.feet[0].ankle[0]) / (d * g.params.period);
                assert!((v + g.speed).abs() < 1e-6, "{k:?} planted foot {v} vs {}", -g.speed);
                checked += 1;
            }
        }
        assert!(checked > 20);
    }
}

fn ramp_of(name: &str) -> Ramp {
    match name {
        "SKY_TOP" => daynight::SKY_TOP,
        "SKY_BOTTOM" => daynight::SKY_BOTTOM,
        "PAPERS" => daynight::PAPERS,
        other => panic!("ramp {other}"),
    }
}

#[test]
fn daynight_matches_the_original() {
    let d = &reference()["daynight"];
    for p in arr(&d["palettes"]) {
        let got = daynight::palette(n(&p["tau"]));
        let w = format!("palette {}", p["tau"]);
        near3(got.top, v3(&p["top"]), &w);
        near3(got.bottom, v3(&p["bottom"]), &w);
        near3(got.paper, v3(&p["paper"]), &w);
        near3(got.ink, v3(&p["ink"]), &w);
        near(got.ink_t, n(&p["inkT"]), &w);
        near(got.lamp, n(&p["lamp"]), &w);
        near(got.night, n(&p["night"]), &w);
        near(got.sunset, n(&p["sunset"]), &w);
    }
    for r in arr(&d["ramps"]) {
        let keys = ramp_of(r["name"].as_str().expect("name"));
        for s in arr(&r["samples"]) {
            near3(daynight::ramp(keys, n(&s["u"])), v3(&s["v"]), "ramp");
        }
    }
    for t in arr(&d["nightTints"]) {
        let p = daynight::palette(n(&t["tau"]));
        assert_eq!(daynight::night_tint(t["colour"].as_str().expect("c"), &p, n(&t["amount"])), t["v"].as_str().expect("v"));
    }
    for t in arr(&d["colour"]["toRGB"]) {
        near3(daynight::to_rgb(t["hex"].as_str().expect("hex")).expect("hex ok"), v3(&t["v"]), "toRGB");
    }
    for t in arr(&d["colour"]["rgb"]) {
        assert_eq!(daynight::rgb(v3(&t["c"])), t["v"].as_str().expect("v"));
    }
    for t in arr(&d["colour"]["mix"]) {
        near3(daynight::mix(v3(&t["a"]), v3(&t["b"]), n(&t["t"])), v3(&t["v"]), "mix");
    }
}

#[test]
fn ink_matches_the_original() {
    let d = &reference()["ink"];
    assert_eq!(ink::PEN, n(&d["constants"]["PEN"]));
    assert_eq!(ink::PAPER, d["constants"]["PAPER"].as_str().expect("s"));
    assert_eq!(ink::INK_DAY, d["constants"]["INK_DAY"].as_str().expect("s"));
    assert_eq!(ink::INK, d["constants"]["INK"].as_str().expect("s"));
    for j in arr(&d["joints"]) {
        let got = ink::joint(v2(&j["a"]), v2(&j["b"]), n(&j["l1"]), n(&j["l2"]), j["bend"].as_i64().expect("bend") as i32);
        near2(got, v2(&j["v"]), "joint");
    }
    for h in arr(&d["hangs"]) {
        near2(ink::hang(v2(&h["from"]), n(&h["len"]), n(&h["deg"])), v2(&h["v"]), "hang");
    }
    for t in arr(&d["toScene"]) {
        near2(ink::to_scene(n(&t["x"]), n(&t["y"]), n(&t["dir"]), n(&t["lx"]), n(&t["ly"]), n(&t["s"])), v2(&t["v"]), "toScene");
    }
    for p in arr(&d["places"]) {
        assert_eq!(ink::place(n(&p["x"]), n(&p["y"]), n(&p["dir"]), n(&p["s"])), p["transform"].as_str().expect("t"));
    }
    for l in arr(&d["limbs"]) {
        let js: Vec<[f64; 2]> = arr(&l["joints"]).iter().map(v2).collect();
        let gap = if l["endGap"].is_null() { [0.4, 0.9] } else { v2(&l["endGap"]) };
        let got = ink::limb(n(&l["width"]), &js, gap, ink::PEN);
        let want: Vec<&str> = arr(&l["paths"]).iter().map(|p| p.as_str().expect("path")).collect();
        assert_eq!(got.fill, want[0], "limb fill");
        assert_eq!(got.a, want[1], "limb a");
        assert_eq!(got.b, want[2], "limb b");
    }
    for s in arr(&d["shoes"]) {
        assert_eq!(ink::shoe(v2(&s["ankle"]), n(&s["toe"])), s["d"].as_str().expect("d"));
    }
    for t in arr(&d["fmt"]) {
        assert_eq!(ink::f(n(&t["n"])), t["f"].as_str().expect("f"));
    }
    for t in arr(&d["pts"]) {
        assert_eq!(ink::pt(v2(&t["p"])), t["v"].as_str().expect("v"));
    }
}

#[test]
fn to_fixed_edge_cases() {
    // exact ties round away from zero, like JS toFixed
    assert_eq!(ink::f(0.125), "0.13");
    assert_eq!(ink::f(-0.125), "-0.13");
    assert_eq!(ink::f(2.5), "2.50");
    assert_eq!(ink::f(1.005), "1.00"); // 1.005 is 1.00499999999999989...
    assert_eq!(ink::f(9.995), "9.99"); // 9.9949999999999992...
    assert_eq!(ink::f(99.999), "100.00");
    assert_eq!(ink::f(-0.001), "0.00");
    assert_eq!(ink::f(-0.0), "0.00");
    assert_eq!(ink::f(1234.5678), "1234.57");
    assert_eq!(ink::f(f64::NAN), "NaN");
}

/// Never crash (R2): hostile numbers give non-finite output at worst.
#[test]
fn hostile_input_does_not_panic() {
    let bad = [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 0.0, -1.0, 1e300];
    for &x in &bad {
        let g = Gait::new(GaitKind::Walk);
        let _ = g.pose(x, x);
        let _ = Gait::with_params(GaitKind::Run, Params { period: 0.0, duty: x, ..Params::preset(GaitKind::Run) }).pose(x, 1.0);
        let _ = daynight::palette(x);
        let _ = ink::limb(x, &[[x, x], [x, x]], [x, x], x);
        let _ = ink::limb(1.0, &[], [0.0, 0.0], 1.0);
        let _ = ink::limb(1.0, &[[0.0, 0.0]], [0.0, 0.0], 1.0);
        let _ = ink::shoe([x, x], x);
        let _ = ink::f(x);
        let _ = Curve::new(&[[0.0, 1.0], [1.0, 2.0]], x).at(x);
        let _ = Curve::new(&[], 1.0).at(0.5);
        let _ = Curve::new(&[[0.0, 1.0]], 1.0).at(0.5);
        let _ = motion::sequence(&[], x);
        let _ = motion::sequence(&[("a", x)], x);
    }
    assert_eq!(daynight::to_rgb("#12"), None);
    assert_eq!(daynight::to_rgb("#ééé"), None);
    assert_eq!(daynight::to_rgb("123456"), None);
    assert_eq!(daynight::night_tint("rot", &daynight::palette(0.0), 0.5), "rot");
    assert_eq!(daynight::rgb(daynight::ramp(&[], 0.3)), "rgb(0,0,0)");
}
