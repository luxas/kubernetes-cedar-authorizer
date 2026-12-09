//! The listener over real TLS on a loopback port: a client certificate is required when a CA is
//! configured, the debug endpoint is off by default, bodies are bounded, methods are checked.
//! Certificates are made with `openssl` (as the e2e harness does) under a temporary directory.

mod common;

use kca_webhook::{config, server, service};
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, ServerName};
use std::path::Path;
use std::process::Command;
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio_rustls::TlsConnector;

fn openssl(dir: &Path, arguments: &[&str]) {
    let status = Command::new("openssl").args(arguments).current_dir(dir).output().expect("openssl is needed for this test");
    assert!(status.status.success(), "openssl {arguments:?}: {}", String::from_utf8_lossy(&status.stderr));
}

/// A CA, a server certificate for 127.0.0.1 and a client certificate, all in `dir`.
fn make_certificates(dir: &Path) {
    openssl(dir, &["req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "2", "-subj", "/CN=test-ca", "-keyout", "ca.key", "-out", "ca.crt"]);
    common::write(dir, "server.cnf", "subjectAltName=IP:127.0.0.1\n");
    common::write(dir, "client.cnf", "extendedKeyUsage=clientAuth\n");
    for (name, extension) in [("server", "server.cnf"), ("client", "client.cnf")] {
        openssl(dir, &["req", "-newkey", "rsa:2048", "-nodes", "-subj", &format!("/CN={name}"), "-keyout", &format!("{name}.key"), "-out", &format!("{name}.csr")]);
        openssl(dir, &["x509", "-req", "-in", &format!("{name}.csr"), "-CA", "ca.crt", "-CAkey", "ca.key", "-CAcreateserial", "-days", "2", "-extfile", extension, "-out", &format!("{name}.crt")]);
    }
}

/// Start the server with the client CA (or without) and return its address.
async fn start(test: &str, with_client_ca: bool, counters: bool) -> (std::net::SocketAddr, std::path::PathBuf) {
    let dir = common::directory(test);
    make_certificates(&dir);
    let mut cfg = common::config_in(&dir, common::POLICIES);
    cfg.tls_cert_path = dir.join("server.crt");
    cfg.tls_key_path = dir.join("server.key");
    cfg.client_ca_file = with_client_ca.then(|| dir.join("ca.crt"));
    cfg.debug_counters = counters;
    let tls = server::tls_config(&cfg).unwrap();
    let svc = Arc::new(service::Service::new(config::load(&cfg).unwrap(), cfg.debug_counters));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(server::serve(listener, tls, svc, std::future::pending()));
    (address, dir)
}

fn connector(dir: &Path, with_client_certificate: bool) -> TlsConnector {
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let mut roots = rustls::RootCertStore::empty();
    for certificate in CertificateDer::pem_file_iter(dir.join("ca.crt")).unwrap() {
        roots.add(certificate.unwrap()).unwrap();
    }
    let builder = rustls::ClientConfig::builder_with_provider(provider).with_safe_default_protocol_versions().unwrap().with_root_certificates(roots);
    let client = if with_client_certificate {
        let certificates = CertificateDer::pem_file_iter(dir.join("client.crt")).unwrap().map(Result::unwrap).collect();
        builder.with_client_auth_cert(certificates, PrivateKeyDer::from_pem_file(dir.join("client.key")).unwrap()).unwrap()
    } else {
        builder.with_no_client_auth()
    };
    TlsConnector::from(Arc::new(client))
}

/// One request; the status line of the answer, or `None` if the connection failed or closed unanswered.
async fn request(address: std::net::SocketAddr, connector: &TlsConnector, head: &str) -> Option<String> {
    let stream = tokio::net::TcpStream::connect(address).await.ok()?;
    let mut tls = connector.connect(ServerName::IpAddress(address.ip().into()), stream).await.ok()?;
    tls.write_all(format!("{head}\r\nHost: x\r\nConnection: close\r\n\r\n").as_bytes()).await.ok()?;
    let mut answer = Vec::new();
    let _ = tls.read_to_end(&mut answer).await;
    String::from_utf8_lossy(&answer).lines().next().map(str::to_string).filter(|line| line.starts_with("HTTP/1.1"))
}

#[tokio::test]
async fn a_client_certificate_is_required_when_a_ca_is_configured() {
    let (address, dir) = start("tls-mtls", true, false).await;
    assert_eq!(request(address, &connector(&dir, true), "GET /readyz HTTP/1.1").await.as_deref(), Some("HTTP/1.1 200 OK"));
    // no certificate: no answer, whatever the handshake looks like to the client
    assert_eq!(request(address, &connector(&dir, false), "GET /readyz HTTP/1.1").await, None);
}

#[tokio::test]
async fn the_endpoints_check_method_path_size_and_the_debug_switch() {
    let (address, dir) = start("tls-endpoints", true, false).await;
    let client = connector(&dir, true);
    let status = |line: Option<String>| line.unwrap_or_default();
    assert_eq!(status(request(address, &client, "GET /authorize HTTP/1.1").await), "HTTP/1.1 405 Method Not Allowed");
    assert_eq!(status(request(address, &client, "GET /nothing HTTP/1.1").await), "HTTP/1.1 404 Not Found");
    // counters are off by default
    assert_eq!(status(request(address, &client, "GET /debug/counters HTTP/1.1").await), "HTTP/1.1 404 Not Found");
    // a body above the limit (8 MiB) is refused from the announced length, before it is read
    assert_eq!(server::MAXIMUM_BODY_BYTES, 8 * 1024 * 1024);
    let big = format!("POST /authorize HTTP/1.1\r\nContent-Length: {}", 8 * 1024 * 1024 + 1);
    assert_eq!(status(request(address, &client, &big).await), "HTTP/1.1 413 Payload Too Large");
    // an empty body is no review
    assert_eq!(status(request(address, &client, "POST /conditionsreview HTTP/1.1\r\nContent-Length: 0").await), "HTTP/1.1 400 Bad Request");
}

#[tokio::test]
async fn counters_answer_when_switched_on_and_without_a_ca_no_client_certificate_is_needed() {
    let (address, dir) = start("tls-counters", false, true).await;
    let line = request(address, &connector(&dir, false), "GET /debug/counters HTTP/1.1").await;
    assert_eq!(line.as_deref(), Some("HTTP/1.1 200 OK"));
}

#[test]
fn the_limits_are_the_documented_ones() {
    use std::time::Duration;
    assert_eq!(server::MAXIMUM_BODY_BYTES, 8 * 1024 * 1024);
    assert_eq!(server::MAXIMUM_CONNECTIONS, 256);
    assert_eq!(server::HANDSHAKE_TIMEOUT, Duration::from_secs(10));
    assert_eq!(server::HEADER_TIMEOUT, Duration::from_secs(10));
    assert_eq!(server::BODY_TIMEOUT, Duration::from_secs(30));
}

/// An idle client is dropped after the 10 s timeouts: one that never starts the TLS handshake, and
/// one that completes it and sends no request (hyper's own default header timeout would be 30 s).
#[tokio::test]
async fn idle_connections_are_closed_after_the_timeouts() {
    use std::time::{Duration, Instant};
    let (address, dir) = start("tls-idle", true, false).await;
    let client = connector(&dir, true);
    let no_handshake = async {
        let mut stream = tokio::net::TcpStream::connect(address).await.unwrap();
        let start = Instant::now();
        let mut buffer = [0u8; 16];
        let _ = tokio::time::timeout(Duration::from_secs(25), stream.read(&mut buffer)).await;
        start.elapsed()
    };
    let no_request = async {
        let stream = tokio::net::TcpStream::connect(address).await.unwrap();
        let mut tls = client.connect(ServerName::IpAddress(address.ip().into()), stream).await.unwrap();
        let start = Instant::now();
        let mut buffer = [0u8; 16];
        let _ = tokio::time::timeout(Duration::from_secs(25), tls.read(&mut buffer)).await;
        start.elapsed()
    };
    let (handshake, request) = tokio::join!(no_handshake, no_request);
    for (what, elapsed) in [("no handshake", handshake), ("no request", request)] {
        assert!(elapsed >= Duration::from_secs(8) && elapsed <= Duration::from_secs(15), "{what}: closed after {elapsed:?}");
    }
}
