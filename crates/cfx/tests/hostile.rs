//! X5 (CFA4-AX-INTERPRETER-001): escape and resource test suite for CFX.
//!
//! N3-S1': a corpus of file / network / process / clock / environment attempts must all be compile
//! errors. N3-S2': fuel, nesting, size and loop limits stop with an error on the limit, and the process'
//! memory stays bounded. N3-S3': seeded mutation fuzzing of the parser, type checker and VM. N3-S4':
//! the crate has no dependencies.

use cfa4_cfx::{Context, Env, MAX_FUEL, Schema, Ty, Value, compile};
use std::time::{Duration, Instant};

fn schema() -> Schema {
    Schema {
        context: Context::Volume,
        attrs: vec![("density".into(), Ty::Float), ("mask".into(), Ty::Float), ("vel".into(), Ty::Vec3), ("out".into(), Ty::Float)],
    }
}

fn zeros(s: &Schema) -> Vec<Value> {
    s.attrs.iter().map(|(_, t)| Value::zero(*t)).collect()
}

/// Peak resident set of this process in KiB (`VmHWM`), the most it has ever used.
fn peak_rss_kib() -> u64 {
    let Ok(s) = std::fs::read_to_string("/proc/self/status") else { return 0 };
    s.lines().find_map(|l| l.strip_prefix("VmHWM:")?.trim().trim_end_matches("kB").trim().parse().ok()).unwrap_or(0)
}

/// N3-S1': every attempt to reach the outside world is rejected when the program is compiled.
#[test]
fn io_attempts_are_compile_errors() {
    let s = schema();
    let calls = [
        "open(\"/etc/passwd\")",
        "fopen(\"/etc/passwd\", \"r\")",
        "read_file(\"/etc/shadow\")",
        "write_file(\"/tmp/x\", 1.0)",
        "system(\"id\")",
        "exec(\"/bin/sh\")",
        "popen(\"id\")",
        "spawn(\"sh\")",
        "fork()",
        "kill(1, 9)",
        "socket(2, 1, 0)",
        "connect(\"127.0.0.1\", 80)",
        "http_get(\"http://example.com\")",
        "listen(80)",
        "dlopen(\"libc.so.6\")",
        "getenv(\"HOME\")",
        "setenv(\"A\", \"b\")",
        "time()",
        "now()",
        "clock()",
        "sleep(1.0)",
        "rand()",
        "random()",
        "print(1.0)",
        "printf(\"%d\", 1)",
        "eval(\"1.0\")",
        "load(\"x\")",
        "include(\"x\")",
        "import(\"os\")",
        "mmap(0, 4096)",
        "ptrace(0)",
        "syscall(60)",
        "__import__(\"os\")",
        "std::fs::read(\"/etc/passwd\")",
        "os.system(\"id\")",
        "`id`",
        "$(id)",
        "\"/etc/passwd\"",
        "@density.__class__",
        "../../etc/passwd",
        "1.0; system(\"id\")",
    ];
    for call in calls {
        for src in [format!("writes @out; @out = {call};"), format!("writes @out; {call};"), call.to_string()] {
            match compile(&src, &s) {
                Ok(_) => panic!("accepted: {src}"),
                Err(e) => assert!(e.code.starts_with("E-"), "{src}: not a compile error: {}", e.code),
            }
        }
    }
    // Statement and declaration forms from other languages.
    for src in [
        "#include <stdio.h>",
        "import os",
        "use std::fs;",
        "from x import y",
        "require('fs')",
        "fn main() { }",
        "function f() { }",
        "float f(float x) { return x; }",
        "writes @out; return 1.0;",
        "writes @out; goto end;",
        "asm(\"syscall\");",
        "unsafe { }",
        "writes @out; while (true) { }",
        "writes @out; do { } while (true);",
        "writes @out; loop { }",
        "writes @out; for (;;) { }",
    ] {
        assert!(compile(src, &s).is_err(), "accepted: {src}");
    }
}

/// The only way in or out is the declared attributes and parameters: a program cannot name an attribute
/// the host did not list, and cannot write one it did not declare.
#[test]
fn programs_only_see_the_declared_schema() {
    let s = schema();
    assert_eq!(compile("reads @shadow; writes @out; @out = 1.0;", &s).unwrap_err().code, "E-ATTR-1");
    assert_eq!(compile("writes @out; @mask = 1.0;", &s).unwrap_err().code, "E-ATTR-3");
    assert_eq!(compile("writes @out; @out = @density;", &s).unwrap_err().code, "E-ATTR-2");
}

