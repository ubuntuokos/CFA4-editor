//! The bounded handle store and byte paging over UTF-8 text.

use crate::CtxError;

/// Bounds of the store. Every one is enforced on every `put`; none can be exceeded by input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Bytes of all stored text together; the least recently used entries go first.
    pub max_total: usize,
    /// Bytes of one entry; a larger one is refused (the caller then passes the original on).
    pub max_entry: usize,
    /// Entries at most.
    pub max_entries: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self { max_total: 64 << 20, max_entry: 32 << 20, max_entries: 256 }
    }
}

struct Entry {
    id: u64,
    text: String,
}

/// Compact JSON texts by handle id, least recently used first. Process-local: nothing is written
/// anywhere (ADR 0017: C1 has no database).
pub struct HandleStore {
    limits: Limits,
    entries: Vec<Entry>,
    next_id: u64,
    total: usize,
}

impl HandleStore {
    pub fn new(limits: Limits) -> Self {
        Self { limits, entries: Vec::new(), next_id: 1, total: 0 }
    }

    /// Store `text`; returns its id. Evicts the least recently used entries to make room.
    pub fn put(&mut self, text: String) -> Result<u64, CtxError> {
        let len = text.len();
        if len > self.limits.max_entry || len > self.limits.max_total {
            return Err(CtxError::TooLarge(len, self.limits.max_entry.min(self.limits.max_total)));
        }
        while !self.entries.is_empty() && (self.total.saturating_add(len) > self.limits.max_total || self.entries.len() >= self.limits.max_entries) {
            let old = self.entries.remove(0);
            self.total = self.total.saturating_sub(old.text.len());
        }
        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1);
        self.total = self.total.saturating_add(len);
        self.entries.push(Entry { id, text });
        Ok(id)
    }

    /// The text of `id`, marking it most recently used.
    pub fn get(&mut self, id: u64) -> Option<&str> {
        let i = self.entries.iter().position(|e| e.id == id)?;
        let e = self.entries.remove(i);
        self.entries.push(e);
        self.entries.last().map(|e| e.text.as_str())
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Bytes stored.
    pub fn total_bytes(&self) -> usize {
        self.total
    }
}

/// One page of a text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    /// Where this page starts (bytes; moved forward to a character boundary).
    pub offset: usize,
    pub text: String,
    /// Where the next page starts; `None` at the end.
    pub next_offset: Option<usize>,
    /// Bytes of the whole text.
    pub total: usize,
}

/// The page of `text` at byte `offset` of at most `limit` bytes. Never panics: an offset past the
/// end gives an empty last page, an offset inside a multi-byte character moves to the next
/// character, and the page always ends on a character boundary. A `limit` below 4 is raised to 4
/// so that every page makes progress through any UTF-8 character.
pub fn page_text(text: &str, offset: usize, limit: usize) -> Page {
    let total = text.len();
    let mut start = offset.min(total);
    while start < total && !text.is_char_boundary(start) {
        start += 1;
    }
    let mut end = start.saturating_add(limit.max(4)).min(total);
    while end > start && !text.is_char_boundary(end) {
        end -= 1;
    }
    let body = text.get(start..end).unwrap_or("").to_string();
    Page { offset: start, text: body, next_offset: (end < total).then_some(end), total }
}
