//! Every body of the case files that is a write of a case with a conditional `cedar` decision, through
//! `/conditionsreview`: the `cedar` conditions the webhook answers for the SubjectAccessReview of the write,
//! evaluated on the object of the write (and, for an update or a delete, on the object its setup created; a patch is
//! an update with the object after the patch, as the API server reviews it). The
//! decision must agree with the list the body is in:
//!
//! - `allowed`, and no authorizer behind the webhook decides (`on_kind` unset): Allow;
//! - `denied`: not Allow;
//! - `allowed` with `on_kind` (RBAC allows when the webhook abstains): not Deny.

use std::path::Path;

use kca_symcc::cvc5;
use serde_json::{json, Value};
use testcases::case::{case_files, load_files, Outcome, Perform, Run, Step};
use testcases::sar::{self, Decision};

use crate::support::server;

const TESTFILES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/testfiles");

/// The number of such bodies.
const REVIEWED_BODIES: usize = 21;

/// The object a step names: the body of the setup step that created an object of that name.
fn stored_object(perform: &Perform, step: &Step) -> Option<Value> {
    let name = step.name.as_deref()?;
    perform
        .setup
        .iter()
        .rev()
        .filter(|s| s.resource == step.resource && s.body.is_some())
        .find(|s| s.body.as_ref().unwrap()["metadata"]["name"] == name)
        .and_then(|s| s.body.clone())
}

/// RFC 7386 JSON merge patch of `target` by `patch`, as the kind suite sends a patch.
fn merge_patch(target: &mut Value, patch: &Value) {
    let Value::Object(fields) = patch else {
        *target = patch.clone();
        return;
    };
    if !target.is_object() {
        *target = json!({});
    }
    let object = target.as_object_mut().unwrap();
    for (key, value) in fields {
        if value.is_null() {
            object.remove(key);
        } else {
            merge_patch(object.entry(key.clone()).or_insert(Value::Null), value);
        }
    }
}

fn conditions_review(
    uid: &str,
    run: &Run,
    perform: &Perform,
    step: &Step,
    decision: &Value,
) -> Value {
    // The API server reviews a patch as an UPDATE, with the object after the patch.
    let patch = step.verb.as_str() == "patch";
    let operation = match patch {
        true => "UPDATE".to_string(),
        false => step.verb.as_str().to_uppercase(),
    };
    let body = match (patch, stored_object(perform, step)) {
        (true, Some(mut stored)) => {
            merge_patch(&mut stored, step.body.as_ref().unwrap_or(&Value::Null));
            Some(stored)
        }
        _ => step.body.clone(),
    };
    let name = step
        .name
        .clone()
        .or_else(|| {
            body.as_ref()
                .and_then(|b| b["metadata"]["name"].as_str().map(str::to_string))
        })
        .unwrap_or_default();
    let (object, old_object) = match operation.as_str() {
        "CREATE" => (body, None),
        "UPDATE" => (body, stored_object(perform, step)),
        _ => (None, stored_object(perform, step)),
    };
    json!({
        "apiVersion": "authorization.k8s.io/v1alpha1",
        "kind": "AuthorizationConditionsReview",
        "request": {
            "decision": decision,
            "admissionRequest": {
                "uid": uid,
                "resource": {"group": step.group, "version": step.version, "resource": step.resource},
                "subResource": step.subresource.clone().unwrap_or_default(),
                "name": name,
                "namespace": step.namespace,
                "operation": operation,
                "userInfo": {"username": run.request.user, "groups": run.request.groups},
                "object": object,
                "oldObject": old_object,
            }
        }
    })
}

#[test]
fn the_cedar_conditions_of_each_write_are_evaluated_as_its_list_says() {
    cvc5::require_cvc5();
    let sets = load_files(&case_files(Path::new(TESTFILES)).unwrap()).unwrap();
    let mut reviewed = 0;
    let mut failures = vec![];
    for set in sets {
        let server = server::Server::start_with(&set.schema_file, &set.policy_file, &[]);
        for (case, run) in set.runnable() {
            if !matches!(run.cedar, Decision::Conditional(_)) {
                continue;
            }
            for (i, (outcome, perform)) in run.performs().enumerate() {
                let Ok(step) = run.request.step(perform) else {
                    continue;
                };
                if !["CREATE", "UPDATE", "PATCH", "DELETE"]
                    .contains(&step.verb.as_str().to_uppercase().as_str())
                {
                    continue;
                }
                reviewed += 1;
                let label = format!("{}/{} body {i}", set.name, case.id);
                let review = sar::conditional_request(run.request.spec());
                let (code, body) =
                    server.post("/authorize", &serde_json::to_string(&review).unwrap());
                assert_eq!(code, 200, "{label}: {body}");
                let answer: Value = serde_json::from_str(&body).unwrap();
                let decision = &answer["status"]["conditionalDecision"];
                let uid = format!("uid-{}-{i}", case.id);
                let (code, body) = server.post(
                    "/conditionsreview",
                    &conditions_review(&uid, run, perform, &step, decision).to_string(),
                );
                assert_eq!(code, 200, "{label}: {body}");
                let response: Value = serde_json::from_str(&body).unwrap();
                assert_eq!(response["response"]["uid"], uid);
                let got = response["response"]["decision"]["type"].as_str().unwrap();
                let fits = match (outcome, &run.on_kind) {
                    (Outcome::Allowed, None) => got == "Allow",
                    (Outcome::Denied, _) => got != "Allow",
                    (Outcome::Allowed, Some(_)) => got != "Deny",
                };
                if !fits {
                    failures.push(format!(
                        "{label}: {outcome:?}, conditions review {got}: {body}"
                    ));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert_eq!(reviewed, REVIEWED_BODIES);
}
