//! The `e2e` command: runs the end-to-end cases against a kind cluster of its own.
//!
//! The case files are tests/testfiles/<name>.yaml, shared with the integration tests (see `testcases::case`; how a
//! case runs on kind is in `cases.rs`). The cluster starts with the schema demo/e2e.cedarschema, and the
//! files that name another schema are listed and not run. A file runs against the policy set <name>.cedar beside it,
//! and the webhook is restarted once per policy set. A pending case is not run; it is listed in the summary and never
//! counted as passed. After the cases, no object that a step or a performed request creates may be left that was
//! not there before them, so a skipped deletion fails the run.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::Instant;

use anyhow::{Context, Result};
use clap::Args;
use k8s_openapi::api::core::v1::Namespace;
use k8s_openapi::apimachinery::pkg::apis::meta::v1::ObjectMeta;
use kube::api::PostParams;
use testcases::case::{case_files, load_files, PolicySet, Step, Verb};

use crate::cases::run_case;
use crate::{api, cluster, WebhookArgs};

/// The namespace that the cases of the files use, made before they run.
const NAMESPACE: &str = "e2e-ns";

/// What the kind suite runs of the files in tests/testfiles (`counts`): the cases that run, the pending cases and
/// the bodies of the cases that run. A dropped case, or one that turns pending, fails a run of all the files.
const RUNNING_CASES: usize = 124;
const PENDING_CASES: usize = 1;
const BODIES: usize = 52;
/// Of the cases that run on kind, those with `sar_only` (no body: only their SubjectAccessReview).
const SAR_ONLY_CASES: usize = 84;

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
    let (live, _, performed, sar_only) = counts(&sets);
    // a case runs once with each body, or once when it has none
    let runs: usize = sets
        .iter()
        .flat_map(|s| s.runnable())
        .map(|(_, r)| r.performs().count().max(1))
        .sum();
    let pending: Vec<_> = sets.iter().flat_map(|s| s.pending()).collect();
    println!(
        "{} cases in {} policy sets: {live} live ({runs} runs, {performed} performed requests, {sar_only} with sar_only), {} pending; {} files not run on kind",
        sets.iter().map(|s| s.cases.len()).sum::<usize>(),
        sets.len(),
        pending.len(),
        other_schema.len(),
    );
    for s in &other_schema {
        let why = match &s.kind_e2e_skipped {
            Some(reason) => reason.clone(),
            None => format!("the schema {}", s.schema_file.display()),
        };
        println!(
            "  not run on kind {} ({} cases): {why}",
            s.name,
            s.cases.len()
        );
    }
    for (c, p) in &pending {
        println!("  pending {}: {}", c.id, p.reason);
    }
    let want = (RUNNING_CASES, PENDING_CASES, BODIES, SAR_ONLY_CASES);
    if args.cases.is_empty() && counts(&sets) != want {
        anyhow::bail!(
            "(cases that run, pending cases, bodies, sar_only cases) on kind are {:?}, not {want:?}: update the counts in tests/e2e/src/e2e.rs",
            counts(&sets)
        );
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
    // the SubjectAccessReviews sent to the API server, and the objects left
    let (reviews, leftovers) = match outcome {
        Ok(r) => r,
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
    if !leftovers.is_empty() {
        eprintln!(
            "objects left after the cases (a cleanup was skipped, or a request made more than its case says): {}",
            leftovers.join(", ")
        );
        return Ok(2);
    }
    Ok(if failed > 0 { 1 } else { 0 })
}

/// The case files that run on kind, and the others: a file with `kind_e2e_skipped` (the reason why it cannot run on
/// kind) or another schema than the one of the cluster.
fn kind_sets(all: Vec<PolicySet>, schema: &Path) -> (Vec<PolicySet>, Vec<PolicySet>) {
    all.into_iter().partition(|s| {
        s.kind_e2e_skipped.is_none() && s.schema_file.canonicalize().ok().as_deref() == Some(schema)
    })
}

/// The cases that run, the pending cases, the bodies of the cases that run, and those of them with `sar_only`.
fn counts(sets: &[PolicySet]) -> (usize, usize, usize, usize) {
    let running = sets.iter().map(|s| s.runnable().count()).sum();
    let pending = sets.iter().map(|s| s.pending().count()).sum();
    let bodies = sets
        .iter()
        .flat_map(|s| s.runnable())
        .map(|(_, r)| r.performs().count())
        .sum();
    let sar_only = sets
        .iter()
        .flat_map(|s| s.runnable())
        .filter(|(_, r)| r.sar_only.is_some())
        .count();
    (running, pending, bodies, sar_only)
}

/// The lists (a step `list`) of every kind of object that a setup step or a performed request creates, in its
/// namespace, and the names of the objects they create (`<resource>/<namespace>/<name>`).
fn created_kinds(sets: &[PolicySet]) -> (Vec<Step>, BTreeSet<String>) {
    let mut kinds = BTreeMap::new();
    let mut names = BTreeSet::new();
    for (_, run) in sets.iter().flat_map(|s| s.runnable()) {
        let performed = run.performs().filter_map(|(_, p)| run.request.step(p).ok());
        let setup = run.performs().flat_map(|(_, p)| p.setup.iter().cloned());
        for s in performed
            .chain(setup)
            .filter(|s| s.verb == Verb::Create && s.subresource.is_none())
        {
            if let Some(n) = s.body.as_ref().and_then(|b| b["metadata"]["name"].as_str()) {
                names.insert(format!("{}/{}/{n}", s.resource, s.namespace));
            }
            let key = (
                s.group.clone(),
                s.version.clone(),
                s.resource.clone(),
                s.namespace.clone(),
            );
            kinds.entry(key).or_insert(Step {
                verb: Verb::List,
                name: None,
                subresource: None,
                body: None,
                label_selector: None,
                field_selector: None,
                ..s
            });
        }
    }
    (kinds.into_values().collect(), names)
}

/// The names of the objects of each kind that are in `created`, as `<resource>/<namespace>/<name>`.
async fn objects(
    a: &api::Api,
    kinds: &[Step],
    created: &BTreeSet<String>,
) -> Result<BTreeSet<String>> {
    let mut names = BTreeSet::new();
    for k in kinds {
        let r = api::send(a.admin(), k).await?;
        if r.status != 200 {
            anyhow::bail!(
                "listing {} failed ({}): {}",
                k.resource,
                r.status,
                r.message
            );
        }
        names.extend(
            r.names
                .iter()
                .map(|n| format!("{}/{}/{n}", k.resource, k.namespace))
                .filter(|n| created.contains(n)),
        );
    }
    Ok(names)
}

async fn execute(
    repeat: u32,
    reuse: bool,
    sets: &[PolicySet],
    response_type: &str,
    kubeconfig: &Path,
    cl: &mut cluster::Cluster,
    results: &mut BTreeMap<String, Vec<Option<String>>>,
) -> Result<(usize, Vec<String>)> {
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
    let (kinds, created) = created_kinds(sets);
    let before = objects(&a, &kinds, &created).await?;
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
                // the user too: a case without one gets a random user
                let user = &run.request.user;
                let msg = run_case(&a, &c.id, run, want)
                    .await
                    .with_context(|| format!("user {user}"))?;
                println!(
                    "{} {} (user {user}){}",
                    if msg.is_none() { "PASS" } else { "FAIL" },
                    c.id,
                    msg.as_ref().map(|m| format!(": {m}")).unwrap_or_default()
                );
                results.entry(c.id.clone()).or_default().push(msg);
            }
        }
    }
    let after = objects(&a, &kinds, &created).await?;
    Ok((
        a.reviews_sent(),
        after.difference(&before).cloned().collect(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_with_kind_e2e_skipped_is_not_run_on_kind() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let schema = root.join("demo/e2e.cedarschema").canonicalize().unwrap();
        let all = load_files(&case_files(&root.join("tests/testfiles")).unwrap()).unwrap();
        // every file names the schema of the kind cluster but `names`, `namespace-in` and `versions`, on
        // the generated schema
        assert!(all.iter().all(|s| ["names", "namespace-in", "versions"]
            .contains(&s.name.as_str())
            || s.schema_file.canonicalize().unwrap() == schema));
        let (sets, others) = kind_sets(all, &schema);
        let names = |sets: &[PolicySet]| sets.iter().map(|s| s.name.clone()).collect::<Vec<_>>();
        assert_eq!(
            names(&sets),
            [
                "admin-and-a-namespace-forbid",
                "any-verb-with-one-conditional-action",
                "any-version-objects",
                "api-group-wildcard",
                "condition-on-the-object-after-a-patch",
                "condition-on-the-request-object",
                "condition-on-the-stored-object",
                "deletecollection-by-label-selector",
                "forbid-condition",
                "forbid-is-no-opinion",
                "group-membership",
                "impersonate-users-and-groups",
                "name-condition",
                "namespace-condition",
                "owner-label-in-the-body-and-in-a-label-selector",
                "secret-type-in-the-body-and-in-a-field-selector",
                "selector-on-an-absent-key",
                "service-with-a-numeric-target-port",
                "serviceaccount-token-subresource",
                "subresource-connect-body-attach-proxy",
                "subresource-connect-body-eq-false",
                "subresource-connect-body-if-test",
                "subresource-connect-body-if",
                "subresource-connect-body-nested-if",
                "subresource-connect-body-not",
                "subresource-connect-body-or",
                "subresource-connect-body-other-type",
                "subresource-connect-body-permit",
                "subresource-connect-body-record",
                "subresource-connect-body",
                "subresource-connect-forbid",
                "subresource-entity-type",
                "subresource-status-object-type",
                "subresource-untyped",
                "subresource-wildcard",
                "uid-and-extra",
                "user-name-prefix",
            ]
        );
        assert_eq!(
            names(&others),
            [
                "names",
                "namespace-in",
                "namespace",
                "node-name",
                "node-pods-by-field-selector",
                "non-resource-paths",
                "principal-types",
                "secret-labels-by-label-selector",
                "serviceaccount-namespace",
                "unknown-type-list-by-namespace",
                "versions",
            ]
        );
        assert!(others.iter().all(|s| s.kind_e2e_skipped.is_some()));
        assert_eq!(
            counts(&sets),
            (RUNNING_CASES, PENDING_CASES, BODIES, SAR_ONLY_CASES)
        );
    }

    #[test]
    fn the_objects_that_the_cases_create_are_listed() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let all = load_files(&case_files(&root.join("tests/testfiles")).unwrap()).unwrap();
        let (kinds, names) = created_kinds(&all);
        assert!(names.contains("configmaps/e2e-ns/cm-x"), "{names:?}");
        assert!(names.contains("roles/e2e-ns/rbac-fc2"), "{names:?}");
        let kinds: Vec<_> = kinds
            .into_iter()
            .map(|k| {
                assert!(k.verb == Verb::List && k.name.is_none() && k.body.is_none());
                format!("{}/{}/{} {}", k.group, k.version, k.resource, k.namespace)
            })
            .collect();
        // the kinds that the setup steps of the files create, and no other kind twice
        for k in [
            "/v1/configmaps e2e-ns",
            "/v1/secrets e2e-ns",
            "rbac.authorization.k8s.io/v1/rolebindings e2e-ns",
            "rbac.authorization.k8s.io/v1/roles e2e-ns",
        ] {
            assert!(kinds.contains(&k.to_string()), "{kinds:?}");
        }
        let unique: BTreeSet<_> = kinds.iter().collect();
        assert_eq!(unique.len(), kinds.len());
    }
}
