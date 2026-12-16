//! The two endpoints as functions: wire shapes, fold, limits, fail-closed paths, loading.

mod common;

use kubernetes_cedar_authorizer::config;
use kubernetes_cedar_authorizer::wire::{conditions_map_is_valid, AuthorizationOptions};
use serde_json::{json, Value};

const FIVE: [&str; 5] = ["Allow", "Deny", "NoOpinion", "ConditionsMap", "Union"];

fn sar(user: &str, verb: &str, name: &str, handled: Option<&[&str]>) -> Vec<u8> {
    let mut spec = json!({
        "user": user, "groups": ["g"], "uid": "u-1", "extra": {"mfa": ["true"]},
        "resourceAttributes": {"verb": verb, "group": "", "version": "v1", "resource": "configmaps", "namespace": "ns", "name": name},
    });
    if let Some(types) = handled {
        spec["authorizationOptions"] = json!({"handledDecisionTypes": types});
    }
    serde_json::to_vec(&json!({"apiVersion": "authorization.k8s.io/v1", "kind": "SubjectAccessReview", "spec": spec})).unwrap()
}

fn status_of(reply: &kubernetes_cedar_authorizer::service::Reply) -> Value {
    assert_eq!(
        reply.status,
        200,
        "{}",
        String::from_utf8_lossy(&reply.body)
    );
    let body: Value = serde_json::from_slice(&reply.body).unwrap();
    assert_eq!(body["apiVersion"], "authorization.k8s.io/v1");
    assert_eq!(body["kind"], "SubjectAccessReview");
    body["status"].clone()
}

#[test]
fn unconditional_decisions_have_the_status_shape_of_their_type() {
    let service = common::service("unconditional", false);
    let allow = status_of(&service.authorize(&sar("e2e-allow", "delete", "cm", Some(&FIVE))));
    assert_eq!(
        (allow["allowed"].clone(), allow["denied"].clone()),
        (json!(true), Value::Null),
        "{allow}"
    );
    // a matching forbid: NoOpinion with the reason, `denied` unset, so a later authorizer still decides
    let deny = status_of(&service.authorize(&sar("e2e-deny", "delete", "cm", Some(&FIVE))));
    assert_eq!(
        (
            deny["allowed"].clone(),
            deny["denied"].clone(),
            deny["reason"].clone()
        ),
        (
            json!(false),
            Value::Null,
            json!("no allow policy matched, or a forbid policy matched")
        ),
        "{deny}"
    );
    let none = status_of(&service.authorize(&sar("someone-else", "delete", "cm", Some(&FIVE))));
    assert_eq!(none, json!({"allowed": false}));
    // a verb or a resource out of scope: no opinion
    let get = status_of(&service.authorize(&sar("e2e-allow", "get", "cm", Some(&FIVE))));
    assert_eq!(get, json!({"allowed": false}));
}

#[test]
fn a_conditional_decision_goes_only_to_a_client_that_handles_all_five_types() {
    let service = common::service("conditional", false);
    // create by e2e-a: permit and forbid depend on the object
    let aware = status_of(&service.authorize(&sar("e2e-a", "create", "", Some(&FIVE))));
    assert_eq!(
        (
            aware["allowed"].clone(),
            aware["denied"].clone(),
            aware["reason"].clone()
        ),
        (json!(false), Value::Null, Value::Null),
        "{aware}"
    );
    assert_eq!(aware["evaluationError"], Value::Null);
    let decision = &aware["conditionalDecision"];
    assert_eq!(decision["type"], "ConditionsMap");
    let allow = &decision["conditionsMap"]["allowConditions"][0];
    // the residual forbid goes out as a NoOpinion condition
    assert!(decision["conditionsMap"]["denyConditions"].is_null());
    let deny = &decision["conditionsMap"]["noOpinionConditions"][0];
    assert!(
        allow["id"]
            .as_str()
            .unwrap()
            .starts_with("kubernetes.cedarpolicy.com/p-"),
        "{allow}"
    );
    assert_eq!(allow["type"], "kubernetes.cedarpolicy.com/residual-policy");
    assert_eq!(allow["description"], "policy0");
    assert_eq!(deny["description"], "policy1");
    // the same request, from a client that lacks Union, or has no options: the fold (Deny: there is a Deny
    // condition), answered NoOpinion with the reason
    for handled in [
        Some(&FIVE[..4]),
        Some(&["Allow", "Deny", "NoOpinion"][..]),
        Some(&["ConditionsMap"][..]),
        None,
    ] {
        let folded = status_of(&service.authorize(&sar("e2e-a", "create", "", handled)));
        assert_eq!(
            (
                folded["allowed"].clone(),
                folded["denied"].clone(),
                folded["reason"].clone()
            ),
            (
                json!(false),
                Value::Null,
                json!("no allow policy matched, or a forbid policy matched")
            ),
            "{handled:?}: {folded}"
        );
        assert!(folded.get("conditionalDecision").is_none());
    }
}

