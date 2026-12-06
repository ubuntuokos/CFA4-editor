//! The provider descriptor (plan §4.5, KDN-18): a TOML data file per provider, and its validator.
//!
//! Nothing is trusted: the text is size-limited, parsed, and every rule of the plan is checked, all
//! violations reported together. The v1.0 package ships no descriptor; one enters only with an F2
//! legal decision (`legal_gate`).

use std::net::IpAddr;

use chrono::NaiveDate;
use serde::Deserialize;

use crate::ban::{BannedCategory, banned_category, banned_host};

/// Largest descriptor text accepted (bytes).
pub const MAX_DESCRIPTOR_BYTES: usize = 64 * 1024;
/// Most entries in a list field.
pub const MAX_LIST_ENTRIES: usize = 32;
/// Longest text field (characters).
pub const MAX_TEXT_CHARS: usize = 2000;
/// A terms-of-service check older than this many days is due again.
pub const TOS_VALID_DAYS: i64 = 365;

/// The kinds a descriptor may declare.
const KINDS: &[&str] = &["oembed", "download"];
/// Keys that would carry a secret or a login (plan §4.5, V-3, V-4).
const AUTH_KEYS: &[&str] = &["api_key", "apikey", "token", "auth", "authorization", "cookie", "cookies", "header", "headers", "password", "secret"];
/// Keys that would switch a provider on by default (plan §4.5, V-5).
const DEFAULT_ON_KEYS: &[&str] = &["enabled", "default_enabled", "enabled_by_default", "default_on", "auto_enable", "autostart", "default"];

/// A validated provider descriptor.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProviderDescriptor {
    pub schema: i64,
    pub id: String,
    pub name: String,
    pub kinds: Vec<String>,
    pub allowed_hosts: Vec<String>,
    #[serde(default)]
    pub url_schemes: Vec<String>,
    #[serde(default)]
    pub endpoint: Option<String>,
    #[serde(default)]
    pub tos_source: Option<String>,
    #[serde(default)]
    pub tos_date: Option<String>,
    #[serde(default)]
    pub tos_permits: Vec<String>,
    #[serde(default)]
    pub tos_quote: Option<String>,
    #[serde(default)]
    pub legal_gate: Option<String>,
    #[serde(default)]
    pub licence_note: Option<String>,
}

/// Whether the terms-of-service check of a descriptor is still valid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TosStatus {
    /// Checked within the last [`TOS_VALID_DAYS`] days.
    Current,
    /// Older than that (or dated in the future): the descriptor is not usable until F2 checks again.
    ReviewDue,
}

