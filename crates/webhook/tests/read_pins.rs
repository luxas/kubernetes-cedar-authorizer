//! Reads (`get`, `list`, `watch`), the verb `*` and non-resource requests are answered NoOpinion by this
//! version of the webhook, even when a policy would allow them: the authorizer decides writes only.

mod common;

use serde_json::{json, Value};

const POLICIES: &str = r#"
permit(principal is k8s::User, action, resource is core::configmaps) when { principal.username == "e2e-reader" };
"#;

fn status(service: &kubernetes_cedar_authorizer::service::Service, spec: Value) -> Value {
    let body = json!({"apiVersion": "authorization.k8s.io/v1", "kind": "SubjectAccessReview", "spec": spec});
    let reply = service.authorize(&serde_json::to_vec(&body).unwrap());
    assert_eq!(reply.status, 200);
    serde_json::from_slice::<Value>(&reply.body).unwrap()["status"].clone()
}

fn resource_spec(verb: &str) -> Value {
    json!({"user": "e2e-reader", "resourceAttributes": {"verb": verb, "version": "v1", "resource": "configmaps", "namespace": "ns", "name": "cm"}})
}

#[test]
fn reads_and_the_star_verb_are_no_opinion() {
    let service = common::service_with(POLICIES, false);
    // control: the same policy allows a write
    assert_eq!(status(&service, resource_spec("delete"))["allowed"], true);
    for verb in ["get", "list", "watch", "*"] {
        let status = status(&service, resource_spec(verb));
        assert_eq!(status["allowed"], false, "{verb}: {status}");
        assert!(status["denied"].is_null(), "{verb}: {status}");
        assert!(status["conditionalDecision"].is_null(), "{verb}: {status}");
    }
}

#[test]
fn non_resource_requests_are_no_opinion() {
    let service = common::service_with(POLICIES, false);
    let status = status(
        &service,
        json!({"user": "e2e-reader", "nonResourceAttributes": {"verb": "get", "path": "/healthz"}}),
    );
    assert_eq!(status, json!({"allowed": false}));
}
