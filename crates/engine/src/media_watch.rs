//! Settings ▸ Media ▸ Automatically refresh growing files: media files that change on disk while
//! the project is open are read again, whether they are still being written (a recording, an
//! ingest) or were replaced (a render from a motion-graphics app such as After Effects written over the file a
//! clip uses).
//!
//! Each file media item's file is compared by size and modification time with what it was when
//! last seen. The desktop app takes the stamps every *Refresh growing files every* seconds and as
//! soon as its window comes back to the front, on a worker thread so a file on a slow network share
//! never holds up the interface ([`Session::start_media_scan`], [`Session::poll_media_scan`]); the
//! worker also lists the files, which in a project of thousands of clips is a few milliseconds the
//! interface would otherwise spend on it. `media.refreshChanged` takes them on the spot (CLI,
//! agents).
//!
//! Refreshing opens the file again: the item gets the file's new [`MediaInfo`] (a longer
//! duration, another frame size) and identity (so relinking compares against the new file), the
//! media pool swaps in the new source (the old one still indexes the file as it was), and the
//! view is refreshed without an undo step or modifying a clean project ([`Session::bump_view`]):
//! the file changed, not the edit. A file seen for the first time is only remembered; one that
//! can't be opened (still being written) is tried again once it changes again, not on every look.
//!
//! # Files a recorder is still writing (plan CFA4-TV-INGEST-RUNDOWN-001, IN-2)
//!
//! [`Session::follow_growing`] tells the session that a file is being written and how much of it is
//! durably on disk ([`cfa4_ingest::SharedExtent`], advanced by the recorder). The file's media
//! items are then read again at once, and every time the file changes, through
//! [`cfa4_ingest::guard`]: a read past the boundary is a controlled `NotYet` (the renderer draws no
//! picture for it), never a half-written frame, a hang or a crash. [`Session::finish_growing`]
//! (the recording was finalized) reads the final file again without the boundary. Frames inside the
//! boundary are the same before and after the file grows (the file is only appended to); the
//! refresh bumps the view, so renders made while the frame was still `NotYet` are drawn again.
//!
//! [`MediaInfo`]: cfa4_media::MediaInfo

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Arc, Mutex, PoisonError};

use cfa4_project::{ItemId, ItemKind, MediaIdentity, MediaRef, Project};
use serde_json::{Value, json};

use crate::{MediaPool, Result, Session};

/// A file's size and modification time (nanoseconds since 1970).
pub type Stamp = (u64, u128);

/// The files being written, by project path: how much of each the recorder has durably written.
#[derive(Default)]
pub struct GrowingFiles(BTreeMap<String, cfa4_ingest::SharedExtent>);

impl GrowingFiles {
    /// The boundary of the file opened for `path` (`file` is the path the media pool follows it to).
    fn extent_of(&self, path: &str, file: &str) -> Option<cfa4_ingest::SharedExtent> {
        self.0.get(path).or_else(|| self.0.get(file)).cloned()
    }
    /// Whether no file is being written.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// Stamps of the project's media files taken on a worker thread.
pub type MediaScan = Arc<Mutex<Option<Vec<(String, Option<Stamp>)>>>>;

#[cfg(not(target_arch = "wasm32"))]
fn stamp(path: &str) -> Option<Stamp> {
    let meta = std::fs::metadata(path).ok()?;
    let modified = meta.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?;
    Some((meta.len(), modified.as_nanos()))
}

#[cfg(target_arch = "wasm32")]
fn stamp(_: &str) -> Option<Stamp> {
    None
}

/// The files of `p`'s file media items (made-offline ones aside): each item's path → the file the
/// media pool opens for it. Paths the pool does not follow ([`MediaPool::follow`]) are left out.
pub fn media_files(p: &Project, pool: &MediaPool) -> BTreeMap<String, String> {
    p.items
        .values()
        .filter_map(|i| match &i.kind {
            ItemKind::Media(m) if !m.offline => match &m.media {
                MediaRef::File { path } => Some((path.clone(), pool.follow(path).ok()?)),
                _ => None,
            },
            _ => None,
        })
        .collect()
}

/// Whether `p` has a file media item to watch (made-offline ones aside): the interface's check on
/// every frame, which stops at the first one ([`media_files`] lists them all).
pub fn has_media_files(p: &Project) -> bool {
    p.items.values().any(|i| matches!(&i.kind, ItemKind::Media(m) if !m.offline && matches!(m.media, MediaRef::File { .. })))
}

/// `media.refreshChanged`: stamp the project's media files now and read the changed ones again.
pub(crate) fn refresh_changed(s: &mut Session, _: &Value) -> Result<Value> {
    let now = media_files(&s.project, &s.media).into_iter().map(|(p, file)| (p, stamp(&file))).collect();
    s.apply_media_stamps(now)
}

impl Session {
    /// Stamp the project's media files now and read the changed ones again.
    fn look_now(&mut self) -> Result<Value> {
        let now = media_files(&self.project, &self.media).into_iter().map(|(p, file)| (p, stamp(&file))).collect();
        self.apply_media_stamps(now)
    }

