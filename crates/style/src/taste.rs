//! The project's `TASTE.md`: which style the project follows (`extends: <style-id>@<hash>`), token
//! overrides, and prose. Same header grammar as a style; reading never fails.

use std::collections::BTreeMap;

use crate::header::{Diagnostic, Section, TokenValue, diag, read_tokens, sections, split};
use crate::limits::MAX_ITEM_CHARS;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Taste {
    /// The style the project follows: its folder id and the hash it was made with.
    pub extends: Option<(String, String)>,
    /// The project's own tokens; they win over the style's.
    pub tokens: BTreeMap<String, TokenValue>,
    pub prose: String,
    pub diagnostics: Vec<Diagnostic>,
}

fn is_hash(h: &str) -> bool {
    h.len() == 64 && h.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
}

/// Reads a `TASTE.md`. A malformed `extends` is left out and reported: the project then follows no
/// style rather than a wrong one.
pub fn parse_taste(text: &str) -> Taste {
    let mut t = Taste::default();
    let (rows, prose) = split(text);
    t.prose = prose;
    let mut diags = Vec::new();
    for (line, key, sec) in sections(&rows, &mut diags) {
        match (key.as_str(), sec) {
            ("extends", Section::Scalar(v)) => match v.split_once('@') {
                Some((id, h)) if !id.is_empty() && id.chars().count() <= MAX_ITEM_CHARS && is_hash(h) => t.extends = Some((id.to_string(), h.to_string())),
                _ => diag(&mut diags, line, "`extends` must be `style-id@<64 hex characters>`; left out"),
            },
            ("tokens", Section::Block(items)) => read_tokens(&items, &mut t.tokens, &mut diags),
            (k @ ("extends" | "tokens"), _) => diag(&mut diags, line, &format!("`{k}` has the wrong shape; left out")),
            (k, _) => diag(&mut diags, line, &format!("unknown field `{}`; left out", k.chars().take(40).collect::<String>())),
        }
    }
    t.diagnostics = diags;
    t
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extends_and_overrides_are_read() {
        let h = "a".repeat(64);
        let t = parse_taste(&format!("---\nextends: quiet@{h}\ntokens:\n  dip-fade.hold: 1\n---\nOurs."));
        assert_eq!(t.extends, Some(("quiet".into(), h)));
        assert_eq!(t.tokens.get("dip-fade.hold"), Some(&TokenValue::Number(1.0)));
        assert_eq!(t.prose, "Ours.");
        assert!(t.diagnostics.is_empty());
    }

    #[test]
    fn a_bad_extends_means_no_style() {
        for bad in ["quiet", "quiet@xyz", &format!("quiet@{}", "A".repeat(64)), "@abc"] {
            let t = parse_taste(&format!("---\nextends: {bad}\n---\n"));
            assert_eq!(t.extends, None, "{bad}");
            assert_eq!(t.diagnostics.len(), 1, "{bad}");
        }
    }
}
