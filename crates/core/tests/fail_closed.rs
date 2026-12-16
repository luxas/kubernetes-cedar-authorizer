//! Kubernetes fail-closed semantics of the Cedar authorizer, one test per case.

mod common;

use common::*;
use kca_core::authorizer::{
    condition_outcome, static_condition_result, CedarConfiguration, EntityBuilder, ReadPlan,
    ToPartial, RESIDUAL_POLICY_TYPE, UNENCODABLE_RESIDUAL_POLICY_TYPE,
};
use kca_core::cedar_adapter::{
    ConcreteInput, PartialInput, Policies, Schema, Uid, MAXIMUM_CONDITION_BYTES,
};
use kca_core::conditions_aware_decision::ConditionsAwareDecision;
use kca_core::conditions_map::{Condition, ConditionsMap};
use kca_core::decision::{BooleanOrError, ConditionEvaluationResult, Decision};
use serde_json::json;

fn issued_map(
    configuration: &CedarConfiguration<ToyBuilder>,
    attributes: &Attributes,
) -> ConditionsMap {
    match configuration.conditions_aware_authorize(attributes) {
        ConditionsAwareDecision::ConditionsMap(conditions_map) => conditions_map,
        other => panic!("expected a ConditionsMap, got {other:?}"),
    }
}
#[test]
fn a_forbid_that_errors_at_authorization_time_is_deny_although_a_permit_is_true() {
    let configuration = configuration(128);
    // size 2: `forbid-large` overflows; `permit-public` is true
    let decision = configuration.conditions_aware_authorize(&known_object("default", 2, true));
    assert_eq!(
        decision,
        ConditionsAwareDecision::Unconditional(Decision::Deny)
    );
    assert_eq!(
        configuration.authorize(&known_object("default", 2, true)),
        Decision::Deny
    );
    // the reference agrees, and without the forbid the request is allowed
    assert_eq!(
        configuration.full(&known_object("default", 2, true), &data("default", 2, true)),
        Decision::Deny
    );
    let without_forbid = configuration_with(&permit_policies(), 128);
    assert_eq!(
        without_forbid.conditions_aware_authorize(&known_object("default", 2, true)),
        ConditionsAwareDecision::Unconditional(Decision::Allow)
    );
}

/// An erroring forbid is a Deny at authorization, the `satisfied` case.
#[test]
fn a_forbid_that_is_true_at_authorization_time_is_deny_whatever_is_unknown() {
    let configuration = configuration(128);
    assert_eq!(
        configuration.conditions_aware_authorize(&unknown_object("kube-system")),
        ConditionsAwareDecision::Unconditional(Decision::Deny)
    );
}
#[test]
fn a_forbid_that_errors_when_its_condition_is_evaluated_is_deny() {
    let configuration = configuration(128);
    let issued = configuration.conditions_aware_authorize(&unknown_object("default"));
    assert_eq!(
        shape(&issued),
        "ConditionsMap(deny=[forbid-large], allow=[permit-public, permit-underflow])"
    );
    // size 2: the Deny condition overflows; the Allow condition `permit-public` is true
    assert_eq!(
        configuration.evaluate_conditions(&issued, &data("default", 2, true)),
        Decision::Deny
    );
    // the same data without the error is allowed, so the Deny comes from the error
    assert_eq!(
        configuration.evaluate_conditions(&issued, &data("default", 0, true)),
        Decision::Allow
    );
    let conditions_map = issued_map(&configuration, &unknown_object("default"));
    let concrete_input = configuration.builder.to_concrete(&data("default", 2, true));
    assert_eq!(
        condition_outcome(concrete_input.as_ref(), &conditions_map.deny_conditions[0]),
        BooleanOrError::Error
    );
}

