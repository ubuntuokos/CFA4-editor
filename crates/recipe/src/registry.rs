//! The recipe registry: versions per id, search, duplicate detection and approval state.
//!
//! Every fallible step runs before anything is changed, so a rejected import leaves the registry
//! exactly as it was. Imports always start as `Draft`; only [`Registry::set_approval`] changes the
//! state, and only along the allowed transitions.

use std::collections::BTreeMap;

use crate::artifact::{ApprovalStatus, ArtifactMeta, RecipeUse};
use crate::error::{ErrorClass, RecipeError};
use crate::limits::*;
use crate::parse::{content_hash, normalize, parse_recipe};
use crate::schema::Recipe;
use crate::search::{Hit, SearchIndex};
use crate::validate::validate;

/// A stored version.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub meta: ArtifactMeta,
    pub recipe: Recipe,
}

/// What an accepted import did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ImportOutcome {
    /// A new id.
    Added(ArtifactMeta),
    /// A known id with changed content: version + 1.
    NewVersion(ArtifactMeta),
    /// The same content under the same id: nothing changed.
    Unchanged(ArtifactMeta),
}

#[derive(Debug, Default)]
pub struct Registry {
    versions: BTreeMap<String, Vec<Entry>>,
    /// content hash -> (id, version)
    by_hash: BTreeMap<String, (String, u32)>,
    index: SearchIndex,
}

impl Registry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Number of recipe ids.
    pub fn len(&self) -> usize {
        self.versions.len()
    }

    pub fn is_empty(&self) -> bool {
        self.versions.is_empty()
    }

    /// Parses `bytes` and stores the recipe. See [`ImportOutcome`]; the same content under another id
    /// is rejected as a duplicate (class [`ErrorClass::Duplicate`]).
    pub fn import_bytes(&mut self, bytes: &[u8]) -> Result<ImportOutcome, RecipeError> {
        let recipe = parse_recipe(bytes)?;
        self.import(recipe)
    }

    pub fn import(&mut self, mut recipe: Recipe) -> Result<ImportOutcome, RecipeError> {
        normalize(&mut recipe);
        validate(&recipe)?;
        let hash = content_hash(&recipe)?;
        if let Some((other, ver)) = self.by_hash.get(&hash) {
            let same_id = *other == recipe.id;
            let is_latest = self.latest(other).is_some_and(|e| e.meta.version == *ver);
            if same_id && is_latest {
                return match self.get(other, *ver).map(|e| e.meta.clone()) {
                    Some(m) => Ok(ImportOutcome::Unchanged(m)),
                    None => Err(RecipeError::new(ErrorClass::Storage, "RECIPE_INDEX_INCONSISTENT", "hash index points at a missing version")),
                };
            }
            if !same_id {
                return Err(RecipeError::new(
                    ErrorClass::Duplicate,
                    "RECIPE_DUPLICATE_CONTENT",
                    format!("identical content is already registered as '{other}'"),
                )
                .at(format!("id={}", recipe.id)));
            }
            // Same id, content of an older version: going back is a new version, not a no-op.
        }
        let existing = self.versions.get(&recipe.id);
        let (version, parent) = match existing {
            None => {
                if self.versions.len() >= MAX_RECIPES {
                    return Err(RecipeError::new(ErrorClass::Storage, "RECIPE_REGISTRY_FULL", format!("the registry holds {MAX_RECIPES} recipes")));
                }
                (1u32, None)
            }
            Some(v) => {
                if v.len() >= MAX_VERSIONS {
                    return Err(RecipeError::new(
                        ErrorClass::Storage,
                        "RECIPE_TOO_MANY_VERSIONS",
                        format!("'{}' already has {MAX_VERSIONS} versions", recipe.id),
                    ));
                }
                let last = v.last().map(|e| e.meta.version).unwrap_or(0);
                (last.saturating_add(1), Some(last))
            }
        };
        let meta = ArtifactMeta { id: recipe.id.clone(), version, parent, content_hash: hash.clone(), approval: ApprovalStatus::Draft };
        // All checks passed: from here on nothing can fail.
        let list = self.versions.entry(recipe.id.clone()).or_default();
        if let Some(prev) = list.last_mut()
            && prev.meta.approval == ApprovalStatus::Approved
        {
            prev.meta.approval = ApprovalStatus::Superseded;
        }
        self.index.insert(&recipe);
        self.by_hash.insert(hash, (recipe.id.clone(), version));
        list.push(Entry { meta: meta.clone(), recipe });
        Ok(if parent.is_none() { ImportOutcome::Added(meta) } else { ImportOutcome::NewVersion(meta) })
    }

    pub fn get(&self, id: &str, version: u32) -> Option<&Entry> {
        self.versions.get(id)?.iter().find(|e| e.meta.version == version)
    }

    pub fn latest(&self, id: &str) -> Option<&Entry> {
        self.versions.get(id)?.last()
    }

    /// All versions of an id, oldest first.
    pub fn versions(&self, id: &str) -> &[Entry] {
        self.versions.get(id).map(Vec::as_slice).unwrap_or(&[])
    }

    /// Ids in order.
    pub fn ids(&self) -> impl Iterator<Item = &str> {
        self.versions.keys().map(String::as_str)
    }

    /// Searches the latest version of every recipe that may be offered (not rejected, superseded
    /// or quarantined).
    pub fn search(&self, query: &str, limit: usize) -> Vec<Hit> {
        self.index
            .query(query, MAX_RECIPES)
            .into_iter()
            .filter(|h| self.latest(&h.id).is_some_and(|e| e.meta.approval.usable()))
            .take(limit.min(MAX_HITS))
            .collect()
    }

    /// Moves one version along the allowed approval transitions.
    pub fn set_approval(&mut self, id: &str, version: u32, to: ApprovalStatus) -> Result<(), RecipeError> {
        let entry = self
            .versions
            .get_mut(id)
            .and_then(|v| v.iter_mut().find(|e| e.meta.version == version))
            .ok_or_else(|| RecipeError::new(ErrorClass::Storage, "RECIPE_NOT_FOUND", format!("no version {version} of '{id}'")))?;
        if !entry.meta.approval.can_become(to) {
            return Err(RecipeError::new(ErrorClass::Semantic, "RECIPE_APPROVAL_TRANSITION", format!("{:?} cannot become {:?}", entry.meta.approval, to)));
        }
        entry.meta.approval = to;
        Ok(())
    }
}
