//! Smoke test of cvc5 and `cedar-policy-symcc` with the repository fixtures in `tests/data/symcc`. It asserts
//! on the solver's answers and writes no file. It runs no code of this crate: that path is covered by
//! `test_is_authorized`.

#[path = "support/cvc5.rs"]
mod cvc5;

use cedar_policy::{Authorizer, Decision, PolicySet, RequestEnv, Schema};
use cedar_policy_symcc::{solver::LocalSolver, CedarSymCompiler, Env, SymEnv, WellTypedPolicies};

fn decision(pset: &PolicySet, cx: &Env) -> Decision {
    Authorizer::new()
        .is_authorized(&cx.request, pset, &cx.entities)
        .decision()
}

#[tokio::test]
async fn test_symcc() {
    cvc5::require_cvc5();
    let mut symcc = CedarSymCompiler::new(LocalSolver::cvc5().unwrap()).unwrap();

    let reqenv = RequestEnv::new(
        "k8s::User".parse().unwrap(),
        r#"k8s::Action::"get""#.parse().unwrap(),
        "core::pods".parse().unwrap(),
    );
    let object_selected: PolicySet = include_str!("data/symcc/object_selected.cedar")
        .parse()
        .unwrap();
    let is_authorized: PolicySet = include_str!("data/symcc/is_authorized.cedar")
        .parse()
        .unwrap();
    // The second permit of `is_authorized.cedar` (env == "test") on its own. Policy ids are assigned by position.
    let second_only = {
        let third = is_authorized
            .policy(&"policy1".parse().unwrap())
            .expect("is_authorized.cedar has two policies")
            .clone();
        let mut pset = PolicySet::new();
        pset.add(third).unwrap();
        pset
    };

    let (schema, _) =
        Schema::from_cedarschema_str(include_str!("data/symcc/simple.cedarschema")).unwrap();
    let symenv = SymEnv::new(&schema, &reqenv).unwrap();
    let wt = |pset: &PolicySet| WellTypedPolicies::from_policies(pset, &reqenv, &schema).unwrap();
    let (object_selected_wt, is_authorized_wt, second_wt) =
        (wt(&object_selected), wt(&is_authorized), wt(&second_only));

    // (a) + (b): object_selected allows owner team-3, is_authorized only team-1 and team-2, so
    // object_selected does not imply is_authorized. The counterexample must be a real one.
    let cx = symcc
        .check_implies_with_counterexample(&object_selected_wt, &is_authorized_wt, &symenv)
        .await
        .unwrap()
        .expect("object_selected must not imply is_authorized");
    assert_eq!(decision(&object_selected, &cx), Decision::Allow);
    assert_eq!(decision(&is_authorized, &cx), Decision::Deny);

    // (c) Positive control: a policy set implies any superset of itself, so no counterexample.
    assert!(
        symcc
            .check_implies_with_counterexample(&second_wt, &is_authorized_wt, &symenv)
            .await
            .unwrap()
            .is_none(),
        "the second permit must imply the whole is_authorized set"
    );
    assert!(symcc
        .check_implies(&second_wt, &is_authorized_wt, &symenv)
        .await
        .unwrap());

    // (d) The other direction also has a counterexample, with the effects swapped.
    let cx = symcc
        .check_implies_with_counterexample(&is_authorized_wt, &object_selected_wt, &symenv)
        .await
        .unwrap()
        .expect("is_authorized must not imply object_selected");
    assert_eq!(decision(&is_authorized, &cx), Decision::Allow);
    assert_eq!(decision(&object_selected, &cx), Decision::Deny);
}
