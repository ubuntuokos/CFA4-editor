//! Fetch-plan types and the `ExternalProvider` trait (CFA4-VIDEO-EXTERNAL-SOURCES-001, DP-4; layer L2).
//!
//! Pure data and validation — **no network, no file system, no L3/engine dependencies**. A provider
//! turns a validated [`ProviderDescriptor`] and a [`PlanRequest`] into a validated [`FetchPlan`].
//! The engine (L4) later maps a [`FetchPlan`] to a `cfa4-fetch-client` `Request` and to the
//! approval dialog's `ApprovalInfo`.

use std::collections::HashSet;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::ban::{BannedCategory, banned_category, banned_host};
use crate::descriptor::{DescriptorError, MAX_LIST_ENTRIES, ProviderDescriptor, check_host, https_host, valid_id};

/// The longest URL accepted in a fetch plan (matches `cfa4-fetch-client` `policy::MAX_URL`).
pub const MAX_URL_BYTES: usize = 2048;

/// The most files one download plan may contain (matches `cfa4-fetch-client` `MAX_FILES`).
pub const MAX_PLAN_FILES: usize = 256;

/// Upper bound of an oEmbed response in bytes (plan §5.5; matches `cfa4-fetch-client` `MAX_OEMBED`).
pub const MAX_OEMBED_BYTES: u64 = 1 << 20;

/// Maximum length of plain display text fields in a plan (matches `ApprovalInfo`).
pub const MAX_PLAN_TEXT_BYTES: usize = 500;

/// What kind of external request a [`FetchPlan`] describes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FetchKind {
    /// `GET` an oEmbed endpoint for metadata only (plan §5.1, §5.5).
    OEmbed,
    /// `HEAD` request to probe size and content type before a download (plan §5.1).
    Probe,
    /// Download one or more pinned files into a user-chosen directory.
    Download,
}

/// Where the result of a [`FetchPlan`] goes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PlanTarget {
    /// Metadata only (oEmbed or size probe); writes nothing to a user folder.
    MetadataOnly,
    /// Files downloaded into an absolute directory chosen by the user.
    Directory { dir: PathBuf },
}

/// One pinned file in a [`FetchKind::Download`] plan.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlannedFile {
    /// File name inside the target directory (no path separators, not `.`/`..`, no leading dot,
    /// not ending in `.part`).
    pub name: String,
    /// Its `https://` address on one of `allowed_hosts`.
    pub url: String,
    /// Expected SHA-256, 64 ASCII hex digits.
    pub sha256: String,
    /// Expected size in bytes.
    pub size: u64,
}

/// Input to [`ExternalProvider::plan`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlanRequest {
    pub kind: FetchKind,
    /// The exact `https://` URL to call (for a download, the primary file's URL).
    pub url: String,
    /// The user-chosen target directory for [`FetchKind::Download`] (`None` for oEmbed/probe).
    pub target_dir: Option<PathBuf>,
    /// Pinned files for [`FetchKind::Download`] (empty for oEmbed/probe).
    pub files: Vec<PlannedFile>,
    /// Optional byte limit override. Defaults to [`MAX_OEMBED_BYTES`] for oEmbed, `0` for probe,
    /// and the sum of `files` sizes for a download.
    pub max_bytes: Option<u64>,
    /// `Content-Length` from an earlier size probe, if known (plan §5.3).
    pub content_length: Option<u64>,
}

