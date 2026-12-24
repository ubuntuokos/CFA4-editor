//! The export queue on disk (CFA4-CINELERRA-GG-ADAPTATION-001 CG3), so queued exports outlive the
//! application. `<data dir>/export-queue/queue.json` holds each item's settings and state, and
//! `snapshots/<sha256>.cfa4p` the project as it was when the item was queued. A restored queue
//! starts nothing by itself. The files are read as hostile input.
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Weak};

use cfa4_export::ExportSettings;
use cfa4_project::{ItemId, Project};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::export_tools::{QueueItem, QueueStatus};
use crate::{Event, Session};

const VERSION: u32 = 1;
const MAX_ITEMS: usize = 1000;
const MAX_INDEX_BYTES: u64 = 8 << 20;
const MAX_SNAPSHOT_BYTES: u64 = 256 << 20;
const MAX_SNAPSHOTS_BYTES: u64 = 1 << 30;
const INTERRUPTED: &str = "interrupted: CFA4 stopped while this export was encoding";

/// Where the queue is saved, and what was last written there.
pub struct QueueStore {
    dir: PathBuf,
    /// Held while this process owns the files; a second CFA4 leaves them alone.
    lock: Option<File>,
    /// Another process holds the lock: nothing is read or written.
    foreign: bool,
    written: Vec<u8>,
    /// Snapshots already encoded: the project, its file name and size.
    known: Vec<(Weak<Project>, String, u64)>,
    warned: bool,
}

#[derive(Serialize, Deserialize)]
struct Index {
    version: u32,
    items: Vec<Value>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Stored {
    id: u64,
    sequence: u64,
    sequence_name: String,
    preset: String,
    settings: ExportSettings,
    status: QueueStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    error: Option<String>,
    snapshot: String,
    #[serde(default)]
    import_when_done: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    qc_profile: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    dcp_profile: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    dcpomatic: Option<crate::dcpomatic_export::QueueDcpomatic>,
}

impl QueueStore {
    fn new(data_dir: &Path) -> Self {
        Self { dir: data_dir.join("export-queue"), lock: None, foreign: false, written: Vec::new(), known: Vec::new(), warned: false }
    }

    fn index(&self) -> PathBuf {
        self.dir.join("queue.json")
    }

    fn snapshot(&self, name: &str) -> PathBuf {
        self.dir.join("snapshots").join(format!("{name}.cfa4p"))
    }

