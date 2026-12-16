//! The principals in the shape of the schema generator: `ServiceAccount { name, namespace:
//! k8s::Namespace }`, `Node { name }`, `extra` as a `meta::StringToStringSetMap` map, and
//! `k8s::UnauthenticatedUser` for `system:anonymous`. The builder fills each attribute the principal
//! type declares, so the hand-written shape (`serviceAccountName`, `nodeName`, `extra` as a record)
//! builds as before.

use kca_core::conditions_aware_decision::ConditionsAwareDecision;
use kca_core::decision::Decision;
use kca_core::kubernetes::{
    Attributes, ConditionsData, KubernetesAuthorizer, ResourceType, UserInfo,
};
use std::collections::BTreeMap;

const SCHEMA: &str = r#"
namespace meta {
  entity StringToStringSetMap = { "keys": Set<__cedar::String> } tags Set<__cedar::String>;
}
namespace k8s {
  entity Namespace = { "name": __cedar::String };
  entity User = { "extra": meta::StringToStringSetMap, "groups": Set<__cedar::String>, "uid"?: __cedar::String, "username": __cedar::String };
  entity ServiceAccount = {
    "extra": meta::StringToStringSetMap, "groups": Set<__cedar::String>, "name": __cedar::String,
    "namespace": k8s::Namespace, "uid"?: __cedar::String, "username": __cedar::String
  };
  entity Node = {
    "extra": meta::StringToStringSetMap, "groups": Set<__cedar::String>, "name": __cedar::String,
    "uid"?: __cedar::String, "username": __cedar::String
  };
  entity UnauthenticatedUser;
  action "*" appliesTo {
    principal: [User, ServiceAccount, Node, UnauthenticatedUser], resource: [core::configmaps], context: {}
  };
  action "create" in [k8s::Action::"*"] appliesTo {
    principal: [User, ServiceAccount, Node, UnauthenticatedUser], resource: [core::configmaps], context: {}
  };
  action "update" in [k8s::Action::"*"] appliesTo {
    principal: [User, ServiceAccount, Node, UnauthenticatedUser], resource: [core::configmaps], context: {}
  };
  action "patch" in [k8s::Action::"*"] appliesTo {
    principal: [User, ServiceAccount, Node, UnauthenticatedUser], resource: [core::configmaps], context: {}
  };
}
@apiGroup("")
namespace core {
  entity configmaps = {
    "apiGroup": __cedar::String, "name": __cedar::String, "namespace": k8s::Namespace, "resourceCombined": __cedar::String
  };
}
"#;

fn authorizer(policies: &[&str]) -> KubernetesAuthorizer {
    let ids: Vec<String> = (0..policies.len()).map(|n| format!("p{n}")).collect();
    let pairs: Vec<(&str, &str)> = ids
        .iter()
        .map(String::as_str)
        .zip(policies.iter().copied())
        .collect();
    KubernetesAuthorizer::new(
        SCHEMA,
        &pairs,
        vec![ResourceType {
            api_group: "".into(),
            resource: "configmaps".into(),
            subresource: "".into(),
            entity_type: "core::configmaps".into(),
        }],
        128,
    )
    .expect("authorizer")
}

fn user(username: &str, extra: &[(&str, &[&str])]) -> UserInfo {
    UserInfo {
        username: username.into(),
        groups: vec!["system:authenticated".into()],
        extra: extra
            .iter()
            .map(|(key, values)| {
                (
                    key.to_string(),
                    values.iter().map(|v| v.to_string()).collect(),
                )
            })
            .collect::<BTreeMap<_, _>>(),
        ..Default::default()
    }
}

fn decide(
    authorizer: &KubernetesAuthorizer,
    user: UserInfo,
    verb: &str,
    namespace: &str,
) -> Decision {
    let attributes = Attributes {
        user,
        verb: verb.into(),
        resource: "configmaps".into(),
        namespace: namespace.into(),
        name: "cm".into(),
        api_version: "v1".into(),
        ..Default::default()
    };
    match authorizer.conditions_aware_authorize(&attributes) {
        ConditionsAwareDecision::Unconditional(decision) => decision,
        other => panic!("expected an unconditional answer, got {other:?}"),
    }
}

