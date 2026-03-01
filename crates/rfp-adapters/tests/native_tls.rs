//! Secure WebSocket clients against a typical self-signed deployment: a private
//! CA, trusted through `SSL_CERT_FILE`, issues the server certificate.
//!
//! The root store is shared by the whole process, so the test reruns itself in
//! a child process whose `SSL_CERT_FILE` starts with only the fixture CA. The
//! child later adds a self-signed certificate to that file, as a user installing
//! it while the application runs would. Regenerate the fixtures with
//! `tests/fixtures/tls/regenerate.sh`.

use std::{
    env, error::Error, fs::OpenOptions, io::Write, path::PathBuf, process::Command, sync::Arc,
    time::Duration,
};

use futures_util::SinkExt;
use rfp_adapters::{
    outputs::{
        tcp_output::TcpOutputConnector,
        websocket_output::{WebSocketOutputConnection, WebSocketOutputError, endpoint_uri},
    },
    sources::ofs::{OfsEvent, OfsSession},
};
use tokio::{net::TcpListener, task::JoinHandle, time::timeout};
use tokio_rustls::{
    TlsAcceptor,
    rustls::{
        ServerConfig,
        crypto::ring,
        pki_types::{CertificateDer, PrivateKeyDer, pem::PemObject},
    },
};
use tokio_tungstenite::{accept_async, tungstenite::Message};

const DEADLINE: Duration = Duration::from_secs(10);
const CHILD: &str = "RFP_NATIVE_TLS_CHILD";
const SERVER: &[u8] = include_bytes!("fixtures/tls/server.pem");
const CN_ONLY: &[u8] = include_bytes!("fixtures/tls/cn-only.pem");
const KEY: &[u8] = include_bytes!("fixtures/tls/server.key");
const SELF_SIGNED: &[u8] = include_bytes!("fixtures/tls/self-signed.pem");
const SELF_SIGNED_KEY: &[u8] = include_bytes!("fixtures/tls/self-signed.key");

type TestResult = Result<(), Box<dyn Error + Send + Sync>>;

fn fixture(name: &str) -> PathBuf {
    [env!("CARGO_MANIFEST_DIR"), "tests", "fixtures", "tls", name]
        .iter()
        .collect()
}

#[test]
fn wss_trusts_private_ca_from_ssl_cert_file() -> TestResult {
    if env::var_os(CHILD).is_some() {
        return tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()?
            .block_on(secure_connections());
    }
    let roots = tempfile::NamedTempFile::new()?;
    std::fs::copy(fixture("ca.pem"), roots.path())?;
    let status = Command::new(env::current_exe()?)
        .args([
            "--exact",
            "wss_trusts_private_ca_from_ssl_cert_file",
            "--test-threads=1",
            "--nocapture",
        ])
        .env(CHILD, "1")
        .env("SSL_CERT_FILE", roots.path())
        .env_remove("SSL_CERT_DIR")
        .status()?;
    assert!(status.success(), "child test failed: {status}");
    Ok(())
}

async fn secure_connections() -> TestResult {
    let ipv6 = TcpListener::bind("[::1]:0").await.is_ok();
    if !ipv6 {
        eprintln!("skipping the IPv6 cases: no [::1] loopback");
    }
    for host in ["localhost", "127.0.0.1", "[::1]"] {
        if host != "[::1]" || ipv6 {
            output_connects(host).await?;
            ofs_connects(host).await?;
        }
    }
    common_name_only_is_rejected().await?;
    self_signed_certificate(ipv6).await
}

/// Accepts one TLS WebSocket client and returns its server task.
async fn serve(
    certificate: &[u8],
    message: Option<&'static str>,
) -> Result<(u16, JoinHandle<TestResult>), Box<dyn Error + Send + Sync>> {
    serve_at("127.0.0.1", certificate, KEY, message).await
}

