//! The parts the kind end-to-end schema relies on: principal attributes (`username`, `uid`, `extra`), the
//! per-version wrapper of `request` and `stored`, and the verbs `unsafe-delete-ignore-read-errors` and
//! `impersonate`.

use kca_core::conditions_aware_decision::ConditionsAwareDecision;
use kca_core::decision::Decision;
use kca_core::kubernetes::{
    Attributes, ConditionsData, KubernetesAuthorizer, ResourceType, UserInfo,
};
use serde_json::json;
use std::collections::BTreeMap;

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

fn configuration(policies: &[(&str, &str)]) -> KubernetesAuthorizer {
    let resource_type = |group: &str, resource: &str, entity_type: &str| ResourceType {
        api_group: group.into(),
        resource: resource.into(),
        subresource: "".into(),
        entity_type: entity_type.into(),
    };
    KubernetesAuthorizer::new(
        SCHEMA,
        policies,
        vec![
            resource_type("", "configmaps", "core::configmaps"),
            ResourceType {
                subresource: "status".into(),
                ..resource_type("", "configmaps", "core::configmaps")
            },
            resource_type(
                "authentication.k8s.io",
                "users",
                "io::k8s::authentication::users",
            ),
        ],
        128,
    )
    .expect("authorizer")
}

fn user_with_extra(extra: &[(&str, &[&str])]) -> UserInfo {
    let extra: BTreeMap<String, Vec<String>> = extra
        .iter()
        .map(|(key, values)| {
            (
                key.to_string(),
                values.iter().map(|v| v.to_string()).collect(),
            )
        })
        .collect();
    UserInfo {
        username: "alice".into(),
        uid: "u-1".into(),
        groups: vec!["dev".into()],
        extra,
    }
}

fn attributes(user: UserInfo, verb: &str, resource: &str, name: &str) -> Attributes {
    Attributes {
        user,
        verb: verb.into(),
        api_group: "".into(),
        resource: resource.into(),
        name: name.into(),
        ..Default::default()
    }
}

fn data(user: UserInfo, version: &str, object: serde_json::Value) -> ConditionsData {
    ConditionsData {
        user_info: user,
        request_kind_version: version.into(),
        request_resource: "configmaps".into(),
        name: "cm".into(),
        operation: "UPDATE".into(),
        object,
        old_object: serde_json::Value::Null,
        ..Default::default()
    }
}

#[test]
fn username_uid_and_extra_are_principal_attributes_in_both_phases() {
    let configuration = configuration(&[
        (
            "allow",
            r#"permit (principal, action == k8s::Action::"delete", resource is core::configmaps);"#,
        ),
        (
            "forbid-without-mfa",
            r#"forbid (principal, action, resource) unless { principal.username == "alice" && principal has uid && principal.uid == "u-1"
                 && principal.extra has "mfa-authenticated" && principal.extra["mfa-authenticated"] == ["true"] };"#,
        ),
    ]);
    let with = user_with_extra(&[("mfa-authenticated", &["true"]), ("undeclared-key", &["x"])]);
    assert_eq!(
        configuration.authorize(&attributes(with, "delete", "configmaps", "cm")),
        Decision::Allow
    );
    let without = user_with_extra(&[]);
    assert_eq!(
        configuration.authorize(&attributes(without, "delete", "configmaps", "cm")),
        Decision::Deny
    );
    // the same principal at admission: the extra of the admission request user info
    let issued = configuration.conditions_aware_authorize(&attributes(
        user_with_extra(&[]),
        "update",
        "configmaps",
        "cm",
    ));
    assert!(
        matches!(
            issued,
            ConditionsAwareDecision::Unconditional(Decision::Deny)
        ),
        "{issued:?}"
    );
}

#[test]
fn a_user_without_uid_has_no_uid_attribute_in_both_phases() {
    let configuration = configuration(&[(
        "no-uid",
        r#"permit (principal, action == k8s::Action::"update", resource is core::configmaps) when { !(principal has uid) && resource has request && resource.request has v1 };"#,
    )]);
    let user = |uid: &str| UserInfo {
        uid: uid.into(),
        ..user_with_extra(&[])
    };
    let issued = |uid: &str| {
        configuration.conditions_aware_authorize(&attributes(
            user(uid),
            "update",
            "configmaps",
            "cm",
        ))
    };
    let object = || json!({"apiVersion": "v1", "data": {"mode": "a"}});
    // authorization time: without uid the condition is issued (not NoOpinion), with a uid it never applies
    let without = issued("");
    assert!(!without.is_unconditional(), "{without:?}");
    assert_eq!(
        issued("u-1"),
        ConditionsAwareDecision::Unconditional(Decision::NoOpinion)
    );
    // admission time: the concrete principal has no `uid` either
    assert_eq!(
        configuration.evaluate_conditions(&without, &data(user(""), "v1", object())),
        Decision::Allow
    );
}

