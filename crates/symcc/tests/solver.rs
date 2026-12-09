//! The read decision with the real solver (cvc5 through the `SolverPool`) and with solvers that fail. Needs `CVC5` (or
//! `cvc5` in `PATH`). Run with `cargo test -p kca-symcc -- --test-threads=1`.
//!
//! The cases are the ones of `READS_PLAN.md` section 4: subset holds, subset fails by one object, forbid overlap, a
//! selector that excludes the forbid, no selector, the scope ties (namespace "" is all namespaces), selector
//! semantics, a forbid that errors, and every way the solver can fail: none of them may allow.

mod common;

use cedar_policy_symcc::solver::LocalSolver;
use common::*;
use kca_core::authorizer::QueryAnswer;
use kca_core::decision::Decision;
use kca_symcc::{PoolSource, SolverSource, SymccOracle};
use std::sync::Arc;
use std::time::Duration;
use tokio::process::Command;

async fn pool() -> Arc<PoolSource> {
    Arc::new(PoolSource::new(Default::default()).await.expect("a solver pool (CVC5 must name cvc5)"))
}

async fn oracle() -> SymccOracle<Arc<PoolSource>> {
    SymccOracle::new(pool().await, Duration::from_secs(30), 4)
}

/// `permit` for every list of ConfigMaps: only the `forbid` policies matter.
const PERMIT_LIST: &str = r#"permit (principal, action == k8s::Action::"list", resource is core::ConfigMap);"#;

/// `forbid` a list of ConfigMaps of the namespace `x`.
const FORBID_NAMESPACE_X: &str = r#"forbid (principal, action == k8s::Action::"list", resource is core::ConfigMap) when {
  resource has namespace && resource.namespace == "x"
};"#;

const PERMIT_NO_TIER_OR_A: &str = r#"permit (principal, action == k8s::Action::"list", resource is core::ConfigMap) when {
  resource has stored && resource.stored has v1 && resource.stored.v1 has metadata &&
  ((resource.stored.v1.metadata has labels && resource.stored.v1.metadata.labels has tier &&
    resource.stored.v1.metadata.labels.tier == "a") ||
   !(resource.stored.v1.metadata has labels && resource.stored.v1.metadata.labels has tier))
};"#;

// ---- subset holds, subset fails by one object, forbid overlap

#[tokio::test]
async fn subset_holds_every_selected_object_is_allowed() {
    let configuration = configuration(&[("tier-a", TIER_A)]);
    let oracle = oracle().await;
    let selector = vec![requirement("tier", "In", &["a"])];
    assert_eq!(decide(&configuration, &oracle, &list("ns", selector)).await, Decision::Allow);
}

#[tokio::test]
async fn subset_fails_by_one_object_is_no_opinion() {
    let configuration = configuration(&[("tier-a", TIER_A)]);
    let oracle = oracle().await;
    // tier "b" objects are selected too and no permit covers them; no forbid exists, so nothing is denied
    let selector = vec![requirement("tier", "In", &["a", "b"])];
    assert_eq!(decide(&configuration, &oracle, &list("ns", selector)).await, Decision::NoOpinion);
}

#[tokio::test]
async fn a_forbid_that_may_apply_to_a_selected_object_denies_the_read() {
    let configuration = configuration(&[("tier-a", TIER_A), ("forbid-restricted", FORBID_RESTRICTED)]);
    let oracle = oracle().await;
    // objects of tier a with restricted=yes are selected: the forbid overlaps the selection
    let selector = vec![requirement("tier", "In", &["a"])];
    assert_eq!(decide(&configuration, &oracle, &list("ns", selector)).await, Decision::Deny);
}

