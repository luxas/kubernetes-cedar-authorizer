//! Objects in the shape the schema generator gives them: nested objects are entity types, maps are
//! entity types with tags, and the per-version record of `request` and `stored` carries the object's
//! `apiVersion`, `kind` and `metadata` beside the versions.
//!
//! - Child entities of equal content are the same entity, so `==` compares content.
//! - A map value that does not fit its tag type is an error, never a dropped key.
//! - An absent required map or set is the empty one; an absent required scalar is an error.
//! - The version never denies on its own. The version of a SubjectAccessReview does not enter the
//!   authorization of a write: a decision no policy makes depend on the object is the same for every
//!   version, including `*` and `""`. At admission, an object in a version the schema does not declare
//!   has no typed version (`has request.v1` is false), and its `apiVersion`, `kind` and `metadata` are
//!   shown as in any version.
//!
//! An object that cannot be shown fails closed: a permit's condition on it never allows (NoOpinion),
//! and a forbid that may apply denies.

use kca_core::conditions_aware_decision::ConditionsAwareDecision;
use kca_core::decision::Decision;
use kca_core::kubernetes::{
    Attributes, ConditionsData, KubernetesAuthorizer, ResourceType, UserInfo,
};
use serde_json::{json, Value};

const SCHEMA: &str = r#"
namespace meta {
  type Extra = {};
  entity StringToStringMap = { "keys": Set<__cedar::String> } tags __cedar::String;
  entity StringToStringSetMap = { "keys": Set<__cedar::String> } tags Set<__cedar::String>;
  entity V1ObjectMeta = {
    "annotations": StringToStringMap,
    "creationTimestamp"?: __cedar::String,
    "finalizers": Set<__cedar::String>,
    "labels": StringToStringMap,
    "name"?: __cedar::String,
    "resourceVersion"?: __cedar::String,
    "uid": __cedar::String
  };
}
namespace k8s {
  entity User = { "username": String, "groups": Set<String>, "uid"?: String, "extra": meta::Extra };
  entity ServiceAccount = { "username": String, "groups": Set<String>, "uid"?: String, "extra": meta::Extra,
                            "serviceAccountNamespace": String, "serviceAccountName": String };
  entity Node = { "username": String, "groups": Set<String>, "uid"?: String, "extra": meta::Extra, "nodeName": String };
  action "create", "update", "delete" appliesTo {
    principal: [User, ServiceAccount, Node], resource: [core::configmaps, core::pods], context: {}
  };
}
@apiGroup("")
namespace core {
  type VersionedConfigMap = {
    "apiVersion": __cedar::String, "kind": __cedar::String, "metadata": meta::V1ObjectMeta, "v1"?: V1ConfigMap
  };
  entity V1ConfigMap = { "data"?: meta::StringToStringMap, "binaryData"?: meta::StringToStringSetMap };
  type VersionedPod = {
    "apiVersion": __cedar::String, "kind": __cedar::String, "metadata": meta::V1ObjectMeta, "v1"?: V1Pod
  };
  entity V1Pod = { "spec"?: V1PodSpec };
  entity V1PodSpec = { "containers": Set<V1Container>, "nodeName"?: __cedar::String };
  entity V1Container = { "image"?: __cedar::String, "name": __cedar::String };
  entity configmaps = {
    "apiGroup": String, "resource": String, "subresource"?: String, "namespace"?: String, "name"?: String,
    "request"?: VersionedConfigMap, "stored"?: VersionedConfigMap
  };
  entity pods = {
    "apiGroup": String, "resource": String, "subresource"?: String, "namespace"?: String, "name"?: String,
    "request"?: VersionedPod, "stored"?: VersionedPod
  };
}
"#;

fn authorizer(policies: &[&str]) -> KubernetesAuthorizer {
    authorizer_of(SCHEMA, policies)
}

fn authorizer_of(schema: &str, policies: &[&str]) -> KubernetesAuthorizer {
    let ids: Vec<String> = (0..policies.len()).map(|n| format!("p{n}")).collect();
    let pairs: Vec<(&str, &str)> = ids
        .iter()
        .map(String::as_str)
        .zip(policies.iter().copied())
        .collect();
    let resource_type = |resource: &str| ResourceType {
        api_group: "".into(),
        resource: resource.into(),
        subresource: "".into(),
        entity_type: format!("core::{resource}"),
    };
    KubernetesAuthorizer::new(
        schema,
        &pairs,
        vec![resource_type("configmaps"), resource_type("pods")],
        128,
    )
    .expect("authorizer")
}

fn alice() -> UserInfo {
    UserInfo {
        username: "alice".into(),
        uid: "u-1".into(),
        groups: vec!["dev".into()],
        ..Default::default()
    }
}