#[test]
fn the_object_is_shown_to_policies_under_the_version_of_the_request_kind() {
    let configuration = configuration(&[
        (
            "v1",
            r#"permit (principal, action == k8s::Action::"update", resource is core::configmaps) when { resource has request && resource.request has v1 && resource.request.v1 has data && resource.request.v1.data has mode && resource.request.v1.data.mode == "a" };"#,
        ),
        (
            "v2",
            r#"permit (principal, action == k8s::Action::"update", resource is core::configmaps) when { resource has request && resource.request has v2 && resource.request.v2 has data && resource.request.v2.data has level && resource.request.v2.data.level == 3 };"#,
        ),
    ]);
    let user = || user_with_extra(&[]);
    let issued =
        configuration.conditions_aware_authorize(&attributes(user(), "update", "configmaps", "cm"));
    assert!(!issued.is_unconditional());
    let v1 = data(
        user(),
        "v1",
        json!({"apiVersion": "v1", "data": {"mode": "a"}}),
    );
    assert_eq!(
        configuration.evaluate_conditions(&issued, &v1),
        Decision::Allow
    );
    // the same object in v2 does not satisfy the v1 policy, and a v2 object satisfies the v2 policy only
    let v2_object = json!({"apiVersion": "v2", "data": {"mode": "a", "level": 3}});
    assert_eq!(
        configuration.evaluate_conditions(&issued, &data(user(), "v2", v2_object)),
        Decision::Allow
    );
    let v2_other = json!({"apiVersion": "v2", "data": {"mode": "a", "level": 4}});
    assert_eq!(
        configuration.evaluate_conditions(&issued, &data(user(), "v2", v2_other)),
        Decision::NoOpinion
    );
}

/// An object in a version the schema does not declare has no typed version: the forbid on
/// `request.v1` does not apply, and the permit that needs only a request allows, as for any version.
#[test]
fn a_version_the_schema_does_not_have_shows_no_typed_object() {
    let configuration = configuration(&[
        (
            "allow",
            r#"permit (principal, action == k8s::Action::"update", resource is core::configmaps) when { resource has request };"#,
        ),
        (
            "forbid",
            r#"forbid (principal, action == k8s::Action::"update", resource is core::configmaps) when { resource has request && resource.request has v1 && resource.request.v1 has data };"#,
        ),
    ]);
    let user = || user_with_extra(&[]);
    let issued =
        configuration.conditions_aware_authorize(&attributes(user(), "update", "configmaps", "cm"));
    assert!(!issued.is_unconditional());
    let v3 = data(
        user(),
        "v3",
        json!({"apiVersion": "v3", "data": {"mode": "a"}}),
    );
    assert_eq!(
        configuration.evaluate_conditions(&issued, &v3),
        Decision::Allow
    );
}

/// An admission request without a `requestKind` version: the object is not put under any version
/// of the schema (not the first one either), so the data cannot be built and the forbid denies.
#[test]
fn an_empty_request_kind_version_fails_closed() {
    let configuration = configuration(&[
        (
            "allow",
            r#"permit (principal, action == k8s::Action::"update", resource is core::configmaps);"#,
        ),
        (
            "forbid",
            r#"forbid (principal, action == k8s::Action::"update", resource is core::configmaps) when { resource has request && resource.request has v1 && resource.request.v1 has data && resource.request.v1.data has mode && resource.request.v1.data.mode == "bad" };"#,
        ),
    ]);
    let user = || user_with_extra(&[]);
    let issued =
        configuration.conditions_aware_authorize(&attributes(user(), "update", "configmaps", "cm"));
    assert!(!issued.is_unconditional(), "{issued:?}");
    for object in [
        json!({"apiVersion": "", "data": {"mode": "fine"}}),
        json!({"apiVersion": "", "data": {"mode": "bad"}}),
    ] {
        let empty = data(user(), "", object);
        assert_eq!(
            configuration.evaluate_conditions(&issued, &empty),
            Decision::Deny
        );
    }
}

