//! The shape corpus (`tests/data/shapes.json`: 20 request shapes, 21 admission requests) through the Cedar
//! authorizer with the Kubernetes entity builder.
//!
//! For every admission request: the attributes and the data are consistent (`cedar_adapter::consistent`:
//! what is built from the admission request agrees with what was known at authorization time), and the
//! decision the authorizer comes to equals the hand-written expectation and `full`.

use kca_core::authorizer::{CedarConfiguration, EntityBuilder, ToPartial};
use kca_core::cedar_adapter::{consistent, Policies, Schema};
use kca_core::conditions_aware_decision::ConditionsAwareDecision;
use kca_core::decision::Decision;
use kca_core::kubernetes::{
    Attributes, ConditionsData, KubernetesEntityBuilder, ResourceType, UserInfo,
};
use serde_json::Value;
use std::collections::BTreeMap;

const SCHEMA: &str = include_str!("fixtures/kubernetes.cedarschema");
const POLICIES: &str = include_str!("fixtures/kubernetes.cedar");

/// One policy per paragraph; the id is the `@id` annotation.
fn policies() -> Vec<(String, String)> {
    POLICIES
        .split("\n\n")
        .map(str::trim)
        .filter(|paragraph| paragraph.starts_with("@id(\""))
        .map(|paragraph| {
            let start = "@id(\"".len();
            let end = start + paragraph[start..].find('"').expect("the end of the id");
            (paragraph[start..end].to_string(), paragraph.to_string())
        })
        .collect()
}

fn resource_types() -> Vec<ResourceType> {
    [
        ("", "configmaps", "", "core::configmaps"),
        ("", "pods", "", "core::pods"),
        ("", "pods", "exec", "core::pods_exec"),
        (
            "",
            "serviceaccounts",
            "token",
            "core::serviceaccounts_token",
        ),
        ("example.com", "widgets", "", "com::example::widgets"),
    ]
    .into_iter()
    .map(
        |(api_group, resource, subresource, entity_type)| ResourceType {
            api_group: api_group.into(),
            resource: resource.into(),
            subresource: subresource.into(),
            entity_type: entity_type.into(),
        },
    )
    .collect()
}

fn configuration(condition_limit: usize) -> CedarConfiguration<KubernetesEntityBuilder> {
    let policies = policies();
    let pairs: Vec<(&str, &str)> = policies
        .iter()
        .map(|(id, text)| (id.as_str(), text.as_str()))
        .collect();
    CedarConfiguration {
        schema: Schema::parse(SCHEMA).expect("schema"),
        policies: Policies::parse(&pairs).expect("policies"),
        builder: KubernetesEntityBuilder::new(SCHEMA, resource_types()).expect("builder"),
        condition_limit,
    }
}

fn shapes() -> Vec<Value> {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/shapes.json");
    let corpus: Value =
        serde_json::from_str(&std::fs::read_to_string(path).expect("shapes.json")).expect("JSON");
    corpus["shapes"].as_array().expect("shapes").clone()
}

fn string(value: &Value) -> String {
    value.as_str().unwrap_or("").to_string()
}

fn user_info(user: &Value) -> UserInfo {
    UserInfo {
        username: string(&user["username"]),
        uid: string(&user["uid"]),
        groups: user["groups"]
            .as_array()
            .into_iter()
            .flatten()
            .map(string)
            .collect(),
        ..Default::default()
    }
}

/// The attributes of a SubjectAccessReview.
fn attributes_of(subject_access_review: &Value) -> Attributes {
    let resource_attributes = &subject_access_review["resourceAttributes"];
    Attributes {
        user: user_info(&subject_access_review["user"]),
        verb: string(&resource_attributes["verb"]),
        api_group: string(&resource_attributes["group"]),
        resource: string(&resource_attributes["resource"]),
        subresource: string(&resource_attributes["subresource"]),
        name: string(&resource_attributes["name"]),
        namespace: string(&resource_attributes["namespace"]),
        ..Default::default()
    }
}

/// The data of an AdmissionRequest.
fn conditions_data_of(admission_request: &Value) -> ConditionsData {
    ConditionsData {
        user_info: user_info(&admission_request["userInfo"]),
        request_kind_group: string(&admission_request["requestKind"]["group"]),
        request_kind_version: string(&admission_request["requestKind"]["version"]),
        request_resource_group: string(&admission_request["requestResource"]["group"]),
        request_resource: string(&admission_request["requestResource"]["resource"]),
        request_sub_resource: string(&admission_request["requestSubResource"]),
        name: string(&admission_request["name"]),
        namespace: string(&admission_request["namespace"]),
        operation: string(&admission_request["operation"]),
        object: admission_request["object"].clone(),
        old_object: admission_request["oldObject"].clone(),
    }
}

fn decision_of(name: &str) -> Decision {
    match name {
        "Allow" => Decision::Allow,
        "Deny" => Decision::Deny,
        "NoOpinion" => Decision::NoOpinion,
        other => panic!("decision {other}"),
    }
}

