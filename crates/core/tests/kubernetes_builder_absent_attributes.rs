//! An empty namespace (a cluster-scoped request) leaves the `namespace` attribute of the resource absent, in
//! both phases. Policies about the absence of a namespace must see it at authorization time.
use kca_core::conditions_aware_decision::ConditionsAwareDecision;
use kca_core::decision::Decision;
use kca_core::kubernetes::{
    Attributes, ConditionsData, KubernetesAuthorizer, ResourceType, UserInfo,
};

const SCHEMA: &str = r#"
namespace k8s {
  entity User = { username: String, groups: Set<String>, uid?: String };
  action "create", "update", "delete" appliesTo { principal: [User], resource: [core::configmaps], context: {} };
  action "patch" in ["update"] appliesTo { principal: [User], resource: [core::configmaps], context: {} };
  action "deletecollection" in ["delete"] appliesTo { principal: [User], resource: [core::configmaps], context: {} };
}
namespace core {
  entity configmaps = { apiGroup: String, resource: String, subresource?: String, namespace?: String, name?: String, request?: { v1?: { apiVersion?: String, x?: String } } };
}
"#;

fn configuration(policies: &[(&str, &str)]) -> KubernetesAuthorizer {
    let resource_types = vec![ResourceType {
        api_group: "".into(),
        resource: "configmaps".into(),
        subresource: "".into(),
        entity_type: "core::configmaps".into(),
    }];
    KubernetesAuthorizer::new(SCHEMA, policies, resource_types, 128).expect("authorizer")
}

fn user() -> UserInfo {
    UserInfo {
        username: "alice".into(),
        uid: String::new(),
        groups: vec![],
        ..Default::default()
    }
}

#[test]
#[ignore = "holds from the change that makes KubernetesAuthorizer real: the stub answers NoOpinion"]
fn a_request_without_a_namespace_has_no_namespace_attribute_at_authorization_time() {
    let configuration = configuration(&[
        (
            "allow",
            r#"permit (principal, action == k8s::Action::"update", resource);"#,
        ),
        (
            "no-cluster-scoped",
            r#"forbid (principal, action, resource) when { !(resource has namespace) };"#,
        ),
    ]);
    let attributes = Attributes {
        user: user(),
        verb: "update".into(),
        api_group: "".into(),
        resource: "configmaps".into(),
        subresource: "".into(),
        name: "cm".into(),
        namespace: "".into(),
        ..Default::default()
    };
    let issued = configuration.conditions_aware_authorize(&attributes);
    // the forbid is still open (the entity is partial), and it must not have been dropped as false
    assert!(
        matches!(issued, ConditionsAwareDecision::ConditionsMap(_)),
        "{issued:?}"
    );
    assert_eq!(
        configuration.evaluate_conditions(&issued, &data("")),
        Decision::Deny
    );
    let with_namespace = Attributes {
        namespace: "ns".into(),
        ..attributes
    };
    let issued = configuration.conditions_aware_authorize(&with_namespace);
    let effective = match &issued {
        ConditionsAwareDecision::Unconditional(decision) => *decision,
        map => configuration.evaluate_conditions(map, &data("ns")),
    };
    assert_eq!(effective, Decision::Allow);
}

fn data(namespace: &str) -> ConditionsData {
    ConditionsData {
        user_info: user(),
        request_kind_group: "".into(),
        request_kind_version: "v1".into(),
        request_resource_group: "".into(),
        request_resource: "configmaps".into(),
        request_sub_resource: "".into(),
        name: "cm".into(),
        namespace: namespace.into(),
        operation: "UPDATE".into(),
        object: serde_json::json!({"apiVersion": "v1", "x": "bad"}),
        old_object: serde_json::Value::Null,
    }
}

/// The conditional forbids below are decided at evaluation time; the data of a request without namespace
/// (or subresource) must not gain an empty `namespace` (`subresource`) attribute either.
#[test]
#[ignore = "holds from the change that makes KubernetesAuthorizer real: the stub answers NoOpinion"]
fn data_without_a_namespace_or_subresource_has_no_such_attribute_when_conditions_are_evaluated() {
    let configuration = configuration(&[
        (
            "allow",
            r#"permit (principal, action == k8s::Action::"update", resource);"#,
        ),
        (
            "bad-cluster-scoped",
            r#"forbid (principal, action, resource) when { !(resource has namespace) && !(resource has subresource) && resource has request && resource.request has v1 && resource.request.v1 has x && resource.request.v1.x == "bad" };"#,
        ),
    ]);
    let attributes = Attributes {
        user: user(),
        verb: "update".into(),
        api_group: "".into(),
        resource: "configmaps".into(),
        subresource: "".into(),
        name: "cm".into(),
        namespace: "".into(),
        ..Default::default()
    };
    let issued = configuration.conditions_aware_authorize(&attributes);
    assert!(
        matches!(issued, ConditionsAwareDecision::ConditionsMap(_)),
        "{issued:?}"
    );
    assert_eq!(
        configuration.evaluate_conditions(&issued, &data("")),
        Decision::Deny
    );
    let with_namespace = Attributes {
        namespace: "ns".into(),
        ..attributes
    };
    assert_eq!(
        configuration.conditions_aware_authorize(&with_namespace),
        ConditionsAwareDecision::Unconditional(Decision::Allow)
    );
}

#[test]
#[ignore = "holds from the change that makes KubernetesAuthorizer real: the stub answers NoOpinion"]
fn data_without_a_subresource_has_no_subresource_attribute_when_conditions_are_evaluated() {
    let configuration = configuration(&[
        (
            "allow",
            r#"permit (principal, action == k8s::Action::"update", resource);"#,
        ),
        (
            "bad-no-subresource",
            r#"forbid (principal, action, resource) when { !(resource has subresource) && resource has request && resource.request has v1 && resource.request.v1 has x && resource.request.v1.x == "bad" };"#,
        ),
    ]);
    let attributes = Attributes {
        user: user(),
        verb: "update".into(),
        api_group: "".into(),
        resource: "configmaps".into(),
        subresource: "".into(),
        name: "cm".into(),
        namespace: "ns".into(),
        ..Default::default()
    };
    let issued = configuration.conditions_aware_authorize(&attributes);
    assert!(
        matches!(issued, ConditionsAwareDecision::ConditionsMap(_)),
        "{issued:?}"
    );
    assert_eq!(
        configuration.evaluate_conditions(&issued, &data("ns")),
        Decision::Deny
    );
}
