//! The languages the Whisper models know (CFA4-MEDIA-INTELLIGENCE-001, MI-N1).
//!
//! The recogniser's language list comes from this table, which is the language table of the
//! Whisper tokenizer (the ISO 639-1 codes of the `<|xx|>` tokens, three-letter `haw` for Hawaiian),
//! not from a hand-written list; Hungarian (`hu`) is in it. A model checks the codes against its own
//! tokenizer when it loads. The names are the English source strings of the interface catalogs
//! (`i18n/*.tsv`), which translate them. The *expected languages* narrow language detection to the
//! languages a film is likely to contain; an empty list means all supported languages.

/// Most expected languages one request can name (every language is 99, a list is never longer).
pub const MAX_EXPECTED: usize = 99;

/// `(code, English name)` in the order of the Whisper tokenizer.
pub const WHISPER_LANGUAGES: &[(&str, &str)] = &[
    ("en", "English"),
    ("zh", "Chinese"),
    ("de", "German"),
    ("es", "Spanish"),
    ("ru", "Russian"),
    ("ko", "Korean"),
    ("fr", "French"),
    ("ja", "Japanese"),
    ("pt", "Portuguese"),
    ("tr", "Turkish"),
    ("pl", "Polish"),
    ("ca", "Catalan"),
    ("nl", "Dutch"),
    ("ar", "Arabic"),
    ("sv", "Swedish"),
    ("it", "Italian"),
    ("id", "Indonesian"),
    ("hi", "Hindi"),
    ("fi", "Finnish"),
    ("vi", "Vietnamese"),
    ("he", "Hebrew"),
    ("uk", "Ukrainian"),
    ("el", "Greek"),
    ("ms", "Malay"),
    ("cs", "Czech"),
    ("ro", "Romanian"),
    ("da", "Danish"),
    ("hu", "Hungarian"),
    ("ta", "Tamil"),
    ("no", "Norwegian"),
    ("th", "Thai"),
    ("ur", "Urdu"),
    ("hr", "Croatian"),
    ("bg", "Bulgarian"),
    ("lt", "Lithuanian"),
    ("la", "Latin"),
    ("mi", "Maori"),
    ("ml", "Malayalam"),
    ("cy", "Welsh"),
    ("sk", "Slovak"),
    ("te", "Telugu"),
    ("fa", "Persian"),
    ("lv", "Latvian"),
    ("bn", "Bengali"),
    ("sr", "Serbian"),
    ("az", "Azerbaijani"),
    ("sl", "Slovenian"),
    ("kn", "Kannada"),
    ("et", "Estonian"),
    ("mk", "Macedonian"),
    ("br", "Breton"),
    ("eu", "Basque"),
    ("is", "Icelandic"),
    ("hy", "Armenian"),
    ("ne", "Nepali"),
    ("mn", "Mongolian"),
    ("bs", "Bosnian"),
    ("kk", "Kazakh"),
    ("sq", "Albanian"),
    ("sw", "Swahili"),
    ("gl", "Galician"),
    ("mr", "Marathi"),
    ("pa", "Punjabi"),
    ("si", "Sinhala"),
    ("km", "Khmer"),
    ("sn", "Shona"),
    ("yo", "Yoruba"),
    ("so", "Somali"),
    ("af", "Afrikaans"),
    ("oc", "Occitan"),
    ("ka", "Georgian"),
    ("be", "Belarusian"),
    ("tg", "Tajik"),
    ("sd", "Sindhi"),
    ("gu", "Gujarati"),
    ("am", "Amharic"),
    ("yi", "Yiddish"),
    ("lo", "Lao"),
    ("uz", "Uzbek"),
    ("fo", "Faroese"),
    ("ht", "Haitian Creole"),
    ("ps", "Pashto"),
    ("tk", "Turkmen"),
    ("nn", "Nynorsk"),
    ("mt", "Maltese"),
    ("sa", "Sanskrit"),
    ("lb", "Luxembourgish"),
    ("my", "Burmese"),
    ("bo", "Tibetan"),
    ("tl", "Tagalog"),
    ("mg", "Malagasy"),
    ("as", "Assamese"),
    ("tt", "Tatar"),
    ("haw", "Hawaiian"),
    ("ln", "Lingala"),
    ("ha", "Hausa"),
    ("ba", "Bashkir"),
    ("jw", "Javanese"),
    ("su", "Sundanese"),
];

/// Whether `code` is a language of the table.
pub fn is_supported(code: &str) -> bool {
    name(code).is_some()
}

/// The English name of a language code.
pub fn name(code: &str) -> Option<&'static str> {
    WHISPER_LANGUAGES.iter().find(|(c, _)| *c == code).map(|(_, n)| *n)
}

/// The expected languages of a request: lower-cased, de-duplicated, in the order given. An unknown
/// code or a list longer than [`MAX_EXPECTED`] is an error (a request is hostile input); `auto` and
/// empty entries are not languages and are skipped, so an empty result means "all languages".
pub fn expected(codes: &[String]) -> Result<Vec<String>, String> {
    let mut out: Vec<String> = Vec::new();
    for raw in codes {
        let code = raw.trim().to_ascii_lowercase();
        if code.is_empty() || code == "auto" {
            continue;
        }
        if !is_supported(&code) {
            return Err(format!("`{raw}` is not a language the speech models know"));
        }
        if !out.contains(&code) {
            out.push(code);
        }
        if out.len() > MAX_EXPECTED {
            return Err("too many expected languages".into());
        }
    }
    Ok(out)
}

/// The same for a comma- or space-separated setting; codes that are not languages are dropped,
/// because a stale setting must never stop a transcription.
pub fn expected_from_setting(text: &str) -> Vec<String> {
    let codes: Vec<String> = text.split([',', ' ', ';']).take(MAX_EXPECTED * 2).map(str::to_owned).collect();
    let known: Vec<String> = codes.into_iter().filter(|c| is_supported(&c.trim().to_ascii_lowercase())).collect();
    expected(&known).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_is_whispers_ninety_nine_languages_and_has_hungarian() {
        assert_eq!(WHISPER_LANGUAGES.len(), 99);
        assert_eq!(name("hu"), Some("Hungarian"));
        let mut codes: Vec<&str> = WHISPER_LANGUAGES.iter().map(|l| l.0).collect();
        codes.sort_unstable();
        codes.dedup();
        assert_eq!(codes.len(), 99, "no code twice");
        let mut names: Vec<&str> = WHISPER_LANGUAGES.iter().map(|l| l.1).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), 99, "no name twice");
    }

    #[test]
    fn expected_languages_are_normalised_and_hostile_input_is_refused() {
        let v = |s: &[&str]| s.iter().map(|x| (*x).to_owned()).collect::<Vec<_>>();
        assert_eq!(expected(&v(&["HU", " en ", "hu", "", "auto"])).expect("ok"), v(&["hu", "en"]));
        assert!(expected(&[]).expect("empty").is_empty());
        assert!(expected(&v(&["xx"])).is_err());
        assert!(expected(&v(&["hu\u{0}"])).is_err());
        assert!(expected(&[String::from("x").repeat(100_000)]).is_err());
        assert_eq!(expected_from_setting("hu, en;xx  de"), v(&["hu", "en", "de"]));
        assert!(expected_from_setting("").is_empty() && expected_from_setting("nonsense").is_empty());
        assert!(expected_from_setting(&"hu,".repeat(100_000)).len() <= 1);
    }
}
