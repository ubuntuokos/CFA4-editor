//! In-memory handles: the full text of a cut result, kept for the life of the MCP process.

use std::collections::{HashMap, VecDeque};
use std::fmt;

use crate::error::CtxError;

/// The most a single page returns (bytes). A larger `limit` is cut to this.
pub const MAX_PAGE: usize = 1 << 20;

/// A reference to a kept output: `ctx://<run_tag>-<n>`. The tag is per store (per process run), so a
/// reference from an earlier run is `NotFound`, never somebody else's output.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CtxRef {
    run_tag: u64,
    n: u64,
}

impl fmt::Display for CtxRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ctx://{:08x}-{}", self.run_tag & 0xffff_ffff, self.n)
    }
}

/// A parsed `ctx://id?offset=&limit=` (or a bare `id`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedUri {
    pub id: String,
    pub offset: Option<usize>,
    pub limit: Option<usize>,
}

impl ParsedUri {
    pub fn parse(text: &str) -> Result<Self, CtxError> {
        let bad = || CtxError::BadRef(text.chars().take(80).collect());
        let rest = text.trim().strip_prefix("ctx://").unwrap_or(text.trim());
        let (id, query) = match rest.split_once('?') {
            Some((i, q)) => (i, Some(q)),
            None => (rest, None),
        };
        if id.is_empty() || id.len() > 40 || !id.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-') {
            return Err(bad());
        }
        let (mut offset, mut limit) = (None, None);
        for pair in query.into_iter().flat_map(|q| q.split('&')) {
            let (k, v) = pair.split_once('=').ok_or_else(bad)?;
            let v: usize = v.parse().map_err(|_| bad())?;
            match k {
                "offset" => offset = Some(v),
                "limit" => limit = Some(v),
                _ => return Err(bad()),
            }
        }
        Ok(Self { id: id.to_string(), offset, limit })
    }
}

/// One page of a kept output.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Page {
    pub content: String,
    /// Byte offset of the first byte of `content` (moved forward to a character boundary).
    pub offset: usize,
    /// Byte offset just past `content`.
    pub end: usize,
    pub total: usize,
    /// Where the next page starts; `None` at the end.
    pub next_offset: Option<usize>,
}

struct Entry {
    text: String,
}

/// Bounded store: least-recently-used entries are dropped when the byte cap is exceeded.
pub struct HandleStore {
    run_tag: u64,
    next: u64,
    cap_bytes: usize,
    used: usize,
    entries: HashMap<u64, Entry>,
    order: VecDeque<u64>,
}