/// What the API server comes to: the unconditional decision, or the evaluated conditions.
fn effective(
    configuration: &CedarConfiguration<KubernetesEntityBuilder>,
    issued: &ConditionsAwareDecision,
    conditions_data: &ConditionsData,
) -> Decision {
    match issued {
        ConditionsAwareDecision::Unconditional(decision) => *decision,
        conditional => configuration.evaluate_conditions(conditional, conditions_data),
    }
}

#[test]
fn every_shape_is_consistent_and_decides_as_expected_and_as_full() {
    let configuration = configuration(128);
    let mut requests = 0;
    let mut conditional = 0;
    let mut unconditional = 0;
    let mut decisions: BTreeMap<String, usize> = BTreeMap::new();
    for shape in shapes() {
        let id = string(&shape["id"]);
        let attributes = attributes_of(&shape["sar"]);
        let issued = configuration.conditions_aware_authorize(&attributes);
        if shape["outOfScope"].as_bool().unwrap_or(false) {
            assert_eq!(
                issued,
                ConditionsAwareDecision::Unconditional(Decision::NoOpinion),
                "{id}"
            );
            continue;
        }
        if issued.is_unconditional() {
            unconditional += 1;
        } else {
            conditional += 1;
        }
        let admission_requests = shape["admissionRequests"]
            .as_array()
            .expect("admission requests");
        let expectations = shape["expect"].as_array().expect("expectations");
        assert_eq!(admission_requests.len(), expectations.len(), "{id}");
        for (admission_request, expectation) in admission_requests.iter().zip(expectations) {
            let conditions_data = conditions_data_of(admission_request);
            // `ConsistencyEstablished` on this request
            let (ToPartial::Built(partial_input), Some(concrete_input)) = (
                configuration.builder.to_partial(&attributes),
                configuration.builder.to_concrete(&conditions_data),
            ) else {
                panic!("{id}: the builder did not build the request");
            };
            assert!(
                consistent(&configuration.schema, &partial_input, &concrete_input),
                "{id}: not consistent"
            );
            let expected = decision_of(expectation.as_str().expect("a decision"));
            let decision = effective(&configuration, &issued, &conditions_data);
            assert_eq!(
                decision, expected,
                "{id}: the authorizer against the hand-written expectation"
            );
            assert_eq!(
                configuration.full(&attributes, &conditions_data),
                expected,
                "{id}: full against the expectation"
            );
            // a caller that does not ask for conditions never gets more than the decision
            if configuration.authorize(&attributes) == Decision::Allow {
                assert_eq!(expected, Decision::Allow, "{id}");
            }
            *decisions.entry(string(expectation)).or_default() += 1;
            requests += 1;
        }
    }
    println!("admission requests: {requests}, conditional shapes: {conditional}, unconditional: {unconditional}, decisions: {decisions:?}");
    assert_eq!(requests, 21, "the corpus changed");
    assert!(
        conditional >= 15 && unconditional >= 2,
        "vacuity guard: {conditional} conditional, {unconditional} unconditional"
    );
    assert_eq!(decisions.len(), 3, "vacuity guard: {decisions:?}");
}

#[test]
fn reads_and_resources_outside_the_schema_are_out_of_scope() {
    let configuration = configuration(128);
    let shape = shapes()
        .into_iter()
        .find(|shape| shape["id"] == "create-cm-owner")
        .expect("the shape");
    let attributes = attributes_of(&shape["sar"]);
    assert!(!configuration
        .conditions_aware_authorize(&attributes)
        .is_unconditional());
    // this schema declares no read action: a read is out of scope, as before reads existed
    for verb in ["get", "list", "watch", ""] {
        let read = Attributes {
            verb: verb.into(),
            ..attributes.clone()
        };
        assert!(
            matches!(
                configuration.builder.to_partial(&read),
                ToPartial::OutOfScope
            ),
            "{verb}"
        );
        assert_eq!(
            configuration.conditions_aware_authorize(&read),
            ConditionsAwareDecision::Unconditional(Decision::NoOpinion)
        );
    }
    let secret = Attributes {
        resource: "secrets".into(),
        ..attributes.clone()
    };
    assert_eq!(
        configuration.conditions_aware_authorize(&secret),
        ConditionsAwareDecision::Unconditional(Decision::NoOpinion)
    );
    let subresource = Attributes {
        subresource: "status".into(),
        ..attributes
    };
    assert_eq!(
        configuration.conditions_aware_authorize(&subresource),
        ConditionsAwareDecision::Unconditional(Decision::NoOpinion)
    );
}

