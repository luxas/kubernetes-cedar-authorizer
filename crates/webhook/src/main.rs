use axum::{
    extract::Json,
    routing::{get, post},
    Router,
};
use kca_core::{
    cedar_adapter::{self, SchemaFormat},
    cedar_authorizer,
    k8s_authorizer::{AuthorizerError, SubjectAccessReview},
};
use kca_symcc::{
    solver::{LocalSolver, LocalSolverFactory},
    SelectorChecker,
};

use axum_server::tls_rustls::RustlsConfig;
// use k8s_openapi::api::authorization::v1::{SubjectAccessReview, SubjectAccessReviewStatus};
use std::sync::Arc;

use axum::extract::State;
use std::net::SocketAddr;
use tracing::{error, instrument};

use opentelemetry::trace::TracerProvider as _;
use opentelemetry_sdk::trace::SdkTracerProvider;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt, EnvFilter, Registry};

mod conditions_review;
mod namespaces;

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
    // The conditions are Cedar conditions only: a deployment that still asks for CEL conditions is refused, so that it
    // learns that the API server now sends every conditional write to /conditionsreview. An empty value is refused
    // too: it is no response type this webhook has.
    if let Ok(response_type) = std::env::var("AUTHORIZATION_RESPONSE_TYPE") {
        if !response_type.eq_ignore_ascii_case("cedar") {
            return Err(SetupError::ResponseType(response_type));
        }
    }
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

    // Load schema for validation; TODO: make dynamic
    let schema_path =
        std::env::var("CEDAR_SCHEMA_FILE").unwrap_or_else(|_| "k8s.cedarschema".to_string());
    let schema_format = if schema_path.ends_with(".cedarschema") {
        SchemaFormat::Cedar
    } else {
        SchemaFormat::Json
    };
    let schema_file = std::fs::read_to_string(schema_path).map_err(SetupError::todo)?;
    let schema =
        cedar_adapter::Schema::parse(&schema_file, schema_format).map_err(SetupError::todo)?;

    // TODO: Source policies from many different stores that update over time
    let policy_file =
        std::env::var("CEDAR_POLICY_FILE").unwrap_or_else(|_| "policies.cedar".to_string());
    let policy_file = std::fs::read_to_string(policy_file).map_err(SetupError::todo)?;
    let policies = cedar_adapter::PolicySet::from_str(&policy_file, Arc::new(schema))
        .map_err(SetupError::todo)?;

    let authorizer = Arc::new(cedar_authorizer::CedarKubeAuthorizer::new(
        policies,
        SelectorChecker::new(LocalSolverFactory),
    ));

    let namespaces = Arc::new(
        namespaces::Namespaces::from_env()
            .await
            .map_err(SetupError::Unknown)?,
    );

    // Create our application router
    let app = Router::new()
        .route(
            "/conditionsreview",
            post(conditions_review::conditions_review_handler),
        )
        .with_state((authorizer.clone(), namespaces))
        .route("/authorize", post(authorize_handler))
        .route(
            // TODO: Add readyz endpoint to say that the initial schema, policies, etc. are loaded
            "/healthz",
            get(healthz_handler),
        )
        .route("/readyz", get(readyz_handler))
        .with_state(authorizer);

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
    #[error(
        "AUTHORIZATION_RESPONSE_TYPE={0:?}: CEL conditions were removed; the webhook answers Cedar conditions, which \
         the API server evaluates through /conditionsreview. Unset it or set it to cedar"
    )]
    ResponseType(String),
    #[error("Failed to install crypto provider")]
    CryptoProviderFailed,
    #[error("Unknown error: {0}")]
    Unknown(Box<dyn std::error::Error>),
}

impl SetupError {
    fn todo(error: impl std::error::Error + 'static) -> Self {
        Self::Unknown(Box::new(error))
    }
}

type CedarKubeAuthorizer =
    cedar_authorizer::CedarKubeAuthorizer<SelectorChecker<LocalSolverFactory, LocalSolver>>;

/// A request the authorizer could not evaluate: HTTP 500, with the error as the body.
#[derive(Debug, thiserror::Error)]
#[error(transparent)]
struct EvaluationFailed(#[from] AuthorizerError);

impl axum::response::IntoResponse for EvaluationFailed {
    fn into_response(self) -> axum::response::Response {
        axum::response::Response::builder()
            .status(axum::http::StatusCode::INTERNAL_SERVER_ERROR)
            .body(axum::body::Body::from(self.to_string()))
            .unwrap()
    }
}

async fn healthz_handler() -> &'static str {
    "ok"
}

async fn readyz_handler() -> &'static str {
    "ok"
}

#[axum::debug_handler]
#[instrument(skip(authorizer), ret, err)]
async fn authorize_handler(
    State(authorizer): State<Arc<CedarKubeAuthorizer>>,
    Json(review): Json<SubjectAccessReview>,
) -> Result<Json<SubjectAccessReview>, EvaluationFailed> {
    Ok(Json(
        kca_core::review::authorize(review, authorizer.as_ref()).await?,
    ))
}
