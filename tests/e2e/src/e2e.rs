//! The `e2e` command: runs the end-to-end cases against a kind cluster of its own.
//!
//! The case files are tests/testfiles/<name>.yaml, shared with the integration tests (see `testcases::case`; how a
//! case runs on kind is in `cases.rs`). The cluster starts with the schema demo/e2e.cedarschema, and the
//! files that name another schema are listed and not run. A file runs against the policy set <name>.cedar beside it,
//! and the webhook is restarted once per policy set. A pending case is not run; it is listed in the summary and never
//! counted as passed.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

use anyhow::{Context, Result};
use clap::Args;
use k8s_openapi::api::core::v1::Namespace;
use k8s_openapi::apimachinery::pkg::apis::meta::v1::ObjectMeta;
use kube::api::PostParams;
use testcases::case::{case_files, load_files, PolicySet};

use crate::cases::run_case;
use crate::{api, cluster, WebhookArgs};

/// The namespace that the cases of the files use, made before they run.
const NAMESPACE: &str = "e2e-ns";

#[derive(Args)]
pub struct E2eArgs {
    /// the cluster of the run, deleted at the end unless --keep
    #[arg(long, default_value = "kubernetes-cedar-authorizer-e2e")]
    name: String,
    /// holds the files of the cluster in <workdir>/<name>, the kubeconfig too (<workdir>/<name>/kubeconfig.yaml)
    #[arg(long, default_value = "./.e2e")]
    workdir: PathBuf,
    #[command(flatten)]
    webhook: WebhookArgs,
    /// glob of case files (default: tests/testfiles/*.yaml)
    #[arg(long)]
    cases: Vec<String>,
    /// run every live case this many times; all must pass
    #[arg(long, default_value_t = 1)]
    repeat: u32,
    /// leave the cluster running
    #[arg(long)]
    keep: bool,
    /// use the cluster a --keep run left behind (for development)
    #[arg(long)]
    reuse: bool,
    /// only validate the case files and print the counts
    #[arg(long)]
    list: bool,
}

pub async fn run(args: E2eArgs) -> Result<u8> {
    let paths = if args.cases.is_empty() {
        case_files(Path::new("tests/testfiles"))?
    } else {
        let mut paths = vec![];
        for pattern in &args.cases {
            for path in glob::glob(pattern)? {
                paths.push(path?);
            }
        }
        paths.sort();
        paths
    };
    let schema = Path::new("demo/e2e.cedarschema")
        .canonicalize()
        .context("demo/e2e.cedarschema (run from the root of the repository)")?;
    let all = load_files(&paths).map_err(anyhow::Error::msg)?;
    let (sets, other_schema) = kind_sets(all, &schema);
    let live: usize = sets.iter().map(|s| s.runnable().count()).sum();
    // a case runs once for each sub-case, or once when it has none
    let runs: usize = sets
        .iter()
        .flat_map(|s| s.runnable())
        .map(|(_, r)| r.perform.len().max(1))
        .sum();
    let performed: usize = sets
        .iter()
        .flat_map(|s| s.runnable())
        .map(|(_, r)| r.perform.len())
        .sum();
    let pending: Vec<_> = sets.iter().flat_map(|s| s.pending()).collect();
    println!(
        "{} cases in {} policy sets: {live} live ({runs} runs, {performed} performed requests), {} pending; not run on kind (kind_e2e: false, or another schema): {}",
        sets.iter().map(|s| s.cases.len()).sum::<usize>(),
        sets.len(),
        pending.len(),
        other_schema
            .iter()
            .map(|s| format!("{} ({} cases)", s.name, s.cases.len()))
            .collect::<Vec<_>>()
            .join(", ")
    );
    for (c, p) in &pending {
        println!("  pending {}: {}", c.id, p.reason);
    }
    if args.list {
        return Ok(0);
    }

    let response_type = args.webhook.response_type.clone();
    let mut cfg = crate::config(
        args.name.clone(),
        &args.workdir,
        args.webhook,
        PathBuf::new(),
        schema,
    )?;
    // the webhook starts with no policies; each set loads its own
    let empty = cfg.workdir.join("empty.cedar");
    std::fs::write(&empty, "")?;
    cfg.policy_file = empty.clone();
    let kubeconfig = cfg.kubeconfig.clone();
    let mut cl = cluster::Cluster::new(cfg);
    let mut results: BTreeMap<String, Vec<Option<String>>> = BTreeMap::new(); // case id -> one entry per repetition, None = pass
    let outcome = execute(
        args.repeat,
        args.reuse,
        &sets,
        &response_type,
        &kubeconfig,
        &mut cl,
        &mut results,
    )
    .await;
    let _ = std::fs::remove_file(&empty);
    if !(args.keep || args.reuse) {
        cl.stop().await;
    }
    // the SubjectAccessReviews sent to the API server
    let reviews = match outcome {
        Ok(reviews) => reviews,
        Err(e) => {
            eprintln!("setup error: {e:#}");
            return Ok(2);
        }
    };

    let failed = results
        .values()
        .filter(|ms| ms.iter().any(Option::is_some))
        .count();
    let passed = results.len() - failed;
    println!(
        "summary: live {live}, run {}, passed {passed}, failed {failed}, pending {}, repetitions {}, webhook restarts {}, SubjectAccessReviews {reviews}",
        results.len(),
        pending.len(),
        args.repeat,
        cl.restarts
    );
    // every run of a case sends one, so a case that skipped its SubjectAccessReview check is not a pass
    if reviews != runs * args.repeat as usize {
        eprintln!("not every case checked its SubjectAccessReview");
        return Ok(2);
    }
    if results.len() != live {
        eprintln!("not every live case ran");
        return Ok(2);
    }
    Ok(if failed > 0 { 1 } else { 0 })
}

