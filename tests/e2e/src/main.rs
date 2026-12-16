//! Starts and stops the kind cluster whose API server asks the Cedar webhook (`make kind`, `make kind-delete`), and
//! runs the end-to-end cases against such a cluster (`make e2e`).
//!
//! The relative paths of the options, and their defaults, are relative to the current directory: run it from the root
//! of the repository.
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
    /// Creates the cluster with the webhook, or updates the running cluster of the same name, and waits until the
    /// webhook is ready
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
    /// holds the files of the cluster in <workdir>/<name>: the certificates, the configuration and the kubeconfig
    /// that kind writes the credentials to (<workdir>/<name>/kubeconfig.yaml)
    #[arg(long, default_value = "./.e2e")]
    workdir: PathBuf,
}

/// The images and the webhook of a cluster.
#[derive(Args)]
struct WebhookArgs {
    /// docker image of the webhook, already built
    #[arg(long, env = "WEBHOOK_IMAGE")]
    webhook_image: String,
    #[arg(
        long,
        env = "NODE_IMAGE",
        default_value = "kindest/node:v1.38.0-conditional-authorization"
    )]
    node_image: String,
    /// AUTHORIZATION_RESPONSE_TYPE of the webhook (cel or cedar)
    #[arg(long, default_value = "cel")]
    response_type: String,
}

#[derive(Args)]
struct StartArgs {
    #[command(flatten)]
    cluster: ClusterArgs,
    #[command(flatten)]
    webhook: WebhookArgs,
    #[arg(long, default_value = "demo/e2e.cedar")]
    policies: PathBuf,
    #[arg(long, default_value = "demo/e2e.cedarschema")]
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

/// The kubeconfig that kind writes the credentials of the cluster `name` to.
fn kubeconfig(workdir: &Path, name: &str) -> PathBuf {
    workdir.join(name).join(cluster::KUBECONFIG)
}

/// The configuration of a cluster named `name`, with its files in `<workdir>/<name>`.
fn config(
    name: String,
    workdir: &Path,
    webhook: WebhookArgs,
    policy_file: PathBuf,
    schema_file: PathBuf,
) -> Result<cluster::Config> {
    let workdir = workdir.join(&name);
    std::fs::create_dir_all(&workdir)?;
    // kind mounts the directory into the node, which needs an absolute path
    let workdir = workdir.canonicalize().context("the workdir")?;
    Ok(cluster::Config {
        kubeconfig: workdir.join(cluster::KUBECONFIG),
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
            let cfg = config(
                args.cluster.name,
                &args.cluster.workdir,
                args.webhook,
                args.policies,
                args.schema,
            )?;
            cluster::Cluster::new(cfg).start().await?;
            Ok(0)
        }
        Command::Stop(args) => {
            cluster::stop(&args.name, &kubeconfig(&args.workdir, &args.name)).await;
            Ok(0)
        }
        Command::E2e(args) => e2e::run(args).await,
    }
}
