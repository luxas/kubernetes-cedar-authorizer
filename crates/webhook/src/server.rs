//! The listener: TLS always, an optional required client certificate, bounded bodies, bounded
//! connections, HTTP/1.1.
//!
//! The default address is loopback (`config.rs`), and a non-loopback address needs a client CA or an
//! explicit opt-in. With `CEDAR_CLIENT_CA_FILE`, a client without a certificate of that CA does not
//! get past the handshake. The endpoints carry no other authentication: the caller is the API server,
//! identified by that certificate.

use crate::config::Config;
use crate::service::{Reply, Service};
use http_body_util::{BodyExt, Full, Limited};
use hyper::body::{Bytes, Incoming};
use hyper::{Method, Request, Response};
use hyper_util::rt::{TokioIo, TokioTimer};
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use rustls::server::WebPkiClientVerifier;
use rustls::{RootCertStore, ServerConfig};
use std::convert::Infallible;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use tokio::net::TcpListener;
use tokio::sync::Semaphore;
use tokio_rustls::TlsAcceptor;

/// The greatest request body: an `AuthorizationConditionsReview` carries two objects, and the API
/// server accepts objects up to about 3 MiB.
pub const MAXIMUM_BODY_BYTES: usize = 8 * 1024 * 1024;
/// The most request-body bytes buffered at once, over all connections. A request reserves the length it
/// announces (the cap, if it announces none) before its body is read and gives it back after the reply;
/// a request that finds too little left is answered 503 at once. Reading a body in several chunks
/// copies it once, so the bodies take at most twice this much memory (64 MiB), well inside the 256 Mi of
/// the static pod (`localdev/webhook-static-pod.yaml`) with the process itself and the evaluations.
pub const MAXIMUM_BUFFERED_BYTES: usize = 32 * 1024 * 1024;
/// Connections beyond this many are closed at once.
pub const MAXIMUM_CONNECTIONS: usize = 256;
pub const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);
pub const HEADER_TIMEOUT: Duration = Duration::from_secs(10);
pub const BODY_TIMEOUT: Duration = Duration::from_secs(30);

fn load_certificates(path: &Path) -> Result<Vec<CertificateDer<'static>>, String> {
    let certificates: Vec<_> = CertificateDer::pem_file_iter(path)
        .map_err(|error| format!("{}: {error}", path.display()))?
        .collect::<Result<_, _>>()
        .map_err(|error| format!("{}: {error}", path.display()))?;
    if certificates.is_empty() {
        return Err(format!("{}: no certificate", path.display()));
    }
    Ok(certificates)
}

/// The TLS configuration. An error names the file that is missing, unreadable or wrong.
pub fn tls_config(config: &Config) -> Result<ServerConfig, String> {
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let certificates = load_certificates(&config.tls_cert_path)
        .map_err(|error| format!("TLS_CERT_PATH {error}"))?;
    let key = PrivateKeyDer::from_pem_file(&config.tls_key_path)
        .map_err(|error| format!("TLS_KEY_PATH {}: {error}", config.tls_key_path.display()))?;
    let builder = ServerConfig::builder_with_provider(provider.clone())
        .with_protocol_versions(&[&rustls::version::TLS13, &rustls::version::TLS12])
        .map_err(|error| error.to_string())?;
    let builder = match &config.client_ca_file {
        Some(path) => {
            let mut roots = RootCertStore::empty();
            for certificate in
                load_certificates(path).map_err(|error| format!("CEDAR_CLIENT_CA_FILE {error}"))?
            {
                roots
                    .add(certificate)
                    .map_err(|error| format!("CEDAR_CLIENT_CA_FILE {}: {error}", path.display()))?;
            }
            let verifier = WebPkiClientVerifier::builder_with_provider(Arc::new(roots), provider)
                .build()
                .map_err(|error| format!("CEDAR_CLIENT_CA_FILE {}: {error}", path.display()))?;
            builder.with_client_cert_verifier(verifier)
        }
        None => builder.with_no_client_auth(),
    };
    let mut server_config = builder
        .with_single_cert(certificates, key)
        .map_err(|error| format!("TLS_CERT_PATH and TLS_KEY_PATH: {error}"))?;
    server_config.alpn_protocols = vec![b"http/1.1".to_vec()];
    Ok(server_config)
}

