//! Integration tests: the authorization decisions of the real binary, at the HTTP boundary.
//!
//! `tests/data/authorize_cases.yaml` holds 34 cases, each a SubjectAccessReview spec and the expected answer
//! (`allow`, `conditional` or `no_opinion`), and 6 rows that check the form of a conditional answer for both
//! values of `AUTHORIZATION_RESPONSE_TYPE` (the default is `cedar`). The server loads the fixture schema and
//! policies in `src/cedar_authorizer/testfiles`. The requests and the answers are the
//! hand-derived `SubjectAccessReview` of `support/sar.rs`. Needs cvc5 and the tools of `support/server.rs`.
//!
//! Not covered: a request with the verb `*` that is conditional for one action and allowed for the others
//! (the fixture policies have no such case).

use crate::support::sar::{ConditionEffect, SubjectAccessReview, SubjectAccessReviewStatus};
use crate::support::server;
use k8s_openapi::api::authorization::v1::SubjectAccessReviewSpec;
use kubernetes_cedar_authorizer::cvc5;
use serde::Deserialize;

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Kind {
    Allow,
    Deny,
    Conditional,
    NoOpinion,
}

#[derive(Deserialize)]
struct Case {
    id: String,
    spec: SubjectAccessReviewSpec,
    expected: Kind,
    /// A text the `reason` of the answer must contain.
    reason_contains: Option<String>,
}

#[derive(Deserialize)]
struct Row {
    id: String,
    case: String,
    response_type: String,
    expected: Kind,
    condition_type: Option<String>,
    condition_contains: Option<String>,
}

#[derive(Deserialize)]
struct Data {
    cases: Vec<Case>,
    response_type_rows: Vec<Row>,
}

fn data() -> Data {
    serde_yaml::from_str(include_str!("data/authorize_cases.yaml")).unwrap()
}

/// Posts the spec and returns the `status` of the answer.
fn status_of(
    server: &server::Server,
    id: &str,
    spec: &SubjectAccessReviewSpec,
) -> SubjectAccessReviewStatus {
    let review = SubjectAccessReview::request(spec.clone());
    let (code, body) = server.post("/authorize", &serde_json::to_string(&review).unwrap());
    assert_eq!(code, 200, "case {id}: HTTP {code}: {body}");
    let answer: SubjectAccessReview =
        serde_json::from_str(&body).unwrap_or_else(|e| panic!("case {id}: {e}: {body}"));
    answer
        .status
        .unwrap_or_else(|| panic!("case {id}: no status in {body}"))
}

fn kind_of(status: &SubjectAccessReviewStatus) -> Kind {
    if status
        .conditions_chain
        .as_ref()
        .is_some_and(|c| !c.is_empty())
    {
        Kind::Conditional
    } else if status.allowed {
        // No fixture produces Deny on the old core, so an answer that is both allowed and denied is a bug.
        assert_ne!(status.denied, Some(true), "allowed and denied at once");
        Kind::Allow
    } else if status.denied == Some(true) {
        Kind::Deny
    } else {
        Kind::NoOpinion
    }
}

/// Runs every case and returns how many ran.
fn run_cases(server: &server::Server, data: &Data) -> usize {
    let mut failures = vec![];
    for case in &data.cases {
        let status = status_of(server, &case.id, &case.spec);
        let got = kind_of(&status);
        if let Some(text) = &case.reason_contains {
            let reason = status.reason.as_deref().unwrap_or_default();
            if !reason.contains(text.as_str()) {
                failures.push(format!("{}: reason {reason:?} lacks {text:?}", case.id));
            }
        }
        if got != case.expected {
            failures.push(format!(
                "{}: expected {:?}, got {got:?}",
                case.id, case.expected
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "failed cases:\n{}",
        failures.join("\n")
    );
    data.cases.len()
}

fn run_rows(server: &server::Server, data: &Data, response_type: &str) -> usize {
    let mut n = 0;
    for row in data
        .response_type_rows
        .iter()
        .filter(|r| r.response_type == response_type)
    {
        n += 1;
        let id = &row.id;
        let case = data.cases.iter().find(|c| c.id == row.case).unwrap();
        let status = status_of(server, id, &case.spec);
        assert_eq!(kind_of(&status), row.expected, "row {id}");
        if row.expected == Kind::Conditional {
            // a conditional answer neither allows nor denies at the top level
            assert!(!status.allowed, "row {id}");
            assert!(
                status.denied != Some(true),
                "row {id}: denied must be unset"
            );
            let chain = status.conditions_chain.unwrap();
            assert_eq!(chain.len(), 1, "row {id}: one condition set");
            assert!(!chain[0].allowed && !chain[0].denied, "row {id}");
            let conditions = chain[0].conditions.as_ref().unwrap();
            assert_eq!(conditions.len(), 1, "row {id}: one condition");
            assert_eq!(conditions[0].effect, ConditionEffect::Allow, "row {id}");
            assert_eq!(
                Some(&conditions[0].r#type),
                row.condition_type.as_ref(),
                "row {id}"
            );
            let text = &conditions[0].condition;
            let needle = row.condition_contains.as_ref().unwrap();
            assert!(
                text.contains(needle),
                "row {id}: {text:?} does not contain {needle:?}"
            );
        } else {
            assert!(
                status.conditions_chain.is_none(),
                "row {id}: no conditions expected"
            );
        }
    }
    n
}

#[test]
fn cases_with_the_default_response_type() {
    cvc5::require_cvc5();
    let data = data();
    let server = server::Server::start(&[]);
    let cases = run_cases(&server, &data);
    let rows = run_rows(&server, &data, "cedar");
    println!("cases run: {cases}; response-type rows (cedar): {rows}");
    assert_eq!(cases, 34);
    assert_eq!(rows, 3);
}

#[test]
fn cases_with_the_cel_response_type() {
    cvc5::require_cvc5();
    let data = data();
    let server = server::Server::start(&[("AUTHORIZATION_RESPONSE_TYPE", "cel")]);
    let rows = run_rows(&server, &data, "cel");
    println!("response-type rows (cel): {rows}");
    assert_eq!(rows, 3);
}
