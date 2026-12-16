//! The resource attributes in the shape of the schema generator: `apiGroup`, `resourceCombined`, a
//! required `name`, and `namespace` as a `k8s::Namespace` entity whose id is the namespace name. The
//! builder fills each attribute the entity type declares, so the hand-written shape (`resource`,
//! `subresource`, `namespace: String`) builds as before.

use kca_core::conditions_aware_decision::ConditionsAwareDecision;
use kca_core::decision::Decision;
use kca_core::kubernetes::{
    Attributes, ConditionsData, KubernetesAuthorizer, KubernetesEntityBuilder, ResourceType,
    UserInfo,
};
use serde_json::{json, Value};

const SCHEMA: &str = r#"
namespace meta { type Extra = {}; }
namespace k8s {
  entity Namespace = { "name": __cedar::String };
  entity User = { "username": String, "groups": Set<String>, "uid"?: String, "extra": meta::Extra };
  entity ServiceAccount = { "username": String, "groups": Set<String>, "uid"?: String, "extra": meta::Extra,
                            "serviceAccountNamespace": String, "serviceAccountName": String };
  entity Node = { "username": String, "groups": Set<String>, "uid"?: String, "extra": meta::Extra, "nodeName": String };
  action "create", "update", "delete" appliesTo {
    principal: [User, ServiceAccount, Node],
    resource: [core::configmaps, core::pods_status, core::nodes],
    context: {}
  };
}
@apiGroup("")
namespace core {
  type VersionedConfigMap = { "apiVersion": __cedar::String, "kind": __cedar::String, "v1"?: { "data"?: { "a"?: String } } };
  entity configmaps = {
    "apiGroup": __cedar::String, "name": __cedar::String, "namespace": k8s::Namespace,
    "resourceCombined": __cedar::String, "request"?: VersionedConfigMap, "stored"?: VersionedConfigMap
  };
  entity pods_status = {
    "apiGroup": __cedar::String, "name": __cedar::String, "namespace": k8s::Namespace, "resourceCombined": __cedar::String
  };
  entity nodes = { "apiGroup": __cedar::String, "name": __cedar::String, "resourceCombined": __cedar::String };
}
"#;

fn resource_types() -> Vec<ResourceType> {
    let resource_type = |resource: &str, subresource: &str, entity_type: &str| ResourceType {
        api_group: "".into(),
        resource: resource.into(),
        subresource: subresource.into(),
        entity_type: entity_type.into(),
    };
    vec![
        resource_type("configmaps", "", "core::configmaps"),
        resource_type("pods", "status", "core::pods_status"),
        resource_type("nodes", "", "core::nodes"),
    ]
}

fn authorizer_of(schema: &str, policies: &[&str]) -> Result<KubernetesAuthorizer, String> {
    let ids: Vec<String> = (0..policies.len()).map(|n| format!("p{n}")).collect();
    let pairs: Vec<(&str, &str)> = ids
        .iter()
        .map(String::as_str)
        .zip(policies.iter().copied())
        .collect();
    KubernetesAuthorizer::new(schema, &pairs, resource_types(), 128)
}

fn authorizer(policies: &[&str]) -> KubernetesAuthorizer {
    authorizer_of(SCHEMA, policies).expect("authorizer")
}

fn attributes(
    verb: &str,
    resource: &str,
    subresource: &str,
    namespace: &str,
    name: &str,
) -> Attributes {
    Attributes {
        user: UserInfo {
            username: "alice".into(),
            groups: vec![],
            ..Default::default()
        },
        verb: verb.into(),
        resource: resource.into(),
        subresource: subresource.into(),
        namespace: namespace.into(),
        name: name.into(),
        api_version: "v1".into(),
        ..Default::default()
    }
}

fn decide(authorizer: &KubernetesAuthorizer, attributes: &Attributes) -> Decision {
    match authorizer.conditions_aware_authorize(attributes) {
        ConditionsAwareDecision::Unconditional(decision) => decision,
        other => panic!("expected an unconditional answer, got {other:?}"),
    }
}

