//! The first two index stages, as pure functions over what the caller hands in (layer L2):
//! the sampled content hash ([`hash_stage`]) and the container facts ([`metadata_stage`]).
//!
//! The stage order, the queue checkpoints and the rows live elsewhere (`cfa4_tasks::index` and
//! `cfa4-store`); this module only does the work of one stage and reports a value the caller can
//! store. Media is reached through [`MediaSource`] and [`MetadataProbe`], so the stages are tested
//! without files and the application plugs in the real container reader.

use std::fs::File;
use std::io::{Read, Seek};
use std::sync::atomic::{AtomicBool, Ordering};

use cfa4_time::Tick;
use serde::{Deserialize, Serialize};

use crate::MiError;
use crate::hash::{ContentHash, sampled_sha256};

/// A seekable reader the hash can sample.
pub trait ReadSeek: Read + Seek + Send {}
impl<T: Read + Seek + Send> ReadSeek for T {}

/// Where the bytes of a media file come from.
pub trait MediaSource: Send + Sync {
    /// Open `path` for reading and return the reader with the file's size, as the file system
    /// reports it. The hash fails if the reader then has another length (the file changed).
    fn open(&self, path: &str) -> Result<(Box<dyn ReadSeek>, u64), MiError>;
}

/// The file system.
#[derive(Clone, Copy, Debug, Default)]
pub struct FsSource;

impl MediaSource for FsSource {
    fn open(&self, path: &str) -> Result<(Box<dyn ReadSeek>, u64), MiError> {
        let file = File::open(path)?;
        let size = file.metadata()?.len();
        Ok((Box::new(file), size))
    }
}

/// What the container says about a media file.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaFacts {
    /// The longest stream or the container duration, in exact ticks; `None` for a still image.
    pub duration: Option<Tick>,
    /// The container or format name as the reader reports it ("mov", "matroska", "wav").
    pub format: Option<String>,
}

/// Reads the facts of a media file; the application implements it with the container readers.
pub trait MetadataProbe: Send + Sync {
    fn probe(&self, path: &str) -> Result<MediaFacts, MiError>;
}

/// A format name longer than this is refused (it comes from a file).
const MAX_FORMAT: usize = 128;

/// The `sha256s1` hash of the file at `path`. Stops before reading when `cancel` is set.
pub fn hash_stage(source: &dyn MediaSource, path: &str, cancel: &AtomicBool) -> Result<ContentHash, MiError> {
    if cancel.load(Ordering::Relaxed) {
        return Err(MiError::Cancelled);
    }
    let (mut reader, size) = source.open(path)?;
    sampled_sha256(&mut reader, size)
}

/// The container facts of `path`, checked: the values come from a file and are hostile until they
/// are, so a negative duration or an oversized or control-character format name is refused.
pub fn metadata_stage(probe: &dyn MetadataProbe, path: &str) -> Result<MediaFacts, MiError> {
    let facts = probe.probe(path)?;
    if facts.duration.is_some_and(|d| d.0 < 0) {
        return Err(MiError::BadFacts("the duration is negative"));
    }
    if facts.format.as_deref().is_some_and(|f| f.is_empty() || f.chars().count() > MAX_FORMAT || f.chars().any(char::is_control)) {
        return Err(MiError::BadFacts("the format name is empty, too long or has control characters"));
    }
    Ok(facts)
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

    struct Mem(Vec<u8>);
    impl MediaSource for Mem {
        fn open(&self, _: &str) -> Result<(Box<dyn ReadSeek>, u64), MiError> {
            Ok((Box::new(Cursor::new(self.0.clone())), self.0.len() as u64))
        }
    }

    struct Lies;
    impl MediaSource for Lies {
        fn open(&self, _: &str) -> Result<(Box<dyn ReadSeek>, u64), MiError> {
            Ok((Box::new(Cursor::new(vec![1u8; 10])), 99))
        }
    }

    struct Fixed(MediaFacts);
    impl MetadataProbe for Fixed {
        fn probe(&self, _: &str) -> Result<MediaFacts, MiError> {
            Ok(self.0.clone())
        }
    }

    #[test]
    fn the_hash_stage_hashes_what_the_source_gives_and_stops_when_cancelled() {
        let cancel = AtomicBool::new(false);
        let a = hash_stage(&Mem(vec![7; 5000]), "x", &cancel).expect("hash");
        assert_eq!(a, sampled_sha256(&mut Cursor::new(vec![7u8; 5000]), 5000).expect("direct"));
        assert_ne!(a, hash_stage(&Mem(vec![8; 5000]), "x", &cancel).expect("other"));
        cancel.store(true, Ordering::Relaxed);
        assert!(hash_stage(&Mem(vec![7; 5000]), "x", &cancel).is_err());
        assert!(hash_stage(&Lies, "x", &AtomicBool::new(false)).is_err(), "a file that changed under the reader");
    }

    #[test]
    fn a_missing_file_is_an_error_not_a_panic() {
        assert!(hash_stage(&FsSource, "/nonexistent/cfa4-test-file", &AtomicBool::new(false)).is_err());
    }

    #[test]
    fn hostile_probe_output_is_refused() {
        let ok = MediaFacts { duration: Some(Tick(254_016_000_000)), format: Some("mov".into()) };
        assert_eq!(metadata_stage(&Fixed(ok.clone()), "x").expect("ok"), ok);
        assert!(metadata_stage(&Fixed(MediaFacts { duration: Some(Tick(-1)), format: None }), "x").is_err());
        assert!(metadata_stage(&Fixed(MediaFacts { duration: None, format: Some(String::new()) }), "x").is_err());
        assert!(metadata_stage(&Fixed(MediaFacts { duration: None, format: Some("a\nb".into()) }), "x").is_err());
        assert!(metadata_stage(&Fixed(MediaFacts { duration: None, format: Some("x".repeat(MAX_FORMAT + 1)) }), "x").is_err());
        assert_eq!(metadata_stage(&Fixed(MediaFacts::default()), "x").expect("still image"), MediaFacts::default());
    }
}
