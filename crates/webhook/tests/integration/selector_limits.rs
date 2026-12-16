//! A read with a very large selector is answered, by the real binary, without aborting it and without
//! holding a solver slot, and it is never allowed on the strength of a requirement that was left out.
//!
//! The policies are those of `data/table.cedar`: `contour` may list the secrets that allow all
//! ingresses or its own (`allowed-ingress` is `*` or `contour`) and that carry a `clearancelevel` label.
//! `selection_policy` reads at most `MAX_SELECTOR_REQUIREMENTS` requirements of a selector and leaves out
//! a requirement with more than `MAX_REQUIREMENT_VALUES` values, which can only broaden the read.
//! Needs cvc5 and the tools of `support/server.rs`.

use crate::support::{cvc5, server};

use kca_core::kubernetes::{MAX_REQUIREMENT_VALUES, MAX_SELECTOR_REQUIREMENTS};
use serde_json::{json, Value};

fn requirement(key: &str, operator: &str, values: &[&str]) -> Value {
    json!({"key": key, "operator": operator, "values": values})
}

/// The requirements of the contour read that the policy needs, in the order of the table case that is allowed.
fn needed() -> Vec<Value> {
    vec![
        requirement("allowed-ingress", "In", &["contour", "*"]),
        requirement("clearancelevel", "NotIn", &["supersecret", "confidential"]),
        requirement("clearancelevel", "Exists", &[]),
    ]
}

fn review(label_requirements: Vec<Value>) -> String {
    review_with_fields(
        label_requirements,
        vec![requirement("metadata.namespace", "NotIn", &["supersecret"])],
    )
}

fn review_with_fields(label_requirements: Vec<Value>, field_requirements: Vec<Value>) -> String {
    json!({
        "apiVersion": "authorization.k8s.io/v1",
        "kind": "SubjectAccessReview",
        "spec": {
            "user": "system:serviceaccount:foo:contour",
            "uid": "u-1",
            "authorizationOptions": {"handledDecisionTypes": ["Allow", "Deny", "NoOpinion", "ConditionsMap", "Union"]},
            "resourceAttributes": {
                "verb": "list", "group": "", "version": "v1", "resource": "secrets", "namespace": "",
                "labelSelector": {"requirements": label_requirements},
                "fieldSelector": {"requirements": field_requirements},
            },
        },
    })
    .to_string()
}

/// The kind of the answer, measured over one request; fails if the server does not answer.
fn answer(server: &server::Server, body: &str) -> &'static str {
    // curl takes the body as one argument: the kernel refuses an argument of 128 KiB or more
    assert!(
        body.len() < 128 * 1024,
        "the request is {} bytes",
        body.len()
    );
    let (code, text) = server.post("/authorize", body);
    assert_eq!(code, 200, "{text}");
    let status = serde_json::from_str::<Value>(&text).unwrap()["status"].clone();
    if status["allowed"] == true {
        "allow"
    } else if status["reason"] == "no allow policy matched, or a forbid policy matched" {
        // a forbid may apply: a Deny of the policies, answered NoOpinion with this reason (`denied` unset)
        assert!(status["denied"].is_null(), "{status}");
        "deny"
    } else if status["denied"] == true {
        "deny"
    } else {
        "no_opinion"
    }
}

fn junk(count: usize) -> Vec<Value> {
    (0..count)
        .map(|_| requirement("clearancelevel", "NotIn", &["x"]))
        .collect()
}

#[test]
fn a_selector_with_thousands_of_requirements_is_answered_and_is_not_allowed() {
    cvc5::require_cvc5();
    let server = server::Server::start(&[]);
    // the table case itself: allowed
    assert_eq!(answer(&server, &review(needed())), "allow");

    // 2000 requirements that say nothing new come first, the ones the policy needs come last: they are past the
    // limit and left out, the read is judged as a broader one, and a broader read is not allowed
    let mut requirements = junk(2000);
    requirements.extend(needed());
    let started = std::time::Instant::now();
    assert_eq!(answer(&server, &review(requirements)), "no_opinion");
    assert!(
        started.elapsed() < std::time::Duration::from_secs(10),
        "{:?}",
        started.elapsed()
    );

    // the same with 2000 field requirements in front of the one that keeps the supersecret namespace out: it is
    // past the limit, the supersecret forbid may apply to the broader read, and the read is Deny
    let mut fields: Vec<Value> = (0..2000)
        .map(|_| requirement("metadata.name", "NotIn", &["x"]))
        .collect();
    fields.push(requirement("metadata.namespace", "NotIn", &["supersecret"]));
    assert_eq!(
        answer(&server, &review_with_fields(needed(), fields)),
        "deny"
    );

    // the server is alive, and no solver slot is held: more reads than there are slots in a row are all answered
    for _ in 0..8 {
        let mut requirements = junk(2000);
        requirements.extend(needed());
        assert_eq!(answer(&server, &review(requirements)), "no_opinion");
    }
    assert_eq!(answer(&server, &review(needed())), "allow");
}