#[tokio::test]
async fn a_selector_that_excludes_the_forbid_removes_the_overlap() {
    let configuration = configuration(&[("tier-a", TIER_A), ("forbid-restricted", FORBID_RESTRICTED)]);
    let oracle = oracle().await;
    let not_restricted = vec![requirement("tier", "In", &["a"]), requirement("restricted", "DoesNotExist", &[])];
    assert_eq!(decide(&configuration, &oracle, &list("ns", not_restricted)).await, Decision::Allow);
    let not_yes = vec![requirement("tier", "In", &["a"]), requirement("restricted", "NotIn", &["yes"])];
    assert_eq!(decide(&configuration, &oracle, &list("ns", not_yes)).await, Decision::Allow);
    // "restricted In [no]" excludes the forbid too
    let no = vec![requirement("tier", "In", &["a"]), requirement("restricted", "In", &["no"])];
    assert_eq!(decide(&configuration, &oracle, &list("ns", no)).await, Decision::Allow);
    // but a selector that still admits restricted=yes does not
    let admits = vec![requirement("tier", "In", &["a"]), requirement("restricted", "NotIn", &["no"])];
    assert_eq!(decide(&configuration, &oracle, &list("ns", admits)).await, Decision::Deny);
}

#[tokio::test]
async fn no_selector_means_the_policies_must_allow_everything_in_scope() {
    let configuration = configuration(&[("tier-a", TIER_A)]);
    let oracle = oracle().await;
    assert_eq!(decide(&configuration, &oracle, &list("ns", vec![])).await, Decision::NoOpinion);
    let everything = configuration_everything();
    assert_eq!(decide(&everything, &oracle, &list("ns", vec![])).await, Decision::Allow);
}

fn configuration_everything() -> kca_core::authorizer::CedarConfiguration<kca_core::kubernetes::KubernetesEntityBuilder> {
    // a permit that reads the object, so that the read stays open and is answered by the solver
    configuration(&[(
        "everything",
        r#"permit (principal, action == k8s::Action::"list", resource is core::ConfigMap) when {
          resource has stored && resource.stored has v1 || !(resource has stored && resource.stored has v1)
        };"#,
    )])
}

// ---- the scope: namespace "" is all namespaces

#[tokio::test]
async fn namespace_all_is_unknown_so_a_forbid_on_the_namespace_stays_open() {
    let configuration = configuration(&[("permit", PERMIT_LIST), ("forbid-x", FORBID_NAMESPACE_X)]);
    let oracle = oracle().await;
    // namespace "" (all namespaces): the forbid on namespace "x" is not pruned, the read is open
    let all_namespaces = list("", vec![]);
    let _ = open_read(&configuration, &all_namespaces);
    assert_eq!(decide(&configuration, &oracle, &all_namespaces).await, Decision::Deny);
    // the field selector metadata.namespace NotIn [x] excludes the forbidden namespace, through the scope tie
    let mut excluded = list("", vec![]);
    excluded.field_selector = vec![requirement("metadata.namespace", "NotIn", &["x"])];
    assert_eq!(decide(&configuration, &oracle, &excluded).await, Decision::Allow);
    // a known namespace is decided by partial evaluation, without a question
    assert!(matches!(configuration.plan_read(&list("x", vec![])), kca_core::authorizer::ReadPlan::Decided(Decision::Deny)));
    assert!(matches!(configuration.plan_read(&list("y", vec![])), kca_core::authorizer::ReadPlan::Decided(Decision::Allow)));
}

#[tokio::test]
async fn a_field_selector_on_the_name_scopes_the_objects() {
    let configuration = configuration(&[(
        "named-web",
        r#"permit (principal, action == k8s::Action::"list", resource is core::ConfigMap) when {
          resource has stored && resource.stored has v1 && resource.stored.v1 has metadata &&
          resource.stored.v1.metadata has name && resource.stored.v1.metadata.name == "web"
        };"#,
    )]);
    let oracle = oracle().await;
    let mut web = list("ns", vec![]);
    web.field_selector = vec![requirement("metadata.name", "In", &["web"])];
    assert_eq!(decide(&configuration, &oracle, &web).await, Decision::Allow);
    let mut other = list("ns", vec![]);
    other.field_selector = vec![requirement("metadata.name", "In", &["web", "db"])];
    assert_eq!(decide(&configuration, &oracle, &other).await, Decision::NoOpinion);
}

