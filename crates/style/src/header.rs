//! The `STYLE.md` header: a small subset of YAML (flat `key: value` lines, `- item` lists and one
//! level of `key: value` maps), then `---`, then prose. A field that cannot be read is dropped and
//! reported; reading never fails.

use std::collections::BTreeMap;

use crate::limits::*;

/// A token value: what a style sets a recipe parameter to.
#[derive(Clone, Debug, PartialEq)]
pub enum TokenValue {
    Number(f64),
    Bool(bool),
    Text(String),
}

/// Something left out of a style, and why. `line` is 1-based in the file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub line: usize,
    pub message: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Style {
    /// The folder name when read from disk, else empty. Set by [`crate::package::read_package`].
    pub id: String,
    pub name: String,
    pub summary: String,
    /// A licence id from the open list; empty when the header gave none (the caller decides).
    pub license: String,
    pub roles: Vec<String>,
    pub motifs: Vec<String>,
    pub tokens: BTreeMap<String, TokenValue>,
    /// Everything after the header: a description of a taste, not a template.
    pub prose: String,
    /// SHA-256 of every file of the package, lower-case hex; set by the package reader.
    pub hash: String,
    pub diagnostics: Vec<Diagnostic>,
}

fn clip(s: &str, max: usize) -> String {
    s.chars().take(max).collect()
}

fn unquote(v: &str) -> &str {
    let v = v.trim();
    for q in ['"', '\''] {
        if let Some(inner) = v.strip_prefix(q).and_then(|x| x.strip_suffix(q)) {
            return inner;
        }
    }
    v
}

pub(crate) fn token_value(raw: &str) -> TokenValue {
    let v = unquote(raw);
    if raw.trim().starts_with(['"', '\'']) {
        return TokenValue::Text(clip(v, MAX_VALUE_CHARS));
    }
    match v {
        "true" => return TokenValue::Bool(true),
        "false" => return TokenValue::Bool(false),
        _ => {}
    }
    match v.parse::<f64>() {
        Ok(n) if n.is_finite() => TokenValue::Number(n),
        _ => TokenValue::Text(clip(v, MAX_VALUE_CHARS)),
    }
}

/// A token key is `<recipe-id>.<parameter>`: lower-case slug, one dot, lower-case identifier.
pub(crate) fn token_key_ok(k: &str) -> bool {
    let Some((rid, param)) = k.split_once('.') else { return false };
    let slug = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_');
    k.chars().count() <= MAX_KEY_CHARS && slug(rid) && slug(param) && !param.contains('.')
}

/// Splits a text into its header lines and its body. The header is the text between a first line
/// `---` and the next line `---`; without a header the whole text is the body.
pub(crate) fn split(text: &str) -> (Vec<(usize, &str)>, String) {
    let all: Vec<&str> = text.lines().collect();
    if all.first().map(|l| l.trim_end()) != Some("---") {
        return (Vec::new(), text.to_string());
    }
    match all.iter().skip(1).position(|l| l.trim_end() == "---") {
        Some(end) => {
            let head = all.iter().enumerate().skip(1).take(end).map(|(i, l)| (i + 1, *l)).collect();
            (head, all.iter().skip(end + 2).copied().collect::<Vec<_>>().join("\n"))
        }
        // an unclosed header is all header: nothing to show as prose
        None => (all.iter().enumerate().skip(1).map(|(i, l)| (i + 1, *l)).collect(), String::new()),
    }
}

/// Reads the sections of a header: top-level keys with scalar values, lists and maps.
pub(crate) fn sections(rows: &[(usize, &str)], diags: &mut Vec<Diagnostic>) -> Vec<(usize, String, Section)> {
    let mut out: Vec<(usize, String, Section)> = Vec::new();
    for (line, raw) in rows {
        let (line, raw) = (*line, *raw);
        let body = raw.trim_end();
        let trimmed = body.trim_start();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let indented = body.len() != trimmed.len();
        if !indented {
            match trimmed.split_once(':') {
                Some((k, v)) if !k.trim().is_empty() && !k.contains(' ') => {
                    let v = v.trim();
                    let sec = if v.is_empty() { Section::Block(Vec::new()) } else { Section::Scalar(unquote(v).to_string()) };
                    out.push((line, k.trim().to_string(), sec));
                }
                _ => diag(diags, line, "a header line must be `key: value`; left out"),
            }
        } else if let Some((_, _, Section::Block(items))) = out.last_mut() {
            items.push((line, trimmed.to_string()));
        } else {
            diag(diags, line, "an indented line must follow a `key:` line with no value; left out");
        }
    }
    out
}

pub(crate) enum Section {
    Scalar(String),
    Block(Vec<(usize, String)>),
}

pub(crate) fn diag(diags: &mut Vec<Diagnostic>, line: usize, message: &str) {
    if diags.len() < MAX_DIAGNOSTICS {
        diags.push(Diagnostic { line, message: message.to_string() });
    } else if diags.len() == MAX_DIAGNOSTICS {
        diags.push(Diagnostic { line: 0, message: "more problems were not listed".into() });
    }
}

/// Reads the tokens of a `tokens:` block into `map`; shared with the project's `TASTE.md`.
pub(crate) fn read_tokens(items: &[(usize, String)], map: &mut BTreeMap<String, TokenValue>, diags: &mut Vec<Diagnostic>) {
    for (line, item) in items {
        let Some((k, v)) = item.split_once(':') else {
            diag(diags, *line, "a token must be `recipe-id.parameter: value`; left out");
            continue;
        };
        let k = k.trim();
        if !token_key_ok(k) {
            diag(diags, *line, &format!("`{}` is not a token name (`recipe-id.parameter`); left out", clip(k, 60)));
        } else if v.trim().is_empty() {
            diag(diags, *line, &format!("the token `{k}` has no value; left out"));
        } else if map.len() >= MAX_TOKENS {
            diag(diags, *line, &format!("more than {MAX_TOKENS} tokens; `{k}` left out"));
        } else {
            map.insert(k.to_string(), token_value(v));
        }
    }
}

