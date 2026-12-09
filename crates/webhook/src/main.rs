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
        eprintln!("kca-webhook: warning: listening on {} without CEDAR_CLIENT_CA_FILE: any client that reaches the port is served", config.listen_address);
    }
    let listener = tokio::net::TcpListener::bind(config.listen_address).await.map_err(|error| format!("{}: {error}", config.listen_address))?;
    eprintln!(
        "kca-webhook: serving on {} (client certificate {}, counters {})",
        config.listen_address,
        if config.client_ca_file.is_some() { "required" } else { "not required" },
        if config.debug_counters { "on" } else { "off" }
    );
    let service = Arc::new(service::Service::new(configuration, config.debug_counters));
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