/// A validated, descriptor-backed plan for a single external request (plan §5.3, DP-4).
///
/// Holds everything the engine needs to show the approval window and to build the `cfa4-fetch`
/// IPC request, without any network or file-system handle.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FetchPlan {
    /// Provider id (`<kind>:<name>`).
    pub provider: String,
    /// Provider display name (plan §5.3).
    pub provider_name: String,
    /// Request kind: oEmbed metadata, size probe or file download.
    pub kind: FetchKind,
    /// Exact `https://` address to call (plan §5.3).
    pub url: String,
    /// Lower-case host extracted from `url` (guaranteed to be in `allowed_hosts`).
    pub host: String,
    /// Exact host allow-list from the provider descriptor (never empty).
    pub allowed_hosts: Vec<String>,
    /// Where the output goes.
    pub target: PlanTarget,
    /// Pinned files for [`FetchKind::Download`]; empty for oEmbed and probe.
    #[serde(default)]
    pub files: Vec<PlannedFile>,
    /// Upper byte limit of the response (oEmbed) or download.
    pub max_bytes: u64,
    /// `Content-Length` from a prior size probe, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_length: Option<u64>,
    /// Terms-of-service source from the descriptor (plan §5.3).
    pub tos_source: String,
    /// Terms-of-service review date from the descriptor (plan §5.3).
    pub tos_date: String,
    /// Optional licence note from the descriptor (plan §5.3).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub licence_note: Option<String>,
}

