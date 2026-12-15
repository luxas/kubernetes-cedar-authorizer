//! What the authorizer knows about a write request at authorization time, one test per row of the table of
//! what is known when: each test is a policy that decides too early, or wrongly, if the row is wrong.

use kca_core::conditions_aware_decision::ConditionsAwareDecision;
use kca_core::decision::Decision;
use kca_core::kubernetes::{Attributes, KubernetesAuthorizer, ResourceType, UserInfo};

const SCHEMA: &str = r#"
namespace k8s {
  entity User = { username: String, groups: Set<String>, uid?: String };
  entity ServiceAccount = { username: String, groups: Set<String>, uid?: String, serviceAccountNamespace: String, serviceAccountName: String };
  entity Node = { username: String, groups: Set<String>, uid?: String, nodeName: String };
  action "create", "update", "delete" appliesTo {
    principal: [User, ServiceAccount, Node], resource: [core::ConfigMap, core::ConfigMapStatus], context: {}
  };
  action "patch" in ["update"] appliesTo {
    principal: [User, ServiceAccount, Node], resource: [core::ConfigMap, core::ConfigMapStatus], context: {}
  };
  action "deletecollection" in ["delete"] appliesTo {
    principal: [User, ServiceAccount, Node], resource: [core::ConfigMap, core::ConfigMapStatus], context: {}
  };
}
namespace core {
  entity ConfigMap = { apiGroup: String, resource: String, subresource?: String, namespace?: String, name?: String };
  entity ConfigMapStatus = { apiGroup: String, resource: String, subresource?: String, namespace?: String, name?: String };
}
"#;

fn configuration(policies: &[(&str, &str)]) -> KubernetesAuthorizer {
    let resource_types = vec![
        ResourceType {
            api_group: "".into(),
            resource: "configmaps".into(),
            subresource: "".into(),
            entity_type: "core::ConfigMap".into(),
        },
        ResourceType {
            api_group: "".into(),
            resource: "configmaps".into(),
            subresource: "status".into(),
            entity_type: "core::ConfigMapStatus".into(),
        },
    ];
    KubernetesAuthorizer::new(SCHEMA, policies, resource_types, 128).expect("authorizer")
}

fn request(verb: &str, subresource: &str, name: &str, user: UserInfo) -> Attributes {
    Attributes {
        user,
        verb: verb.into(),
        api_group: "".into(),
        resource: "configmaps".into(),
        subresource: subresource.into(),
        name: name.into(),
        namespace: "team-a".into(),
        ..Default::default()
    }
}

fn alice() -> UserInfo {
    UserInfo {
        username: "alice".into(),
        uid: String::new(),
        groups: vec!["system:authenticated".into()],
        ..Default::default()
    }
}

fn deny_and_allow(decision: &ConditionsAwareDecision) -> (Vec<String>, Vec<String>) {
    match decision {
        ConditionsAwareDecision::ConditionsMap(m) => (
            m.deny_conditions
                .iter()
                .map(|c| c.description.clone())
                .collect(),
            m.allow_conditions
                .iter()
                .map(|c| c.description.clone())
                .collect(),
        ),
        other => panic!("expected a ConditionsMap, got {other:?}"),
    }
}

/// The name of a create without a subresource is in the body: unknown at authorization time, also when
/// the request carries one.
#[test]
#[ignore = "holds from the change that makes KubernetesAuthorizer real: the stub answers NoOpinion"]
fn the_name_of_a_create_is_unknown_even_if_the_request_has_one() {
    let configuration = configuration(&[(
        "name-a",
        r#"permit (principal, action == k8s::Action::"create", resource is core::ConfigMap) when { resource has name && resource.name == "a" };"#,
    )]);
    let issued = configuration.conditions_aware_authorize(&request("create", "", "a", alice()));
    assert_eq!(
        deny_and_allow(&issued),
        (vec![], vec!["name-a".to_string()])
    );
    // on update the name is known and the permit is decided at once
    let configuration = configuration_for_update();
    assert_eq!(
        configuration.conditions_aware_authorize(&request("update", "", "a", alice())),
        ConditionsAwareDecision::Unconditional(Decision::Allow)
    );
}

fn configuration_for_update() -> KubernetesAuthorizer {
    configuration(&[(
        "name-a",
        r#"permit (principal, action == k8s::Action::"update", resource is core::ConfigMap) when { resource has name && resource.name == "a" };"#,
    )])
}

/// A deletecollection may carry a name (from a field selector); it is unknown at authorization time.
#[test]
#[ignore = "holds from the change that makes KubernetesAuthorizer real: the stub answers NoOpinion"]
fn the_name_of_a_deletecollection_is_unknown_even_if_the_request_has_one() {
    let configuration = configuration(&[(
        "keep-x",
        r#"forbid (principal, action == k8s::Action::"deletecollection", resource is core::ConfigMap) when { resource has name && resource.name == "x" };"#,
    )]);
    let issued =
        configuration.conditions_aware_authorize(&request("deletecollection", "", "x", alice()));
    assert_eq!(
        deny_and_allow(&issued),
        (vec!["keep-x".to_string()], vec![])
    );
}

/// The subresource is known at authorization time.
#[test]
#[ignore = "holds from the change that makes KubernetesAuthorizer real: the stub answers NoOpinion"]
fn the_subresource_is_known_at_authorization_time() {
    let configuration = configuration(&[(
        "status",
        r#"permit (principal, action == k8s::Action::"update", resource is core::ConfigMapStatus) when { resource has subresource && resource.subresource == "status" };"#,
    )]);
    assert_eq!(
        configuration.conditions_aware_authorize(&request("update", "status", "cm", alice())),
        ConditionsAwareDecision::Unconditional(Decision::Allow)
    );
}

