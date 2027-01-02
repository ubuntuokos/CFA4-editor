//! The one HTTPS call the program makes: a form POST, with no redirect, a size limit and every
//! resolved address checked (the same rules as the downloader's restricted requests).

use std::io::Read;
use std::time::Duration;

use cfa4_account_client::ErrorCode;

/// The longest answer read from a provider.
pub const MAX_BODY: u64 = 64 * 1024;

/// One answer.
pub struct Reply {
    pub status: u16,
    pub body: Vec<u8>,
}

/// A form POST; a failure to connect or read is [`ErrorCode::ProviderError`]. The text of the
/// failure is never passed on (it can hold the address, and an address can hold a secret).
pub trait Http {
    fn post_form(&self, url: &str, form: &[(&str, &str)]) -> Result<Reply, ErrorCode>;
}

#[derive(Debug, Default)]
struct PublicOnly {
    inner: ureq::unversioned::resolver::DefaultResolver,
}

impl ureq::unversioned::resolver::Resolver for PublicOnly {
    fn resolve(
        &self,
        uri: &ureq::http::Uri,
        config: &ureq::config::Config,
        timeout: ureq::unversioned::transport::NextTimeout,
    ) -> Result<ureq::unversioned::resolver::ResolvedSocketAddrs, ureq::Error> {
        let addrs = self.inner.resolve(uri, config, timeout)?;
        for a in addrs.iter() {
            if let Err(e) = cfa4_fetch_client::policy::check_address(a.ip()) {
                return Err(ureq::Error::Io(std::io::Error::new(std::io::ErrorKind::PermissionDenied, e.to_string())));
            }
        }
        Ok(addrs)
    }
}

/// The production client.
pub struct UreqHttp {
    agent: ureq::Agent,
}

impl UreqHttp {
    pub fn new(timeout: Duration) -> Self {
        // the ring provider is the one ureq's rustls backend is given (see cfa4-fetch)
        #[allow(deprecated)]
        let provider = std::sync::Arc::new(rustls::crypto::ring::default_provider());
        let config = ureq::Agent::config_builder()
            .tls_config(
                ureq::tls::TlsConfig::builder()
                    .provider(ureq::tls::TlsProvider::Rustls)
                    .root_certs(ureq::tls::RootCerts::PlatformVerifier)
                    .unversioned_rustls_crypto_provider(provider)
                    .build(),
            )
            .https_only(true)
            .user_agent(cfa4_fetch_client::USER_AGENT)
            .timeout_global(Some(timeout))
            .max_redirects(0)
            .http_status_as_error(false)
            .proxy(None)
            .build();
        Self { agent: ureq::Agent::with_parts(config, ureq::unversioned::transport::DefaultConnector::new(), PublicOnly::default()) }
    }
}

impl Http for UreqHttp {
    fn post_form(&self, url: &str, form: &[(&str, &str)]) -> Result<Reply, ErrorCode> {
        let resp = self.agent.post(url).send_form(form.iter().copied()).map_err(|_| ErrorCode::ProviderError)?;
        let status = resp.status().as_u16();
        let mut body = Vec::new();
        resp.into_body().as_reader().take(MAX_BODY + 1).read_to_end(&mut body).map_err(|_| ErrorCode::ProviderError)?;
        if body.len() as u64 > MAX_BODY {
            return Err(ErrorCode::InvalidResponse);
        }
        Ok(Reply { status, body })
    }
}