fn respond(reply: Reply) -> Response<Full<Bytes>> {
    let mut response = Response::new(Full::new(Bytes::from(reply.body)));
    *response.status_mut() = hyper::StatusCode::from_u16(reply.status)
        .unwrap_or(hyper::StatusCode::INTERNAL_SERVER_ERROR);
    response.headers_mut().insert(
        hyper::header::CONTENT_TYPE,
        hyper::header::HeaderValue::from_static("application/json"),
    );
    response
}

fn empty(status: u16) -> Response<Full<Bytes>> {
    respond(Reply {
        status,
        body: Vec::new(),
    })
}

async fn handle(
    service: Arc<Service>,
    budget: Arc<Semaphore>,
    request: Request<Incoming>,
) -> Response<Full<Bytes>> {
    let (parts, body) = request.into_parts();
    let path = parts.uri.path();
    match (&parts.method, path) {
        // The authorizer is loaded before the socket is bound: answering at all means it is ready.
        (&Method::GET, "/readyz") | (&Method::GET, "/healthz") => respond(Reply {
            status: 200,
            body: b"ok".to_vec(),
        }),
        (&Method::GET, "/debug/counters") => service.counters().map_or(empty(404), respond),
        (&Method::POST, "/authorize") | (&Method::POST, "/conditionsreview") => {
            // Refused from the announced length, before a byte is read.
            let announced = parts
                .headers
                .get(hyper::header::CONTENT_LENGTH)
                .and_then(|value| value.to_str().ok())
                .and_then(|value| value.parse::<usize>().ok());
            if announced.is_some_and(|length| length > MAXIMUM_BODY_BYTES) {
                return empty(413);
            }
            let reserved = announced.unwrap_or(MAXIMUM_BODY_BYTES);
            // Held until the reply is built, whatever the way out.
            let Ok(_reservation) = budget.try_acquire_many_owned(reserved as u32) else {
                return empty(503);
            };
            let collected = tokio::time::timeout(
                BODY_TIMEOUT,
                Limited::new(body, MAXIMUM_BODY_BYTES).collect(),
            )
            .await;
            let bytes = match collected {
                Ok(Ok(collected)) => collected.to_bytes(),
                Ok(Err(_)) => return empty(413),
                Err(_) => return empty(408),
            };
            let authorize = path == "/authorize";
            // Cedar evaluation is CPU work: not on the reactor.
            let reply = tokio::task::spawn_blocking(move || {
                if authorize {
                    service.authorize(&bytes)
                } else {
                    service.conditions_review(&bytes)
                }
            })
            .await;
            reply.map_or(empty(500), respond)
        }
        (_, "/readyz" | "/healthz" | "/debug/counters" | "/authorize" | "/conditionsreview") => {
            empty(405)
        }
        _ => empty(404),
    }
}

/// Serves until `shutdown` resolves.
pub async fn serve(
    listener: TcpListener,
    tls: ServerConfig,
    service: Arc<Service>,
    shutdown: impl std::future::Future<Output = ()>,
) -> std::io::Result<()> {
    let acceptor = TlsAcceptor::from(Arc::new(tls));
    let connections = Arc::new(Semaphore::new(MAXIMUM_CONNECTIONS));
    let budget = Arc::new(Semaphore::new(MAXIMUM_BUFFERED_BYTES));
    tokio::pin!(shutdown);
    loop {
        let (stream, _) = tokio::select! {
            accepted = listener.accept() => match accepted {
                Ok(accepted) => accepted,
                Err(error) => {
                    tracing::warn!("accept: {error}");
                    tokio::time::sleep(Duration::from_millis(50)).await;
                    continue;
                }
            },
            () = &mut shutdown => return Ok(()),
        };
        let Ok(permit) = connections.clone().try_acquire_owned() else {
            drop(stream);
            continue;
        };
        let acceptor = acceptor.clone();
        let service = service.clone();
        let budget = budget.clone();
        tokio::spawn(async move {
            let _permit = permit;
            let Ok(Ok(tls_stream)) =
                tokio::time::timeout(HANDSHAKE_TIMEOUT, acceptor.accept(stream)).await
            else {
                return;
            };
            let io = TokioIo::new(tls_stream);
            let service_fn = hyper::service::service_fn(move |request| {
                let service = service.clone();
                let budget = budget.clone();
                async move { Ok::<_, Infallible>(handle(service, budget, request).await) }
            });
            let mut http = hyper::server::conn::http1::Builder::new();
            http.timer(TokioTimer::new())
                .header_read_timeout(HEADER_TIMEOUT);
            let _ = http.serve_connection(io, service_fn).await;
        });
    }
}
