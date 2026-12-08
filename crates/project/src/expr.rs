//! CFX expressions of a project (plan CFA4-AX-INTERPRETER-001, X3; schema v20).
//!
//! The project keeps an expression's *source text*, its name, its SHA-256 and its parameter values.
//! It never keeps the approval: "approved on this machine" is machine-local state of the engine
//! (N3-7′). Loading a project never runs an expression. A project with none has no `expressions`
//! section at all: the field is skipped when empty.
//!
//! Everything read from a project file is hostile: [`Expressions::sanitize`] drops what exceeds the
//! limits instead of refusing the project. The stored `sha256` is informational; the engine hashes
//! the source again before it decides anything.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Most expressions one project may hold.
pub const MAX_EXPRESSIONS: usize = 1_000;
/// Longest source in bytes (the language's own limit, `cfa4_cfx::MAX_SOURCE_BYTES`).
pub const MAX_SOURCE: usize = 64 * 1024;
/// Longest name or parameter name in bytes.
pub const MAX_TEXT: usize = 256;
/// Most parameter values per expression.
pub const MAX_PARAMS: usize = 256;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Expression {
    pub id: u64,
    pub name: String,
    pub source: String,
    /// SHA-256 of `source` (lowercase hex) when it was saved; informational.
    #[serde(default)]
    pub sha256: String,
    /// Parameter name → one number (float, int, bool as 0 or 1) or three (vec3).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub params: BTreeMap<String, Vec<f64>>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Expressions {
    #[serde(default)]
    pub items: Vec<Expression>,
}

impl Expressions {
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn get(&self, id: u64) -> Option<&Expression> {
        self.items.iter().find(|e| e.id == id)
    }

    pub fn get_mut(&mut self, id: u64) -> Option<&mut Expression> {
        self.items.iter_mut().find(|e| e.id == id)
    }

    /// Drop what exceeds the limits (called after a project is read). Returns how many things were dropped.
    pub fn sanitize(&mut self) -> usize {
        let mut dropped = 0;
        if self.items.len() > MAX_EXPRESSIONS {
            dropped += self.items.len() - MAX_EXPRESSIONS;
            self.items.truncate(MAX_EXPRESSIONS);
        }
        let before = self.items.len();
        self.items.retain(|e| e.source.len() <= MAX_SOURCE);
        dropped += before - self.items.len();
        for e in &mut self.items {
            if e.name.len() > MAX_TEXT {
                let mut end = MAX_TEXT;
                while !e.name.is_char_boundary(end) {
                    end -= 1;
                }
                e.name.truncate(end);
                dropped += 1;
            }
            let n = e.params.len();
            e.params.retain(|k, v| k.len() <= MAX_TEXT && matches!(v.len(), 1 | 3) && v.iter().all(|x| x.is_finite()));
            while e.params.len() > MAX_PARAMS {
                let last = e.params.keys().next_back().cloned();
                if let Some(k) = last {
                    e.params.remove(&k);
                }
            }
            dropped += n - e.params.len();
        }
        dropped
    }
}
