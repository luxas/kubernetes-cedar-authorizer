//! The case of the name of a create, and the check that `request` and `stored` are optional in the schema.

use kca_core::conditions_aware_decision::ConditionsAwareDecision;
use kca_core::decision::Decision;
use kca_core::kubernetes::{
    Attributes, ConditionsData, KubernetesAuthorizer, ResourceType, UserInfo,
};
use serde_json::json;

fn schema(request: &str, stored: &str) -> String {
    // `request`/`stored` are "?" (optional) or "" (required)
    format!(
        r#"
namespace k8s {{
  entity User = {{ username: String, groups: Set<String>, uid?: String }};
  entity ServiceAccount = {{ username: String, groups: Set<String>, uid?: String, serviceAccountNamespace: String, serviceAccountName: String }};
  entity Node = {{ username: String, groups: Set<String>, uid?: String, nodeName: String }};
  action "create", "update", "delete" appliesTo {{ principal: [User, ServiceAccount, Node], resource: [core::configmaps], context: {{}} }};
  action "patch" in ["update"] appliesTo {{ principal: [User, ServiceAccount, Node], resource: [core::configmaps], context: {{}} }};
  action "deletecollection" in ["delete"] appliesTo {{ principal: [User, ServiceAccount, Node], resource: [core::configmaps], context: {{}} }};
}}
namespace core {{
  entity configmaps = {{ apiGroup: String, resource: String, subresource?: String, namespace?: String, name?: String, request{request}: {{ x?: String }}, stored{stored}: {{ x?: String }} }};
}}
"#
    )
}
fn resource_types() -> Vec<ResourceType> {
    vec![ResourceType {
        api_group: "".into(),
        resource: "configmaps".into(),
        subresource: "".into(),
        entity_type: "core::configmaps".into(),
    }]
}

#[test]
#[ignore = "holds from the change that makes KubernetesAuthorizer real: the stub answers NoOpinion"]
fn a_schema_with_a_required_request_or_stored_is_rejected() {
    assert!(KubernetesAuthorizer::new(&schema("?", "?"), &[], resource_types(), 128).is_ok());
    assert!(KubernetesAuthorizer::new(&schema("", "?"), &[], resource_types(), 128).is_err());
    assert!(KubernetesAuthorizer::new(&schema("?", ""), &[], resource_types(), 128).is_err());
}

#[test]
#[ignore = "holds from the change that makes KubernetesAuthorizer real: the stub answers NoOpinion"]
fn the_name_of_a_create_keeps_its_case() {
    let schema_text = schema("?", "?");
    let policies = [(
        "f",
        r#"forbid (principal, action == k8s::Action::"create", resource is core::configmaps) when { resource has name && resource.name == "Admin" };"#,
    )];
    let configuration = KubernetesAuthorizer::new(&schema_text, &policies, resource_types(), 128)
        .expect("authorizer");
    let alice = UserInfo {
        username: "alice".into(),
        uid: String::new(),
        groups: vec![],
        ..Default::default()
    };
    let attributes = Attributes {
        user: alice.clone(),
        verb: "create".into(),
        api_group: "".into(),
        resource: "configmaps".into(),
        subresource: "".into(),
        name: "".into(),
        namespace: "ns".into(),
        ..Default::default()
    };
    let issued = configuration.conditions_aware_authorize(&attributes);
    assert!(matches!(issued, ConditionsAwareDecision::ConditionsMap(_)));
    let conditions_data = ConditionsData {
        user_info: alice,
        request_kind_group: "".into(),
        request_kind_version: "v1".into(),
        request_resource_group: "".into(),
        request_resource: "configmaps".into(),
        request_sub_resource: "".into(),
        name: "".into(),
        namespace: "ns".into(),
        operation: "CREATE".into(),
        object: json!({"apiVersion": "v1", "metadata": {"name": "Admin"}}),
        old_object: serde_json::Value::Null,
    };
    assert_eq!(
        configuration.evaluate_conditions(&issued, &conditions_data),
        Decision::Deny
    );
}
