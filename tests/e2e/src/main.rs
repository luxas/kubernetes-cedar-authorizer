//! Starts and stops the kind cluster whose API server asks the Cedar webhook (`make kind`, `make kind-delete`), and
//! runs the end-to-end cases against such a cluster (`make e2e`).
//!
//! Exit codes: 0 done (for `e2e`: every live case passed), 1 a live case failed, 2 error.

mod api;
mod cases;
mod cluster;
mod e2e;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, Result};
use clap::{Args, Parser, Subcommand};

/// The root of the repository.
const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

#[derive(Parser)]
#[command(
    about = "Starts and stops the kind cluster whose API server asks the Cedar webhook, and runs the \
                   end-to-end cases against it."
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Deletes a cluster of the same name, then creates the cluster with the webhook and waits until it is ready
    Start(StartArgs),
    /// Deletes the cluster
    Stop(ClusterArgs),
    /// Starts a cluster of its own, runs the cases of tests/testfiles against it, and deletes it
    E2e(e2e::E2eArgs),
}

#[derive(Args)]
struct ClusterArgs {
    #[arg(
        long,
        env = "KIND_CLUSTER",
        default_value = "kubernetes-cedar-authorizer"
    )]
    name: String,
    /// where kind writes the credentials (default: kind's, `$KUBECONFIG` or ~/.kube/config)
    #[arg(long)]
    kubeconfig: Option<PathBuf>,
}

/// The images and the webhook of a cluster.
#[derive(Args)]
struct WebhookArgs {
    /// docker image of the webhook, already built
    #[arg(long)]
    webhook_image: String,
    #[arg(
        long,
        env = "NODE_IMAGE",
        default_value = "kindest/node:luxas_conditional_authz_4_latest"
    )]
    node_image: String,
    /// AUTHORIZATION_RESPONSE_TYPE of the webhook (cel or cedar)
    #[arg(long, default_value = "cel")]
    response_type: String,
    /// holds the certificates and configuration of the cluster (default: tests/e2e/.work/<name>)
    #[arg(long)]
    workdir: Option<PathBuf>,
}

#[derive(Args)]
struct StartArgs {
    #[command(flatten)]
    cluster: ClusterArgs,
    #[command(flatten)]
    webhook: WebhookArgs,
    #[arg(long, default_value = concat!(env!("CARGO_MANIFEST_DIR"), "/../../localdev/mount/e2e.cedar"))]
    policies: PathBuf,
    #[arg(long, default_value = concat!(env!("CARGO_MANIFEST_DIR"), "/../../localdev/mount/e2e.cedarschema"))]
    schema: PathBuf,
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    match run(Cli::parse().command).await {
        Ok(code) => ExitCode::from(code),
        Err(e) => {
            eprintln!("error: {e:#}");
            ExitCode::from(2)
        }
    }
}

/// The configuration of a cluster named `name`.
fn config(
    name: String,
    webhook: WebhookArgs,
    policy_file: PathBuf,
    schema_file: PathBuf,
    kubeconfig: impl FnOnce(&Path) -> Option<PathBuf>,
) -> Result<cluster::Config> {
    let workdir = webhook
        .workdir
        .unwrap_or_else(|| PathBuf::from(ROOT).join("tests/e2e/.work").join(&name));
    std::fs::create_dir_all(&workdir)?;
    // kind mounts the directory into the node, which needs an absolute path
    let workdir = workdir.canonicalize().context("the workdir")?;
    Ok(cluster::Config {
        kubeconfig: kubeconfig(&workdir),
        workdir,
        name,
        node_image: webhook.node_image,
        webhook_image: webhook.webhook_image,
        policy_file,
        schema_file,
        response_type: webhook.response_type,
    })
}

async fn run(command: Command) -> Result<u8> {
    match command {
        Command::Start(args) => {
            let kubeconfig = args.cluster.kubeconfig;
            let cfg = config(
                args.cluster.name,
                args.webhook,
                args.policies,
                args.schema,
                |_| kubeconfig,
            )?;
            cluster::Cluster::new(cfg).start().await?;
            Ok(0)
        }
        Command::Stop(args) => {
            cluster::stop(&args.name, args.kubeconfig.as_deref()).await;
            Ok(0)
        }
        Command::E2e(args) => e2e::run(args).await,
    }
}
