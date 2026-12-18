//! The webhook's Namespace lookup at `/conditionsreview`, against a stand-in for the API server: the label of the
//! looked-up Namespace decides; a 404, a lookup that times out, and a webhook without `KUBECONFIG` give the failure
//! decision, and a write whose conditions do not read the Namespace needs no lookup. The case is the create of
//! `namespace.yaml`, with its labelled body. On the generated schema
//! (`names.yaml`), the name of the looked-up Namespace decides a condition on the namespace entity.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::{Duration, Instant};

use kca_symcc::cvc5;
use serde_json::{json, Value};
use testcases::case::{case_files, load_files, Perform, PolicySet, Run};
use testcases::sar;

use crate::conditions_review_cases::{conditions_review, namespaces};
use crate::support::apiserver::ApiServer;
use crate::support::server::Server;

const TESTFILES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/testfiles");

fn set(name: &str) -> PolicySet {
    load_files(&case_files(Path::new(TESTFILES)).unwrap())
        .unwrap()
        .into_iter()
        .find(|s| s.name == name)
        .unwrap()
}

/// The run of the case `id` of `set`.
fn run_of<'s>(set: &'s PolicySet, id: &str) -> &'s Run {
    set.runnable()
        .find(|(c, _)| c.id == id)
        .map(|(_, r)| r)
        .unwrap()
}

/// The decision of the conditions review of `run` with the body `perform`, and how long the review took.
fn review(server: &Server, run: &Run, perform: &Perform) -> (Value, Duration) {
    let request = serde_json::to_string(&sar::conditional_request(run.request.spec())).unwrap();
    let (code, body) = server.post("/authorize", &request);
    assert_eq!(code, 200, "{body}");
    let answer: Value = serde_json::from_str(&body).unwrap();
    let decision = &answer["status"]["conditionalDecision"];
    let step = run.request.step(perform).unwrap();
    let review = conditions_review("u-1", run, perform, &step, decision);
    let start = Instant::now();
    let (code, body) = server.post("/conditionsreview", &review.to_string());
    let took = start.elapsed();
    assert_eq!(code, 200, "{body}");
    let response: Value = serde_json::from_str(&body).unwrap();
    (response["response"]["decision"].clone(), took)
}

fn start(set: &PolicySet, apiserver: Option<&ApiServer>) -> Server {
    let kubeconfig = apiserver.map(|a| a.kubeconfig.to_str().unwrap().to_string());
    let env: Vec<(&str, &str)> = kubeconfig
        .iter()
        .map(|k| ("KUBECONFIG", k.as_str()))
        .collect();
    Server::start_with(&set.schema_file, &set.policy_file, &env)
}

const LABELLED_CREATE: &str = "namespace-a-create-is-decided-by-the-label-of-its-namespace";

#[test]
fn the_looked_up_namespace_decides() {
    cvc5::require_cvc5();
    let set = set("namespace");
    let run = run_of(&set, LABELLED_CREATE);
    let labelled = &run.allowed[0];
    let all = namespaces(labelled);
    let mut unlabelled = all.clone();
    unlabelled.insert("e2e-labelled".to_string(), json!({}));
    for (namespaces, want) in [(all, "Allow"), (unlabelled, "NoOpinion")] {
        let apiserver = ApiServer::start(namespaces, false);
        let (decision, _) = review(&start(&set, Some(&apiserver)), run, labelled);
        assert_eq!(decision["type"], want, "{decision}");
        assert!(
            decision["noOpinion"].get("evaluationError").is_none(),
            "{decision}"
        );
    }
}

/// A write on a type that declares namespaceMetadata (every namespaced type of the kind schema), whose conditions do
/// not read it, needs no lookup: a webhook without `KUBECONFIG` allows the allowed body of a secret-type condition.
#[test]
fn a_write_whose_conditions_do_not_read_the_namespace_needs_no_lookup() {
    cvc5::require_cvc5();
    let set = set("condition-on-the-request-object");
    let run = run_of(&set, "cond-create-secret-type");
    let (decision, _) = review(&start(&set, None), run, &run.allowed[0]);
    assert_eq!(decision["type"], "Allow", "{decision}");
}

