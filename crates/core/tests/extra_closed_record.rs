//! The principal's `extra` is a record with declared keys. At authorization time a key the user lacks must
//! be known to be absent, also when the user has other keys: `!(principal.extra has a)` for a user whose
//! `extra` holds only `b` is true, so the policy allows without conditions.

use kca_core::authorizer::{CedarConfiguration, EntityBuilder, ToPartial};
use kca_core::cedar_adapter::{Policies, Schema};
use kca_core::conditions_aware_decision::ConditionsAwareDecision;
use kca_core::decision::Decision;
use kca_core::kubernetes::{Attributes, KubernetesEntityBuilder, ResourceType, UserInfo};
use std::collections::BTreeMap;

const SCHEMA: &str = r#"
namespace k8s {
  entity User = { "username": String, "groups": Set<String>, "uid"?: String, "extra": { "a"?: Set<String>, "b"?: Set<String> } };
  entity ServiceAccount = { "username": String, "groups": Set<String>, "uid"?: String, "extra": { "a"?: Set<String>, "b"?: Set<String> }, "serviceAccountNamespace": String, "serviceAccountName": String };
  entity Node = { "username": String, "groups": Set<String>, "uid"?: String, "extra": { "a"?: Set<String>, "b"?: Set<String> }, "nodeName": String };
  action "create" appliesTo { principal: [User, ServiceAccount, Node], resource: [core::configmaps], context: {} };
}
namespace core {
  entity configmaps = { "apiGroup": String, "resource": String, "subresource"?: String, "namespace"?: String, "name"?: String };
}
"#;

fn configuration() -> CedarConfiguration<KubernetesEntityBuilder> {
    let policies = [(
        "without-a",
        r#"permit (principal, action == k8s::Action::"create", resource is core::configmaps) when { !(principal.extra has a) };"#,
    )];
    let resource_types = vec![ResourceType {
        api_group: "".into(),
        resource: "configmaps".into(),
        subresource: "".into(),
        entity_type: "core::configmaps".into(),
    }];
    CedarConfiguration {
        schema: Schema::parse(SCHEMA).unwrap(),
        policies: Policies::parse(&policies).unwrap(),
        builder: KubernetesEntityBuilder::new(SCHEMA, resource_types).unwrap(),
        condition_limit: 128,
    }
}

fn create_by(username: &str, extra: &[(&str, &str)]) -> Attributes {
    let extra: BTreeMap<String, Vec<String>> = extra
        .iter()
        .map(|(k, v)| (k.to_string(), vec![v.to_string()]))
        .collect();
    Attributes {
        user: UserInfo {
            username: username.into(),
            extra,
            ..Default::default()
        },
        verb: "create".into(),
        resource: "configmaps".into(),
        namespace: "ns".into(),
        ..Default::default()
    }
}

#[test]
fn a_declared_extra_key_the_user_lacks_is_absent_at_authorization_time() {
    let configuration = configuration();
    // one principal entity type each: User, ServiceAccount and Node
    for username in ["alice", "system:serviceaccount:ns:sa", "system:node:n"] {
        // the user has another key: a fix that marks keys only when `extra` is empty does not cover this
        assert_eq!(
            configuration.conditions_aware_authorize(&create_by(username, &[("b", "x")])),
            ConditionsAwareDecision::Unconditional(Decision::Allow),
            "{username}"
        );
        assert_eq!(
            configuration.conditions_aware_authorize(&create_by(username, &[])),
            ConditionsAwareDecision::Unconditional(Decision::Allow),
            "{username}"
        );
        // a user who has the key is not allowed
        assert_eq!(
            configuration.conditions_aware_authorize(&create_by(username, &[("a", "x")])),
            ConditionsAwareDecision::Unconditional(Decision::NoOpinion),
            "{username}"
        );
        // the marker is only in the partial request: the builder still builds it
        assert!(
            matches!(
                configuration
                    .builder
                    .to_partial(&create_by(username, &[("b", "x")])),
                ToPartial::Built(_)
            ),
            "{username}"
        );
    }
}
