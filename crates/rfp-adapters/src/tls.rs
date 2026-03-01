//! Shared rustls client configuration for HTTPS and secure WebSocket clients.
//!
//! Root certificates come from the platform store through `rustls-native-certs`,
//! which also honors `SSL_CERT_FILE` and `SSL_CERT_DIR`. Loading and parsing the
//! store is comparatively expensive, so the first successful configuration is
//! shared by every later client. A failed load is not cached: a later client
//! retries, for example after the user installs missing certificates.
//!
//! Every configuration, including clones held by long-lived HTTP clients,
//! shares one verifier. When a server certificate has no trusted issuer, the
//! verifier reloads the store and verifies once more, so a CA installed while
//! the application runs is trusted without a restart.
//!
//! The verifier also accepts a trusted self-signed CA certificate presented
//! directly as the server certificate, as OpenSSL did: the default
//! `openssl req -x509` output is such a certificate. Webpki rejects it as a CA
//! used as an end entity. The exception applies only to that error and only
//! when the presented certificate is byte-identical to a loaded trust anchor.
//! Its validity period has then already been checked, the server name is
//! checked again, and handshake signatures are verified as for any other
//! certificate.

use std::{
    fmt, io,
    sync::{Arc, OnceLock, PoisonError, RwLock},
};

use rustls::{
    CertificateError, ClientConfig, DigitallySignedStruct, Error, OtherError, RootCertStore,
    SignatureScheme,
    client::{
        WebPkiServerVerifier,
        danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier},
        verify_server_name,
    },
    crypto::{CryptoProvider, ring},
    pki_types::{CertificateDer, ServerName, UnixTime},
    server::ParsedCertificate,
};

static CLIENT_CONFIG: OnceLock<Arc<ClientConfig>> = OnceLock::new();

/// The shared client configuration without ALPN protocols.
///
/// Callers that need ALPN or other changes must clone the configuration
/// (`ClientConfig::clone` shares the root store and verifier) instead of
/// building their own trust anchors.
pub(crate) fn client_config() -> io::Result<Arc<ClientConfig>> {
    if let Some(config) = CLIENT_CONFIG.get() {
        return Ok(config.clone());
    }
    let config = Arc::new(load_client_config()?);
    Ok(CLIENT_CONFIG.get_or_init(|| config).clone())
}

/// HTTPS (or plain HTTP) connector for hyper clients, sharing the root store.
pub(crate) fn https_connector()
-> io::Result<hyper_rustls::HttpsConnector<hyper_util::client::legacy::connect::HttpConnector>> {
    Ok(hyper_rustls::HttpsConnectorBuilder::new()
        .with_tls_config(ClientConfig::clone(&*client_config()?))
        .https_or_http()
        .enable_http1()
        .build())
}

fn load_client_config() -> io::Result<ClientConfig> {
    let provider = Arc::new(ring::default_provider());
    let verifier = Arc::new(Verifier::load(provider.clone(), load_native_roots)?);
    ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(io::Error::other)
        .map(|builder| {
            builder
                .dangerous()
                .with_custom_certificate_verifier(verifier)
                .with_no_client_auth()
        })
}

fn load_native_roots() -> io::Result<Vec<CertificateDer<'static>>> {
    let native = rustls_native_certs::load_native_certs();
    if native.certs.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!(
                "no native root CA certificates found (errors: {:?})",
                native.errors
            ),
        ));
    }
    Ok(native.certs)
}

type LoadRoots = fn() -> io::Result<Vec<CertificateDer<'static>>>;

/// Webpki verification over a reloadable root store.
struct Verifier {
    provider: Arc<CryptoProvider>,
    load: LoadRoots,
    roots: RwLock<Arc<Roots>>,
}

impl fmt::Debug for Verifier {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("Verifier").finish_non_exhaustive()
    }
}

/// One loaded root store and the certificates its anchors came from.
#[derive(Debug)]
struct Roots {
    verifier: Arc<WebPkiServerVerifier>,
    certificates: Vec<CertificateDer<'static>>,
}

