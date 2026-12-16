//! The builder's own answer for admission data it cannot build: `to_concrete` is `None` (and the caller
//! fails closed) for a `requestKind` version the schema does not have and for an empty version.

use kca_core::authorizer::EntityBuilder;
use kca_core::kubernetes::{ConditionsData, KubernetesEntityBuilder, ResourceType, UserInfo};
use serde_json::json;

const SCHEMA: &str = r#"
namespace meta { type Extra = { "mfa-authenticated"?: Set<String> }; }
namespace k8s {
  entity User = { "username": String, "groups": Set<String>, "uid"?: String, "extra": meta::Extra };
  entity ServiceAccount = { "username": String, "groups": Set<String>, "uid"?: String, "extra": meta::Extra,
                            "serviceAccountNamespace": String, "serviceAccountName": String };
  entity Node = { "username": String, "groups": Set<String>, "uid"?: String, "extra": meta::Extra, "nodeName": String };
  action "create", "update", "delete", "unsafe-delete-ignore-read-errors" appliesTo {
    principal: [User, ServiceAccount, Node], resource: [core::configmaps], context: {}
  };
  action "deletecollection" in ["delete"] appliesTo { principal: [User, ServiceAccount, Node], resource: [core::configmaps], context: {} };
  action "patch" in ["update"] appliesTo { principal: [User, ServiceAccount, Node], resource: [core::configmaps], context: {} };
  action "impersonate" appliesTo { principal: [User, ServiceAccount, Node], resource: [io::k8s::authentication::users], context: {} };
}
namespace core {
  type ConfigMapV1 = { "data"?: { "mode"?: String } };
  type ConfigMapV2 = { "data"?: { "mode"?: String, "level"?: Long } };
  // `""` is a version key no API version has; it is here so that an empty `requestKind` version
  // could match a key, and only the guard against an empty version stops it
  type Versioned = { "v1"?: ConfigMapV1, "v2"?: ConfigMapV2, ""?: ConfigMapV1 };
  entity configmaps = {
    "apiGroup": String, "resource": String, "subresource"?: String, "namespace"?: String, "name"?: String,
    "request"?: Versioned, "stored"?: Versioned
  };
}
namespace io::k8s::authentication { entity users = { "apiGroup": String, "resource": String, "name"?: String }; }
"#;

fn builder() -> KubernetesEntityBuilder {
    let resource_types = vec![ResourceType {
        api_group: "".into(),
        resource: "configmaps".into(),
        subresource: "".into(),
        entity_type: "core::configmaps".into(),
    }];
    KubernetesEntityBuilder::new(SCHEMA, resource_types).unwrap()
}

fn data(version: &str, object: serde_json::Value) -> ConditionsData {
    ConditionsData {
        user_info: UserInfo {
            username: "alice".into(),
            ..Default::default()
        },
        request_kind_version: version.into(),
        request_resource: "configmaps".into(),
        name: "cm".into(),
        operation: "UPDATE".into(),
        object,
        old_object: serde_json::Value::Null,
        ..Default::default()
    }
}

/// A version the schema does not declare is built without a typed version: the version alone never
/// denies.
#[test]
fn a_version_the_schema_does_not_have_is_built_without_a_typed_version() {
    let builder = builder();
    assert!(builder
        .to_concrete(&data(
            "v3",
            json!({"apiVersion": "v3", "data": {"mode": "a"}})
        ))
        .is_some());
    // an object whose apiVersion is not the one of requestKind is not built
    assert!(builder
        .to_concrete(&data(
            "v3",
            json!({"apiVersion": "v1", "data": {"mode": "a"}})
        ))
        .is_none());
    assert!(builder
        .to_concrete(&data(
            "v1",
            json!({"apiVersion": "v1", "data": {"mode": "a"}})
        ))
        .is_some());
}

#[test]
fn an_empty_request_kind_version_cannot_be_built() {
    let builder = builder();
    assert!(builder
        .to_concrete(&data("", json!({"apiVersion": "", "data": {}})))
        .is_none());
    for mode in ["fine", "bad"] {
        assert!(builder
            .to_concrete(&data("", json!({"apiVersion": "", "data": {"mode": mode}})))
            .is_none());
    }
}
