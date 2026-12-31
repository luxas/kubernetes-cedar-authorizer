//! The listener: TLS always, an optional required client certificate, bounded bodies, bounded connections,
//! HTTP/1.1.
//!
//! The default address is loopback (`config.rs`), and a non-loopback address needs a client CA or an explicit
//! opt-in. With `CEDAR_CLIENT_CA_FILE`, a client without a certificate of that CA does not get past the handshake.
//! The endpoints carry no other authentication: the caller is the API server, identified by that certificate.

use std::convert::Infallible;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use http_body_util::{BodyExt, Full, Limited};
use hyper::body::{Bytes, Incoming};
use hyper::{Method, Request, Response};
use hyper_util::rt::{TokioIo, TokioTimer};
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use rustls::server::WebPkiClientVerifier;
use rustls::{RootCertStore, ServerConfig};
use tokio::net::TcpListener;
use tokio::sync::Semaphore;
use tokio_rustls::TlsAcceptor;

use crate::config::Config;
use crate::service::{Reply, Service};

/// The greatest request body: an `AuthorizationConditionsReview` carries two objects, and the API server accepts
/// objects up to about 3 MiB.
pub const MAXIMUM_BODY_BYTES: usize = 8 * 1024 * 1024;
/// The most bytes of bodies that are not large, in flight at once over all connections. Such a request reserves the
/// length it announces before its body is read and gives it back after the reply; a request that finds too little
/// left is answered 503 at once. It is more than a large body's threshold, so a lone request within the limits is
/// always read. The bound is on memory: a review is parsed and evaluated in about 100 times its body (measured in
/// the README), so these bodies take about 100 MiB.
pub const MAXIMUM_BUFFERED_BYTES: usize = 1024 * 1024;
/// A body above this size, or of no announced length, is a large one: at most one large body is read, parsed and
/// evaluated at a time (a request that finds another one in flight is answered 503 at once). It does not count
/// against `MAXIMUM_BUFFERED_BYTES`: one 8 MiB review takes about 730 MiB.
pub const LARGE_BODY_BYTES: usize = 256 * 1024;
/// Connections beyond this many are closed at once.
pub const MAXIMUM_CONNECTIONS: usize = 256;
/// Short, because a connection holds its slot while it shakes hands: clients that never finish the handshake hold
/// the slots for at most this long.
pub const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(2);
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
    let content_type = match reply.json {
        true => "application/json",
        false => "text/plain; charset=utf-8",
    };
    response.headers_mut().insert(
        hyper::header::CONTENT_TYPE,
        hyper::header::HeaderValue::from_static(content_type),
    );
    response
}

fn empty(status: u16) -> Response<Full<Bytes>> {
    respond(Reply::text(status, ""))
}

/// The reply of a review that ran in its own task: HTTP 500 if the task panicked or was cancelled.
fn joined(reply: Result<Reply, tokio::task::JoinError>) -> Response<Full<Bytes>> {
    match reply {
        Ok(reply) => respond(reply),
        Err(error) => {
            tracing::error!("a review did not finish: {error}");
            empty(500)
        }
    }
}

/// The budgets of the bodies in flight: the bytes of those that are not large, and the one large body.
#[derive(Clone)]
struct Budget {
    bytes: Arc<Semaphore>,
    large: Arc<Semaphore>,
}

/// What the server asks of a review: the service, or a stand-in of a test.
pub trait Reviewer: Send + Sync + 'static {
    fn authorize(&self, body: &[u8]) -> impl std::future::Future<Output = Reply> + Send;
    fn conditions_review(&self, body: &[u8]) -> impl std::future::Future<Output = Reply> + Send;
}

impl Reviewer for Service {
    fn authorize(&self, body: &[u8]) -> impl std::future::Future<Output = Reply> + Send {
        Service::authorize(self, body)
    }
    fn conditions_review(&self, body: &[u8]) -> impl std::future::Future<Output = Reply> + Send {
        Service::conditions_review(self, body)
    }
}

/// A permit of the budget, held until the reply is built, whatever the way out.
enum Reservation {
    Bytes(#[allow(dead_code)] tokio::sync::OwnedSemaphorePermit),
    Large(#[allow(dead_code)] tokio::sync::OwnedSemaphorePermit),
}

async fn handle<R: Reviewer>(
    service: Arc<R>,
    budget: Budget,
    request: Request<Incoming>,
) -> Response<Full<Bytes>> {
    let (parts, body) = request.into_parts();
    let path = parts.uri.path();
    match (&parts.method, path) {
        // The authorizer is loaded before the socket is bound: answering at all means it is ready.
        (&Method::GET, "/readyz") | (&Method::GET, "/healthz") => respond(Reply::text(200, "ok")),
        (&Method::POST, "/authorize") | (&Method::POST, "/conditionsreview") => {
            // Refused from the announced length, before a byte is read. The length is the one of the body's
            // framing, not the Content-Length header: hyper reads a request with Transfer-Encoding chunked as
            // chunked also when it has a Content-Length, and such a body has no announced length.
            let announced = hyper::body::Body::size_hint(&body)
                .exact()
                .and_then(|length| usize::try_from(length).ok());
            if announced.is_some_and(|length| length > MAXIMUM_BODY_BYTES) {
                return empty(413);
            }
            let reservation = match announced {
                Some(length) if length <= LARGE_BODY_BYTES => budget
                    .bytes
                    .try_acquire_many_owned(length as u32)
                    .map(Reservation::Bytes),
                _ => budget.large.try_acquire_owned().map(Reservation::Large),
            };
            let Ok(reservation) = reservation else {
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
            // In a task of its own: a panic is a 500, and the reservations go with the work, also when the client
            // goes away first.
            let authorize = path == "/authorize";
            joined(
                tokio::spawn(async move {
                    let reply = match authorize {
                        true => service.authorize(&bytes).await,
                        false => service.conditions_review(&bytes).await,
                    };
                    drop(reservation);
                    reply
                })
                .await,
            )
        }
        (_, "/readyz" | "/healthz" | "/authorize" | "/conditionsreview") => empty(405),
        _ => empty(404),
    }
}

/// Serves until `shutdown` resolves.
pub async fn serve(
    listener: TcpListener,
    tls: ServerConfig,
    service: Arc<impl Reviewer>,
    shutdown: impl std::future::Future<Output = ()>,
) -> std::io::Result<()> {
    let acceptor = TlsAcceptor::from(Arc::new(tls));
    let connections = Arc::new(Semaphore::new(MAXIMUM_CONNECTIONS));
    let budget = Budget {
        bytes: Arc::new(Semaphore::new(MAXIMUM_BUFFERED_BYTES)),
        large: Arc::new(Semaphore::new(1)),
    };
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

#[cfg(test)]
mod tests {
    use super::*;

    /// A review whose task panics is answered 500.
    #[tokio::test]
    async fn a_review_that_panics_is_a_500() {
        let reply = tokio::spawn(async { panic!("a review panics") }).await;
        assert_eq!(joined(reply).status(), 500);
        let reply = tokio::spawn(async { Reply::text(200, "ok") }).await;
        assert_eq!(joined(reply).status(), 200);
    }
}
