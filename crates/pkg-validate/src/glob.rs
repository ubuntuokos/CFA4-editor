//! Tiny glob: `*` matches any run of characters except `/`, `?` one character except `/`.
//! A pattern without `/` is matched against the file name, one with `/` against the whole path.

pub(crate) fn matches(pattern: &str, path: &str) -> bool {
    let text = if pattern.contains('/') { path } else { path.rsplit('/').next().unwrap_or(path) };
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    go(&p, &t)
}

// iterative matcher with single-star backtracking; no recursion, O(p*t) worst case
fn go(p: &[char], t: &[char]) -> bool {
    let (mut pi, mut ti) = (0usize, 0usize);
    let mut star: Option<(usize, usize)> = None;
    while ti < t.len() {
        match p.get(pi) {
            Some('*') => {
                star = Some((pi, ti));
                pi += 1;
            }
            Some('?') if t.get(ti) != Some(&'/') => {
                pi += 1;
                ti += 1;
            }
            Some(&c) if c != '*' && c != '?' && Some(&c) == t.get(ti) => {
                pi += 1;
                ti += 1;
            }
            _ => match star {
                Some((sp, st)) if t.get(st) != Some(&'/') => {
                    pi = sp + 1;
                    ti = st + 1;
                    star = Some((sp, st + 1));
                }
                _ => return false,
            },
        }
    }
    p.get(pi..).is_some_and(|rest| rest.iter().all(|c| *c == '*'))
}

#[cfg(test)]
mod tests {
    use super::matches;

    #[test]
    fn basics() {
        assert!(matches("*.mxf", "a/b/master.mxf"));
        assert!(!matches("*.mxf", "master.mxf.part"));
        assert!(matches("MANIFEST.blake3", "MANIFEST.blake3"));
        assert!(matches("m?ster.*", "master.mov"));
        assert!(matches("sub/*.srt", "sub/en.srt"));
        assert!(!matches("sub/*.srt", "sub/x/en.srt"));
        assert!(matches("*", "anything"));
        assert!(!matches("", "x"));
        assert!(matches("", ""));
    }

    #[test]
    fn hostile_patterns_terminate() {
        let p = "*a".repeat(200) + "b";
        assert!(!matches(&p, &"a".repeat(5000)));
    }
}
