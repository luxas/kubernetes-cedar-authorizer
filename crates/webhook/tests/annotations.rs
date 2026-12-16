//! The resource mapping comes from the schema as the schema generator names it: `@apiGroup` on a
//! namespace, and in it an entity type named `<resource>` or `<resource>_<subresource>`.

use kca_core::kubernetes::ResourceType;
use kubernetes_cedar_authorizer::config::resource_types_of_schema;

const PRINCIPALS: &str = r#"
namespace k8s {
  entity User = { "username": String, "groups": Set<String>, "uid"?: String };
  entity Resource = { "apiGroup": String, "resourceCombined": String };
  action "create" appliesTo { principal: [User], resource: [core::configmaps], context: {} };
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
fn the_names_give_the_resource_types() {
    let text = schema(
        r#"@apiGroup("")
namespace core {
  entity configmaps = { "apiGroup": String, "resourceCombined": String };
  entity configmaps_status = { "apiGroup": String, "resourceCombined": String };
  entity serviceaccounts_token = { "apiGroup": String, "resourceCombined": String };
  entity V1ConfigMap = { "x": String };
  entity StringToStringMap = { "keys": Set<String> } tags String;
}
@apiGroup("apps")
namespace apps {
  entity deployments = { "apiGroup": String, "resourceCombined": String };
}
@apiGroup("rbac.authorization.k8s.io")
namespace io::k8s::authorization::rbac {
  entity roles = { "apiGroup": String, "resourceCombined": String };
}"#,
    );
    let mut got = resource_types_of_schema(&text).unwrap();
    got.sort_by(|a, b| a.entity_type.cmp(&b.entity_type));
    assert_eq!(
        got,
        [
            resource_type("apps", "deployments", "", "apps::deployments"),
            resource_type("", "configmaps", "", "core::configmaps"),
            resource_type("", "configmaps", "status", "core::configmaps_status"),
            resource_type(
                "",
                "serviceaccounts",
                "token",
                "core::serviceaccounts_token"
            ),
            resource_type(
                "rbac.authorization.k8s.io",
                "roles",
                "",
                "io::k8s::authorization::rbac::roles"
            ),
        ]
    );
}

/// Names that are not `<resource>[_<subresource>]` of lower-case letters and digits are no resource
/// types: a request never reaches them.
#[test]
fn other_names_are_no_resource_types() {
    for name in [
        "ConfigMap",
        "config_maps_status",
        "configmaps_",
        "_status",
        "configMaps",
    ] {
        let text = schema(&format!(
            "@apiGroup(\"\")\nnamespace core {{\n  entity pods = {{ \"apiGroup\": String }};\n  entity {name} = {{ \"apiGroup\": String }};\n}}"
        ));
        let got = resource_types_of_schema(&text).unwrap();
        assert_eq!(got, [resource_type("", "pods", "", "core::pods")], "{name}");
    }
}

/// A leftover annotation of the earlier mapping is refused rather than ignored: it could disagree with
/// the name.
#[test]
fn a_resource_annotation_stops_the_start() {
    for annotation in [r#"@resource("configmaps")"#, r#"@subresource("status")"#] {
        let text = schema(&format!(
            "@apiGroup(\"\")\nnamespace core {{\n  {annotation} entity configmaps = {{ \"apiGroup\": String }};\n}}"
        ));
        let error = resource_types_of_schema(&text).unwrap_err();
        assert!(
            error.contains("core::configmaps") && error.contains("remove the annotation"),
            "{error}"
        );
    }
}

/// An entity type with the attributes of a resource in a namespace without `@apiGroup` would validate
/// policies that never apply: refused. The namespaces of the generator that have such types without a
/// group (`k8s::Resource`) are allowed.
#[test]
fn a_resource_in_a_namespace_without_api_group_stops_the_start() {
    let text = schema(
        r#"@apiGroup("")
namespace core {
  entity pods = { "apiGroup": String };
}
namespace com::example {
  entity widgets = { "apiGroup": String, "resourceCombined": String };
}"#,
    );
    let error = resource_types_of_schema(&text).unwrap_err();
    assert!(
        error.contains("com::example::widgets") && error.contains("@apiGroup"),
        "{error}"
    );
    let without =
        schema("@apiGroup(\"\")\nnamespace core {\n  entity pods = { \"apiGroup\": String };\n}");
    assert!(resource_types_of_schema(&without).is_ok());
}

#[test]
fn a_schema_without_resource_types_stops_the_start() {
    let text = schema(
        r#"namespace core {
  entity configmaps = { "x": String };
}"#,
    );
    let error = resource_types_of_schema(&text).unwrap_err();
    assert!(error.contains("no resource type"), "{error}");
}

#[test]
fn an_api_group_that_cannot_be_one_stops_the_start() {
    let with = |group: &str| {
        resource_types_of_schema(&schema(&format!(
            "{group}\nnamespace core {{\n  entity configmaps = {{ \"apiGroup\": String }};\n}}"
        )))
    };
    // the accepted forms: the core group written as "" or with no value, a group with dots
    assert!(with(r#"@apiGroup("")"#).is_ok());
    assert!(with("@apiGroup").is_ok());
    assert!(with(r#"@apiGroup("rbac.authorization.k8s.io")"#).is_ok());
    for group in [r#"@apiGroup("apps/v1")"#, r#"@apiGroup("Apps")"#] {
        let error = with(group).unwrap_err();
        assert!(error.contains("@apiGroup"), "{error}");
    }
}
