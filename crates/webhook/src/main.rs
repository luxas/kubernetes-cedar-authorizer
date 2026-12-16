use kubernetes_cedar_authorizer::{config, server, service};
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
    let config = config::Config::from_lookup(|name| std::env::var(name).ok())?;
    // Load and check the schema, its resource mapping and the policies before the socket is bound.
    let authorizer = config::load(&config)?;
    let tls = server::tls_config(&config)?;
    if !config.listen_address.ip().is_loopback() && config.client_ca_file.is_none() {
        // Printed even when RUST_LOG filters the log out.
        let message = format!(
            "CEDAR_ALLOW_UNAUTHENTICATED=1: any client that reaches {} is served",
            config.listen_address
        );
        eprintln!("WARNING: {message}");
        warn!("{message}");
    }
    let listener = tokio::net::TcpListener::bind(config.listen_address)
        .await
        .map_err(|error| format!("LISTEN_ADDR {}: {error}", config.listen_address))?;
    info!(
        "Serving on {} (client certificate {}, counters {})",
        config.listen_address,
        if config.client_ca_file.is_some() {
            "required"
        } else {
            "not required"
        },
        if config.debug_counters { "on" } else { "off" }
    );
    let mut service = service::Service::new(authorizer, config.debug_counters);
    // The solver of the reads (cvc5 through the solver pool). Without it, a read that needs it is answered
    // Deny (a forbid is open) or NoOpinion, never Allow.
    match kca_symcc::PoolSource::new(kca_symcc::PoolConfig {
        max_solvers: kca_symcc::SOLVER_SLOTS,
        ..Default::default()
    })
    .await
    {
        Ok(source) => {
            let timeout = std::time::Duration::from_millis(config.read_solver_timeout_milliseconds);
            let oracle = kca_symcc::SymccOracle::new(source, timeout, kca_symcc::SOLVER_SLOTS);
            service = service.with_read_oracle(Arc::new(oracle));
            info!(
                "Read solver ready (timeout {} ms)",
                config.read_solver_timeout_milliseconds
            );
        }
        Err(error) => warn!("No read solver ({error}): reads that need one are not allowed"),
    }
    let service = Arc::new(service);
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
