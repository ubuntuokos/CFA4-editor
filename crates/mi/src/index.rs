//! The engine's door to the media index (layer L2, no database).
//!
//! The engine (L4) cannot reach `cfa4-store` (L5), so it calls the [`MediaIndex`] trait; the
//! application (L6) injects the PostgreSQL implementation, tests use [`MemoryIndex`]. The first
//! output of F1 is metadata and text search: a text query returns the segments whose transcript
//! contains every word, each with its exact [`TimeAnchor`] and its [`Provenance`]. A hit is a
//! match, never proof of fact: machine text stays marked as machine text.

use std::collections::BTreeMap;
use std::sync::{Mutex, PoisonError};

use serde::{Deserialize, Serialize};

use crate::map::{MAX_MAP_PATHS, MAX_MAP_SEGMENTS, MapAsset, MapAssets, MapSegment, SegmentKind, cut_text};
use crate::{IndexState, MiError, Provenance, TimeAnchor};

/// A path longer than this is refused.
const MAX_PATH: usize = 4096;
/// A query text longer than this is refused (characters).
const MAX_QUERY: usize = 1024;
/// At most this many words of a query count.
const MAX_WORDS: usize = 32;
/// At most this many hits come back.
pub const MAX_HITS: usize = 200;
/// A transcript line longer than this is refused by the in-memory index.
const MAX_LINE: usize = 65_536;

/// How soon an index request should run: speculative idle-time work (`P2`) or at the user's
/// request (`P1`), the task classes of `cfa4-tasks`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IndexPriority {
    Idle,
    Requested,
}

/// Where one media file is in the index.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AssetStatus {
    pub asset_id: String,
    pub path: String,
    pub state: IndexState,
    /// How many segments of the active generation carry text.
    pub text_segments: u64,
}

/// A text search: every word must occur (case and accent insensitive).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextQuery {
    pub text: String,
    pub limit: usize,
    /// Only this media file, when set.
    pub path: Option<String>,
}

impl TextQuery {
    /// The checked words of the query, lowercased and without accents.
    pub fn words(&self) -> Result<Vec<String>, MiError> {
        if self.text.chars().count() > MAX_QUERY || self.text.contains('\0') {
            return Err(MiError::InvalidRequest(format!("the query is at most {MAX_QUERY} characters")));
        }
        if self.limit == 0 || self.limit > MAX_HITS {
            return Err(MiError::InvalidRequest(format!("limit must be 1..={MAX_HITS}")));
        }
        let words: Vec<String> = fold(&self.text).split_whitespace().map(str::to_owned).collect();
        if words.is_empty() {
            return Err(MiError::InvalidRequest("the query has no words".into()));
        }
        if words.len() > MAX_WORDS {
            return Err(MiError::InvalidRequest(format!("a query has at most {MAX_WORDS} words")));
        }
        Ok(words)
    }
}

/// One matching segment.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchHit {
    pub asset_id: String,
    pub path: String,
    pub anchor: TimeAnchor,
    pub text: String,
    pub provenance: Provenance,
}

/// What the engine needs from the index. Calls are blocking and bounded; a failure is a value, and
/// "not available" ([`MiError::Unavailable`]) never stops editing.
pub trait MediaIndex: Send + Sync {
    /// Ask for a media file to be indexed (the file is registered, the work is queued).
    fn request_index(&self, path: &str, priority: IndexPriority) -> Result<AssetStatus, MiError>;
    /// The state of one file, or of every indexed file when `path` is `None`.
    fn status(&self, path: Option<&str>) -> Result<Vec<AssetStatus>, MiError>;
    /// Segments whose text contains every word of the query, in path and time order.
    fn search(&self, query: &TextQuery) -> Result<Vec<SearchHit>, MiError>;
    /// The segments of the active generation of each of `paths` (at most [`MAX_MAP_PATHS`]), for
    /// the map command.
    fn segments(&self, paths: &[String]) -> Result<MapAssets, MiError>;
}

/// The checks of a [`MediaIndex::segments`] request.
pub fn check_map_paths(paths: &[String]) -> Result<(), MiError> {
    if paths.len() > MAX_MAP_PATHS {
        return Err(MiError::InvalidRequest(format!("at most {MAX_MAP_PATHS} paths are asked for at once")));
    }
    paths.iter().try_for_each(|p| check_path(p))
}

fn check_path(path: &str) -> Result<(), MiError> {
    if path.is_empty() || path.chars().count() > MAX_PATH || path.contains('\0') {
        return Err(MiError::InvalidRequest(format!("a path is 1..={MAX_PATH} characters without NUL")));
    }
    Ok(())
}

/// Lowercase and drop the accents of the Latin letters Hungarian and its neighbours use, so
/// "árvíztűrő" and "arvizturo" meet. (The database does the same with `unaccent`.)
pub fn fold(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'ö' | 'õ' | 'ő' => 'o',
            'ú' | 'ù' | 'û' | 'ü' | 'ű' => 'u',
            other => other,
        })
        .collect()
}

