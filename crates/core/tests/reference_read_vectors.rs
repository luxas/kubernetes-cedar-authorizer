//! The read path of the authorizer against reference read vectors (`tests/data/reference_read_vectors.json`):
//! decisions computed outside this repository by an independent model of the same rules, over the schema,
//! policies and builder below. The file is fixed data, like `reference_vectors.json`. Do not edit it to make a
//! test pass: a change of the rules needs the vectors to be computed again by an independent model, not by this
//! code.
//!
//! In the model a Secret has a namespace and one of the tiers `a`, `b`, `restricted`, and a read selects by tier.
//! Each entry of `reads` is a read and what the model decides for it:
//!
//! * `verb`, `namespace`: the request; `tiers`: the values of a selector `tier In [...]`, `null` for no selector.
//! * `model`: the decision of the read when the solver questions are answered by enumerating the tiers the read
//!   can return (`model_oracle` below).
//! * `silent`: the decision when the solver never answers, which is also the decision with no solver at all.
//! * `objects`: for each tier, `full` is the decision of the request on that object, and `consistent` whether
//!   the object is one the read can return (it fits the request and the selector).

use kca_core::authorizer::{
    full_decision, CedarConfiguration, EntityBuilder, OpenRead, QueryAnswer, ToPartial,
};
use kca_core::cedar_adapter::{consistent, ConcreteInput, PartialInput, Policies, Schema, Uid};
use kca_core::conditions_aware_decision::ConditionsAwareDecision;
use kca_core::decision::Decision;
use serde_json::{json, Value};

/// The schema of the reference model.
const SCHEMA: &str = r#"
    entity User;
    entity Secret = { "namespace": String, "tier": String };
    action list, get appliesTo { principal: [User], resource: [Secret] };
"#;

/// The policies of the reference model, in the same order.
const POLICIES: &[(&str, &str)] = &[
    (
        "permit-a",
        r#"permit (principal, action == Action::"list", resource) when { resource.tier == "a" };"#,
    ),
    (
        "permit-b-in-dev",
        r#"permit (principal, action == Action::"list", resource) when { resource.tier == "b" && resource.namespace == "dev" };"#,
    ),
    (
        "forbid-restricted",
        r#"forbid (principal, action == Action::"list", resource) when { resource.tier == "restricted" };"#,
    ),
    (
        "forbid-kube-system",
        r#"forbid (principal, action == Action::"list", resource) when { resource.namespace == "kube-system" };"#,
    ),
];

const TIERS: [&str; 3] = ["a", "b", "restricted"];

#[derive(Debug, Clone)]
struct Attributes {
    verb: String,
    namespace: String,
    tiers: Option<Vec<String>>,
}

struct Data {
    namespace: String,
    tier: String,
}

struct ReadBuilder {
    schema: Schema,
}

fn alice() -> Uid {
    Uid::new("User", "alice")
}

fn secret() -> Uid {
    Uid::new("Secret", "@conditional-request")
}

impl EntityBuilder for ReadBuilder {
    type Attributes = Attributes;
    type ConditionsData = Data;