#[test]
fn requirements_past_the_limit_only_broaden_the_read() {
    cvc5::require_cvc5();
    let server = server::Server::start(&[]);
    // the needed requirements within the limit, and then many more: the answer is that of the first ones
    let mut requirements = needed();
    requirements.extend(junk(2000));
    assert_eq!(answer(&server, &review(requirements)), "allow");
    // exactly at the limit, with the needed requirements last of the ones read: they are read
    let mut requirements = junk(MAX_SELECTOR_REQUIREMENTS - needed().len());
    requirements.extend(needed());
    assert_eq!(requirements.len(), MAX_SELECTOR_REQUIREMENTS);
    assert_eq!(answer(&server, &review(requirements)), "allow");
    // one more in front pushes the last needed one past the limit: the broader read is not allowed
    let mut requirements = junk(MAX_SELECTOR_REQUIREMENTS - needed().len() + 1);
    requirements.extend(needed());
    assert_eq!(answer(&server, &review(requirements)), "no_opinion");
}

#[test]
fn a_requirement_with_too_many_values_is_left_out_whole() {
    cvc5::require_cvc5();
    let server = server::Server::start(&[]);
    // `In` with the values cut to the limit would be `In [contour]`, which is allowed; the whole requirement
    // goes instead, and the read is then the one without `allowed-ingress`, which the policy does not allow
    let mut many = vec!["contour"; MAX_REQUIREMENT_VALUES];
    many.push("other");
    let mut requirements = needed();
    requirements[0] = requirement("allowed-ingress", "In", &many);
    assert_eq!(answer(&server, &review(requirements)), "no_opinion");
    // values that are all allowed: read whole the requirement would allow, left out it does not
    let mut allowed = vec!["contour"; MAX_REQUIREMENT_VALUES];
    allowed.push("*");
    let mut requirements = needed();
    requirements[0] = requirement("allowed-ingress", "In", &allowed);
    assert_eq!(answer(&server, &review(requirements.clone())), "no_opinion");
    requirements[0] = requirement("allowed-ingress", "In", &allowed[1..]);
    assert_eq!(answer(&server, &review(requirements)), "allow");
    // the same for a field requirement: without the namespace requirement the supersecret forbid may apply
    let mut namespaces = vec!["supersecret"; MAX_REQUIREMENT_VALUES + 1];
    let fields = vec![requirement("metadata.namespace", "NotIn", &namespaces)];
    assert_eq!(
        answer(&server, &review_with_fields(needed(), fields)),
        "deny"
    );
    namespaces.pop();
    let fields = vec![requirement("metadata.namespace", "NotIn", &namespaces)];
    assert_eq!(
        answer(&server, &review_with_fields(needed(), fields)),
        "allow"
    );
}

#[test]
fn a_selector_at_every_limit_is_answered_in_a_debug_build() {
    cvc5::require_cvc5();
    let server = server::Server::start(&[]);
    // the most that is read: all the label requirements, the last ones needed, each of the junk ones with the
    // most values, and as many field requirements with the most values; the answer must not be a crash
    let values: Vec<String> = (0..MAX_REQUIREMENT_VALUES)
        .map(|i| format!("x{i}"))
        .collect();
    let values: Vec<&str> = values.iter().map(String::as_str).collect();
    let mut labels: Vec<Value> = (0..MAX_SELECTOR_REQUIREMENTS - needed().len())
        .map(|_| requirement("clearancelevel", "NotIn", &values))
        .collect();
    labels.extend(needed());
    let mut namespaces = values.clone();
    namespaces.push("supersecret");
    namespaces.pop();
    namespaces[0] = "supersecret";
    let fields: Vec<Value> = (0..MAX_SELECTOR_REQUIREMENTS)
        .map(|_| requirement("metadata.namespace", "NotIn", &namespaces))
        .collect();
    assert_eq!(
        answer(&server, &review_with_fields(labels, fields)),
        "allow"
    );
}
