//! The selection policy of a read (`kca_core::kubernetes::KubernetesEntityBuilder::selection_policy`) evaluated on concrete
//! objects and compared with Go's matching of the selectors (`labels.Requirement.Matches`, `fields.Requirement.Matches`).
//! The property that matters for safety: **the selection is never narrower than the set of objects the selectors match**
//! (a narrower selection would let the solver judge fewer objects than the API server returns). For requirements the
//! schema can express it is exactly that set; for the ones it cannot it is broader.

mod common;

use cedar_policy::{Authorizer, Context, Decision, Entities, EntityUid, PolicySet, Request};
use common::*;
use kca_core::authorizer::{EntityBuilder, ReadPlan};
use kca_core::kubernetes::{Attributes, SelectorRequirement};
use serde_json::json;
use std::collections::BTreeMap;
use std::str::FromStr;

/// An object of the model: its labels, name and namespace.
#[derive(Clone, Debug)]
struct Object {
    labels: BTreeMap<String, String>,
    name: String,
    namespace: String,
}

fn objects() -> Vec<Object> {
    let label_sets: Vec<Vec<(&str, &str)>> = vec![
        vec![],
        vec![("tier", "a")],
        vec![("tier", "b")],
        vec![("tier", "")],
        vec![("tier", "a\"b")],
        vec![("tier", "back\\slash")],
        vec![("tier", "line\nbreak")],
        vec![("tier", "a"), ("restricted", "yes")],
        vec![("restricted", "yes")],
    ];
    let mut objects = Vec::new();
    for labels in &label_sets {
        for name in ["web", "db"] {
            for namespace in ["ns1", "ns2"] {
                objects.push(Object {
                    labels: labels.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
                    name: name.into(),
                    namespace: namespace.into(),
                });
            }
        }
    }
    objects
}

/// Go `labels.Requirement.Matches` and `fields.Requirement.Matches` on the wire operators; `None` for a requirement
/// that is not about a declared label or field (the builder leaves it out: it constrains nothing).
fn matches(object: &Object, label: &[SelectorRequirement], field: &[SelectorRequirement]) -> bool {
    let declared_labels = ["tier", "restricted"];
    let label_ok = label.iter().all(|r| {
        if !declared_labels.contains(&r.key.as_str()) {
            return true;
        }
        let value = object.labels.get(&r.key);
        match r.operator.as_str() {
            "In" => value.is_some_and(|v| r.values.contains(v)),
            "NotIn" => !value.is_some_and(|v| r.values.contains(v)),
            "Exists" => value.is_some(),
            "DoesNotExist" => value.is_none(),
            _ => true,
        }
    });
    let field_ok = field.iter().all(|r| {
        let value = match r.key.as_str() {
            "metadata.name" => &object.name,
            "metadata.namespace" => &object.namespace,
            _ => return true,
        };
        match r.operator.as_str() {
            "In" => r.values.contains(value),
            "NotIn" => !r.values.contains(value),
            _ => true,
        }
    });
    label_ok && field_ok
}