#[test]
fn data_that_does_not_fit_fails_closed() {
    let configuration = configuration(128);
    let shape = shapes()
        .into_iter()
        .find(|shape| shape["id"] == "update-cm")
        .expect("the shape");
    let attributes = attributes_of(&shape["sar"]);
    let issued = configuration.conditions_aware_authorize(&attributes);
    let good = conditions_data_of(&shape["admissionRequests"][0]);
    assert_eq!(
        configuration.evaluate_conditions(&issued, &good),
        Decision::Allow
    );
    assert_eq!(issued.failure_decision(), Decision::Deny);

    // the object is in another version than `requestKind` says
    let mut other_version = good.clone();
    other_version.object["apiVersion"] = "v2".into();
    assert!(configuration.builder.to_concrete(&other_version).is_none());
    assert_eq!(
        configuration.evaluate_conditions(&issued, &other_version),
        Decision::Deny
    );

    // a declared field of the wrong type
    let mut wrong_type = good.clone();
    wrong_type.object["metadata"]["labels"] = "not a map".into();
    assert!(configuration.builder.to_concrete(&wrong_type).is_none());
    assert_eq!(
        configuration.evaluate_conditions(&issued, &wrong_type),
        Decision::Deny
    );

    // a resource the schema does not describe
    let mut other_resource = good.clone();
    other_resource.request_resource = "secrets".into();
    assert!(configuration.builder.to_concrete(&other_resource).is_none());
    assert_eq!(
        configuration.evaluate_conditions(&issued, &other_resource),
        Decision::Deny
    );

    // data of another request than the attributes: built, and not consistent
    let mut other_namespace = good.clone();
    other_namespace.namespace = "elsewhere".into();
    let (ToPartial::Built(partial_input), Some(concrete_input)) = (
        configuration.builder.to_partial(&attributes),
        configuration.builder.to_concrete(&other_namespace),
    ) else {
        panic!("the builder did not build the request");
    };
    assert!(!consistent(
        &configuration.schema,
        &partial_input,
        &concrete_input
    ));
}

#[test]
fn the_name_of_a_create_is_unknown_and_comes_from_the_object() {
    let configuration = configuration(128);
    // `name-prefix` permits `safe-*`; the name is in the body of a create, so it stays a condition
    let shape = shapes()
        .into_iter()
        .find(|shape| shape["id"] == "create-cm-generatename")
        .expect("the shape");
    let attributes = attributes_of(&shape["sar"]);
    let issued = configuration.conditions_aware_authorize(&attributes);
    let ConditionsAwareDecision::ConditionsMap(conditions_map) = &issued else {
        panic!("{issued:?}")
    };
    assert!(conditions_map
        .allow_conditions
        .iter()
        .any(|condition| condition.description == "name-prefix"));
    let conditions_data = conditions_data_of(&shape["admissionRequests"][0]);
    assert_eq!(
        conditions_data.name, "",
        "the admission request of a create has no name"
    );
    assert_eq!(
        configuration.evaluate_conditions(&issued, &conditions_data),
        Decision::Allow
    );
    // with another name in the object the permit does not apply
    let mut other_name = conditions_data.clone();
    other_name.object["metadata"]["name"] = "unsafe".into();
    assert_ne!(
        configuration.evaluate_conditions(&issued, &other_name),
        Decision::Allow
    );
}

/// A schema whose resource shape has a type the object converter cannot fill is rejected when the
/// builder is made: an extension type, or an entity type with tags that declares an attribute other
/// than `keys`, also when only another entity type reaches it. Taken as "the entity type declares no
/// `request`", it would hide the object from every policy in both phases, and the `finalizer` forbid
/// below would never apply.
#[test]
fn a_schema_the_converter_cannot_read_is_rejected_not_read_as_no_object() {
    let marker = "entity configmaps = {\n";
    assert!(SCHEMA.contains(marker));
    let odd_map = "entity OddMap = { keys: Set<String>, size: Long } tags String;\n  ";
    let holder = "entity Holder = { map: OddMap };\n  ";
    for (types, extra) in [
        ("", "address?: ipaddr,"),
        (odd_map, "odd?: OddMap,"),
        (&format!("{odd_map}{holder}") as &str, "holder?: Holder,"),
    ] {
        let schema = SCHEMA.replace(marker, &format!("{types}{marker}    {extra}\n"));
        assert!(
            Schema::parse(&schema).is_ok(),
            "{extra}: the schema itself is valid"
        );
        assert!(
            KubernetesEntityBuilder::new(&schema, resource_types()).is_err(),
            "{extra}"
        );
    }
    // the unchanged schema: the forbid about the object denies
    let configuration = configuration(128);
    let shape = shapes()
        .into_iter()
        .find(|shape| shape["id"] == "update-cm-finalizer")
        .expect("the shape");
    let attributes = attributes_of(&shape["sar"]);
    let conditions_data = conditions_data_of(&shape["admissionRequests"][0]);
    let issued = configuration.conditions_aware_authorize(&attributes);
    assert_eq!(
        effective(&configuration, &issued, &conditions_data),
        Decision::Deny
    );
    // `request` or `stored` declared required is rejected: one of them is absent on every write
    let required = SCHEMA.replace(
        "request?: { v1?: ConfigMapObj }",
        "request: { v1?: ConfigMapObj }",
    );
    assert_ne!(required, SCHEMA);
    assert!(Schema::parse(&required).is_ok());
    assert!(KubernetesEntityBuilder::new(&required, resource_types()).is_err());
    // a resource type that is not in the schema at all is rejected too
    let mut unknown = resource_types();
    unknown.push(ResourceType {
        api_group: "".into(),
        resource: "secrets".into(),
        subresource: "".into(),
        entity_type: "core::secrets".into(),
    });
    assert!(KubernetesEntityBuilder::new(SCHEMA, unknown).is_err());
}
