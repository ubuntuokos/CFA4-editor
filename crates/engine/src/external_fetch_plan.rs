//! Engine-side mapping of external [`FetchPlan`]s (CFA4-VIDEO-EXTERNAL-SOURCES-001, DP-4, §5.3, §14).
//!
//! Single place that:
//! 1. Enforces the three-level kill switches ([`ExternalPrefs::check`], §14 rows 18 and 40)
//!    **before** any [`FetchPlan`] is created (when a level or provider is off, no plan is built).
//! 2. Maps a validated [`FetchPlan`] to a [`cfa4_fetch_client::Request`] carrying the provider's
//!    exact `allowed_hosts` allow-list.
//! 3. Maps a validated [`FetchPlan`] to an [`ApprovalInfo`] carrying every required §5.3 field and
//!    validates it via [`ApprovalInfo::validate`].

use std::path::Path;

use cfa4_external::{ExternalProvider, FetchKind, FetchPlan, PlanError, PlanRequest, PlanTarget};
use cfa4_fetch_client::{FileSpec, Kind as FetchClientKind, Request as FetchRequest};

use crate::external_approval::{ApprovalInfo, LEAVES, Target as ApprovalTarget};
use crate::external_log::Purpose;
use crate::external_prefs::{Disabled, ExternalPrefs, Need};