    /// `path` is being written by a recorder, which has durably written up to `extent`: its media
    /// items are read again now, held to that boundary. Returns `{refreshed: [item ids]}`.
    pub fn follow_growing(&mut self, path: &str, extent: cfa4_ingest::SharedExtent) -> Result<Value> {
        self.growing.0.insert(path.to_owned(), extent);
        // A stamp no file has, so the next look sees a change (the file is read again, guarded).
        self.media_stamps.insert(path.to_owned(), (0, 0));
        self.look_now()
    }

    /// Register a file as being written without reading anything (tests of the first look).
    #[cfg(test)]
    pub(crate) fn growing_for_test(&mut self, path: &str, extent: cfa4_ingest::SharedExtent) {
        self.growing.0.insert(path.to_owned(), extent);
    }

    /// The recording of `path` is finished: its media items are read again as the plain, final file.
    pub fn finish_growing(&mut self, path: &str) -> Result<Value> {
        if self.growing.0.remove(path).is_none() {
            return Ok(json!({"refreshed": []}));
        }
        self.media_stamps.insert(path.to_owned(), (0, 0));
        self.look_now()
    }

    /// Start stamping the project's media files on a worker thread, unless a look is still
    /// running (or the build has no files to look at: the web app).
    pub fn start_media_scan(&mut self) {
        if self.media_scan.is_some() || cfg!(target_arch = "wasm32") || !has_media_files(&self.project) {
            return;
        }
        let (project, pool) = (self.project.clone(), self.media.clone());
        let slot: MediaScan = Arc::default();
        let out = slot.clone();
        let spawned = std::thread::Builder::new().name("media-watch".into()).spawn(move || {
            let stamps = media_files(&project, &pool).into_iter().map(|(p, file)| (p, stamp(&file))).collect();
            *out.lock().unwrap_or_else(PoisonError::into_inner) = Some(stamps);
        });
        if spawned.is_ok() {
            self.media_scan = Some(slot);
        }
    }

    /// Apply a finished look (`None` while there is none, or it is still running).
    pub fn poll_media_scan(&mut self) -> Option<Result<Value>> {
        let stamps = self.media_scan.as_ref()?.lock().unwrap_or_else(PoisonError::into_inner).take()?;
        self.media_scan = None;
        Some(self.apply_media_stamps(stamps))
    }

    /// After undo or redo: a clip of a file that changed on disk this session gets the identity
    /// the file has now, so that a proxy of its old content stays out of use.
    pub(crate) fn reapply_media_changes(&mut self) {
        let outdated: Vec<(ItemId, MediaIdentity)> = self
            .project
            .items
            .iter()
            .filter_map(|(id, it)| {
                let m = it.as_media()?;
                let MediaRef::File { path } = &m.media else { return None };
                let now = *self.media_changed.get(path)?;
                (m.identity.is_some() && m.identity != Some(now)).then_some((*id, now))
            })
            .collect();
        if outdated.is_empty() {
            return;
        }
        let p = Arc::make_mut(&mut self.project);
        for (id, now) in outdated {
            if let Some(m) = p.item_mut(id).and_then(|i| i.as_media_mut()) {
                m.keep_proxy_source();
                m.identity = Some(now);
            }
        }
        self.bump_view();
    }

