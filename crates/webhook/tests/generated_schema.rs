//! The generated schema of the local cluster (`localdev/mount/e2e.cedarschema`, written by `schema_gen` of
//! `crates/schema` from a v1.38.0-rc.0 cluster) maps every resource the generator named, and loads with the
//! policies of the local flow and of the e2e harness, unchanged from the earlier demo.

use kca_core::decision::Decision;
use kca_core::kubernetes::{Attributes, UserInfo};
use kubernetes_cedar_authorizer::config::{load_texts, resource_types_of_schema};

const SCHEMA: &str = include_str!("../../../localdev/mount/e2e.cedarschema");

#[test]
fn every_lower_case_entity_type_of_a_group_namespace_is_a_resource_type() {
    let resource_types = resource_types_of_schema(SCHEMA).unwrap();
    // the generator names a resource type `resource.replace("/", "_")` in the namespace of its group
    let (mut annotated, mut in_group, mut expected) = (false, false, 0);
    for line in SCHEMA.lines() {
        if line.starts_with("namespace ") {
            in_group = annotated;
        }
        annotated = line.starts_with("@apiGroup(");
        if let Some(name) = line.strip_prefix("  entity ") {
            if in_group && name.starts_with(|c: char| c.is_ascii_lowercase()) {
                expected += 1;
            }
        }
    }
    assert!(expected > 100, "{expected}");
    assert_eq!(resource_types.len(), expected);
    let find = |group: &str, resource: &str, subresource: &str| {
        resource_types
            .iter()
            .find(|t| {
                t.api_group == group && t.resource == resource && t.subresource == subresource
            })
            .map(|t| t.entity_type.clone())
    };
    assert_eq!(find("", "pods", "").as_deref(), Some("core::pods"));
    assert_eq!(find("", "pods", "exec").as_deref(), Some("core::pods_exec"));
    assert_eq!(
        find("", "serviceaccounts", "token").as_deref(),
        Some("core::serviceaccounts_token")
    );
    assert_eq!(
        find("apps", "deployments", "scale").as_deref(),
        Some("apps::deployments_scale")
    );
    assert_eq!(
        find("rbac.authorization.k8s.io", "roles", "").as_deref(),
        Some("io::k8s::authorization::rbac::roles")
    );
}

#[test]
fn the_policies_of_the_demo_and_the_e2e_harness_load() {
    for (name, policies) in [
        (
            "localdev",
            include_str!("../../../localdev/mount/policies/e2e.cedar"),
        ),
        (
            "demo",
            include_str!("../../../tests/e2e/testfiles/demo.cedar"),
        ),
        (
            "rbac",
            include_str!("../../../tests/e2e/testfiles/rbac.cedar"),
        ),
        (
            "conditional",
            include_str!("../../../tests/e2e/testfiles/conditional.cedar"),
        ),
        (
            "reads",
            include_str!("../../../tests/e2e/testfiles/reads.cedar"),
        ),
    ] {
        load_texts(SCHEMA, policies).unwrap_or_else(|error| panic!("{name}: {error}"));
    }
}

/// A policy that still names a resource type by its kind does not validate, so the webhook does not start.
#[test]
fn a_policy_with_a_kind_name_stops_the_start() {
    let error = load_texts(
        SCHEMA,
        r#"permit (principal, action == k8s::Action::"create", resource is core::Secret);"#,
    )
    .err()
    .expect("refused");
    assert!(error.contains("do not validate"), "{error}");
}

/// The renamed policy answers as the demo does: alice may create a basic-auth secret, and the condition is
/// on the request object.
#[test]
fn the_demo_secret_policy_answers_on_the_generated_schema() {
    let authorizer = load_texts(
        SCHEMA,
        include_str!("../../../localdev/mount/policies/e2e.cedar"),
    )
    .unwrap();
    let attributes = |user: &str| Attributes {
        user: UserInfo {
            username: user.into(),
            groups: vec!["system:authenticated".into()],
            ..Default::default()
        },
        verb: "create".into(),
        resource: "secrets".into(),
        namespace: "default".into(),
        api_version: "v1".into(),
        ..Default::default()
    };
    assert!(!authorizer
        .conditions_aware_authorize(&attributes("alice"))
        .is_unconditional());
    assert_eq!(
        authorizer.authorize(&attributes("bob")),
        Decision::NoOpinion
    );
}

/// On the generated schema a read's field selectors on the namespace and the name narrow through the resource
/// itself: the namespace entity by its uid (the namespace name) and its `name`, so that a forbid on
/// `resource.namespace == k8s::Namespace::"kube-system"` cannot apply to a read that leaves that namespace out.
#[test]
fn a_read_selects_by_the_namespace_entity_and_the_labels_map() {
    use kca_core::authorizer::EntityBuilder;
    use kca_core::kubernetes::{KubernetesEntityBuilder, SelectorRequirement};
    let builder =
        KubernetesEntityBuilder::new(SCHEMA, resource_types_of_schema(SCHEMA).unwrap()).unwrap();
    let requirement = |key: &str, operator: &str, values: &[&str]| SelectorRequirement {
        key: key.into(),
        operator: operator.into(),
        values: values.iter().map(|value| value.to_string()).collect(),
    };
    let attributes = Attributes {
        user: UserInfo {
            username: "alice".into(),
            ..Default::default()
        },
        verb: "list".into(),
        resource: "configmaps".into(),
        api_version: "v1".into(),
        field_selector: vec![requirement("metadata.namespace", "NotIn", &["kube-system"])],
        label_selector: vec![requirement("tier", "In", &["a"])],
        ..Default::default()
    };
    let selection = builder.selection(&attributes).expect("a selection");
    // NotIn: neither the uid nor the name is listed (not "not both", which a namespace entity named otherwise
    // than its uid would satisfy)
    assert!(
        selection.contains(r#"!([k8s::Namespace::"kube-system"].contains("#)
            && selection.contains(r#"!(["kube-system"].contains("#),
        "{selection}"
    );
    assert!(selection.contains(r#".hasTag("tier")"#), "{selection}");
    assert!(
        selection.contains(r#"["stored"]["metadata"]"#),
        "{selection}"
    );
}
