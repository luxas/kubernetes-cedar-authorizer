//! The resource mapping comes from annotations of the schema: `@apiGroup` on a namespace, `@resource` and
//! `@subresource` on an entity type.

use kca_core::kubernetes::ResourceType;
use kubernetes_cedar_authorizer::config::resource_types_of_schema;

const PRINCIPALS: &str = r#"
namespace k8s {
  entity User = { "username": String, "groups": Set<String>, "uid"?: String };
  action "create" appliesTo { principal: [User], resource: [core::ConfigMap], context: {} };
}
"#;

fn schema(core: &str) -> String {
    format!("{PRINCIPALS}\n{core}")
}

fn resource_type(
    api_group: &str,
    resource: &str,
    subresource: &str,
    entity_type: &str,
) -> ResourceType {
    ResourceType {
        api_group: api_group.into(),
        resource: resource.into(),
        subresource: subresource.into(),
        entity_type: entity_type.into(),
    }
}

#[test]
fn the_annotations_give_the_resource_types() {
    let text = schema(
        r#"@apiGroup("")
namespace core {
  @resource("configmaps") entity ConfigMap = { "apiGroup": String, "resource": String };
  @resource("configmaps") @subresource("status") entity ConfigMapStatus = { "apiGroup": String, "resource": String };
  entity NotAResource = { "x": String };
}
@apiGroup("apps")
namespace apps {
  @resource("deployments") entity Deployment = { "apiGroup": String, "resource": String };
}"#,
    );
    let mut got = resource_types_of_schema(&text).unwrap();
    got.sort_by(|a, b| a.entity_type.cmp(&b.entity_type));
    assert_eq!(
        got,
        [
            resource_type("apps", "deployments", "", "apps::Deployment"),
            resource_type("", "configmaps", "", "core::ConfigMap"),
            resource_type("", "configmaps", "status", "core::ConfigMapStatus"),
        ]
    );
}

#[test]
fn a_resource_in_a_namespace_without_api_group_stops_the_start() {
    let text = schema(
        r#"namespace core {
  @resource("configmaps") entity ConfigMap = { "apiGroup": String, "resource": String };
}"#,
    );
    let error = resource_types_of_schema(&text).unwrap_err();
    assert!(
        error.contains("core::ConfigMap") && error.contains("@apiGroup"),
        "{error}"
    );
}

#[test]
fn two_entity_types_for_one_resource_stop_the_start() {
    let text = schema(
        r#"@apiGroup("")
namespace core {
  @resource("configmaps") entity ConfigMap = { "apiGroup": String, "resource": String };
  @resource("configmaps") entity OtherConfigMap = { "apiGroup": String, "resource": String };
}"#,
    );
    let error = resource_types_of_schema(&text).unwrap_err();
    assert!(error.contains("two entity types"), "{error}");
}

#[test]
fn a_schema_without_resource_annotations_stops_the_start() {
    let text = schema(
        r#"@apiGroup("")
namespace core {
  entity ConfigMap = { "apiGroup": String, "resource": String };
}"#,
    );
    let error = resource_types_of_schema(&text).unwrap_err();
    assert!(error.contains("no entity type has a @resource"), "{error}");
}

/// One schema with a single annotated entity type in the core group.
fn with(group: &str, annotations: &str) -> Result<Vec<ResourceType>, String> {
    resource_types_of_schema(&schema(&format!(
        "{group}\nnamespace core {{\n  {annotations} entity ConfigMap = {{ \"apiGroup\": String, \"resource\": String }};\n}}"
    )))
}

#[test]
fn an_annotation_that_cannot_name_a_resource_stops_the_start() {
    // the accepted forms: the core group written as "" or with no value, a group with dots
    assert!(with(r#"@apiGroup("")"#, r#"@resource("configmaps")"#).is_ok());
    assert!(with("@apiGroup", r#"@resource("configmaps")"#).is_ok());
    assert!(with(
        r#"@apiGroup("rbac.authorization.k8s.io")"#,
        r#"@resource("roles") @subresource("status")"#
    )
    .is_ok());
    for annotations in [
        r#"@resource("")"#,
        "@resource",
        r#"@resource("ConfigMaps")"#,
        r#"@resource("config/maps")"#,
        r#"@resource("configmaps") @subresource("")"#,
        r#"@resource("configmaps") @subresource("Status")"#,
        // a typo of @resource leaves the entity type unmapped, and the @subresource names no resource
        r#"@resources("configmaps") @subresource("status")"#,
    ] {
        // another entity type keeps the schema from having no resource at all
        let text = schema(&format!(
            "@apiGroup(\"\")\nnamespace core {{\n  @resource(\"pods\") entity Pod = {{ \"apiGroup\": String }};\n  {annotations} entity ConfigMap = {{ \"apiGroup\": String }};\n}}"
        ));
        assert!(
            resource_types_of_schema(&text).is_err(),
            "{annotations} must not load"
        );
    }
    for group in [r#"@apiGroup("apps/v1")"#, r#"@apiGroup("Apps")"#] {
        let error = with(group, r#"@resource("configmaps")"#).unwrap_err();
        assert!(error.contains("@apiGroup"), "{error}");
    }
}