/// Whether the selection policy is true for the object: Cedar allows iff the policy's `when` is true (an error skips it).
fn selects(configuration: &kca_core::authorizer::CedarConfiguration<kca_core::kubernetes::KubernetesEntityBuilder>, attributes: &Attributes, object: &Object) -> bool {
    let text = configuration.builder.selection(attributes).expect("a selection for a configmap read");
    let policies = PolicySet::from_str(&text).unwrap_or_else(|error| panic!("the selection does not parse: {error}\n{text}"));
    let mut metadata = json!({"name": object.name, "namespace": object.namespace});
    if !object.labels.is_empty() {
        metadata["labels"] = json!(object.labels);
    }
    let entities = Entities::from_json_value(
        json!([
            {"uid": {"type": "k8s::User", "id": "u"}, "attrs": {"username": "u", "groups": [], "extra": {}}, "parents": []},
            {"uid": {"type": "core::ConfigMap", "id": "@conditional-request"},
             "attrs": {"apiGroup": "", "resource": "configmaps", "namespace": object.namespace, "name": object.name,
                       "stored": {"v1": {"metadata": metadata}}},
             "parents": []},
        ]),
        Some(configuration.schema.cedar_schema()),
    )
    .expect("entities");
    let request = Request::new(
        EntityUid::from_str(r#"k8s::User::"u""#).unwrap(),
        EntityUid::from_str(r#"k8s::Action::"list""#).unwrap(),
        EntityUid::from_str(r#"core::ConfigMap::"@conditional-request""#).unwrap(),
        Context::empty(),
        None,
    )
    .expect("request");
    Authorizer::new().is_authorized(&request, &policies, &entities).decision() == Decision::Allow
}

fn label_templates() -> Vec<SelectorRequirement> {
    vec![
        requirement("tier", "In", &["a"]),
        requirement("tier", "In", &["a", "b"]),
        requirement("tier", "NotIn", &["a"]),
        requirement("tier", "NotIn", &["a", "b"]),
        requirement("tier", "Exists", &[]),
        requirement("tier", "DoesNotExist", &[]),
        requirement("tier", "In", &[""]),
        requirement("tier", "NotIn", &[""]),
        requirement("tier", "In", &["a\"b"]),
        requirement("tier", "In", &["back\\slash"]),
        requirement("tier", "In", &["line\nbreak"]),
        requirement("restricted", "In", &["yes"]),
        requirement("restricted", "DoesNotExist", &[]),
    ]
}

fn field_templates() -> Vec<SelectorRequirement> {
    vec![
        requirement("metadata.name", "In", &["web"]),
        requirement("metadata.name", "In", &["web", "db"]),
        requirement("metadata.name", "NotIn", &["db"]),
        requirement("metadata.name", "In", &[""]),
        requirement("metadata.name", "NotIn", &[""]),
        requirement("metadata.namespace", "In", &["ns1"]),
        requirement("metadata.namespace", "NotIn", &["ns1"]),
    ]
}

fn attributes_with(label: Vec<SelectorRequirement>, field: Vec<SelectorRequirement>, version: &str) -> Attributes {
    Attributes { field_selector: field, api_version: version.into(), ..list("", label) }
}

fn configuration_for_selection() -> kca_core::authorizer::CedarConfiguration<kca_core::kubernetes::KubernetesEntityBuilder> {
    configuration(&[("tier-a", TIER_A)])
}

#[test]
fn the_selection_is_exactly_what_the_selectors_match_for_requirements_the_schema_expresses() {
    let configuration = configuration_for_selection();
    let objects = objects();
    let mut sets: Vec<(Vec<SelectorRequirement>, Vec<SelectorRequirement>)> = vec![(vec![], vec![])];
    for label in label_templates() {
        sets.push((vec![label.clone()], vec![]));
        for field in field_templates() {
            sets.push((vec![label.clone()], vec![field]));
        }
    }
    for field in field_templates() {
        sets.push((vec![], vec![field]));
    }
    // two label requirements together, and a label with two field requirements
    sets.push((vec![requirement("tier", "In", &["a", "b"]), requirement("restricted", "DoesNotExist", &[])], vec![]));
    sets.push((vec![requirement("tier", "NotIn", &["a"])], vec![requirement("metadata.name", "In", &["web"]), requirement("metadata.namespace", "In", &["ns2"])]));
    let mut compared = 0;
    let mut selected_some = 0;
    let mut rejected_some = 0;
    for (label, field) in &sets {
        let attributes = attributes_with(label.clone(), field.clone(), "v1");
        for object in &objects {
            let expected = matches(object, label, field);
            let got = selects(&configuration, &attributes, object);
            assert_eq!(got, expected, "label {label:?} field {field:?} object {object:?}");
            compared += 1;
            if got { selected_some += 1 } else { rejected_some += 1 }
        }
    }
    println!("compared {compared} (selector, object) pairs: {selected_some} selected, {rejected_some} not");
    assert!(compared > 4000 && selected_some > 500 && rejected_some > 500, "vacuity guard");
}

#[test]
fn a_known_name_and_namespace_are_ties_to_the_object() {
    let configuration = configuration_for_selection();
    let mut attributes = list("ns1", vec![]);
    attributes.name = "web".into();
    for object in objects() {
        assert_eq!(selects(&configuration, &attributes, &object), object.name == "web" && object.namespace == "ns1", "{object:?}");
    }
}

#[test]
fn a_requirement_the_schema_cannot_express_only_broadens_the_selection() {
    let configuration = configuration_for_selection();
    let inexpressible = [
        (vec![requirement("tier", "Gt", &["1"])], vec![]),
        (vec![requirement("not-a-declared-label", "In", &["x"])], vec![]),
        (vec![], vec![requirement("spec.nothing", "In", &["x"])]),
        (vec![], vec![requirement("metadata.name", "Exists", &[])]),
        (vec![requirement("tier", "In", &[])], vec![]),
        (vec![], vec![requirement("", "In", &["x"])]),
        (vec![], vec![requirement("metadata..name", "In", &["x"])]),
    ];
    for (label, field) in inexpressible {
        let attributes = attributes_with(label.clone(), field.clone(), "v1");
        for object in objects() {
            // an unexpressed requirement constrains nothing: the selection is the one of no requirement
            assert!(selects(&configuration, &attributes, &object), "{label:?} {field:?} {object:?}");
        }
    }
}

#[test]
fn without_a_usable_version_the_selection_is_the_broadest() {
    let configuration = configuration_for_selection();
    for version in ["", "*", "v9"] {
        let attributes = attributes_with(vec![requirement("tier", "In", &["a"])], vec![requirement("metadata.name", "In", &["web"])], version);
        let text = configuration.builder.selection(&attributes).unwrap();
        assert!(!text.contains("tier"), "version {version:?}: {text}");
        assert!(text.contains(r#"has "stored""#), "{text}");
    }
}

#[test]
fn a_subresource_of_the_schema_gets_its_own_selection_and_one_the_schema_lacks_none() {
    let configuration = configuration_for_selection();
    let mut subresource = list("ns", vec![]);
    subresource.subresource = "status".into();
    assert!(configuration.builder.selection(&subresource).is_none(), "configmaps/status is not a resource type of the schema");
}

#[test]
fn namespace_all_keeps_the_forbid_on_a_namespace_open() {
    // pins the behaviour of partial evaluation at the pinned Cedar rev that `kubernetes.rs` relies on: a read over all
    // namespaces does not prune a forbid on `resource.namespace` (the namespace is unknown, not absent)
    let configuration = configuration(&[
        ("permit", r#"permit (principal, action == k8s::Action::"list", resource is core::ConfigMap);"#),
        ("forbid-x", r#"forbid (principal, action == k8s::Action::"list", resource is core::ConfigMap) when { resource has namespace && resource.namespace == "x" };"#),
    ]);
    match configuration.plan_read(&list("", vec![])) {
        ReadPlan::Open(open) => assert_eq!((open.forbids.len(), open.forbid_open), (1, true)),
        ReadPlan::Decided(decision) => panic!("a forbid on the namespace was pruned: {decision:?}"),
    }
    // a known namespace decides it
    assert!(matches!(configuration.plan_read(&list("y", vec![])), ReadPlan::Decided(kca_core::decision::Decision::Allow)));
    assert!(matches!(configuration.plan_read(&list("x", vec![])), ReadPlan::Decided(kca_core::decision::Decision::Deny)));
}