    /// Compare the media files' stamps with the ones last seen and read the changed files
    /// again. Returns `{refreshed: [item ids]}`.
    fn apply_media_stamps(&mut self, now: Vec<(String, Option<Stamp>)>) -> Result<Value> {
        // Only the files the project uses now are remembered.
        let before: HashMap<String, Stamp> = std::mem::take(&mut self.media_stamps);
        let mut changed = BTreeSet::new();
        for (path, stamp) in now {
            match (before.get(&path), stamp) {
                // Not there right now (an app saving by delete and rename): keep the last stamp.
                (Some(old), None) => {
                    self.media_stamps.insert(path, *old);
                }
                (old, Some(new)) => {
                    // A file being written is read again on first sight too: it must be held to the boundary.
                    if old.is_some_and(|o| *o != new) || (old.is_none() && self.growing.0.contains_key(&path)) {
                        changed.insert(path.clone());
                    }
                    self.media_stamps.insert(path, new);
                }
                (None, None) => {}
            }
        }
        if changed.is_empty() {
            return Ok(json!({"refreshed": []}));
        }
        let mut fresh = Vec::new();
        let mut failed = BTreeSet::new();
        for (id, it) in &self.project.items {
            let Some(m) = it.as_media().filter(|m| !m.offline) else { continue };
            let MediaRef::File { path } = &m.media else { continue };
            if !changed.contains(path) || failed.contains(path) {
                continue;
            }
            let Ok(file) = self.media.follow(path) else { continue };
            // Opened the way import opens it, so the info is what a new import would get.
            // (an Auro-3D carrier played as its own channels stays one, #323)
            let growing = self.growing.extent_of(path, &file);
            let opened = match (&m.interpret.layer, growing) {
                (None, Some(extent)) => {
                    self.media.open_file(&file, &*self.services).map(|src| crate::media_pool::interpreted(m, cfa4_ingest::guard(src, extent)))
                }
                _ => self.media.open_item(m, &file, &*self.services),
            };
            match opened {
                Ok(src) => {
                    let mut info = src.info().clone();
                    if info.kind == cfa4_media::MediaKind::Still
                        && let Some(v) = info.video.as_mut()
                    {
                        v.frame_rate = crate::settings::timebase_rate(&self.prefs.media.indeterminate_timebase);
                    }
                    let identity = crate::relink::identity_of(&*self.services, &file).ok();
                    fresh.push((*id, path.clone(), info, identity, src, crate::media_pool::media_key(m)));
                }
                Err(_) => {
                    failed.insert(path.clone());
                }
            }
        }
        // A file that can't be opened (still being written, or not media CFA4 reads) keeps its
        // new stamp: it is tried again once it changes again, not on every look.
        if fresh.is_empty() {
            return Ok(json!({"refreshed": []}));
        }
        let p = Arc::make_mut(&mut self.project);
        let mut refreshed: Vec<ItemId> = Vec::new();
        for (id, path, info, identity, src, key) in fresh {
            if let Some(m) = p.item_mut(id).and_then(|i| i.as_media_mut()) {
                m.info = info;
                if identity.is_some() {
                    if identity != m.identity {
                        m.keep_proxy_source();
                    }
                    m.identity = identity;
                    if let Some(identity) = identity {
                        self.media_changed.insert(path.clone(), identity);
                    }
                }
            }
            self.media.insert_file_keyed(id, &path, src, key);
            refreshed.push(id);
        }
        self.bump_view();
        Ok(json!({"refreshed": refreshed.iter().map(|i| i.0).collect::<Vec<_>>()}))
    }
}
