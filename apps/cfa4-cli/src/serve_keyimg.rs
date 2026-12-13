//! Key images through shared memory (CFA4-HW-CONTROL-SURFACES-001, annex E4, decision D2): the
//! GUI renders a key picture, writes it into a slot of a ring file and names it in
//! `surface.feedback`; the engine reads the pixels from the file. The direction is the reverse of
//! `frame.render`'s ring (client to engine), so the engine only reads here.
//!
//! `surface.imageRing {name, maxSide?}` makes a private (0600) file of [`SLOTS`] slots of
//! `maxSide² × 4` bytes (no header: the slot `i` starts at `i × slotSize`) and answers
//! `{ring, path, offset: 0, slots, slotSize}`. A key image is then
//! `Image("<ring>:<slot>:<w>x<h>")`: RGBA8, straight alpha, rows top to bottom, `w × 4` bytes a
//! row. The engine copies the slot during the call, so the GUI may reuse it once the call is
//! answered. The files are removed when the engine ends.

use serde_json::{Value, json};
use std::cell::RefCell;
use std::fs::{File, OpenOptions};
use std::os::unix::fs::{FileExt, OpenOptionsExt};
use std::path::PathBuf;

/// Slots per ring.
pub const SLOTS: u64 = 4;
/// Largest key image side, in pixels (the adapter protocol's limit).
pub const MAX_SIDE: u32 = 1024;
/// Side of the slots when `maxSide` is not given: larger than any shipped key.
const DEFAULT_SIDE: u32 = 256;
/// Rings alive at once.
const MAX_RINGS: usize = 8;

/// Why a ring or a reference was refused: the `code` of the `surfaceError`.
#[derive(Debug, PartialEq, Eq)]
pub struct KeyImageError {
    pub code: &'static str,
    pub message: String,
}

fn err(code: &'static str, message: impl Into<String>) -> KeyImageError {
    KeyImageError { code, message: message.into() }
}

struct Ring {
    name: String,
    path: PathBuf,
    file: File,
    slot_size: u64,
}

thread_local! {
    static RINGS: RefCell<Vec<Ring>> = const { RefCell::new(Vec::new()) };
}

fn dir() -> PathBuf {
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).filter(|p| p.is_absolute() && p.is_dir());
    runtime.or_else(|| Some(PathBuf::from("/dev/shm")).filter(|p| p.is_dir())).unwrap_or_else(std::env::temp_dir)
}

