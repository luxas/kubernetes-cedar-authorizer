//! The symbolic compiler of the pinned Cedar decodes models in which an attribute is present and its value is
//! an empty record. cvc5 prints such a value as `((as some (Option R1)) R1)`.
//!
//! The Cedar that the old code uses cannot decode it (`DecodeModel(UnknownLiteral(Symbol("R1")))`, a server
//! error in the webhook). A policy that requires the attribute forces that model, with cvc5 1.3.1 as well as
//! with later versions; which model cvc5 picks for a request that does not force it differs between versions.
//! Needs cvc5 (`PATH` or `CVC5`), at the version the repository tests with.

// `WellTypedPolicies` and `check_implies_with_counterexample` are deprecated on this Cedar revision in favour
// of `CompiledPolicySet` and `check_implies_with_counterexample_opt`; the test keeps the plain API, the same as
// the webhook's `symcc_smoke`, until Cedar is repinned.
#![allow(deprecated)]

#[path = "support/cvc5.rs"]
mod cvc5;

use cedar_policy::{PolicySet, RequestEnv, Schema};
use cedar_policy_symcc::{solver::LocalSolver, CedarSymCompiler, SymEnv, WellTypedPolicies};

const SCHEMA: &str = r#"
    entity User;
    entity Pod = { "spec"?: { "nodeName": String }, "status"?: {} };
    action "get" appliesTo { principal: [User], resource: [Pod] };
"#;

async fn counterexample(condition: &str) -> Option<cedar_policy_symcc::Env> {
    cvc5::require_cvc5();
    let (schema, _) = Schema::from_cedarschema_str(SCHEMA).unwrap();
    let env = RequestEnv::new(
        "User".parse().unwrap(),
        r#"Action::"get""#.parse().unwrap(),
        "Pod".parse().unwrap(),
    );
    let allowed: PolicySet = format!("permit(principal, action, resource) when {{ {condition} }};")
        .parse()
        .unwrap();
    let never: PolicySet = "permit(principal, action, resource) when { false };"
        .parse()
        .unwrap();
    let well_typed = |p: &PolicySet| WellTypedPolicies::from_policies(p, &env, &schema).unwrap();
    let mut symcc = CedarSymCompiler::new(LocalSolver::cvc5().unwrap()).unwrap();
    let symenv = SymEnv::new(&schema, &env).unwrap();
    // `allowed` implies `never` only if no request satisfies `condition`, so the answer is a request that does.
    symcc
        .check_implies_with_counterexample(&well_typed(&allowed), &well_typed(&never), &symenv)
        .await
        .expect("the model decodes")
}

fn pod_has(env: &cedar_policy_symcc::Env, attribute: &str) -> bool {
    let pod = env.request.resource().expect("the request has a resource");
    let entity = env
        .entities
        .get(pod)
        .expect("the resource is in the entities");
    entity.attr(attribute).is_some()
}

#[tokio::test]
async fn a_model_with_an_empty_record_attribute_decodes() {
    let cx = counterexample("resource has status")
        .await
        .expect("some request has a status");
    assert!(pod_has(&cx, "status"));
}

#[tokio::test]
async fn a_model_with_an_empty_record_and_an_absent_attribute_decodes() {
    let cx = counterexample("resource has status && !(resource has spec)")
        .await
        .expect("some request has only a status");
    assert!(pod_has(&cx, "status"));
    assert!(!pod_has(&cx, "spec"));
}

#[tokio::test]
async fn a_model_without_the_empty_record_still_decodes() {
    let cx = counterexample("resource has spec")
        .await
        .expect("some request has a spec");
    assert!(pod_has(&cx, "spec"));
}
