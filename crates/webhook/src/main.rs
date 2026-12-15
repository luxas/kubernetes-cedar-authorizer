use kca_webhook::{config, server, service};
use std::sync::Arc;

#[tokio::main]
async fn main() {
    if let Err(error) = run().await {
        eprintln!("kca-webhook: {error}");
        std::process::exit(1);
    }
}

async fn run() -> Result<(), String> {
    let config = config::Config::from_lookup(|name| std::env::var(name).ok())?;
    let configuration = config::load(&config)?;
    let tls = server::tls_config(&config)?;
    if !config.listen_address.ip().is_loopback() && config.client_ca_file.is_none() {
        eprintln!("kca-webhook: warning: CEDAR_ALLOW_UNAUTHENTICATED=1: any client that reaches {} is served", config.listen_address);
    }
    let listener = tokio::net::TcpListener::bind(config.listen_address).await.map_err(|error| format!("{}: {error}", config.listen_address))?;
    eprintln!(
        "kca-webhook: serving on {} (client certificate {}, counters {})",
        config.listen_address,
        if config.client_ca_file.is_some() { "required" } else { "not required" },
        if config.debug_counters { "on" } else { "off" }
    );
    let mut service = service::Service::new(configuration, config.debug_counters);
    // the solver of the reads (cvc5 through the SolverPool). Without it a read that needs it is answered Deny (a forbid
    // is open) or NoOpinion, never Allow
    match kca_symcc::PoolSource::new(cedar_policy_symcc_pool_config()).await {
        Ok(source) => {
            let timeout = std::time::Duration::from_millis(config.read_solver_timeout_milliseconds);
            let oracle = kca_symcc::SymccOracle::new(source, timeout, kca_symcc::SOLVER_SLOTS);
            service = service.with_read_oracle(Arc::new(oracle));
            eprintln!("kca-webhook: read solver ready (timeout {} ms)", config.read_solver_timeout_milliseconds);
        }
        Err(error) => eprintln!("kca-webhook: warning: no read solver ({error}): reads that need one are not allowed"),
    }
    let service = Arc::new(service);
    // PID 1 in a container gets SIGTERM, not SIGINT
    let mut terminate = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).map_err(|error| error.to_string())?;
    let shutdown = async move {
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = terminate.recv() => {}
        }
    };
    server::serve(listener, tls, service, shutdown).await.map_err(|error| error.to_string())
}

/// The pool and the oracle have the same number of solvers.
fn cedar_policy_symcc_pool_config() -> kca_symcc::PoolConfig {
    kca_symcc::PoolConfig { max_solvers: kca_symcc::SOLVER_SLOTS, ..Default::default() }
}
