//! OSR-6/OSR-5 (CFA4-OPENSHOT-ELEMZES-002): a damaged project file ends in an error or a repaired
//! project, never in a panic or a stack overflow (R2.4, R2.6).

use cfa4_format::{decode, encode};

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name)).unwrap()
}

/// Every file here is read and judged: `Ok` or `Err`, both fine, as long as `decode` comes back.
fn survives(bytes: &[u8]) {
    let _ = decode(bytes);
}

fn samples() -> Vec<(String, Vec<u8>)> {
    let mut v = vec![("current".to_string(), encode(&cfa4_project::Project::new("hostile"), false))];
    for n in ["v1-minimal.fcproj", "v1-edit.fcproj"] {
        v.push((n.to_string(), fixture(n)));
    }
    v
}

#[test]
fn a_file_cut_at_any_length_is_an_error_or_a_project_not_a_panic() {
    for (name, b) in samples() {
        for len in 0..b.len().min(4096) {
            survives(&b[..len]);
        }
        // and at 64 spread-out lengths of a longer file
        for i in 0..64 {
            survives(&b[..b.len() * i / 64]);
        }
        eprintln!("{name}: {} bytes cut at many lengths, no panic", b.len());
    }
}

#[test]
fn a_file_with_flipped_bytes_never_panics() {
    let mut x = 0x2545_F491_4F6C_DD1Du64;
    let mut next = move || {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        x
    };
    for (_, b) in samples() {
        for _ in 0..1500 {
            let mut c = b.clone();
            for _ in 0..=(next() % 4) {
                let i = (next() as usize) % c.len().max(1);
                if let Some(p) = c.get_mut(i) {
                    *p = next() as u8;
                }
            }
            survives(&c);
        }
    }
}

#[test]
fn absurd_shapes_are_refused_without_exhausting_stack_or_memory() {
    survives(b"");
    survives(b"\0\0\0\0");
    survives(&vec![b'['; 200_000]);
    let mut deep = vec![b'['; 100_000];
    deep.extend(std::iter::repeat_n(b']', 100_000));
    survives(&deep);
    survives(format!("{{\"format\":\"cfa4\",\"schema_version\":{},\"project\":{}", u64::MAX, "{".repeat(50_000)).as_bytes());
    survives(br#"{"format":"cfa4","schema_version":-1,"project":null}"#);
    survives(br#"{"format":"cfa4","schema_version":1e999,"project":[]}"#);
    // a huge number of tiny items is bounded by the file size limit, not by memory: 64 MiB of commas
    survives(&vec![b','; 64 << 20]);
}
