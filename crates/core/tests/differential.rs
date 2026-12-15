//! Generated policies, attributes and data over the toy schema, from a fixed seed: the authorizer
//! against the reference `full` (the original policies on the concrete request, Kubernetes semantics).
//!
//! What the authorizer must satisfy for every configuration is checked case by case:
//! * Sound, on every consistent pair: an Allow is an Allow of `full`; a Deny of `full` is a Deny.
//! * Exact, on the domain: the decision is `full`.
//!
//! Deterministic: one linear congruential generator, fixed seeds, no new dependency.

mod common;

use common::*;
use kca_core::authorizer::{EntityBuilder, ToPartial};
use kca_core::cedar_adapter::{consistent, encode, residual_policies};
use kca_core::conditions_aware_decision::ConditionsAwareDecision;
use kca_core::decision::Decision;
use std::collections::BTreeMap;

/// Knuth's MMIX linear congruential generator.
struct Generator(u64);

impl Generator {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0 >> 33
    }

    fn below(&mut self, bound: u64) -> u64 {
        self.next() % bound
    }

    fn pick<'a>(&mut self, choices: &[&'a str]) -> &'a str {
        choices[self.below(choices.len() as u64) as usize]
    }
}

/// A Boolean expression over the attributes of the resource. Some atoms can overflow, on the data or
/// by themselves.
fn expression(generator: &mut Generator, depth: u32) -> String {
    if depth == 0 || generator.below(3) == 0 {
        return generator
            .pick(&[
                "resource.public",
                "resource.size == 0",
                "resource.size < 2",
                r#"resource.namespace == "default""#,
                r#"resource.namespace == "kube-system""#,
                "true",
                "false",
                // overflows from size 2
                "0 < resource.size * 4611686018427387904",
                // underflows below size 0
                "0 < resource.size - 9223372036854775807 - 1",
                // overflows whatever the data is
                "0 < 4611686018427387904 * 4",
                // more kinds of literals and operators for the text of a residual policy
                r#"resource.namespace like "kube-*""#,
                "[0, 2].contains(resource.size)",
                r#"{"a": resource.size, "b": "x"}.a == 1"#,
                r#"principal == User::"alice""#,
                "resource is Secret",
                r#"(if resource.public then ip("10.0.0.1") else ip("10.0.0.2")).isInRange(ip("10.0.0.1/32"))"#,
                r#"(if resource.public then "a\"b" else "\u{1F512}") == "a\"b""#,
            ])
            .to_string();
    }
    let left = expression(generator, depth - 1);
    let right = expression(generator, depth - 1);
    match generator.below(4) {
        0 => format!("({left} && {right})"),
        1 => format!("({left} || {right})"),
        2 => format!("!({left})"),
        _ => format!(
            "(if {left} then {right} else {})",
            expression(generator, depth - 1)
        ),
    }
}

fn policy(generator: &mut Generator) -> String {
    let effect = generator.pick(&["permit", "permit", "forbid"]);
    let action = generator.pick(&[
        "action",
        r#"action == Action::"create""#,
        r#"action == Action::"update""#,
        r#"action in [Action::"create", Action::"update"]"#,
    ]);
    format!(
        "{effect} (principal, {action}, resource) when {{ {} }};",
        expression(generator, 2)
    )
}

fn attributes(generator: &mut Generator) -> Attributes {
    Attributes {
        verb: generator.pick(&["create", "update"]).into(),
        namespace: generator.pick(&["default", "kube-system"]).into(),
        object: if generator.below(3) == 0 {
            Some((generator.below(5) as i64 - 1, generator.below(2) == 0))
        } else {
            None
        },
    }
}

/// Data of the same request as the attributes: what was known stays, the rest is chosen.
fn data_for(generator: &mut Generator, attributes: &Attributes) -> ConditionsData {
    let (size, public) = attributes
        .object
        .unwrap_or((generator.below(5) as i64 - 1, generator.below(2) == 0));
    data(&attributes.namespace, size, public)
}

