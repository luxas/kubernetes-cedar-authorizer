//! Integration tests: the answers of the real binary at the HTTP boundary, for every case of
//! `tests/testfiles` (see `testcases::case` for the format; the kind suite in `tests/e2e` runs the same files).
//!
//! For each case file the server starts with the policies `<name>.cedar` and the schema the file names, once for
//! each value of `AUTHORIZATION_RESPONSE_TYPE` (`cedar` is the default). The SubjectAccessReview of each case (built
//! from its `request`) is posted as a client that handles conditional decisions (`spec.authorizationOptions`, as the
//! API server sends it), and the decision must equal the case's decision for that response type: the kind with the
//! exact reason and evaluation error, or the exact `conditionsMap` of `status.conditionalDecision`; or, for
//! `http_error`, an answer HTTP 500 with that body.

use std::path::Path;

use crate::support::server;
use cedar_policy::{PolicySet as CedarPolicySet, Schema, ValidationMode, Validator};
use kca_symcc::cvc5;
use testcases::case::{case_files, load_files, PolicySet, Request, Run};
use testcases::sar::{self, Decision};

const TESTFILES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/testfiles");

/// The number of cases that run in the files, and of the pending cases (a pending case runs in no suite). A dropped
/// case, or one that turns pending, fails the tests.
const RUNNING_CASES: usize = 162;
const PENDING_CASES: usize = 4;
/// Of the cases that run, those with `sar_only`: their SubjectAccessReview has no request on kind.
const SAR_ONLY_CASES: usize = 74;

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

/// Posts the SubjectAccessReview of the request, as a client that handles conditional decisions, and parses the
/// decision: an answer HTTP 500 is `HttpError` with
/// its body.
fn ask(server: &server::Server, request: &Request) -> Result<Decision, String> {
    let review = sar::conditional_request(request.spec());
    let (code, body) = server.post("/authorize", &serde_json::to_string(&review).unwrap());
    match code {
        200 => Ok(Decision::decode_review(&body)?.1),
        500 => Ok(Decision::HttpError(body)),
        _ => Err(format!("HTTP {code}: {body}")),
    }
}

/// The problem of one case, if any: the decision of the server for the response type must be the case's.
fn check(server: &server::Server, run: &Run, response_type: ResponseType) -> Option<String> {
    let want = match response_type {
        ResponseType::Cedar => &run.cedar,
        ResponseType::Cel => &run.cel,
    };
    match ask(server, &run.request) {
        Ok(got) if got == *want => None,
        Ok(got) => Some(format!("expected {want:?}, got {got:?}")),
        Err(e) => Some(e),
    }
}

/// Runs every case of every file and returns how many ran, how many are pending, and how many of those that ran
/// have `sar_only`.
fn run(response_type: ResponseType) -> (usize, usize, usize) {
    let mut failures = vec![];
    let (mut ran, mut pending, mut sar_only) = (0, 0, 0);
    for set in sets() {
        pending += set.pending().count();
        let server = server::Server::start_with(
            &set.schema_file,
            &set.policy_file,
            &[("AUTHORIZATION_RESPONSE_TYPE", response_type.env())],
        );
        for (case, run) in set.runnable() {
            ran += 1;
            sar_only += usize::from(run.sar_only.is_some());
            if let Some(problem) = check(&server, run, response_type) {
                // the user too: a case without one gets a random user
                failures.push(format!(
                    "{}/{} (user {}): {problem}",
                    set.name, case.id, run.request.user
                ));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "failed cases:\n{}",
        failures.join("\n")
    );
    (ran, pending, sar_only)
}

#[test]
fn cases_with_the_default_response_type() {
    cvc5::require_cvc5();
    let (ran, pending, sar_only) = run(ResponseType::Cedar);
    println!("cases run (cedar): {ran}, pending: {pending}, sar_only: {sar_only}");
    assert_eq!(
        (ran, pending, sar_only),
        (RUNNING_CASES, PENDING_CASES, SAR_ONLY_CASES)
    );
}

#[test]
fn cases_with_the_cel_response_type() {
    cvc5::require_cvc5();
    let (ran, pending, sar_only) = run(ResponseType::Cel);
    println!("cases run (cel): {ran}, pending: {pending}, sar_only: {sar_only}");
    assert_eq!(
        (ran, pending, sar_only),
        (RUNNING_CASES, PENDING_CASES, SAR_ONLY_CASES)
    );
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

/// Every policy file of the repository (`git ls-files '*.cedar'`: the case files and demo/e2e.cedar) is formatted
/// as `cedar format` (cedar-policy-cli at the Cedar revision of Cargo.toml, default line width 80 and indentation 2)
/// writes it: `cedar format -w <file>`.
#[test]
fn the_policy_files_are_formatted() {
    let root = &Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let out = std::process::Command::new("git")
        .args(["ls-files", "--", "*.cedar"])
        .current_dir(root)
        .output()
        .expect("git ls-files");
    assert!(out.status.success(), "git ls-files: {out:?}");
    let files: Vec<_> = String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(|f| root.join(f))
        .collect();
    assert!(files.len() > 1, "no policy files: {files:?}");
    let config = cedar_policy_formatter::Config::default();
    let mut unformatted = vec![];
    for file in &files {
        let text = std::fs::read_to_string(file).unwrap();
        let formatted = cedar_policy_formatter::policies_str_to_pretty(&text, &config)
            .unwrap_or_else(|e| panic!("{}: {e:?}", file.display()));
        if formatted != text {
            unformatted.push(file.display().to_string());
        }
    }
    assert!(
        unformatted.is_empty(),
        "not formatted (run cedar format -w on them): {unformatted:?}"
    );
}

/// A case that expects HTTP 500 fails on any other answer, and a case that expects a decision fails on HTTP 500.
#[test]
fn an_http_error_is_checked_both_ways() {
    cvc5::require_cvc5();
    let server = server::Server::start("name-condition", &[]);
    // a field selector on metadata.name that differs from the name of the request is answered with HTTP 500
    let run = |selected: &str, want: serde_json::Value| -> Run {
        serde_json::from_value(serde_json::json!({
            "request": {"user": "someone", "verb": "watch", "resource": {
                "version": "v1", "resource": "pods", "namespace": "foo", "name": "bar",
                "field_selector": [{"key": "metadata.name", "operator": "In", "values": [selected]}],
            }},
            "cedar": want,
        }))
        .unwrap()
    };
    let error = serde_json::json!({"http_error": "invalid field selector requirement: if metadata.name is specified \
        both on the SubjectAccessReview spec (bar) and in the field selector (other), they must match"});
    let decision =
        serde_json::json!({"no_opinion": {"reason": "no allow policy matched action watch"}});
    for t in [ResponseType::Cedar, ResponseType::Cel] {
        assert_eq!(check(&server, &run("other", error.clone()), t), None);
        let other = serde_json::json!({"http_error": "another body"});
        assert!(check(&server, &run("other", other), t).is_some());
        assert!(check(&server, &run("other", decision.clone()), t).is_some());
        assert!(check(&server, &run("bar", error.clone()), t).is_some());
        assert_eq!(check(&server, &run("bar", decision.clone()), t), None);
    }
}