fn acr(decision: Value, user: &str, uid: &str, object: Value, version: &str) -> Vec<u8> {
    serde_json::to_vec(&json!({
        "apiVersion": "authorization.k8s.io/v1alpha1", "kind": "AuthorizationConditionsReview",
        "request": {"decision": decision, "admissionRequest": {
            "uid": uid, "requestKind": {"group": "", "version": version, "kind": "ConfigMap"},
            "requestResource": {"group": "", "version": version, "resource": "configmaps"}, "requestSubResource": "",
            "name": "", "namespace": "ns", "operation": "CREATE", "object": object,
            "userInfo": {"username": user, "uid": "u-1", "groups": ["g"], "extra": {"mfa": ["true"]}},
        }},
    }))
    .unwrap()
}

fn issued_map(service: &kubernetes_cedar_authorizer::service::Service) -> Value {
    let status = status_of(&service.authorize(&sar("e2e-a", "create", "", Some(&FIVE))));
    status["conditionalDecision"].clone()
}

fn response_of(reply: &kubernetes_cedar_authorizer::service::Reply) -> Value {
    assert_eq!(reply.status, 200);
    let body: Value = serde_json::from_slice(&reply.body).unwrap();
    assert_eq!(body["apiVersion"], "authorization.k8s.io/v1alpha1");
    assert_eq!(body["kind"], "AuthorizationConditionsReview");
    body["response"].clone()
}

#[test]
fn conditions_are_evaluated_on_the_object_and_the_uid_is_copied() {
    let service = common::service("review", true);
    let map = issued_map(&service);
    let named = json!({"apiVersion": "v1", "kind": "ConfigMap", "metadata": {"name": "x"}});
    let allowed =
        response_of(&service.conditions_review(&acr(map.clone(), "e2e-a", "uid-1", named, "v1")));
    assert_eq!(
        allowed,
        json!({"uid": "uid-1", "decision": {"type": "Allow", "allow": {}}})
    );
    let bad = json!({"apiVersion": "v1", "kind": "ConfigMap", "metadata": {"name": "x", "labels": {"tier": "bad"}}});
    // the forbid holds: its condition is a NoOpinion condition, so the webhook abstains
    let abstained =
        response_of(&service.conditions_review(&acr(map.clone(), "e2e-a", "uid-2", bad, "v1")));
    assert_eq!(
        abstained,
        json!({"uid": "uid-2", "decision": {"type": "NoOpinion", "noOpinion": {}}})
    );
    let unnamed = json!({"apiVersion": "v1", "kind": "ConfigMap", "metadata": {}});
    let none =
        response_of(&service.conditions_review(&acr(map.clone(), "e2e-a", "uid-3", unnamed, "v1")));
    assert_eq!(none["decision"]["type"], "NoOpinion");
    // a version the schema does not have: the object has no typed version, so neither the permit nor the
    // forbid on request.v1 applies (the version alone never denies)
    let v9 = json!({"apiVersion": "v9", "kind": "ConfigMap", "metadata": {"name": "x"}});
    let untyped =
        response_of(&service.conditions_review(&acr(map.clone(), "e2e-a", "uid-4", v9, "v9")));
    assert_eq!(untyped["decision"]["type"], "NoOpinion");
    // the counters count requests per user
    let counters: Value = serde_json::from_slice(&service.counters().unwrap().body).unwrap();
    assert_eq!(counters, json!({"conditionsReviewsByUser": {"e2e-a": 4}}));
}

