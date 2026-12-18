//! The limits of the selection of a read, at the HTTP boundary: the first 8 label requirements and the first 16 field
//! requirements are read, a requirement with more than 16 values is left out whole, and a selector far beyond the
//! limits is answered in time. Leaving a requirement out broadens the selection, so it can only take an Allow away.

use std::path::Path;
use std::time::{Duration, Instant};

use kca_symcc::{cvc5, MAX_FIELD_REQUIREMENTS, MAX_LABEL_REQUIREMENTS, MAX_REQUIREMENT_VALUES};
use serde_json::{json, Value};

use crate::support::server;

/// Every list of configmaps by e2e-limits, but not of one with the label restricted=yes or named x.
const POLICIES: &str = r#"
permit (principal is k8s::User, action == k8s::Action::"list", resource is core::configmaps)
when { principal.username == "e2e-limits" };
forbid (principal is k8s::User, action == k8s::Action::"list", resource is core::configmaps)
when { principal.username == "e2e-limits" && resource has stored && resource.stored.metadata.labels.hasTag("restricted") &&
       resource.stored.metadata.labels.getTag("restricted") == "yes" };
forbid (principal is k8s::User, action == k8s::Action::"list", resource is core::configmaps)
when { principal.username == "e2e-limits" && resource.name == "x" };
"#;

fn start() -> server::Server {
    cvc5::require_cvc5();
    let policies = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("selector-limits-{}.cedar", std::process::id()));
    std::fs::write(&policies, POLICIES).unwrap();
    server::Server::start_with(Path::new(server::SCHEMA), &policies, &[])
}

fn requirement(key: &str, operator: &str, values: &[String]) -> Value {
    json!({"key": key, "operator": operator, "values": values})
}

/// Whether a list of configmaps in `ns` with the label and field requirements is allowed.
fn allowed(server: &server::Server, labels: Vec<Value>, fields: Vec<Value>) -> bool {
    let review = json!({
        "apiVersion": "authorization.k8s.io/v1", "kind": "SubjectAccessReview",
        "spec": {"user": "e2e-limits", "resourceAttributes": {
            "verb": "list", "version": "v1", "resource": "configmaps", "namespace": "ns",
            "labelSelector": {"requirements": labels},
            "fieldSelector": {"requirements": fields},
        }},
    });
    let (code, body) = server.post("/authorize", &review.to_string());
    assert_eq!(code, 200, "{body}");
    let answer: Value = serde_json::from_str(&body).unwrap();
    answer["status"]["allowed"] == json!(true)
}

fn values(values: &[&str]) -> Vec<String> {
    values.iter().map(|v| v.to_string()).collect()
}

fn not_restricted() -> Value {
    requirement("restricted", "NotIn", &values(&["yes"]))
}

fn filler() -> Value {
    requirement("tier", "Exists", &[])
}

#[test]
fn the_requirements_after_the_eighth_label_requirement_are_not_read() {
    let server = start();
    let not_x = || vec![requirement("metadata.name", "NotIn", &values(&["x"]))];
    let mut first = vec![not_restricted()];
    first.extend((1..MAX_LABEL_REQUIREMENTS).map(|_| filler()));
    assert!(allowed(&server, first, not_x()));
    let mut last: Vec<Value> = (0..MAX_LABEL_REQUIREMENTS).map(|_| filler()).collect();
    last.push(not_restricted());
    assert!(!allowed(&server, last, not_x()));
}

#[test]
fn the_requirements_after_the_sixteenth_field_requirement_are_not_read() {
    let server = start();
    let not_x = || requirement("metadata.name", "NotIn", &values(&["x"]));
    let other = || requirement("metadata.name", "NotIn", &values(&["y"]));
    let mut first = vec![not_x()];
    first.extend((1..MAX_FIELD_REQUIREMENTS).map(|_| other()));
    assert!(allowed(&server, vec![not_restricted()], first));
    let mut last: Vec<Value> = (0..MAX_FIELD_REQUIREMENTS).map(|_| other()).collect();
    last.push(not_x());
    assert!(!allowed(&server, vec![not_restricted()], last));
}

