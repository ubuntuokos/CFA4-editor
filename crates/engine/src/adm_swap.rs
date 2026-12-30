//! ADM track swap (SZ-E E2, plan CFA4-SMPTE-GAP-002 2.2): two tracks of a BWF/ADM WAV exchange the
//! objects (`chna` structures) assigned to them; the audio and the `axml` stay as they are. The
//! result is written to another file (a temporary file next to it, then renamed).
//!
//! Commands: `audio.admInfo` (the objects of a file) and `audio.admSwap`.
//! The file is held in memory while it is rewritten, so files over [`MAX_BYTES`] are refused.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::commands::{CommandSpec, always, bad, str_p, u64_p};
use crate::{Result, Session};

const SWAP: &str = "audio.admSwap";
const INFO: &str = "audio.admInfo";
/// Largest file rewritten (it is read whole; 32-bit RIFF ends at 4 GiB anyway).
const MAX_BYTES: u64 = 1 << 30;

fn load(cmd: &str, path: &Path) -> Result<Vec<u8>> {
    let len = std::fs::metadata(path).map_err(|e| bad(cmd, format!("{}: {e}", path.display())))?.len();
    if len > MAX_BYTES {
        return Err(bad(cmd, format!("{}: {len} bytes, more than the {MAX_BYTES} the swap handles", path.display())));
    }
    std::fs::read(path).map_err(|e| bad(cmd, format!("{}: {e}", path.display())))
}

fn track_p(p: &Value, k: &str) -> Result<u16> {
    let v = u64_p(p, k).ok_or_else(|| bad(SWAP, format!("{k}: the track number (from 1) is required")))?;
    u16::try_from(v).map_err(|_| bad(SWAP, format!("{k}: {v} is not a track number")))
}

/// Swaps the objects of tracks `a` and `b` in the WAV `wav`; returns the new file and the number of
/// structures moved.
pub fn swap_bytes(wav: &[u8], a: u16, b: u16) -> std::result::Result<(Vec<u8>, usize), String> {
    let mut adm = cfa4_media::adm::read_slice(wav).map_err(|e| e.to_string())?;
    let chna = adm.chna.as_mut().ok_or_else(|| "the file has no chna chunk (not an ADM file)".to_string())?;
    let moved = chna.swap_tracks(a, b).map_err(|e| e.to_string())?;
    let out = cfa4_media::adm::write(wav, &adm).map_err(|e| e.to_string())?;
    Ok((out, moved))
}

fn info(_s: &mut Session, p: &Value) -> Result<Value> {
    let input = str_p(p, "input").ok_or_else(|| bad(INFO, "input: the ADM WAV file is required"))?;
    let bytes = load(INFO, Path::new(input))?;
    let adm = cfa4_media::adm::read_slice(&bytes).map_err(|e| bad(INFO, e.to_string()))?;
    let chna = adm.chna.ok_or_else(|| bad(INFO, "the file has no chna chunk (not an ADM file)"))?;
    let objects: Vec<Value> =
        chna.entries.iter().map(|e| json!({"track": e.track_index, "uid": e.uid, "trackRef": e.track_ref, "packRef": e.pack_ref})).collect();
    Ok(json!({"tracks": chna.num_tracks, "objects": objects, "axmlBytes": adm.axml.map_or(0, |x| x.len())}))
}

fn swap(_s: &mut Session, p: &Value) -> Result<Value> {
    let input = str_p(p, "input").ok_or_else(|| bad(SWAP, "input: the ADM WAV file is required"))?;
    let output = str_p(p, "output").ok_or_else(|| bad(SWAP, "output: the file to write is required"))?;
    if Path::new(input) == Path::new(output) {
        return Err(bad(SWAP, "output: the output must be another file than the input"));
    }
    let (a, b) = (track_p(p, "trackA")?, track_p(p, "trackB")?);
    let bytes = load(SWAP, Path::new(input))?;
    let (out, moved) = swap_bytes(&bytes, a, b).map_err(|e| bad(SWAP, e))?;
    let out_path = PathBuf::from(output);
    let name = out_path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "output".into());
    let tmp = out_path.with_file_name(format!(".{name}.cfa4-partial"));
    std::fs::write(&tmp, &out).map_err(|e| bad(SWAP, format!("{}: {e}", tmp.display())))?;
    if let Err(e) = std::fs::rename(&tmp, &out_path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(bad(SWAP, format!("{output}: {e}")));
    }
    Ok(json!({"output": output, "moved": moved, "bytes": out.len()}))
}