#[derive(Debug)]
struct MemoryAsset {
    id: String,
    state: IndexState,
    lines: Vec<(TimeAnchor, String, Provenance)>,
    segments: Vec<(SegmentKind, TimeAnchor, Provenance)>,
    missing: bool,
}

/// An index in memory for tests and for hosts without a database. Its "indexing" is a state
/// change; the lines a stage would write are added with [`MemoryIndex::add_text`].
#[derive(Debug, Default)]
pub struct MemoryIndex {
    assets: Mutex<BTreeMap<String, MemoryAsset>>,
}

impl MemoryIndex {
    pub fn new() -> Self {
        Self::default()
    }

    /// Add a segment without text (what the shot or scene stage does) to a requested file.
    pub fn add_segment(&self, path: &str, kind: SegmentKind, anchor: TimeAnchor, provenance: Provenance) -> Result<(), MiError> {
        check_path(path)?;
        let mut assets = self.assets.lock().unwrap_or_else(PoisonError::into_inner);
        let asset = assets.get_mut(path).ok_or_else(|| MiError::InvalidRequest("the file was not requested for indexing".into()))?;
        asset.segments.push((kind, anchor, provenance));
        asset.state = IndexState::Indexed;
        Ok(())
    }

    /// Say that the last re-scan did not find the file.
    pub fn set_missing(&self, path: &str, missing: bool) -> Result<(), MiError> {
        check_path(path)?;
        let mut assets = self.assets.lock().unwrap_or_else(PoisonError::into_inner);
        let asset = assets.get_mut(path).ok_or_else(|| MiError::InvalidRequest("the file was not requested for indexing".into()))?;
        asset.missing = missing;
        Ok(())
    }

    /// Forget a file (what a content change does to the old asset: it loses its path).
    pub fn forget(&self, path: &str) {
        self.assets.lock().unwrap_or_else(PoisonError::into_inner).remove(path);
    }

    /// Add a transcript line to a registered file and mark it indexed (what the transcript stage
    /// does). The file must have been requested first.
    pub fn add_text(&self, path: &str, anchor: TimeAnchor, text: &str, provenance: Provenance) -> Result<(), MiError> {
        check_path(path)?;
        if text.chars().count() > MAX_LINE || text.contains('\0') {
            return Err(MiError::InvalidRequest(format!("a text line is at most {MAX_LINE} characters")));
        }
        let mut assets = self.assets.lock().unwrap_or_else(PoisonError::into_inner);
        let asset = assets.get_mut(path).ok_or_else(|| MiError::InvalidRequest("the file was not requested for indexing".into()))?;
        asset.lines.push((anchor, text.to_owned(), provenance));
        asset.state = IndexState::Indexed;
        Ok(())
    }
}

fn status_of(path: &str, asset: &MemoryAsset) -> AssetStatus {
    AssetStatus { asset_id: asset.id.clone(), path: path.to_owned(), state: asset.state, text_segments: u64::try_from(asset.lines.len()).unwrap_or(u64::MAX) }
}

impl MediaIndex for MemoryIndex {
    fn request_index(&self, path: &str, _priority: IndexPriority) -> Result<AssetStatus, MiError> {
        check_path(path)?;
        let mut assets = self.assets.lock().unwrap_or_else(PoisonError::into_inner);
        let next = assets.len();
        let asset = assets.entry(path.to_owned()).or_insert_with(|| MemoryAsset {
            id: format!("mem-{next}"),
            state: IndexState::Pending,
            lines: Vec::new(),
            segments: Vec::new(),
            missing: false,
        });
        Ok(status_of(path, asset))
    }

    fn status(&self, path: Option<&str>) -> Result<Vec<AssetStatus>, MiError> {
        let assets = self.assets.lock().unwrap_or_else(PoisonError::into_inner);
        match path {
            Some(p) => {
                check_path(p)?;
                Ok(assets.get(p).map(|a| status_of(p, a)).into_iter().collect())
            }
            None => Ok(assets.iter().map(|(p, a)| status_of(p, a)).collect()),
        }
    }

    fn search(&self, query: &TextQuery) -> Result<Vec<SearchHit>, MiError> {
        let words = query.words()?;
        if let Some(p) = &query.path {
            check_path(p)?;
        }
        let assets = self.assets.lock().unwrap_or_else(PoisonError::into_inner);
        let mut hits = Vec::new();
        for (path, asset) in assets.iter().filter(|(p, _)| query.path.as_ref().is_none_or(|only| only == *p)) {
            for (anchor, text, provenance) in &asset.lines {
                let folded = fold(text);
                if words.iter().all(|w| folded.contains(w.as_str())) {
                    hits.push(SearchHit { asset_id: asset.id.clone(), path: path.clone(), anchor: *anchor, text: text.clone(), provenance: *provenance });
                }
            }
        }
        hits.sort_by_key(|h| (h.path.clone(), h.anchor.start().0));
        hits.truncate(query.limit);
        Ok(hits)
    }