/// The principal id is the uid when the user has one, else the SHA-256 of the username.
#[test]
#[ignore = "holds from the change that makes KubernetesAuthorizer real: the stub answers NoOpinion"]
fn the_principal_id_is_the_uid_else_a_digest_of_the_username() {
    let policies = [
        (
            "anyone",
            r#"permit (principal, action == k8s::Action::"update", resource is core::ConfigMap);"#,
        ),
        (
            "by-uid",
            r#"forbid (principal == k8s::User::"u-1", action, resource);"#,
        ),
        (
            "by-digest",
            r#"forbid (principal == k8s::User::"2bd806c97f0e00af1a1fc3328fa763a9269723c8db8fac4f93af71db186d6e90", action, resource);"#,
        ),
    ];
    let configuration = configuration(&policies);
    let with_uid = UserInfo {
        username: "bob".into(),
        uid: "u-1".into(),
        groups: vec![],
        ..Default::default()
    };
    assert_eq!(
        configuration.authorize(&request("update", "", "cm", with_uid)),
        Decision::Deny
    );
    // no uid: the digest of "alice"
    assert_eq!(
        configuration.authorize(&request("update", "", "cm", alice())),
        Decision::Deny
    );
    // another user without a uid is allowed
    let carol = UserInfo {
        username: "carol".into(),
        uid: String::new(),
        groups: vec![],
        ..Default::default()
    };
    assert_eq!(
        configuration.authorize(&request("update", "", "cm", carol)),
        Decision::Allow
    );
    // a uid wins over the username digest: alice with a uid is not the forbidden digest
    let alice_with_uid = UserInfo {
        uid: "u-2".into(),
        ..alice()
    };
    assert_eq!(
        configuration.authorize(&request("update", "", "cm", alice_with_uid)),
        Decision::Allow
    );
}

/// A service account principal: namespace and name from the username.
#[test]
#[ignore = "holds from the change that makes KubernetesAuthorizer real: the stub answers NoOpinion"]
fn a_service_account_principal_has_its_namespace_and_name() {
    let configuration = configuration(&[(
        "sa",
        r#"permit (principal is k8s::ServiceAccount, action == k8s::Action::"update", resource) when { principal.serviceAccountNamespace == "ns" && principal.serviceAccountName == "builder" };"#,
    )]);
    let builder = UserInfo {
        username: "system:serviceaccount:ns:builder".into(),
        uid: "sa-1".into(),
        groups: vec![],
        ..Default::default()
    };
    assert_eq!(
        configuration.authorize(&request("update", "", "cm", builder)),
        Decision::Allow
    );
    let other = UserInfo {
        username: "system:serviceaccount:builder:ns".into(),
        uid: "sa-2".into(),
        groups: vec![],
        ..Default::default()
    };
    assert_eq!(
        configuration.authorize(&request("update", "", "cm", other)),
        Decision::NoOpinion
    );
    // a malformed service account name: no namespace, the whole rest is the name
    let configuration = configuration_for_solo();
    let solo = UserInfo {
        username: "system:serviceaccount:solo".into(),
        uid: "sa-3".into(),
        groups: vec![],
        ..Default::default()
    };
    assert_eq!(
        configuration.authorize(&request("update", "", "cm", solo)),
        Decision::Allow
    );
}

fn configuration_for_solo() -> KubernetesAuthorizer {
    configuration(&[(
        "solo",
        r#"permit (principal is k8s::ServiceAccount, action == k8s::Action::"update", resource) when { principal.serviceAccountNamespace == "" && principal.serviceAccountName == "solo" };"#,
    )])
}

/// Service accounts and nodes carry the username as `name` and their groups (mutation check 3: G5, G6, G8).
#[test]
#[ignore = "holds from the change that makes KubernetesAuthorizer real: the stub answers NoOpinion"]
fn service_account_and_node_principals_carry_groups_and_names() {
    let configuration = configuration(&[
        (
            "permit",
            r#"permit (principal, action == k8s::Action::"update", resource is core::ConfigMap);"#,
        ),
        (
            "forbid-service-account",
            r#"forbid (principal is k8s::ServiceAccount, action, resource) when { principal.groups.contains("system:serviceaccounts") && principal.username == "system:serviceaccount:ns:b" };"#,
        ),
        (
            "forbid-node",
            r#"forbid (principal is k8s::Node, action, resource) when { principal.groups.contains("system:nodes") && principal.username == "system:node:n1" && principal.nodeName == "n1" };"#,
        ),
    ]);
    let service_account = UserInfo {
        username: "system:serviceaccount:ns:b".into(),
        uid: "u1".into(),
        groups: vec!["system:serviceaccounts".into()],
        ..Default::default()
    };
    assert_eq!(
        configuration.authorize(&request("update", "", "cm", service_account)),
        Decision::Deny
    );
    let node = UserInfo {
        username: "system:node:n1".into(),
        uid: "u2".into(),
        groups: vec!["system:nodes".into()],
        ..Default::default()
    };
    assert_eq!(
        configuration.authorize(&request("update", "", "cm", node)),
        Decision::Deny
    );
    let other = UserInfo {
        username: "system:node:n2".into(),
        uid: "u3".into(),
        groups: vec!["system:nodes".into()],
        ..Default::default()
    };
    assert_eq!(
        configuration.authorize(&request("update", "", "cm", other)),
        Decision::Allow
    );
}