impl Verifier {
    fn load(provider: Arc<CryptoProvider>, load: LoadRoots) -> io::Result<Self> {
        let roots = Roots::load(&provider, load)?;
        Ok(Self {
            provider,
            load,
            roots: RwLock::new(Arc::new(roots)),
        })
    }

    fn current(&self) -> Arc<Roots> {
        self.roots
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl Roots {
    fn load(provider: &Arc<CryptoProvider>, load: LoadRoots) -> io::Result<Self> {
        let mut store = RootCertStore::empty();
        let mut certificates = Vec::new();
        let mut invalid = 0;
        for certificate in load()? {
            match store.add(certificate.clone()) {
                Ok(()) => certificates.push(certificate),
                Err(_) => invalid += 1,
            }
        }
        if certificates.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!("no valid native root CA certificates found ({invalid} invalid)"),
            ));
        }
        let verifier =
            WebPkiServerVerifier::builder_with_provider(Arc::new(store), provider.clone())
                .build()
                .map_err(io::Error::other)?;
        Ok(Self {
            verifier,
            certificates,
        })
    }

    fn verify(
        &self,
        end_entity: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        server_name: &ServerName<'_>,
        ocsp_response: &[u8],
        now: UnixTime,
    ) -> Result<ServerCertVerified, Error> {
        match self.verifier.verify_server_cert(
            end_entity,
            intermediates,
            server_name,
            ocsp_response,
            now,
        ) {
            Err(Error::InvalidCertificate(CertificateError::Other(other)))
                if is_ca_used_as_end_entity(&other)
                    && self
                        .certificates
                        .iter()
                        .any(|anchor| anchor.as_ref() == end_entity.as_ref()) =>
            {
                // Webpki checks the validity period before the basic
                // constraints, so this error implies a current certificate.
                verify_server_name(&ParsedCertificate::try_from(end_entity)?, server_name)?;
                Ok(ServerCertVerified::assertion())
            }
            result => result,
        }
    }
}

fn is_ca_used_as_end_entity(error: &OtherError) -> bool {
    matches!(
        error.0.downcast_ref::<webpki::Error>(),
        Some(webpki::Error::CaUsedAsEndEntity)
    )
}

/// Failures that a newly installed trust anchor could resolve.
fn untrusted(error: &Error) -> bool {
    match error {
        Error::InvalidCertificate(CertificateError::UnknownIssuer) => true,
        Error::InvalidCertificate(CertificateError::Other(other)) => {
            is_ca_used_as_end_entity(other)
        }
        _ => false,
    }
}

impl ServerCertVerifier for Verifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        server_name: &ServerName<'_>,
        ocsp_response: &[u8],
        now: UnixTime,
    ) -> Result<ServerCertVerified, Error> {
        let error =
            match self
                .current()
                .verify(end_entity, intermediates, server_name, ocsp_response, now)
            {
                Err(error) if untrusted(&error) => error,
                result => return result,
            };
        // The certificate may be signed by, or be, a CA installed since the store
        // was loaded. A store that no longer loads keeps the earlier anchors.
        let Ok(roots) = Roots::load(&self.provider, self.load) else {
            return Err(error);
        };
        let roots = Arc::new(roots);
        *self.roots.write().unwrap_or_else(PoisonError::into_inner) = roots.clone();
        roots.verify(end_entity, intermediates, server_name, ocsp_response, now)
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        self.current()
            .verifier
            .verify_tls12_signature(message, cert, dss)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        self.current()
            .verifier
            .verify_tls13_signature(message, cert, dss)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.current().verifier.supported_verify_schemes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn configuration_is_shared_and_has_no_alpn() -> io::Result<()> {
        let first = client_config()?;
        let second = client_config()?;
        assert!(Arc::ptr_eq(&first, &second));
        assert!(first.alpn_protocols.is_empty());
        https_connector()?;
        Ok(())
    }
}