#[test]
fn a_permit_that_errors_never_allows_and_takes_nothing_from_a_true_permit() {
    let configuration = configuration(128);
    // at authorization time: size -1 underflows `permit-underflow`
    assert_eq!(
        configuration.conditions_aware_authorize(&known_object("default", -1, false)),
        ConditionsAwareDecision::Unconditional(Decision::NoOpinion)
    );
    assert_eq!(
        configuration.conditions_aware_authorize(&known_object("default", -1, true)),
        ConditionsAwareDecision::Unconditional(Decision::Allow)
    );
    // at evaluation time
    let issued = configuration.conditions_aware_authorize(&unknown_object("default"));
    assert_eq!(
        configuration.evaluate_conditions(&issued, &data("default", -1, false)),
        Decision::NoOpinion
    );
    assert_eq!(
        configuration.evaluate_conditions(&issued, &data("default", -1, true)),
        Decision::Allow
    );
}

/// A residual that is open but has an error node inside cannot be encoded. An unencodable
/// `forbid` denies (`issues_deny_for_unencodable_forbid`), an unencodable `permit` never allows.
#[test]
fn a_residual_with_an_error_node_inside_fails_closed() {
    // `resource.public && <overflow>`: open while `public` is unknown, with an error node
    let nested = r#"(principal, action == Action::"create", resource) when { resource.public && 0 < 4611686018427387904 * 4 };"#;
    let forbid = format!("forbid {nested}");
    let permit = format!("permit {nested}");
    let always = r#"permit (principal, action == Action::"create", resource) when { true };"#;

    let with_forbid = configuration_with(&[("always", always), ("nested-forbid", &forbid)], 128);
    assert_eq!(
        with_forbid.conditions_aware_authorize(&unknown_object("default")),
        ConditionsAwareDecision::Unconditional(Decision::Deny)
    );
    // on data where the forbid is false (`public` false), `full` allows: the Deny is the fail-closed one
    assert_eq!(
        with_forbid.full(&unknown_object("default"), &data("default", 0, false)),
        Decision::Allow
    );

    let with_permit = configuration_with(&[("nested-permit", &permit)], 128);
    assert_eq!(
        with_permit.conditions_aware_authorize(&unknown_object("default")),
        ConditionsAwareDecision::Unconditional(Decision::NoOpinion)
    );
    // next to an open permit the unencodable one stays in the map, as a condition without text
    let open =
        r#"permit (principal, action == Action::"create", resource) when { resource.size == 0 };"#;
    let with_both = configuration_with(&[("nested-permit", &permit), ("open", open)], 128);
    let conditions_map = issued_map(&with_both, &unknown_object("default"));
    assert_eq!(conditions_map.allow_conditions.len(), 2);
    let unencodable = &conditions_map.allow_conditions[0];
    assert_eq!(unencodable.r#type, UNENCODABLE_RESIDUAL_POLICY_TYPE);
    assert_eq!(unencodable.condition, "");
    assert_eq!(unencodable.description, "nested-permit");
    assert_eq!(
        static_condition_result(unencodable),
        ConditionEvaluationResult::Error
    );
    let issued = ConditionsAwareDecision::ConditionsMap(conditions_map);
    // it never allows: size 1 makes `open` false, and `public` true would make the nested permit error
    assert_eq!(
        with_both.evaluate_conditions(&issued, &data("default", 1, true)),
        Decision::NoOpinion
    );
    assert_eq!(
        with_both.evaluate_conditions(&issued, &data("default", 0, true)),
        Decision::Allow
    );
}

/// A residual over the size of one condition cannot be encoded.
#[test]
fn a_residual_over_the_size_of_one_condition_fails_closed() {
    // open while `public` is unknown, and it keeps the string literal; it is false on every data
    let body = |length: usize| {
        format!(
            r#"(principal, action == Action::"create", resource) when {{ (if resource.public then "{}" else "b") == "c" }};"#,
            "x".repeat(length)
        )
    };
    let always = r#"permit (principal, action == Action::"create", resource) when { true };"#;
    let long = format!("forbid {}", body(MAXIMUM_CONDITION_BYTES));
    let configuration = configuration_with(&[("always", always), ("long", &long)], 128);
    assert_eq!(
        configuration.conditions_aware_authorize(&unknown_object("default")),
        ConditionsAwareDecision::Unconditional(Decision::Deny)
    );
    assert_eq!(
        configuration.full(&unknown_object("default"), &data("default", 0, true)),
        Decision::Allow
    );
    // the same policy with a short literal is a condition, and evaluates to Allow
    let short = format!("forbid {}", body(10));
    let configuration = configuration_with(&[("always", always), ("short", &short)], 128);
    let issued = configuration.conditions_aware_authorize(&unknown_object("default"));
    assert_eq!(
        shape(&issued),
        "ConditionsMap(deny=[short], allow=[always])"
    );
    assert_eq!(
        configuration.evaluate_conditions(&issued, &data("default", 0, true)),
        Decision::Allow
    );
    // a permit over the size never allows
    let long_permit = format!(
        "permit {}",
        body(MAXIMUM_CONDITION_BYTES).replace(r#"== "c""#, r#"!= "c""#)
    );
    let configuration = configuration_with(&[("long-permit", &long_permit)], 128);
    assert_eq!(
        configuration.full(&unknown_object("default"), &data("default", 0, true)),
        Decision::Allow
    );
    assert_eq!(
        configuration.conditions_aware_authorize(&unknown_object("default")),
        ConditionsAwareDecision::Unconditional(Decision::NoOpinion)
    );
}

/// The size limit of one condition is exact: a text of 10240 bytes is a condition, one of 10241 is not.
#[test]
fn the_size_limit_of_one_condition_is_exact() {
    let body = |length: usize| {
        format!(
            r#"forbid (principal, action == Action::"create", resource) when {{ (if resource.public then "{}" else "b") == "c" }};"#,
            "x".repeat(length)
        )
    };
    let always = r#"permit (principal, action == Action::"create", resource) when { true };"#;
    let text_length = |length: usize| -> Option<usize> {
        let policy = body(length);
        let configuration = configuration_with(&[("always", always), ("long", &policy)], 128);
        match configuration.conditions_aware_authorize(&unknown_object("default")) {
            ConditionsAwareDecision::ConditionsMap(m) => Some(m.deny_conditions[0].condition.len()),
            ConditionsAwareDecision::Unconditional(Decision::Deny) => None,
            other => panic!("{other:?}"),
        }
    };
    let short = text_length(10).expect("a short residual is a condition");
    // each `x` adds one byte to the JSON text
    let exact = 10 + (MAXIMUM_CONDITION_BYTES - short);
    assert_eq!(text_length(exact), Some(MAXIMUM_CONDITION_BYTES));
    assert_eq!(text_length(exact + 1), None);
}

/// A request whose object is unknown gets a ConditionsMap with a Deny condition, and a permit-only set gets none.
#[test]
fn over_the_condition_limit_the_decision_is_the_failure_decision() {
    assert!(matches!(
        configuration(3).conditions_aware_authorize(&unknown_object("default")),
        ConditionsAwareDecision::ConditionsMap(_)
    ));
    assert_eq!(
        configuration(2).conditions_aware_authorize(&unknown_object("default")),
        ConditionsAwareDecision::Unconditional(Decision::Deny)
    );
    // only Allow conditions: NoOpinion, not Deny, and never Allow
    let permits = permit_policies();
    assert!(matches!(
        configuration_with(&permits, 2).conditions_aware_authorize(&unknown_object("default")),
        ConditionsAwareDecision::ConditionsMap(_)
    ));
    assert_eq!(
        configuration_with(&permits, 1).conditions_aware_authorize(&unknown_object("default")),
        ConditionsAwareDecision::Unconditional(Decision::NoOpinion)
    );
}
#[test]
fn a_failure_of_partial_evaluation_is_deny() {
    let ill_typed = configuration_with(&policies_with_ill_typed(), 128);
    // without the ill-typed policy this request is allowed
    assert_eq!(
        configuration(128).conditions_aware_authorize(&known_object("default", 0, true)),
        ConditionsAwareDecision::Unconditional(Decision::Allow)
    );
    assert_eq!(
        ill_typed.conditions_aware_authorize(&known_object("default", 0, true)),
        ConditionsAwareDecision::Unconditional(Decision::Deny)
    );
}

/// The read path fails closed the same way: when partial evaluation fails, the plan of the read is Deny, decided
/// before any solver is asked.
#[test]
fn a_failure_of_partial_evaluation_is_deny_for_a_read() {
    let decided = |plan: ReadPlan| match plan {
        ReadPlan::Decided(decision) => decision,
        ReadPlan::Open(open) => panic!("left open for the solver: {open:?}"),
    };
    // without the ill-typed policy the same request is decided Allow
    assert_eq!(
        decided(configuration(128).plan_read(&known_object("default", 0, true))),
        Decision::Allow
    );
    let ill_typed = configuration_with(&policies_with_ill_typed(), 128);
    assert_eq!(
        decided(ill_typed.plan_read(&known_object("default", 0, true))),
        Decision::Deny
    );
    assert_eq!(
        decided(ill_typed.plan_read(&unknown_object("default"))),
        Decision::Deny
    );
}

/// A builder for the three answers of `to_partial`.
struct AnsweringBuilder {
    schema: Schema,
    answer: &'static str,
}

impl EntityBuilder for AnsweringBuilder {
    type Attributes = ();
    type ConditionsData = ();

    fn to_partial(&self, _attributes: &()) -> ToPartial {
        match self.answer {
            "out of scope" => ToPartial::OutOfScope,
            "failed" => ToPartial::Failed("the builder could not express the request".into()),
            _ => ToPartial::Built(
                PartialInput::new(
                    &self.schema,
                    &Uid::new("User", "alice"),
                    &Uid::new("Action", "create"),
                    &Uid::new("Secret", "s"),
                    json!([{"uid": {"type": "Secret", "id": "s"},
                            "attrs": {"namespace": "kube-system", "size": 0, "public": true}, "parents": []}]),
                )
                .expect("partial input"),
            ),
        }
    }

    fn to_concrete(&self, _conditions_data: &()) -> Option<ConcreteInput> {
        None
    }
}

fn answering(answer: &'static str) -> CedarConfiguration<AnsweringBuilder> {
    CedarConfiguration {
        schema: Schema::parse(SCHEMA).unwrap(),
        policies: Policies::parse(POLICIES).unwrap(),
        builder: AnsweringBuilder {
            schema: Schema::parse(SCHEMA).unwrap(),
            answer,
        },
        condition_limit: 128,
    }
}

/// An out-of-scope request is NoOpinion; `ToPartial::Failed` is Deny.
#[test]
fn out_of_scope_is_no_opinion_and_a_builder_failure_is_deny() {
    // in scope, the request is denied by `forbid-kube-system`
    assert_eq!(
        answering("built").conditions_aware_authorize(&()),
        ConditionsAwareDecision::Unconditional(Decision::Deny)
    );
    assert_eq!(
        answering("out of scope").conditions_aware_authorize(&()),
        ConditionsAwareDecision::Unconditional(Decision::NoOpinion)
    );
    assert_eq!(
        answering("failed").conditions_aware_authorize(&()),
        ConditionsAwareDecision::Unconditional(Decision::Deny)
    );
    // the toy builder: a read is out of scope, also in a namespace a forbid names
    assert_eq!(
        configuration(128).conditions_aware_authorize(&read_request("kube-system")),
        ConditionsAwareDecision::Unconditional(Decision::NoOpinion)
    );
    // a partial input that does not fit the schema: the builder fails, Deny
    let not_in_schema = Attributes {
        verb: "create".into(),
        namespace: "default".into(),
        object: None,
    };
    let mut configuration = configuration(128);
    configuration.builder.schema = Schema::parse("entity User; entity Secret; action create appliesTo { principal: [User], resource: [Secret] };").unwrap();
    assert_eq!(
        configuration.conditions_aware_authorize(&not_in_schema),
        ConditionsAwareDecision::Unconditional(Decision::Deny)
    );
}
#[test]
fn data_that_cannot_be_built_gives_the_failure_decision() {
    let configuration = configuration(128);
    let with_deny = configuration.conditions_aware_authorize(&unknown_object("default"));
    assert_eq!(
        configuration.evaluate_conditions(&with_deny, &data("", 0, true)),
        Decision::Deny
    );
    let allow_only = configuration.conditions_aware_authorize(&update_unknown_object("default"));
    assert_eq!(
        shape(&allow_only),
        "ConditionsMap(deny=[], allow=[permit-update-empty])"
    );
    assert_eq!(
        configuration.evaluate_conditions(&allow_only, &data("", 0, false)),
        Decision::NoOpinion
    );
    // the same decision on data that can be built is allowed
    assert_eq!(
        configuration.evaluate_conditions(&allow_only, &data("default", 0, false)),
        Decision::Allow
    );
}

/// A decision that is not a ConditionsMap is no decision of this authorizer: evaluating it fails closed.
#[test]
fn a_decision_that_is_not_a_map_evaluates_to_its_failure_decision() {
    let configuration = configuration(128);
    let good = data("default", 0, true);
    for (decision, expected) in [
        (
            ConditionsAwareDecision::Unconditional(Decision::Allow),
            Decision::NoOpinion,
        ),
        (
            ConditionsAwareDecision::Unconditional(Decision::NoOpinion),
            Decision::NoOpinion,
        ),
        (
            ConditionsAwareDecision::Unconditional(Decision::Deny),
            Decision::Deny,
        ),
    ] {
        assert_eq!(
            configuration.evaluate_conditions(&decision, &good),
            expected
        );
    }
    let issued = configuration.conditions_aware_authorize(&unknown_object("default"));
    assert_eq!(
        configuration.evaluate_conditions(&issued, &good),
        Decision::Allow
    );
    let union = ConditionsAwareDecision::Union(vec![("cedar".into(), issued)]);
    assert_eq!(
        configuration.evaluate_conditions(&union, &good),
        Decision::Deny
    );
}

/// A condition that carries no residual policy is an error.
#[test]
fn a_condition_that_is_no_residual_policy_is_an_error_in_both_functions() {
    let configuration = configuration(128);
    let conditions_map = issued_map(&configuration, &unknown_object("default"));
    let concrete_input = configuration.builder.to_concrete(&data("default", 0, true));
    let permit_public = conditions_map.allow_conditions[0].clone();
    assert_eq!(permit_public.r#type, RESIDUAL_POLICY_TYPE);
    assert_eq!(
        condition_outcome(concrete_input.as_ref(), &permit_public),
        BooleanOrError::True
    );
    assert_eq!(
        static_condition_result(&permit_public),
        ConditionEvaluationResult::Unevaluatable
    );

    let tampered = [
        Condition {
            r#type: "example.com/other".into(),
            ..permit_public.clone()
        },
        Condition {
            condition: "not json".into(),
            ..permit_public.clone()
        },
        Condition {
            condition: String::new(),
            ..permit_public.clone()
        },
        Condition {
            condition: permit_public.condition.replace("\"when\"", "\"unless\""),
            ..permit_public.clone()
        },
    ];
    for condition in &tampered {
        assert_ne!(condition, &permit_public);
        assert_eq!(
            condition_outcome(concrete_input.as_ref(), condition),
            BooleanOrError::Error,
            "{condition:?}"
        );
        assert_eq!(
            static_condition_result(condition),
            ConditionEvaluationResult::Error,
            "{condition:?}"
        );
    }
    // as a Deny condition a tampered condition denies; as an Allow condition it never allows
    let as_deny = ConditionsAwareDecision::ConditionsMap(ConditionsMap {
        deny_conditions: vec![tampered[0].clone()],
        no_opinion_conditions: vec![],
        allow_conditions: vec![permit_public.clone()],
    });
    assert_eq!(
        configuration.evaluate_conditions(&as_deny, &data("default", 0, true)),
        Decision::Deny
    );
    let as_allow = ConditionsAwareDecision::ConditionsMap(ConditionsMap {
        deny_conditions: vec![],
        no_opinion_conditions: vec![],
        allow_conditions: vec![tampered[1].clone()],
    });
    assert_eq!(
        configuration.evaluate_conditions(&as_allow, &data("default", 0, true)),
        Decision::NoOpinion
    );
}

/// Each condition gets its own outcome, whatever effect its policy text has: a `permit` text among the
/// Deny conditions denies when it is true.
#[test]
fn the_list_a_condition_is_in_decides_its_effect_not_its_text() {
    let configuration = configuration(128);
    let conditions_map = issued_map(&configuration, &unknown_object("default"));
    let permit_public = conditions_map.allow_conditions[0].clone();
    let swapped = ConditionsAwareDecision::ConditionsMap(ConditionsMap {
        deny_conditions: vec![permit_public],
        no_opinion_conditions: vec![],
        allow_conditions: conditions_map.deny_conditions.clone(),
    });
    // `public` true: the former Allow condition is true, now a Deny condition
    assert_eq!(
        configuration.evaluate_conditions(&swapped, &data("default", 0, true)),
        Decision::Deny
    );
    // `public` false, size 1: the former Deny condition (`forbid-large`) is true, now an Allow condition
    assert_eq!(
        configuration.evaluate_conditions(&swapped, &data("default", 1, false)),
        Decision::Allow
    );
    assert_eq!(
        configuration.evaluate_conditions(&swapped, &data("default", 0, false)),
        Decision::NoOpinion
    );
}

/// the data does not say the verb, and the verb of the
/// attributes still decides.
#[test]
fn conditions_are_evaluated_without_the_verb_and_the_verb_still_decides() {
    let configuration = configuration(128);
    let same_data = data("default", 0, false);
    let create = configuration.conditions_aware_authorize(&unknown_object("default"));
    let update = configuration.conditions_aware_authorize(&update_unknown_object("default"));
    assert_eq!(
        configuration.evaluate_conditions(&create, &same_data),
        Decision::NoOpinion
    );
    assert_eq!(
        configuration.evaluate_conditions(&update, &same_data),
        Decision::Allow
    );
    assert_eq!(
        configuration.full(&unknown_object("default"), &same_data),
        Decision::NoOpinion
    );
    assert_eq!(
        configuration.full(&update_unknown_object("default"), &same_data),
        Decision::Allow
    );
}

/// What a condition carries.
#[test]
fn conditions_carry_the_policy_id_and_are_self_contained() {
    let configuration = configuration(128);
    let conditions_map = issued_map(&configuration, &unknown_object("default"));
    let all = conditions_map.all();
    assert_eq!(
        all.iter()
            .map(|c| c.description.as_str())
            .collect::<Vec<_>>(),
        ["forbid-large", "permit-public", "permit-underflow"]
    );
    for condition in &all {
        assert_eq!(condition.r#type, RESIDUAL_POLICY_TYPE);
        assert!(condition.id.starts_with("kubernetes.cedarpolicy.com/p-"));
        assert!(
            !condition.condition.is_empty() && condition.condition.len() <= MAXIMUM_CONDITION_BYTES
        );
    }
    let ids: std::collections::BTreeSet<&str> = all.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(ids.len(), 3);
    // evaluating needs no policy store: another configuration, without policies, gives the same result
    let no_policies = configuration_with(&[], 128);
    let issued = ConditionsAwareDecision::ConditionsMap(conditions_map);
    for (conditions_data, expected) in [
        (data("default", 0, true), Decision::Allow),
        (data("default", 1, true), Decision::Deny),
        (data("default", 0, false), Decision::NoOpinion),
    ] {
        assert_eq!(
            configuration.evaluate_conditions(&issued, &conditions_data),
            expected
        );
        assert_eq!(
            no_policies.evaluate_conditions(&issued, &conditions_data),
            expected
        );
    }
}
