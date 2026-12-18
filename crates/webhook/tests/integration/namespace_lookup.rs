//! The webhook's Namespace lookup at `/conditionsreview`, against a stand-in for the API server: the label of the
//! looked-up Namespace decides; a 404, a lookup that times out, and a webhook without `KUBECONFIG` give the failure
//! decision. The case is the labelled create of `namespace.yaml`.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::{Duration, Instant};

use kca_cases::case::{case_files, load_files};
use kca_cases::sar::{self, Answer};
use kca_symcc::cvc5;
use serde_json::{json, Value};

use crate::conditions_review_cases::{conditions_review, namespaces};
use crate::support::apiserver::ApiServer;
use crate::support::server::Server;

const TESTFILES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/testfiles");

/// The decision of the conditions review of the labelled create, and how long the review took.
fn review(server: &Server) -> (Value, Duration) {
    let sets = load_files(&case_files(Path::new(TESTFILES)).unwrap()).unwrap();
    let set = sets.iter().find(|s| s.name == "namespace").unwrap();
    let case = set
        .cases
        .iter()
        .find(|c| c.id == "namespace-a-create-in-a-labelled-namespace-is-allowed")
        .unwrap();
    let request = serde_json::to_string(&sar::conditional_request(case.spec())).unwrap();
    let (code, body) = server.post("/authorize", &request);
    assert_eq!(code, 200, "{body}");
    let (_, answer) = Answer::decode_review(&body).unwrap();
    let decision = serde_json::to_value(answer.conditional_decision.unwrap()).unwrap();
    let review = conditions_review(case, case.request.as_ref().unwrap(), &decision);
    let start = Instant::now();
    let (code, body) = server.post("/conditionsreview", &review.to_string());
    let took = start.elapsed();
    assert_eq!(code, 200, "{body}");
    let response: Value = serde_json::from_str(&body).unwrap();
    (response["response"]["decision"].clone(), took)
}

fn start(apiserver: Option<&ApiServer>) -> Server {
    let sets = load_files(&case_files(Path::new(TESTFILES)).unwrap()).unwrap();
    let set = sets.iter().find(|s| s.name == "namespace").unwrap();
    let kubeconfig = apiserver.map(|a| a.kubeconfig.to_str().unwrap().to_string());
    let env: Vec<(&str, &str)> = kubeconfig
        .iter()
        .map(|k| ("KUBECONFIG", k.as_str()))
        .collect();
    Server::start_with(set.schema_file.as_ref().unwrap(), &set.policy_file, &env)
}

#[test]
fn the_looked_up_namespace_decides() {
    cvc5::require_cvc5();
    let sets = load_files(&case_files(Path::new(TESTFILES)).unwrap()).unwrap();
    let all = namespaces(sets.iter().flat_map(|s| &s.cases));
    let mut unlabelled = all.clone();
    unlabelled.insert("e2e-labelled".to_string(), json!({}));
    for (namespaces, want) in [(all, "Allow"), (unlabelled, "NoOpinion")] {
        let apiserver = ApiServer::start(namespaces, false);
        let (decision, _) = review(&start(Some(&apiserver)));
        assert_eq!(decision["type"], want, "{decision}");
        assert!(
            decision["noOpinion"].get("evaluationError").is_none(),
            "{decision}"
        );
    }
}

/// A 404, a lookup that does not answer, a 403 (the webhook's RBAC is missing), a 500, and no credential: the failure
/// decision, NoOpinion with the error. The lookup that does not answer ends at the webhook's timeout of 2s, below the
/// 3s of the local flow's review.
#[test]
fn a_failed_lookup_is_the_failure_decision() {
    cvc5::require_cvc5();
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
        let (decision, took) = review(&start(apiserver));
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

/// Without `KUBECONFIG` the webhook takes no credential of its environment: a `~/.kube/config` that reaches a
/// stand-in serving the Namespace is not used, and the review is the failure decision.
#[test]
fn without_kubeconfig_no_ambient_credential_is_taken() {
    cvc5::require_cvc5();
    let sets = load_files(&case_files(Path::new(TESTFILES)).unwrap()).unwrap();
    let apiserver = ApiServer::start(namespaces(sets.iter().flat_map(|s| &s.cases)), false);
    let home = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("home-{}", std::process::id()));
    std::fs::create_dir_all(home.join(".kube")).unwrap();
    std::fs::copy(&apiserver.kubeconfig, home.join(".kube/config")).unwrap();
    let set = sets.iter().find(|s| s.name == "namespace").unwrap();
    let server = Server::start_with(
        set.schema_file.as_ref().unwrap(),
        &set.policy_file,
        &[("HOME", home.to_str().unwrap())],
    );
    let (decision, _) = review(&server);
    assert_eq!(decision["type"], "NoOpinion", "{decision}");
    let got = decision["noOpinion"]["evaluationError"].as_str().unwrap();
    assert!(got.contains("no credential"), "{got}");
}