/// Why a [`FetchPlan`] could not be built or failed validation.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum PlanError {
    #[error("provider id {0:?} is not valid (<kind>:<name>)")]
    InvalidProvider(String),
    #[error("provider or host matches banned category {0:?}")]
    Banned(BannedCategory),
    #[error("provider {provider:?} does not permit {kind:?} requests")]
    KindNotPermitted { provider: String, kind: FetchKind },
    #[error("provider descriptor is missing required terms-of-service field `{0}`")]
    MissingTos(&'static str),
    #[error("text field `{0}` is empty, too long or contains a control character")]
    InvalidText(&'static str),
    #[error("allowed_hosts must not be empty")]
    EmptyAllowedHosts,
    #[error("allowed_hosts has more than {MAX_LIST_ENTRIES} entries")]
    TooManyAllowedHosts,
    #[error("invalid host in allowed_hosts: {0}")]
    InvalidAllowedHost(#[from] DescriptorError),
    #[error("invalid URL in `{field}`: {reason}")]
    InvalidUrl { field: &'static str, reason: String },
    #[error("plan host {host:?} does not match URL host {url_host:?}")]
    HostMismatch { host: String, url_host: String },
    #[error("host {host:?} in `{field}` is not in allowed_hosts")]
    HostNotAllowed { field: &'static str, host: String },
    #[error("target mismatch for {kind:?}: {reason}")]
    InvalidTarget { kind: FetchKind, reason: &'static str },
    #[error("invalid file specification: {0}")]
    InvalidFile(String),
    #[error("invalid size limit: {0}")]
    InvalidSize(String),
}

/// Whether `name` is a safe file name inside a target directory (matches `cfa4-fetch-client`
/// `valid_name`).
pub fn valid_file_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 255
        && !name.starts_with('.')
        && !name.ends_with(".part")
        && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

fn plain_text(s: &str, allow_empty: bool) -> bool {
    (allow_empty || !s.trim().is_empty()) && s.len() <= MAX_PLAN_TEXT_BYTES && !s.chars().any(char::is_control)
}

fn check_url(field: &'static str, url: &str) -> Result<String, PlanError> {
    if url.is_empty() || url.len() > MAX_URL_BYTES || url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(PlanError::InvalidUrl { field, reason: "empty, too long or contains whitespace/control characters".into() });
    }
    https_host(field, url).map_err(|e| PlanError::InvalidUrl { field, reason: e.to_string() })
}

impl FetchPlan {
    /// Checks every invariant of a [`FetchPlan`]: valid provider, non-empty exact `allowed_hosts`,
    /// plain `https://` URLs on allowed non-banned hosts, valid target and files, and bounded
    /// sizes and plain texts.
    pub fn validate(&self) -> Result<(), PlanError> {
        if !valid_id(&self.provider) {
            return Err(PlanError::InvalidProvider(self.provider.clone()));
        }
        if let Some(cat) = banned_category(&self.provider).or_else(|| banned_category(&self.provider_name)) {
            return Err(PlanError::Banned(cat));
        }
        if !plain_text(&self.provider_name, false) {
            return Err(PlanError::InvalidText("provider_name"));
        }
        if !plain_text(&self.tos_source, false) {
            return Err(PlanError::InvalidText("tos_source"));
        }
        if !plain_text(&self.tos_date, false) {
            return Err(PlanError::InvalidText("tos_date"));
        }
        if let Some(note) = &self.licence_note
            && !plain_text(note, true)
        {
            return Err(PlanError::InvalidText("licence_note"));
        }

        if self.allowed_hosts.is_empty() {
            return Err(PlanError::EmptyAllowedHosts);
        }
        if self.allowed_hosts.len() > MAX_LIST_ENTRIES {
            return Err(PlanError::TooManyAllowedHosts);
        }
        for host in &self.allowed_hosts {
            check_host("allowed_hosts", host)?;
            if banned_host(host) {
                return Err(PlanError::Banned(BannedCategory::ThirdPartyScraper));
            }
        }

        let url_host = check_url("url", &self.url)?;
        if self.host != url_host {
            return Err(PlanError::HostMismatch { host: self.host.clone(), url_host });
        }
        if banned_host(&url_host) {
            return Err(PlanError::Banned(BannedCategory::ThirdPartyScraper));
        }
        if !self.allowed_hosts.iter().any(|h| h == &url_host) {
            return Err(PlanError::HostNotAllowed { field: "url", host: url_host });
        }

        match self.kind {
            FetchKind::OEmbed | FetchKind::Probe => {
                if !matches!(self.target, PlanTarget::MetadataOnly) {
                    return Err(PlanError::InvalidTarget { kind: self.kind, reason: "oEmbed and probe requests must target MetadataOnly" });
                }
                if !self.files.is_empty() {
                    return Err(PlanError::InvalidFile("oEmbed and probe plans must not list files".into()));
                }
                if self.kind == FetchKind::OEmbed && (self.max_bytes == 0 || self.max_bytes > MAX_OEMBED_BYTES) {
                    return Err(PlanError::InvalidSize(format!("oEmbed max_bytes must be 1..={MAX_OEMBED_BYTES}")));
                }
            }
            FetchKind::Download => {
                let PlanTarget::Directory { dir } = &self.target else {
                    return Err(PlanError::InvalidTarget { kind: FetchKind::Download, reason: "download requests must specify an absolute Directory target" });
                };
                if !dir.is_absolute() {
                    return Err(PlanError::InvalidTarget { kind: FetchKind::Download, reason: "download target directory must be an absolute path" });
                }
                if dir.components().any(|c| matches!(c, std::path::Component::ParentDir)) {
                    return Err(PlanError::InvalidTarget { kind: FetchKind::Download, reason: "download target directory must not contain '..'" });
                }
                let Some(dir_str) = dir.to_str() else {
                    return Err(PlanError::InvalidTarget { kind: FetchKind::Download, reason: "download target directory must be valid UTF-8" });
                };
                if !plain_text(dir_str, false) {
                    return Err(PlanError::InvalidTarget {
                        kind: FetchKind::Download,
                        reason: "download target directory is too long or contains a control character",
                    });
                }
                if self.files.is_empty() {
                    return Err(PlanError::InvalidFile("download plan must list at least one file".into()));
                }
                if self.files.len() > MAX_PLAN_FILES {
                    return Err(PlanError::InvalidFile(format!("at most {MAX_PLAN_FILES} files per plan")));
                }
                let mut seen = HashSet::new();
                let mut total: u64 = 0;
                for file in &self.files {
                    if !valid_file_name(&file.name) {
                        return Err(PlanError::InvalidFile(format!("invalid file name {:?}", file.name)));
                    }
                    if !seen.insert(file.name.as_str()) {
                        return Err(PlanError::InvalidFile(format!("duplicate file name {:?}", file.name)));
                    }
                    let f_host = check_url("files.url", &file.url)?;
                    if banned_host(&f_host) {
                        return Err(PlanError::Banned(BannedCategory::ThirdPartyScraper));
                    }
                    if !self.allowed_hosts.iter().any(|h| h == &f_host) {
                        return Err(PlanError::HostNotAllowed { field: "files.url", host: f_host });
                    }
                    if file.sha256.len() != 64 || !file.sha256.chars().all(|c| c.is_ascii_hexdigit()) {
                        return Err(PlanError::InvalidFile(format!("{}: sha256 must be 64 ASCII hex digits", file.name)));
                    }
                    total = total.checked_add(file.size).ok_or_else(|| PlanError::InvalidSize("total file size overflows u64".into()))?;
                }
                if self.max_bytes == 0 || total > self.max_bytes {
                    return Err(PlanError::InvalidSize(format!("download max_bytes ({}) must be positive and >= total file size ({total})", self.max_bytes)));
                }
            }
        }

        Ok(())
    }
}

/// A descriptor-backed external provider (plan DP-4, layer L2).
///
/// Implementations never open a network connection or touch the file system; they only produce a
/// validated [`FetchPlan`] from a [`ProviderDescriptor`] and a [`PlanRequest`].
pub trait ExternalProvider: Send + Sync {
    /// The validated descriptor this provider uses.
    fn descriptor(&self) -> &ProviderDescriptor;

    /// Builds and validates a [`FetchPlan`] for `req`.
    fn plan(&self, req: &PlanRequest) -> Result<FetchPlan, PlanError>;
}

/// Default [`ExternalProvider`] backed directly by a validated [`ProviderDescriptor`].
#[derive(Clone, Debug, PartialEq)]
pub struct DescriptorProvider {
    descriptor: ProviderDescriptor,
}

impl DescriptorProvider {
    /// Wraps a validated [`ProviderDescriptor`].
    pub fn new(descriptor: ProviderDescriptor) -> Self {
        Self { descriptor }
    }

    fn permits_kind(&self, kind: FetchKind) -> bool {
        let needed = match kind {
            FetchKind::OEmbed => "oembed",
            FetchKind::Probe | FetchKind::Download => "download",
        };
        self.descriptor.kinds.iter().any(|k| k == needed)
    }
}

impl ExternalProvider for DescriptorProvider {
    fn descriptor(&self) -> &ProviderDescriptor {
        &self.descriptor
    }

    fn plan(&self, req: &PlanRequest) -> Result<FetchPlan, PlanError> {
        if !self.permits_kind(req.kind) {
            return Err(PlanError::KindNotPermitted { provider: self.descriptor.id.clone(), kind: req.kind });
        }
        let tos_source = self.descriptor.tos_source.as_deref().map(str::trim).filter(|s| !s.is_empty()).ok_or(PlanError::MissingTos("tos_source"))?.to_string();
        let tos_date = self.descriptor.tos_date.as_deref().map(str::trim).filter(|s| !s.is_empty()).ok_or(PlanError::MissingTos("tos_date"))?.to_string();

        let host = check_url("url", &req.url)?;
        let target = match req.kind {
            FetchKind::OEmbed | FetchKind::Probe => {
                if req.target_dir.is_some() {
                    return Err(PlanError::InvalidTarget { kind: req.kind, reason: "oEmbed and probe requests do not accept a target directory" });
                }
                PlanTarget::MetadataOnly
            }
            FetchKind::Download => {
                let Some(dir) = req.target_dir.clone() else {
                    return Err(PlanError::InvalidTarget { kind: FetchKind::Download, reason: "download requests require a target directory" });
                };
                PlanTarget::Directory { dir }
            }
        };

        let max_bytes = match (req.kind, req.max_bytes) {
            (_, Some(limit)) => limit,
            (FetchKind::OEmbed, None) => MAX_OEMBED_BYTES,
            (FetchKind::Probe, None) => 0,
            (FetchKind::Download, None) => req
                .files
                .iter()
                .try_fold(0u64, |acc, f| acc.checked_add(f.size))
                .ok_or_else(|| PlanError::InvalidSize("total file size overflows u64".into()))?,
        };

        let plan = FetchPlan {
            provider: self.descriptor.id.clone(),
            provider_name: self.descriptor.name.clone(),
            kind: req.kind,
            url: req.url.clone(),
            host,
            allowed_hosts: self.descriptor.allowed_hosts.clone(),
            target,
            files: req.files.clone(),
            max_bytes,
            content_length: req.content_length,
            tos_source,
            tos_date,
            licence_note: self.descriptor.licence_note.clone(),
        };
        plan.validate()?;
        Ok(plan)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::validate_descriptor;

    const OEMBED_TOML: &str = r#"
schema = 1
id = "oembed:pelda"
name = "Példa videószolgáltató"
kinds = ["oembed"]
allowed_hosts = ["www.pelda.hu"]
endpoint = "https://www.pelda.hu/oembed"
tos_source = "https://www.pelda.hu/aszf"
tos_date = "2026-12-01"
tos_permits = ["oembed"]
tos_quote = "A nyilvános oEmbed végpont használható."
legal_gate = "F2-001"
licence_note = "CC-BY 4.0"
"#;

    const DOWNLOAD_TOML: &str = r#"
schema = 1
id = "download:pelda-media"
name = "Példa letöltő"
kinds = ["download"]
allowed_hosts = ["cdn.pelda.hu"]
endpoint = "https://cdn.pelda.hu/files"
tos_source = "https://cdn.pelda.hu/aszf"
tos_date = "2026-12-01"
tos_permits = ["download"]
tos_quote = "Nyílt letöltés engedélyezett."
legal_gate = "F2-002"
licence_note = "Public Domain"
"#;

    fn oembed_provider() -> DescriptorProvider {
        DescriptorProvider::new(validate_descriptor(OEMBED_TOML).expect("valid oembed descriptor"))
    }

    fn download_provider() -> DescriptorProvider {
        DescriptorProvider::new(validate_descriptor(DOWNLOAD_TOML).expect("valid download descriptor"))
    }

    fn sample_sha256() -> String {
        "a".repeat(64)
    }

    #[test]
    fn oembed_plan_builds_and_validates() {
        let provider = oembed_provider();
        let plan = provider
            .plan(&PlanRequest {
                kind: FetchKind::OEmbed,
                url: "https://www.pelda.hu/oembed?url=https%3A%2F%2Fwww.pelda.hu%2Fv%2F1".into(),
                target_dir: None,
                files: vec![],
                max_bytes: None,
                content_length: None,
            })
            .expect("valid oembed plan");

        assert_eq!(plan.provider, "oembed:pelda");
        assert_eq!(plan.host, "www.pelda.hu");
        assert_eq!(plan.allowed_hosts, vec!["www.pelda.hu"]);
        assert_eq!(plan.max_bytes, MAX_OEMBED_BYTES);
        assert_eq!(plan.target, PlanTarget::MetadataOnly);
        assert_eq!(plan.licence_note.as_deref(), Some("CC-BY 4.0"));
    }

    #[test]
    fn probe_and_download_plans_build_and_validate() {
        let provider = download_provider();
        let probe = provider
            .plan(&PlanRequest {
                kind: FetchKind::Probe,
                url: "https://cdn.pelda.hu/clip.mp4".into(),
                target_dir: None,
                files: vec![],
                max_bytes: None,
                content_length: None,
            })
            .expect("valid probe plan");
        assert_eq!(probe.kind, FetchKind::Probe);
        assert_eq!(probe.target, PlanTarget::MetadataOnly);

        let dl = provider
            .plan(&PlanRequest {
                kind: FetchKind::Download,
                url: "https://cdn.pelda.hu/clip.mp4".into(),
                target_dir: Some(PathBuf::from("/tmp/cfa4-external-test")),
                files: vec![PlannedFile { name: "clip.mp4".into(), url: "https://cdn.pelda.hu/clip.mp4".into(), sha256: sample_sha256(), size: 4096 }],
                max_bytes: None,
                content_length: Some(4096),
            })
            .expect("valid download plan");
        assert_eq!(dl.kind, FetchKind::Download);
        assert_eq!(dl.max_bytes, 4096);
        assert_eq!(dl.content_length, Some(4096));
    }

    #[test]
    fn refuses_unpermitted_kind() {
        let provider = oembed_provider();
        let err = provider
            .plan(&PlanRequest {
                kind: FetchKind::Download,
                url: "https://www.pelda.hu/clip.mp4".into(),
                target_dir: Some(PathBuf::from("/tmp/out")),
                files: vec![PlannedFile { name: "clip.mp4".into(), url: "https://www.pelda.hu/clip.mp4".into(), sha256: sample_sha256(), size: 100 }],
                max_bytes: None,
                content_length: None,
            })
            .expect_err("oembed provider must refuse download");
        assert!(matches!(err, PlanError::KindNotPermitted { kind: FetchKind::Download, .. }));
    }

    #[test]
    fn refuses_empty_or_invalid_url_and_host_outside_allowlist() {
        let provider = oembed_provider();
        for bad_url in [
            "",
            "http://www.pelda.hu/oembed",
            "https://user:pw@www.pelda.hu/oembed",
            "https://www.pelda.hu:8443/oembed",
            "https://127.0.0.1/oembed",
            "https://www.pelda.hu/oembed with space",
        ] {
            let err = provider
                .plan(&PlanRequest { kind: FetchKind::OEmbed, url: bad_url.into(), target_dir: None, files: vec![], max_bytes: None, content_length: None })
                .expect_err("bad url must be refused");
            assert!(matches!(err, PlanError::InvalidUrl { .. }), "{bad_url:?} -> {err:?}");
        }

        let err = provider
            .plan(&PlanRequest {
                kind: FetchKind::OEmbed,
                url: "https://evil.example/oembed".into(),
                target_dir: None,
                files: vec![],
                max_bytes: None,
                content_length: None,
            })
            .expect_err("host outside allowed_hosts must be refused");
        assert!(matches!(err, PlanError::HostNotAllowed { field: "url", .. }));
    }

    #[test]
    fn validate_refuses_empty_allowed_hosts_and_relative_or_parent_dir() {
        let mut plan = oembed_provider()
            .plan(&PlanRequest {
                kind: FetchKind::OEmbed,
                url: "https://www.pelda.hu/oembed".into(),
                target_dir: None,
                files: vec![],
                max_bytes: None,
                content_length: None,
            })
            .expect("valid plan");

        plan.allowed_hosts.clear();
        assert_eq!(plan.validate(), Err(PlanError::EmptyAllowedHosts));

        let dl_provider = download_provider();
        for bad_dir in [PathBuf::from("relative/dir"), PathBuf::from("/tmp/../escape")] {
            let err = dl_provider
                .plan(&PlanRequest {
                    kind: FetchKind::Download,
                    url: "https://cdn.pelda.hu/clip.mp4".into(),
                    target_dir: Some(bad_dir.clone()),
                    files: vec![PlannedFile { name: "clip.mp4".into(), url: "https://cdn.pelda.hu/clip.mp4".into(), sha256: sample_sha256(), size: 128 }],
                    max_bytes: None,
                    content_length: None,
                })
                .expect_err("bad dir must be refused");
            assert!(matches!(err, PlanError::InvalidTarget { .. }), "{bad_dir:?} -> {err:?}");
        }
    }

    #[test]
    fn validate_refuses_bad_download_file_specs() {
        let dl_provider = download_provider();
        let err = dl_provider
            .plan(&PlanRequest {
                kind: FetchKind::Download,
                url: "https://cdn.pelda.hu/clip.mp4".into(),
                target_dir: Some(PathBuf::from("/tmp/out")),
                files: vec![PlannedFile { name: "clip.mp4".into(), url: "https://cdn.pelda.hu/clip.mp4".into(), sha256: "not-hex".into(), size: 128 }],
                max_bytes: None,
                content_length: None,
            })
            .expect_err("bad sha256");
        assert!(matches!(err, PlanError::InvalidFile(_)));

        let err = dl_provider
            .plan(&PlanRequest {
                kind: FetchKind::Download,
                url: "https://cdn.pelda.hu/clip.mp4".into(),
                target_dir: Some(PathBuf::from("/tmp/out")),
                files: vec![PlannedFile { name: "clip.mp4".into(), url: "https://other.example/clip.mp4".into(), sha256: sample_sha256(), size: 128 }],
                max_bytes: None,
                content_length: None,
            })
            .expect_err("file host not allowed");
        assert!(matches!(err, PlanError::HostNotAllowed { field: "files.url", .. }));
    }
}
