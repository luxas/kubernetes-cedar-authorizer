//! More of what the Kubernetes entity builder and the object converter do, one test per detail that a
//! wrong builder or converter would get wrong.

use kca_core::authorizer::{condition_id, CedarConfiguration, EntityBuilder, ToPartial};
use kca_core::cedar_adapter::{decode, Policies, Schema};
use kca_core::conditions_aware_decision::ConditionsAwareDecision;
use kca_core::decision::Decision;
use kca_core::kubernetes::{
    Attributes, ConditionsData, KubernetesEntityBuilder, ResourceType, UserInfo,
};
use kca_core::object_converter::{convert_object, SchemaType, SchemaTypes};
use serde_json::json;

fn schema(with_deletecollection: bool) -> String {
    let deletecollection = if with_deletecollection {
        r#"action "deletecollection" in ["delete"] appliesTo { principal: [User], resource: [core::configmaps, core::configmaps_status], context: {} };"#
    } else {
        ""
    };
    format!(
        r#"
namespace k8s {{
  entity User = {{ username: String, groups: Set<String>, uid?: String }};
  entity ServiceAccount = {{ username: String, groups: Set<String>, uid?: String, serviceAccountNamespace: String, serviceAccountName: String }};
  entity Node = {{ username: String, groups: Set<String>, uid?: String, nodeName: String }};
  action "create", "update", "delete" appliesTo {{ principal: [User, ServiceAccount, Node], resource: [core::configmaps, core::configmaps_status], context: {{}} }};
  action "patch" in ["update"] appliesTo {{ principal: [User, ServiceAccount, Node], resource: [core::configmaps, core::configmaps_status], context: {{}} }};
  {deletecollection}
}}
namespace core {{
  entity configmaps = {{ apiGroup: String, resource: String, subresource?: String, namespace?: String, name?: String, request?: {{ v1?: {{ x?: String }} }}, stored?: {{ v1?: {{ x?: String }} }} }};
  entity configmaps_status = {{ apiGroup: String, resource: String, subresource?: String, namespace?: String, name?: String, request?: {{ v1?: {{ x?: String }} }}, stored?: {{ v1?: {{ x?: String }} }} }};
}}
"#
    )
}

fn configuration(
    with_deletecollection: bool,
    policies: &[(&str, &str)],
) -> CedarConfiguration<KubernetesEntityBuilder> {
    let schema_text = schema(with_deletecollection);
    let resource_types = vec![
        ResourceType {
            api_group: "".into(),
            resource: "configmaps".into(),
            subresource: "".into(),
            entity_type: "core::configmaps".into(),
        },
        ResourceType {
            api_group: "".into(),
            resource: "configmaps".into(),
            subresource: "status".into(),
            entity_type: "core::configmaps_status".into(),
        },
    ];
    CedarConfiguration {
        schema: Schema::parse(&schema_text).unwrap(),
        policies: Policies::parse(policies).unwrap(),
        builder: KubernetesEntityBuilder::new(&schema_text, resource_types).unwrap(),
        condition_limit: 128,
    }
}
fn alice() -> UserInfo {
    UserInfo {
        username: "alice".into(),
        uid: String::new(),
        groups: vec![],
        ..Default::default()
    }
}
fn request(verb: &str, subresource: &str, name: &str) -> Attributes {
    Attributes {
        user: alice(),
        verb: verb.into(),
        api_group: "".into(),
        resource: "configmaps".into(),
        subresource: subresource.into(),
        name: name.into(),
        namespace: "ns".into(),
        ..Default::default()
    }
}
fn data(
    operation: &str,
    subresource: &str,
    name: &str,
    object: serde_json::Value,
) -> ConditionsData {
    ConditionsData {
        user_info: alice(),
        request_kind_group: "".into(),
        request_kind_version: "v1".into(),
        request_resource_group: "".into(),
        request_resource: "configmaps".into(),
        request_sub_resource: subresource.into(),
        name: name.into(),
        namespace: "ns".into(),
        operation: operation.into(),
        object,
        old_object: serde_json::Value::Null,
    }
}
fn is_map(decision: &ConditionsAwareDecision) -> bool {
    matches!(decision, ConditionsAwareDecision::ConditionsMap(_))
}

