//! The authorization decisions of the real binary, at the HTTP boundary.
//!
//! `tests/data/authorize_cases.json` holds 32 cases, each a SubjectAccessReview spec and the expected answer
//! (`allow`, `conditional` or `no_opinion`), and 6 rows that check the form of a conditional answer for both
//! values of `AUTHORIZATION_RESPONSE_TYPE` (the default is `cedar`). The server loads the fixture schema and
//! policies in `src/cedar_authorizer/testfiles` and `tests/data/symcc`.
//!
//! A case has `holds_from` (the first stack PR where the expectation holds; before it the case is ignored)
//! and `vacuous_until` (until that PR a NoOpinion is not reached through the policies; the case runs and is
//! counted as vacuous). The summary printed by each test shows the counts. Needs cvc5 and the tools of
//! `support/server.rs`.

#[path = "support/cvc5.rs"]
mod cvc5;
#[path = "support/server.rs"]
mod server;

use serde_json::{json, Value};

/// The PR of the stack this tree is at.
const STACK_PR: u64 = 1;

fn data() -> Value {
    serde_json::from_str(include_str!("data/authorize_cases.json")).unwrap()
}

fn review(spec: &Value) -> String {
    json!({"apiVersion": "authorization.k8s.io/v1", "kind": "SubjectAccessReview", "spec": spec})
        .to_string()
}

/// Posts the case and returns the `status` of the answer.
fn status_of(server: &server::Server, case: &Value) -> Value {
    let (code, body) = server.post("/authorize", &review(&case["spec"]));
    assert_eq!(code, 200, "case {}: HTTP {code}: {body}", case["id"]);
    let answer: Value = serde_json::from_str(&body).unwrap();
    answer["status"].clone()
}

fn kind_of(status: &Value) -> &'static str {
    if status["conditionsChain"]
        .as_array()
        .is_some_and(|c| !c.is_empty())
    {
        "conditional"
    } else if status["allowed"] == true {
        "allow"
    } else if status["denied"] == true {
        "deny"
    } else {
        "no_opinion"
    }
}

#[derive(Default)]
struct Summary {
    live: usize,
    ignored: usize,
    vacuous: usize,
}

fn run_cases(server: &server::Server, data: &Value) -> Summary {
    let mut summary = Summary::default();
    let mut failures = vec![];
    for case in data["cases"].as_array().unwrap() {
        if case["holds_from"].as_u64().unwrap() > STACK_PR {
            summary.ignored += 1;
            continue;
        }
        if case["vacuous_until"].as_u64().is_some_and(|p| p > STACK_PR) {
            summary.vacuous += 1;
        } else {
            summary.live += 1;
        }
        let got = kind_of(&status_of(server, case));
        if got != case["expected"] {
            failures.push(format!(
                "{}: expected {}, got {got}",
                case["id"], case["expected"]
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "failed cases:\n{}",
        failures.join("\n")
    );
    summary
}

fn run_rows(server: &server::Server, data: &Value, response_type: &str) -> usize {
    let mut n = 0;
    for row in data["response_type_rows"].as_array().unwrap() {
        if row["response_type"] != response_type {
            continue;
        }
        n += 1;
        let case = data["cases"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["id"] == row["case"])
            .unwrap();
        let status = status_of(server, case);
        assert_eq!(kind_of(&status), row["expected"], "row {}", row["id"]);
        if row["expected"] == "conditional" {
            let chain = status["conditionsChain"].as_array().unwrap();
            assert_eq!(chain.len(), 1, "row {}: one condition set", row["id"]);
            assert_eq!(chain[0]["allowed"], false, "row {}", row["id"]);
            assert!(
                chain[0]["denied"].is_null() || chain[0]["denied"] == false,
                "row {}",
                row["id"]
            );
            let conditions = chain[0]["conditions"].as_array().unwrap();
            assert_eq!(conditions.len(), 1, "row {}: one condition", row["id"]);
            assert_eq!(conditions[0]["effect"], "Allow", "row {}", row["id"]);
            assert_eq!(
                conditions[0]["type"], row["condition_type"],
                "row {}",
                row["id"]
            );
            let text = conditions[0]["condition"].as_str().unwrap();
            let needle = row["condition_contains"].as_str().unwrap();
            assert!(
                text.contains(needle),
                "row {}: {text:?} does not contain {needle:?}",
                row["id"]
            );
        } else {
            assert!(
                status["conditionsChain"].is_null(),
                "row {}: no conditions expected",
                row["id"]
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
    let summary = run_cases(&server, &data);
    let rows = run_rows(&server, &data, "cedar");
    println!(
        "cases: live {}, ignored {}, vacuous {}; response-type rows (cedar): {rows}",
        summary.live, summary.ignored, summary.vacuous
    );
    assert_eq!(summary.live + summary.ignored + summary.vacuous, 32);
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
