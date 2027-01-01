//! WebVTT subtitles for an HLS export (RFC 8216 §3.5, `EXT-X-MEDIA` `TYPE=SUBTITLES`): the caption
//! document of a track cut at the picture's segment boundaries, one `.vtt` file per segment with an
//! `X-TIMESTAMP-MAP` header, and for DASH one whole `.vtt` file.
//!
//! The segments are CMAF fragments whose first picture is at time 0, so every segment maps WebVTT
//! time 0 to media time 0 (`MPEGTS:0,LOCAL:00:00:00.000`) and its cue times are the export's own.
//! A cue that crosses a segment boundary is in both segments.

use cfa4_captions::Document;
use cfa4_time::Tick;

/// A caption track that goes into the export as a subtitle rendition.
#[derive(Clone, Debug)]
pub struct SubtitleTrack {
    /// `NAME` of the rendition.
    pub name: String,
    /// BCP-47 language (`LANGUAGE`); empty leaves the attribute out.
    pub language: String,
    /// The cues, timed from the first exported frame.
    pub doc: Document,
}

/// The files of subtitle rendition `n` of an HLS export to `path`: the media playlist
/// (`<stem>_sub_<n>.m3u8`), the segment prefix (`<stem>_sub_<n>_`, segment `k` is
/// `<prefix><k:05>.vtt`) and the whole file for DASH (`<stem>_sub_<n>.vtt`).
pub(crate) fn subtitle_files(path: &str, n: usize) -> (String, String, String) {
    let p = std::path::Path::new(path);
    let stem = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "export".into());
    let at = |name: String| match p.parent().filter(|d| !d.as_os_str().is_empty()) {
        Some(d) => d.join(name).to_string_lossy().to_string(),
        None => name,
    };
    (at(format!("{stem}_sub_{n}.m3u8")), at(format!("{stem}_sub_{n}_")), at(format!("{stem}_sub_{n}.vtt")))
}

/// The WebVTT text of the cues of `doc` that overlap `[from, to)`.
pub(crate) fn segment_text(doc: &Document, from: Tick, to: Tick) -> String {
    let part = Document {
        cues: doc.cues.iter().filter(|c| c.start < to && c.end > from).cloned().collect(),
        blocks: doc.blocks.clone(),
        warnings: Vec::new(),
        language: doc.language.clone(),
    };
    let text = cfa4_captions::vtt::write(&part);
    // the header goes right after the signature line
    match text.split_once('\n') {
        Some((signature, rest)) => format!("{signature}\nX-TIMESTAMP-MAP=MPEGTS:0,LOCAL:00:00:00.000\n{rest}"),
        None => text,
    }
}

/// The whole document as one WebVTT file.
pub(crate) fn whole_text(doc: &Document) -> String {
    cfa4_captions::vtt::write(doc)
}

#[cfg(test)]
mod tests {
    use super::*;
    use cfa4_captions::Cue;
    use cfa4_time::TICKS_PER_SECOND;

    fn cue(start: i64, end: i64, text: &str) -> Cue {
        Cue { start: Tick(start * TICKS_PER_SECOND), end: Tick(end * TICKS_PER_SECOND), text: text.into(), speaker: None, id: None, settings: String::new() }
    }

    #[test]
    fn files_next_to_the_playlist() {
        let (m, s, w) = subtitle_files("/out/Demo.m3u8", 1);
        assert_eq!((m.as_str(), s.as_str(), w.as_str()), ("/out/Demo_sub_1.m3u8", "/out/Demo_sub_1_", "/out/Demo_sub_1.vtt"));
        assert_eq!(subtitle_files("Demo.m3u8", 0).0, "Demo_sub_0.m3u8");
    }

    #[test]
    fn a_cue_over_a_boundary_is_in_both_segments() {
        let doc = Document {
            cues: vec![cue(0, 1, "a"), cue(5, 8, "across"), cue(9, 10, "late")],
            blocks: vec!["STYLE\n::cue { color: yellow }".into()],
            warnings: Vec::new(),
            language: None,
        };
        let sec = |s: i64| Tick(s * TICKS_PER_SECOND);
        let first = segment_text(&doc, sec(0), sec(6));
        let second = segment_text(&doc, sec(6), sec(12));
        assert!(first.starts_with("WEBVTT\nX-TIMESTAMP-MAP=MPEGTS:0,LOCAL:00:00:00.000\n\n"), "{first}");
        assert!(first.contains("STYLE\n::cue { color: yellow }") && second.contains("STYLE"), "the style goes into every segment");
        assert!(first.contains("a\n") && first.contains("across") && !first.contains("late"), "{first}");
        assert!(second.contains("across") && second.contains("late") && !second.contains("\na\n"), "{second}");
        assert!(second.contains("00:00:05.000 --> 00:00:08.000"), "cue times stay the export's own: {second}");
        // a segment without cues is still a WebVTT file
        let empty = segment_text(&doc, sec(100), sec(106));
        assert!(empty.starts_with("WEBVTT\nX-TIMESTAMP-MAP="), "{empty}");
        assert_eq!(cfa4_captions::vtt::parse(&empty).unwrap().cues.len(), 0);
    }
}
