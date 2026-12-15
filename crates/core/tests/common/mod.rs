//! The fixture of the reference vectors: a toy schema, policies and entity builder, so that the vectors
//! can be checked against the authorizer.
#![allow(dead_code)]

use kca_core::authorizer::{CedarConfiguration, EntityBuilder, ToPartial};
use kca_core::cedar_adapter::{ConcreteInput, PartialInput, Policies, Schema, Uid};
use kca_core::conditions_aware_decision::ConditionsAwareDecision;
use kca_core::decision::Decision;
use serde_json::{json, Value};
pub const SCHEMA: &str = r#"
    entity User;
    entity Secret = { "namespace": String, "size": Long, "public": Bool };
    action create, update appliesTo { principal: [User], resource: [Secret] };
"#;

/// The policies of the fixture.
pub const POLICIES: &[(&str, &str)] = &[
    (
        "permit-public",
        r#"permit (principal, action == Action::"create", resource) when { resource.public };"#,
    ),
    // false for size 0, true for size 1, an overflow error from size 2
    (
        "forbid-large",
        r#"forbid (principal, action == Action::"create", resource) when { 0 < resource.size * 4611686018427387904 };"#,
    ),
    (
        "forbid-kube-system",
        r#"forbid (principal, action == Action::"create", resource) when { resource.namespace == "kube-system" };"#,
    ),
    // false for size 0 and above, an underflow error below 0: a permit that errors
    (
        "permit-underflow",
        r#"permit (principal, action == Action::"create", resource) when { 0 < resource.size - 9223372036854775807 - 1 };"#,
    ),
    (
        "permit-update-empty",
        r#"permit (principal, action == Action::"update", resource) when { resource.size == 0 };"#,
    ),
];

/// one more policy that does not typecheck.
pub const ILL_TYPED_POLICY: (&str, &str) = (
    "permit-ill-typed",
    r#"permit (principal, action == Action::"create", resource) when { resource.missing };"#,
);
#[derive(Debug, Clone)]
pub struct Attributes {
    pub verb: String,
    pub namespace: String,
    pub object: Option<(i64, bool)>,
}
#[derive(Debug, Clone)]
pub struct ConditionsData {
    pub namespace: String,
    pub size: i64,
    pub public: bool,
}
pub struct ToyBuilder {
    pub schema: Schema,
}

fn alice() -> Uid {
    Uid::new("User", "alice")
}

fn secret() -> Uid {
    Uid::new("Secret", "@conditional-request")
}

fn unknown() -> Value {
    json!({"__extn": {"fn": "partial", "arg": "unknown"}})
}

impl EntityBuilder for ToyBuilder {
    type Attributes = Attributes;
    type ConditionsData = ConditionsData;

    fn to_partial(&self, attributes: &Attributes) -> ToPartial {
        // a verb that is no write of the schema is out of scope
        if attributes.verb != "create" && attributes.verb != "update" {
            return ToPartial::OutOfScope;
        }
        let (size, public) = match attributes.object {
            Some((size, public)) => (json!(size), json!(public)),
            None => (unknown(), unknown()),
        };
        let entities = json!([{
            "uid": {"type": "Secret", "id": "@conditional-request"},
            "attrs": {"namespace": attributes.namespace, "size": size, "public": public},
            "parents": []
        }]);
        match PartialInput::new(
            &self.schema,
            &alice(),
            &Uid::new("Action", &attributes.verb),
            &secret(),
            entities,
        ) {
            Ok(partial_input) => ToPartial::Built(partial_input),
            Err(error) => ToPartial::Failed(error.to_string()),
        }
    }

    fn to_concrete(&self, conditions_data: &ConditionsData) -> Option<ConcreteInput> {
        // data without a namespace cannot be built
        if conditions_data.namespace.is_empty() {
            return None;
        }
        let entities = json!([
            {"uid": {"type": "User", "id": "alice"}, "attrs": {}, "parents": []},
            {"uid": {"type": "Secret", "id": "@conditional-request"},
             "attrs": {"namespace": conditions_data.namespace, "size": conditions_data.size, "public": conditions_data.public},
             "parents": []}
        ]);
        ConcreteInput::new(&self.schema, &alice(), &secret(), entities).ok()
    }
}

pub fn configuration_with(
    policies: &[(&str, &str)],
    condition_limit: usize,
) -> CedarConfiguration<ToyBuilder> {
    CedarConfiguration {
        schema: Schema::parse(SCHEMA).expect("schema"),
        policies: Policies::parse(policies).expect("policies"),
        builder: ToyBuilder {
            schema: Schema::parse(SCHEMA).expect("schema"),
        },
        condition_limit,
    }
}
pub fn configuration(condition_limit: usize) -> CedarConfiguration<ToyBuilder> {
    configuration_with(POLICIES, condition_limit)
}

pub fn permit_policies() -> Vec<(&'static str, &'static str)> {
    POLICIES
        .iter()
        .copied()
        .filter(|(_, text)| text.starts_with("permit"))
        .collect()
}

pub fn policies_with_ill_typed() -> Vec<(&'static str, &'static str)> {
    POLICIES.iter().copied().chain([ILL_TYPED_POLICY]).collect()
}

pub fn unknown_object(namespace: &str) -> Attributes {
    Attributes {
        verb: "create".into(),
        namespace: namespace.into(),
        object: None,
    }
}

pub fn known_object(namespace: &str, size: i64, public: bool) -> Attributes {
    Attributes {
        verb: "create".into(),
        namespace: namespace.into(),
        object: Some((size, public)),
    }
}

pub fn update_unknown_object(namespace: &str) -> Attributes {
    Attributes {
        verb: "update".into(),
        namespace: namespace.into(),
        object: None,
    }
}

pub fn read_request(namespace: &str) -> Attributes {
    Attributes {
        verb: "get".into(),
        namespace: namespace.into(),
        object: None,
    }
}

pub fn data(namespace: &str, size: i64, public: bool) -> ConditionsData {
    ConditionsData {
        namespace: namespace.into(),
        size,
        public,
    }
}

/// the kind of a decision and the policy ids of its conditions.
pub fn shape(decision: &ConditionsAwareDecision) -> String {
    match decision {
        ConditionsAwareDecision::Unconditional(Decision::Allow) => "Allow".into(),
        ConditionsAwareDecision::Unconditional(Decision::Deny) => "Deny".into(),
        ConditionsAwareDecision::Unconditional(Decision::NoOpinion) => "NoOpinion".into(),
        ConditionsAwareDecision::ConditionsMap(conditions_map) => {
            let descriptions = |conditions: &[kca_core::conditions_map::Condition]| {
                conditions
                    .iter()
                    .map(|c| c.description.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            format!(
                "ConditionsMap(deny=[{}], allow=[{}])",
                descriptions(&conditions_map.deny_conditions),
                descriptions(&conditions_map.allow_conditions)
            )
        }
        ConditionsAwareDecision::Union(_) => "Union".into(),
    }
}

pub fn decision_name(decision: Decision) -> &'static str {
    match decision {
        Decision::Allow => "Allow",
        Decision::Deny => "Deny",
        Decision::NoOpinion => "NoOpinion",
    }
}
