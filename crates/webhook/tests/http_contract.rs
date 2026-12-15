//! Integration tests of the HTTP contract of the real binary, as the API server and the kubelet use it: the
//! probes, and the SubjectAccessReview request and response shape. Starts the binary over TLS (see
//! `support/server.rs`).

#[path = "../src/cvc5.rs"]
mod cvc5;
#[path = "support/server.rs"]
mod server;

use k8s_openapi::api::authorization::v1::{ResourceAttributes, SubjectAccessReviewSpec};
use kubernetes_cedar_authorizer::k8s_authorizer::SubjectAccessReview;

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
    let review = SubjectAccessReview {
        spec: SubjectAccessReviewSpec {
            user: Some("superadmin".into()),
            resource_attributes: Some(ResourceAttributes {
                verb: Some("get".into()),
                version: Some("v1".into()),
                resource: Some("pods".into()),
                ..Default::default()
            }),
            ..Default::default()
        },
        ..Default::default()
    };
    let (code, answer) = server.post("/authorize", &serde_json::to_string(&review).unwrap());
    assert_eq!(code, 200, "{answer}");
    // the apiVersion and kind are part of the contract, but the typed answer does not keep them
    let raw: serde_json::Value = serde_json::from_str(&answer).unwrap();
    assert_eq!(raw["apiVersion"], "authorization.k8s.io/v1");
    assert_eq!(raw["kind"], "SubjectAccessReview");
    // the typed decode shares the server's serde code, so the wire names are checked on the raw JSON
    assert!(raw["status"]["allowed"].is_boolean(), "{raw}");
    let answer: SubjectAccessReview = serde_json::from_str(&answer).unwrap();
    assert_eq!(answer.spec, review.spec, "the spec is echoed");
    assert!(answer.status.is_some(), "the answer has a status");
}

#[test]
fn a_conditional_answer_has_a_conditions_chain_array() {
    cvc5::require_cvc5();
    let server = server::Server::start(&[]);
    let review = SubjectAccessReview {
        spec: SubjectAccessReviewSpec {
            user: Some("system:serviceaccount:foo:bar".into()),
            resource_attributes: Some(ResourceAttributes {
                verb: Some("create".into()),
                version: Some("v1".into()),
                resource: Some("pods".into()),
                namespace: Some("foo".into()),
                ..Default::default()
            }),
            ..Default::default()
        },
        ..Default::default()
    };
    let (code, answer) = server.post("/authorize", &serde_json::to_string(&review).unwrap());
    assert_eq!(code, 200, "{answer}");
    let raw: serde_json::Value = serde_json::from_str(&answer).unwrap();
    assert!(raw["status"]["allowed"].is_boolean(), "{raw}");
    assert!(raw["status"]["conditionsChain"].is_array(), "{raw}");
}