impl HandleStore {
    /// `run_tag` should differ between process runs (a time or pid mix); `cap_bytes` bounds the memory.
    pub fn new(run_tag: u64, cap_bytes: usize) -> Self {
        Self { run_tag, next: 1, cap_bytes, used: 0, entries: HashMap::new(), order: VecDeque::new() }
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Bytes currently kept.
    pub fn used(&self) -> usize {
        self.used
    }

    /// Keep `text`; older entries make room. A text larger than the whole cap is an error.
    pub fn insert(&mut self, text: String) -> Result<CtxRef, CtxError> {
        if text.len() > self.cap_bytes {
            return Err(CtxError::TooLargeToKeep { size: text.len(), cap: self.cap_bytes });
        }
        while self.used.saturating_add(text.len()) > self.cap_bytes {
            let Some(old) = self.order.pop_front() else { break };
            if let Some(e) = self.entries.remove(&old) {
                self.used = self.used.saturating_sub(e.text.len());
            }
        }
        let n = self.next;
        self.next = self.next.saturating_add(1);
        self.used = self.used.saturating_add(text.len());
        self.entries.insert(n, Entry { text });
        self.order.push_back(n);
        Ok(CtxRef { run_tag: self.run_tag, n })
    }

    fn key(&self, id: &str) -> Result<u64, CtxError> {
        let nf = || CtxError::NotFound(id.to_string());
        let (run_tag, n) = id.split_once('-').ok_or_else(nf)?;
        let run_tag = u64::from_str_radix(run_tag, 16).map_err(|_| nf())?;
        if run_tag != self.run_tag & 0xffff_ffff {
            return Err(nf());
        }
        n.parse().map_err(|_| nf())
    }

    /// Read a page by id (`<run_tag>-<n>`), `limit` bytes from `offset`. Offsets inside a multi-byte
    /// character move forward to the next boundary; a page never splits a character. A read counts as
    /// use for the eviction order.
    pub fn read(&mut self, id: &str, offset: usize, limit: usize) -> Result<Page, CtxError> {
        let key = self.key(id)?;
        let text = &self.entries.get(&key).ok_or_else(|| CtxError::NotFound(id.to_string()))?.text;
        let total = text.len();
        let mut start = offset.min(total);
        while start < total && !text.is_char_boundary(start) {
            start += 1;
        }
        let limit = limit.clamp(1, MAX_PAGE);
        let mut end = start.saturating_add(limit).min(total);
        while end > start && !text.is_char_boundary(end) {
            end -= 1;
        }
        if end == start && start < total {
            // a limit smaller than one character: return that character
            end = start + 1;
            while end < total && !text.is_char_boundary(end) {
                end += 1;
            }
        }
        let content = text.get(start..end).unwrap_or_default().to_string();
        if let Some(pos) = self.order.iter().position(|k| *k == key) {
            self.order.remove(pos);
            self.order.push_back(key);
        }
        Ok(Page { content, offset: start, end, total, next_offset: (end < total).then_some(end) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id_of(r: &CtxRef) -> String {
        r.to_string().trim_start_matches("ctx://").to_string()
    }

    #[test]
    fn pages_cover_the_text_without_splitting_characters() {
        let mut s = HandleStore::new(7, 1 << 20);
        let text = "aé€😀b".repeat(50);
        let id = id_of(&s.insert(text.clone()).unwrap());
        let (mut off, mut out) = (0, String::new());
        loop {
            let p = s.read(&id, off, 7).unwrap();
            out.push_str(&p.content);
            match p.next_offset {
                Some(n) => off = n,
                None => break,
            }
        }
        assert_eq!(out, text);
    }

    #[test]
    fn a_tiny_limit_still_makes_progress() {
        let mut s = HandleStore::new(1, 1 << 20);
        let id = id_of(&s.insert("😀😀".into()).unwrap());
        let p = s.read(&id, 0, 1).unwrap();
        assert_eq!(p.content, "😀");
        assert_eq!(p.next_offset, Some(4));
        let p = s.read(&id, 1, 1).unwrap();
        assert_eq!(p.offset, 4);
    }

    #[test]
    fn offset_past_the_end_is_an_empty_last_page() {
        let mut s = HandleStore::new(1, 1 << 20);
        let id = id_of(&s.insert("abc".into()).unwrap());
        let p = s.read(&id, 99, 10).unwrap();
        assert_eq!((p.content.as_str(), p.next_offset, p.total), ("", None, 3));
    }

    #[test]
    fn the_least_recently_used_entry_is_dropped_first() {
        let mut s = HandleStore::new(1, 10);
        let a = id_of(&s.insert("aaaa".into()).unwrap());
        let b = id_of(&s.insert("bbbb".into()).unwrap());
        s.read(&a, 0, 1).unwrap(); // a is now newer than b
        let _c = s.insert("cccc".into()).unwrap();
        assert!(s.read(&a, 0, 1).is_ok());
        assert_eq!(s.read(&b, 0, 1), Err(CtxError::NotFound(b)));
        assert!(s.used() <= 10);
    }

    #[test]
    fn too_large_text_is_refused_and_nothing_is_evicted() {
        let mut s = HandleStore::new(1, 8);
        let a = id_of(&s.insert("aaaa".into()).unwrap());
        assert!(matches!(s.insert("x".repeat(9)), Err(CtxError::TooLargeToKeep { .. })));
        assert!(s.read(&a, 0, 1).is_ok());
    }

    #[test]
    fn a_reference_from_another_run_is_not_found() {
        let mut a = HandleStore::new(1, 100);
        let id = id_of(&a.insert("x".into()).unwrap());
        let mut b = HandleStore::new(2, 100);
        b.insert("y".into()).unwrap();
        assert!(matches!(b.read(&id, 0, 1), Err(CtxError::NotFound(_))));
    }

    #[test]
    fn uri_parsing_accepts_bare_ids_and_queries_and_rejects_the_rest() {
        let p = ParsedUri::parse("ctx://0000000a-3?offset=10&limit=5").unwrap();
        assert_eq!((p.id.as_str(), p.offset, p.limit), ("0000000a-3", Some(10), Some(5)));
        assert_eq!(ParsedUri::parse("0000000a-3").unwrap().offset, None);
        for bad in ["", "ctx://", "ctx://x y", "ctx://a-1?offset=-1", "ctx://a-1?foo=1", "ctx://a-1?offset", "../etc/passwd", &"a".repeat(41)] {
            assert!(ParsedUri::parse(bad).is_err(), "{bad}");
        }
    }
}
