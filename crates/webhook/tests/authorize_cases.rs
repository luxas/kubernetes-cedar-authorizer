//! The authorization decisions of the real binary, at the HTTP boundary.
//!
//! `tests/data/authorize_cases.json` holds 33 cases, each a SubjectAccessReview spec and the expected answer
//! (`allow`, `conditional` or `no_opinion`), and 6 rows that check the form of a conditional answer for both
//! values of `AUTHORIZATION_RESPONSE_TYPE` (the default is `cedar`). The server loads the fixture schema and
//! policies in `src/cedar_authorizer/testfiles` and `tests/data/symcc`. Needs cvc5 and the tools of
//! `support/server.rs`.
//!
//! Not covered: a request with the verb `*` that is conditional for one action and allowed for the others
//! (the fixture policies have no such case).

#[path = "support/cvc5.rs"]
mod cvc5;
#[path = "support/server.rs"]
mod server;

use serde_json::{json, Value};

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

/// Runs every case and returns how many ran.
fn run_cases(server: &server::Server, data: &Value) -> usize {
    let mut n = 0;
    let mut failures = vec![];
    for case in data["cases"].as_array().unwrap() {
        n += 1;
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
    n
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
            // a conditional answer neither allows nor denies at the top level
            assert_eq!(status["allowed"], false, "row {}", row["id"]);
            assert!(
                status["denied"].is_null() || status["denied"] == false,
                "row {}: denied must be unset",
                row["id"]
            );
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
    let cases = run_cases(&server, &data);
    let rows = run_rows(&server, &data, "cedar");
    println!("cases run: {cases}; response-type rows (cedar): {rows}");
    assert_eq!(cases, 33);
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