/// A 404, a lookup that does not answer, a 403 (the webhook's RBAC is missing), a 500, and no credential: the failure
/// decision, NoOpinion with the error. The lookup that does not answer ends at the webhook's timeout of 2s, below the
/// 10s of the review.
#[test]
fn a_failed_lookup_is_the_failure_decision() {
    cvc5::require_cvc5();
    let set = set("namespace");
    let run = run_of(&set, LABELLED_CREATE);
    let missing = ApiServer::start(BTreeMap::new(), false);
    let hanging = ApiServer::start(BTreeMap::new(), true);
    let forbidden = ApiServer::start_failing(403);
    let failing = ApiServer::start_failing(500);
    for (apiserver, error) in [
        (Some(&missing), "does not exist"),
        (Some(&hanging), "timed out"),
        (Some(&forbidden), "the stand-in answers 403"),
        (Some(&failing), "the stand-in answers 500"),
        (None, "no credential"),
    ] {
        let (decision, took) = review(&start(&set, apiserver), run, &run.allowed[0]);
        assert_eq!(decision["type"], "NoOpinion", "{decision}");
        let got = decision["noOpinion"]["evaluationError"].as_str().unwrap();
        assert!(got.contains(error), "{got}");
        if error == "timed out" {
            assert!(
                (Duration::from_secs(2)..Duration::from_secs(3)).contains(&took),
                "{took:?}"
            );
        }
    }
}

/// On the generated schema the namespace is the entity `k8s::Namespace`, and a write under a policy on its name is
/// conditional: a create of a configmap in e2e-ns is allowed under the permit on `resource.namespace.name` and in
/// another namespace not; under the broad permit and the forbid on the name, the other way round.
#[test]
fn the_name_of_the_looked_up_namespace_decides_on_the_generated_schema() {
    cvc5::require_cvc5();
    let set = set("names");
    let apiserver = ApiServer::start(
        BTreeMap::from([
            ("e2e-ns".to_string(), json!({})),
            ("other".to_string(), json!({})),
        ]),
        false,
    );
    let server = start(&set, Some(&apiserver));
    let perform: Perform = serde_json::from_value(json!({
        "body": {"apiVersion": "v1", "kind": "ConfigMap", "metadata": {"name": "nm-1"}}
    }))
    .unwrap();
    for (id, namespace, want) in [
        (
            "names-a-write-on-the-namespace-name-is-conditional",
            "e2e-ns",
            "Allow",
        ),
        (
            "names-a-write-on-the-namespace-name-is-conditional",
            "other",
            "NoOpinion",
        ),
        (
            "names-a-forbid-on-the-namespace-name-is-a-condition-of-a-write",
            "e2e-ns",
            "NoOpinion",
        ),
        (
            "names-a-forbid-on-the-namespace-name-is-a-condition-of-a-write",
            "other",
            "Allow",
        ),
    ] {
        let mut run = run_of(&set, id).clone();
        let testcases::case::Attributes::Resource(resource) = &mut run.request.attributes else {
            unreachable!()
        };
        resource.namespace = namespace.to_string();
        let (decision, _) = review(&server, &run, &perform);
        assert_eq!(decision["type"], want, "{id} in {namespace}: {decision}");
    }
}

/// A forbid that reads the namespace entity through an `if` is looked up as well: the Namespace has metadata, so the
/// forbid applies to a create in e2e-ns (whose object has the label the test of the `if` reads, so that the
/// condition is no error), and the broad permit beside it does not allow.
#[test]
fn a_namespace_read_under_an_if_is_looked_up() {
    cvc5::require_cvc5();
    let set = set("names");
    let apiserver = ApiServer::start(BTreeMap::from([("e2e-ns".to_string(), json!({}))]), false);
    let server = start(&set, Some(&apiserver));
    let run = run_of(
        &set,
        "names-a-forbid-on-the-namespace-under-an-if-is-a-condition-of-a-write",
    );
    let perform: Perform = serde_json::from_value(json!({
        "body": {"apiVersion": "v1", "kind": "ConfigMap", "metadata": {"name": "nw-5", "labels": {"k": "v"}}}
    }))
    .unwrap();
    let (decision, _) = review(&server, run, &perform);
    assert_eq!(decision["type"], "NoOpinion", "{decision}");
    assert!(
        decision["noOpinion"].get("evaluationError").is_none(),
        "{decision}"
    );
}

/// Without `KUBECONFIG` the webhook takes no credential of its environment: a `~/.kube/config` that reaches a
/// stand-in serving the Namespace is not used, and the review is the failure decision.
#[test]
fn without_kubeconfig_no_ambient_credential_is_taken() {
    cvc5::require_cvc5();
    let set = set("namespace");
    let run = run_of(&set, LABELLED_CREATE);
    let labelled = &run.allowed[0];
    let apiserver = ApiServer::start(namespaces(labelled), false);
    let home = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("home-{}", std::process::id()));
    std::fs::create_dir_all(home.join(".kube")).unwrap();
    std::fs::copy(&apiserver.kubeconfig, home.join(".kube/config")).unwrap();
    let server = Server::start_with(
        &set.schema_file,
        &set.policy_file,
        &[("HOME", home.to_str().unwrap())],
    );
    let (decision, _) = review(&server, run, labelled);
    assert_eq!(decision["type"], "NoOpinion", "{decision}");
    let got = decision["noOpinion"]["evaluationError"].as_str().unwrap();
    assert!(got.contains("no credential"), "{got}");
}
