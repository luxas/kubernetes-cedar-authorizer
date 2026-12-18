//! Every case of the case files that is a real write with a conditional answer, through `/conditionsreview`: the
//! `cedar` conditions the webhook answers for the SubjectAccessReview of the write, evaluated on the object of the
//! write (and, for an update or a delete, on the object its setup created). The decision must agree with the
//! outcome the case records for the API server:
//!
//! - `allowed`, and no authorizer behind the webhook decides (`on_kind` unset): Allow;
//! - `forbidden`: not Allow;
//! - `allowed` with `on_kind` (RBAC allows when the webhook abstains): not Deny.

use std::path::{Path, PathBuf};

use kca_cases::case::{case_files, load_files, Case, Outcome, Step, NAMESPACE};
use kca_cases::sar::{self, Answer, Kind};
use kca_symcc::cvc5;
use serde_json::{json, Value};

use crate::support::server;

const TESTFILES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/testfiles");

/// The number of such cases: `conditional` 11, `demo` 5.
const REVIEWED_CASES: usize = 16;

/// The object a step names: its body, or the body of the setup step that created an object of that name.
fn stored_object(case: &Case, step: &Step) -> Option<Value> {
    let name = step.name.as_deref()?;
    case.setup
        .iter()
        .rev()
        .filter(|s| s.resource == step.resource && s.body.is_some())
        .find(|s| s.body.as_ref().unwrap()["metadata"]["name"] == name)
        .and_then(|s| s.body.clone())
}

fn conditions_review(case: &Case, step: &Step, decision: &Value) -> Value {
    let operation = step.verb.as_str().to_uppercase();
    let body = step.body.clone();
    let name = step
        .name
        .clone()
        .or_else(|| {
            body.as_ref()
                .and_then(|b| b["metadata"]["name"].as_str().map(str::to_string))
        })
        .unwrap_or_default();
    let namespace = match step.cluster_scoped {
        true => String::new(),
        false => step.namespace.clone().unwrap_or_else(|| NAMESPACE.into()),
    };
    let (object, old_object) = match operation.as_str() {
        "CREATE" => (body, None),
        "UPDATE" => (body, stored_object(case, step)),
        _ => (None, stored_object(case, step)),
    };
    json!({
        "apiVersion": "authorization.k8s.io/v1alpha1",
        "kind": "AuthorizationConditionsReview",
        "request": {
            "decision": decision,
            "admissionRequest": {
                "uid": format!("uid-{}", case.id),
                "resource": {"group": step.group, "version": step.version, "resource": step.resource},
                "subResource": step.subresource.clone().unwrap_or_default(),
                "name": name,
                "namespace": namespace,
                "operation": operation,
                "userInfo": {"username": case.user, "groups": case.groups},
                "object": object,
                "oldObject": old_object,
            }
        }
    })
}

#[test]
fn the_cedar_conditions_of_each_write_are_evaluated_as_its_outcome_says() {
    cvc5::require_cvc5();
    let sets = load_files(&case_files(Path::new(TESTFILES)).unwrap()).unwrap();
    let mut reviewed = 0;
    let mut failures = vec![];
    for set in sets {
        let schema = set
            .schema_file
            .clone()
            .unwrap_or_else(|| PathBuf::from(server::SCHEMA));
        let server = server::Server::start_with(&schema, &set.policy_file, &[]);
        for case in set.runnable() {
            let (Some(step), Some(outcome)) = (&case.request, case.outcome) else {
                continue;
            };
            if case.answer.as_ref().map(|a| a.kind) != Some(Kind::Conditional) {
                continue;
            }
            reviewed += 1;
            let review = sar::conditional_request(case.spec());
            let (code, body) = server.post("/authorize", &serde_json::to_string(&review).unwrap());
            assert_eq!(code, 200, "{}/{}: {body}", set.name, case.id);
            let (_, answer) = Answer::decode_review(&body).unwrap();
            let decision = serde_json::to_value(answer.conditional_decision.unwrap()).unwrap();
            let (code, body) = server.post(
                "/conditionsreview",
                &conditions_review(case, step, &decision).to_string(),
            );
            assert_eq!(code, 200, "{}/{}: {body}", set.name, case.id);
            let response: Value = serde_json::from_str(&body).unwrap();
            assert_eq!(response["response"]["uid"], format!("uid-{}", case.id));
            let got = response["response"]["decision"]["type"].as_str().unwrap();
            let fits = match (outcome, case.on_kind) {
                (Outcome::Allowed, None) => got == "Allow",
                (Outcome::Forbidden, _) => got != "Allow",
                (Outcome::Allowed, Some(_)) => got != "Deny",
            };
            if !fits {
                failures.push(format!(
                    "{}/{}: outcome {outcome:?}, conditions review {got}: {body}",
                    set.name, case.id
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert_eq!(reviewed, REVIEWED_CASES);
}
