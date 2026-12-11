//! Formats CFA4 has no decoder for and leaves to the FFmpeg media backend (the codec backlog
//! decided "FFmpeg only" for them; FFmpeg upgrade plan, part F2i). The built-in openers recognise
//! them so the refusal names the format and the backend it needs; with the FFmpeg backend
//! registered, [`crate::fallback::open_with_fallback`] then opens the file through it.

/// Where the user turns the FFmpeg backend on.
pub const WHERE: &str = "Settings ▸ Media & Playback ▸ Media Backends";

/// WAVE format tags of the audio codecs only the FFmpeg backend decodes, with their names.
pub const WAVE_TAGS: &[(u16, &str)] = &[(0x0100, "Rhetorex ADPCM"), (0x0400, "ADPCM IMA Citrix")];

/// File extensions of the containers only the FFmpeg backend opens, with their names.
pub const EXTENSIONS: &[(&str, &str)] = &[("mvr", "Infinity MVR (CCTV recording)")];

/// The name of a WAVE format tag only the FFmpeg backend decodes.
pub fn wave_tag(tag: u16) -> Option<&'static str> {
    WAVE_TAGS.iter().find(|(t, _)| *t == tag).map(|(_, n)| *n)
}

/// The name of the container of the file `name` when only the FFmpeg backend opens it.
pub fn extension(name: &str) -> Option<&'static str> {
    let ext = std::path::Path::new(name).extension()?.to_str()?;
    EXTENSIONS.iter().find(|(e, _)| e.eq_ignore_ascii_case(ext)).map(|(_, n)| *n)
}

/// The refusal for `what` (a format name): CFA4 opens it only through the FFmpeg backend.
pub fn refusal(name: &str, what: &str) -> String {
    format!("{name}: {what} opens only through the FFmpeg media backend; turn it on in {WHERE}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_formats_and_the_backend() {
        assert_eq!(wave_tag(0x0100), Some("Rhetorex ADPCM"));
        assert_eq!(wave_tag(0x0400), Some("ADPCM IMA Citrix"));
        assert_eq!(wave_tag(0x0001), None);
        assert_eq!(extension("cam1.MVR"), Some("Infinity MVR (CCTV recording)"));
        assert_eq!(extension("clip.mov"), None);
        assert_eq!(extension("mvr"), None);
        let r = refusal("a.wav", "Rhetorex ADPCM");
        assert!(r.contains("Rhetorex ADPCM") && r.contains("FFmpeg") && r.contains(WHERE), "{r}");
    }
}