#[test]
fn an_answer_the_api_server_would_refuse_is_never_given() {
    let service = common::service("possible", false);
    // a map with an Allow condition only: Deny is not possible, whatever the object says
    let mut map = issued_map(&service);
    map["conditionsMap"]
        .as_object_mut()
        .unwrap()
        .remove("denyConditions");
    let bad = json!({"apiVersion": "v1", "kind": "ConfigMap", "metadata": {"name": "x", "labels": {"tier": "bad"}}});
    let reply = response_of(&service.conditions_review(&acr(map, "e2e-a", "u", bad, "v1")));
    assert_ne!(reply["decision"]["type"], "Deny");
    // an unconditional or union decision is no decision of this authorizer: fails closed
    let object = json!({"apiVersion": "v1", "kind": "ConfigMap", "metadata": {"name": "x"}});
    let allow = json!({"type": "Allow", "allow": {}});
    let reply =
        response_of(&service.conditions_review(&acr(allow, "e2e-a", "u", object.clone(), "v1")));
    assert_eq!(reply["decision"]["type"], "NoOpinion");
    let unknown = json!({"type": "Mystery"});
    let reply = response_of(&service.conditions_review(&acr(unknown, "e2e-a", "u", object, "v1")));
    assert_eq!(reply["uid"], "u");
}

#[test]
fn counters_are_off_unless_asked_for() {
    assert!(common::service("counters-off", false).counters().is_none());
    assert!(common::service("counters-on", true).counters().is_some());
}

#[test]
fn what_is_no_review_is_a_400_and_echoes_nothing() {
    let service = common::service("malformed", false);
    for body in [
        &b""[..],
        b"not json",
        b"{}",
        br#"{"apiVersion":"authorization.k8s.io/v1beta1","kind":"SubjectAccessReview"}"#,
        br#"[1]"#,
    ] {
        let reply = service.authorize(body);
        assert_eq!(reply.status, 400, "{}", String::from_utf8_lossy(body));
        let reply = service.conditions_review(body);
        assert_eq!(reply.status, 400);
        assert!(!String::from_utf8_lossy(&reply.body).contains("not json"));
    }
    // a conditions review of another version or kind
    let object = json!({"apiVersion": "v1", "kind": "ConfigMap", "metadata": {"name": "x"}});
    let decision = json!({"type": "Allow", "allow": {}});
    for (api_version, kind) in [
        ("authorization.k8s.io/v1", "AuthorizationConditionsReview"),
        ("authorization.k8s.io/v1alpha1", "SubjectAccessReview"),
    ] {
        let mut body: Value =
            serde_json::from_slice(&acr(decision.clone(), "e2e-a", "u", object.clone(), "v1"))
                .unwrap();
        body["apiVersion"] = json!(api_version);
        body["kind"] = json!(kind);
        assert_eq!(
            service
                .conditions_review(&serde_json::to_vec(&body).unwrap())
                .status,
            400,
            "{api_version} {kind}"
        );
    }
    // a conditions review without a decision or an admission request
    let body = br#"{"apiVersion":"authorization.k8s.io/v1alpha1","kind":"AuthorizationConditionsReview","request":{}}"#;
    assert_eq!(service.conditions_review(body).status, 400);
    // a non-resource request is no opinion
    let body = br#"{"apiVersion":"authorization.k8s.io/v1","kind":"SubjectAccessReview","spec":{"user":"u","nonResourceAttributes":{"path":"/x","verb":"get"}}}"#;
    assert_eq!(
        status_of(&service.authorize(body)),
        json!({"allowed": false})
    );
}

