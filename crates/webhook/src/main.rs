use axum::{
    body::Bytes,
    extract::State,
    http::{header, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Router,
};
use axum_server::tls_rustls::RustlsConfig;
use kubernetes_cedar_authorizer::{config, service};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use tracing::error;

use opentelemetry::trace::TracerProvider as _;
use opentelemetry_sdk::trace::SdkTracerProvider;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt, EnvFilter, Registry};

#[tokio::main]
async fn main() {
    let filter = EnvFilter::from_default_env();

    let mut providerbuilder = SdkTracerProvider::builder();

    match std::env::var("TRACE_STDOUT") {
        Ok(v) => {
            if v == "true" {
                providerbuilder = providerbuilder
                    .with_simple_exporter(opentelemetry_stdout::SpanExporter::default());
            }
        }
        Err(e) => {
            eprintln!(
                "Could not determine whether TRACE_STDOUT is set, skipping stdout tracing: {e}"
            );
        }
    }

    // TODO: Skip tracing if OTEL_EXPORTER_OTLP_TRACES_ENDPOINT is not set? Or if it points to a non-4318 port?
    /*match opentelemetry_otlp::SpanExporter::builder().with_http().build() {
        Ok(exporter) => {
            providerbuilder = providerbuilder.with_simple_exporter(exporter);
        },
        Err(e) => {
            eprintln!("Could not build OTLP HTTP span exporter: {e}");
        }
    }*/

    // TODO: Customize the resource here
    let tracer = providerbuilder
        .build()
        .tracer("kubernetes-cedar-authorizer");

    let logger = tracing_subscriber::fmt::layer();

    let telemetry = tracing_opentelemetry::layer().with_tracer(tracer);

    Registry::default()
        .with(filter)
        .with(telemetry)
        .with(logger)
        .init();

    match run().await {
        Ok(_) => (),
        Err(e) => {
            // Catch errors into the tracing system
            error!("Setup failed: {e}");
            std::process::exit(1);
        }
    }
}

async fn run() -> Result<(), SetupError> {
    // Initialize rustls crypto provider
    let provider = rustls::crypto::aws_lc_rs::default_provider();
    rustls::crypto::CryptoProvider::install_default(provider)
        .map_err(|_| SetupError::CryptoProviderFailed)?;

    // Load TLS configuration
    let cert_path = std::env::var("TLS_CERT_PATH")
        .unwrap_or_else(|_| "./kubernetes-cedar-authorizer.crt".to_string());

    let key_path = std::env::var("TLS_KEY_PATH")
        .unwrap_or_else(|_| "./kubernetes-cedar-authorizer.key".to_string());

    let tls_config = RustlsConfig::from_pem_file(&cert_path, &key_path)
        .await
        .map_err(|error| SetupError::TLSConfigFailed {
            cert_path,
            key_path,
            error,
        })?;

    // Load and check the schema, its resource mapping and the policies
    let schema_file: PathBuf = std::env::var("CEDAR_SCHEMA_FILE")
        .unwrap_or_else(|_| "k8s.cedarschema".to_string())
        .into();
    let policy_file: PathBuf = std::env::var("CEDAR_POLICY_FILE")
        .unwrap_or_else(|_| "policies.cedar".to_string())
        .into();
    let authorizer = config::load(&schema_file, &policy_file).map_err(SetupError::Config)?;
    // GET /debug/counters: off unless CEDAR_DEBUG_COUNTERS=1
    let debug_counters = std::env::var("CEDAR_DEBUG_COUNTERS").as_deref() == Ok("1");
    let service = Arc::new(service::Service::new(authorizer, debug_counters));

    // Create our application router
    let app = Router::new()
        .route("/authorize", post(authorize_handler))
        .route("/conditionsreview", post(conditions_review_handler))
        .route("/debug/counters", get(counters_handler))
        .route("/healthz", get(healthz_handler))
        .route("/readyz", get(readyz_handler))
        .with_state(service);

    // Bind to address
    let port = std::env::var("PORT")
        .ok()
        .and_then(|p| p.parse::<u16>().ok())
        .unwrap_or(8443);
    let addr = SocketAddr::from(([0, 0, 0, 0], port));
    tracing::info!("Starting TLS server on {}", addr);

    axum_server::bind_rustls(addr, tls_config)
        .serve(app.into_make_service())
        .await
        .map_err(SetupError::BindFailed)
}

#[derive(thiserror::Error, Debug)]
enum SetupError {
    #[error(r#"Failed to load TLS config (cert: {cert_path}, key: {key_path}): {error}"#)]
    TLSConfigFailed {
        cert_path: String,
        key_path: String,
        error: std::io::Error,
    },
    #[error("Failed to bind to address: {0}")]
    BindFailed(std::io::Error),
    #[error("Failed to install crypto provider")]
    CryptoProviderFailed,
    #[error("{0}")]
    Config(String),
}

async fn healthz_handler() -> &'static str {
    "ok"
}

async fn readyz_handler() -> &'static str {
    "ok"
}

fn reply(reply: service::Reply) -> Response {
    let status = StatusCode::from_u16(reply.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    (
        status,
        [(header::CONTENT_TYPE, "application/json")],
        reply.body,
    )
        .into_response()
}

/// `POST /authorize`: a SubjectAccessReview.
async fn authorize_handler(State(service): State<Arc<service::Service>>, body: Bytes) -> Response {
    reply(service.authorize(&body))
}

/// `POST /conditionsreview`: an AuthorizationConditionsReview.
async fn conditions_review_handler(
    State(service): State<Arc<service::Service>>,
    body: Bytes,
) -> Response {
    reply(service.conditions_review(&body))
}

/// `GET /debug/counters`: 404 unless `CEDAR_DEBUG_COUNTERS=1`.
async fn counters_handler(State(service): State<Arc<service::Service>>) -> Response {
    match service.counters() {
        Some(counters) => reply(counters),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}
