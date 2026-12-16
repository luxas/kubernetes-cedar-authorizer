//! The listener over real TLS on a loopback port: a client certificate is required when a CA is
//! configured, the debug endpoint is off by default, bodies, time and connections are bounded, and
//! methods are checked. Certificates are made with `openssl` under the target directory.

mod common;

use kubernetes_cedar_authorizer::{config, server, service};
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, ServerName};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio_rustls::TlsConnector;

fn openssl(dir: &Path, arguments: &[&str]) {
    let out = Command::new("openssl")
        .args(arguments)
        .current_dir(dir)
        .output()
        .expect("openssl is needed for this test");
    assert!(
        out.status.success(),
        "openssl {arguments:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// A CA `<ca>.crt` with a client certificate `<ca>-client.crt` it signed.
fn make_ca_and_client(dir: &Path, ca: &str) {
    openssl(
        dir,
        &[
            "req",
            "-x509",
            "-newkey",
            "rsa:2048",
            "-nodes",
            "-days",
            "2",
            "-subj",
            &format!("/CN={ca}"),
            "-keyout",
            &format!("{ca}.key"),
            "-out",
            &format!("{ca}.crt"),
        ],
    );
    sign(
        dir,
        ca,
        &format!("{ca}-client"),
        "extendedKeyUsage=clientAuth\n",
    );
}

fn sign(dir: &Path, ca: &str, name: &str, extension: &str) {
    std::fs::write(dir.join(format!("{name}.cnf")), extension).unwrap();
    openssl(
        dir,
        &[
            "req",
            "-newkey",
            "rsa:2048",
            "-nodes",
            "-subj",
            &format!("/CN={name}"),
            "-keyout",
            &format!("{name}.key"),
            "-out",
            &format!("{name}.csr"),
        ],
    );
    openssl(
        dir,
        &[
            "x509",
            "-req",
            "-in",
            &format!("{name}.csr"),
            "-CA",
            &format!("{ca}.crt"),
            "-CAkey",
            &format!("{ca}.key"),
            "-CAcreateserial",
            "-days",
            "2",
            "-extfile",
            &format!("{name}.cnf"),
            "-out",
            &format!("{name}.crt"),
        ],
    );
}

/// A fresh directory under the target directory, unique per call.
fn directory(test: &str) -> PathBuf {
    static CALLS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let call = CALLS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("tls-{test}-{}-{call}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Starts the server on a loopback port, with the CA `ca` as client CA (or none), and returns its
/// address and the directory of the certificates. `ca.crt` also signs the server certificate.
async fn start(test: &str, with_client_ca: bool, counters: bool) -> (SocketAddr, PathBuf) {
    start_with_client_cas(test, with_client_ca.then_some(&["ca"][..]), counters).await
}

/// As `start`, with the certificates of several CAs (`ca`, `other`, `third`) as the client CA bundle.
async fn start_with_client_cas(
    test: &str,
    client_cas: Option<&[&str]>,
    counters: bool,
) -> (SocketAddr, PathBuf) {
    let dir = directory(test);
    make_ca_and_client(&dir, "ca");
    make_ca_and_client(&dir, "other");
    make_ca_and_client(&dir, "third");
    sign(&dir, "ca", "server", "subjectAltName=IP:127.0.0.1\n");
    std::fs::write(dir.join("schema.cedarschema"), common::SCHEMA).unwrap();
    std::fs::write(dir.join("policies.cedar"), common::POLICIES).unwrap();
    let bundle: String = client_cas
        .unwrap_or_default()
        .iter()
        .map(|ca| std::fs::read_to_string(dir.join(format!("{ca}.crt"))).unwrap())
        .collect();
    std::fs::write(dir.join("clients.crt"), bundle).unwrap();
    let environment = [
        ("TLS_CERT_PATH", dir.join("server.crt")),
        ("TLS_KEY_PATH", dir.join("server.key")),
        ("CEDAR_SCHEMA_FILE", dir.join("schema.cedarschema")),
        ("CEDAR_POLICY_FILE", dir.join("policies.cedar")),
    ];
    let mut cfg = config::Config::from_lookup(|name| {
        environment
            .iter()
            .find(|(key, _)| *key == name)
            .map(|(_, value)| value.display().to_string())
    })
    .unwrap();
    cfg.client_ca_file = client_cas.map(|_| dir.join("clients.crt"));
    cfg.debug_counters = counters;
    let tls = server::tls_config(&cfg).unwrap();
    let svc = Arc::new(service::Service::new(
        config::load(&cfg).unwrap(),
        cfg.debug_counters,
    ));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(server::serve(listener, tls, svc, std::future::pending()));
    (address, dir)
}

/// A client that trusts `ca.crt` and presents the client certificate of `client_ca`, if any.
fn connector(dir: &Path, client_ca: Option<&str>) -> TlsConnector {
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let mut roots = rustls::RootCertStore::empty();
    for certificate in CertificateDer::pem_file_iter(dir.join("ca.crt")).unwrap() {
        roots.add(certificate.unwrap()).unwrap();
    }
    let builder = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_root_certificates(roots);
    let client = match client_ca {
        Some(ca) => {
            let certificates = CertificateDer::pem_file_iter(dir.join(format!("{ca}-client.crt")))
                .unwrap()
                .map(Result::unwrap)
                .collect();
            let key = PrivateKeyDer::from_pem_file(dir.join(format!("{ca}-client.key"))).unwrap();
            builder.with_client_auth_cert(certificates, key).unwrap()
        }
        None => builder.with_no_client_auth(),
    };
    TlsConnector::from(Arc::new(client))
}

type Tls = tokio_rustls::client::TlsStream<tokio::net::TcpStream>;

async fn connect(address: SocketAddr, connector: &TlsConnector) -> Option<Tls> {
    let stream = tokio::net::TcpStream::connect(address).await.ok()?;
    connector
        .connect(ServerName::IpAddress(address.ip().into()), stream)
        .await
        .ok()
}

/// The status line of an answer, if there is one.
async fn status_line(tls: &mut Tls) -> Option<String> {
    let mut answer = Vec::new();
    let _ = tls.read_to_end(&mut answer).await;
    String::from_utf8_lossy(&answer)
        .lines()
        .next()
        .map(str::to_string)
        .filter(|line| line.starts_with("HTTP/1.1"))
}

/// One request; the status line of the answer, or `None` if the connection failed or closed
/// unanswered.
async fn request(address: SocketAddr, connector: &TlsConnector, head: &str) -> Option<String> {
    let mut tls = connect(address, connector).await?;
    tls.write_all(format!("{head}\r\nHost: x\r\nConnection: close\r\n\r\n").as_bytes())
        .await
        .ok()?;
    status_line(&mut tls).await
}

#[tokio::test]
async fn a_client_certificate_of_the_ca_is_required_when_a_ca_is_configured() {
    let (address, dir) = start("mtls", true, false).await;
    let ok = request(
        address,
        &connector(&dir, Some("ca")),
        "GET /readyz HTTP/1.1",
    )
    .await;
    assert_eq!(ok.as_deref(), Some("HTTP/1.1 200 OK"));
    // no certificate, or one of another CA: no answer, whatever the handshake looks like to the client
    for client in [None, Some("other")] {
        let refused = request(address, &connector(&dir, client), "GET /readyz HTTP/1.1").await;
        assert_eq!(refused, None, "client certificate of {client:?}");
    }
}

#[tokio::test]
async fn the_endpoints_check_method_path_size_and_the_debug_switch() {
    let (address, dir) = start("endpoints", true, false).await;
    let client = connector(&dir, Some("ca"));
    let status = |line: Option<String>| line.unwrap_or_default();
    assert_eq!(
        status(request(address, &client, "GET /authorize HTTP/1.1").await),
        "HTTP/1.1 405 Method Not Allowed"
    );
    assert_eq!(
        status(request(address, &client, "GET /nothing HTTP/1.1").await),
        "HTTP/1.1 404 Not Found"
    );
    // counters are off by default
    assert_eq!(
        status(request(address, &client, "GET /debug/counters HTTP/1.1").await),
        "HTTP/1.1 404 Not Found"
    );
    // a body above the limit is refused from the announced length, before it is read
    let big = format!(
        "POST /authorize HTTP/1.1\r\nContent-Length: {}",
        server::MAXIMUM_BODY_BYTES + 1
    );
    assert_eq!(
        status(request(address, &client, &big).await),
        "HTTP/1.1 413 Payload Too Large"
    );
    // an empty body is no review
    assert_eq!(
        status(
            request(
                address,
                &client,
                "POST /conditionsreview HTTP/1.1\r\nContent-Length: 0"
            )
            .await
        ),
        "HTTP/1.1 400 Bad Request"
    );
}

#[tokio::test]
async fn counters_answer_when_switched_on_and_without_a_ca_no_client_certificate_is_needed() {
    let (address, dir) = start("counters", false, true).await;
    let line = request(
        address,
        &connector(&dir, None),
        "GET /debug/counters HTTP/1.1",
    )
    .await;
    assert_eq!(line.as_deref(), Some("HTTP/1.1 200 OK"));
}

#[test]
fn the_limits_are_the_documented_ones() {
    assert_eq!(server::MAXIMUM_BODY_BYTES, 8 * 1024 * 1024);
    assert_eq!(server::MAXIMUM_BUFFERED_BYTES, 32 * 1024 * 1024);
    assert_eq!(server::MAXIMUM_CONNECTIONS, 256);
    assert_eq!(server::HANDSHAKE_TIMEOUT, Duration::from_secs(10));
    assert_eq!(server::HEADER_TIMEOUT, Duration::from_secs(10));
    assert_eq!(server::BODY_TIMEOUT, Duration::from_secs(30));
}

/// A chunked body (no announced length) is cut at the limit and answered 413.
#[tokio::test]
async fn a_body_above_the_limit_without_a_length_is_refused() {
    let (address, dir) = start("chunked", true, false).await;
    let tls = connect(address, &connector(&dir, Some("ca")))
        .await
        .unwrap();
    let (mut reader, mut writer) = tokio::io::split(tls);
    // Read while writing: the server answers and closes once the limit is passed.
    let writing = tokio::spawn(async move {
        let head = "POST /authorize HTTP/1.1\r\nHost: x\r\nTransfer-Encoding: chunked\r\n\r\n";
        writer.write_all(head.as_bytes()).await?;
        let chunk = vec![b' '; 1024 * 1024];
        for _ in 0..=server::MAXIMUM_BODY_BYTES / chunk.len() {
            writer
                .write_all(format!("{:x}\r\n", chunk.len()).as_bytes())
                .await?;
            writer.write_all(&chunk).await?;
            writer.write_all(b"\r\n").await?;
        }
        writer.write_all(b"0\r\n\r\n").await
    });
    let mut answer = Vec::new();
    let _ = reader.read_to_end(&mut answer).await;
    let _ = writing.await;
    let line = String::from_utf8_lossy(&answer)
        .lines()
        .next()
        .map(str::to_string);
    assert_eq!(line.as_deref(), Some("HTTP/1.1 413 Payload Too Large"));
}

/// A body that does not arrive within 30 s is answered 408.
#[tokio::test]
async fn a_body_that_does_not_arrive_is_answered_408() {
    let (address, dir) = start("slow-body", true, false).await;
    let mut tls = connect(address, &connector(&dir, Some("ca")))
        .await
        .unwrap();
    tls.write_all(b"POST /authorize HTTP/1.1\r\nHost: x\r\nContent-Length: 100\r\n\r\n{")
        .await
        .unwrap();
    let start = Instant::now();
    let line = tokio::time::timeout(Duration::from_secs(45), status_line(&mut tls))
        .await
        .expect("an answer within 45 s");
    assert_eq!(line.as_deref(), Some("HTTP/1.1 408 Request Timeout"));
    let elapsed = start.elapsed();
    assert!(
        elapsed >= Duration::from_secs(28) && elapsed <= Duration::from_secs(40),
        "answered after {elapsed:?}"
    );
}

/// With 256 connections open, the next one is closed at once; the open ones are kept.
#[tokio::test]
async fn connections_beyond_the_limit_are_closed() {
    let (address, dir) = start("connections", true, false).await;
    let mut open = Vec::new();
    for _ in 0..server::MAXIMUM_CONNECTIONS {
        open.push(tokio::net::TcpStream::connect(address).await.unwrap());
    }
    // let the server accept all of them
    tokio::time::sleep(Duration::from_millis(500)).await;
    let mut extra = tokio::net::TcpStream::connect(address).await.unwrap();
    let mut buffer = [0u8; 1];
    let read = tokio::time::timeout(Duration::from_secs(3), extra.read(&mut buffer)).await;
    assert!(
        matches!(read, Ok(Ok(0)) | Ok(Err(_))),
        "connection {} was not closed: {read:?}",
        server::MAXIMUM_CONNECTIONS + 1
    );
    // the open ones still wait for their handshake
    let mut first = open.remove(0);
    let waiting = tokio::time::timeout(Duration::from_millis(500), first.read(&mut buffer)).await;
    assert!(
        waiting.is_err(),
        "the first connection was closed: {waiting:?}"
    );
    // once they are gone, a new client is served
    drop(first);
    drop(open);
    tokio::time::sleep(Duration::from_millis(500)).await;
    let line = request(
        address,
        &connector(&dir, Some("ca")),
        "GET /readyz HTTP/1.1",
    )
    .await;
    assert_eq!(line.as_deref(), Some("HTTP/1.1 200 OK"));
}

/// An idle client is dropped after the 10 s timeouts: one that never starts the TLS handshake, and
/// one that completes it and sends no request (hyper's own default header timeout would be 30 s).
#[tokio::test]
async fn idle_connections_are_closed_after_the_timeouts() {
    let (address, dir) = start("idle", true, false).await;
    let client = connector(&dir, Some("ca"));
    let no_handshake = async {
        let mut stream = tokio::net::TcpStream::connect(address).await.unwrap();
        let start = Instant::now();
        let mut buffer = [0u8; 16];
        let _ = tokio::time::timeout(Duration::from_secs(25), stream.read(&mut buffer)).await;
        start.elapsed()
    };
    let no_request = async {
        let mut tls = connect(address, &client).await.unwrap();
        let start = Instant::now();
        let mut buffer = [0u8; 16];
        let _ = tokio::time::timeout(Duration::from_secs(25), tls.read(&mut buffer)).await;
        start.elapsed()
    };
    let (handshake, request) = tokio::join!(no_handshake, no_request);
    for (what, elapsed) in [("no handshake", handshake), ("no request", request)] {
        assert!(
            elapsed >= Duration::from_secs(8) && elapsed <= Duration::from_secs(15),
            "{what}: closed after {elapsed:?}"
        );
    }
}

/// A bundle of client CAs: a client of the second CA is served, one of a third CA is not.
#[tokio::test]
async fn every_ca_of_the_client_bundle_is_trusted() {
    let (address, dir) = start_with_client_cas("bundle", Some(&["ca", "other"]), false).await;
    for client in ["ca", "other"] {
        let line = request(
            address,
            &connector(&dir, Some(client)),
            "GET /readyz HTTP/1.1",
        )
        .await;
        assert_eq!(
            line.as_deref(),
            Some("HTTP/1.1 200 OK"),
            "client of {client}"
        );
    }
    let refused = request(
        address,
        &connector(&dir, Some("third")),
        "GET /readyz HTTP/1.1",
    )
    .await;
    assert_eq!(refused, None);
}

/// An announced length of exactly the limit is read and answered like any other body, not 413.
#[tokio::test]
async fn a_body_of_exactly_the_limit_is_read() {
    let (address, dir) = start("exact", true, false).await;
    let mut tls = connect(address, &connector(&dir, Some("ca")))
        .await
        .unwrap();
    let head = format!(
        "POST /authorize HTTP/1.1\r\nHost: x\r\nContent-Length: {}\r\n\r\n",
        server::MAXIMUM_BODY_BYTES
    );
    tls.write_all(head.as_bytes()).await.unwrap();
    tls.write_all(&vec![b' '; server::MAXIMUM_BODY_BYTES])
        .await
        .unwrap();
    let line = tokio::time::timeout(Duration::from_secs(20), async {
        let mut buffer = [0u8; 64];
        let n = tls.read(&mut buffer).await.unwrap();
        String::from_utf8_lossy(&buffer[..n])
            .lines()
            .next()
            .map(str::to_string)
    })
    .await
    .unwrap();
    // white space is no review
    assert_eq!(line.as_deref(), Some("HTTP/1.1 400 Bad Request"));
}

/// Bodies in flight are bounded in total: while announced bodies hold the whole budget, a request
/// is answered 503 at once, and it is served again when they are gone.
#[tokio::test]
async fn the_bodies_in_flight_are_bounded_in_total() {
    let (address, dir) = start("budget", true, false).await;
    let client = connector(&dir, Some("ca"));
    let mut stalled = Vec::new();
    for _ in 0..server::MAXIMUM_BUFFERED_BYTES / server::MAXIMUM_BODY_BYTES {
        let mut tls = connect(address, &client).await.unwrap();
        let head = format!(
            "POST /authorize HTTP/1.1\r\nHost: x\r\nContent-Length: {}\r\n\r\n{{",
            server::MAXIMUM_BODY_BYTES
        );
        tls.write_all(head.as_bytes()).await.unwrap();
        stalled.push(tls);
    }
    // let the server take the reservations
    tokio::time::sleep(Duration::from_millis(500)).await;
    let small = "POST /authorize HTTP/1.1\r\nContent-Length: 2";
    let refused = request(address, &client, small).await;
    assert_eq!(refused.as_deref(), Some("HTTP/1.1 503 Service Unavailable"));
    // a chunked body announces no length and reserves the whole limit
    let chunked = request(
        address,
        &client,
        "POST /authorize HTTP/1.1\r\nTransfer-Encoding: chunked",
    )
    .await;
    assert_eq!(chunked.as_deref(), Some("HTTP/1.1 503 Service Unavailable"));
    drop(stalled);
    tokio::time::sleep(Duration::from_millis(500)).await;
    // the reservations are back: the request is read (and is no review)
    let mut tls = connect(address, &client).await.unwrap();
    tls.write_all(format!("{small}\r\nHost: x\r\nConnection: close\r\n\r\n{{}}").as_bytes())
        .await
        .unwrap();
    assert_eq!(
        status_line(&mut tls).await.as_deref(),
        Some("HTTP/1.1 400 Bad Request")
    );
}

/// With 256 connections that completed the TLS handshake and sent part of a request, the next one is
/// closed at once.
#[tokio::test]
async fn connections_past_the_handshake_count_against_the_limit() {
    let (address, dir) = start("handshaken", true, false).await;
    let client = connector(&dir, Some("ca"));
    let mut open = Vec::new();
    for _ in 0..server::MAXIMUM_CONNECTIONS {
        let mut tls = connect(address, &client).await.unwrap();
        tls.write_all(b"POST /authorize HTTP/1.1\r\nHost: x\r\n")
            .await
            .unwrap();
        open.push(tls);
    }
    tokio::time::sleep(Duration::from_millis(500)).await;
    let extra = tokio::net::TcpStream::connect(address).await.unwrap();
    let mut extra = extra;
    let mut buffer = [0u8; 1];
    let read = tokio::time::timeout(Duration::from_secs(3), extra.read(&mut buffer)).await;
    assert!(
        matches!(read, Ok(Ok(0)) | Ok(Err(_))),
        "connection {} was not closed: {read:?}",
        server::MAXIMUM_CONNECTIONS + 1
    );
}