    fn to_partial(&self, attributes: &Attributes) -> ToPartial {
        if attributes.verb != "list" && attributes.verb != "get" {
            return ToPartial::OutOfScope;
        }
        let entities = json!([{
            "uid": {"type": "Secret", "id": "@conditional-request"},
            "attrs": {"namespace": attributes.namespace, "tier": {"__extn": {"fn": "partial", "arg": "unknown"}}},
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

    fn to_concrete(&self, data: &Data) -> Option<ConcreteInput> {
        let entities = json!([
            {"uid": {"type": "User", "id": "alice"}, "attrs": {}, "parents": []},
            {"uid": {"type": "Secret", "id": "@conditional-request"},
             "attrs": {"namespace": data.namespace, "tier": data.tier}, "parents": []}
        ]);
        ConcreteInput::new(&self.schema, &alice(), &secret(), entities).ok()
    }

    fn is_read(&self, _: &Attributes) -> bool {
        true
    }
}

fn configuration() -> CedarConfiguration<ReadBuilder> {
    CedarConfiguration {
        schema: Schema::parse(SCHEMA).expect("schema"),
        policies: Policies::parse(POLICIES).expect("policies"),
        builder: ReadBuilder {
            schema: Schema::parse(SCHEMA).expect("schema"),
        },
        condition_limit: 128,
    }
}

fn attributes_of(vector: &Value) -> Attributes {
    Attributes {
        verb: vector["verb"].as_str().unwrap().into(),
        namespace: vector["namespace"].as_str().unwrap().into(),
        tiers: vector["tiers"].as_array().map(|tiers| {
            tiers
                .iter()
                .map(|t| t.as_str().unwrap().to_string())
                .collect()
        }),
    }
}

/// The tiers a read can return in the model.
fn selected(attributes: &Attributes) -> Vec<&'static str> {
    TIERS
        .iter()
        .copied()
        .filter(|tier| {
            attributes
                .tiers
                .as_ref()
                .is_none_or(|tiers| tiers.iter().any(|t| t == tier))
        })
        .collect()
}

fn name(decision: Decision) -> &'static str {
    match decision {
        Decision::Allow => "Allow",
        Decision::Deny => "Deny",
        Decision::NoOpinion => "NoOpinion",
    }
}

/// `full` on one object of the model.
fn full_on_object(
    configuration: &CedarConfiguration<ReadBuilder>,
    attributes: &Attributes,
    tier: &str,
) -> Decision {
    let data = Data {
        namespace: attributes.namespace.clone(),
        tier: tier.into(),
    };
    configuration.full(attributes, &data)
}

/// The model oracle: the queries answered by enumerating the tiers.
fn model_oracle(
    configuration: &CedarConfiguration<ReadBuilder>,
    attributes: &Attributes,
) -> (QueryAnswer, QueryAnswer) {
    let decisions: Vec<Decision> = selected(attributes)
        .iter()
        .map(|tier| full_on_object(configuration, attributes, tier))
        .collect();
    let forbid = if decisions.iter().all(|d| *d != Decision::Deny) {
        QueryAnswer::Holds
    } else {
        QueryAnswer::Fails
    };
    let permit = if decisions.iter().all(|d| *d != Decision::NoOpinion) {
        QueryAnswer::Holds
    } else {
        QueryAnswer::Fails
    };
    (forbid, permit)
}

fn vectors() -> Value {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/data/reference_read_vectors.json"
    );
    serde_json::from_str(&std::fs::read_to_string(path).expect("reference_read_vectors.json"))
        .expect("JSON")
}

#[test]
fn reads_agree_with_reference_vectors() {
    let configuration = configuration();
    let vectors = vectors();
    let mut by_decision = std::collections::BTreeMap::<(String, String), usize>::new();
    let mut compared = 0;
    for vector in vectors["reads"].as_array().unwrap() {
        let attributes = attributes_of(vector);
        // with the model oracle
        let model = configuration.authorize_read(&attributes, |_: &OpenRead| {
            model_oracle(&configuration, &attributes)
        });
        assert_eq!(
            name(model),
            vector["model"].as_str().unwrap(),
            "model oracle: {vector}"
        );
        // with the oracle that never answers: the default of the authorizer, with no oracle at all
        let silent = configuration.authorize_read(&attributes, |_: &OpenRead| {
            (QueryAnswer::NoAnswer, QueryAnswer::NoAnswer)
        });
        assert_eq!(
            name(silent),
            vector["silent"].as_str().unwrap(),
            "silent oracle: {vector}"
        );
        let issued = configuration.conditions_aware_authorize(&attributes);
        assert_eq!(
            issued,
            ConditionsAwareDecision::Unconditional(silent),
            "a read gets no conditions: {vector}"
        );
        assert_eq!(configuration.authorize(&attributes), silent);
        // `full` and the consistency of each object of the model
        for object in vector["objects"].as_array().unwrap() {
            let tier = object["tier"].as_str().unwrap();
            let data = Data {
                namespace: attributes.namespace.clone(),
                tier: tier.into(),
            };
            assert_eq!(
                name(configuration.full(&attributes, &data)),
                object["full"].as_str().unwrap(),
                "full of {vector} {object}"
            );
            // the model's consistency also requires the selector to match the object
            let relation = match (
                configuration.builder.to_partial(&attributes),
                configuration.builder.to_concrete(&data),
            ) {
                (ToPartial::Built(partial_input), Some(concrete_input)) => {
                    consistent(&configuration.schema, &partial_input, &concrete_input)
                }
                _ => false,
            };
            let selector_matches = attributes
                .tiers
                .as_ref()
                .is_none_or(|tiers| tiers.iter().any(|t| t == tier));
            assert_eq!(
                relation && selector_matches,
                object["consistent"].as_bool().unwrap(),
                "consistent of {vector} {object}"
            );
        }
        // what the model states about reads: an allowed read is allowed for every object it can return, and a denied
        // object denies the read
        for object in vector["objects"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|o| o["consistent"].as_bool().unwrap())
        {
            if model == Decision::Allow {
                assert_eq!(object["full"], "Allow", "{vector} {object}");
            }
            if object["full"] == "Deny" {
                assert_eq!(model, Decision::Deny, "{vector} {object}");
            }
        }
        // `full_decision` is the reference of the objects
        assert_eq!(full_decision(&[]), Decision::NoOpinion);
        *by_decision
            .entry((name(model).into(), name(silent).into()))
            .or_default() += 1;
        compared += 1;
    }
    println!("read vectors compared: {compared}, by (model, silent): {by_decision:?}");
    assert_eq!(compared, 63, "the number of read vectors changed");
    for decision in ["Allow", "Deny", "NoOpinion"] {
        assert!(
            by_decision.keys().any(|(model, _)| model == decision),
            "vacuity guard: model {decision} in {by_decision:?}"
        );
    }
    // the oracle changes the answer on some reads: the vectors do not agree by accident of ignoring it
    assert!(
        by_decision.keys().any(|(model, silent)| model != silent),
        "vacuity guard: the oracle matters"
    );
}