    /// Take the files for this process. `false`: another CFA4 has them.
    fn own(&mut self) -> std::io::Result<bool> {
        if self.lock.is_some() {
            return Ok(true);
        }
        if self.foreign {
            return Ok(false);
        }
        fs::create_dir_all(self.dir.join("snapshots"))?;
        let file = File::options().create(true).truncate(false).write(true).open(self.dir.join("lock"))?;
        match file.try_lock() {
            Ok(()) => {
                self.lock = Some(file);
                Ok(true)
            }
            Err(std::fs::TryLockError::WouldBlock) => {
                self.foreign = true;
                Ok(false)
            }
            Err(std::fs::TryLockError::Error(e)) => Err(e),
        }
    }
}

fn warn(s: &mut Session, message: String) {
    s.log.push(crate::panels::Level::Warning, "export.queue", message.clone());
    s.events.push(Event::Toast { message, error: true });
}

/// Use `data_dir` for the queue from now on, and bring back what was left there.
pub(crate) fn attach(s: &mut Session, data_dir: &Path) {
    let mut store = QueueStore::new(data_dir);
    if store.index().exists() {
        match store.own() {
            Ok(true) => restore(s, &mut store),
            Ok(false) => warn(s, "Another CFA4 is running: its export queue is left alone".into()),
            Err(e) => warn(s, format!("The saved export queue could not be opened: {e}")),
        }
    }
    s.queue_store = Some(store);
}

fn read_limited(path: &Path, limit: u64) -> Result<Vec<u8>, String> {
    let file = File::open(path).map_err(|e| e.to_string())?;
    let mut bytes = Vec::new();
    file.take(limit.saturating_add(1)).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
    if bytes.len() as u64 > limit {
        return Err("the file is too large".into());
    }
    Ok(bytes)
}

fn restore(s: &mut Session, store: &mut QueueStore) {
    let index = read_limited(&store.index(), MAX_INDEX_BYTES).and_then(|b| {
        let index: Index = serde_json::from_slice(&b).map_err(|e| e.to_string())?;
        if index.version != VERSION {
            return Err(format!("unknown version {}", index.version));
        }
        Ok(index)
    });
    let index = match index {
        Ok(index) => index,
        Err(e) => {
            // keep the damaged file for the user: the next save must not overwrite the only copy
            let kept = store.dir.join("queue.json.damaged");
            let moved = fs::rename(store.index(), &kept);
            let note = if moved.is_ok() { format!(" (kept as {})", kept.display()) } else { String::new() };
            warn(s, format!("The saved export queue could not be read: {e}{note}"));
            return;
        }
    };
    let mut loaded: HashMap<String, Arc<Project>> = HashMap::new();
    let mut total = 0u64;
    let mut skipped = index.items.len().saturating_sub(MAX_ITEMS);
    let mut ids = HashSet::new();
    for value in index.items.into_iter().take(MAX_ITEMS) {
        let Ok(x) = serde_json::from_value::<Stored>(value) else {
            skipped += 1;
            continue;
        };
        // the name becomes a path: only a SHA-256 in hex
        if x.snapshot.len() != 64 || !x.snapshot.bytes().all(|b| b.is_ascii_hexdigit()) || !ids.insert(x.id) {
            skipped += 1;
            continue;
        }
        let project = match loaded.get(&x.snapshot) {
            Some(p) => p.clone(),
            None => {
                let limit = MAX_SNAPSHOT_BYTES.min(MAX_SNAPSHOTS_BYTES.saturating_sub(total));
                let decoded = read_limited(&store.snapshot(&x.snapshot), limit)
                    .and_then(|b| cfa4_format::decode(&b).map(|l| (l.project, b.len() as u64)).map_err(|e| e.to_string()));
                let Ok((project, size)) = decoded else {
                    skipped += 1;
                    continue;
                };
                total = total.saturating_add(size);
                let project = Arc::new(project);
                store.known.push((Arc::downgrade(&project), x.snapshot.clone(), size));
                loaded.insert(x.snapshot.clone(), project.clone());
                project
            }
        };
        let sequence = ItemId(x.sequence);
        if project.sequence(sequence).is_none() {
            skipped += 1;
            continue;
        }
        let (status, error) = match x.status {
            QueueStatus::Encoding => (QueueStatus::Failed, Some(INTERRUPTED.to_string())),
            other => (other, x.error),
        };
        s.export_queue.restore(QueueItem {
            id: x.id,
            sequence,
            sequence_name: x.sequence_name,
            preset: x.preset,
            settings: x.settings,
            status,
            job: None,
            error,
            qc: crate::qc::ItemQc { profile: x.qc_profile, ..Default::default() },
            dcp: crate::dcp_export::ItemDcp { profile: x.dcp_profile, ..Default::default() },
            project,
            task: None,
            waiting_for: Vec::new(),
            import_when_done: x.import_when_done,
            imported: Vec::new(),
            shot_ref: None,
            dcpomatic: x.dcpomatic,
        });
    }
    if skipped > 0 {
        warn(s, format!("{skipped} saved exports could not be restored"));
    }
}

/// The index and the snapshot files it names, written if anything changed.
fn write(s: &Session, store: &mut QueueStore) -> Result<(), String> {
    let mut stored = Vec::new();
    let mut used = HashSet::new();
    let mut total = 0u64;
    let mut left_out = 0usize;
    store.known.retain(|k| k.0.strong_count() > 0);
    for it in s.export_queue.items.iter().take(MAX_ITEMS) {
        let pointer = Arc::as_ptr(&it.project);
        let (name, size) = match store.known.iter().find(|k| std::ptr::eq(k.0.as_ptr(), pointer)) {
            Some((_, name, size)) => (name.clone(), *size),
            None => {
                let bytes = cfa4_format::encode(&it.project, false);
                let size = bytes.len() as u64;
                let name: String = Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect();
                if size <= MAX_SNAPSHOT_BYTES {
                    let path = store.snapshot(&name);
                    if !path.is_file() {
                        cfa4_format::atomic_write(&path, &bytes).map_err(|e| e.to_string())?;
                    }
                }
                store.known.push((Arc::downgrade(&it.project), name.clone(), size));
                (name, size)
            }
        };
        let new = !used.contains(&name);
        if size > MAX_SNAPSHOT_BYTES || (new && total.saturating_add(size) > MAX_SNAPSHOTS_BYTES) {
            left_out += 1;
            continue;
        }
        if new {
            total = total.saturating_add(size);
            used.insert(name.clone());
        }
        let x = Stored {
            id: it.id,
            sequence: it.sequence.0,
            sequence_name: it.sequence_name.clone(),
            preset: it.preset.clone(),
            settings: it.settings.clone(),
            status: it.status,
            error: it.error.clone(),
            snapshot: name,
            import_when_done: it.import_when_done,
            qc_profile: it.qc.profile.clone(),
            dcp_profile: it.dcp.profile.clone(),
            dcpomatic: it.dcpomatic.clone(),
        };
        stored.push(serde_json::to_value(x).map_err(|e| e.to_string())?);
    }
    let bytes = serde_json::to_vec(&Index { version: VERSION, items: stored }).map_err(|e| e.to_string())?;
    if bytes != store.written {
        cfa4_format::atomic_write(&store.index(), &bytes).map_err(|e| e.to_string())?;
        store.written = bytes;
        // snapshots no item names any more
        if let Ok(entries) = fs::read_dir(store.dir.join("snapshots")) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.file_stem().and_then(|n| n.to_str()).is_some_and(|n| !used.contains(n)) {
                    let _ = fs::remove_file(&path);
                }
            }
        }
        store.known.retain(|k| used.contains(&k.1));
    }
    if left_out > 0 {
        return Err(format!("{left_out} exports are too large to save and will be lost when CFA4 closes"));
    }
    Ok(())
}