fn run(seed: u64, cases: usize, counts: &mut BTreeMap<&'static str, usize>) {
    let mut generator = Generator(seed);
    let mut count = |name: &'static str| *counts.entry(name).or_default() += 1;
    for case in 0..cases {
        let texts: Vec<String> = (0..1 + generator.below(4))
            .map(|_| policy(&mut generator))
            .collect();
        let ids: Vec<String> = (0..texts.len()).map(|i| format!("policy{i}")).collect();
        let pairs: Vec<(&str, &str)> = ids
            .iter()
            .map(String::as_str)
            .zip(texts.iter().map(String::as_str))
            .collect();
        let configuration = configuration_with(&pairs, 128);
        let attributes = attributes(&mut generator);
        let conditions_data = data_for(&mut generator, &attributes);
        let context =
            format!("seed {seed} case {case}: {texts:?} {attributes:?} {conditions_data:?}");

        let (ToPartial::Built(partial_input), Some(concrete_input)) = (
            configuration.builder.to_partial(&attributes),
            configuration.builder.to_concrete(&conditions_data),
        ) else {
            panic!("the builder did not build: {context}");
        };
        assert!(
            consistent(&configuration.schema, &partial_input, &concrete_input),
            "not consistent: {context}"
        );

        let full = configuration.full(&attributes, &conditions_data);
        let issued = configuration.conditions_aware_authorize(&attributes);
        let evaluated = configuration.evaluate_conditions(&issued, &conditions_data);
        // what the API server comes to: the unconditional decision, or the evaluated conditions
        let decision = match &issued {
            ConditionsAwareDecision::Unconditional(decision) => *decision,
            ConditionsAwareDecision::ConditionsMap(_) => evaluated,
            ConditionsAwareDecision::Union(_) => panic!("a union: {context}"),
        };

        // Sound
        if decision == Decision::Allow {
            assert_eq!(
                full,
                Decision::Allow,
                "an Allow that full does not give: {context}"
            );
        }
        if full == Decision::Deny {
            assert_eq!(
                decision,
                Decision::Deny,
                "a Deny of full is lost: {context}"
            );
            assert!(
                issued.possible_decisions().deny,
                "Deny is not possible: {context}"
            );
        }
        if configuration.authorize(&attributes) == Decision::Allow {
            assert_eq!(
                issued,
                ConditionsAwareDecision::Unconditional(Decision::Allow),
                "{context}"
            );
        }
        // Guarded: the evaluation stays within the possible decisions
        if !issued.is_unconditional() {
            assert!(
                issued.possible_decisions().has(evaluated),
                "outside the possible decisions: {context}"
            );
        }

        // Exact on the domain: partial evaluation succeeds and every residual that is neither false nor
        // an error is encodable (the limit of 128 conditions is never reached here)
        let in_domain = match residual_policies(
            &configuration.schema,
            &configuration.policies,
            &partial_input,
        ) {
            Ok(residuals) => residuals
                .iter()
                .all(|r| r.is_false || r.has_error || encode(r).is_some()),
            Err(_) => false,
        };
        if in_domain {
            assert_eq!(decision, full, "not exact on the domain: {context}");
            count("in the domain");
        } else {
            count("off the domain");
            if decision != full {
                count("off the domain, stricter than full");
            }
        }

        count(match &issued {
            ConditionsAwareDecision::Unconditional(Decision::Allow) => "issued Allow",
            ConditionsAwareDecision::Unconditional(Decision::Deny) => "issued Deny",
            ConditionsAwareDecision::Unconditional(Decision::NoOpinion) => "issued NoOpinion",
            _ => "issued ConditionsMap",
        });
        count(match full {
            Decision::Allow => "full Allow",
            Decision::Deny => "full Deny",
            Decision::NoOpinion => "full NoOpinion",
        });
        if !issued.is_unconditional() {
            count(match evaluated {
                Decision::Allow => "map evaluated to Allow",
                Decision::Deny => "map evaluated to Deny",
                Decision::NoOpinion => "map evaluated to NoOpinion",
            });
        }
        // Cedar's own semantics would differ here: a forbid errors and nothing else denies
        let outcomes = configuration
            .policies
            .outcomes(&concrete_input, partial_input.action());
        if outcomes.iter().any(|(_, outcome)| outcome.is_error()) {
            count("a policy errors on the data");
        }
    }
}

#[test]
fn the_authorizer_is_sound_everywhere_and_exact_on_the_domain() {
    let mut counts = BTreeMap::new();
    for seed in [1, 2, 3, 5681] {
        run(seed, 500, &mut counts);
    }
    println!("{counts:#?}");
    let at_least = |name: &str, minimum: usize| {
        let count = counts.get(name).copied().unwrap_or(0);
        assert!(
            count >= minimum,
            "vacuity guard: {name} = {count}, expected at least {minimum}: {counts:?}"
        );
    };
    assert_eq!(counts["in the domain"] + counts["off the domain"], 2000);
    for (name, minimum) in [
        ("in the domain", 1000),
        ("off the domain", 20),
        ("off the domain, stricter than full", 5),
        ("issued Allow", 100),
        ("issued Deny", 100),
        ("issued NoOpinion", 100),
        ("issued ConditionsMap", 100),
        ("full Allow", 100),
        ("full Deny", 100),
        ("full NoOpinion", 100),
        ("map evaluated to Allow", 20),
        ("map evaluated to Deny", 20),
        ("map evaluated to NoOpinion", 20),
        ("a policy errors on the data", 100),
    ] {
        at_least(name, minimum);
    }
}
