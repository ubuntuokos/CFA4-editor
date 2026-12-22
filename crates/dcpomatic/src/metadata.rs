//! The languages of a DCP-o-matic film (plan CFA4-DCPOMATIC-002 FINAL 1.2, K3).
//!
//! `dcpomatic2_create` 2.18.51 has no language option, and without one DCP-o-matic marks the sound
//! track file `en-US`, writes the subtitles with no language (`reel_writer.cc`) and gives the CPL
//! title the language `en-US` (`Film::_name_language`). So between `dcpomatic2_create` and
//! `dcpomatic2_cli make-dcp` the film's `metadata.xml` gets them, as CFA4's own DCP export takes
//! them from its package language: the film's `<AudioLanguage>` and `<NameLanguage>` (root
//! elements) and a `<Language>` in every text content's `<Text>` (DCP-o-matic reads them by
//! element name: `Film::read_metadata`, `TextContent`). The file is
//! read bounded, rewritten next to itself with the same permissions (an encrypted film's holds
//! the content keys) and renamed into place.

use std::io::Write as _;
use std::path::Path;

use crate::DcpomaticError;

/// `true` for an RFC 5646 tag of the shape CFA4's own DCP export takes (`cfa4-export`
/// `dcp_language`): a 2–3 letter primary subtag, then subtags of 1–8 letters or digits, at most
/// 35 characters. Only such tags reach the XML, so they need no escaping.
pub(crate) fn language_tag_ok(tag: &str) -> bool {
    let mut parts = tag.split('-');
    let primary = parts.next().unwrap_or("");
    tag.len() <= 35
        && (2..=3).contains(&primary.len())
        && primary.bytes().all(|b| b.is_ascii_alphabetic())
        && parts.all(|p| (1..=8).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_alphanumeric()))
}

/// Writes the languages into the film's `metadata.xml` in `film`.
pub(crate) fn set_languages(film: &Path, audio: &str, subtitle: Option<&str>) -> Result<(), DcpomaticError> {
    use std::os::unix::fs::{OpenOptionsExt as _, PermissionsExt as _};
    let path = film.join("metadata.xml");
    let xml = crate::kdm::read_metadata(film)?;
    let patched = with_languages(&xml, audio, subtitle).map_err(|why| DcpomaticError::Engine(format!("{}: {why}", path.display())))?;
    let mode = std::fs::metadata(&path)?.permissions().mode() & 0o777;
    let tmp = film.join(".metadata.xml.cfa4");
    let _ = std::fs::remove_file(&tmp);
    let mut f = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&tmp)?;
    let written = f.write_all(patched.as_bytes()).and_then(|()| f.sync_all());
    drop(f);
    let done = written.and_then(|()| std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(mode))).and_then(|()| std::fs::rename(&tmp, &path));
    if done.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    Ok(done?)
}

/// `xml` with `<AudioLanguage>audio</AudioLanguage><NameLanguage>audio</NameLanguage>` as the
/// root's first children (any earlier ones removed) and, with `subtitle`, `<Language>subtitle</Language>` in every `<Text>` element (an
/// earlier one removed; the `<Language>` of a closed-caption `<DCPTrack>` is left alone). An error
/// says what is missing: no `<Metadata>` root, or subtitles but no `<Text>` element.
pub(crate) fn with_languages(xml: &str, audio: &str, subtitle: Option<&str>) -> Result<String, String> {
    if !language_tag_ok(audio) || subtitle.is_some_and(|s| !language_tag_ok(s)) {
        return Err("not an RFC 5646 language tag".into());
    }
    let mut x = remove_elements(&remove_elements(xml, "AudioLanguage"), "NameLanguage");
    let root = find_tag(&x, "Metadata", 0).ok_or("no <Metadata> root element")?;
    let close = x.get(root..).and_then(|r| r.find('>')).map(|i| root + i).ok_or("the <Metadata> tag is not closed")?;
    let element = format!("<AudioLanguage>{audio}</AudioLanguage><NameLanguage>{audio}</NameLanguage>");
    if x.get(..close).is_some_and(|s| s.ends_with('/')) {
        x.replace_range(close - 1..=close, &format!(">{element}</Metadata>"));
    } else {
        x.insert_str(close + 1, &element);
    }
    let Some(sub) = subtitle else { return Ok(x) };
    let mut out = String::with_capacity(x.len() + 64);
    let mut rest = x.as_str();
    let mut texts = 0usize;
    while let Some(i) = rest.find("<Text>") {
        let body = i + "<Text>".len();
        let end = rest.get(body..).and_then(|r| r.find("</Text>")).map(|j| body + j).ok_or("a <Text> element is not closed")?;
        out.push_str(&rest[..body]);
        out.push_str(&remove_outside(&rest[body..end], "Language", "DCPTrack"));
        out.push_str(&format!("<Language>{sub}</Language></Text>"));
        rest = &rest[end + "</Text>".len()..];
        texts += 1;
    }
    out.push_str(rest);
    if texts == 0 {
        return Err("the film has subtitles but no <Text> content element".into());
    }
    Ok(out)
}

/// The byte offset of the first `<name` tag at or after `from` (`<name>`, `<name …>` or `<name/>`,
/// never `<nameMore>`).
fn find_tag(s: &str, name: &str, from: usize) -> Option<usize> {
    let open = format!("<{name}");
    let mut at = from;
    loop {
        let i = at + s.get(at..)?.find(&open)?;
        let next = s.as_bytes().get(i + open.len()).copied();
        if matches!(next, Some(b'>' | b'/' | b' ' | b'\t' | b'\n' | b'\r')) {
            return Some(i);
        }
        at = i + open.len();
    }
}

/// `s` without its `<name>…</name>` and `<name/>` elements (not nested in each other).
fn remove_elements(s: &str, name: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut at = 0;
    while let Some(i) = find_tag(s, name, at) {
        out.push_str(&s[at..i]);
        let Some(gt) = s.get(i..).and_then(|r| r.find('>')).map(|j| i + j) else {
            at = i;
            break;
        };
        at = if s.as_bytes().get(gt.wrapping_sub(1)) == Some(&b'/') {
            gt + 1
        } else {
            let close = format!("</{name}>");
            match s.get(gt..).and_then(|r| r.find(&close)) {
                Some(j) => gt + j + close.len(),
                None => gt + 1,
            }
        };
    }
    out.push_str(s.get(at..).unwrap_or(""));
    out
}

/// [`remove_elements`], except inside the `<keep>…</keep>` elements of `s`.
fn remove_outside(s: &str, name: &str, keep: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut at = 0;
    let close = format!("</{keep}>");
    while let Some(i) = find_tag(s, keep, at) {
        out.push_str(&remove_elements(&s[at..i], name));
        let end = s.get(i..).and_then(|r| r.find(&close)).map_or(s.len(), |j| i + j + close.len());
        out.push_str(&s[i..end]);
        at = end;
    }
    out.push_str(&remove_elements(s.get(at..).unwrap_or(""), name));
    out
}
