//! Integration tests of the HTTP contract of the real binary, as the API server and the kubelet use it: the
//! probes, and the SubjectAccessReview request and response shape. Starts the binary over TLS (see
//! `support/server.rs`).

use crate::support::server;
use k8s_openapi::api::authorization::v1::{ResourceAttributes, SubjectAccessReviewSpec};
use kca_cases::sar::{self, Answer};
use kca_symcc::cvc5;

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
    let review = sar::request(spec.clone());
    let (code, body) = server.post("/authorize", &serde_json::to_string(&review).unwrap());
    assert_eq!(code, 200, "{body}");
    // the official type decodes only `apiVersion: authorization.k8s.io/v1` and `kind: SubjectAccessReview`
    let (review, _) = Answer::decode_review(&body).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(review.spec, spec, "the spec is echoed");
}

/// A conditional answer: a `ConditionsMap` in `status.conditionalDecision` for a client that handles conditions
/// (`spec.authorizationOptions`), and the decision it fails closed to, NoOpinion here, for a client that does not.
#[test]
fn a_conditional_answer_is_a_conditions_map_only_for_a_client_that_handles_it() {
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
    let body = serde_json::to_string(&sar::conditional_request(spec.clone())).unwrap();
    let (code, body) = server.post("/authorize", &body);
    assert_eq!(code, 200, "{body}");
    let (_, answer) = Answer::decode_review(&body).unwrap_or_else(|e| panic!("{e}"));
    answer
        .check_shape()
        .unwrap_or_else(|e| panic!("{e}: {body}"));
    let decision = answer
        .conditional_decision
        .unwrap_or_else(|| panic!("no conditionalDecision: {body}"));
    let map = decision
        .conditions_map()
        .unwrap_or_else(|| panic!("not a ConditionsMap: {body}"));
    assert!(!map.allow_conditions.is_empty(), "{body}");
    for c in map
        .allow_conditions
        .iter()
        .chain(&map.no_opinion_conditions)
    {
        assert!(
            c.id.starts_with("kubernetes.cedarpolicy.com/"),
            "a condition id is a domain-prefixed label key: {body}"
        );
    }

    let (code, body) = post_review(&server, spec);
    assert_eq!(code, 200, "{body}");
    let (_, answer) = Answer::decode_review(&body).unwrap_or_else(|e| panic!("{e}"));
    assert!(answer.conditional_decision.is_none(), "{body}");
    assert!(!answer.status.allowed, "{body}");
    assert_eq!(answer.status.denied, None, "{body}");
}

/// `/conditionsreview` answers the decision the conditions fail closed to, with the uid of the admission request.
#[test]
fn a_conditions_review_is_answered_with_the_failure_decision() {
    let server = server::Server::start(&[]);
    let review = |lists: serde_json::Value| {
        serde_json::json!({
            "apiVersion": "authorization.k8s.io/v1alpha1",
            "kind": "AuthorizationConditionsReview",
            "request": {
                "decision": {"type": "ConditionsMap", "conditionsMap": lists},
                "admissionRequest": {"uid": "u-1"}
            }
        })
        .to_string()
    };
    let condition =
        serde_json::json!([{"id": "kubernetes.cedarpolicy.com/policy0", "condition": "c"}]);
    for (lists, want) in [
        (
            serde_json::json!({"allowConditions": condition}),
            "NoOpinion",
        ),
        (
            serde_json::json!({"allowConditions": condition, "denyConditions": condition}),
            "Deny",
        ),
    ] {
        let (code, body) = server.post("/conditionsreview", &review(lists));
        assert_eq!(code, 200, "{body}");
        let answer: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert_eq!(answer["kind"], "AuthorizationConditionsReview", "{body}");
        assert_eq!(answer["response"]["uid"], "u-1", "{body}");
        assert_eq!(answer["response"]["decision"]["type"], want, "{body}");
    }
}

fn post_review(server: &server::Server, spec: SubjectAccessReviewSpec) -> (u16, String) {
    server.post(
        "/authorize",
        &serde_json::to_string(&sar::request(spec)).unwrap(),
    )
}

/// A request the engine cannot evaluate is answered with HTTP 500 and no review, so the API server applies
/// the `failurePolicy` of its webhook configuration.
#[test]
fn a_verb_the_schema_does_not_declare_is_a_500() {
    let server = server::Server::start(&[]);
    let (code, body) = post_review(
        &server,
        SubjectAccessReviewSpec {
            user: Some("superadmin".into()),
            resource_attributes: Some(ResourceAttributes {
                verb: Some("frobnicate".into()),
                version: Some("v1".into()),
                resource: Some("pods".into()),
                ..Default::default()
            }),
            ..Default::default()
        },
    );
    assert_eq!(code, 500, "{body}");
    assert!(body.contains("frobnicate"), "{body}");
}

#[test]
fn a_service_account_name_without_a_name_is_a_500() {
    let server = server::Server::start(&[]);
    let (code, body) = post_review(
        &server,
        SubjectAccessReviewSpec {
            user: Some("system:serviceaccount:only-a-namespace".into()),
            resource_attributes: Some(ResourceAttributes {
                verb: Some("get".into()),
                version: Some("v1".into()),
                resource: Some("pods".into()),
                ..Default::default()
            }),
            ..Default::default()
        },
    );
    assert_eq!(code, 500, "{body}");
    assert!(body.contains("system:serviceaccount:"), "{body}");
}

/// With the generated schema, a policy that reads the name or the namespace of the resource does not validate
/// when a request is evaluated against it, and the request is answered with HTTP 500.
/// `tests/testfiles/simple` has a schema of its own for that reason.
#[test]
fn a_policy_that_reads_the_name_or_the_namespace_on_the_generated_schema_is_a_500() {
    cvc5::require_cvc5();
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"));
    for (file, condition) in [
        ("reads-name.cedar", r#"resource.name == "cm-1""#),
        (
            "reads-namespace.cedar",
            r#"resource has namespace && resource.namespace.name == "e2e-ns""#,
        ),
    ] {
        let policies = dir.join(file);
        std::fs::write(
            &policies,
            format!(
                r#"permit(principal is k8s::User, action == k8s::Action::"get", resource is core::configmaps)
when {{ principal.username == "e2e-reader" && {condition} }};"#
            ),
        )
        .unwrap();
        let server =
            server::Server::start_with(std::path::Path::new(server::SCHEMA), &policies, &[]);
        let (code, body) = post_review(
            &server,
            SubjectAccessReviewSpec {
                user: Some("e2e-reader".into()),
                resource_attributes: Some(ResourceAttributes {
                    verb: Some("get".into()),
                    version: Some("v1".into()),
                    resource: Some("configmaps".into()),
                    namespace: Some("e2e-ns".into()),
                    name: Some("cm-1".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
        );
        assert_eq!(code, 500, "{file}: {body}");
    }
}