fn attributes(verb: &str, resource: &str, version: &str) -> Attributes {
    Attributes {
        user: alice(),
        verb: verb.into(),
        resource: resource.into(),
        name: "x".into(),
        namespace: "default".into(),
        api_version: version.into(),
        ..Default::default()
    }
}

fn metadata(labels: Value) -> Value {
    json!({"name": "x", "uid": "1", "labels": labels})
}

fn configmap(version: &str, labels: Value, data: Value) -> Value {
    json!({"apiVersion": version, "kind": "ConfigMap", "metadata": metadata(labels), "data": data})
}

fn data(
    operation: &str,
    resource: &str,
    version: &str,
    object: Value,
    old_object: Value,
) -> ConditionsData {
    ConditionsData {
        user_info: alice(),
        request_kind_version: version.into(),
        request_resource: resource.into(),
        name: "x".into(),
        namespace: "default".into(),
        operation: operation.into(),
        object,
        old_object,
        ..Default::default()
    }
}

/// Authorizes `attributes`, and evaluates a conditional answer on `conditions_data`.
fn effective(
    authorizer: &KubernetesAuthorizer,
    attributes: &Attributes,
    conditions_data: &ConditionsData,
) -> Decision {
    match authorizer.conditions_aware_authorize(attributes) {
        ConditionsAwareDecision::Unconditional(decision) => decision,
        issued => authorizer.evaluate_conditions(&issued, conditions_data),
    }
}

const OWNER_PERMIT: &str = r#"permit (principal, action == k8s::Action::"create", resource is core::configmaps) when {
    resource has request.metadata.labels &&
    resource.request.metadata.labels.hasTag("owner") &&
    resource.request.metadata.labels.getTag("owner") == principal.username };"#;

#[test]
fn a_label_policy_of_the_demo_reads_the_tags_of_the_metadata() {
    let authorizer = authorizer(&[OWNER_PERMIT]);
    let create = attributes("create", "configmaps", "v1");
    assert!(!authorizer
        .conditions_aware_authorize(&create)
        .is_unconditional());
    let with_owner = |owner: &str| {
        data(
            "CREATE",
            "configmaps",
            "v1",
            configmap("v1", json!({"owner": owner}), json!({})),
            Value::Null,
        )
    };
    assert_eq!(
        effective(&authorizer, &create, &with_owner("alice")),
        Decision::Allow
    );
    assert_eq!(
        effective(&authorizer, &create, &with_owner("bob")),
        Decision::NoOpinion
    );
    let without_labels = data(
        "CREATE",
        "configmaps",
        "v1",
        configmap("v1", Value::Null, json!({})),
        Value::Null,
    );
    assert_eq!(
        effective(&authorizer, &create, &without_labels),
        Decision::NoOpinion
    );
}

/// Two children of equal content are one entity: a forbid that compares the metadata or the data of
/// the new and the old object applies exactly when they are equal.
#[test]
fn equal_content_is_the_same_entity() {
    let authorizer = authorizer(&[
        r#"permit (principal, action == k8s::Action::"update", resource is core::configmaps);"#,
        r#"forbid (principal, action == k8s::Action::"update", resource is core::configmaps) when {
            resource has request && resource has stored && resource.request.metadata == resource.stored.metadata };"#,
    ]);
    let update = attributes("update", "configmaps", "v1");
    let old = configmap("v1", json!({"a": "1"}), json!({"k": "v"}));
    let same = data("UPDATE", "configmaps", "v1", old.clone(), old.clone());
    assert_eq!(effective(&authorizer, &update, &same), Decision::Deny);
    let other = data(
        "UPDATE",
        "configmaps",
        "v1",
        configmap("v1", json!({"a": "2"}), json!({"k": "v"})),
        old,
    );
    assert_eq!(effective(&authorizer, &update, &other), Decision::Allow);
}

#[test]
fn equal_data_and_equal_sets_of_entities_compare_equal() {
    let authorizer = authorizer(&[
        r#"permit (principal, action == k8s::Action::"update", resource);"#,
        r#"forbid (principal, action == k8s::Action::"update", resource is core::configmaps) when {
            resource has request.v1.data && resource has stored.v1.data && resource.request.v1.data == resource.stored.v1.data };"#,
        r#"forbid (principal, action == k8s::Action::"update", resource is core::pods) when {
            resource has request.v1.spec && resource has stored.v1.spec &&
            resource.request.v1.spec.containers == resource.stored.v1.spec.containers };"#,
    ]);
    let update = attributes("update", "configmaps", "v1");
    let cm = |value: &str| configmap("v1", json!({}), json!({"k": value}));
    let decide = |new: Value, old: Value| {
        effective(
            &authorizer,
            &update,
            &data("UPDATE", "configmaps", "v1", new, old),
        )
    };
    assert_eq!(decide(cm("v"), cm("v")), Decision::Deny);
    assert_eq!(decide(cm("v"), cm("w")), Decision::Allow);

    let update_pod = attributes("update", "pods", "v1");
    let pod = |images: &[&str]| {
        let containers: Vec<Value> = images
            .iter()
            .enumerate()
            .map(|(n, image)| json!({"name": format!("c{n}"), "image": image}))
            .collect();
        json!({"apiVersion": "v1", "kind": "Pod", "metadata": metadata(json!({})),
               "spec": {"containers": containers, "nodeName": "n1"}})
    };
    let decide_pod = |new: Value, old: Value| {
        effective(
            &authorizer,
            &update_pod,
            &data("UPDATE", "pods", "v1", new, old),
        )
    };
    assert_eq!(
        decide_pod(pod(&["a", "b"]), pod(&["a", "b"])),
        Decision::Deny
    );
    assert_eq!(
        decide_pod(pod(&["a", "b"]), pod(&["a", "c"])),
        Decision::Allow
    );
}

