//! A small inverted index over recipe text: lowercase alphanumeric tokens, prefix matching, every
//! query token must match, results ranked by field weight and ordered deterministically.

use std::collections::{BTreeMap, BTreeSet};

use crate::limits::*;
use crate::schema::Recipe;

const W_NAME: u32 = 3;
const W_TAG: u32 = 2;
const W_OTHER: u32 = 1;

/// One search result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hit {
    pub id: String,
    pub score: u32,
}

#[derive(Debug, Default)]
pub struct SearchIndex {
    /// token -> id -> weight
    postings: BTreeMap<String, BTreeMap<String, u32>>,
    /// id -> tokens it was indexed under (to remove it again)
    tokens_of: BTreeMap<String, Vec<String>>,
}

/// Lowercase alphanumeric words of `text`, at most `limit` of them.
pub fn tokenize(text: &str, limit: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for c in text.chars() {
        if c.is_alphanumeric() {
            cur.extend(c.to_lowercase());
        } else if !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
        }
        if out.len() >= limit {
            return out;
        }
    }
    if !cur.is_empty() && out.len() < limit {
        out.push(cur);
    }
    out
}

impl SearchIndex {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.tokens_of.len()
    }

    pub fn is_empty(&self) -> bool {
        self.tokens_of.is_empty()
    }

    /// Indexes `recipe` under its id, replacing what was there.
    pub fn insert(&mut self, recipe: &Recipe) {
        self.remove(&recipe.id);
        let mut weights: BTreeMap<String, u32> = BTreeMap::new();
        let mut add = |text: &str, w: u32| {
            for t in tokenize(text, 256) {
                let e = weights.entry(t).or_insert(0);
                *e = (*e).max(w);
            }
        };
        add(&recipe.name, W_NAME);
        for t in &recipe.tags {
            add(t, W_TAG);
        }
        add(&recipe.id, W_OTHER);
        add(recipe.category.as_str(), W_OTHER);
        add(&recipe.summary, W_OTHER);
        // what moves and what it moves (J-5): the property names and the slot names
        for s in &recipe.steps {
            add(s.property.as_str(), W_OTHER);
            add(&s.target, W_OTHER);
        }
        let mut toks = Vec::with_capacity(weights.len());
        for (t, w) in weights {
            self.postings.entry(t.clone()).or_default().insert(recipe.id.clone(), w);
            toks.push(t);
        }
        self.tokens_of.insert(recipe.id.clone(), toks);
    }

    pub fn remove(&mut self, id: &str) {
        let Some(toks) = self.tokens_of.remove(id) else { return };
        for t in toks {
            if let Some(m) = self.postings.get_mut(&t) {
                m.remove(id);
                if m.is_empty() {
                    self.postings.remove(&t);
                }
            }
        }
    }

    /// Ids matching every token of `query` (as a prefix of an indexed token), best first, then by id.
    /// An empty query returns nothing. `limit` is capped at [`MAX_RECIPES`] (the most ids the index can hold).
    pub fn query(&self, query: &str, limit: usize) -> Vec<Hit> {
        let query: String = query.chars().take(MAX_QUERY_CHARS).collect();
        let qt = tokenize(&query, MAX_QUERY_TOKENS);
        if qt.is_empty() {
            return Vec::new();
        }
        let mut result: Option<BTreeMap<String, u32>> = None;
        for q in &qt {
            let mut m: BTreeMap<String, u32> = BTreeMap::new();
            for (tok, ids) in self.postings.range(q.clone()..) {
                if !tok.starts_with(q.as_str()) {
                    break;
                }
                for (id, w) in ids {
                    let e = m.entry(id.clone()).or_insert(0);
                    *e = (*e).max(*w);
                }
            }
            result = Some(match result {
                None => m,
                Some(prev) => {
                    let keep: BTreeSet<&String> = m.keys().collect();
                    prev.into_iter()
                        .filter(|(id, _)| keep.contains(id))
                        .map(|(id, s)| {
                            let add = m.get(&id).copied().unwrap_or(0);
                            (id, s.saturating_add(add))
                        })
                        .collect()
                }
            });
        }
        let mut hits: Vec<Hit> = result.unwrap_or_default().into_iter().map(|(id, score)| Hit { id, score }).collect();
        hits.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.id.cmp(&b.id)));
        hits.truncate(limit.min(MAX_RECIPES));
        hits
    }
}
