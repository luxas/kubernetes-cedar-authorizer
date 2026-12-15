//! The authorizer against reference vectors (`tests/data/reference_vectors.json`): decisions computed outside
//! this repository by an independent model of the same rules, over the same schema, policies and builder.
//! The file is fixed data. Do not edit it to make a test pass: a change of the rules needs the vectors to be
//! computed again by an independent model, not by this code.

mod common;

use common::*;
use kca_core::authorizer::{EntityBuilder, ToPartial};
use kca_core::cedar_adapter::consistent;
use kca_core::conditions_aware_decision::ConditionsAwareDecision;
use kca_core::conditions_map::{Condition, ConditionsMap};
use kca_core::decision::{BooleanOrError, ConditionEvaluationResult, Decision};
use serde_json::Value;
use std::collections::BTreeMap;

fn vectors() -> Value {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/data/reference_vectors.json"
    );
    serde_json::from_str(&std::fs::read_to_string(path).expect("vectors.json")).expect("JSON")
}

fn attributes_of(vector: &Value) -> Attributes {
    Attributes {
        verb: vector["verb"].as_str().unwrap().into(),
        namespace: vector["namespace"].as_str().unwrap().into(),
        object: match &vector["object"] {
            Value::Null => None,
            object => Some((
                object["size"].as_i64().unwrap(),
                object["public"].as_bool().unwrap(),
            )),
        },
    }
}

fn data_of(vector: &Value) -> ConditionsData {
    data(
        vector["dataNamespace"].as_str().unwrap(),
        vector["dataSize"].as_i64().unwrap(),
        vector["dataPublic"].as_bool().unwrap(),
    )
}

fn strings(value: &Value) -> Vec<String> {
    value
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s.as_str().unwrap().to_string())
        .collect()
}

/// Kind, Deny policy ids, Allow policy ids.
fn parts(decision: &ConditionsAwareDecision) -> (String, Vec<String>, Vec<String>) {
    let descriptions =
        |conditions: &[Condition]| conditions.iter().map(|c| c.description.clone()).collect();
    match decision {
        ConditionsAwareDecision::Unconditional(decision) => {
            (decision_name(*decision).to_string(), vec![], vec![])
        }
        ConditionsAwareDecision::ConditionsMap(conditions_map) => (
            "ConditionsMap".to_string(),
            descriptions(&conditions_map.deny_conditions),
            descriptions(&conditions_map.allow_conditions),
        ),
        ConditionsAwareDecision::Union(_) => ("Union".to_string(), vec![], vec![]),
    }
}

#[test]
fn issued_decisions_agree_with_the_reference() {
    let vectors = vectors();
    let mut compared = 0;
    let mut kinds: BTreeMap<String, usize> = BTreeMap::new();
    for vector in vectors["issued"].as_array().unwrap() {
        let policies = match vector["policies"].as_str().unwrap() {
            "all" => POLICIES.to_vec(),
            "permit" => permit_policies(),
            "illTyped" => policies_with_ill_typed(),
            other => panic!("policy set {other}"),
        };
        let configuration =
            configuration_with(&policies, vector["limit"].as_u64().unwrap() as usize);
        let issued = configuration.conditions_aware_authorize(&attributes_of(vector));
        let (kind, deny, allow) = parts(&issued);
        assert_eq!(kind, vector["kind"].as_str().unwrap(), "kind of {vector}");
        assert_eq!(
            deny,
            strings(&vector["deny"]),
            "Deny conditions of {vector}"
        );
        assert_eq!(
            allow,
            strings(&vector["allow"]),
            "Allow conditions of {vector}"
        );
        // what a caller that does not ask for conditions gets
        assert_eq!(
            configuration.authorize(&attributes_of(vector)),
            issued.fold_down()
        );
        *kinds.entry(kind).or_default() += 1;
        compared += 1;
    }
    println!("issued decisions compared: {compared}, by kind: {kinds:?}");
    assert_eq!(compared, 432, "the number of issued vectors changed");
    for kind in ["Allow", "Deny", "NoOpinion", "ConditionsMap"] {
        assert!(
            kinds.get(kind).copied().unwrap_or(0) >= 10,
            "vacuity guard: {kind} in {kinds:?}"
        );
    }
}