#[test]
fn tags_of_sets_and_the_empty_map() {
    let authorizer = authorizer(&[
        r#"permit (principal, action == k8s::Action::"create", resource is core::configmaps) when {
            resource has request.v1.binaryData && resource.request.v1.binaryData.hasTag("k") &&
            resource.request.v1.binaryData.getTag("k").contains("b") };"#,
        r#"forbid (principal, action == k8s::Action::"create", resource is core::configmaps) when {
            resource has request.metadata.labels && resource.request.metadata.labels.hasTag("blocked") };"#,
    ]);
    let create = attributes("create", "configmaps", "v1");
    let decide = |labels: Value, binary: Value| {
        let mut object = configmap("v1", labels, json!({}));
        object["binaryData"] = binary;
        effective(
            &authorizer,
            &create,
            &data("CREATE", "configmaps", "v1", object, Value::Null),
        )
    };
    assert_eq!(decide(json!({}), json!({"k": ["a", "b"]})), Decision::Allow);
    assert_eq!(decide(json!({}), json!({"k": ["a"]})), Decision::NoOpinion);
    // the empty map: present, no tag, so the forbid does not apply
    assert_eq!(decide(json!({}), json!({"k": ["b"]})), Decision::Allow);
    assert_eq!(
        decide(json!({"blocked": "yes"}), json!({"k": ["b"]})),
        Decision::Deny
    );
}

/// A label value that is not a string is an error at admission, never a dropped label: dropped, the
/// `blocked` label would make the forbid miss, and a dropped `k` would make the `!hasTag` permit allow.
#[test]
fn a_tag_value_that_does_not_fit_denies() {
    let labels = authorizer(&[
        r#"permit (principal, action == k8s::Action::"create", resource is core::configmaps);"#,
        r#"forbid (principal, action == k8s::Action::"create", resource is core::configmaps) when {
            resource has request.metadata.labels && resource.request.metadata.labels.hasTag("blocked") };"#,
    ]);
    let create = attributes("create", "configmaps", "v1");
    for value in [
        json!(5),
        json!(true),
        json!(null),
        json!({"a": "b"}),
        json!(["x"]),
    ] {
        let object = configmap("v1", json!({"blocked": value.clone()}), json!({}));
        assert_eq!(
            effective(
                &labels,
                &create,
                &data("CREATE", "configmaps", "v1", object, Value::Null)
            ),
            Decision::Deny,
            "{value}"
        );
    }
    // a set tag needs an array of strings
    let set_tags = authorizer(&[
        r#"permit (principal, action == k8s::Action::"create", resource is core::configmaps) when {
            resource has request.v1.binaryData && !resource.request.v1.binaryData.hasTag("k") };"#,
    ]);
    for value in [json!("b"), json!([1]), json!([null])] {
        let mut object = configmap("v1", json!({}), json!({}));
        object["binaryData"] = json!({"k": value.clone()});
        assert_eq!(
            effective(
                &set_tags,
                &create,
                &data("CREATE", "configmaps", "v1", object, Value::Null)
            ),
            Decision::NoOpinion,
            "{value}"
        );
    }
}

/// `labels`, `annotations` and `finalizers` are required in the schema, and an object may lack them:
/// they are the empty map and set. `uid` is a required scalar: an object without it cannot be shown,
/// and the permit (which would allow it, had the object no `blocked` label) does not allow.
#[test]
fn absent_required_maps_and_sets_are_empty_and_an_absent_scalar_denies() {
    let authorizer = authorizer(&[
        r#"permit (principal, action == k8s::Action::"create", resource is core::configmaps) unless {
            resource has request && (resource.request.metadata.labels.hasTag("blocked") ||
            resource.request.metadata.finalizers.contains("f")) };"#,
    ]);
    let create = attributes("create", "configmaps", "v1");
    let decide = |metadata: Value| {
        let object = json!({"apiVersion": "v1", "kind": "ConfigMap", "metadata": metadata});
        effective(
            &authorizer,
            &create,
            &data("CREATE", "configmaps", "v1", object, Value::Null),
        )
    };
    assert_eq!(decide(json!({"name": "x", "uid": "1"})), Decision::Allow);
    assert_eq!(
        decide(json!({"name": "x", "uid": "1", "finalizers": ["f"]})),
        Decision::NoOpinion
    );
    assert_eq!(decide(json!({"name": "x"})), Decision::NoOpinion);
}