#[test]
fn handled_decision_types_need_all_five() {
    let options = |types: &[&str]| {
        Some(
            serde_json::from_value::<AuthorizationOptions>(json!({"handledDecisionTypes": types}))
                .unwrap(),
        )
    };
    assert!(AuthorizationOptions::supports_conditional_authorization(
        &options(&FIVE)
    ));
    // a superset, in another order, is enough
    assert!(AuthorizationOptions::supports_conditional_authorization(
        &options(&[
            "Union",
            "ConditionsMap",
            "NoOpinion",
            "Deny",
            "Allow",
            "Other"
        ])
    ));
    assert!(!AuthorizationOptions::supports_conditional_authorization(
        &options(&FIVE[..4])
    ));
    assert!(!AuthorizationOptions::supports_conditional_authorization(
        &options(&["ConditionsMap", "Union"])
    ));
    assert!(!AuthorizationOptions::supports_conditional_authorization(
        &None
    ));
}

#[test]
fn conditions_beyond_the_limits_of_the_api_server_are_not_sent() {
    use kca_core::conditions_map::{Condition, ConditionsMap};
    let condition = |id: &str| Condition {
        id: id.into(),
        r#type: "kubernetes.cedarpolicy.com/residual-policy".into(),
        condition: "{}".into(),
        description: "d".into(),
    };
    let map = |deny: Vec<Condition>, allow: Vec<Condition>| ConditionsMap {
        deny_conditions: deny,
        no_opinion_conditions: vec![],
        allow_conditions: allow,
    };
    let ok = map(
        vec![condition("example.com/a")],
        vec![condition("example.com/b")],
    );
    assert!(conditions_map_is_valid(&ok));
    // a duplicate id across lists, an id that is no label key, an oversized text or description
    assert!(!conditions_map_is_valid(&map(
        vec![condition("example.com/a")],
        vec![condition("example.com/a")]
    )));
    assert!(!conditions_map_is_valid(&map(
        vec![condition("not a key")],
        vec![]
    )));
    assert!(!conditions_map_is_valid(&map(
        vec![condition("a/b/c")],
        vec![]
    )));
    let mut big = condition("example.com/big");
    big.condition = "x".repeat(10241);
    assert!(!conditions_map_is_valid(&map(vec![big.clone()], vec![])));
    big.condition = "x".repeat(10240);
    assert!(conditions_map_is_valid(&map(vec![big.clone()], vec![])));
    big.description = "d".repeat(1025);
    assert!(!conditions_map_is_valid(&map(vec![big], vec![])));
    let many: Vec<Condition> = (0..129)
        .map(|n| condition(&format!("example.com/c{n}")))
        .collect();
    assert!(!conditions_map_is_valid(&map(many, vec![])));
    let exactly: Vec<Condition> = (0..128)
        .map(|n| condition(&format!("example.com/c{n}")))
        .collect();
    assert!(conditions_map_is_valid(&map(exactly, vec![])));
    // Go `IsDomainPrefixedKey`: an id or a type without a domain prefix is refused
    assert!(!conditions_map_is_valid(&map(
        vec![condition("foo")],
        vec![]
    )));
    let mut unprefixed_type = condition("example.com/t");
    unprefixed_type.r#type = "bar".into();
    assert!(!conditions_map_is_valid(&map(
        vec![unprefixed_type.clone()],
        vec![]
    )));
    unprefixed_type.r#type = "not a key/x".into();
    assert!(!conditions_map_is_valid(&map(
        vec![unprefixed_type.clone()],
        vec![]
    )));
    unprefixed_type.r#type = String::new();
    assert!(
        conditions_map_is_valid(&map(vec![unprefixed_type], vec![])),
        "a type is optional"
    );
    // the length limits of a label key: a name of 63 and a prefix of 253 bytes, not one more
    let label = |n: usize| "a".repeat(n);
    let prefix_253 = format!("{}.{}.{}.{}", label(63), label(63), label(63), label(61));
    assert_eq!(prefix_253.len(), 253);
    let valid = |id: String| conditions_map_is_valid(&map(vec![condition(&id)], vec![]));
    assert!(valid(format!("example.com/{}", label(63))));
    assert!(!valid(format!("example.com/{}", label(64))));
    assert!(valid(format!("{prefix_253}/x")));
    assert!(!valid(format!("{prefix_253}b/x")));
    // a map with NoOpinion conditions only
    let no_opinion_only = ConditionsMap {
        deny_conditions: vec![],
        no_opinion_conditions: vec![condition("example.com/n")],
        allow_conditions: vec![],
    };
    assert!(!conditions_map_is_valid(&no_opinion_only));
    // 128 in total over the three lists, not per list
    let deny: Vec<Condition> = (0..100)
        .map(|n| condition(&format!("example.com/d{n}")))
        .collect();
    let allow: Vec<Condition> = (0..100)
        .map(|n| condition(&format!("example.com/a{n}")))
        .collect();
    assert!(!conditions_map_is_valid(&map(deny, allow)));
}