/// The case files that run on kind, and the others: a file with `kind_e2e: false` (the fixture `simple`, written
/// for no cluster) or another schema than the one of the cluster.
fn kind_sets(all: Vec<PolicySet>, schema: &Path) -> (Vec<PolicySet>, Vec<PolicySet>) {
    all.into_iter()
        .partition(|s| s.kind_e2e && s.schema_file.canonicalize().ok().as_deref() == Some(schema))
}

async fn execute(
    repeat: u32,
    reuse: bool,
    sets: &[PolicySet],
    response_type: &str,
    kubeconfig: &Path,
    cl: &mut cluster::Cluster,
    results: &mut BTreeMap<String, Vec<Option<String>>>,
) -> Result<usize> {
    let t0 = Instant::now();
    if !reuse {
        // a fresh cluster, so that no answer depends on what an earlier run left
        cl.stop().await;
        cl.start().await?;
    }
    println!("cluster up in {:.0}s", t0.elapsed().as_secs_f64());
    let a = api::Api::new(kubeconfig).await?;
    let ns = Namespace {
        metadata: ObjectMeta {
            name: Some(NAMESPACE.into()),
            ..Default::default()
        },
        ..Default::default()
    };
    // an error here (409: the namespace exists, with --reuse) is not one: the first case fails if the namespace is missing
    let _ = kube::Api::<Namespace>::all(a.admin().clone())
        .create(&PostParams::default(), &ns)
        .await;
    for set in sets {
        if set.runnable().next().is_none() {
            continue;
        }
        cl.set_policies(&set.policy_file).await?;
        for _ in 0..repeat {
            for (c, run) in set.runnable() {
                let want = if response_type == "cedar" {
                    &run.cedar
                } else {
                    &run.cel
                };
                let msg = run_case(&a, &c.id, run, want).await?;
                println!(
                    "{} {}{}",
                    if msg.is_none() { "PASS" } else { "FAIL" },
                    c.id,
                    msg.as_ref().map(|m| format!(": {m}")).unwrap_or_default()
                );
                results.entry(c.id.clone()).or_default().push(msg);
            }
        }
    }
    Ok(a.reviews_sent())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_with_kind_e2e_false_is_not_run_on_kind() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let schema = root.join("demo/e2e.cedarschema").canonicalize().unwrap();
        let all = load_files(&case_files(&root.join("tests/testfiles")).unwrap()).unwrap();
        assert!(all
            .iter()
            .all(|s| s.schema_file.canonicalize().unwrap() == schema));
        let (sets, others) = kind_sets(all, &schema);
        let names = |sets: &[PolicySet]| sets.iter().map(|s| s.name.clone()).collect::<Vec<_>>();
        assert_eq!(names(&sets), ["conditional", "demo", "rbac", "subresource"]);
        assert_eq!(names(&others), ["simple"]);
    }
}
