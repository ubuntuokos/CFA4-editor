//! P3a: the worker runs confined (Landlock + seccomp through `cfa4-texture-launch`): it reads only the granted
//! files, writes only into the staging directory, has no network and starts no other program. Cases skip (and say
//! so) on a kernel without Landlock or seccomp, and the real-`ktx` cases skip when `CFA4_KTX` names no worker.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use cfa4_texture_host::{Codec, ColorSpace, EncodeParams, Error, Staging, Worker};

const LAUNCHER: &str = env!("CARGO_BIN_EXE_cfa4-texture-launch");

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("cfa4-texture-host-conf-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn cannot_confine(text: &str) -> bool {
    text.contains("cannot confine")
}

#[test]
fn launcher_without_arguments_is_an_error_not_a_panic() {
    let out = std::process::Command::new(LAUNCHER).output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stdout).contains("error"));
}

#[test]
fn launcher_needs_exactly_one_staging_directory_and_an_absolute_worker() {
    for args in [
        vec!["--", "/bin/true"],
        vec!["--write", "/tmp", "--write", "/var/tmp", "--", "/bin/true"],
        vec!["--write", "/tmp", "--", "true"],
        vec!["--write", "/tmp"],
        vec!["--bogus"],
    ] {
        let out = std::process::Command::new(LAUNCHER).args(&args).output().unwrap();
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert!(String::from_utf8_lossy(&out.stdout).contains("error"), "{args:?}");
    }
}

/// A fake worker (shell) that reports what it could do.
#[test]
fn confined_worker_reads_only_grants_writes_only_staging_and_has_no_network_or_exec() {
    let d = dir("probe");
    let staging = d.join("staging");
    fs::create_dir_all(&staging).unwrap();
    let (granted, secret, outside) = (d.join("granted.png"), d.join("secret.txt"), d.join("outside"));
    fs::write(&granted, b"x\n").unwrap();
    fs::write(&secret, b"s\n").unwrap();
    fs::create_dir_all(&outside).unwrap();
    let script = d.join("probe.sh");
    let body = format!(
        r#"#!/bin/bash
r=ok; read -r _ < "$1" 2>/dev/null || r=granted_read_failed
s=blocked; read -r _ < '{secret}' 2>/dev/null && s=LEAKED
w=ok; echo data > '{staging}/out.ktx2' 2>/dev/null || w=staging_write_failed
o=blocked; echo data > '{outside}/leak' 2>/dev/null && o=WROTE_OUTSIDE
n=blocked; (exec 3<>/dev/tcp/127.0.0.1/9) 2>/dev/null && n=NETWORK
x=blocked; /usr/bin/id >/dev/null 2>&1 && x=EXEC
echo "{{\"probe\":\"$r $s $w $o $n $x\"}}"
"#,
        secret = secret.display(),
        staging = staging.display(),
        outside = outside.display()
    );
    fs::write(&script, body).unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    let out = std::process::Command::new(LAUNCHER)
        .args(["--read".as_ref(), granted.as_os_str(), "--write".as_ref(), staging.as_os_str(), "--exec-unused".as_ref()])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2), "an unknown option is refused");
    let out = std::process::Command::new(LAUNCHER)
        .args([
            "--read".as_ref(),
            granted.as_os_str(),
            "--write".as_ref(),
            staging.as_os_str(),
            "--exec".as_ref(),
            "/bin/bash".as_ref(),
            "--".as_ref(),
            script.as_os_str(),
            granted.as_os_str(),
        ])
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    if cannot_confine(&text) {
        eprintln!("SKIP: {text}");
        return;
    }
    assert!(text.contains(r#""probe":"ok blocked ok blocked blocked blocked""#), "{text}");
    assert!(staging.join("out.ktx2").is_file());
    assert!(!outside.join("leak").exists());
}

/// A real `ktx` (`CFA4_KTX`) behind the launcher: encode, validate, transcode, and a hostile input.
fn real_worker() -> Option<Worker> {
    let exe = std::env::var_os(cfa4_texture_host::WORKER_ENV).map(PathBuf::from).filter(|p| p.is_file())?;
    Some(Worker::at(exe).with_launcher(LAUNCHER).with_timeout(Duration::from_secs(120)))
}

fn crc32(data: &[u8]) -> u32 {
    let mut c = 0xffff_ffffu32;
    for &b in data {
        c ^= u32::from(b);
        for _ in 0..8 {
            c = if c & 1 == 1 { 0xedb8_8320 ^ (c >> 1) } else { c >> 1 };
        }
    }
    !c
}

fn chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut v = (data.len() as u32).to_be_bytes().to_vec();
    let body: Vec<u8> = kind.iter().chain(data).copied().collect();
    v.extend(&body);
    v.extend(crc32(&body).to_be_bytes());
    v
}