// ---- selector semantics

#[tokio::test]
async fn label_selector_semantics_follow_go() {
    let configuration = configuration(&[("no-tier-or-a", PERMIT_NO_TIER_OR_A)]);
    let oracle = oracle().await;
    // an object without the label matches DoesNotExist, and is allowed
    assert_eq!(decide(&configuration, &oracle, &list("ns", vec![requirement("tier", "DoesNotExist", &[])])).await, Decision::Allow);
    // NotIn matches objects that have no such label AND objects with another value: tier "c" is not allowed
    assert_eq!(decide(&configuration, &oracle, &list("ns", vec![requirement("tier", "NotIn", &["b"])])).await, Decision::NoOpinion);
    // Exists with In: only tier a
    let exists_a = vec![requirement("tier", "Exists", &[]), requirement("tier", "In", &["a"])];
    assert_eq!(decide(&configuration, &oracle, &list("ns", exists_a)).await, Decision::Allow);
}

#[tokio::test]
async fn a_requirement_that_cannot_be_expressed_is_dropped_and_the_read_judged_as_broader() {
    let configuration = configuration(&[("tier-a", TIER_A)]);
    let oracle = oracle().await;
    // an operator Go drops, an undeclared label key and an undeclared field: no narrowing
    for requirement in [requirement("tier", "Gt", &["1"]), requirement("not-a-declared-label", "In", &["x"])] {
        let mut attributes = list("ns", vec![requirement]);
        attributes.field_selector = vec![requirement_field("spec.nothing", "In", &["x"])];
        assert_eq!(decide(&configuration, &oracle, &attributes).await, Decision::NoOpinion);
    }
    // a narrowing requirement next to a dropped one still narrows
    let mut attributes = list("ns", vec![requirement("tier", "In", &["a"]), requirement("tier", "Gt", &["1"])]);
    attributes.api_version = "v1".into();
    assert_eq!(decide(&configuration, &oracle, &attributes).await, Decision::Allow);
}

fn requirement_field(key: &str, operator: &str, values: &[&str]) -> kca_core::kubernetes::SelectorRequirement {
    requirement(key, operator, values)
}

// ---- a forbid that errors

#[tokio::test]
async fn a_forbid_that_errors_on_a_selected_object_denies() {
    // the arithmetic overflows for large replicas: Cedar reports an error for that object, which is a Deny
    let overflow = r#"forbid (principal, action == k8s::Action::"list", resource is apps::Deployment) when {
      resource has stored && resource.stored has v1 && resource.stored.v1 has spec &&
      resource.stored.v1.spec has replicas && resource.stored.v1.spec.replicas * 4611686018427387904 > 0
    };"#;
    let permit = r#"permit (principal, action == k8s::Action::"list", resource is apps::Deployment);"#;
    let configuration = configuration(&[("overflow", overflow), ("permit", permit)]);
    let oracle = oracle().await;
    let attributes = kca_core::kubernetes::Attributes {
        user: alice(),
        verb: "list".into(),
        api_group: "apps".into(),
        resource: "deployments".into(),
        namespace: "ns".into(),
        api_version: "v1".into(),
        ..Default::default()
    };
    assert_eq!(decide(&configuration, &oracle, &attributes).await, Decision::Deny);
}

// ---- the solver fails: never Allow

struct Unavailable;

impl SolverSource for Unavailable {
    type Solver = LocalSolver;
    async fn acquire(&self) -> Result<LocalSolver, String> {
        Err("no solver".into())
    }
    fn discard(_: &mut LocalSolver) {}
}