impl ProviderDescriptor {
    /// The terms-of-service status on `today`. A date that cannot be read counts as due.
    pub fn tos_status(&self, today: NaiveDate) -> TosStatus {
        let checked = self.tos_date.as_deref().and_then(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").ok());
        match checked {
            Some(date) => {
                let age = today.signed_duration_since(date).num_days();
                if (0..=TOS_VALID_DAYS).contains(&age) { TosStatus::Current } else { TosStatus::ReviewDue }
            }
            None => TosStatus::ReviewDue,
        }
    }
}

/// Why a descriptor was refused.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum DescriptorError {
    #[error("the descriptor is larger than {MAX_DESCRIPTOR_BYTES} bytes")]
    TooLarge,
    #[error("the descriptor cannot be read: {0}")]
    Parse(String),
    #[error("unsupported schema {0} (only 1)")]
    UnsupportedSchema(i64),
    #[error("`id` must look like `oembed:name` or `download:name` (a-z, 0-9, `.`, `_`, `-`)")]
    BadId,
    #[error("`name` is empty or too long")]
    BadName,
    #[error("`kinds` must be a non-empty list of `oembed` or `download`")]
    BadKinds,
    #[error("a list is longer than {MAX_LIST_ENTRIES} entries")]
    ListTooLong,
    #[error("a text is longer than {MAX_TEXT_CHARS} characters")]
    TextTooLong,
    #[error("`{0}` is missing")]
    MissingField(&'static str),
    #[error("`tos_date` is not a date (YYYY-MM-DD)")]
    BadDate,
    #[error("`kinds` contains `{0}`, which `tos_permits` does not")]
    KindNotPermitted(String),
    #[error("`{0}` uses http://, only https:// is allowed")]
    Http(String),
    #[error("`{0}` is not an https:// URL")]
    NotHttps(String),
    #[error("`{0}` has a wildcard in the host")]
    Wildcard(String),
    #[error("`{0}` has an IP address as the host")]
    IpLiteral(String),
    #[error("`{0}` has user information in the URL")]
    Userinfo(String),
    #[error("`{0}` has a port other than 443")]
    BadPort(String),
    #[error("`{0}` has a host that is not a plain lowercase host name")]
    BadHost(String),
    #[error("`{field}` has the host `{host}`, which is not in `allowed_hosts`")]
    HostNotAllowed { field: String, host: String },
    #[error("`{0}` is a field for a secret or a login; descriptors carry none")]
    AuthField(String),
    #[error("`{0}` would switch the provider on by default; providers start off")]
    DefaultOn(String),
    #[error("`{field}` falls under a banned category: {}", category.label())]
    Banned { field: &'static str, category: BannedCategory },
    #[error("the host `{0}` belongs to a third-party scraper platform")]
    ThirdPartyHost(String),
}

/// The host of an `https://` URL, with the plan's URL rules applied to the part before the path.
fn https_host(field: &str, url: &str) -> Result<String, DescriptorError> {
    if url.len() >= 7 && url[..7].eq_ignore_ascii_case("http://") {
        return Err(DescriptorError::Http(field.into()));
    }
    let Some(rest) = url.strip_prefix("https://") else { return Err(DescriptorError::NotHttps(field.into())) };
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..end];
    if authority.contains('@') {
        return Err(DescriptorError::Userinfo(field.into()));
    }
    if authority.starts_with('[') {
        return Err(DescriptorError::IpLiteral(field.into()));
    }
    let host = match authority.split_once(':') {
        Some((host, port)) => {
            if port != "443" {
                return Err(DescriptorError::BadPort(field.into()));
            }
            host
        }
        None => authority,
    };
    check_host(field, host)?;
    Ok(host.to_string())
}

/// A plain, lowercase host name with at least one dot; never a wildcard or an IP address.
fn check_host(field: &str, host: &str) -> Result<(), DescriptorError> {
    if host.contains('*') {
        return Err(DescriptorError::Wildcard(field.into()));
    }
    if host.parse::<IpAddr>().is_ok() {
        return Err(DescriptorError::IpLiteral(field.into()));
    }
    let label_ok = |l: &str| {
        !l.is_empty()
            && l.len() <= 63
            && !l.starts_with('-')
            && !l.ends_with('-')
            && l.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    };
    let ok = host.len() <= 253 && host.contains('.') && host.split('.').all(label_ok);
    if ok { Ok(()) } else { Err(DescriptorError::BadHost(field.into())) }
}

fn valid_id(id: &str) -> bool {
    let Some((kind, name)) = id.split_once(':') else { return false };
    KINDS.contains(&kind)
        && (1..=48).contains(&name.len())
        && name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'_' | b'-'))
}

fn required<'a>(value: &'a Option<String>, name: &'static str, errors: &mut Vec<DescriptorError>) -> Option<&'a str> {
    match value.as_deref().map(str::trim) {
        Some(v) if !v.is_empty() => Some(v),
        _ => {
            errors.push(DescriptorError::MissingField(name));
            None
        }
    }
}

