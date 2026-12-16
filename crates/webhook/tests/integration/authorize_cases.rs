//! Integration tests: the authorization decisions of the real binary, at the HTTP boundary.
//!
//! `data/authorize_cases.yaml` holds 34 cases, each a SubjectAccessReview spec and the expected answer
//! (`allow`, `conditional`, `deny` or `no_opinion`), and 2 rows that check the form of a conditional answer and of
//! an allow. The reviews are sent as a v1.38 API server sends them: they say that the client handles all
//! five decision types. The server loads `data/table.cedarschema` and `data/table.cedar`: the schema and
//! policies of the earlier authorizer's table, except that the namespace-label permit reads the label of the
//! pod in the request, since the namespace object is not shown to policies. Every answer is decoded into the
//! hand-derived `SubjectAccessReview` of `support/sar.rs`. Needs cvc5 (the server answers reads with it) and the tools of `support/server.rs`.
//!
//! Each case has a status. `live`: the answer comes from the policies. `ignored`: an allow or a conditional
//! answer that this version does not give, with the reason; it is not sent. `vacuous`: the expected
//! `no_opinion` is given for the reason named, not because of the policies; the case runs and is counted
//! apart. The test prints the three counts. A live case with `reason_contains` also checks the reason.

use crate::support::sar::SubjectAccessReview;
use crate::support::cvc5;
use crate::support::server;
use serde_json::{json, Value};

fn data() -> Value {
    serde_yaml::from_str(include_str!("data/authorize_cases.yaml")).unwrap()
}

const ALL_DECISION_TYPES: [&str; 5] = ["Allow", "Deny", "NoOpinion", "ConditionsMap", "Union"];

fn review(spec: &Value) -> String {
    let mut spec = spec.clone();
    spec["authorizationOptions"] = json!({"handledDecisionTypes": ALL_DECISION_TYPES});
    json!({"apiVersion": "authorization.k8s.io/v1", "kind": "SubjectAccessReview", "spec": spec})
        .to_string()
}

/// Posts the case and returns the `status` of the answer, after checking that the answer decodes into the
/// wire type of `support/sar.rs`.
fn status_of(server: &server::Server, case: &Value) -> Value {
    let (code, body) = server.post("/authorize", &review(&case["spec"]));
    assert_eq!(code, 200, "case {}: HTTP {code}: {body}", case["id"]);
    serde_json::from_str::<SubjectAccessReview>(&body)
        .unwrap_or_else(|e| panic!("case {}: {e}: {body}", case["id"]));
    let answer: Value = serde_json::from_str(&body).unwrap();
    answer["status"].clone()
}

fn kind_of(status: &Value) -> &'static str {
    if !status["conditionalDecision"].is_null() {
        "conditional"
    } else if status["allowed"] == true {
        assert_ne!(status["denied"], true, "allowed and denied at once");
        "allow"
    } else if status["denied"] == true {
        "deny"
    } else {
        "no_opinion"
    }
}

#[derive(Default, Debug, PartialEq)]
struct Counts {
    live: usize,
    ignored: usize,
    vacuous: usize,
}

fn run_cases(server: &server::Server, data: &Value) -> Counts {
    let mut counts = Counts::default();
    let mut failures = vec![];
    for case in data["cases"].as_array().unwrap() {
        let live = match case["status"].as_str().unwrap() {
            "live" => {
                counts.live += 1;
                true
            }
            "vacuous" => {
                counts.vacuous += 1;
                false
            }
            "ignored" => {
                assert!(
                    case["reason"].is_string(),
                    "{}: an ignored case needs a reason",
                    case["id"]
                );
                counts.ignored += 1;
                continue;
            }
            other => panic!("{}: unknown status {other}", case["id"]),
        };
        let status = status_of(server, case);
        let got = kind_of(&status);
        if got != case["expected"] {
            failures.push(format!(
                "{}: expected {}, got {got}",
                case["id"], case["expected"]
            ));
        }
        if let (true, Some(text)) = (live, case["reason_contains"].as_str()) {
            let reason = status["reason"].as_str().unwrap_or_default();
            if !reason.contains(text) {
                failures.push(format!("{}: reason {reason:?} lacks {text:?}", case["id"]));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "failed cases:\n{}",
        failures.join("\n")
    );
    counts
}

fn run_rows(server: &server::Server, data: &Value) -> usize {
    let mut n = 0;
    for row in data["detail_rows"].as_array().unwrap() {
        n += 1;
        let case = data["cases"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["id"] == row["case"])
            .unwrap();
        assert_eq!(
            case["status"], "live",
            "row {}: its case must be live",
            row["id"]
        );
        let status = status_of(server, case);
        assert_eq!(kind_of(&status), row["expected"], "row {}", row["id"]);
        if row["expected"] == "conditional" {
            // a conditional answer neither allows nor denies at the top level, and carries no reason
            assert_eq!(status["allowed"], false, "row {}", row["id"]);
            assert!(
                status["denied"].is_null(),
                "row {}: denied must be unset",
                row["id"]
            );
            assert!(
                status["reason"].is_null(),
                "row {}: reason must be unset",
                row["id"]
            );
            let decision = &status["conditionalDecision"];
            assert_eq!(decision["type"], "ConditionsMap", "row {}", row["id"]);
            let map = &decision["conditionsMap"];
            assert!(
                map["denyConditions"].is_null(),
                "row {}: no deny conditions",
                row["id"]
            );
            let conditions = map["allowConditions"].as_array().unwrap();
            assert_eq!(conditions.len(), 1, "row {}: one condition", row["id"]);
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
                status["conditionalDecision"].is_null(),
                "row {}: no conditions expected",
                row["id"]
            );
        }
    }
    n
}

#[test]
fn the_case_table() {
    cvc5::require_cvc5();
    cvc5::require_cvc5();
    let data = data();
    let server = server::Server::start(&[]);
    let counts = run_cases(&server, &data);
    let rows = run_rows(&server, &data);
    println!(
        "cases: live {}, ignored {}, vacuous {}; detail rows: {rows}",
        counts.live, counts.ignored, counts.vacuous
    );
    assert_eq!(
        counts,
        Counts {
            live: 19,
            ignored: 7,
            vacuous: 9,
        }
    );
    assert_eq!(rows, 2);
}