#[test]
fn unsafe_delete_and_impersonate_are_decided_by_their_own_policies() {
    let configuration = configuration(&[
        (
            "unsafe",
            r#"permit (principal, action == k8s::Action::"unsafe-delete-ignore-read-errors", resource is core::configmaps) when { resource has name && resource.name == "cm" };"#,
        ),
        (
            "stored",
            r#"permit (principal, action == k8s::Action::"delete", resource is core::configmaps) when { resource has stored && resource.stored has v1 };"#,
        ),
        // the unsafe verb has no `request`, so this never applies and never makes a decision conditional
        (
            "unsafe-with-request",
            r#"permit (principal, action == k8s::Action::"unsafe-delete-ignore-read-errors", resource is core::configmaps) when { resource has request };"#,
        ),
        (
            "impersonate",
            r#"permit (principal, action == k8s::Action::"impersonate", resource is io::k8s::authentication::users) when { resource has name && resource.name like "oidc:*" };"#,
        ),
    ]);
    let user = || user_with_extra(&[]);
    let unsafe_delete = |name: &str| {
        attributes(
            user(),
            "unsafe-delete-ignore-read-errors",
            "configmaps",
            name,
        )
    };
    assert_eq!(
        configuration.conditions_aware_authorize(&unsafe_delete("cm")),
        ConditionsAwareDecision::Unconditional(Decision::Allow)
    );
    assert_eq!(
        configuration.conditions_aware_authorize(&unsafe_delete("other")),
        ConditionsAwareDecision::Unconditional(Decision::NoOpinion)
    );
    // delete stays conditional on the stored object; the unsafe verb does not borrow its policy
    assert!(!configuration
        .conditions_aware_authorize(&attributes(user(), "delete", "configmaps", "cm"))
        .is_unconditional());
    let impersonate = |name: &str| Attributes {
        api_group: "authentication.k8s.io".into(),
        ..attributes(user(), "impersonate", "users", name)
    };
    assert_eq!(
        configuration.conditions_aware_authorize(&impersonate("oidc:bob")),
        ConditionsAwareDecision::Unconditional(Decision::Allow)
    );
    assert_eq!(
        configuration.conditions_aware_authorize(&impersonate("bob")),
        ConditionsAwareDecision::Unconditional(Decision::NoOpinion)
    );
}

#[test]
fn the_name_of_an_object_of_a_deletecollection_is_the_name_of_the_stored_object() {
    let configuration = configuration(&[(
        "by-name",
        r#"permit (principal, action in k8s::Action::"delete", resource is core::configmaps) when { resource has name && resource.name like "ok-*" };"#,
    )]);
    let user = || user_with_extra(&[]);
    // deletecollection: the name is unknown at authorization, so the decision is conditional
    let issued = configuration.conditions_aware_authorize(&attributes(
        user(),
        "deletecollection",
        "configmaps",
        "",
    ));
    assert!(!issued.is_unconditional());
    // the admission request of each object has no name (the API server keeps the static attributes)
    let delete = |stored_name: &str| ConditionsData {
        name: String::new(),
        operation: "DELETE".into(),
        old_object: json!({"apiVersion": "v1", "metadata": {"name": stored_name}}),
        ..data(user(), "v1", serde_json::Value::Null)
    };
    assert_eq!(
        configuration.evaluate_conditions(&issued, &delete("ok-1")),
        Decision::Allow
    );
    assert_eq!(
        configuration.evaluate_conditions(&issued, &delete("no-1")),
        Decision::NoOpinion
    );
}

/// The name of a deletecollection object comes from the stored object only for what Kubernetes sends
/// for one: a DELETE, with no name, on no subresource. Each of the three conditions is pinned by a
/// request that differs from that in one point: then the stored object's name is not taken.
#[test]
fn the_stored_name_is_taken_only_for_a_delete_without_name_on_no_subresource() {
    let configuration = configuration(&[(
        "by-name",
        r#"permit (principal, action in k8s::Action::"delete", resource is core::configmaps) when { resource has name && resource.name like "ok-*" };"#,
    )]);
    let user = || user_with_extra(&[]);
    let delete = |subresource: &str, operation: &str, name: &str| ConditionsData {
        name: name.into(),
        operation: operation.into(),
        request_sub_resource: subresource.into(),
        old_object: json!({"apiVersion": "v1", "metadata": {"name": "ok-1"}}),
        ..data(user(), "v1", serde_json::Value::Null)
    };
    // deletecollection: the name is open at authorization
    let collection = configuration.conditions_aware_authorize(&attributes(
        user(),
        "deletecollection",
        "configmaps",
        "",
    ));
    assert!(!collection.is_unconditional(), "{collection:?}");
    assert_eq!(
        configuration.evaluate_conditions(&collection, &delete("", "DELETE", "")),
        Decision::Allow
    );
    // on a subresource (a deletecollection on configmaps/status, which Kubernetes does not route)
    let on_status = Attributes {
        subresource: "status".into(),
        ..attributes(user(), "deletecollection", "configmaps", "")
    };
    let issued = configuration.conditions_aware_authorize(&on_status);
    assert!(!issued.is_unconditional(), "{issued:?}");
    assert_eq!(
        configuration.evaluate_conditions(&issued, &delete("status", "DELETE", "")),
        Decision::NoOpinion
    );
    // a DELETE that names its object keeps that name, not the stored one
    assert_eq!(
        configuration.evaluate_conditions(&collection, &delete("", "DELETE", "other")),
        Decision::NoOpinion
    );
    // another operation with an empty name does not take the stored name
    assert_eq!(
        configuration.evaluate_conditions(&collection, &delete("", "UPDATE", "")),
        Decision::NoOpinion
    );
}