async fn serve_at(
    host: &str,
    certificate: &[u8],
    key: &[u8],
    message: Option<&'static str>,
) -> Result<(u16, JoinHandle<TestResult>), Box<dyn Error + Send + Sync>> {
    let config = ServerConfig::builder_with_provider(Arc::new(ring::default_provider()))
        .with_safe_default_protocol_versions()?
        .with_no_client_auth()
        .with_single_cert(
            vec![CertificateDer::from_pem_slice(certificate)?],
            PrivateKeyDer::from_pem_slice(key)?,
        )?;
    let acceptor = TlsAcceptor::from(Arc::new(config));
    let address = if host == "localhost" {
        "127.0.0.1"
    } else {
        host
    };
    let listener = TcpListener::bind(format!("{address}:0")).await?;
    let port = listener.local_addr()?.port();
    let task = tokio::spawn(async move {
        let (tcp, _) = listener.accept().await?;
        let tls = acceptor.accept(tcp).await?;
        let mut socket = accept_async(tls).await?;
        if let Some(text) = message {
            socket.send(Message::Text(text.into())).await?;
        }
        Ok(())
    });
    Ok((port, task))
}

fn listen_host(host: &str) -> &str {
    if host == "[::1]" { host } else { "127.0.0.1" }
}

async fn output_connects(host: &str) -> TestResult {
    let (port, server) = serve_at(listen_host(host), SERVER, KEY, None).await?;
    let endpoint = endpoint_uri(&format!("wss://{host}:{port}/"))?;
    WebSocketOutputConnection::connect(endpoint, TcpOutputConnector::default(), Some(DEADLINE))
        .await?;
    timeout(DEADLINE, server).await???;
    Ok(())
}

async fn ofs_connects(host: &str) -> TestResult {
    let (port, server) = serve_at(
        listen_host(host),
        SERVER,
        KEY,
        Some(r#"{"type":"event","name":"play_change","data":{"playing":true}}"#),
    )
    .await?;
    let (session, mut events) = OfsSession::connect(&format!("wss://{host}:{port}")).await?;
    assert_eq!(
        timeout(DEADLINE, events.recv()).await?,
        Some(OfsEvent::Playing(true))
    );
    timeout(DEADLINE, server).await???;
    drop(events);
    session.shutdown().await.ok();
    Ok(())
}

/// Documented deviation: OpenSSL accepted a server identity carried only in
/// the subject common name; rustls requires subjectAltName.
async fn common_name_only_is_rejected() -> TestResult {
    let (port, server) = serve(CN_ONLY, None).await?;
    let endpoint = endpoint_uri(&format!("wss://localhost:{port}/"))?;
    let result =
        WebSocketOutputConnection::connect(endpoint, TcpOutputConnector::default(), Some(DEADLINE))
            .await;
    assert!(
        matches!(result, Err(WebSocketOutputError::Tls(_))),
        "{result:?}"
    );
    assert!(timeout(DEADLINE, server).await??.is_err());
    Ok(())
}

async fn self_signed_connects(host: &str) -> Result<bool, Box<dyn Error + Send + Sync>> {
    let (port, server) = serve_at(listen_host(host), SELF_SIGNED, SELF_SIGNED_KEY, None).await?;
    let endpoint = endpoint_uri(&format!("wss://{host}:{port}/"))?;
    let result =
        WebSocketOutputConnection::connect(endpoint, TcpOutputConnector::default(), Some(DEADLINE))
            .await;
    let served = timeout(DEADLINE, server).await??;
    match result {
        Ok(_) => {
            served?;
            Ok(true)
        }
        Err(WebSocketOutputError::Tls(_)) => {
            assert!(served.is_err());
            Ok(false)
        }
        Err(error) => Err(error.into()),
    }
}

/// A trusted self-signed certificate, marked CA:TRUE as `openssl req -x509`
/// creates it, may serve as its own server certificate, as with OpenSSL. An
/// untrusted one and a trusted one without the requested name are rejected.
async fn self_signed_certificate(ipv6: bool) -> TestResult {
    assert!(!self_signed_connects("localhost").await?);
    // Trust the certificate while the process runs. The next handshake
    // reloads the store, without a restart.
    let path = env::var_os("SSL_CERT_FILE").ok_or("no SSL_CERT_FILE")?;
    OpenOptions::new()
        .append(true)
        .open(path)?
        .write_all(SELF_SIGNED)?;
    assert!(self_signed_connects("localhost").await?);
    // The certificate names localhost and ::1, not 127.0.0.1.
    assert!(!self_signed_connects("127.0.0.1").await?);
    if ipv6 {
        assert!(self_signed_connects("[::1]").await?);
    }
    // The private CA's server certificate still verifies.
    output_connects("localhost").await
}