/// The earlier table's service-account permit, in the generator's shape: the service account may
/// write in its own namespace only.
#[test]
fn a_service_account_is_shown_its_name_and_namespace_entity() {
    let authorizer = authorizer(&[
        r#"permit (principal is k8s::ServiceAccount, action == k8s::Action::"update", resource is core::configmaps) when {
            principal.namespace == resource.namespace && principal.name == "builder" };"#,
        r#"forbid (principal, action, resource) when { principal is k8s::ServiceAccount && principal.namespace == k8s::Namespace::"supersecret" };"#,
    ]);
    let sa = |namespace: &str| user(&format!("system:serviceaccount:{namespace}:builder"), &[]);
    assert_eq!(
        decide(&authorizer, sa("team-a"), "update", "team-a"),
        Decision::Allow
    );
    assert_eq!(
        decide(&authorizer, sa("team-a"), "update", "team-b"),
        Decision::NoOpinion
    );
    assert_eq!(
        decide(&authorizer, sa("supersecret"), "update", "supersecret"),
        Decision::Deny
    );
}

#[test]
fn a_node_is_shown_its_name() {
    let authorizer = authorizer(&[
        r#"permit (principal is k8s::Node, action == k8s::Action::"update", resource is core::configmaps) when { principal.name == "n1" };"#,
    ]);
    assert_eq!(
        decide(
            &authorizer,
            user("system:node:n1", &[]),
            "update",
            "default"
        ),
        Decision::Allow
    );
    assert_eq!(
        decide(
            &authorizer,
            user("system:node:n2", &[]),
            "update",
            "default"
        ),
        Decision::NoOpinion
    );
}

/// `extra` as a map: a key the user lacks is simply not a tag. The tags of a partial entity are open at
/// the pinned Cedar (its JSON format has no closed tags): at authorization a tag the user has is known,
/// and `hasTag` of one the user lacks is a condition, answered at admission, where the user's extra is
/// the same.
#[test]
fn extra_is_a_map_of_sets() {
    let authorizer = authorizer(&[
        r#"permit (principal is k8s::User, action == k8s::Action::"update", resource is core::configmaps) when {
            principal.extra.hasTag("mfa") && principal.extra.getTag("mfa").contains("true") };"#,
    ]);
    let decide_at_admission = |user: UserInfo| {
        let attributes = Attributes {
            user: user.clone(),
            verb: "update".into(),
            resource: "configmaps".into(),
            namespace: "default".into(),
            name: "cm".into(),
            api_version: "v1".into(),
            ..Default::default()
        };
        let issued = authorizer.conditions_aware_authorize(&attributes);
        if let ConditionsAwareDecision::Unconditional(decision) = issued {
            return (true, decision);
        }
        let data = ConditionsData {
            user_info: user,
            request_kind_version: "v1".into(),
            request_resource: "configmaps".into(),
            name: "cm".into(),
            namespace: "default".into(),
            operation: "UPDATE".into(),
            ..Default::default()
        };
        (false, authorizer.evaluate_conditions(&issued, &data))
    };
    // a tag the user has is known at authorization; one the user lacks is open until admission
    assert_eq!(
        decide_at_admission(user("alice", &[("mfa", &["true"])])),
        (true, Decision::Allow)
    );
    assert_eq!(
        decide_at_admission(user("alice", &[])),
        (false, Decision::NoOpinion)
    );
    assert_eq!(
        decide_at_admission(user("alice", &[("mfa", &["false"])])),
        (true, Decision::NoOpinion)
    );
}

/// `system:anonymous` is `k8s::UnauthenticatedUser` when the schema declares it, and the generator's
/// action hierarchy (`create in "*"`) applies.
#[test]
fn the_anonymous_user_is_the_unauthenticated_principal() {
    let authorizer = authorizer(&[
        r#"forbid (principal is k8s::UnauthenticatedUser, action in k8s::Action::"*", resource);"#,
        r#"permit (principal, action == k8s::Action::"create", resource);"#,
    ]);
    assert_eq!(
        decide(
            &authorizer,
            user("system:anonymous", &[]),
            "create",
            "default"
        ),
        Decision::Deny
    );
    assert_eq!(
        decide(&authorizer, user("alice", &[]), "create", "default"),
        Decision::Allow
    );
}