fn read_list(items: &[(usize, String)], max: usize, what: &str, diags: &mut Vec<Diagnostic>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for (line, item) in items {
        match item.strip_prefix("- ").map(str::trim).or_else(|| (item.trim() == "-").then_some("")) {
            Some(v) if !v.is_empty() => {
                if out.len() >= max {
                    diag(diags, *line, &format!("more than {max} {what}; left out"));
                } else if !out.iter().any(|o| o == unquote(v)) {
                    out.push(clip(unquote(v), MAX_ITEM_CHARS));
                }
            }
            _ => diag(diags, *line, &format!("a {what} entry must be `- text`; left out")),
        }
    }
    out
}

/// Reads the text of a `STYLE.md`. Never fails: every problem is a diagnostic.
pub fn parse_style(text: &str) -> Style {
    let mut st = Style::default();
    let (rows, prose) = split(text);
    st.prose = prose;
    let mut diags = Vec::new();
    for (line, key, sec) in sections(&rows, &mut diags) {
        match (key.as_str(), sec) {
            ("name", Section::Scalar(v)) => st.name = clip(&v, MAX_NAME_CHARS),
            ("summary", Section::Scalar(v)) => st.summary = clip(&v, MAX_SUMMARY_CHARS),
            ("license", Section::Scalar(v)) => st.license = clip(&v, 60),
            ("roles", Section::Block(items)) => st.roles = read_list(&items, MAX_ROLES, "roles", &mut diags),
            ("motifs", Section::Block(items)) => st.motifs = read_list(&items, MAX_MOTIFS, "motifs", &mut diags),
            ("tokens", Section::Block(items)) => read_tokens(&items, &mut st.tokens, &mut diags),
            (k @ ("name" | "summary" | "license" | "roles" | "motifs" | "tokens"), _) => {
                diag(&mut diags, line, &format!("`{k}` has the wrong shape; left out"));
            }
            (k, _) => diag(&mut diags, line, &format!("unknown field `{}`; left out", clip(k, 40))),
        }
    }
    if st.name.is_empty() {
        diag(&mut diags, 0, "the style has no `name`");
    }
    st.diagnostics = diags;
    st
}

#[cfg(test)]
mod tests {
    use super::*;

    const OK: &str = "---\nname: Quiet documentary\nsummary: \"Slow, low contrast.\"\nlicense: LicenseRef-CFA4-Own\nroles:\n  - interview\n  - b-roll\nmotifs:\n  - slow push-in\ntokens:\n  dip-fade.hold: 0.5\n  slide-push.flip: true\n  x-y.mode: \"soft\"\n---\nA calm look.\nNo hurry.";

    #[test]
    fn a_good_header_is_read_whole() {
        let s = parse_style(OK);
        assert_eq!(s.name, "Quiet documentary");
        assert_eq!(s.summary, "Slow, low contrast.");
        assert_eq!(s.roles, ["interview", "b-roll"]);
        assert_eq!(s.motifs, ["slow push-in"]);
        assert_eq!(s.tokens.get("dip-fade.hold"), Some(&TokenValue::Number(0.5)));
        assert_eq!(s.tokens.get("slide-push.flip"), Some(&TokenValue::Bool(true)));
        assert_eq!(s.tokens.get("x-y.mode"), Some(&TokenValue::Text("soft".into())));
        assert_eq!(s.prose, "A calm look.\nNo hurry.");
        assert!(s.diagnostics.is_empty(), "{:?}", s.diagnostics);
    }

    #[test]
    fn a_bad_field_is_left_out_and_reported() {
        let s = parse_style("---\nname: A\nnonsense\nflavour: sweet\nroles: x\ntokens:\n  nodot: 1\n  a.b:\n  a.c: 2\n  - stray\n---\nbody");
        assert_eq!(s.name, "A");
        assert_eq!(s.tokens.len(), 1, "only a.c is good: {:?}", s.tokens);
        assert!(s.roles.is_empty());
        let lines: Vec<usize> = s.diagnostics.iter().map(|d| d.line).collect();
        assert_eq!(lines, [3, 4, 5, 7, 8, 10], "{:?}", s.diagnostics);
        assert_eq!(s.prose, "body");
    }

    #[test]
    fn hostile_text_never_panics_and_stays_bounded() {
        for t in ["", "---", "---\n---", "---\n:::\n  - -\n---", "\u{0}---\n", "---\ntokens:\n  a.b: \u{1F600}\n"] {
            let _ = parse_style(t);
        }
        let mut big = String::from("---\nname: x\ntokens:\n");
        for i in 0..1000 {
            big.push_str(&format!("  r.p{i}: {i}\n"));
        }
        big.push_str("---\n");
        let s = parse_style(&big);
        assert_eq!(s.tokens.len(), MAX_TOKENS);
        assert!(s.diagnostics.len() <= MAX_DIAGNOSTICS + 1);
    }

    #[test]
    fn a_text_without_a_header_is_all_prose() {
        let s = parse_style("just words");
        assert_eq!(s.prose, "just words");
        assert!(s.diagnostics.iter().any(|d| d.message.contains("no `name`")));
    }
}