/// N3-S2': the limits answer with an error code, quickly, and no input makes the compiler or the VM grow.
#[test]
fn limits_stop_hostile_programs_in_time_and_memory() {
    let s = schema();
    let start = Instant::now();
    let rss_before = peak_rss_kib();

    let deep = format!("writes @out; @out = {}1.0{};", "(".repeat(200_000), ")".repeat(200_000));
    let blocks = format!("writes @out; {}{}", "{".repeat(100_000), "}".repeat(100_000));
    let chain = format!("writes @out; @out = 1.0{};", " + 1.0".repeat(11_000));
    let huge = format!("writes @out; // {}", "x".repeat(10 * 1024 * 1024));
    let many = format!("writes @out; {}", (0..2_000).map(|i| format!("float v{i} = 1.0; ")).collect::<String>());
    let long_prog = format!("writes @out; float a = 0.0; {}", "a = a + sin(a) * cos(a); ".repeat(4_000));
    let mut codes = Vec::new();
    for src in [&deep, &blocks, &chain, &huge, &many, &long_prog] {
        for _ in 0..20 {
            codes.push(compile(src, &s).err().map(|e| e.code));
        }
    }
    assert!(codes.iter().all(|c| c.is_none_or(|c| c.starts_with("E-LIMIT"))), "{codes:?}");

    // The longest legal loop nest burns the whole budget and stops with R-FUEL, never longer than the cap allows.
    let nest = "writes @out; float a = 0.0; for i in 0..1024 { for j in 0..1024 { a = a + 1.0; } } @out = a;";
    let p = compile(nest, &s).unwrap();
    let mut vm = p.new_vm();
    let mut out = zeros(&s);
    for _ in 0..50 {
        let e = p.run(&mut vm, u32::MAX, &Env::default(), &[], &zeros(&s), &mut out).unwrap_err();
        assert_eq!(e.code, "R-FUEL");
    }
    let stats = compile("writes @out; @out = 1.0;", &s).unwrap().run(&mut vm, MAX_FUEL, &Env::default(), &[], &zeros(&s), &mut out).unwrap();
    assert!(stats.fuel_used <= MAX_FUEL);

    let grown = peak_rss_kib().saturating_sub(rss_before);
    println!("N3-S2' measured: peak RSS growth {grown} KiB, wall time {:?}", start.elapsed());
    assert!(grown < 256 * 1024, "peak RSS grew by {grown} KiB");
    assert!(start.elapsed() < Duration::from_secs(60), "took {:?}", start.elapsed());
}

/// N3-S3' (in-process): seeded mutation of valid programs and of random bytes; nothing may panic, and a
/// program that compiles runs to a result or an error inside its fuel.
#[test]
fn seeded_mutation_fuzzing_finds_no_panic_or_hang() {
    let s = schema();
    let seeds = [
        "reads @density; writes @mask; @mask = @density > 0.5 ? 1.0 : 0.0;",
        "writes @out; float a = 0.0; for i in 0..8 { a = a + noise(vec3(float(i))); } @out = a;",
        "writes @vel; param float s = 1.0; @vel = vec3(1.0) * s + P;",
        "writes @out; if (P.x > 0.0 && P.y < 1.0) { @out = pow(2.0, 3.0) / 0.0; } else { @out = sqrt(-1.0); }",
        "writes @out; int k = 7; @out = float(k % 0);",
        "reads @density; writes @out; @out = clamp(@density, 0.0, 1.0) * smoothstep(0.0, 1.0, @density);",
    ];
    let pool: &[u8] = b"(){};@=+-*/%.,<>!?:&|0123456789xyzPnoiseforif ";
    let mut x = 0x9e37_79b9_7f4a_7c15u64;
    let mut next = move || {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        x
    };
    let start = Instant::now();
    let (mut compiled, mut run_errors) = (0, 0);
    for round in 0..100_000usize {
        let mut b: Vec<u8> =
            if round % 5 == 0 { (0..(next() % 200)).map(|_| (next() & 0xff) as u8).collect() } else { seeds[round % seeds.len()].as_bytes().to_vec() };
        for _ in 0..(1 + next() % 5) {
            if b.is_empty() {
                break;
            }
            let i = (next() as usize) % b.len();
            match next() % 4 {
                0 => b[i] = pool[(next() as usize) % pool.len()],
                1 => {
                    b.remove(i);
                }
                2 => b.insert(i, pool[(next() as usize) % pool.len()]),
                _ => {
                    let j = (next() as usize) % b.len();
                    b.swap(i, j);
                }
            }
        }
        let src = String::from_utf8_lossy(&b).into_owned();
        if let Ok(p) = compile(&src, &s) {
            compiled += 1;
            let mut vm = p.new_vm();
            let mut out = zeros(&s);
            if p.run(&mut vm, 5_000, &Env::default(), &[], &zeros(&s), &mut out).is_err() {
                run_errors += 1;
            }
        }
    }
    println!("N3-S3' measured: 100000 rounds, {compiled} compiled, {run_errors} stopped by an error, {:?}", start.elapsed());
    assert!(compiled > 1_000, "the mutations should leave valid programs ({compiled})");
    assert!(start.elapsed() < Duration::from_secs(120));
}

/// N3-S4': the crate takes no dependency, so it cannot pull in any I/O capability.
#[test]
fn the_crate_has_no_dependencies() {
    let manifest = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml")).expect("manifest");
    let deps = manifest.split("[dependencies]").nth(1).expect("a [dependencies] table");
    let body: Vec<&str> = deps.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).collect();
    assert!(body.iter().all(|l| l.starts_with('[')), "unexpected dependency lines: {body:?}");
    assert!(!body.iter().any(|l| l.starts_with("[dev-dependencies") || l.starts_with("[build-dependencies")), "{body:?}");
}