fn valid_name(name: &str) -> bool {
    (1..=16).contains(&name.len()) && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// `surface.imageRing {name, maxSide?}`.
pub fn image_ring(p: &Value) -> Result<Value, KeyImageError> {
    let name = p.get("name").and_then(Value::as_str).filter(|n| valid_name(n)).ok_or_else(|| err("bad_request", "`name` must be 1–16 letters, digits or -"))?;
    let side = match p.get("maxSide") {
        None => DEFAULT_SIDE,
        Some(v) => v
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .filter(|n| (1..=MAX_SIDE).contains(n))
            .ok_or_else(|| err("bad_request", format!("`maxSide` must be 1 to {MAX_SIDE}")))?,
    };
    let slot_size = u64::from(side) * u64::from(side) * 4;
    let size = slot_size.checked_mul(SLOTS).ok_or_else(|| err("bad_request", "ring too large"))?;
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    RINGS.with(|cell| {
        let mut rings = cell.borrow_mut();
        if let Some(i) = rings.iter().position(|r| r.name == name) {
            let old = rings.remove(i);
            let _ = std::fs::remove_file(&old.path);
        }
        if rings.len() >= MAX_RINGS {
            return Err(err("limit", format!("at most {MAX_RINGS} key image rings")));
        }
        for attempt in 0..8 {
            let path = dir().join(format!("cfa4-keyimg-{}-{name}-{stamp:x}-{attempt}", std::process::id()));
            match OpenOptions::new().read(true).write(true).create_new(true).mode(0o600).open(&path) {
                Ok(file) => {
                    if let Err(e) = file.set_len(size) {
                        let _ = std::fs::remove_file(&path);
                        return Err(err("shm_unavailable", format!("shared memory unavailable: {e}")));
                    }
                    let reply = json!({"ring": name, "path": path.to_string_lossy(), "offset": 0, "slots": SLOTS, "slotSize": slot_size});
                    rings.push(Ring { name: name.to_owned(), path, file, slot_size });
                    return Ok(reply);
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(err("shm_unavailable", format!("shared memory unavailable: {e}"))),
            }
        }
        Err(err("shm_unavailable", "shared memory unavailable: no free name"))
    })
}

/// The pixels a reference `"<ring>:<slot>:<w>x<h>"` names: `(width, height, RGBA bytes)`.
pub fn read_image(reference: &str) -> Result<(u32, u32, Vec<u8>), KeyImageError> {
    let bad = || err("image_bad_ref", format!("`{reference}` is not <ring>:<slot>:<w>x<h>"));
    let mut parts = reference.splitn(3, ':');
    let (ring, slot, size) = (parts.next().ok_or_else(bad)?, parts.next().ok_or_else(bad)?, parts.next().ok_or_else(bad)?);
    let slot: u64 = slot.parse().map_err(|_| bad())?;
    let (w, h) = size.split_once('x').ok_or_else(bad)?;
    let (w, h): (u32, u32) = (w.parse().map_err(|_| bad())?, h.parse().map_err(|_| bad())?);
    if !(1..=MAX_SIDE).contains(&w) || !(1..=MAX_SIDE).contains(&h) {
        return Err(err("image_too_large", format!("image size {w}×{h} is outside 1…{MAX_SIDE}")));
    }
    RINGS.with(|cell| {
        let rings = cell.borrow();
        let r = rings
            .iter()
            .find(|r| r.name == ring)
            .ok_or_else(|| err("image_ring_missing", format!("no key image ring `{ring}`; ask for one with surface.imageRing")))?;
        if slot >= SLOTS {
            return Err(bad());
        }
        let len = u64::from(w) * u64::from(h) * 4;
        if len > r.slot_size {
            return Err(err("image_too_large", format!("{w}×{h} does not fit a slot of {} bytes", r.slot_size)));
        }
        let offset = slot.checked_mul(r.slot_size).ok_or_else(bad)?;
        let mut buf = vec![0u8; usize::try_from(len).map_err(|_| bad())?];
        r.file.read_exact_at(&mut buf, offset).map_err(|e| err("image_ring_missing", format!("the ring cannot be read: {e}")))?;
        Ok((w, h, buf))
    })
}

/// Removes the ring files (the engine is ending).
pub fn cleanup() {
    RINGS.with(|cell| {
        for ring in cell.borrow_mut().drain(..) {
            let _ = std::fs::remove_file(&ring.path);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(reply: &Value, slot: u64, bytes: &[u8]) {
        let f = OpenOptions::new().write(true).open(reply["path"].as_str().unwrap_or_default()).expect("open ring");
        f.write_all_at(bytes, slot * reply["slotSize"].as_u64().unwrap_or(0)).expect("write");
    }

    #[test]
    fn a_picture_written_by_the_client_is_read_back_from_its_slot() {
        let r = image_ring(&json!({"name": "ki-a", "maxSide": 8})).expect("ring");
        assert_eq!((r["slots"].as_u64(), r["slotSize"].as_u64(), r["offset"].as_u64()), (Some(SLOTS), Some(256), Some(0)));
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(r["path"].as_str().unwrap_or_default()).map(|m| m.permissions().mode() & 0o777).unwrap_or(0);
        assert_eq!(mode, 0o600);
        let px: Vec<u8> = (0..4 * 3 * 4).map(|i| i as u8).collect();
        write(&r, 2, &px);
        assert_eq!(read_image("ki-a:2:4x3").expect("image"), (4, 3, px));
        cleanup();
    }

    #[test]
    fn bad_references_get_their_own_codes_and_never_panic() {
        image_ring(&json!({"name": "ki-b", "maxSide": 4})).expect("ring");
        let code = |r: &str| read_image(r).err().map(|e| e.code);
        assert_eq!(code("nope:0:2x2"), Some("image_ring_missing"));
        assert_eq!(code("ki-b:0:5x5"), Some("image_too_large"), "bigger than the slot");
        assert_eq!(code("ki-b:0:0x2"), Some("image_too_large"));
        assert_eq!(code("ki-b:0:99999x2"), Some("image_too_large"));
        for bad in ["", "ki-b", "ki-b:0", "ki-b:x:2x2", "ki-b:4:2x2", "ki-b:0:2", "ki-b:0:axb", "ki-b:-1:2x2", "ki-b:18446744073709551615:2x2"] {
            assert_eq!(code(bad), Some("image_bad_ref"), "{bad}");
        }
        cleanup();
    }

    #[test]
    fn rings_are_limited_and_named_strictly() {
        for bad in [
            json!({}),
            json!({"name": ""}),
            json!({"name": "a/b"}),
            json!({"name": "x".repeat(17)}),
            json!({"name": "ok", "maxSide": 0}),
            json!({"name": "ok", "maxSide": 2000}),
        ] {
            assert_eq!(image_ring(&bad).err().map(|e| e.code), Some("bad_request"), "{bad}");
        }
        for i in 0..MAX_RINGS {
            image_ring(&json!({"name": format!("r{i}"), "maxSide": 1})).expect("ring");
        }
        assert_eq!(image_ring(&json!({"name": "one-more", "maxSide": 1})).err().map(|e| e.code), Some("limit"));
        // asking again for a name replaces it and removes the old file
        let old = RINGS.with(|c| c.borrow().first().map(|r| r.path.clone())).expect("a ring");
        image_ring(&json!({"name": "r0", "maxSide": 1})).expect("replaced");
        assert!(!old.exists());
        cleanup();
    }
}