/// The version of the SubjectAccessReview does not enter the authorization of a write: `kubectl auth
/// can-i` sends no version, and the API server passes it on as `*`.
#[test]
fn a_write_that_reads_no_object_is_decided_the_same_for_every_version() {
    let unconditional = authorizer(&[
        r#"permit (principal, action == k8s::Action::"create", resource is core::configmaps);"#,
    ]);
    let has_request = authorizer(&[
        r#"permit (principal, action == k8s::Action::"create", resource is core::configmaps) when { resource has request };"#,
    ]);
    for version in ["*", "", "v3", "v1"] {
        let create = attributes("create", "configmaps", version);
        assert_eq!(
            unconditional.conditions_aware_authorize(&create),
            ConditionsAwareDecision::Unconditional(Decision::Allow),
            "{version:?}"
        );
        assert_eq!(
            has_request.conditions_aware_authorize(&create),
            ConditionsAwareDecision::Unconditional(Decision::Allow),
            "{version:?}"
        );
    }
}

/// A policy that needs the object gets a condition for every version. At admission an object in a
/// version the schema does not declare has no typed version: a permit that needs `request.v1` does not
/// allow, and a forbid guarded by `has request.v1` does not apply. Its metadata is shown.
#[test]
fn an_object_in_an_undeclared_version_has_no_typed_version_but_its_metadata() {
    let reads_v1 = authorizer(&[
        r#"permit (principal, action == k8s::Action::"create", resource is core::configmaps) when {
            resource has request.v1.data && resource.request.v1.data.hasTag("k") };"#,
    ]);
    let create_any = attributes("create", "configmaps", "*");
    assert!(!reads_v1
        .conditions_aware_authorize(&create_any)
        .is_unconditional());
    let v1 = data(
        "CREATE",
        "configmaps",
        "v1",
        configmap("v1", json!({}), json!({"k": "v"})),
        Value::Null,
    );
    let v3 = data(
        "CREATE",
        "configmaps",
        "v3",
        configmap("v3", json!({}), json!({"k": "v"})),
        Value::Null,
    );
    assert_eq!(effective(&reads_v1, &create_any, &v1), Decision::Allow);
    assert_eq!(effective(&reads_v1, &create_any, &v3), Decision::NoOpinion);

    let with_forbid = authorizer(&[
        r#"permit (principal, action == k8s::Action::"create", resource is core::configmaps);"#,
        r#"forbid (principal, action == k8s::Action::"create", resource is core::configmaps) when {
            resource has request.v1.data && resource.request.v1.data.hasTag("bad") };"#,
    ]);
    let create_v3 = attributes("create", "configmaps", "v3");
    let bad = |version: &str| {
        data(
            "CREATE",
            "configmaps",
            version,
            configmap(version, json!({}), json!({"bad": "v"})),
            Value::Null,
        )
    };
    assert_eq!(
        effective(&with_forbid, &create_v3, &bad("v3")),
        Decision::Allow
    );
    assert_eq!(
        effective(&with_forbid, &create_v3, &bad("v1")),
        Decision::Deny
    );

    // the metadata is shown in an undeclared version too
    let reads_metadata = authorizer(&[OWNER_PERMIT]);
    let owned_v3 = data(
        "CREATE",
        "configmaps",
        "v3",
        configmap("v3", json!({"owner": "alice"}), json!({})),
        Value::Null,
    );
    assert_eq!(
        effective(&reads_metadata, &create_any, &owned_v3),
        Decision::Allow
    );
}

/// Child ids carry the type and a digest of the content, so a policy cannot rely on a literal id, and
/// the same content in another place is the same entity.
#[test]
fn the_metadata_of_request_and_stored_is_one_entity_when_equal() {
    let authorizer = authorizer(&[
        r#"permit (principal, action == k8s::Action::"update", resource is core::configmaps) when {
            resource has request && resource has stored && resource.request.metadata == resource.stored.metadata &&
            resource.request.metadata.labels == resource.stored.metadata.labels };"#,
    ]);
    let update = attributes("update", "configmaps", "v1");
    let object = configmap("v1", json!({"a": "1"}), json!({}));
    let same = data("UPDATE", "configmaps", "v1", object.clone(), object);
    assert_eq!(effective(&authorizer, &update, &same), Decision::Allow);
}
