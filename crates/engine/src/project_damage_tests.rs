//! Damaged and hostile project files (CFA4-OPENSHOT-ELEMZES-002, OSR-5): opening one is an error or a
//! repaired project, never a panic, and a failed open leaves the open project as it was. The files
//! are made from the demo project by truncation, byte flips and number substitution, all
//! deterministic (a fixed generator, no clock).

use cfa4_format::{decode, encode};
use serde_json::{Value, json};

use crate::Session;

fn demo_bytes() -> Vec<u8> {
    let mut s = Session::default();
    s.execute("file.openDemoProject", json!({})).unwrap();
    encode(&s.project, false)
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
}

/// What a loaded project may be asked right away: its sequences' own checks and durations.
fn use_loaded(bytes: &[u8]) -> bool {
    let Ok(loaded) = decode(bytes) else { return false };
    for item in loaded.project.items.values() {
        if let cfa4_project::ItemKind::Sequence(q) = &item.kind {
            let _ = q.check();
            let _ = q.duration();
        }
    }
    true
}

#[test]
fn truncated_project_files_are_errors() {
    let b = demo_bytes();
    let step = (b.len() / 300).max(1);
    let mut refused = 0;
    for n in (0..b.len()).step_by(step) {
        if decode(&b[..n]).is_err() {
            refused += 1;
        }
    }
    // a JSON document cut anywhere before its end is never valid
    assert_eq!(refused, (0..b.len()).step_by(step).count());
}

#[test]
fn flipped_bytes_never_panic() {
    let b = demo_bytes();
    let mut g = Rng(0x9E37_79B9_7F4A_7C15);
    let (mut ok, mut err) = (0, 0);
    for _ in 0..600 {
        let mut c = b.clone();
        for _ in 0..1 + g.next() % 3 {
            let i = (g.next() as usize) % c.len();
            c[i] = (g.next() & 0xFF) as u8;
        }
        if use_loaded(&c) {
            ok += 1;
        } else {
            err += 1;
        }
    }
    println!("flipped bytes: {ok} loaded, {err} refused");
}

fn numbers(v: &Value, path: &mut Vec<String>, out: &mut Vec<Vec<String>>) {
    match v {
        Value::Number(_) => out.push(path.clone()),
        Value::Array(a) => {
            for (i, x) in a.iter().enumerate() {
                path.push(i.to_string());
                numbers(x, path, out);
                path.pop();
            }
        }
        Value::Object(m) => {
            for (k, x) in m {
                path.push(k.clone());
                numbers(x, path, out);
                path.pop();
            }
        }
        _ => {}
    }
}

fn set(v: &mut Value, path: &[String], to: Value) {
    let Some((head, rest)) = path.split_first() else {
        *v = to;
        return;
    };
    let next = match v {
        Value::Array(a) => head.parse::<usize>().ok().and_then(|i| a.get_mut(i)),
        Value::Object(m) => m.get_mut(head),
        _ => None,
    };
    if let Some(n) = next {
        set(n, rest, to);
    }
}

#[test]
fn hostile_numbers_never_panic() {
    let b = demo_bytes();
    let doc: Value = serde_json::from_slice(&b).unwrap();
    let mut paths = Vec::new();
    numbers(&doc, &mut Vec::new(), &mut paths);
    let step = (paths.len() / 250).max(1);
    let hostile = [json!(i64::MAX), json!(i64::MIN), json!(-1), json!(0), json!(u64::MAX), json!(1.0e308), json!(-1.0e308), json!(1.0e-300)];
    let (mut ok, mut err) = (0, 0);
    for path in paths.iter().step_by(step) {
        for h in &hostile {
            let mut d = doc.clone();
            set(&mut d, path, h.clone());
            let bytes = serde_json::to_vec(&d).unwrap();
            if use_loaded(&bytes) {
                ok += 1;
            } else {
                err += 1;
            }
        }
    }
    println!("hostile numbers: {} places, {ok} loaded, {err} refused", paths.len().div_ceil(step));
}

#[test]
fn deeply_nested_and_oversize_files_are_errors() {
    let deep = format!("{}{}", "[".repeat(100_000), "]".repeat(100_000));
    assert!(decode(deep.as_bytes()).is_err());
    let deep_obj = format!("{}1{}", "{\"a\":".repeat(50_000), "}".repeat(50_000));
    assert!(decode(deep_obj.as_bytes()).is_err());
    assert!(decode(b"").is_err());
    assert!(decode(b"\xFF\xFE\x00\x00").is_err());
    assert!(decode(&vec![b' '; 4_000_000]).is_err());
}

#[test]
fn a_failed_open_leaves_the_open_project_as_it_was() {
    let mut s = Session::default();
    s.execute("file.openDemoProject", json!({})).unwrap();
    let before = s.project.to_json();
    let dir = std::env::temp_dir().join(format!("fc-damage-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let b = demo_bytes();
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("empty.fcproj", vec![]),
        ("half.fcproj", b[..b.len() / 2].to_vec()),
        ("binary.fcproj", (0..=255u8).collect()),
        ("array.fcproj", b"[1,2,3]".to_vec()),
    ];
    for (name, bytes) in cases {
        let p = dir.join(name);
        std::fs::write(&p, bytes).unwrap();
        assert!(s.execute("file.open", json!({"path": p.to_string_lossy()})).is_err(), "{name} opened");
        assert_eq!(s.project.to_json(), before, "{name} changed the open project");
    }
    let missing = dir.join("missing.fcproj");
    assert!(s.execute("file.open", json!({"path": missing.to_string_lossy()})).is_err());
    assert!(s.execute("file.open", json!({"path": 5})).is_err());
    assert_eq!(s.project.to_json(), before);
    let _ = std::fs::remove_dir_all(&dir);
}
