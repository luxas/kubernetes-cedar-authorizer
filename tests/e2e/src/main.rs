//! Starts and stops the kind cluster whose API server asks the Cedar webhook (`make kind`, `make kind-delete`).
//!
//! Exit codes: 0 done, 2 error.

mod cluster;

use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::{Context, Result};
use clap::{Args, Parser, Subcommand};

/// The root of the repository.
const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

#[derive(Parser)]
#[command(about = "Starts and stops the kind cluster whose API server asks the Cedar webhook.")]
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

#[derive(Args)]
struct StartArgs {
    #[command(flatten)]
    cluster: ClusterArgs,
    /// docker image of the webhook, already built
    #[arg(long)]
    webhook_image: String,
    #[arg(
        long,
        env = "NODE_IMAGE",
        default_value = "kindest/node:luxas_conditional_authz_4_latest"
    )]
    node_image: String,
    #[arg(long, default_value = concat!(env!("CARGO_MANIFEST_DIR"), "/../../localdev/mount/e2e.cedar"))]
    policies: PathBuf,
    #[arg(long, default_value = concat!(env!("CARGO_MANIFEST_DIR"), "/../../localdev/mount/e2e.cedarschema"))]
    schema: PathBuf,
    /// AUTHORIZATION_RESPONSE_TYPE of the webhook (cel or cedar)
    #[arg(long, default_value = "cel")]
    response_type: String,
    /// holds the certificates and configuration of the cluster (default: tests/e2e/.work/<name>)
    #[arg(long)]
    workdir: Option<PathBuf>,
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    match run(Cli::parse().command).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e:#}");
            ExitCode::from(2)
        }
    }
}

async fn run(command: Command) -> Result<()> {
    match command {
        Command::Start(args) => {
            let workdir = args.workdir.unwrap_or_else(|| {
                PathBuf::from(ROOT)
                    .join("tests/e2e/.work")
                    .join(&args.cluster.name)
            });
            std::fs::create_dir_all(&workdir)?;
            // kind mounts the directory into the node, which needs an absolute path
            let workdir = workdir.canonicalize().context("the workdir")?;
            let cl = cluster::Cluster::new(cluster::Config {
                workdir,
                name: args.cluster.name,
                node_image: args.node_image,
                webhook_image: args.webhook_image,
                policy_file: args.policies,
                schema_file: args.schema,
                response_type: args.response_type,
                kubeconfig: args.cluster.kubeconfig,
            });
            cl.start().await
        }
        Command::Stop(args) => {
            cluster::stop(&args.name, args.kubeconfig.as_deref()).await;
            Ok(())
        }
    }
}
