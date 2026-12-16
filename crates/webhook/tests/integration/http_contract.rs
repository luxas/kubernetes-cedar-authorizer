//! Integration tests of the HTTP contract of the real binary, as the API server and the kubelet use it: the
//! probes, and the SubjectAccessReview request and response shape. Starts the binary over TLS (see
//! `support/server.rs`).

use crate::support::server;
use k8s_openapi::api::authorization::v1::{ResourceAttributes, SubjectAccessReviewSpec};
use kubernetes_cedar_authorizer::cvc5;
use testcases::sar::{self, Decision};

#[test]
fn healthz_answers_200() {
    let server = server::Server::start("admin-and-a-namespace-forbid", &[]);
    assert_eq!(server.get("/healthz").0, 200);
}

#[test]
fn readyz_answers_200() {
    let server = server::Server::start("admin-and-a-namespace-forbid", &[]);
    assert_eq!(server.get("/readyz").0, 200);
}

#[test]
fn a_body_that_is_not_json_is_a_bad_request() {
    let server = server::Server::start("admin-and-a-namespace-forbid", &[]);
    let (code, _) = server.post("/authorize", "this is not json");
    // the axum `Json` extractor answers a syntax error with 400
    assert_eq!(code, 400);
}

#[test]
fn a_review_gets_a_review_back() {
    cvc5::require_cvc5();
    let server = server::Server::start("admin-and-a-namespace-forbid", &[]);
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
    let review = sar::request(spec.clone());
    let (code, body) = server.post("/authorize", &serde_json::to_string(&review).unwrap());
    assert_eq!(code, 200, "{body}");
    // the official type decodes only `apiVersion: authorization.k8s.io/v1` and `kind: SubjectAccessReview`
    let (review, _) = Decision::decode_review(&body).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(review.spec, spec, "the spec is echoed");
}

#[test]
fn a_conditional_answer_has_a_conditions_chain_array() {
    cvc5::require_cvc5();
    let server = server::Server::start("serviceaccount-namespace", &[]);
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
    let review = sar::request(spec);
    let (code, body) = server.post("/authorize", &serde_json::to_string(&review).unwrap());
    assert_eq!(code, 200, "{body}");
    let (_, decision) = Decision::decode_review(&body).unwrap_or_else(|e| panic!("{e}"));
    // the parse fails on allowed: true or an empty chain next to the chain
    assert!(decision.is_conditional(), "{body}");
}

fn post_review(server: &server::Server, spec: SubjectAccessReviewSpec) -> (u16, String) {
    server.post(
        "/authorize",
        &serde_json::to_string(&sar::request(spec)).unwrap(),
    )
}

/// A residual forbid that the engine cannot read (here a Bool attribute of the object, read without a
/// comparison) is answered with HTTP 500, not read as false: a forbid read as false would let the permit allow.
#[test]
fn a_forbid_on_a_bool_attribute_of_the_object_is_a_500() {
    cvc5::require_cvc5();
    let policies = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("forbid-on-a-bool.cedar");
    std::fs::write(
        &policies,
        r#"permit(principal is k8s::User, action == k8s::Action::"create", resource is core::configmaps)
when { principal.username == "e2e-writer" };
forbid(principal is k8s::User, action == k8s::Action::"create", resource is core::configmaps)
when { resource has request.v1.immutable && resource.request.v1.immutable };"#,
    )
    .unwrap();
    let server = server::Server::start_with(std::path::Path::new(server::SCHEMA), &policies, &[]);
    let (code, body) = post_review(
        &server,
        SubjectAccessReviewSpec {
            user: Some("e2e-writer".into()),
            resource_attributes: Some(ResourceAttributes {
                verb: Some("create".into()),
                version: Some("v1".into()),
                resource: Some("configmaps".into()),
                namespace: Some("default".into()),
                ..Default::default()
            }),
            ..Default::default()
        },
    );
    assert_eq!(code, 500, "{body}");
    assert_eq!(body, "Unexpected residual form");
}

/// A residual permit whose value is true when its unknowns are ignored is still a condition, not an allow: only
/// a permit that partial evaluation satisfied allows outright.
#[test]
fn a_residual_permit_that_folds_to_true_is_conditional() {
    cvc5::require_cvc5();
    let policies = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("folds-to-true.cedar");
    std::fs::write(
        &policies,
        r#"permit(principal is k8s::User, action == k8s::Action::"create", resource is core::configmaps)
when { principal.username == "e2e-writer" &&
  ((resource has request.v1.data && resource.request.v1.data.hasTag("a")) || true) };"#,
    )
    .unwrap();
    let server = server::Server::start_with(std::path::Path::new(server::SCHEMA), &policies, &[]);
    let (code, body) = post_review(
        &server,
        SubjectAccessReviewSpec {
            user: Some("e2e-writer".into()),
            resource_attributes: Some(ResourceAttributes {
                verb: Some("create".into()),
                version: Some("v1".into()),
                resource: Some("configmaps".into()),
                namespace: Some("default".into()),
                ..Default::default()
            }),
            ..Default::default()
        },
    );
    assert_eq!(code, 200, "{body}");
    let (_, decision) = Decision::decode_review(&body).unwrap_or_else(|e| panic!("{e}"));
    assert!(decision.is_conditional(), "{body}");
    assert!(body.contains(r#"hasTag(\"a\"))) || true"#), "{body}");
}
