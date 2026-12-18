use kca_webhook::{config, namespaces, server, service};
use std::sync::Arc;
use tracing::{error, info, warn};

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

    if let Err(error) = run().await {
        // Catch errors into the tracing system
        error!("Setup failed: {error}");
        std::process::exit(1);
    }
}

async fn run() -> Result<(), String> {
    // The conditions are Cedar conditions only: a deployment that still asks for CEL conditions is refused, so that it
    // learns that the API server now sends every conditional write to /conditionsreview. An empty value is refused
    // too: it is no response type this webhook has.
    if let Ok(response_type) = std::env::var("AUTHORIZATION_RESPONSE_TYPE") {
        if !response_type.eq_ignore_ascii_case("cedar") {
            return Err(format!(
                "AUTHORIZATION_RESPONSE_TYPE={response_type:?}: CEL conditions were removed; the webhook answers Cedar \
                 conditions, which the API server evaluates through /conditionsreview. Unset it or set it to cedar"
            ));
        }
    }
    // The crypto provider of the kube client's TLS.
    rustls::crypto::CryptoProvider::install_default(rustls::crypto::aws_lc_rs::default_provider())
        .map_err(|_| "Failed to install crypto provider".to_string())?;
    let config = config::Config::from_lookup(|name| std::env::var(name).ok())?;
    // Load and check the schema and the policies before the socket is bound.
    let policies = config::load(&config)?;
    let tls = server::tls_config(&config)?;
    let namespaces = namespaces::Namespaces::from_env()
        .await
        .map_err(|error| format!("KUBECONFIG: {error}"))?;
    if config.client_ca_file.is_none() {
        // Printed even when RUST_LOG filters the log out, also on loopback: an empty CEDAR_CLIENT_CA_FILE counts as
        // unset, and a manifest that sets it to "" would otherwise serve without client certificates silently.
        let message = format!(
            "CEDAR_CLIENT_CA_FILE is not set: any client that reaches {} is served",
            config.listen_address
        );
        eprintln!("WARNING: {message}");
        warn!("{message}");
    }
    let listener = tokio::net::TcpListener::bind(config.listen_address)
        .await
        .map_err(|error| format!("LISTEN_ADDR {}: {error}", config.listen_address))?;
    info!(
        "Serving on {} (client certificate {})",
        config.listen_address,
        if config.client_ca_file.is_some() {
            "required"
        } else {
            "not required"
        },
    );
    // The solver of the reads (cvc5 through the solver pool), one warm solver now and the schema compiled once. A
    // read the solver cannot answer (no cvc5, a schema it does not compile) is an HTTP 500, as before.
    let pool = |min_solvers| {
        kca_symcc::PoolSource::new(kca_symcc::PoolConfig {
            min_solvers,
            max_solvers: kca_symcc::SOLVER_SLOTS,
            ..Default::default()
        })
    };
    let source = match pool(1).await {
        Ok(source) => source,
        Err(error) => {
            warn!("No warm read solver ({error}): a read that needs one starts cvc5 then");
            pool(0).await?
        }
    };
    let reads = kca_symcc::SelectorChecker::new(kca_symcc::SymccOracle::new(
        source,
        kca_symcc::QUERY_TIMEOUT,
        kca_symcc::SOLVER_SLOTS,
    ));
    if !reads.warm(policies.schema_ref()) {
        warn!(
            "The schema does not compile for the read solver: a read that needs it is an HTTP 500"
        );
    }
    let service = Arc::new(service::Service::new(policies, reads, namespaces));
    // PID 1 in a container gets SIGTERM, not SIGINT.
    let mut terminate = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        .map_err(|error| error.to_string())?;
    let shutdown = async move {
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = terminate.recv() => {}
        }
        info!("Shutting down");
    };
    server::serve(listener, tls, service, shutdown)
        .await
        .map_err(|error| error.to_string())
}