/// The webhook gives the limit of the API server (128 conditions) to the core: with 129 forbids that
/// stay open at authorization the decision is a Deny, with 128 it is conditional. The check of the
/// wire (`conditions_map_is_valid`) refuses a larger map too, so the answer alone cannot show which of
/// the two limits applied: the constants are compared as well.
#[test]
fn the_webhook_passes_the_condition_limit_to_the_core() {
    assert_eq!(config::CONDITION_LIMIT, 128);
    assert_eq!(
        config::CONDITION_LIMIT,
        kubernetes_cedar_authorizer::wire::MAXIMUM_CONDITIONS
    );
    let policies = |count: usize| {
        let mut text = String::from(
            r#"permit(principal is k8s::User, action == k8s::Action::"create", resource is core::configmaps) when { principal.username == "e2e-many" };"#,
        );
        for n in 0..count {
            text.push_str(&format!(
                r#"forbid(principal is k8s::User, action == k8s::Action::"create", resource is core::configmaps) when {{ principal.username == "e2e-many" && resource has request && resource.request has v1 && resource.request.v1 has metadata && resource.request.v1.metadata has name && resource.request.v1.metadata.name == "n{n}" }};"#
            ));
        }
        text
    };
    let decide = |count: usize| {
        let service = common::service_with(&policies(count), false);
        status_of(&service.authorize(&sar("e2e-many", "create", "", Some(&FIVE))))
    };
    let at_the_limit = decide(127); // 127 forbids and the permit: 128 conditions
    assert!(
        at_the_limit.get("conditionalDecision").is_some(),
        "{at_the_limit}"
    );
    let beyond = decide(128);
    assert!(beyond.get("conditionalDecision").is_none(), "{beyond}");
    assert_eq!(beyond["denied"], Value::Null, "{beyond}");
    assert_eq!(
        beyond["reason"], "no allow policy matched, or a forbid policy matched",
        "{beyond}"
    );
}

#[test]
fn a_map_the_api_server_would_refuse_is_folded_not_sent() {
    use kca_core::conditions_aware_decision::ConditionsAwareDecision;
    use kca_core::conditions_map::{Condition, ConditionsMap};
    use kubernetes_cedar_authorizer::service::aware_status;
    let condition = |id: &str, text: usize| Condition {
        id: id.into(),
        r#type: "kubernetes.cedarpolicy.com/residual-policy".into(),
        condition: "x".repeat(text),
        description: String::new(),
    };
    let map = |deny: Vec<Condition>, allow: Vec<Condition>| {
        ConditionsAwareDecision::ConditionsMap(ConditionsMap {
            deny_conditions: deny,
            no_opinion_conditions: vec![],
            allow_conditions: allow,
        })
    };
    // a valid map is sent, its forbids as NoOpinion conditions
    let sent = aware_status(map(
        vec![condition("example.com/d", 10)],
        vec![condition("example.com/a", 1)],
    ));
    assert_eq!(sent["conditionalDecision"]["type"], "ConditionsMap");
    let sent_map = &sent["conditionalDecision"]["conditionsMap"];
    assert!(sent_map["denyConditions"].is_null(), "{sent}");
    assert_eq!(sent_map["noOpinionConditions"][0]["id"], "example.com/d");
    assert_eq!(sent_map["allowConditions"][0]["id"], "example.com/a");
    // only forbids: no condition could allow, so the answer is NoOpinion at once
    let only_forbids = aware_status(map(vec![condition("example.com/d", 10)], vec![]));
    assert_eq!(
        only_forbids,
        json!({"allowed": false, "reason": "no allow policy matched, or a forbid policy matched"})
    );
    // an oversized Deny condition: the fold is Deny, answered NoOpinion with the reason, as every Deny of the
    // policies is
    let folded = aware_status(map(
        vec![condition("example.com/d", 10241)],
        vec![condition("example.com/a", 1)],
    ));
    assert_eq!(
        folded,
        json!({"allowed": false, "reason": "no allow policy matched, or a forbid policy matched"})
    );
    // an oversized Allow condition and no Deny condition: the fold is NoOpinion
    let folded = aware_status(map(vec![], vec![condition("example.com/a", 10241)]));
    assert_eq!(folded, json!({"allowed": false}));
}