/// A solver that is a command: `false` closes its pipes at once (an error), `sleep` never answers (a timeout).
struct CommandSource(&'static str, &'static [&'static str]);

impl SolverSource for CommandSource {
    type Solver = LocalSolver;
    async fn acquire(&self) -> Result<LocalSolver, String> {
        LocalSolver::from_command(Command::new(self.0).args(self.1)).map_err(|error| error.to_string())
    }
    fn discard(_: &mut LocalSolver) {}
}

/// A source whose `acquire` never returns: a pool with no free solver.
struct Exhausted;

impl SolverSource for Exhausted {
    type Solver = LocalSolver;
    async fn acquire(&self) -> Result<LocalSolver, String> {
        std::future::pending().await
    }
    fn discard(_: &mut LocalSolver) {}
}

async fn failing<Source: SolverSource>(source: Source, policies: &[(&str, &str)], selector: Vec<kca_core::kubernetes::SelectorRequirement>) -> Decision {
    let configuration = configuration(policies);
    let oracle = SymccOracle::new(source, Duration::from_millis(500), 2);
    decide(&configuration, &oracle, &list("ns", selector)).await
}

#[tokio::test]
async fn a_read_with_a_forbid_open_is_denied_when_the_solver_fails_never_allowed() {
    let policies = [("tier-a", TIER_A), ("forbid-restricted", FORBID_RESTRICTED)];
    let selector = || vec![requirement("tier", "In", &["a"]), requirement("restricted", "DoesNotExist", &[])];
    // with a working solver this read is Allow (see above): so each failure below changes the answer
    assert_eq!(decide(&configuration(&policies), &oracle().await, &list("ns", selector())).await, Decision::Allow);
    assert_eq!(failing(Unavailable, &policies, selector()).await, Decision::Deny, "no solver");
    assert_eq!(failing(CommandSource("false", &[]), &policies, selector()).await, Decision::Deny, "the solver errors");
    assert_eq!(failing(CommandSource("sleep", &["30"]), &policies, selector()).await, Decision::Deny, "the solver times out");
    assert_eq!(failing(Exhausted, &policies, selector()).await, Decision::Deny, "the pool has no free solver");
}

#[tokio::test]
async fn a_read_with_only_permits_open_is_no_opinion_when_the_solver_fails_never_allowed() {
    let policies = [("tier-a", TIER_A)];
    let selector = || vec![requirement("tier", "In", &["a"])];
    assert_eq!(decide(&configuration(&policies), &oracle().await, &list("ns", selector())).await, Decision::Allow);
    assert_eq!(failing(Unavailable, &policies, selector()).await, Decision::NoOpinion, "no solver");
    assert_eq!(failing(CommandSource("false", &[]), &policies, selector()).await, Decision::NoOpinion, "the solver errors");
    assert_eq!(failing(CommandSource("sleep", &["30"]), &policies, selector()).await, Decision::NoOpinion, "the solver times out");
    assert_eq!(failing(Exhausted, &policies, selector()).await, Decision::NoOpinion, "the pool has no free solver");
}

#[tokio::test]
async fn a_selection_that_cannot_be_built_gives_no_answer() {
    let configuration = configuration(&[("tier-a", TIER_A), ("forbid-restricted", FORBID_RESTRICTED)]);
    let mut open = open_read(&configuration, &list("ns", vec![requirement("tier", "In", &["a"])]));
    open.selection = None;
    let (forbid, _) = oracle().await.answer(&configuration.schema, &open).await;
    assert_eq!(forbid, QueryAnswer::NoAnswer);
    open.selection = Some("this is not a policy".into());
    let (forbid, _) = oracle().await.answer(&configuration.schema, &open).await;
    assert_eq!(forbid, QueryAnswer::NoAnswer);
}

#[tokio::test]
async fn a_timeout_leaves_no_stale_verdict_for_the_next_read() {
    let configuration = configuration(&[("tier-a", TIER_A)]);
    // one solver in the pool, shared by two oracles: the first times out at once and discards it
    let source = Arc::new(
        PoolSource::new(cedar_policy_symcc::solver_pool::SolverPoolConfig { min_solvers: 1, max_solvers: 1, acquire_timeout: Some(Duration::from_secs(20)) })
            .await
            .expect("pool"),
    );
    let impatient = SymccOracle::new(source.clone(), Duration::from_millis(1), 1);
    let patient = SymccOracle::new(source, Duration::from_secs(30), 1);
    let selector = || vec![requirement("tier", "In", &["a"])];
    assert_eq!(decide(&configuration, &impatient, &list("ns", selector())).await, Decision::NoOpinion);
    // the answer of the second read is its own, not a late answer to the first
    assert_eq!(decide(&configuration, &patient, &list("ns", selector())).await, Decision::Allow);
    assert_eq!(decide(&configuration, &patient, &list("ns", vec![requirement("tier", "In", &["a", "b"])])).await, Decision::NoOpinion);
}

#[tokio::test]
async fn solvers_that_timed_out_do_not_hold_later_reads_for_ever() {
    // one slot, and a solver that never answers: the first read times out and its slot stays taken (cvc5 may still run);
    // a later read is answered within its own bound (no answer: Deny with a forbid open), it does not wait for the slot
    let policies = [("tier-a", TIER_A), ("forbid-restricted", FORBID_RESTRICTED)];
    let configuration = configuration(&policies);
    let oracle = SymccOracle::new(CommandSource("sleep", &["30"]), Duration::from_millis(300), 1);
    let selector = || vec![requirement("tier", "In", &["a"]), requirement("restricted", "DoesNotExist", &[])];
    assert_eq!(decide(&configuration, &oracle, &list("ns", selector())).await, Decision::Deny);
    let second = tokio::time::timeout(Duration::from_secs(5), decide(&configuration, &oracle, &list("ns", selector())))
        .await
        .expect("the second read is answered, not blocked on the slot");
    assert_eq!(second, Decision::Deny);
}

#[tokio::test]
async fn a_solver_that_errors_does_not_keep_its_slot() {
    // `false` closes its pipes: an error, not a timeout. With one slot, every read still reaches a solver (and fails at once)
    let policies = [("tier-a", TIER_A), ("forbid-restricted", FORBID_RESTRICTED)];
    let configuration = configuration(&policies);
    let oracle = SymccOracle::new(CommandSource("false", &[]), Duration::from_secs(5), 1);
    for _ in 0..3 {
        let started = std::time::Instant::now();
        assert_eq!(decide(&configuration, &oracle, &list("ns", vec![requirement("tier", "In", &["a"])])).await, Decision::Deny);
        assert!(started.elapsed() < Duration::from_secs(3), "the read waited for a slot an errored solver kept");
    }
}

#[tokio::test]
async fn the_whole_answer_has_one_deadline() {
    // a source that is slow to give a solver, in both queries: the answer is bounded by about twice the query timeout
    let policies = [("tier-a", TIER_A), ("forbid-restricted", FORBID_RESTRICTED)];
    let configuration = configuration(&policies);
    let oracle = SymccOracle::new(Exhausted, Duration::from_millis(400), 4);
    let started = std::time::Instant::now();
    let decision = decide(&configuration, &oracle, &list("ns", vec![requirement("tier", "In", &["a"])])).await;
    assert_eq!(decision, Decision::Deny);
    assert!(started.elapsed() < Duration::from_millis(2500), "took {:?}", started.elapsed());
}

#[tokio::test]
async fn a_permit_that_errors_takes_nothing_from_the_permit_that_allows() {
    // the first permit is exactly `error` after partial evaluation (an overflow of constants): it never allows (Lean
    // `fullDecision`), and it must not make the permit query fail for the second
    let erroring = r#"permit (principal, action == k8s::Action::"list", resource is core::ConfigMap) when { 9223372036854775807 + 1 == 0 };"#;
    let configuration = configuration(&[("erroring", erroring), ("tier-a", TIER_A), ("forbid-restricted", FORBID_RESTRICTED)]);
    let oracle = oracle().await;
    let selector = vec![requirement("tier", "In", &["a"]), requirement("restricted", "DoesNotExist", &[])];
    assert_eq!(decide(&configuration, &oracle, &list("ns", selector)).await, Decision::Allow);
}