    fn segments(&self, paths: &[String]) -> Result<MapAssets, MiError> {
        check_map_paths(paths)?;
        let assets = self.assets.lock().unwrap_or_else(PoisonError::into_inner);
        let wanted: std::collections::BTreeSet<&String> = paths.iter().collect();
        let mut out = MapAssets::default();
        let mut room = MAX_MAP_SEGMENTS;
        for path in wanted {
            let Some(asset) = assets.get(path) else { continue };
            let lines = asset
                .lines
                .iter()
                .enumerate()
                .map(|(i, (anchor, text, provenance))| (format!("{}-line-{i}", asset.id), SegmentKind::Speech, *anchor, *provenance, Some(cut_text(text))));
            let others =
                asset.segments.iter().enumerate().map(|(i, (kind, anchor, provenance))| (format!("{}-seg-{i}", asset.id), *kind, *anchor, *provenance, None));
            let mut segments: Vec<MapSegment> = lines
                .chain(others)
                .map(|(id, kind, anchor, provenance, text)| MapSegment {
                    id,
                    kind,
                    anchor,
                    provenance,
                    text,
                    lang: None,
                    speaker_name: None,
                    evidence: Vec::new(),
                })
                .collect();
            segments.sort_by(|a, b| (a.anchor.start().0, a.anchor.end().0, &a.id).cmp(&(b.anchor.start().0, b.anchor.end().0, &b.id)));
            if segments.len() > room {
                segments.truncate(room);
                out.truncated = true;
            }
            room -= segments.len();
            out.assets.push(MapAsset { asset_id: asset.id.clone(), path: path.clone(), state: asset.state, missing: asset.missing, segments });
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use cfa4_time::Tick;

    use super::*;

    fn anchor(a: i64, b: i64) -> TimeAnchor {
        TimeAnchor::new(Tick(a), Tick(b)).expect("anchor")
    }

    fn q(text: &str) -> TextQuery {
        TextQuery { text: text.into(), limit: 10, path: None }
    }

    #[test]
    fn a_requested_file_is_pending_until_its_text_arrives() {
        let ix = MemoryIndex::new();
        let st = ix.request_index("/m/a.mov", IndexPriority::Requested).expect("request");
        assert_eq!((st.state, st.text_segments), (IndexState::Pending, 0));
        assert_eq!(ix.request_index("/m/a.mov", IndexPriority::Idle).expect("again").asset_id, st.asset_id, "the same file is the same asset");
        ix.add_text("/m/a.mov", anchor(0, 10), "Jó napot kívánok", Provenance::AiGenerated).expect("text");
        assert_eq!(ix.status(Some("/m/a.mov")).expect("status")[0].state, IndexState::Indexed);
        assert!(ix.status(Some("/m/none.mov")).expect("status").is_empty());
        assert!(ix.add_text("/m/none.mov", anchor(0, 1), "x", Provenance::Human).is_err());
    }

    #[test]
    fn search_needs_every_word_ignores_case_and_accents_and_keeps_provenance() {
        let ix = MemoryIndex::new();
        ix.request_index("/m/a.mov", IndexPriority::Idle).expect("a");
        ix.request_index("/m/b.mov", IndexPriority::Idle).expect("b");
        ix.add_text("/m/b.mov", anchor(50, 60), "Árvíztűrő tükörfúrógép", Provenance::Human).expect("b1");
        ix.add_text("/m/a.mov", anchor(20, 30), "a kutya a parton fut", Provenance::AiGenerated).expect("a2");
        ix.add_text("/m/a.mov", anchor(0, 10), "kutya a parton", Provenance::SourceDerived).expect("a1");
        let hits = ix.search(&q("PARTON kutya")).expect("search");
        assert_eq!(
            hits.iter().map(|h| (h.path.as_str(), h.anchor.start().0)).collect::<Vec<_>>(),
            vec![("/m/a.mov", 0), ("/m/a.mov", 20)],
            "path and time order"
        );
        assert_eq!(hits[1].provenance, Provenance::AiGenerated, "machine text stays marked");
        assert_eq!(ix.search(&q("arvizturo")).expect("accents")[0].text, "Árvíztűrő tükörfúrógép");
        assert!(ix.search(&q("kutya macska")).expect("all words").is_empty());
        let only = ix.search(&TextQuery { text: "kutya".into(), limit: 1, path: Some("/m/a.mov".into()) }).expect("limit");
        assert_eq!(only.len(), 1);
    }

    #[test]
    fn hostile_requests_are_refused() {
        let ix = MemoryIndex::new();
        assert!(ix.search(&q("   ")).is_err());
        assert!(ix.search(&TextQuery { text: "a".into(), limit: 0, path: None }).is_err());
        assert!(ix.search(&TextQuery { text: "a".into(), limit: MAX_HITS + 1, path: None }).is_err());
        assert!(ix.search(&q(&"a ".repeat(MAX_WORDS + 1))).is_err());
        assert!(ix.search(&q(&"a".repeat(MAX_QUERY + 1))).is_err());
        assert!(ix.search(&q("a\0b")).is_err());
        assert!(ix.request_index("", IndexPriority::Idle).is_err());
        assert!(ix.request_index(&"p".repeat(MAX_PATH + 1), IndexPriority::Idle).is_err());
        assert!(ix.status(Some("")).is_err());
    }
}
