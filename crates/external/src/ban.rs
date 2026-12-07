//! The banned categories (plan §6, decision V-10) and third-party scrapers (V-2).
//!
//! There is no provider descriptor, command or code for these. The validator refuses a descriptor whose
//! `id` or `name` matches one, or whose host is a third-party scraper platform. The match is on the
//! letters and digits of the text, lowercased, so `View-Generator` and `view generator` are the same.

/// A category CFA4 never offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BannedCategory {
    /// Removing watermarks.
    WatermarkRemoval,
    /// Generating views.
    ViewGeneration,
    /// Access with cookies of an account.
    CookieAccess,
    /// Residential proxies.
    ResidentialProxy,
    /// Collecting e-mail addresses and phone numbers.
    ContactHarvesting,
    /// Adult content.
    AdultContent,
    /// Collecting comments in bulk.
    BulkComments,
    /// A third party's scraper, aggregator or API marketplace (S2).
    ThirdPartyScraper,
}

impl BannedCategory {
    /// A short name for messages.
    pub fn label(self) -> &'static str {
        match self {
            Self::WatermarkRemoval => "watermark removal",
            Self::ViewGeneration => "view generation",
            Self::CookieAccess => "cookie-based access",
            Self::ResidentialProxy => "residential proxy",
            Self::ContactHarvesting => "e-mail and phone number collection",
            Self::AdultContent => "adult content",
            Self::BulkComments => "bulk comment collection",
            Self::ThirdPartyScraper => "third-party scraper",
        }
    }
}

/// Keywords per category, already reduced to lowercase letters and digits.
const KEYWORDS: &[(BannedCategory, &[&str])] = &[
    (BannedCategory::WatermarkRemoval, &["watermark", "vizjel", "vízjel"]),
    (BannedCategory::ViewGeneration, &["viewgenerator", "viewbot", "viewbooster", "viewcounter", "nezettseg", "nézettség"]),
    (BannedCategory::CookieAccess, &["cookie", "süti"]),
    (BannedCategory::ResidentialProxy, &["proxy"]),
    (BannedCategory::ContactHarvesting, &["email", "phonenumber", "telefon"]),
    (BannedCategory::AdultContent, &["adult", "porn", "nsfw", "xxx", "erotic", "felnott", "felnőtt"]),
    (BannedCategory::BulkComments, &["comment", "komment"]),
    (BannedCategory::ThirdPartyScraper, &["apify", "apimesa", "scraper"]),
];

/// Hosts of third-party scraper platforms: a descriptor's host may only be the content's own platform.
const SCRAPER_HOSTS: &[&str] = &["apify.com", "apimesa.com"];

fn reduce(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// The banned category the text (a descriptor `id` or `name`) falls under, if any.
pub fn banned_category(text: &str) -> Option<BannedCategory> {
    let reduced = reduce(text);
    KEYWORDS.iter().find(|(_, words)| words.iter().any(|w| reduced.contains(&reduce(w)))).map(|(category, _)| *category)
}

/// True when the host is, or is under, a third-party scraper platform.
pub fn banned_host(host: &str) -> bool {
    let host = host.to_ascii_lowercase();
    SCRAPER_HOSTS.iter().any(|d| host == *d || host.ends_with(&format!(".{d}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_category_is_recognised() {
        let cases = [
            ("download:watermark-remover", BannedCategory::WatermarkRemoval),
            ("Vízjel eltávolító", BannedCategory::WatermarkRemoval),
            ("View Generator", BannedCategory::ViewGeneration),
            ("download:view-booster", BannedCategory::ViewGeneration),
            ("oembed:cookie-login", BannedCategory::CookieAccess),
            ("Residential Proxy video", BannedCategory::ResidentialProxy),
            ("Email and Phone Number Finder", BannedCategory::ContactHarvesting),
            ("oembed:adult-videos", BannedCategory::AdultContent),
            ("Comments Scraper", BannedCategory::BulkComments),
            ("Apify actor", BannedCategory::ThirdPartyScraper),
        ];
        for (text, category) in cases {
            assert_eq!(banned_category(text), Some(category), "{text}");
        }
    }

    #[test]
    fn innocent_names_pass() {
        for text in ["oembed:pelda", "Példa videószolgáltató", "download:archive-example", "Public Domain Films"] {
            assert_eq!(banned_category(text), None, "{text}");
        }
    }

    #[test]
    fn scraper_platform_hosts_are_banned_with_their_subdomains() {
        assert!(banned_host("apify.com") && banned_host("API.Apify.com") && banned_host("apimesa.com"));
        assert!(!banned_host("notapify.com") && !banned_host("www.pelda.hu"));
    }
}
