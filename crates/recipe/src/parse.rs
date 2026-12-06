//! Reads one recipe from untrusted bytes: size, depth, UTF-8, JSON, schema, then the semantic rules.

use sha2::{Digest, Sha256};

use crate::error::{ErrorClass, RecipeError};
use crate::limits::{MAX_DEPTH, MAX_RECIPE_BYTES};
use crate::schema::Recipe;
use crate::validate::validate;

/// Deepest nesting of `[` and `{` outside strings, counted without parsing, so a hostile file is
/// rejected before any recursive reader sees it.
fn nesting_depth(bytes: &[u8]) -> usize {
    let (mut depth, mut max, mut in_str, mut esc) = (0usize, 0usize, false, false);
    for &b in bytes {
        if in_str {
            if esc {
                esc = false;
            } else if b == b'\\' {
                esc = true;
            } else if b == b'"' {
                in_str = false;
            }
            continue;
        }
        match b {
            b'"' => in_str = true,
            b'[' | b'{' => {
                depth = depth.saturating_add(1);
                max = max.max(depth);
            }
            b']' | b'}' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    max
}

/// Parses and validates one recipe. Tags are sorted and de-duplicated so equal recipes are
/// byte-equal once serialised (the content hash depends on it).
pub fn parse_recipe(bytes: &[u8]) -> Result<Recipe, RecipeError> {
    if bytes.len() > MAX_RECIPE_BYTES {
        return Err(RecipeError::new(ErrorClass::TooLarge, "RECIPE_FILE_TOO_LARGE", format!("{} bytes exceed the limit of {MAX_RECIPE_BYTES}", bytes.len())));
    }
    if std::str::from_utf8(bytes).is_err() {
        return Err(RecipeError::new(ErrorClass::Syntax, "RECIPE_NOT_UTF8", "the file is not valid UTF-8"));
    }
    if nesting_depth(bytes) > MAX_DEPTH {
        return Err(RecipeError::new(ErrorClass::TooDeep, "RECIPE_TOO_DEEP", format!("nesting is deeper than {MAX_DEPTH}")));
    }
    let mut recipe: Recipe = serde_json::from_slice(bytes).map_err(|e| match e.classify() {
        serde_json::error::Category::Data => RecipeError::new(ErrorClass::Schema, "RECIPE_SCHEMA", e.to_string()),
        _ => RecipeError::new(ErrorClass::Syntax, "RECIPE_SYNTAX", e.to_string()),
    })?;
    normalize(&mut recipe);
    validate(&recipe)?;
    Ok(recipe)
}

/// Puts a recipe into its canonical form (sorted, unique tags) so equal content hashes equally.
pub fn normalize(recipe: &mut Recipe) {
    recipe.tags.sort();
    recipe.tags.dedup();
}

/// SHA-256 of the canonical serialisation **without the id**, lowercase hex: the identity of the
/// content, so the same recipe filed under a second id is recognised as a duplicate. Field order is
/// fixed by the schema types, so the same content always gives the same hash.
pub fn content_hash(recipe: &Recipe) -> Result<String, RecipeError> {
    let mut anonymous = recipe.clone();
    anonymous.id.clear();
    let bytes = serde_json::to_vec(&anonymous).map_err(|e| RecipeError::new(ErrorClass::Storage, "RECIPE_SERIALISE", e.to_string()))?;
    let digest = Sha256::digest(&bytes);
    Ok(digest.iter().map(|b| format!("{b:02x}")).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn depth_ignores_brackets_inside_strings() {
        assert_eq!(nesting_depth(br#"{"a":"[[[[","b":[1]}"#), 2);
        assert_eq!(nesting_depth(br#"{"a":"\"[[["}"#), 1);
        assert_eq!(nesting_depth(b"]]]]"), 0);
    }
}