#[test]
fn an_update_without_a_name_has_an_unknown_name() {
    let configuration = configuration(
        true,
        &[(
            "f",
            r#"forbid (principal, action == k8s::Action::"update", resource is core::configmaps) when { resource has name && resource.name == "x" };"#,
        )],
    );
    assert!(is_map(
        &configuration.conditions_aware_authorize(&request("update", "", ""))
    ));
}
#[test]
fn a_create_on_a_subresource_takes_the_name_from_the_request_not_the_object() {
    let configuration = configuration(
        true,
        &[(
            "p",
            r#"permit (principal, action == k8s::Action::"create", resource is core::configmaps_status) when { resource has name && resource.name == "p1" && resource has request && resource.request has v1 && resource.request.v1 has x && resource.request.v1.x == "ok" };"#,
        )],
    );
    let issued = configuration.conditions_aware_authorize(&request("create", "status", "p1"));
    assert!(is_map(&issued));
    let conditions_data = data(
        "CREATE",
        "status",
        "p1",
        json!({"apiVersion":"v1","metadata":{"name":"other"},"x":"ok"}),
    );
    assert_eq!(
        configuration.evaluate_conditions(&issued, &conditions_data),
        Decision::Allow
    );
}
#[test]
fn a_create_on_a_subresource_with_a_name_is_decided_at_authorization_time() {
    let configuration = configuration(
        true,
        &[(
            "p",
            r#"permit (principal, action == k8s::Action::"create", resource is core::configmaps_status) when { resource has name && resource.name == "p1" };"#,
        )],
    );
    assert_eq!(
        configuration.conditions_aware_authorize(&request("create", "status", "p1")),
        ConditionsAwareDecision::Unconditional(Decision::Allow)
    );
    assert_eq!(
        configuration.conditions_aware_authorize(&request("create", "status", "p2")),
        ConditionsAwareDecision::Unconditional(Decision::NoOpinion)
    );
}
#[test]
fn a_create_has_a_request_object() {
    let configuration = configuration(
        true,
        &[(
            "p",
            r#"permit (principal, action == k8s::Action::"create", resource is core::configmaps) when { resource has request && resource.request has v1 && resource.request.v1 has x && resource.request.v1.x == "ok" };"#,
        )],
    );
    assert!(is_map(
        &configuration.conditions_aware_authorize(&request("create", "", ""))
    ));
}
#[test]
fn an_update_has_a_stored_object() {
    let configuration = configuration(
        true,
        &[(
            "f",
            r#"forbid (principal, action == k8s::Action::"update", resource is core::configmaps) when { resource has stored && resource.stored has v1 && resource.stored.v1 has x && resource.stored.v1.x == "bad" };"#,
        )],
    );
    assert!(is_map(
        &configuration.conditions_aware_authorize(&request("update", "", "a"))
    ));
}
#[test]
fn a_create_has_no_stored_object() {
    let configuration = configuration(
        true,
        &[(
            "f",
            r#"forbid (principal, action == k8s::Action::"create", resource is core::configmaps) when { resource has stored && resource.stored has v1 && resource.stored.v1 has x && resource.stored.v1.x == "bad" };"#,
        )],
    );
    assert_eq!(
        configuration.conditions_aware_authorize(&request("create", "", "")),
        ConditionsAwareDecision::Unconditional(Decision::NoOpinion)
    );
}
#[test]
fn a_resource_of_another_api_group_is_out_of_scope() {
    let configuration = configuration(
        true,
        &[(
            "p",
            "permit (principal, action, resource is core::configmaps);",
        )],
    );
    let mut attributes = request("create", "", "");
    attributes.api_group = "other.io".into();
    assert_eq!(
        configuration.conditions_aware_authorize(&attributes),
        ConditionsAwareDecision::Unconditional(Decision::NoOpinion)
    );
    assert!(matches!(
        configuration.builder.to_partial(&attributes),
        ToPartial::OutOfScope
    ));
}
#[test]
fn a_create_without_a_name_has_no_name_attribute() {
    let configuration = configuration(
        true,
        &[(
            "p",
            r#"permit (principal, action == k8s::Action::"create", resource is core::configmaps) when { resource has name };"#,
        )],
    );
    let issued = configuration.conditions_aware_authorize(&request("create", "", ""));
    assert!(is_map(&issued));
    assert_eq!(
        configuration
            .evaluate_conditions(&issued, &data("CREATE", "", "", json!({"apiVersion":"v1"}))),
        Decision::NoOpinion
    );
}
#[test]
fn a_condition_id_has_24_hex_digits() {
    for i in 0..400 {
        let id = condition_id(&format!("p{i}"));
        assert_eq!(id.len(), "kubernetes.cedarpolicy.com/p-".len() + 24, "{id}");
    }
}
#[test]
fn a_failure_of_the_kubernetes_builder_is_deny() {
    // the schema has no action "deletecollection": the partial request cannot be built
    let configuration = configuration(false, &[("p", "permit (principal, action, resource);")]);
    let attributes = request("deletecollection", "", "");
    assert!(matches!(
        configuration.builder.to_partial(&attributes),
        ToPartial::Failed(_)
    ));
    assert_eq!(configuration.authorize(&attributes), Decision::Deny);
}
fn key_value_set(extra: bool, open: bool) -> SchemaType {
    let mut attributes = vec![
        ("key".to_string(), SchemaType::String, true),
        ("value".to_string(), SchemaType::String, true),
    ];
    if extra {
        attributes.push(("extra".to_string(), SchemaType::String, false));
    }
    SchemaType::Set(Box::new(SchemaType::Record { attributes, open }))
}
#[test]
fn a_null_map_value_is_dropped() {
    let mut dropped = vec![];
    let converted = convert_object(
        &key_value_set(false, false),
        &json!({"a": null, "b": "x"}),
        "labels",
        &mut dropped,
    )
    .unwrap()
    .unwrap();
    assert_eq!(converted, json!([{"key":"b","value":"x"}]));
    assert_eq!(dropped.len(), 1);
}
#[test]
fn a_map_is_not_a_set_of_three_attribute_records() {
    assert!(convert_object(
        &key_value_set(true, false),
        &json!({"a": "x"}),
        "p",
        &mut vec![]
    )
    .is_err());
}
#[test]
fn a_map_is_not_a_set_of_open_records() {
    assert!(convert_object(
        &key_value_set(false, true),
        &json!({"a": "x"}),
        "p",
        &mut vec![]
    )
    .is_err());
}
#[test]
fn a_map_needs_key_and_value_records() {
    for names in [("key", "other"), ("other", "value")] {
        let set_type = SchemaType::Set(Box::new(SchemaType::Record {
            attributes: vec![
                (names.0.into(), SchemaType::String, true),
                (names.1.into(), SchemaType::String, true),
            ],
            open: false,
        }));
        assert!(
            convert_object(&set_type, &json!({"a": "x"}), "p", &mut vec![]).is_err(),
            "{names:?}"
        );
    }
}
#[test]
fn a_residual_policy_has_exactly_one_condition() {
    let one = json!({"effect":"permit","principal":{"op":"All"},"action":{"op":"All"},"resource":{"op":"All"},"conditions":[{"kind":"when","body":{"Value":true}}]});
    let two = json!({"effect":"permit","principal":{"op":"All"},"action":{"op":"All"},"resource":{"op":"All"},"conditions":[{"kind":"when","body":{"Value":true}},{"kind":"when","body":{"Value":true}}]});
    assert!(decode(&one.to_string()).is_some());
    assert!(decode(&two.to_string()).is_none());
}
#[test]
fn an_attribute_without_a_required_flag_is_required() {
    let schema_json = json!({"ns":{"entityTypes":{"E":{"shape":{"type":"Record","attributes":{"a":{"type":"String"}}}}}}});
    let schema_types = SchemaTypes::from_schema_json(&schema_json);
    assert_eq!(
        schema_types.entity_shape("ns::E").unwrap(),
        SchemaType::Record {
            attributes: vec![("a".into(), SchemaType::String, true)],
            open: false
        }
    );
}
#[test]
fn the_bool_type_name_is_accepted() {
    let schema_json = json!({"ns":{"entityTypes":{"E":{"shape":{"type":"Record","attributes":{"a":{"type":"Bool"}}}}}}});
    assert!(SchemaTypes::from_schema_json(&schema_json)
        .entity_shape("ns::E")
        .is_ok());
}
#[test]
fn a_delete_has_no_request_object() {
    let configuration = configuration(
        true,
        &[(
            "f",
            r#"forbid (principal, action == k8s::Action::"delete", resource is core::configmaps) when { resource has request && resource.request has v1 && resource.request.v1 has x && resource.request.v1.x == "bad" };"#,
        )],
    );
    assert_eq!(
        configuration.conditions_aware_authorize(&request("delete", "", "a")),
        ConditionsAwareDecision::Unconditional(Decision::NoOpinion)
    );
}
#[test]
fn a_create_on_a_subresource_without_a_name_has_no_name() {
    let configuration = configuration(
        true,
        &[(
            "f",
            r#"forbid (principal, action == k8s::Action::"create", resource is core::configmaps_status) when { resource has name && resource.name == "o" };"#,
        )],
    );
    let issued = configuration.conditions_aware_authorize(&request("create", "status", ""));
    assert!(is_map(&issued));
    assert_eq!(
        configuration.evaluate_conditions(
            &issued,
            &data(
                "CREATE",
                "status",
                "",
                json!({"apiVersion":"v1","metadata":{"name":"o"}})
            )
        ),
        Decision::NoOpinion
    );
}

/// Strings of the object are converted unchanged: no trimming.
#[test]
fn strings_of_the_object_are_converted_unchanged() {
    let configuration = configuration(
        true,
        &[(
            "p",
            r#"permit (principal, action == k8s::Action::"update", resource is core::configmaps) when { resource has request && resource.request has v1 && resource.request.v1 has x && resource.request.v1.x == " padded " };"#,
        )],
    );
    let issued = configuration.conditions_aware_authorize(&request("update", "", "cm"));
    assert!(is_map(&issued));
    let conditions_data = data(
        "UPDATE",
        "",
        "cm",
        json!({"apiVersion": "v1", "x": " padded "}),
    );
    assert_eq!(
        configuration.evaluate_conditions(&issued, &conditions_data),
        Decision::Allow
    );
    let trimmed = data(
        "UPDATE",
        "",
        "cm",
        json!({"apiVersion": "v1", "x": "padded"}),
    );
    assert_eq!(
        configuration.evaluate_conditions(&issued, &trimmed),
        Decision::NoOpinion
    );
}