/// A small RGB PNG written with stored (uncompressed) deflate blocks: no compression library needed.
fn png(w: u32, h: u32) -> Vec<u8> {
    let mut raw = Vec::new();
    for y in 0..h {
        raw.push(0);
        for x in 0..w {
            raw.extend([(x * 16) as u8, (y * 16) as u8, ((x ^ y) * 8) as u8]);
        }
    }
    let mut z = vec![0x78, 0x01];
    let mut chunks = raw.chunks(60_000).peekable();
    while let Some(c) = chunks.next() {
        z.push(u8::from(chunks.peek().is_none()));
        z.extend((c.len() as u16).to_le_bytes());
        z.extend((!(c.len() as u16)).to_le_bytes());
        z.extend(c);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &x in &raw {
        a = (a + u32::from(x)) % 65521;
        b = (b + a) % 65521;
    }
    z.extend(((b << 16) | a).to_be_bytes());
    let mut ihdr = w.to_be_bytes().to_vec();
    ihdr.extend(h.to_be_bytes());
    ihdr.extend([8, 2, 0, 0, 0]);
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    out.extend(chunk(b"IHDR", &ihdr));
    out.extend(chunk(b"IDAT", &z));
    out.extend(chunk(b"IEND", &[]));
    out
}

fn unsupported(e: &Error) -> bool {
    matches!(e, Error::Failed { message, .. } if cannot_confine(message))
}

fn srgb_uastc() -> EncodeParams {
    EncodeParams { channels: 3, color_space: ColorSpace::Srgb, codec: Codec::Uastc { quality: 1, zstd: Some(5) }, mipmaps: true }
}

#[test]
fn real_ktx_encodes_validates_and_transcodes_confined() {
    let Some(w) = real_worker() else {
        eprintln!("SKIP: CFA4_KTX is not set");
        return;
    };
    let d = dir("real");
    let st = Staging::new({
        let s = d.join("staging");
        fs::create_dir_all(&s).unwrap();
        s
    })
    .unwrap();
    let src = d.join("in.png");
    fs::write(&src, png(16, 16)).unwrap();
    let uastc = match w.encode(&src, &st, "u.ktx2", &srgb_uastc()) {
        Err(e) if unsupported(&e) => {
            eprintln!("SKIP: {e}");
            return;
        }
        r => r.unwrap(),
    };
    assert!(uastc.bytes > 0 && uastc.sha256.len() == 64);
    let v = w.validate(&uastc.path, &st).unwrap();
    assert!(v.valid, "{:?}", v.messages);
    let bc7 = w.transcode(&uastc.path, &st, "u-bc7.ktx2", cfa4_texture_host::BcTarget::Bc7).unwrap();
    assert!(w.validate(&bc7.path, &st).unwrap().valid);
    assert_ne!(uastc.sha256, bc7.sha256);
    // the same input and parameters give the same bytes (the cache key depends on it)
    let again = w.encode(&src, &st, "u2.ktx2", &srgb_uastc()).unwrap();
    assert_eq!(again.sha256, uastc.sha256);
    // ETC1S and ASTC
    let etc = w.encode(&src, &st, "e.ktx2", &EncodeParams { codec: Codec::Etc1s { clevel: 1, qlevel: 64 }, ..srgb_uastc() }).unwrap();
    assert!(w.validate(&etc.path, &st).unwrap().valid);
    let astc = w
        .encode(
            &src,
            &st,
            "a.ktx2",
            &EncodeParams { codec: Codec::Astc { block: cfa4_texture_host::AstcBlock::B4x4, quality: cfa4_texture_host::AstcQuality::Fast }, ..srgb_uastc() },
        )
        .unwrap();
    assert!(w.validate(&astc.path, &st).unwrap().valid);
    // every codec decodes to a PNG file in the staging directory (the quality step reads it)
    for (name, art) in [("u", &uastc), ("e", &etc), ("a", &astc)] {
        let out = w.extract_png(&art.path, &st, &format!("{name}.decoded.png")).unwrap();
        let bytes = fs::read(&out.path).unwrap();
        assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"), "{name}: not a PNG");
        assert_eq!(out.bytes, u64::try_from(bytes.len()).unwrap());
        // a second extract to the same name is refused, not overwritten
        assert!(w.extract_png(&art.path, &st, &format!("{name}.decoded.png")).is_err());
    }
    // a file that is not KTX2 fails without leaving an output
    let junk = st.dir().join("junk.ktx2");
    fs::write(&junk, b"not a ktx2 file").unwrap();
    assert!(w.extract_png(&junk, &st, "junk.decoded.png").is_err());
    assert!(!st.dir().join("junk.decoded.png").exists());
    assert!(w.version(&st).unwrap().contains("4.4.2"));
}

#[test]
fn real_ktx_refuses_hostile_input_without_leaving_output() {
    let Some(w) = real_worker() else { return };
    let d = dir("hostile");
    let st = Staging::new({
        let s = d.join("staging");
        fs::create_dir_all(&s).unwrap();
        s
    })
    .unwrap();
    let good = png(16, 16);
    let cases: [(&str, Vec<u8>); 4] = [
        ("garbage", b"this is not an image".to_vec()),
        ("empty", Vec::new()),
        ("truncated", good.get(..good.len() / 2).unwrap_or_default().to_vec()),
        ("signature-only", b"\x89PNG\r\n\x1a\n".to_vec()),
    ];
    for (name, bytes) in cases {
        let f = d.join(format!("{name}.png"));
        fs::write(&f, bytes).unwrap();
        match w.encode(&f, &st, &format!("{name}.ktx2"), &srgb_uastc()) {
            Err(e) if unsupported(&e) => {
                eprintln!("SKIP: {e}");
                return;
            }
            Err(Error::Failed { .. }) => {}
            other => panic!("{name}: {other:?}"),
        }
        assert!(!Path::new(&st.dir().join(format!("{name}.ktx2"))).exists(), "{name}");
    }
}

#[test]
fn real_ktx_fails_cleanly_under_a_tiny_memory_limit() {
    let Some(w) = real_worker() else { return };
    let d = dir("mem");
    let st = Staging::new({
        let s = d.join("staging");
        fs::create_dir_all(&s).unwrap();
        s
    })
    .unwrap();
    let src = d.join("in.png");
    fs::write(&src, png(1024, 1024)).unwrap();
    // the limit is inherited through the launcher: a 1 K texture does not fit in 24 MiB of address space (measured:
    // it needs between 32 and 64), which is an error value, not a crash of the host
    let e = w.clone().with_memory_limit_mb(24).encode(&src, &st, "a.ktx2", &srgb_uastc()).unwrap_err();
    assert!(matches!(e, Error::Failed { .. } | Error::WorkerDied(_)), "{e:?}");
    assert!(!st.dir().join("a.ktx2").exists());
    // and the default is enough for a normal file
    assert!(w.encode(&src, &st, "b.ktx2", &srgb_uastc()).is_ok());
}