/// Errors when building or mapping an external [`FetchPlan`].
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum FetchPlanError {
    #[error(transparent)]
    Disabled(#[from] Disabled),
    #[error(transparent)]
    InvalidPlan(#[from] PlanError),
    #[error("invalid fetch-client request: {0}")]
    InvalidRequest(String),
    #[error("invalid approval info: {0}")]
    InvalidApproval(String),
}

/// The preference level required for a [`FetchKind`].
pub fn need_for(kind: FetchKind) -> Need {
    match kind {
        FetchKind::OEmbed | FetchKind::Probe => Need::Metadata,
        FetchKind::Download => Need::Download,
    }
}

/// Builds a validated [`FetchPlan`] only when every required switch in `prefs` is enabled.
///
/// If the global network switch, the download switch (for downloads), or the provider switch is
/// off, returns `Err(FetchPlanError::Disabled(_))` without invoking the provider or producing a plan
/// (plan §14 rows 18 and 40).
pub fn build_fetch_plan(prefs: &ExternalPrefs, provider: &dyn ExternalProvider, req: &PlanRequest) -> std::result::Result<FetchPlan, FetchPlanError> {
    prefs.check(need_for(req.kind), &provider.descriptor().id)?;
    let plan = provider.plan(req)?;
    plan.validate()?;
    Ok(plan)
}

/// Maps a validated [`FetchPlan`] to a [`cfa4_fetch_client::Request`] with `allowed_hosts` always set.
///
/// `work_dir` is the absolute directory passed as `Request::dir` for [`FetchKind::OEmbed`] and
/// [`FetchKind::Probe`] (which write no user files, while `cfa4-fetch` still requires an absolute
/// directory for confinement). For [`FetchKind::Download`], the plan's own target directory is used.
pub fn to_fetch_request(plan: &FetchPlan, work_dir: &Path) -> std::result::Result<FetchRequest, FetchPlanError> {
    plan.validate()?;
    let allowed_hosts = Some(plan.allowed_hosts.clone());
    let req = match plan.kind {
        FetchKind::OEmbed => {
            FetchRequest { kind: FetchClientKind::OEmbed, url: Some(plan.url.clone()), dir: work_dir.to_path_buf(), files: Vec::new(), allowed_hosts }
        }
        FetchKind::Probe => {
            FetchRequest { kind: FetchClientKind::Probe, url: Some(plan.url.clone()), dir: work_dir.to_path_buf(), files: Vec::new(), allowed_hosts }
        }
        FetchKind::Download => {
            let PlanTarget::Directory { dir } = &plan.target else {
                return Err(FetchPlanError::InvalidPlan(PlanError::InvalidTarget {
                    kind: FetchKind::Download,
                    reason: "download plan must target an absolute directory",
                }));
            };
            let files = plan.files.iter().map(|f| FileSpec { name: f.name.clone(), url: f.url.clone(), sha256: f.sha256.clone(), size: f.size }).collect();
            FetchRequest { kind: FetchClientKind::Download, url: None, dir: dir.clone(), files, allowed_hosts }
        }
    };
    req.validate().map_err(FetchPlanError::InvalidRequest)?;
    Ok(req)
}

/// Maps a validated [`FetchPlan`] to the approval window's [`ApprovalInfo`] (§5.3) and validates it.
pub fn to_approval_info(plan: &FetchPlan, request_id: impl Into<String>) -> std::result::Result<ApprovalInfo, FetchPlanError> {
    plan.validate()?;
    let purpose = match plan.kind {
        FetchKind::OEmbed => Purpose::Oembed,
        FetchKind::Probe => Purpose::Probe,
        FetchKind::Download => Purpose::Download,
    };
    let target = match &plan.target {
        PlanTarget::MetadataOnly => ApprovalTarget::MetadataOnly,
        PlanTarget::Directory { dir } => {
            let path = if plan.files.len() == 1 { dir.join(&plan.files[0].name).to_string_lossy().into_owned() } else { dir.to_string_lossy().into_owned() };
            ApprovalTarget::File { path }
        }
    };
    let info = ApprovalInfo {
        request_id: request_id.into(),
        provider: plan.provider.clone(),
        provider_name: plan.provider_name.clone(),
        purpose,
        url: plan.url.clone(),
        host: plan.host.clone(),
        leaves_machine: LEAVES.iter().map(|code| (*code).to_string()).collect(),
        max_bytes: plan.max_bytes,
        content_length: plan.content_length,
        licence_note: plan.licence_note.clone(),
        tos_source: plan.tos_source.clone(),
        tos_date: plan.tos_date.clone(),
        target,
    };
    info.validate().map_err(FetchPlanError::InvalidApproval)?;
    Ok(info)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use cfa4_external::{DescriptorProvider, MAX_OEMBED_BYTES, PlannedFile, ProviderDescriptor, validate_descriptor};

    use super::*;
    use crate::external_prefs::Switch;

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

    struct CountingProvider {
        inner: DescriptorProvider,
        calls: AtomicUsize,
    }

    impl CountingProvider {
        fn new(toml: &str) -> Self {
            Self { inner: DescriptorProvider::new(validate_descriptor(toml).expect("valid descriptor")), calls: AtomicUsize::new(0) }
        }
    }

    impl ExternalProvider for CountingProvider {
        fn descriptor(&self) -> &ProviderDescriptor {
            self.inner.descriptor()
        }

        fn plan(&self, req: &PlanRequest) -> std::result::Result<FetchPlan, PlanError> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            self.inner.plan(req)
        }
    }

    fn enabled_prefs(provider_id: &str, download: bool) -> ExternalPrefs {
        let mut prefs = ExternalPrefs { network: Switch { enabled: true }, download: Switch { enabled: download }, providers: Default::default() };
        prefs.providers.insert(provider_id.to_string(), Switch { enabled: true });
        prefs
    }

    #[test]
    fn disabled_switches_prevent_plan_creation() {
        let oembed = CountingProvider::new(OEMBED_TOML);
        let req = PlanRequest {
            kind: FetchKind::OEmbed,
            url: "https://www.pelda.hu/oembed?url=https%3A%2F%2Fwww.pelda.hu%2Fv%2F1".into(),
            target_dir: None,
            files: vec![],
            max_bytes: None,
            content_length: None,
        };

        // Global network switch off
        let default_prefs = ExternalPrefs::default();
        assert_eq!(build_fetch_plan(&default_prefs, &oembed, &req), Err(FetchPlanError::Disabled(Disabled::Network)));
        assert_eq!(oembed.calls.load(Ordering::SeqCst), 0);

        // Network on, provider off
        let net_only = ExternalPrefs { network: Switch { enabled: true }, ..Default::default() };
        assert_eq!(build_fetch_plan(&net_only, &oembed, &req), Err(FetchPlanError::Disabled(Disabled::Provider("oembed:pelda".into()))));
        assert_eq!(oembed.calls.load(Ordering::SeqCst), 0);

        // Download switch off for Download kind
        let dl = CountingProvider::new(DOWNLOAD_TOML);
        let dl_req = PlanRequest {
            kind: FetchKind::Download,
            url: "https://cdn.pelda.hu/clip.mp4".into(),
            target_dir: Some(PathBuf::from("/tmp/cfa4-dl")),
            files: vec![PlannedFile { name: "clip.mp4".into(), url: "https://cdn.pelda.hu/clip.mp4".into(), sha256: "b".repeat(64), size: 2048 }],
            max_bytes: None,
            content_length: Some(2048),
        };
        let no_dl_prefs = enabled_prefs("download:pelda-media", false);
        assert_eq!(build_fetch_plan(&no_dl_prefs, &dl, &dl_req), Err(FetchPlanError::Disabled(Disabled::Download)));
        assert_eq!(dl.calls.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn valid_oembed_plan_maps_to_request_and_approval_info() {
        let provider = CountingProvider::new(OEMBED_TOML);
        let prefs = enabled_prefs("oembed:pelda", false);
        let url = "https://www.pelda.hu/oembed?url=https%3A%2F%2Fwww.pelda.hu%2Fv%2F42";
        let plan = build_fetch_plan(
            &prefs,
            &provider,
            &PlanRequest { kind: FetchKind::OEmbed, url: url.into(), target_dir: None, files: vec![], max_bytes: None, content_length: None },
        )
        .expect("oembed plan");

        let fetch_req = to_fetch_request(&plan, Path::new("/tmp/cfa4-work")).expect("valid fetch request");
        assert_eq!(fetch_req.kind, FetchClientKind::OEmbed);
        assert_eq!(fetch_req.url.as_deref(), Some(url));
        assert_eq!(fetch_req.dir, PathBuf::from("/tmp/cfa4-work"));
        assert!(fetch_req.files.is_empty());
        assert_eq!(fetch_req.allowed_hosts, Some(vec!["www.pelda.hu".to_string()]));

        let approval = to_approval_info(&plan, "req-oembed-1").expect("valid approval info");
        assert_eq!(approval.request_id, "req-oembed-1");
        assert_eq!(approval.provider, "oembed:pelda");
        assert_eq!(approval.provider_name, "Példa videószolgáltató");
        assert_eq!(approval.purpose, Purpose::Oembed);
        assert_eq!(approval.url, url);
        assert_eq!(approval.host, "www.pelda.hu");
        assert_eq!(approval.leaves_machine, vec!["url", "ip", "user_agent"]);
        assert_eq!(approval.max_bytes, MAX_OEMBED_BYTES);
        assert_eq!(approval.licence_note.as_deref(), Some("CC-BY 4.0"));
        assert_eq!(approval.tos_source, "https://www.pelda.hu/aszf");
        assert_eq!(approval.tos_date, "2026-12-01");
        assert_eq!(approval.target, ApprovalTarget::MetadataOnly);
    }

    #[test]
    fn valid_download_and_probe_plans_map_to_request_and_approval_info() {
        let provider = CountingProvider::new(DOWNLOAD_TOML);
        let prefs = enabled_prefs("download:pelda-media", true);

        let probe_plan = build_fetch_plan(
            &prefs,
            &provider,
            &PlanRequest {
                kind: FetchKind::Probe,
                url: "https://cdn.pelda.hu/clip.mp4".into(),
                target_dir: None,
                files: vec![],
                max_bytes: None,
                content_length: None,
            },
        )
        .expect("probe plan");
        let probe_req = to_fetch_request(&probe_plan, Path::new("/tmp/cfa4-work")).expect("valid probe request");
        assert_eq!(probe_req.kind, FetchClientKind::Probe);
        assert_eq!(probe_req.allowed_hosts, Some(vec!["cdn.pelda.hu".to_string()]));
        let probe_approval = to_approval_info(&probe_plan, "req-probe-1").expect("valid probe approval");
        assert_eq!(probe_approval.purpose, Purpose::Probe);
        assert_eq!(probe_approval.target, ApprovalTarget::MetadataOnly);

        let sha = "c".repeat(64);
        let dl_plan = build_fetch_plan(
            &prefs,
            &provider,
            &PlanRequest {
                kind: FetchKind::Download,
                url: "https://cdn.pelda.hu/clip.mp4".into(),
                target_dir: Some(PathBuf::from("/tmp/cfa4-downloads")),
                files: vec![PlannedFile { name: "clip.mp4".into(), url: "https://cdn.pelda.hu/clip.mp4".into(), sha256: sha.clone(), size: 8192 }],
                max_bytes: None,
                content_length: Some(8192),
            },
        )
        .expect("download plan");

        let dl_req = to_fetch_request(&dl_plan, Path::new("/tmp/unused-work")).expect("valid download request");
        assert_eq!(dl_req.kind, FetchClientKind::Download);
        assert_eq!(dl_req.url, None);
        assert_eq!(dl_req.dir, PathBuf::from("/tmp/cfa4-downloads"));
        assert_eq!(dl_req.files.len(), 1);
        assert_eq!(dl_req.files[0].name, "clip.mp4");
        assert_eq!(dl_req.files[0].sha256, sha);
        assert_eq!(dl_req.files[0].size, 8192);
        assert_eq!(dl_req.allowed_hosts, Some(vec!["cdn.pelda.hu".to_string()]));

        let dl_approval = to_approval_info(&dl_plan, "req-dl-1").expect("valid download approval");
        assert_eq!(dl_approval.purpose, Purpose::Download);
        assert_eq!(dl_approval.max_bytes, 8192);
        assert_eq!(dl_approval.content_length, Some(8192));
        assert_eq!(dl_approval.target, ApprovalTarget::File { path: "/tmp/cfa4-downloads/clip.mp4".into() });
    }

    #[test]
    fn invalid_plan_or_missing_allowlist_is_refused_in_mappers() {
        let provider = CountingProvider::new(OEMBED_TOML);
        let prefs = enabled_prefs("oembed:pelda", false);
        let mut plan = build_fetch_plan(
            &prefs,
            &provider,
            &PlanRequest {
                kind: FetchKind::OEmbed,
                url: "https://www.pelda.hu/oembed".into(),
                target_dir: None,
                files: vec![],
                max_bytes: None,
                content_length: None,
            },
        )
        .expect("valid plan");

        // Relative work_dir fails fetch-client Request::validate()
        let err = to_fetch_request(&plan, Path::new("relative/work")).expect_err("relative work_dir must fail");
        assert!(matches!(err, FetchPlanError::InvalidRequest(_)));

        // Empty request_id fails ApprovalInfo::validate()
        let err = to_approval_info(&plan, "").expect_err("empty request_id must fail");
        assert!(matches!(err, FetchPlanError::InvalidApproval(_)));

        // Empty allowed_hosts fails both mappers
        plan.allowed_hosts.clear();
        assert!(matches!(to_fetch_request(&plan, Path::new("/tmp/work")), Err(FetchPlanError::InvalidPlan(PlanError::EmptyAllowedHosts))));
        assert!(matches!(to_approval_info(&plan, "req-1"), Err(FetchPlanError::InvalidPlan(PlanError::EmptyAllowedHosts))));
    }
}