/// Save the queue after a change. A failure is said once; the queue keeps working in memory.
pub(crate) fn save(s: &mut Session) {
    let Some(mut store) = s.queue_store.take() else { return };
    // nothing to write and nothing written: leave the disk alone
    if !(s.export_queue.items.is_empty() && store.lock.is_none()) {
        let done = match store.own() {
            Ok(true) => write(s, &mut store),
            Ok(false) => Err("another CFA4 is running and owns the saved queue".into()),
            Err(e) => Err(e.to_string()),
        };
        match done {
            Ok(()) => store.warned = false,
            Err(e) if !store.warned => {
                store.warned = true;
                warn(s, format!("The export queue could not be saved: {e}"));
            }
            Err(_) => {}
        }
    }
    s.queue_store = Some(store);
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn data_dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("cfa4-queue-store-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn session(data: &Path) -> Session {
        let mut s = Session::default();
        s.execute("file.openDemoProject", json!({})).unwrap();
        attach(&mut s, data);
        s
    }

    fn add_three(s: &mut Session, out: &Path) {
        for name in ["a.wav", "b.wav", "c.wav"] {
            let p = json!({"path": out.join(name), "format": "wav", "startFrame": 0, "endFrame": 12});
            s.execute("export.queue.add", p).unwrap();
        }
    }

    fn items(s: &Session) -> Vec<(u64, QueueStatus, Option<String>)> {
        s.export_queue.items.iter().map(|i| (i.id, i.status, i.error.clone())).collect()
    }

    #[test]
    fn a_stopped_queue_comes_back_and_starts_nothing() {
        let data = data_dir("restore");
        let mut s = session(&data);
        add_three(&mut s, &data);
        // the application dies while the first one encodes
        s.export_queue.items[0].status = QueueStatus::Encoding;
        s.export_queue.running = true;
        save(&mut s);
        assert_eq!(fs::read_dir(data.join("export-queue/snapshots")).unwrap().count(), 1, "one project, stored once");
        drop(s);
        let mut r = session(&data);
        let got = items(&r);
        assert_eq!(got.len(), 3, "{got:?}");
        assert_eq!(got[0].1, QueueStatus::Failed);
        assert!(got[0].2.as_deref().unwrap().contains("interrupted"));
        assert!(got[1..].iter().all(|i| i.1 == QueueStatus::Ready));
        crate::export_tools::pump_queue(&mut r, false);
        assert!(!r.export_queue.running && r.jobs.is_empty(), "nothing starts by itself");
        // new ids do not collide with restored ones
        let added = r.execute("export.queue.add", json!({"path": data.join("d.wav"), "format": "wav"})).unwrap();
        assert_eq!(added["added"], json!([4]));
    }

    #[test]
    fn a_restored_export_writes_the_same_file() {
        let data = data_dir("same");
        let mut s = session(&data);
        add_three(&mut s, &data);
        s.execute("export.queue.start", json!({"wait": true})).unwrap();
        let before = fs::read(data.join("b.wav")).unwrap();
        for i in 1..=3 {
            s.execute("export.queue.retry", json!({"id": i})).unwrap();
        }
        drop(s);
        fs::remove_file(data.join("b.wav")).unwrap();
        let mut r = Session::default();
        attach(&mut r, &data);
        r.execute("export.queue.start", json!({"wait": true})).unwrap();
        assert_eq!(fs::read(data.join("b.wav")).unwrap(), before);
    }

    #[test]
    fn removed_and_cleared_items_leave_the_files() {
        let data = data_dir("clear");
        let mut s = session(&data);
        add_three(&mut s, &data);
        s.execute("export.queue.remove", json!({"id": 2})).unwrap();
        drop(s);
        let mut r = session(&data);
        assert_eq!(items(&r).iter().map(|i| i.0).collect::<Vec<_>>(), [1, 3]);
        r.execute("export.queue.clear", json!({"all": true})).unwrap();
        assert_eq!(fs::read_dir(data.join("export-queue/snapshots")).unwrap().count(), 0);
        drop(r);
        assert!(items(&session(&data)).is_empty());
    }

    #[test]
    fn damaged_files_are_reported_and_never_crash() {
        let data = data_dir("damaged");
        let dir = data.join("export-queue");
        fs::create_dir_all(dir.join("snapshots")).unwrap();
        fs::write(dir.join("queue.json"), b"{not json").unwrap();
        assert!(items(&session(&data)).is_empty());
        assert!(dir.join("queue.json.damaged").is_file());

        fs::write(dir.join("queue.json"), vec![b' '; (MAX_INDEX_BYTES + 1) as usize]).unwrap();
        assert!(items(&session(&data)).is_empty());

        let mut s = session(&data);
        add_three(&mut s, &data);
        drop(s);
        let mut index: Value = serde_json::from_slice(&fs::read(dir.join("queue.json")).unwrap()).unwrap();
        index["items"][0] = json!({"id": "nonsense"});
        index["items"][1]["snapshot"] = json!("../../etc/passwd");
        fs::write(dir.join("queue.json"), serde_json::to_vec(&index).unwrap()).unwrap();
        assert_eq!(items(&session(&data)).len(), 1);
    }

    #[test]
    fn a_failed_save_keeps_the_queue_in_memory() {
        let data = data_dir("full");
        // a file where the folder should be: every write fails
        fs::write(data.join("export-queue"), b"").unwrap();
        let mut s = session(&data);
        add_three(&mut s, &data);
        assert_eq!(items(&s).len(), 3);
    }

    #[test]
    fn a_second_instance_leaves_the_queue_alone() {
        let data = data_dir("two");
        let mut first = session(&data);
        add_three(&mut first, &data);
        let second = session(&data);
        assert!(items(&second).is_empty());
    }
}
