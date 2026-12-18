//! Integration tests: the answers of the real binary at the HTTP boundary, for every case of
//! `tests/testfiles` (see `kca_cases::case` for the format; the kind suite in `tests/e2e` runs the same files).
//!
//! For each case file the server starts with the policies `<name>.cedar` and the schema beside them or the
//! generated one. The SubjectAccessReview of each case (its `sar`, or the one derived from its `request`) is posted
//! as a client that handles conditional decisions (`spec.authorizationOptions`, as the API server sends it), and the
//! answer must be the case's `answer`: the kind, the reason, and for a conditional answer the exact `conditionsMap`
//! of `status.conditionalDecision`.
//!
//! Not covered: a request with the verb `*` that is conditional for one action and allowed for the others
//! (the fixture policies have no such case).

use std::path::{Path, PathBuf};

use crate::support::server;
use kca_cases::case::{case_files, load_files, Case, PolicySet};
use kca_cases::sar::{self, Answer};
use kca_symcc::cvc5;

const TESTFILES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/testfiles");

/// The number of cases that run in the files: `simple` 41, `conditional` 12, `demo` 15, `names` 26, `namespace` 2,
/// `rbac` 14, `selectors` 3, `subresource` 4, `versions` 17.
const RUNNING_CASES: usize = 134;

fn sets() -> Vec<PolicySet> {
    let paths = case_files(Path::new(TESTFILES)).unwrap();
    load_files(&paths).unwrap_or_else(|e| panic!("{e}"))
}

/// Posts the SubjectAccessReview of the case and decodes the answer.
fn ask(server: &server::Server, case: &Case) -> Result<Answer, String> {
    let review = sar::conditional_request(case.spec());
    let (code, body) = server.post("/authorize", &serde_json::to_string(&review).unwrap());
    if code != 200 {
        return Err(format!("HTTP {code}: {body}"));
    }
    let (_, answer) = Answer::decode_review(&body)?;
    answer.check_shape()?;
    Ok(answer)
}

/// Compares the answer with what the case expects. Returns the problems.
fn check(case: &Case, answer: &Answer) -> Vec<String> {
    let want = case.answer.as_ref().expect("validated");
    let mut problems = vec![];
    if answer.kind() != want.kind {
        problems.push(format!("expected {:?}, got {:?}", want.kind, answer.kind()));
    }
    if let Some(text) = &want.reason_contains {
        if !answer.reason().contains(text.as_str()) {
            problems.push(format!("reason {:?} lacks {text:?}", answer.reason()));
        }
    }
    let want_map = &want.cedar;
    let got_map = answer
        .conditional_decision
        .as_ref()
        .and_then(|decision| decision.conditions_map());
    if sar::normalized(got_map) != sar::normalized(want_map.as_ref()) {
        problems.push(format!(
            "conditionalDecision: expected the conditions map {want_map:?}, got {:?}",
            answer.conditional_decision
        ));
    }
    problems
}

/// Runs every case of every file and returns how many ran.
fn run() -> usize {
    let mut failures = vec![];
    let mut ran = 0;
    for set in sets() {
        let schema = set
            .schema_file
            .clone()
            .unwrap_or_else(|| PathBuf::from(server::SCHEMA));
        let server = server::Server::start_with(&schema, &set.policy_file, &[]);
        for case in set.runnable() {
            ran += 1;
            let problems = match ask(&server, case) {
                Ok(answer) => check(case, &answer),
                Err(e) => vec![e],
            };
            for p in problems {
                failures.push(format!("{}/{}: {p}", set.name, case.id));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "failed cases:\n{}",
        failures.join("\n")
    );
    ran
}

#[test]
fn every_case_gets_its_answer() {
    cvc5::require_cvc5();
    let ran = run();
    println!("cases run: {ran}");
    assert_eq!(ran, RUNNING_CASES);
}