pub(crate) fn commands() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            id: SWAP,
            label: "Swap ADM Tracks…",
            menu: &[],
            shortcut: None,
            params: r#"{"input":str,"output":str,"trackA":int,"trackB":int}"#,
            enabled: always,
            run: swap,
            journal: false,
            named: crate::commands::NamedKeys::NONE,
        },
        CommandSpec {
            id: INFO,
            label: "ADM Objects",
            menu: &[],
            shortcut: None,
            params: r#"{"input":str}"#,
            enabled: always,
            run: info,
            journal: false,
            named: crate::commands::NamedKeys::NONE,
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use cfa4_media::adm::{AdmMetadata, Chna, ChnaEntry};

    fn adm_wav() -> Vec<u8> {
        let mut v = b"RIFF\0\0\0\0WAVE".to_vec();
        v.extend_from_slice(b"fmt \x10\0\0\0\x01\0\x02\0\x80\xbb\0\0\0\xee\x02\0\x04\0\x10\0");
        v.extend_from_slice(b"data\x08\0\0\0\x01\0\x02\0\x03\0\x04\0");
        let n = (v.len() - 8) as u32;
        v[4..8].copy_from_slice(&n.to_le_bytes());
        let e = |t: u16, u: &str| ChnaEntry { track_index: t, uid: u.into(), track_ref: "AT_00010001_01".into(), pack_ref: "AP_00010001".into() };
        let adm = AdmMetadata {
            chna: Some(Chna { num_tracks: 2, entries: vec![e(1, "ATU_00000001"), e(2, "ATU_00000002")], spare: 0 }),
            axml: Some("<ebuCoreMain/>".into()),
        };
        cfa4_media::adm::write(&v, &adm).unwrap()
    }

    #[test]
    fn swap_exchanges_objects_and_keeps_audio_and_axml() {
        let wav = adm_wav();
        let (out, moved) = swap_bytes(&wav, 1, 2).unwrap();
        assert_eq!(moved, 2);
        let before = cfa4_media::adm::read_slice(&wav).unwrap();
        let after = cfa4_media::adm::read_slice(&out).unwrap();
        assert_eq!(after.axml, before.axml);
        let tr = |m: &AdmMetadata| m.chna.as_ref().unwrap().entries.iter().map(|e| (e.uid.clone(), e.track_index)).collect::<Vec<_>>();
        assert_eq!(tr(&before), [("ATU_00000001".into(), 1), ("ATU_00000002".into(), 2)]);
        assert_eq!(tr(&after), [("ATU_00000001".into(), 2), ("ATU_00000002".into(), 1)]);
        let data = |w: &[u8]| w.windows(12).position(|x| x == b"data\x08\0\0\0\x01\0\x02\0").map(|i| w[i..i + 16].to_vec());
        assert_eq!(data(&wav), data(&out));
        assert_eq!(swap_bytes(&out, 1, 2).unwrap().0, wav, "swapping twice restores the file");
    }

    #[test]
    fn swap_refuses_bad_input_without_panicking() {
        let wav = adm_wav();
        assert!(swap_bytes(&wav, 1, 1).is_err());
        assert!(swap_bytes(&wav, 1, 3).is_err());
        assert!(swap_bytes(b"not a wav", 1, 2).is_err());
        let plain = b"RIFF\x24\0\0\0WAVEfmt \x10\0\0\0\x01\0\x02\0\x80\xbb\0\0\0\xee\x02\0\x04\0\x10\0data\0\0\0\0".to_vec();
        assert!(swap_bytes(&plain, 1, 2).unwrap_err().contains("chna"));
    }

    #[test]
    fn commands_swap_a_file_and_list_objects() {
        let d = std::env::temp_dir().join(format!("fc-admswap-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let (i, o) = (d.join("in.wav"), d.join("out.wav"));
        std::fs::write(&i, adm_wav()).unwrap();
        let mut s = Session::default();
        let r = swap(&mut s, &json!({"input": i, "output": o, "trackA": 1, "trackB": 2})).unwrap();
        assert_eq!(r["moved"], 2);
        let l = info(&mut s, &json!({"input": o})).unwrap();
        assert_eq!(l["objects"][0]["track"], 2);
        assert!(swap(&mut s, &json!({"input": i, "output": i, "trackA": 1, "trackB": 2})).is_err());
        assert!(swap(&mut s, &json!({"input": i, "output": o})).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }
}
