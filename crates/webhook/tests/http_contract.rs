//! The HTTP contract of the real binary, as the API server and the kubelet use it: the probes, and the
//! SubjectAccessReview request and response shape. Starts the binary over TLS (see `support/server.rs`).

#[path = "support/cvc5.rs"]
mod cvc5;
#[path = "support/server.rs"]
mod server;

use serde_json::{json, Value};

#[test]
fn healthz_answers_200() {
    let server = server::Server::start(&[]);
    assert_eq!(server.get("/healthz").0, 200);
}

#[test]
fn readyz_answers_200() {
    let server = server::Server::start(&[]);
    assert_eq!(server.get("/readyz").0, 200);
}

#[test]
fn a_body_that_is_not_json_is_a_client_error() {
    let server = server::Server::start(&[]);
    let (code, _) = server.post("/authorize", "this is not json");
    assert!((400..500).contains(&code), "HTTP {code}");
}

#[test]
fn a_review_gets_a_review_back() {
    cvc5::require_cvc5();
    let server = server::Server::start(&[]);
    let body = json!({
        "apiVersion": "authorization.k8s.io/v1",
        "kind": "SubjectAccessReview",
        "spec": {"user": "superadmin", "resourceAttributes": {"verb": "get", "version": "v1", "resource": "pods"}}
    });
    let (code, answer) = server.post("/authorize", &body.to_string());
    assert_eq!(code, 200, "{answer}");
    let answer: Value = serde_json::from_str(&answer).unwrap();
    assert_eq!(answer["apiVersion"], "authorization.k8s.io/v1");
    assert_eq!(answer["kind"], "SubjectAccessReview");
    assert!(answer["status"]["allowed"].is_boolean());
}

#[test]
fn a_conditions_review_is_routed_to_the_conditions_handler() {
    let server = server::Server::start(&[]);
    let body = json!({
        "apiVersion": "authorization.k8s.io/v1alpha1",
        "kind": "AuthorizationConditionsReview",
        "request": {
            "decision": {"type": "Deny", "deny": {}},
            "admissionRequest": {"uid": "uid-17", "operation": "CREATE"}
        }
    });
    let (code, answer) = server.post("/conditionsreview", &body.to_string());
    assert_eq!(code, 200, "{answer}");
    let answer: Value = serde_json::from_str(&answer).unwrap();
    assert_eq!(answer["apiVersion"], "authorization.k8s.io/v1alpha1");
    assert_eq!(answer["kind"], "AuthorizationConditionsReview");
    assert_eq!(answer["response"]["uid"], "uid-17");
    // a SubjectAccessReview is not a conditions review
    let sar = json!({"apiVersion": "authorization.k8s.io/v1", "kind": "SubjectAccessReview", "spec": {"user": "x"}});
    assert_eq!(server.post("/conditionsreview", &sar.to_string()).0, 400);
}

#[test]
fn the_counters_are_served_only_when_asked_for() {
    let off = server::Server::start(&[]);
    assert_eq!(off.get("/debug/counters").0, 404);
    let on = server::Server::start(&[("CEDAR_DEBUG_COUNTERS", "1")]);
    assert_eq!(on.get("/debug/counters").0, 200);
}