#[test]
fn evaluated_decisions_full_and_consistent_agree_with_the_reference() {
    let vectors = vectors();
    let configuration = configuration(128);
    let mut compared = 0;
    let mut consistent_pairs = 0;
    let mut evaluated_maps: BTreeMap<&'static str, usize> = BTreeMap::new();
    for vector in vectors["evaluated"].as_array().unwrap() {
        let attributes = attributes_of(vector);
        let conditions_data = data_of(vector);
        let issued = configuration.conditions_aware_authorize(&attributes);
        let evaluated = configuration.evaluate_conditions(&issued, &conditions_data);
        let full = configuration.full(&attributes, &conditions_data);
        assert_eq!(
            decision_name(evaluated),
            vector["evaluated"].as_str().unwrap(),
            "evaluated of {vector}"
        );
        assert_eq!(
            decision_name(full),
            vector["full"].as_str().unwrap(),
            "full of {vector}"
        );
        let is_consistent = match (
            configuration.builder.to_partial(&attributes),
            configuration.builder.to_concrete(&conditions_data),
        ) {
            (ToPartial::Built(partial_input), Some(concrete_input)) => {
                consistent(&configuration.schema, &partial_input, &concrete_input)
            }
            _ => false,
        };
        assert_eq!(
            is_consistent,
            vector["consistent"].as_bool().unwrap(),
            "consistent of {vector}"
        );
        if is_consistent {
            consistent_pairs += 1;
            // what the rules require (every pair of the grid
            // is in the domain at limit 128), seen on the Rust side
            match &issued {
                ConditionsAwareDecision::Unconditional(decision) => {
                    assert_eq!(*decision, full, "{vector}")
                }
                _ => {
                    assert_eq!(evaluated, full, "{vector}");
                    *evaluated_maps.entry(decision_name(evaluated)).or_default() += 1;
                }
            }
        }
        compared += 1;
    }
    println!("evaluated decisions compared: {compared}, consistent pairs: {consistent_pairs}, maps evaluated on consistent data: {evaluated_maps:?}");
    assert_eq!(compared, 1296, "the number of evaluated vectors changed");
    assert!(
        consistent_pairs >= 60,
        "vacuity guard: {consistent_pairs} consistent pairs"
    );
    for decision in ["Allow", "Deny", "NoOpinion"] {
        assert!(
            evaluated_maps.get(decision).copied().unwrap_or(0) >= 2,
            "vacuity guard: {decision} in {evaluated_maps:?}"
        );
    }
}

fn result_of_letter(letter: char) -> ConditionEvaluationResult {
    match letter {
        't' => ConditionEvaluationResult::True,
        'f' => ConditionEvaluationResult::False,
        'e' => ConditionEvaluationResult::Error,
        _ => ConditionEvaluationResult::Unevaluatable,
    }
}

/// Conditions whose id is the list's letter and the position, as in the vectors.
fn conditions_of(list: &str, assignment: &str) -> Vec<Condition> {
    (0..assignment.len())
        .map(|i| Condition {
            id: format!("{list}{i}"),
            r#type: String::new(),
            condition: String::new(),
            description: String::new(),
        })
        .collect()
}

#[test]
fn conditions_map_partial_evaluation_and_evaluation_agree_with_the_reference() {
    let vectors = vectors();
    let mut compared = 0;
    let mut maps = 0;
    let mut evaluated = 0;
    for vector in vectors["conditionsMap"].as_array().unwrap() {
        let deny = vector["deny"].as_str().unwrap();
        let no_opinion = vector["noOpinion"].as_str().unwrap();
        let allow = vector["allow"].as_str().unwrap();
        let conditions_map = ConditionsMap {
            deny_conditions: conditions_of("d", deny),
            no_opinion_conditions: conditions_of("n", no_opinion),
            allow_conditions: conditions_of("a", allow),
        };
        let result_of = |c: &Condition| {
            let letters = match &c.id[..1] {
                "d" => deny,
                "n" => no_opinion,
                _ => allow,
            };
            result_of_letter(
                letters
                    .chars()
                    .nth(c.id[1..].parse::<usize>().unwrap())
                    .unwrap(),
            )
        };
        match conditions_map.partially_evaluate(result_of) {
            ConditionsAwareDecision::Unconditional(decision) => {
                assert_eq!(
                    decision_name(decision),
                    vector["partial"].as_str().unwrap(),
                    "{vector}"
                );
                assert!(vector["remaining"].as_array().unwrap().is_empty());
            }
            ConditionsAwareDecision::ConditionsMap(remaining) => {
                assert_eq!(
                    "ConditionsMap",
                    vector["partial"].as_str().unwrap(),
                    "{vector}"
                );
                let ids: Vec<String> = remaining.all().iter().map(|c| c.id.clone()).collect();
                assert_eq!(ids, strings(&vector["remaining"]), "{vector}");
                // each remaining condition stays in its own list (the id starts with the list's letter)
                for (list, letter) in [
                    (&remaining.deny_conditions, 'd'),
                    (&remaining.no_opinion_conditions, 'n'),
                    (&remaining.allow_conditions, 'a'),
                ] {
                    assert!(list.iter().all(|c| c.id.starts_with(letter)), "{vector}");
                }
                maps += 1;
            }
            ConditionsAwareDecision::Union(_) => panic!("a union from a map: {vector}"),
        }
        if let Some(expected) = vector["evaluate"].as_str() {
            let outcome_of = |c: &Condition| match result_of(c) {
                ConditionEvaluationResult::True => BooleanOrError::True,
                ConditionEvaluationResult::Error => BooleanOrError::Error,
                _ => BooleanOrError::False,
            };
            let decision: Decision = conditions_map.evaluate(outcome_of);
            assert_eq!(decision_name(decision), expected, "{vector}");
            evaluated += 1;
        }
        compared += 1;
    }
    println!(
        "maps compared: {compared}, partial evaluation left a map: {maps}, evaluated: {evaluated}"
    );
    assert_eq!(
        compared, 2205,
        "the number of ConditionsMap vectors changed"
    );
    assert!(
        maps >= 500 && evaluated >= 600,
        "vacuity guard: {maps} maps, {evaluated} evaluated"
    );
}
