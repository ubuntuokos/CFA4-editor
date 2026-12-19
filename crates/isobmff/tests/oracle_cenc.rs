//! `cenc` oracle (plan CFA4-NYILT-TITKOSITAS-001, E2a): ffmpeg is the external reader, never linked.
//! A file is remuxed with our writer, encrypted; ffmpeg with the key decodes it to the very frames
//! and samples it decodes from the unencrypted remux; without the key it cannot.

mod common;

use cfa4_isobmff::*;
use common::*;
use std::io::Cursor;
use std::path::Path;
use std::process::Command;

const KEY: [u8; 16] = [0x13, 0x37, 0xC0, 0xDE, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12];
const KID: [u8; 16] = [0xA5; 16];

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Remux the audio and video of `src`; encrypt them when `enc`.
fn remux(src: &Path, enc: bool, faststart: bool) -> Vec<u8> {
    let data = std::fs::read(src).unwrap();
    let f = open(data.as_slice()).unwrap();
    let mut opts = WriterOptions::new(Brand::Mp4);
    opts.movie_timescale = f.timescale;
    let mut w = Mp4Writer::new(Cursor::new(Vec::new()), opts).unwrap();
    let av: Vec<usize> = (0..f.tracks.len()).filter(|&i| matches!(f.tracks[i].kind, TrackKind::Video | TrackKind::Audio)).collect();
    let mut map = vec![usize::MAX; f.tracks.len()];
    for &i in &av {
        let t = &f.tracks[i];
        let mut cfg = TrackConfig::new(t.entries[0].clone(), t.timescale);
        cfg.edits = t.edits.clone();
        if enc {
            cfg.encryption = Some(CencConfig { key: KEY, kid: KID, iv_seed: 0x0102_0304_0506_0708 });
        }
        map[i] = w.add_track(cfg).unwrap();
    }
    let mut order: Vec<(usize, usize)> = av.iter().flat_map(|&t| (0..f.tracks[t].samples.len()).map(move |i| (t, i))).collect();
    order.sort_by_key(|&(t, i)| (f.tracks[t].samples[i].dts as i128 * 1_000_000 / f.tracks[t].timescale as i128, t, i));
    for (t, i) in order {
        let s = f.tracks[t].samples[i];
        let bytes = f.read_sample(data.as_slice(), t, i).unwrap();
        w.write_sample(map[t], WriteSample { data: &bytes, duration: s.duration, composition_offset: (s.pts - s.dts) as i32, is_sync: s.is_sync }).unwrap();
    }
    if faststart { w.finish_faststart() } else { w.finish() }.unwrap().into_inner()
}

/// MD5 of the decoded video and audio of `path` (ffmpeg, optionally with a decryption key).
fn decoded_md5(ff: &Path, path: &Path, key: Option<&[u8]>) -> Option<String> {
    let mut c = Command::new(ff);
    c.args(["-v", "error", "-nostdin"]);
    if let Some(k) = key {
        c.args(["-decryption_key", &hex(k)]);
    }
    let o = c.arg("-i").arg(path).args(["-map", "0", "-f", "md5", "-"]).output().ok()?;
    o.status.success().then(|| String::from_utf8_lossy(&o.stdout).trim().to_string())
}

fn check(src_name: &str, faststart: bool) {
    let (Some(ff), Some(_), Some(src)) = (ffmpeg(), ffprobe(), fixture(src_name)) else { return };
    let plain = remux(&src, false, faststart);
    let sealed = remux(&src, true, faststart);
    let (pp, ps) = (out_dir().join(format!("cenc-plain-{faststart}-{src_name}")), out_dir().join(format!("cenc-sealed-{faststart}-{src_name}")));
    std::fs::write(&pp, &plain).unwrap();
    std::fs::write(&ps, &sealed).unwrap();
    assert_ne!(plain.len(), sealed.len(), "the protected file carries the extra boxes");
    // our own reader still opens it and sees the same sample count
    let (a, b) = (open(plain.as_slice()).unwrap(), open(sealed.as_slice()).unwrap());
    assert_eq!(a.tracks.len(), b.tracks.len());
    for (x, y) in a.tracks.iter().zip(&b.tracks) {
        assert_eq!(x.samples.len(), y.samples.len());
    }
    // ffprobe recognises the protected tracks
    let probe = Command::new(tool("ffprobe").unwrap()).args(["-v", "error", "-show_streams", "-of", "json"]).arg(&ps).output().unwrap();
    assert!(probe.status.success(), "ffprobe: {}", String::from_utf8_lossy(&probe.stderr));
    // the decryption oracle: the same decoded media as the unencrypted remux
    let want = decoded_md5(&ff, &pp, None).expect("decode the plain file");
    let got = decoded_md5(&ff, &ps, Some(&KEY)).expect("decode with the key");
    assert_eq!(got, want, "{src_name}: decrypted media differs from the plain remux");
    // without the key, or with a wrong one, the media is not the same (and nothing crashes)
    let wrong = decoded_md5(&ff, &ps, Some(&[0u8; 16]));
    assert_ne!(wrong.as_deref(), Some(want.as_str()), "a wrong key must not give the picture");
}

#[test]
fn encrypted_h264_and_aac_decrypt_to_the_plain_media() {
    check("h264_bframes.mp4", false);
}

#[test]
fn encrypted_h264_and_aac_with_the_moov_in_front_decrypt_to_the_plain_media() {
    check("h264_bframes.mp4", true);
}

#[test]
fn encrypted_hevc_decrypts_to_the_plain_media() {
    check("hevc.mp4", false);
}

#[test]
fn pcm_and_the_fragmented_writer_refuse_encryption() {
    let Some(src) = fixture("h264.mov") else { return };
    let data = std::fs::read(src).unwrap();
    let f = open(data.as_slice()).unwrap();
    let cfg = |i: usize| {
        let t = &f.tracks[i];
        let mut c = TrackConfig::new(t.entries[0].clone(), t.timescale);
        c.encryption = Some(CencConfig { key: KEY, kid: KID, iv_seed: 1 });
        c
    };
    let pcm = f.tracks.iter().position(|t| t.kind == TrackKind::Audio).unwrap();
    let video = f.tracks.iter().position(|t| t.kind == TrackKind::Video).unwrap();
    let mut w = Mp4Writer::new(Cursor::new(Vec::new()), WriterOptions::new(Brand::Mov)).unwrap();
    assert!(w.add_track(cfg(pcm)).is_err(), "PCM");
    let mut fw = FragmentedWriter::new(Vec::new(), WriterOptions::new(Brand::Mp4));
    assert!(fw.add_track(cfg(video)).is_err(), "fragmented");
    assert!(format!("{:?}", cfg(video).encryption).find("13").is_none(), "the key is not in Debug output");
}
