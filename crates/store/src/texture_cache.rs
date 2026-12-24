//! The PostgreSQL adapter of the texture orchestrator's cache index (plan CFA4-TECH-INTEL-TSNC-001, P3b-4b-3).
//!
//! `cfa4-texture-orch` knows no database: it asks a [`cfa4_texture_orch::CacheIndex`]. This adapter answers from the
//! `cache.entry` table (tier `final`, key `tex:<sha256>`, file = the path of the entry's `manifest.json`), so a texture
//! result is evicted with the rest of the cache (`CacheIndex::evict_to`) and survives a restart.
//!
//! The orchestrator is synchronous (it runs worker processes), the store is async: the adapter blocks on the runtime
//! handle it was given. It must therefore be called from a thread that is not a runtime worker, for example from
//! `tokio::task::spawn_blocking`; called from async code it returns an error and does nothing, it never panics.

use std::future::Future;
use std::path::{Path, PathBuf};

use cfa4_texture_orch::{CachedEntry, OrchError};
use tokio::runtime::Handle;

use crate::Store;
use crate::cache::Tier;

/// `cache.entry` as the texture orchestrator's cache index.
#[derive(Clone)]
pub struct TextureCacheIndex {
    store: Store,
    handle: Handle,
}

impl TextureCacheIndex {
    /// `handle` is the runtime that drives the store's connection pool.
    #[must_use]
    pub fn new(store: Store, handle: Handle) -> Self {
        Self { store, handle }
    }

    fn block<T>(&self, fut: impl Future<Output = Result<T, crate::StoreError>>) -> Result<T, OrchError> {
        // `Handle::block_on` refuses to run inside an async task by panicking before it polls the future; that panic
        // is turned into an error here (a blocking thread of the runtime is fine: it is not inside a task)
        let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.handle.block_on(fut)));
        match run {
            Ok(result) => result.map_err(|e| OrchError::Cache(e.to_string())),
            Err(_) => Err(OrchError::Cache("the texture cache index blocks: call it from a blocking thread, not from async code".into())),
        }
    }
}

impl cfa4_texture_orch::CacheIndex for TextureCacheIndex {
    fn lookup(&self, key: &str) -> Result<Option<CachedEntry>, OrchError> {
        let cache = self.store.cache();
        Ok(self.block(async move { cache.get(key).await })?.map(|e| CachedEntry { manifest_path: PathBuf::from(e.file) }))
    }

    fn record(&self, key: &str, manifest_path: &Path, size_bytes: u64) -> Result<(), OrchError> {
        let file = manifest_path.to_str().ok_or_else(|| OrchError::Cache("the manifest path is not valid UTF-8".into()))?;
        let cache = self.store.cache();
        self.block(async move { cache.put(key, file, size_bytes, Tier::Final).await })
    }

    fn forget(&self, key: &str) -> Result<(), OrchError> {
        let cache = self.store.cache();
        self.block(async move { cache.remove(key).await }).map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testdb::{count, setup};
    use cfa4_texture_orch::CacheIndex as _;

    fn key(n: u8) -> String {
        format!("tex:{}", format!("{n:02x}").repeat(32))
    }

    /// Runs `f` on a blocking thread, as the orchestrator's callers do.
    async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
        tokio::task::spawn_blocking(f).await.expect("the blocking task did not panic")
    }

    #[tokio::test]
    async fn an_entry_is_recorded_as_tier_final_found_and_forgotten() {
        let Some((_db, store)) = setup().await else { return };
        let index = TextureCacheIndex::new(store.clone(), Handle::current());
        let k = key(1);
        let (i, kk) = (index.clone(), k.clone());
        assert_eq!(blocking(move || i.lookup(&kk)).await.expect("lookup"), None);

        let (i, kk) = (index.clone(), k.clone());
        blocking(move || i.record(&kk, Path::new("/cache/tex/ab/manifest.json"), 4096)).await.expect("record");
        let e = store.cache().get(&k).await.expect("get").expect("there");
        assert_eq!((e.file.as_str(), e.size_bytes, e.tier), ("/cache/tex/ab/manifest.json", 4096, Tier::Final));
        let (i, kk) = (index.clone(), k.clone());
        assert_eq!(blocking(move || i.lookup(&kk)).await.expect("lookup"), Some(CachedEntry { manifest_path: PathBuf::from("/cache/tex/ab/manifest.json") }));

        // recording again replaces, it does not duplicate
        let (i, kk) = (index.clone(), k.clone());
        blocking(move || i.record(&kk, Path::new("/cache/tex/cd/manifest.json"), 8192)).await.expect("replace");
        assert_eq!(count(&store, "SELECT count(*) FROM cache.entry").await, 1);
        assert_eq!(store.cache().total_bytes(Some(Tier::Final)).await.expect("total"), 8192);

        let (i, kk) = (index.clone(), k.clone());
        blocking(move || i.forget(&kk)).await.expect("forget");
        let (i, kk) = (index, k);
        blocking(move || i.forget(&kk)).await.expect("forgetting twice is not an error");
        assert_eq!(count(&store, "SELECT count(*) FROM cache.entry").await, 0);
    }

    #[tokio::test]
    async fn a_texture_entry_is_evicted_with_the_rest_of_the_final_tier() {
        let Some((_db, store)) = setup().await else { return };
        let index = TextureCacheIndex::new(store.clone(), Handle::current());
        let i = index.clone();
        blocking(move || i.record(&key(2), Path::new("/cache/tex/02/manifest.json"), 1000)).await.expect("record");
        let gone = store.cache().evict_to(0, Some(Tier::Final)).await.expect("evict");
        assert_eq!(gone.iter().map(|e| e.file.as_str()).collect::<Vec<_>>(), ["/cache/tex/02/manifest.json"]);
        assert_eq!(blocking(move || index.lookup(&key(2))).await.expect("lookup"), None);
    }

    #[tokio::test]
    async fn hostile_input_is_an_error_not_a_panic() {
        let Some((_db, store)) = setup().await else { return };
        let index = TextureCacheIndex::new(store, Handle::current());
        // called from async code: refused, nothing blocks
        assert!(matches!(index.lookup(&key(3)), Err(OrchError::Cache(_))));
        let i = index.clone();
        let long = format!("tex:{}", "a".repeat(300));
        assert!(blocking(move || i.record(&long, Path::new("/x/manifest.json"), 1)).await.is_err(), "a key over 256 characters");
        let i = index.clone();
        assert!(blocking(move || i.record("", Path::new("/x/manifest.json"), 1)).await.is_err(), "an empty key");
        let i = index.clone();
        assert!(blocking(move || i.record(&key(4), Path::new(""), 1)).await.is_err(), "an empty file path");
        let i = index;
        use std::os::unix::ffi::OsStringExt;
        let bad = std::ffi::OsString::from_vec(vec![b'/', 0xff, 0xfe]);
        assert!(blocking(move || i.record(&key(5), Path::new(&bad), 1)).await.is_err(), "a path that is not UTF-8");
    }
}