#[test]
fn an_answer_outside_the_possible_decisions_becomes_the_failure_decision() {
    use kca_core::conditions_aware_decision::ConditionsAwareDecision;
    use kca_core::conditions_map::{Condition, ConditionsMap};
    use kca_core::decision::Decision;
    use kubernetes_cedar_authorizer::service::possible_answer;
    let condition = Condition {
        id: "example.com/c".into(),
        r#type: String::new(),
        condition: String::new(),
        description: String::new(),
    };
    let allow_only = ConditionsAwareDecision::ConditionsMap(ConditionsMap {
        deny_conditions: vec![],
        no_opinion_conditions: vec![],
        allow_conditions: vec![condition.clone()],
    });
    let deny_only = ConditionsAwareDecision::ConditionsMap(ConditionsMap {
        deny_conditions: vec![condition],
        no_opinion_conditions: vec![],
        allow_conditions: vec![],
    });
    assert_eq!(
        possible_answer(&allow_only, Decision::Deny),
        Decision::NoOpinion
    );
    assert_eq!(
        possible_answer(&allow_only, Decision::Allow),
        Decision::Allow
    );
    assert_eq!(possible_answer(&deny_only, Decision::Allow), Decision::Deny);
    assert_eq!(
        possible_answer(&deny_only, Decision::NoOpinion),
        Decision::NoOpinion
    );
}

/// Through `authorize`: core does not encode a residual above 10240 bytes (`cedar_adapter::encode`);
/// a forbid that cannot be encoded is a Deny at authorization, so nothing oversized is ever sent.
#[test]
fn an_oversized_residual_is_denied_through_authorize() {
    // a forbid whose residual is above 10240 bytes: a long literal compared with the object
    let long = "x".repeat(11000);
    let policies = format!(
        r#"permit(principal is k8s::User, action == k8s::Action::"create", resource is core::configmaps) when {{ principal.username == "e2e-big" && resource has request }};
           forbid(principal is k8s::User, action == k8s::Action::"create", resource is core::configmaps) when {{ principal.username == "e2e-big" && resource has request && resource.request has v1 && resource.request.v1 has metadata && resource.request.v1.metadata has name && resource.request.v1.metadata.name == "{long}" }};"#
    );
    let service = common::service_with(&policies, false);
    let status = status_of(&service.authorize(&sar("e2e-big", "create", "", Some(&FIVE))));
    // the client handles conditions, but the forbid cannot be sent: the fold is Deny, answered NoOpinion with
    // the reason
    assert_eq!(
        status,
        json!({"allowed": false, "reason": "no allow policy matched, or a forbid policy matched"})
    );
}

