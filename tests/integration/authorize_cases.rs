//! Integration tests: the answers of the real binary at the HTTP boundary, for every case of
//! `tests/testfiles` (see `testcases::case` for the format; the kind suite in `tests/e2e` runs the same files).
//!
//! For each case file the server starts with the policies `<name>.cedar` and the schema the file names, once for
//! each value of `AUTHORIZATION_RESPONSE_TYPE` (`cedar` is the default). The SubjectAccessReview of each case (built
//! from its `request`) is posted, and the decision must be the case's decision for that response type: the kind,
//! the reason where the case states it, and for a conditional decision the exact `conditionsChain`.
//!
//! Not covered: a request with the verb `*` that is conditional for one action and allowed for the others
//! (the fixture policies have no such case).

use std::path::Path;

use crate::support::server;
use cedar_policy::{PolicySet as CedarPolicySet, Schema, ValidationMode, Validator};
use kubernetes_cedar_authorizer::cvc5;
use testcases::case::{case_files, load_files, PolicySet, Request};
use testcases::sar::{self, Decision};

const TESTFILES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/testfiles");

/// The number of cases that run in the files: `simple` 34, `conditional` 10, `demo` 15, `rbac` 12,
/// `subresource` 1 (a pending case runs in no suite). A dropped case fails the tests.
const RUNNING_CASES: usize = 72;

/// The value of `AUTHORIZATION_RESPONSE_TYPE`.
#[derive(Clone, Copy)]
enum ResponseType {
    Cedar,
    Cel,
}

impl ResponseType {
    fn env(self) -> &'static str {
        match self {
            ResponseType::Cedar => "cedar",
            ResponseType::Cel => "cel",
        }
    }
}

fn sets() -> Vec<PolicySet> {
    let paths = case_files(Path::new(TESTFILES)).unwrap();
    load_files(&paths).unwrap_or_else(|e| panic!("{e}"))
}

/// Posts the SubjectAccessReview of the request and parses the decision.
fn ask(server: &server::Server, request: &Request) -> Result<Decision, String> {
    let review = sar::request(request.spec());
    let (code, body) = server.post("/authorize", &serde_json::to_string(&review).unwrap());
    if code != 200 {
        return Err(format!("HTTP {code}: {body}"));
    }
    Ok(Decision::decode_review(&body)?.1)
}

/// Runs every case of every file and returns how many ran.
fn run(response_type: ResponseType) -> usize {
    let mut failures = vec![];
    let mut ran = 0;
    for set in sets() {
        let server = server::Server::start_with(
            &set.schema_file,
            &set.policy_file,
            &[("AUTHORIZATION_RESPONSE_TYPE", response_type.env())],
        );
        for (case, run) in set.runnable() {
            ran += 1;
            let want = match response_type {
                ResponseType::Cedar => &run.cedar,
                ResponseType::Cel => &run.cel,
            };
            match ask(&server, &run.request) {
                Ok(got) if got.matches(want) => {}
                Ok(got) => failures.push(format!(
                    "{}/{}: expected {want:?}, got {got:?}",
                    set.name, case.id
                )),
                Err(e) => failures.push(format!("{}/{}: {e}", set.name, case.id)),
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
fn cases_with_the_default_response_type() {
    cvc5::require_cvc5();
    let ran = run(ResponseType::Cedar);
    println!("cases run (cedar): {ran}");
    assert_eq!(ran, RUNNING_CASES);
}

#[test]
fn cases_with_the_cel_response_type() {
    cvc5::require_cvc5();
    let ran = run(ResponseType::Cel);
    println!("cases run (cel): {ran}");
    assert_eq!(ran, RUNNING_CASES);
}

/// The policies of every case file validate against the schema it names, so that a typo in a policy fails here
/// rather than making a case pass for the wrong reason.
#[test]
fn the_policies_validate_against_their_schemas() {
    let mut problems = vec![];
    for set in sets() {
        let text = std::fs::read_to_string(&set.schema_file).unwrap();
        let (schema, _) = Schema::from_cedarschema_str(&text).unwrap_or_else(|e| panic!("{e}"));
        let policies: CedarPolicySet = std::fs::read_to_string(&set.policy_file)
            .unwrap()
            .parse()
            .unwrap_or_else(|e| panic!("{}: {e}", set.name));
        let result = Validator::new(schema).validate(&policies, ValidationMode::Strict);
        for e in result.validation_errors() {
            problems.push(format!("{}: {e}", set.name));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}
