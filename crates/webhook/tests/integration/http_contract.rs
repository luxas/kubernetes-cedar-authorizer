//! Integration tests of the HTTP contract of the real binary, as the API server and the kubelet use it: the
//! probes, and the SubjectAccessReview request and response shape. Starts the binary over TLS (see
//! `support/server.rs`).

use crate::support::sar::{SubjectAccessReview, API_VERSION, KIND};
use crate::support::server;
use k8s_openapi::api::authorization::v1::{ResourceAttributes, SubjectAccessReviewSpec};
use kubernetes_cedar_authorizer::cvc5;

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
fn a_body_that_is_not_json_is_a_bad_request() {
    let server = server::Server::start(&[]);
    let (code, _) = server.post("/authorize", "this is not json");
    // the axum `Json` extractor answers a syntax error with 400
    assert_eq!(code, 400);
}

#[test]
fn a_review_gets_a_review_back() {
    cvc5::require_cvc5();
    let server = server::Server::start(&[]);
    let spec = SubjectAccessReviewSpec {
        user: Some("superadmin".into()),
        resource_attributes: Some(ResourceAttributes {
            verb: Some("get".into()),
            version: Some("v1".into()),
            resource: Some("pods".into()),
            ..Default::default()
        }),
        ..Default::default()
    };
    let review = SubjectAccessReview::request(spec.clone());
    let (code, body) = server.post("/authorize", &serde_json::to_string(&review).unwrap());
    assert_eq!(code, 200, "{body}");
    let answer: SubjectAccessReview =
        serde_json::from_str(&body).unwrap_or_else(|e| panic!("{e}: {body}"));
    assert_eq!(answer.api_version, API_VERSION);
    assert_eq!(answer.kind, KIND);
    assert_eq!(answer.spec, spec, "the spec is echoed");
    assert!(answer.status.is_some(), "the answer has a status: {body}");
}

#[test]
fn a_conditional_answer_has_a_conditions_chain_array() {
    cvc5::require_cvc5();
    let server = server::Server::start(&[]);
    let spec = SubjectAccessReviewSpec {
        user: Some("system:serviceaccount:foo:bar".into()),
        resource_attributes: Some(ResourceAttributes {
            verb: Some("create".into()),
            version: Some("v1".into()),
            resource: Some("pods".into()),
            namespace: Some("foo".into()),
            ..Default::default()
        }),
        ..Default::default()
    };
    let review = SubjectAccessReview::request(spec);
    let (code, body) = server.post("/authorize", &serde_json::to_string(&review).unwrap());
    assert_eq!(code, 200, "{body}");
    let answer: SubjectAccessReview =
        serde_json::from_str(&body).unwrap_or_else(|e| panic!("{e}: {body}"));
    let status = answer.status.unwrap_or_else(|| panic!("no status: {body}"));
    assert!(!status.allowed, "{body}");
    let chain = status
        .conditions_chain
        .unwrap_or_else(|| panic!("no conditionsChain: {body}"));
    assert!(!chain.is_empty(), "{body}");
}