/// Parses and validates a descriptor (plan §4.5). On refusal, every violation found is returned.
pub fn validate_descriptor(text: &str) -> Result<ProviderDescriptor, Vec<DescriptorError>> {
    if text.len() > MAX_DESCRIPTOR_BYTES {
        return Err(vec![DescriptorError::TooLarge]);
    }
    let table: toml::Table = toml::from_str(text).map_err(|e| vec![DescriptorError::Parse(e.message().to_string())])?;
    // keys that must never be there, named before the general parse so the reason is the clear one
    let mut errors = Vec::new();
    for key in table.keys() {
        let lower = key.to_ascii_lowercase();
        if AUTH_KEYS.contains(&lower.as_str()) {
            errors.push(DescriptorError::AuthField(key.clone()));
        } else if DEFAULT_ON_KEYS.contains(&lower.as_str()) {
            errors.push(DescriptorError::DefaultOn(key.clone()));
        }
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    let d: ProviderDescriptor = table.try_into().map_err(|e: toml::de::Error| vec![DescriptorError::Parse(e.message().to_string())])?;

    if d.schema != 1 {
        errors.push(DescriptorError::UnsupportedSchema(d.schema));
    }
    if !valid_id(&d.id) {
        errors.push(DescriptorError::BadId);
    }
    if d.name.trim().is_empty() || d.name.chars().count() > 100 {
        errors.push(DescriptorError::BadName);
    }
    if let Some(category) = banned_category(&d.id) {
        errors.push(DescriptorError::Banned { field: "id", category });
    }
    if let Some(category) = banned_category(&d.name) {
        errors.push(DescriptorError::Banned { field: "name", category });
    }
    if d.kinds.is_empty() || !d.kinds.iter().all(|k| KINDS.contains(&k.as_str())) {
        errors.push(DescriptorError::BadKinds);
    }
    if [d.kinds.len(), d.allowed_hosts.len(), d.url_schemes.len(), d.tos_permits.len()].iter().any(|n| *n > MAX_LIST_ENTRIES) {
        errors.push(DescriptorError::ListTooLong);
        return Err(errors);
    }
    let texts =
        [Some(d.name.as_str()), d.tos_quote.as_deref(), d.licence_note.as_deref(), d.tos_source.as_deref(), d.legal_gate.as_deref(), d.endpoint.as_deref()];
    if texts.iter().flatten().any(|t| t.chars().count() > MAX_TEXT_CHARS) || d.url_schemes.iter().any(|u| u.chars().count() > MAX_TEXT_CHARS) {
        errors.push(DescriptorError::TextTooLong);
        return Err(errors);
    }

    // the terms of service: all four fields, and what `kinds` uses must be what the terms permit
    if let Some(source) = required(&d.tos_source, "tos_source", &mut errors) {
        if let Err(e) = https_host("tos_source", source) {
            errors.push(e);
        }
    }
    if let Some(date) = required(&d.tos_date, "tos_date", &mut errors) {
        if NaiveDate::parse_from_str(date, "%Y-%m-%d").is_err() || date.len() != 10 {
            errors.push(DescriptorError::BadDate);
        }
    }
    required(&d.tos_quote, "tos_quote", &mut errors);
    required(&d.legal_gate, "legal_gate", &mut errors);
    for kind in &d.kinds {
        if !d.tos_permits.contains(kind) {
            errors.push(DescriptorError::KindNotPermitted(kind.clone()));
        }
    }

    // hosts: exact names only, and every URL of the descriptor stays on them
    if d.allowed_hosts.is_empty() {
        errors.push(DescriptorError::MissingField("allowed_hosts"));
    }
    for host in &d.allowed_hosts {
        match check_host("allowed_hosts", host) {
            Ok(()) if banned_host(host) => errors.push(DescriptorError::ThirdPartyHost(host.clone())),
            Ok(()) => {}
            Err(e) => errors.push(e),
        }
    }
    let url_fields = d.endpoint.iter().map(|u| ("endpoint", u)).chain(d.url_schemes.iter().map(|u| ("url_schemes", u)));
    for (field, url) in url_fields {
        match https_host(field, url) {
            Ok(host) if !d.allowed_hosts.contains(&host) => errors.push(DescriptorError::HostNotAllowed { field: field.into(), host }),
            Ok(_) => {}
            Err(e) => errors.push(e),
        }
    }
    if errors.is_empty() { Ok(d) } else { Err(errors) }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A valid sample (a test fixture only: the package ships no descriptor).
    const GOOD: &str = r#"
schema = 1
id = "oembed:pelda"
name = "Példa videószolgáltató"
kinds = ["oembed"]
allowed_hosts = ["www.pelda.hu"]
url_schemes = ["https://www.pelda.hu/video/*"]
endpoint = "https://www.pelda.hu/oembed"
tos_source = "https://www.pelda.hu/aszf"
tos_date = "2026-11-15"
tos_permits = ["oembed"]
tos_quote = "A metaadat lekérése megengedett."
legal_gate = "F2-pelda-2026-11-15"
licence_note = "A tartalom a feltöltőé; a CFA4 csak a metaadatot tárolja."
"#;

    fn refused(text: &str) -> Vec<DescriptorError> {
        validate_descriptor(text).expect_err("must be refused")
    }

    /// The sample with one line replaced.
    fn with(find: &str, replace: &str) -> String {
        assert!(GOOD.contains(find), "{find}");
        GOOD.replacen(find, replace, 1)
    }

    #[test]
    fn a_valid_sample_is_accepted() {
        let d = validate_descriptor(GOOD).expect("valid");
        assert_eq!(d.id, "oembed:pelda");
        assert_eq!(d.allowed_hosts, ["www.pelda.hu"]);
    }

    #[test]
    fn missing_terms_fields_are_refused() {
        for (line, field) in [
            ("tos_source = \"https://www.pelda.hu/aszf\"\n", "tos_source"),
            ("tos_date = \"2026-11-15\"\n", "tos_date"),
            ("tos_quote = \"A metaadat lekérése megengedett.\"\n", "tos_quote"),
            ("legal_gate = \"F2-pelda-2026-11-15\"\n", "legal_gate"),
        ] {
            assert!(refused(&with(line, "")).contains(&DescriptorError::MissingField(field)), "{field}");
        }
        assert!(refused(&with("legal_gate = \"F2-pelda-2026-11-15\"", "legal_gate = \"  \"")).contains(&DescriptorError::MissingField("legal_gate")));
    }

    #[test]
    fn kinds_must_be_permitted_by_the_terms() {
        let e = refused(&with("kinds = [\"oembed\"]", "kinds = [\"oembed\", \"download\"]"));
        assert!(e.contains(&DescriptorError::KindNotPermitted("download".into())));
        assert!(refused(&with("kinds = [\"oembed\"]", "kinds = [\"stream\"]")).contains(&DescriptorError::BadKinds));
        assert!(refused(&with("kinds = [\"oembed\"]", "kinds = []")).contains(&DescriptorError::BadKinds));
    }

    #[test]
    fn urls_must_be_plain_https_on_an_allowed_host() {
        assert!(refused(&with("https://www.pelda.hu/oembed", "http://www.pelda.hu/oembed")).contains(&DescriptorError::Http("endpoint".into())));
        assert!(refused(&with("https://www.pelda.hu/oembed", "ftp://www.pelda.hu/oembed")).contains(&DescriptorError::NotHttps("endpoint".into())));
        assert!(refused(&with("https://www.pelda.hu/oembed", "https://user:pw@www.pelda.hu/oembed")).contains(&DescriptorError::Userinfo("endpoint".into())));
        assert!(refused(&with("https://www.pelda.hu/oembed", "https://www.pelda.hu:8443/oembed")).contains(&DescriptorError::BadPort("endpoint".into())));
        assert!(refused(&with("https://www.pelda.hu/oembed", "https://192.168.0.1/oembed")).contains(&DescriptorError::IpLiteral("endpoint".into())));
        assert!(refused(&with("https://www.pelda.hu/oembed", "https://[::1]/oembed")).contains(&DescriptorError::IpLiteral("endpoint".into())));
        assert!(refused(&with("https://www.pelda.hu/oembed", "https://*.pelda.hu/oembed")).contains(&DescriptorError::Wildcard("endpoint".into())));
        assert!(
            refused(&with("https://www.pelda.hu/oembed", "https://other.hu/oembed"))
                .iter()
                .any(|e| matches!(e, DescriptorError::HostNotAllowed { field, host } if field == "endpoint" && host == "other.hu"))
        );
        assert!(
            refused(&with("https://www.pelda.hu/video/*", "https://other.hu/video/*"))
                .iter()
                .any(|e| matches!(e, DescriptorError::HostNotAllowed { field, .. } if field == "url_schemes"))
        );
        // an explicit :443 is the same port and stays fine; a star in the path is the oEmbed scheme form
        assert!(validate_descriptor(&with("https://www.pelda.hu/oembed", "https://www.pelda.hu:443/oembed")).is_ok());
    }

    #[test]
    fn hosts_are_exact_lowercase_names() {
        for bad in ["*", "*.pelda.hu", "10.0.0.1", "::1", "localhost", "Www.Pelda.hu", "pelda..hu", "-a.hu", "a b.hu", "pelda.hu:443"] {
            let e = refused(&with("allowed_hosts = [\"www.pelda.hu\"]", &format!("allowed_hosts = [\"{bad}\"]")));
            assert!(!e.is_empty(), "{bad:?}");
        }
        assert!(refused(&with("allowed_hosts = [\"www.pelda.hu\"]", "allowed_hosts = []")).contains(&DescriptorError::MissingField("allowed_hosts")));
    }

    #[test]
    fn secret_and_login_fields_are_refused() {
        for key in ["api_key", "token", "auth", "cookie", "header", "Cookie", "authorization"] {
            let e = refused(&format!("{GOOD}\n{key} = \"x\"\n"));
            assert_eq!(e, vec![DescriptorError::AuthField(key.into())], "{key}");
        }
    }

    #[test]
    fn default_on_fields_are_refused() {
        for key in ["enabled", "default_enabled", "enabled_by_default", "autostart"] {
            let e = refused(&format!("{GOOD}\n{key} = true\n"));
            assert_eq!(e, vec![DescriptorError::DefaultOn(key.into())], "{key}");
        }
    }

    #[test]
    fn banned_names_and_scraper_hosts_are_refused() {
        let e = refused(&with("id = \"oembed:pelda\"", "id = \"download:watermark-remover\""));
        assert!(e.contains(&DescriptorError::Banned { field: "id", category: BannedCategory::WatermarkRemoval }));
        let e = refused(&with("name = \"Példa videószolgáltató\"", "name = \"Comments Scraper\""));
        assert!(e.iter().any(|x| matches!(x, DescriptorError::Banned { field: "name", .. })));
        let e = refused(&with("allowed_hosts = [\"www.pelda.hu\"]", "allowed_hosts = [\"www.pelda.hu\", \"api.apify.com\"]"));
        assert!(e.contains(&DescriptorError::ThirdPartyHost("api.apify.com".into())));
    }

    #[test]
    fn bad_schema_id_name_and_date_are_refused() {
        assert!(refused(&with("schema = 1", "schema = 2")).contains(&DescriptorError::UnsupportedSchema(2)));
        for bad in ["pelda", "oembed:", "oembed:Pelda", "stream:x", &format!("oembed:{}", "a".repeat(49))] {
            assert!(refused(&with("id = \"oembed:pelda\"", &format!("id = \"{bad}\""))).contains(&DescriptorError::BadId), "{bad}");
        }
        assert!(refused(&with("name = \"Példa videószolgáltató\"", "name = \"\"")).contains(&DescriptorError::BadName));
        for bad in ["2026-13-01", "15.11.2026", "2026-1-5", "not a date"] {
            assert!(refused(&with("tos_date = \"2026-11-15\"", &format!("tos_date = \"{bad}\""))).contains(&DescriptorError::BadDate), "{bad}");
        }
    }

    #[test]
    fn unknown_keys_broken_toml_and_huge_files_are_refused() {
        assert!(matches!(refused(&format!("{GOOD}\nsurprise = 1\n"))[0], DescriptorError::Parse(_)));
        assert!(matches!(refused("schema = [")[0], DescriptorError::Parse(_)));
        assert_eq!(refused(&" ".repeat(MAX_DESCRIPTOR_BYTES + 1)), vec![DescriptorError::TooLarge]);
        let many = format!("[{}]", vec!["\"a.hu\""; MAX_LIST_ENTRIES + 1].join(","));
        assert!(refused(&with("allowed_hosts = [\"www.pelda.hu\"]", &format!("allowed_hosts = {many}"))).contains(&DescriptorError::ListTooLong));
        assert!(
            refused(&with("tos_quote = \"A metaadat lekérése megengedett.\"", &format!("tos_quote = \"{}\"", "q".repeat(MAX_TEXT_CHARS + 1))))
                .contains(&DescriptorError::TextTooLong)
        );
    }

    #[test]
    fn the_terms_check_expires_after_365_days() {
        let d = validate_descriptor(GOOD).expect("valid");
        let day = |y, m, dd| NaiveDate::from_ymd_opt(y, m, dd).expect("date");
        assert_eq!(d.tos_status(day(2026, 11, 15)), TosStatus::Current);
        assert_eq!(d.tos_status(day(2027, 11, 15)), TosStatus::Current, "exactly 365 days");
        assert_eq!(d.tos_status(day(2027, 11, 16)), TosStatus::ReviewDue, "366 days");
        assert_eq!(d.tos_status(day(2026, 11, 14)), TosStatus::ReviewDue, "dated in the future");
    }
}
