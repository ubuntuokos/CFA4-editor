//! The TLS layer: TLS 1.3 only, a self-signed certificate of the node that the editor pins by its
//! SHA-256 fingerprint, and no certificate authority involved (D-19).
//!
//! The client accepts any certificate during the handshake but still verifies the handshake signature, so
//! the peer must hold the key of the certificate it shows. Whether that certificate is the right one is
//! decided afterwards by the pairing proof (first connection) or by the pinned fingerprint (later ones).

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{CryptoProvider, ring};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, ServerName, UnixTime};
use rustls::{ClientConfig, DigitallySignedStruct, ServerConfig, SignatureScheme};
use std::path::Path;
use std::sync::Arc;

/// The name the editor asks for; the node's certificate carries it.
pub const NODE_NAME: &str = "cfa4-render-node";

/// A node's certificate and private key.
pub struct Identity {
    pub cert_der: Vec<u8>,
    key_der: Vec<u8>,
}

impl Identity {
    pub fn generate() -> Result<Self, String> {
        let certified = rcgen::generate_simple_self_signed(vec![NODE_NAME.to_string()]).map_err(|e| e.to_string())?;
        Ok(Self { cert_der: certified.cert.der().to_vec(), key_der: certified.signing_key.serialize_der() })
    }

    /// The identity stored in `dir` (`node-cert.der`, `node-key.der`), made on first use. The key file is
    /// readable by the owner only.
    pub fn load_or_create(dir: &Path) -> Result<Self, String> {
        let (cert_path, key_path) = (dir.join("node-cert.der"), dir.join("node-key.der"));
        if let (Ok(cert_der), Ok(key_der)) = (std::fs::read(&cert_path), std::fs::read(&key_path))
            && !cert_der.is_empty()
            && !key_der.is_empty()
        {
            return Ok(Self { cert_der, key_der });
        }
        let fresh = Self::generate()?;
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        write_private(&key_path, &fresh.key_der)?;
        write_private(&cert_path, &fresh.cert_der)?;
        Ok(fresh)
    }
}

/// Write `bytes` to `path`, readable and writable by the owner only, replacing an older file atomically.
pub fn write_private(path: &Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let tmp = path.with_extension("tmp");
    let mut file = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&tmp).map_err(|e| e.to_string())?;
    file.write_all(bytes).map_err(|e| e.to_string())?;
    file.sync_all().map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())
}

fn provider() -> Arc<CryptoProvider> {
    // rustls 0.23.48 deprecates the ring `default_provider` only because ring has no post-quantum key
    // exchange; it is still the only public ring constructor, and the workspace keeps ring (no aws-lc-rs,
    // no C build), as `apps/cfa4-fetch` does. The allow is scoped to this one call.
    #[allow(deprecated)]
    Arc::new(ring::default_provider())
}

pub fn server_config(identity: &Identity) -> Result<Arc<ServerConfig>, String> {
    let key = PrivateKeyDer::from(PrivatePkcs8KeyDer::from(identity.key_der.clone()));
    let config = ServerConfig::builder_with_provider(provider())
        .with_protocol_versions(&[&rustls::version::TLS13])
        .map_err(|e| e.to_string())?
        .with_no_client_auth()
        .with_single_cert(vec![CertificateDer::from(identity.cert_der.clone())], key)
        .map_err(|e| e.to_string())?;
    Ok(Arc::new(config))
}

#[derive(Debug)]
struct AnyCertificate(Arc<CryptoProvider>);

impl ServerCertVerifier for AnyCertificate {
    fn verify_server_cert(
        &self,
        _end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(&self, message: &[u8], cert: &CertificateDer<'_>, dss: &DigitallySignedStruct) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(message, cert, dss, &self.0.signature_verification_algorithms)
    }

    fn verify_tls13_signature(&self, message: &[u8], cert: &CertificateDer<'_>, dss: &DigitallySignedStruct) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(message, cert, dss, &self.0.signature_verification_algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.0.signature_verification_algorithms.supported_schemes()
    }
}

pub fn client_config() -> Result<Arc<ClientConfig>, String> {
    let provider = provider();
    let config = ClientConfig::builder_with_provider(provider.clone())
        .with_protocol_versions(&[&rustls::version::TLS13])
        .map_err(|e| e.to_string())?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(AnyCertificate(provider)))
        .with_no_client_auth();
    Ok(Arc::new(config))
}