#[test]
fn a_panic_in_the_evaluation_fails_closed_on_both_endpoints() {
    let service = common::service("panic-issue", false);
    let map = issued_map(&service);
    let panicking = common::service("panic", false).panicking_for_tests();
    for handled in [Some(&FIVE[..]), None] {
        let status = status_of(&panicking.authorize(&sar("e2e-a", "create", "", handled)));
        assert_eq!(
            (status["allowed"].clone(), status["denied"].clone()),
            (json!(false), json!(true)),
            "{status}"
        );
    }
    let object = json!({"apiVersion": "v1", "kind": "ConfigMap", "metadata": {"name": "x"}});
    // the map has a NoOpinion condition (the residual forbid) and an Allow condition: its failure decision
    // is NoOpinion
    let reply = response_of(&panicking.conditions_review(&acr(
        map.clone(),
        "e2e-a",
        "u",
        object.clone(),
        "v1",
    )));
    assert_eq!(reply["decision"]["type"], "NoOpinion");
    // a map with a Deny condition (sent by another issuer): the failure decision is Deny
    let mut with_deny = map.clone();
    with_deny["conditionsMap"]["denyConditions"] =
        with_deny["conditionsMap"]["noOpinionConditions"].clone();
    let reply = response_of(&panicking.conditions_review(&acr(
        with_deny,
        "e2e-a",
        "u",
        object.clone(),
        "v1",
    )));
    assert_eq!(reply["decision"]["type"], "Deny");
    // without a Deny or NoOpinion condition the failure decision is NoOpinion
    let mut allow_only = map;
    allow_only["conditionsMap"]
        .as_object_mut()
        .unwrap()
        .remove("noOpinionConditions");
    let reply =
        response_of(&panicking.conditions_review(&acr(allow_only, "e2e-a", "u", object, "v1")));
    assert_eq!(reply["decision"]["type"], "NoOpinion");
}

#[test]
fn a_policy_file_without_policies_stops_the_start() {
    let error = config::load_texts(common::SCHEMA, "// only a comment\n")
        .err()
        .expect("must not load");
    assert!(error.contains("no policy"), "{error}");
}

#[test]
fn a_policy_that_does_not_fit_the_schema_stops_the_start_and_is_named() {
    let error = config::load_texts(
        common::SCHEMA,
        r#"permit(principal is k8s::User, action == k8s::Action::"create", resource is core::configmaps);
           permit(principal is k8s::User, action == k8s::Action::"create", resource is core::configmaps) when { principal.nme == "x" };"#,
    )
    .err()
    .expect("must not load");
    assert!(
        error.contains("policy1") && !error.contains("policy0"),
        "{error}"
    );
    // a file that does not parse
    assert!(config::load_texts(common::SCHEMA, "permit(").is_err());
}

#[test]
fn policy_ids_are_the_id_annotation_or_the_position() {
    let text = "@id(\"first\")\npermit(principal, action, resource);\nforbid(principal, action, resource);\n@id( \"third\" ) permit(principal, action, resource);";
    let ids: Vec<String> = config::policies_of_text(text)
        .unwrap()
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    assert_eq!(ids, ["first", "policy1", "third"]);
    let twice = "@id(\"x\") permit(principal, action, resource);\n@id(\"x\") forbid(principal, action, resource);";
    assert!(config::policies_of_text(twice)
        .unwrap_err()
        .contains("used twice"));
}

#[test]
fn an_id_that_would_be_read_wrongly_stops_the_start() {
    for text in [
        r#"@id("") permit(principal, action, resource);"#,
        r#"@id("a\"b") permit(principal, action, resource);"#,
    ] {
        assert!(config::policies_of_text(text).is_err(), "{text}");
    }
}

/// A decision this version cannot read (an unknown type, or a ConditionsMap without its map) is answered
/// Deny: the API server accepts Deny only when it was possible, and fails closed otherwise.
#[test]
fn a_decision_that_cannot_be_read_is_answered_deny() {
    let service = common::service("unreadable", false);
    let object = json!({"apiVersion": "v1", "kind": "ConfigMap", "metadata": {"name": "x"}});
    for decision in [json!({"type": "Unknown"}), json!({"type": "ConditionsMap"})] {
        let reply = response_of(&service.conditions_review(&acr(
            decision.clone(),
            "e2e-a",
            "u",
            object.clone(),
            "v1",
        )));
        assert_eq!(reply["decision"]["type"], "Deny", "{decision}");
    }
}