/// The natural way to write the supersecret forbid of the earlier table: the namespace entity's id is
/// the namespace name, so the literal uid matches.
#[test]
fn a_forbid_on_a_literal_namespace_uid_applies() {
    let authorizer = authorizer(&[
        r#"permit (principal, action == k8s::Action::"update", resource is core::configmaps);"#,
        r#"forbid (principal, action, resource is core::configmaps) when { resource.namespace == k8s::Namespace::"supersecret" };"#,
    ]);
    assert_eq!(
        decide(
            &authorizer,
            &attributes("update", "configmaps", "", "supersecret", "cm")
        ),
        Decision::Deny
    );
    assert_eq!(
        decide(
            &authorizer,
            &attributes("update", "configmaps", "", "default", "cm")
        ),
        Decision::Allow
    );
}

#[test]
fn the_namespace_name_resource_combined_and_api_group_are_shown() {
    let authorizer = authorizer(&[
        r#"permit (principal, action == k8s::Action::"update", resource is core::pods_status) when {
            resource.namespace.name == "default" && resource.resourceCombined == "pods/status" &&
            resource.apiGroup == "" && resource.name == "p" };"#,
        r#"permit (principal, action == k8s::Action::"update", resource is core::nodes) when {
            resource.resourceCombined == "nodes" && resource.name == "n1" };"#,
    ]);
    assert_eq!(
        decide(
            &authorizer,
            &attributes("update", "pods", "status", "default", "p")
        ),
        Decision::Allow
    );
    assert_eq!(
        decide(
            &authorizer,
            &attributes("update", "pods", "status", "other", "p")
        ),
        Decision::NoOpinion
    );
    assert_eq!(
        decide(&authorizer, &attributes("update", "nodes", "", "", "n1")),
        Decision::Allow
    );
    // a cluster-scoped type given a namespace does not build: Deny
    assert_eq!(
        decide(
            &authorizer,
            &attributes("update", "nodes", "", "default", "n1")
        ),
        Decision::Deny
    );
}

/// A required `name` is unknown at authorization for a create, and at admission it is the object's
/// name, or `""` with `generateName`.
#[test]
fn a_required_name_is_the_objects_or_empty_at_admission() {
    let authorizer = authorizer(&[
        r#"permit (principal, action == k8s::Action::"create", resource is core::configmaps) when { resource.name == "" };"#,
    ]);
    let create = attributes("create", "configmaps", "", "default", "");
    let issued = authorizer.conditions_aware_authorize(&create);
    assert!(!issued.is_unconditional(), "{issued:?}");
    let data = |metadata: Value| ConditionsData {
        user_info: create.user.clone(),
        request_kind_version: "v1".into(),
        request_resource: "configmaps".into(),
        namespace: "default".into(),
        operation: "CREATE".into(),
        object: json!({"apiVersion": "v1", "kind": "ConfigMap", "metadata": metadata}),
        ..Default::default()
    };
    assert_eq!(
        authorizer.evaluate_conditions(&issued, &data(json!({"generateName": "cm-"}))),
        Decision::Allow
    );
    assert_eq!(
        authorizer.evaluate_conditions(&issued, &data(json!({"name": "cm"}))),
        Decision::NoOpinion
    );
}

/// The namespace object is in neither review: a schema that would show it is refused at start, since an
/// unfilled attribute would make a `has` guard on it silently false.
#[test]
fn a_schema_that_would_show_the_namespace_object_is_refused() {
    let with_metadata = SCHEMA.replace(
        r#"entity Namespace = { "name": __cedar::String };"#,
        r#"entity Namespace = { "name": __cedar::String, "metadata"?: { "labels"?: { "team"?: String } } };"#,
    );
    let error = KubernetesEntityBuilder::new(&with_metadata, resource_types())
        .err()
        .expect("refused");
    assert!(
        error.0.contains("namespace type k8s::Namespace"),
        "{}",
        error.0
    );
    let with_namespace_metadata = SCHEMA.replace(
        r#""resourceCombined": __cedar::String, "request"?"#,
        r#""resourceCombined": __cedar::String, "namespaceMetadata"?: { "labels"?: { "team"?: String } }, "request"?"#,
    );
    let error = KubernetesEntityBuilder::new(&with_namespace_metadata, resource_types())
        .err()
        .expect("refused");
    assert!(error.0.contains("namespaceMetadata"), "{}", error.0);
    assert!(KubernetesEntityBuilder::new(SCHEMA, resource_types()).is_ok());
}