#[test]
fn a_requirement_with_more_than_sixteen_values_is_left_out_whole() {
    let server = start();
    let not_yes = |count: usize| {
        let mut listed = vec!["yes".to_string()];
        listed.extend((1..count).map(|n| format!("v{n}")));
        requirement("restricted", "NotIn", &listed)
    };
    let not_x = || vec![requirement("metadata.name", "NotIn", &values(&["x"]))];
    assert!(allowed(
        &server,
        vec![not_yes(MAX_REQUIREMENT_VALUES)],
        not_x()
    ));
    assert!(!allowed(
        &server,
        vec![not_yes(MAX_REQUIREMENT_VALUES + 1)],
        not_x()
    ));
}

#[test]
fn a_selector_far_beyond_the_limits_is_answered_in_time() {
    let server = start();
    let labels: Vec<Value> = (0..1000)
        .map(|n| requirement(&format!("key{n}"), "In", &values(&["a", "b"])))
        .collect();
    let fields: Vec<Value> = (0..1000)
        .map(|n| requirement("metadata.name", "NotIn", &[format!("name{n}")]))
        .collect();
    let start = Instant::now();
    assert!(!allowed(&server, labels, fields));
    assert!(
        start.elapsed() < Duration::from_secs(10),
        "{:?}",
        start.elapsed()
    );
}

/// The selection the solver works hardest on within the limits: 8 label requirements and 16 field requirements of 16
/// values each, which exclude both forbids, so that both questions are asked and proved. On the generated schema it is
/// answered in about 0.35 s in a debug build; four in a row leave the solver slots free for the next read. The
/// selector of 15 label `NotIn` and 16 field `NotIn` requirements, which took a whole query before the label limit, is
/// answered in time too.
#[test]
fn the_hardest_selector_within_the_limits_is_answered_well_inside_a_query() {
    let server = start();
    let sixteen = |first: &str, prefix: &str| -> Vec<String> {
        (0..MAX_REQUIREMENT_VALUES)
            .map(|n| match n {
                0 => first.to_string(),
                _ => format!("{prefix}{n}"),
            })
            .collect()
    };
    let mut labels = vec![requirement("restricted", "NotIn", &sixteen("yes", "v"))];
    labels.extend((1..MAX_LABEL_REQUIREMENTS).map(|n| {
        let op = if n % 2 == 0 { "In" } else { "NotIn" };
        requirement(&format!("key{n}"), op, &sixteen("v0", "v"))
    }));
    let fields: Vec<Value> = (0..MAX_FIELD_REQUIREMENTS)
        .map(|n| {
            let key = if n % 2 == 0 {
                "metadata.name"
            } else {
                "metadata.namespace"
            };
            requirement(key, "NotIn", &sixteen("x", &format!("name{n}-")))
        })
        .collect();
    let mut reviewed = vec![(labels, fields.clone(), true)];
    let mut many_not_in = vec![requirement("tier", "In", &values(&["a"]))];
    many_not_in.extend((0..15).map(|n| requirement(&format!("k{n}"), "NotIn", &values(&["v"]))));
    let names: Vec<Value> = (0..16)
        .map(|n| requirement("metadata.name", "NotIn", &[format!("n{n}")]))
        .collect();
    reviewed.push((many_not_in, names, false));
    for (labels, fields, allow) in reviewed {
        for _ in 0..4 {
            let start = Instant::now();
            assert_eq!(allowed(&server, labels.clone(), fields.clone()), allow);
            assert!(
                start.elapsed() < Duration::from_secs(2),
                "{:?}",
                start.elapsed()
            );
        }
    }
    let start = Instant::now();
    assert!(allowed(&server, vec![not_restricted()], fields));
    assert!(
        start.elapsed() < Duration::from_secs(2),
        "{:?}",
        start.elapsed()
    );
}
