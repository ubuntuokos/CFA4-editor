//! Secret removal before anything is stored or reported (plan ch. 10). It errs on the side of
//! removing too much; it never returns the removed text.

const MARK: &str = "[REDACTED]";

/// Token prefixes that are followed by the secret itself.
const PREFIXES: &[&str] = &["ghp_", "gho_", "ghu_", "ghs_", "ghr_", "github_pat_", "glpat-", "xoxb-", "xoxp-", "sk-", "hf_", "AKIA", "ASIA"];

/// `key=value` / `key: value` names whose value is removed (compared without case).
const KEYS: &[&str] = &["password", "passwd", "secret", "token", "api_key", "apikey", "api-key", "authorization", "private_key", "client_secret"];

fn token_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '/' | '+' | '=' | '~')
}

/// Replace the secrets in `text`.
pub fn redact(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut in_key_block = false;
    for line in text.split_inclusive('\n') {
        let body = line.trim_end_matches(['\n', '\r']);
        let ending = line.get(body.len()..).unwrap_or_default();
        if in_key_block {
            in_key_block = !(body.contains("-----END") && body.contains("PRIVATE KEY"));
            continue;
        }
        if body.contains("-----BEGIN") && body.contains("PRIVATE KEY") {
            in_key_block = !(body.contains("-----END"));
            out.push_str(MARK);
            out.push_str(ending);
            continue;
        }
        out.push_str(&redact_line(body));
        out.push_str(ending);
    }
    out
}

fn redact_line(line: &str) -> String {
    let line = redact_url_credentials(line);
    let line = redact_assignments(&line);
    redact_prefixed(&line)
}

fn redact_prefixed(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    let mut previous: Option<char> = None;
    while let Some(c) = rest.chars().next() {
        let boundary = !previous.is_some_and(|p| p.is_ascii_alphanumeric());
        let hit = boundary && PREFIXES.iter().any(|p| rest.strip_prefix(p).is_some_and(|after| after.chars().take_while(|c| token_char(*c)).count() >= 8));
        if hit {
            let end = rest.find(|c: char| !token_char(c)).unwrap_or(rest.len());
            out.push_str(MARK);
            rest = rest.get(end..).unwrap_or_default();
            previous = Some(']');
        } else {
            out.push(c);
            rest = rest.get(c.len_utf8()..).unwrap_or_default();
            previous = Some(c);
        }
    }
    out
}

fn redact_assignments(line: &str) -> String {
    let lower = line.to_ascii_lowercase();
    // The earliest key that is followed by `:` or `=`; the whole rest of the line is its value.
    let cut = KEYS
        .iter()
        .flat_map(|key| lower.match_indices(key).map(move |(at, _)| at + key.len()))
        .filter_map(|after| {
            let tail = lower.get(after..)?;
            let trimmed = tail.trim_start_matches(['"', '\'', ' ', '\t']);
            let sep = trimmed.chars().next()?;
            if !matches!(sep, '=' | ':') {
                return None;
            }
            let value = trimmed.get(1..)?.trim_start_matches([' ', '\t', '"', '\'', '=']);
            (!value.is_empty()).then(|| lower.len() - value.len())
        })
        .min();
    match cut.and_then(|at| line.get(..at)) {
        Some(head) => format!("{head}{MARK}"),
        None => line.to_owned(),
    }
}

fn redact_url_credentials(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(at) = rest.find("://") {
        let (head, tail) = rest.split_at(at + 3);
        out.push_str(head);
        let authority_end = tail.find(|c: char| c == '/' || c.is_whitespace() || c == '"' || c == '\'').unwrap_or(tail.len());
        let authority = tail.get(..authority_end).unwrap_or_default();
        match authority.rfind('@') {
            Some(user_end) => {
                out.push_str(MARK);
                rest = tail.get(user_end..).unwrap_or_default();
            }
            None => rest = tail,
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::redact;

    #[test]
    fn secrets_are_removed_and_ordinary_text_stays() {
        let text = "clone https://user:hunter2@example.org/r.git\nAuthorization: Bearer abc.def\nGH ghp_0123456789abcdefghij done\n\
                    PASSWORD=swordfish\n\"token\": \"t0ps3cret\"\n-----BEGIN RSA PRIVATE KEY-----\nMIIEow\n-----END RSA PRIVATE KEY-----\ntask-force ok\n";
        let out = redact(text);
        for secret in ["hunter2", "abc.def", "0123456789abcdefghij", "swordfish", "t0ps3cret", "MIIEow"] {
            assert!(!out.contains(secret), "{secret} left in {out}");
        }
        assert!(out.contains("example.org/r.git") && out.contains("task-force ok"));
        assert_eq!(redact("árvíztűrő tükörfúrógép\n"), "árvíztűrő tükörfúrógép\n");
    }
}
