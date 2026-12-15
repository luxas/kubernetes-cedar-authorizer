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
  action "create" appliesTo { principal: [User], resource: [core::ConfigMap], context: {} };
}
namespace core {
  entity ConfigMap = { "apiGroup": String, "resource": String, "subresource"?: String, "namespace"?: String, "name"?: String };
}
"#;

fn configuration() -> CedarConfiguration<KubernetesEntityBuilder> {
    let policies = [(
        "without-a",
        r#"permit (principal is k8s::User, action == k8s::Action::"create", resource is core::ConfigMap) when { !(principal.extra has a) };"#,
    )];
    let resource_types = vec![ResourceType {
        api_group: "".into(),
        resource: "configmaps".into(),
        subresource: "".into(),
        entity_type: "core::ConfigMap".into(),
    }];
    CedarConfiguration {
        schema: Schema::parse(SCHEMA).unwrap(),
        policies: Policies::parse(&policies).unwrap(),
        builder: KubernetesEntityBuilder::new(SCHEMA, resource_types).unwrap(),
        condition_limit: 128,
    }
}

fn create_by(extra: &[(&str, &str)]) -> Attributes {
    let extra: BTreeMap<String, Vec<String>> = extra
        .iter()
        .map(|(k, v)| (k.to_string(), vec![v.to_string()]))
        .collect();
    Attributes {
        user: UserInfo {
            username: "alice".into(),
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
    // the user has another key: a fix that marks keys only when `extra` is empty does not cover this
    assert_eq!(
        configuration.conditions_aware_authorize(&create_by(&[("b", "x")])),
        ConditionsAwareDecision::Unconditional(Decision::Allow)
    );
    assert_eq!(
        configuration.conditions_aware_authorize(&create_by(&[])),
        ConditionsAwareDecision::Unconditional(Decision::Allow)
    );
    // a user who has the key is not allowed
    assert_eq!(
        configuration.conditions_aware_authorize(&create_by(&[("a", "x")])),
        ConditionsAwareDecision::Unconditional(Decision::NoOpinion)
    );
    // the marker is only in the partial request: the builder still builds it
    assert!(matches!(
        configuration.builder.to_partial(&create_by(&[("b", "x")])),
        ToPartial::Built(_)
    ));
}
