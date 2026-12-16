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
    /// `None`: the object has no namespace (a cluster-scoped object seen by a read over all namespaces).
    namespace: Option<String>,
    /// `data.mode`, an optional String field the schema declares.
    mode: Option<String>,
}

fn objects() -> Vec<Object> {
    let label_sets: Vec<Vec<(&str, &str)>> = vec![
        vec![],
        vec![("tier", "a")],
        vec![("tier", "")],
        vec![("tier", "a\"b")],
        vec![("tier", "back\\slash")],
        vec![("tier", "line\nbreak")],
        vec![("tier", "a"), ("restricted", "yes")],
    ];
    let mut objects = Vec::new();
    for labels in &label_sets {
        for name in ["web", "db"] {
            for namespace in [Some("ns1"), Some("ns2"), None] {
                for mode in [None, Some("x"), Some("")] {
                    objects.push(Object {
                        labels: labels
                            .iter()
                            .map(|(k, v)| (k.to_string(), v.to_string()))
                            .collect(),
                        name: name.into(),
                        namespace: namespace.map(String::from),
                        mode: mode.map(String::from),
                    });
                }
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
        // an absent field is the empty string (Go `fields.Set.Get`)
        let empty = String::new();
        let value = match r.key.as_str() {
            "metadata.name" => &object.name,
            "metadata.namespace" => object.namespace.as_ref().unwrap_or(&empty),
            "data.mode" => object.mode.as_ref().unwrap_or(&empty),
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

/// The selection policy of the attributes, parsed once.
fn selection_of(
    configuration: &kca_core::authorizer::CedarConfiguration<
        kca_core::kubernetes::KubernetesEntityBuilder,
    >,
    attributes: &Attributes,
) -> PolicySet {
    let text = configuration
        .builder
        .selection(attributes)
        .expect("a selection for a configmap read");
    PolicySet::from_str(&text)
        .unwrap_or_else(|error| panic!("the selection does not parse: {error}\n{text}"))
}

/// Whether the selection policy is true for the object: Cedar allows iff the policy's `when` is true (an error skips it).
/// The attributes of the resource entity are the object's own (the ties of the selection hold by construction).
fn selects(
    configuration: &kca_core::authorizer::CedarConfiguration<
        kca_core::kubernetes::KubernetesEntityBuilder,
    >,
    policies: &PolicySet,
    object: &Object,
) -> bool {
    let mut metadata = json!({"name": object.name});
    if let Some(namespace) = &object.namespace {
        metadata["namespace"] = json!(namespace);
    }
    if !object.labels.is_empty() {
        metadata["labels"] = json!(object.labels);
    }
    let mut version = json!({"metadata": metadata});
    if let Some(mode) = &object.mode {
        version["data"] = json!({"mode": mode});
    }
    let mut resource = json!({"apiGroup": "", "resource": "configmaps", "name": object.name, "stored": {"v1": version}});
    if let Some(namespace) = &object.namespace {
        resource["namespace"] = json!(namespace);
    }
    let entities = Entities::from_json_value(
        json!([
            {"uid": {"type": "k8s::User", "id": "u"}, "attrs": {"username": "u", "groups": [], "extra": {}}, "parents": []},
            {"uid": {"type": "core::configmaps", "id": "@conditional-request"}, "attrs": resource, "parents": []},
        ]),
        Some(configuration.schema.cedar_schema()),
    )
    .expect("entities");
    let request = Request::new(
        EntityUid::from_str(r#"k8s::User::"u""#).unwrap(),
        EntityUid::from_str(r#"k8s::Action::"list""#).unwrap(),
        EntityUid::from_str(r#"core::configmaps::"@conditional-request""#).unwrap(),
        Context::empty(),
        None,
    )
    .expect("request");
    Authorizer::new()
        .is_authorized(&request, policies, &entities)
        .decision()
        == Decision::Allow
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
        requirement("metadata.namespace", "In", &[""]),
        requirement("metadata.namespace", "NotIn", &[""]),
        // an optional String field the objects may lack
        requirement("data.mode", "In", &["x"]),
        requirement("data.mode", "NotIn", &["x"]),
        requirement("data.mode", "In", &[""]),
        requirement("data.mode", "NotIn", &[""]),
        requirement("data.mode", "In", &["x", ""]),
    ]
}

fn attributes_with(
    label: Vec<SelectorRequirement>,
    field: Vec<SelectorRequirement>,
    version: &str,
) -> Attributes {
    Attributes {
        field_selector: field,
        api_version: version.into(),
        ..list("", label)
    }
}

fn configuration_for_selection(
) -> kca_core::authorizer::CedarConfiguration<kca_core::kubernetes::KubernetesEntityBuilder> {
    configuration(&[("tier-a", TIER_A)])
}

#[test]
fn the_selection_is_exactly_what_the_selectors_match_for_requirements_the_schema_expresses() {
    let configuration = configuration_for_selection();
    let objects = objects();
    let mut sets: Vec<(Vec<SelectorRequirement>, Vec<SelectorRequirement>)> =
        vec![(vec![], vec![])];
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
    sets.push((
        vec![
            requirement("tier", "In", &["a", "b"]),
            requirement("restricted", "DoesNotExist", &[]),
        ],
        vec![],
    ));
    sets.push((
        vec![requirement("tier", "NotIn", &["a"])],
        vec![
            requirement("metadata.name", "In", &["web"]),
            requirement("metadata.namespace", "In", &["ns2"]),
        ],
    ));
    let mut compared = 0;
    let mut selected_some = 0;
    let mut rejected_some = 0;
    for (label, field) in &sets {
        let attributes = attributes_with(label.clone(), field.clone(), "v1");
        let policies = selection_of(&configuration, &attributes);
        for object in &objects {
            let expected = matches(object, label, field);
            let got = selects(&configuration, &policies, object);
            assert_eq!(
                got, expected,
                "label {label:?} field {field:?} object {object:?}"
            );
            compared += 1;
            if got {
                selected_some += 1
            } else {
                rejected_some += 1
            }
        }
    }
    println!("compared {compared} (selector, object) pairs: {selected_some} selected, {rejected_some} not");
    assert!(
        compared > 10000 && selected_some > 1000 && rejected_some > 1000,
        "vacuity guard"
    );
}

#[test]
fn a_known_name_and_namespace_are_ties_to_the_object() {
    let configuration = configuration_for_selection();
    let mut attributes = list("ns1", vec![]);
    attributes.name = "web".into();
    let policies = selection_of(&configuration, &attributes);
    for object in objects() {
        assert_eq!(
            selects(&configuration, &policies, &object),
            object.name == "web" && object.namespace.as_deref() == Some("ns1"),
            "{object:?}"
        );
    }
}

#[test]
fn a_requirement_the_schema_cannot_express_only_broadens_the_selection() {
    let configuration = configuration_for_selection();
    let inexpressible = [
        (vec![requirement("tier", "Gt", &["1"])], vec![]),
        (
            vec![requirement("not-a-declared-label", "In", &["x"])],
            vec![],
        ),
        (vec![], vec![requirement("spec.nothing", "In", &["x"])]),
        (vec![], vec![requirement("metadata.name", "Exists", &[])]),
        (vec![requirement("tier", "In", &[])], vec![]),
        (vec![], vec![requirement("", "In", &["x"])]),
        (vec![], vec![requirement("metadata..name", "In", &["x"])]),
    ];
    for (label, field) in inexpressible {
        let attributes = attributes_with(label.clone(), field.clone(), "v1");
        let policies = selection_of(&configuration, &attributes);
        for object in objects() {
            // an unexpressed requirement constrains nothing: the selection is the one of no requirement
            assert!(
                selects(&configuration, &policies, &object),
                "{label:?} {field:?} {object:?}"
            );
        }
    }
}

#[test]
fn without_a_usable_version_the_selection_is_the_broadest() {
    let configuration = configuration_for_selection();
    for version in ["", "*", "v9"] {
        let attributes = attributes_with(
            vec![requirement("tier", "In", &["a"])],
            vec![requirement("metadata.name", "In", &["web"])],
            version,
        );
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
    assert!(
        configuration.builder.selection(&subresource).is_none(),
        "configmaps/status is not a resource type of the schema"
    );
}

#[test]
fn namespace_all_keeps_the_forbid_on_a_namespace_open() {
    // pins the behaviour of partial evaluation at the pinned Cedar rev that `kubernetes.rs` relies on: a read over all
    // namespaces does not prune a forbid on `resource.namespace` (the namespace is unknown, not absent)
    let configuration = configuration(&[
        (
            "permit",
            r#"permit (principal, action == k8s::Action::"list", resource is core::configmaps);"#,
        ),
        (
            "forbid-x",
            r#"forbid (principal, action == k8s::Action::"list", resource is core::configmaps) when { resource has namespace && resource.namespace == "x" };"#,
        ),
    ]);
    match configuration.plan_read(&list("", vec![])) {
        ReadPlan::Open(open) => assert_eq!((open.forbids.len(), open.forbid_open), (1, true)),
        ReadPlan::Decided(decision) => panic!("a forbid on the namespace was pruned: {decision:?}"),
    }
    // a known namespace decides it
    assert!(matches!(
        configuration.plan_read(&list("y", vec![])),
        ReadPlan::Decided(kca_core::decision::Decision::Allow)
    ));
    assert!(matches!(
        configuration.plan_read(&list("x", vec![])),
        ReadPlan::Decided(kca_core::decision::Decision::Deny)
    ));
}

#[test]
fn requirements_past_the_limits_only_broaden_the_selection() {
    use kca_core::kubernetes::{MAX_REQUIREMENT_VALUES, MAX_SELECTOR_REQUIREMENTS};
    let configuration = configuration_for_selection();
    let objects = objects();
    // the first requirements up to the limit select every object of the model; the ones past it would narrow
    let label: Vec<SelectorRequirement> = std::iter::repeat_n(
        requirement("tier", "NotIn", &["zzz"]),
        MAX_SELECTOR_REQUIREMENTS,
    )
    .chain([
        requirement("tier", "In", &["a"]),
        requirement("restricted", "DoesNotExist", &[]),
    ])
    .collect();
    let field: Vec<SelectorRequirement> = std::iter::repeat_n(
        requirement("metadata.name", "NotIn", &[""]),
        MAX_SELECTOR_REQUIREMENTS,
    )
    .chain([
        requirement("metadata.name", "In", &["web"]),
        requirement("metadata.namespace", "In", &["ns1"]),
    ])
    .collect();
    // a requirement with one value more than the most: left out whole
    let too_many = |key: &str, last: &str| {
        let mut values: Vec<String> = (0..MAX_REQUIREMENT_VALUES)
            .map(|i| format!("v{i}"))
            .collect();
        values.push(last.into());
        SelectorRequirement {
            values,
            ..requirement(key, "In", &[])
        }
    };
    let cases = vec![
        (label.clone(), vec![]),
        (vec![], field.clone()),
        (label.clone(), field.clone()),
        (vec![too_many("tier", "a")], vec![]),
        (vec![], vec![too_many("metadata.name", "web")]),
        (
            vec![
                too_many("tier", "a"),
                requirement("restricted", "In", &["yes"]),
            ],
            vec![too_many("metadata.namespace", "ns1")],
        ),
        // at the limit everything is read
        (
            label[..MAX_SELECTOR_REQUIREMENTS - 1]
                .iter()
                .chain(&label[MAX_SELECTOR_REQUIREMENTS..][..1])
                .cloned()
                .collect(),
            vec![],
        ),
    ];
    let (mut narrower_than_all, mut equal_to_read) = (0, 0);
    for (label, field) in &cases {
        let policies = selection_of(
            &configuration,
            &attributes_with(label.clone(), field.clone(), "v1"),
        );
        // the requirements that are read: the first ones, each with no more than the most values
        let read = |requirements: &[SelectorRequirement]| -> Vec<SelectorRequirement> {
            requirements
                .iter()
                .take(MAX_SELECTOR_REQUIREMENTS)
                .filter(|r| r.values.len() <= MAX_REQUIREMENT_VALUES)
                .cloned()
                .collect()
        };
        for object in &objects {
            let got = selects(&configuration, &policies, object);
            // never narrower than what the selectors match
            if matches(object, label, field) {
                assert!(
                    got,
                    "dropped requirements narrowed the selection: {object:?}"
                );
            } else if got {
                narrower_than_all += 1;
            }
            // and exactly what the requirements that are read match
            assert_eq!(
                got,
                matches(object, &read(label), &read(field)),
                "{object:?}"
            );
            equal_to_read += 1;
        }
    }
    // the dropped requirements did matter for some object, and the requirements at the limit narrowed: not vacuous
    println!("{narrower_than_all} (selector, object) pairs selected only because requirements were left out; {equal_to_read} compared");
    assert!(
        narrower_than_all > 100 && equal_to_read > 0,
        "vacuity guard"
    );
}

#[test]
fn the_version_star_never_narrows_even_if_the_schema_declares_it() {
    // `*` is a wildcard of the request, not a version: a schema that happens to declare an attribute named `*`
    // must not make the selectors narrow a read of every version
    let text = schema_text().replace(
        r#"type VersionedConfigMap = { "v1"?: ConfigMapV1 };"#,
        r#"type VersionedConfigMap = { "v1"?: ConfigMapV1, "*"?: ConfigMapV1 };"#,
    );
    assert!(
        text.contains(r#""*"?: ConfigMapV1"#),
        "the schema has the version *"
    );
    let builder = kca_core::kubernetes::KubernetesEntityBuilder::new(&text, resource_types())
        .expect("builder");
    let attributes = attributes_with(
        vec![requirement("tier", "In", &["a"])],
        vec![requirement("metadata.name", "In", &["web"])],
        "*",
    );
    let selection = builder.selection(&attributes).expect("a selection");
    // the label is in the object of a version: not read. The name is the resource's own, the same in every
    // version, so `metadata.name` still narrows through `resource.name`
    assert!(
        !selection.contains("tier") && !selection.contains(r#"["*"]"#),
        "{selection}"
    );
    assert!(
        selection.contains(r#"["name"]"#) && selection.contains("web"),
        "{selection}"
    );
    // the same schema with the version v1 does narrow: the check is not vacuous
    let narrowed = builder
        .selection(&attributes_with(
            vec![requirement("tier", "In", &["a"])],
            vec![],
            "v1",
        ))
        .unwrap();
    assert!(narrowed.contains("tier"), "{narrowed}");
}
