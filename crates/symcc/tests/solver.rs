//! The read decision with the real solver (cvc5 through the `SolverPool`) and with solvers that fail. Needs cvc5 at the
//! version the repository tests with (`CVC5`, or `cvc5` on `PATH`).
//!
//! The cases: subset holds, subset fails by one object, forbid overlap, a
//! selector that excludes the forbid, no selector, the scope ties (namespace "" is all namespaces), selector
//! semantics, a forbid that errors, and every way the solver can fail: none of them may allow.

mod common;
#[path = "support/cvc5.rs"]
mod cvc5;

use cedar_policy_symcc::solver::LocalSolver;
use common::*;
use kca_core::authorizer::QueryAnswer;
use kca_core::decision::Decision;
use kca_symcc::{PoolSource, SolverSource, SymccOracle};
use std::sync::Arc;
use std::time::Duration;
use tokio::process::Command;

async fn pool() -> Arc<PoolSource> {
    cvc5::require_cvc5();
    Arc::new(
        PoolSource::new(Default::default())
            .await
            .expect("a solver pool (CVC5 must name cvc5)"),
    )
}

async fn oracle() -> SymccOracle<Arc<PoolSource>> {
    SymccOracle::new(pool().await, Duration::from_secs(30), 4)
}

/// `permit` for every list of ConfigMaps: only the `forbid` policies matter.
const PERMIT_LIST: &str =
    r#"permit (principal, action == k8s::Action::"list", resource is core::configmaps);"#;

/// `forbid` a list of ConfigMaps of the namespace `x`.
const FORBID_NAMESPACE_X: &str = r#"forbid (principal, action == k8s::Action::"list", resource is core::configmaps) when {
  resource has namespace && resource.namespace == "x"
};"#;

const PERMIT_NO_TIER_OR_A: &str = r#"permit (principal, action == k8s::Action::"list", resource is core::configmaps) when {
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
    assert_eq!(
        decide(&configuration, &oracle, &list("ns", selector)).await,
        Decision::Allow
    );
}

#[tokio::test]
async fn subset_fails_by_one_object_is_no_opinion() {
    let configuration = configuration(&[("tier-a", TIER_A)]);
    let oracle = oracle().await;
    // tier "b" objects are selected too and no permit covers them; no forbid exists, so nothing is denied
    let selector = vec![requirement("tier", "In", &["a", "b"])];
    assert_eq!(
        decide(&configuration, &oracle, &list("ns", selector)).await,
        Decision::NoOpinion
    );
}

#[tokio::test]
async fn a_forbid_that_may_apply_to_a_selected_object_denies_the_read() {
    let configuration =
        configuration(&[("tier-a", TIER_A), ("forbid-restricted", FORBID_RESTRICTED)]);
    let oracle = oracle().await;
    // objects of tier a with restricted=yes are selected: the forbid overlaps the selection
    let selector = vec![requirement("tier", "In", &["a"])];
    assert_eq!(
        decide(&configuration, &oracle, &list("ns", selector)).await,
        Decision::Deny
    );
}

#[tokio::test]
async fn a_selector_that_excludes_the_forbid_removes_the_overlap() {
    let configuration =
        configuration(&[("tier-a", TIER_A), ("forbid-restricted", FORBID_RESTRICTED)]);
    let oracle = oracle().await;
    let not_restricted = vec![
        requirement("tier", "In", &["a"]),
        requirement("restricted", "DoesNotExist", &[]),
    ];
    assert_eq!(
        decide(&configuration, &oracle, &list("ns", not_restricted)).await,
        Decision::Allow
    );
    let not_yes = vec![
        requirement("tier", "In", &["a"]),
        requirement("restricted", "NotIn", &["yes"]),
    ];
    assert_eq!(
        decide(&configuration, &oracle, &list("ns", not_yes)).await,
        Decision::Allow
    );
    // "restricted In [no]" excludes the forbid too
    let no = vec![
        requirement("tier", "In", &["a"]),
        requirement("restricted", "In", &["no"]),
    ];
    assert_eq!(
        decide(&configuration, &oracle, &list("ns", no)).await,
        Decision::Allow
    );
    // but a selector that still admits restricted=yes does not
    let admits = vec![
        requirement("tier", "In", &["a"]),
        requirement("restricted", "NotIn", &["no"]),
    ];
    assert_eq!(
        decide(&configuration, &oracle, &list("ns", admits)).await,
        Decision::Deny
    );
}

#[tokio::test]
async fn no_selector_means_the_policies_must_allow_everything_in_scope() {
    let configuration = configuration(&[("tier-a", TIER_A)]);
    let oracle = oracle().await;
    assert_eq!(
        decide(&configuration, &oracle, &list("ns", vec![])).await,
        Decision::NoOpinion
    );
    let everything = configuration_everything();
    assert_eq!(
        decide(&everything, &oracle, &list("ns", vec![])).await,
        Decision::Allow
    );
}

fn configuration_everything(
) -> kca_core::authorizer::CedarConfiguration<kca_core::kubernetes::KubernetesEntityBuilder> {
    // a permit that reads the object, so that the read stays open and is answered by the solver
    configuration(&[(
        "everything",
        r#"permit (principal, action == k8s::Action::"list", resource is core::configmaps) when {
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
    assert_eq!(
        decide(&configuration, &oracle, &all_namespaces).await,
        Decision::Deny
    );
    // the field selector metadata.namespace NotIn [x] excludes the forbidden namespace, through the scope tie
    let mut excluded = list("", vec![]);
    excluded.field_selector = vec![requirement("metadata.namespace", "NotIn", &["x"])];
    assert_eq!(
        decide(&configuration, &oracle, &excluded).await,
        Decision::Allow
    );
    // a known namespace is decided by partial evaluation, without a question
    assert!(matches!(
        configuration.plan_read(&list("x", vec![])),
        kca_core::authorizer::ReadPlan::Decided(Decision::Deny)
    ));
    assert!(matches!(
        configuration.plan_read(&list("y", vec![])),
        kca_core::authorizer::ReadPlan::Decided(Decision::Allow)
    ));
}

#[tokio::test]
async fn a_field_selector_on_the_name_scopes_the_objects() {
    let configuration = configuration(&[(
        "named-web",
        r#"permit (principal, action == k8s::Action::"list", resource is core::configmaps) when {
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
    assert_eq!(
        decide(&configuration, &oracle, &other).await,
        Decision::NoOpinion
    );
}

// ---- selector semantics

#[tokio::test]
async fn label_selector_semantics_follow_go() {
    let configuration = configuration(&[("no-tier-or-a", PERMIT_NO_TIER_OR_A)]);
    let oracle = oracle().await;
    // an object without the label matches DoesNotExist, and is allowed
    assert_eq!(
        decide(
            &configuration,
            &oracle,
            &list("ns", vec![requirement("tier", "DoesNotExist", &[])])
        )
        .await,
        Decision::Allow
    );
    // NotIn matches objects that have no such label AND objects with another value: tier "c" is not allowed
    assert_eq!(
        decide(
            &configuration,
            &oracle,
            &list("ns", vec![requirement("tier", "NotIn", &["b"])])
        )
        .await,
        Decision::NoOpinion
    );
    // Exists with In: only tier a
    let exists_a = vec![
        requirement("tier", "Exists", &[]),
        requirement("tier", "In", &["a"]),
    ];
    assert_eq!(
        decide(&configuration, &oracle, &list("ns", exists_a)).await,
        Decision::Allow
    );
}

#[tokio::test]
async fn a_requirement_that_cannot_be_expressed_is_dropped_and_the_read_judged_as_broader() {
    let configuration = configuration(&[("tier-a", TIER_A)]);
    let oracle = oracle().await;
    // an operator Go drops, an undeclared label key and an undeclared field: no narrowing
    for requirement in [
        requirement("tier", "Gt", &["1"]),
        requirement("not-a-declared-label", "In", &["x"]),
    ] {
        let mut attributes = list("ns", vec![requirement]);
        attributes.field_selector = vec![requirement_field("spec.nothing", "In", &["x"])];
        assert_eq!(
            decide(&configuration, &oracle, &attributes).await,
            Decision::NoOpinion
        );
    }
    // a narrowing requirement next to a dropped one still narrows
    let mut attributes = list(
        "ns",
        vec![
            requirement("tier", "In", &["a"]),
            requirement("tier", "Gt", &["1"]),
        ],
    );
    attributes.api_version = "v1".into();
    assert_eq!(
        decide(&configuration, &oracle, &attributes).await,
        Decision::Allow
    );
}

fn requirement_field(
    key: &str,
    operator: &str,
    values: &[&str],
) -> kca_core::kubernetes::SelectorRequirement {
    requirement(key, operator, values)
}

// ---- a forbid that errors

#[tokio::test]
async fn a_forbid_that_errors_on_a_selected_object_denies() {
    // the arithmetic overflows for large replicas: Cedar reports an error for that object, which is a Deny
    let overflow = r#"forbid (principal, action == k8s::Action::"list", resource is apps::deployments) when {
      resource has stored && resource.stored has v1 && resource.stored.v1 has spec &&
      resource.stored.v1.spec has replicas && resource.stored.v1.spec.replicas * 4611686018427387904 > 0
    };"#;
    let permit =
        r#"permit (principal, action == k8s::Action::"list", resource is apps::deployments);"#;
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
    assert_eq!(
        decide(&configuration, &oracle, &attributes).await,
        Decision::Deny
    );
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
        LocalSolver::from_command(Command::new(self.0).args(self.1))
            .map_err(|error| error.to_string())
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

async fn failing<Source: SolverSource>(
    source: Source,
    policies: &[(&str, &str)],
    selector: Vec<kca_core::kubernetes::SelectorRequirement>,
) -> Decision {
    let configuration = configuration(policies);
    let oracle = SymccOracle::new(source, Duration::from_millis(500), 2);
    decide(&configuration, &oracle, &list("ns", selector)).await
}

#[tokio::test]
async fn a_read_with_a_forbid_open_is_denied_when_the_solver_fails_never_allowed() {
    let policies = [("tier-a", TIER_A), ("forbid-restricted", FORBID_RESTRICTED)];
    let selector = || {
        vec![
            requirement("tier", "In", &["a"]),
            requirement("restricted", "DoesNotExist", &[]),
        ]
    };
    // with a working solver this read is Allow (see above): so each failure below changes the answer
    assert_eq!(
        decide(
            &configuration(&policies),
            &oracle().await,
            &list("ns", selector())
        )
        .await,
        Decision::Allow
    );
    assert_eq!(
        failing(Unavailable, &policies, selector()).await,
        Decision::Deny,
        "no solver"
    );
    assert_eq!(
        failing(CommandSource("false", &[]), &policies, selector()).await,
        Decision::Deny,
        "the solver errors"
    );
    assert_eq!(
        failing(CommandSource("sleep", &["30"]), &policies, selector()).await,
        Decision::Deny,
        "the solver times out"
    );
    assert_eq!(
        failing(Exhausted, &policies, selector()).await,
        Decision::Deny,
        "the pool has no free solver"
    );
}

#[tokio::test]
async fn a_read_with_only_permits_open_is_no_opinion_when_the_solver_fails_never_allowed() {
    let policies = [("tier-a", TIER_A)];
    let selector = || vec![requirement("tier", "In", &["a"])];
    assert_eq!(
        decide(
            &configuration(&policies),
            &oracle().await,
            &list("ns", selector())
        )
        .await,
        Decision::Allow
    );
    assert_eq!(
        failing(Unavailable, &policies, selector()).await,
        Decision::NoOpinion,
        "no solver"
    );
    assert_eq!(
        failing(CommandSource("false", &[]), &policies, selector()).await,
        Decision::NoOpinion,
        "the solver errors"
    );
    assert_eq!(
        failing(CommandSource("sleep", &["30"]), &policies, selector()).await,
        Decision::NoOpinion,
        "the solver times out"
    );
    assert_eq!(
        failing(Exhausted, &policies, selector()).await,
        Decision::NoOpinion,
        "the pool has no free solver"
    );
}

#[tokio::test]
async fn a_selection_that_cannot_be_built_gives_no_answer() {
    let configuration =
        configuration(&[("tier-a", TIER_A), ("forbid-restricted", FORBID_RESTRICTED)]);
    let mut open = open_read(
        &configuration,
        &list("ns", vec![requirement("tier", "In", &["a"])]),
    );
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
        PoolSource::new(cedar_policy_symcc::solver_pool::SolverPoolConfig {
            min_solvers: 1,
            max_solvers: 1,
            acquire_timeout: Some(Duration::from_secs(20)),
        })
        .await
        .expect("pool"),
    );
    let impatient = SymccOracle::new(source.clone(), Duration::from_millis(1), 1);
    let patient = SymccOracle::new(source, Duration::from_secs(30), 1);
    let selector = || vec![requirement("tier", "In", &["a"])];
    assert_eq!(
        decide(&configuration, &impatient, &list("ns", selector())).await,
        Decision::NoOpinion
    );
    // the answer of the second read is its own, not a late answer to the first
    assert_eq!(
        decide(&configuration, &patient, &list("ns", selector())).await,
        Decision::Allow
    );
    assert_eq!(
        decide(
            &configuration,
            &patient,
            &list("ns", vec![requirement("tier", "In", &["a", "b"])])
        )
        .await,
        Decision::NoOpinion
    );
}

#[tokio::test]
async fn solvers_that_timed_out_do_not_hold_later_reads_for_ever() {
    // one slot, and a solver that never answers: the first read times out and its slot stays taken (cvc5 may still run);
    // a later read is answered within its own bound (no answer: Deny with a forbid open), it does not wait for the slot
    let policies = [("tier-a", TIER_A), ("forbid-restricted", FORBID_RESTRICTED)];
    let configuration = configuration(&policies);
    let oracle = SymccOracle::new(
        CommandSource("sleep", &["30"]),
        Duration::from_millis(300),
        1,
    );
    let selector = || {
        vec![
            requirement("tier", "In", &["a"]),
            requirement("restricted", "DoesNotExist", &[]),
        ]
    };
    assert_eq!(
        decide(&configuration, &oracle, &list("ns", selector())).await,
        Decision::Deny
    );
    let second = tokio::time::timeout(
        Duration::from_secs(5),
        decide(&configuration, &oracle, &list("ns", selector())),
    )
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
        assert_eq!(
            decide(
                &configuration,
                &oracle,
                &list("ns", vec![requirement("tier", "In", &["a"])])
            )
            .await,
            Decision::Deny
        );
        assert!(
            started.elapsed() < Duration::from_secs(3),
            "the read waited for a slot an errored solver kept"
        );
    }
}

#[tokio::test]
async fn the_whole_answer_has_one_deadline() {
    // a source that is slow to give a solver, in both queries: the answer is bounded by about twice the query timeout
    let policies = [("tier-a", TIER_A), ("forbid-restricted", FORBID_RESTRICTED)];
    let configuration = configuration(&policies);
    let oracle = SymccOracle::new(Exhausted, Duration::from_millis(400), 4);
    let started = std::time::Instant::now();
    let decision = decide(
        &configuration,
        &oracle,
        &list("ns", vec![requirement("tier", "In", &["a"])]),
    )
    .await;
    assert_eq!(decision, Decision::Deny);
    assert!(
        started.elapsed() < Duration::from_millis(2500),
        "took {:?}",
        started.elapsed()
    );
}

#[tokio::test]
async fn a_permit_that_errors_takes_nothing_from_the_permit_that_allows() {
    // the first permit is exactly `error` after partial evaluation (an overflow of constants): it never allows,
    // and it must not make the permit query fail for the second
    let erroring = r#"permit (principal, action == k8s::Action::"list", resource is core::configmaps) when { 9223372036854775807 + 1 == 0 };"#;
    let configuration = configuration(&[
        ("erroring", erroring),
        ("tier-a", TIER_A),
        ("forbid-restricted", FORBID_RESTRICTED),
    ]);
    let oracle = oracle().await;
    let selector = vec![
        requirement("tier", "In", &["a"]),
        requirement("restricted", "DoesNotExist", &[]),
    ];
    assert_eq!(
        decide(&configuration, &oracle, &list("ns", selector)).await,
        Decision::Allow
    );
}

// ---- a type with no `stored`: no object to select, the selection is everything of the type

fn token_list() -> kca_core::kubernetes::Attributes {
    kca_core::kubernetes::Attributes {
        user: alice(),
        verb: "list".into(),
        resource: "serviceaccounts".into(),
        subresource: "token".into(),
        namespace: "ns".into(),
        api_version: "v1".into(),
        ..Default::default()
    }
}

#[tokio::test]
async fn a_type_without_stored_is_judged_on_everything_of_the_type() {
    // `core::serviceaccounts_token` has no `stored`: a selection that required it would be empty and make every question vacuously true
    let permit_x = r#"permit (principal, action == k8s::Action::"list", resource is core::serviceaccounts_token) when { resource has name && resource.name == "x" };"#;
    let configuration = configuration(&[("permit-x", permit_x)]);
    let oracle = oracle().await;
    // the name is unknown: names other than x are not permitted
    assert_eq!(
        decide(&configuration, &oracle, &token_list()).await,
        Decision::NoOpinion
    );
    let forbid_x = r#"forbid (principal, action == k8s::Action::"list", resource is core::serviceaccounts_token) when { resource has name && resource.name == "x" };"#;
    let permit_all = r#"permit (principal, action == k8s::Action::"list", resource is core::serviceaccounts_token);"#;
    let configuration = self::configuration(&[("permit", permit_all), ("forbid-x", forbid_x)]);
    // a forbid on the name applies to the objects of the type: it is not ignored
    assert_eq!(
        decide(&configuration, &oracle, &token_list()).await,
        Decision::Deny
    );
}

// ---- two forbids: every one of them counts

#[tokio::test]
async fn every_open_forbid_counts_not_only_the_first() {
    let sensitive = r#"forbid (principal, action == k8s::Action::"list", resource is core::configmaps) when {
      resource has stored && resource.stored has v1 && resource.stored.v1 has metadata && resource.stored.v1.metadata has labels &&
      resource.stored.v1.metadata.labels has sensitive && resource.stored.v1.metadata.labels.sensitive == "yes" };"#;
    let configuration = configuration(&[
        ("permit", PERMIT_LIST),
        ("forbid-restricted", FORBID_RESTRICTED),
        ("forbid-sensitive", sensitive),
    ]);
    let oracle = oracle().await;
    // excluding the first forbid's objects leaves the second
    let only_first = vec![requirement("restricted", "DoesNotExist", &[])];
    assert_eq!(
        decide(&configuration, &oracle, &list("ns", only_first)).await,
        Decision::Deny
    );
    let only_second = vec![requirement("sensitive", "DoesNotExist", &[])];
    assert_eq!(
        decide(&configuration, &oracle, &list("ns", only_second)).await,
        Decision::Deny
    );
    let both = vec![
        requirement("restricted", "DoesNotExist", &[]),
        requirement("sensitive", "DoesNotExist", &[]),
    ];
    assert_eq!(
        decide(&configuration, &oracle, &list("ns", both)).await,
        Decision::Allow
    );
}

// ---- the slot of a solver that timed out is held, and the answer never outlives its deadline with a solver in an unknown state

static HELD_ACQUIRES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

struct CountingSleep;

impl SolverSource for CountingSleep {
    type Solver = LocalSolver;
    async fn acquire(&self) -> Result<LocalSolver, String> {
        HELD_ACQUIRES.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        LocalSolver::from_command(Command::new("sleep").args(["30"]))
            .map_err(|error| error.to_string())
    }
    fn discard(_: &mut LocalSolver) {}
}

#[tokio::test]
async fn the_slot_of_a_solver_that_timed_out_stays_taken() {
    let policies = [("tier-a", TIER_A), ("forbid-restricted", FORBID_RESTRICTED)];
    let configuration = configuration(&policies);
    let oracle = SymccOracle::new(CountingSleep, Duration::from_millis(300), 1);
    let selector = || vec![requirement("tier", "In", &["a"])];
    assert_eq!(
        decide(&configuration, &oracle, &list("ns", selector())).await,
        Decision::Deny
    );
    assert_eq!(HELD_ACQUIRES.load(std::sync::atomic::Ordering::SeqCst), 1);
    // the only slot is held by the solver that may still be running: the second read does not start another one
    assert_eq!(
        decide(&configuration, &oracle, &list("ns", selector())).await,
        Decision::Deny
    );
    assert_eq!(
        HELD_ACQUIRES.load(std::sync::atomic::Ordering::SeqCst),
        1,
        "a second solver was started while the first may still run"
    );
}

static DISCARDS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static ALTERNATING_ACQUIRES: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);

/// The first solver is cvc5 (answers at once), the second never answers; each is slow to be handed out.
struct Alternating(Duration);

impl SolverSource for Alternating {
    type Solver = LocalSolver;
    async fn acquire(&self) -> Result<LocalSolver, String> {
        tokio::time::sleep(self.0).await;
        if ALTERNATING_ACQUIRES.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 0 {
            LocalSolver::cvc5().map_err(|error| error.to_string())
        } else {
            LocalSolver::from_command(Command::new("sleep").args(["30"]))
                .map_err(|error| error.to_string())
        }
    }
    fn discard(_: &mut LocalSolver) {
        DISCARDS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    }
}

#[tokio::test]
async fn the_deadline_of_the_whole_answer_falls_inside_a_query_and_the_solver_is_discarded() {
    // T = 1 s, the answer's deadline is 2.5 s. The forbid query is answered at about 0.9 s; the permit query gets its solver at
    // about 1.9 s and hangs: the deadline (2.5 s) falls inside it, and the solver must be discarded, not dropped back into a pool
    let policies = [("tier-a", TIER_A), ("forbid-restricted", FORBID_RESTRICTED)];
    let configuration = configuration(&policies);
    let oracle = SymccOracle::new(
        Alternating(Duration::from_millis(900)),
        Duration::from_secs(1),
        4,
    );
    let started = std::time::Instant::now();
    let selector = vec![
        requirement("tier", "In", &["a"]),
        requirement("restricted", "DoesNotExist", &[]),
    ];
    let decision = decide(&configuration, &oracle, &list("ns", selector)).await;
    assert_eq!(
        decision,
        Decision::NoOpinion,
        "the forbid query held, the permit query got no answer"
    );
    assert!(
        started.elapsed() < Duration::from_millis(2800),
        "took {:?}",
        started.elapsed()
    );
    assert_eq!(
        DISCARDS.load(std::sync::atomic::Ordering::SeqCst),
        1,
        "the solver cut off by the deadline was not discarded"
    );
}

#[tokio::test]
async fn a_policy_that_does_not_compile_gives_no_answer_for_each_query() {
    // a selection that parses but is not well typed against the schema: the forbid query and the permit query cannot be compiled
    let ill_typed = Some(
        r#"permit (principal, action, resource) when { resource.nonexistent == 1 };"#.to_string(),
    );
    let both = configuration(&[("tier-a", TIER_A), ("forbid-restricted", FORBID_RESTRICTED)]);
    let mut open = open_read(&both, &list("ns", vec![requirement("tier", "In", &["a"])]));
    open.selection = ill_typed.clone();
    assert_eq!(
        oracle().await.answer(&both.schema, &open).await.0,
        QueryAnswer::NoAnswer,
        "the forbid query"
    );
    let only_permits = configuration(&[("tier-a", TIER_A)]);
    let mut open = open_read(
        &only_permits,
        &list("ns", vec![requirement("tier", "In", &["a"])]),
    );
    assert!(!open.forbid_open);
    open.selection = ill_typed;
    assert_eq!(
        oracle().await.answer(&only_permits.schema, &open).await,
        (QueryAnswer::Holds, QueryAnswer::NoAnswer),
        "the permit query"
    );
}

// ---- review 3: two permits that cover the selection together, the name tie, a solver cancelled from outside

#[tokio::test]
async fn two_permits_together_cover_the_selection() {
    let tier_b = TIER_A.replace(r#"== "a""#, r#"== "b""#);
    let configuration = configuration(&[("tier-a", TIER_A), ("tier-b", &tier_b)]);
    let oracle = oracle().await;
    assert_eq!(
        decide(
            &configuration,
            &oracle,
            &list("ns", vec![requirement("tier", "In", &["a", "b"])])
        )
        .await,
        Decision::Allow
    );
    assert_eq!(
        decide(
            &configuration,
            &oracle,
            &list("ns", vec![requirement("tier", "In", &["a", "b", "c"])])
        )
        .await,
        Decision::NoOpinion
    );
}

#[tokio::test]
async fn the_name_of_a_list_comes_from_the_field_selector_through_the_tie() {
    // no name on the request (a client that asks a SubjectAccessReview with a selector only): resource.name is tied to the object's
    let configuration = configuration(&[(
        "named-web",
        r#"permit (principal, action == k8s::Action::"list", resource is core::configmaps) when { resource has name && resource.name == "web" };"#,
    )]);
    let oracle = oracle().await;
    let mut web = list("ns", vec![]);
    web.field_selector = vec![requirement("metadata.name", "In", &["web"])];
    assert_eq!(decide(&configuration, &oracle, &web).await, Decision::Allow);
    let mut other = list("ns", vec![]);
    other.field_selector = vec![requirement("metadata.name", "In", &["web", "db"])];
    assert_eq!(
        decide(&configuration, &oracle, &other).await,
        Decision::NoOpinion
    );
}

static ERROR_DISCARDS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

struct ErroringCounting;

impl SolverSource for ErroringCounting {
    type Solver = LocalSolver;
    async fn acquire(&self) -> Result<LocalSolver, String> {
        LocalSolver::from_command(&mut Command::new("false")).map_err(|error| error.to_string())
    }
    fn discard(_: &mut LocalSolver) {
        ERROR_DISCARDS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    }
}

#[tokio::test]
async fn a_solver_that_answered_with_an_error_is_discarded() {
    let configuration =
        configuration(&[("tier-a", TIER_A), ("forbid-restricted", FORBID_RESTRICTED)]);
    let oracle = SymccOracle::new(ErroringCounting, Duration::from_secs(5), 2);
    assert_eq!(
        decide(
            &configuration,
            &oracle,
            &list("ns", vec![requirement("tier", "In", &["a"])])
        )
        .await,
        Decision::Deny
    );
    assert_eq!(ERROR_DISCARDS.load(std::sync::atomic::Ordering::SeqCst), 1);
}

static CANCEL_DISCARDS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

struct SleepingCounting;

impl SolverSource for SleepingCounting {
    type Solver = LocalSolver;
    async fn acquire(&self) -> Result<LocalSolver, String> {
        LocalSolver::from_command(Command::new("sleep").args(["30"]))
            .map_err(|error| error.to_string())
    }
    fn discard(_: &mut LocalSolver) {
        CANCEL_DISCARDS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    }
}

#[tokio::test]
async fn a_solver_cancelled_from_outside_in_the_middle_of_a_query_is_discarded() {
    // the caller drops the answer (a panic, a cancelled task) while cvc5 is solving: the solver must not go back to a pool
    let configuration =
        configuration(&[("tier-a", TIER_A), ("forbid-restricted", FORBID_RESTRICTED)]);
    let open = open_read(
        &configuration,
        &list("ns", vec![requirement("tier", "In", &["a"])]),
    );
    let oracle = SymccOracle::new(SleepingCounting, Duration::from_secs(30), 2);
    let cancelled = tokio::time::timeout(
        Duration::from_millis(400),
        oracle.answer(&configuration.schema, &open),
    )
    .await;
    assert!(cancelled.is_err(), "the answer was still running");
    assert_eq!(CANCEL_DISCARDS.load(std::sync::atomic::Ordering::SeqCst), 1);
}

#[tokio::test]
async fn contradictory_selectors_are_not_allowed_without_a_permit() {
    // the selection matches no object, so "the selection implies a permit" would hold with no permit at all
    let configuration = configuration(&[("forbid-restricted", FORBID_RESTRICTED)]);
    let oracle = oracle().await;
    let contradictory = vec![
        requirement("tier", "In", &["a"]),
        requirement("tier", "In", &["b"]),
    ];
    assert_ne!(
        decide(&configuration, &oracle, &list("ns", contradictory.clone())).await,
        Decision::Allow
    );
    // a permit that partial evaluation decided false is no open permit: still not allowed
    let with_false_permit = self::configuration(&[
        ("forbid-restricted", FORBID_RESTRICTED),
        (
            "permit-bob",
            r#"permit (principal is k8s::User, action == k8s::Action::"list", resource is core::configmaps) when { principal.username == "bob" };"#,
        ),
    ]);
    let open = open_read(&with_false_permit, &list("ns", contradictory.clone()));
    assert!(open.permits.is_empty(), "the false permit is left out");
    assert_ne!(
        decide(
            &with_false_permit,
            &oracle,
            &list("ns", contradictory.clone())
        )
        .await,
        Decision::Allow
    );
    let with_permit = self::configuration(&[("tier-a", TIER_A)]);
    // a permit exists, and the selection is empty: judged as before (the solver says every object of the empty set is allowed)
    assert_eq!(
        decide(&with_permit, &oracle, &list("ns", contradictory)).await,
        Decision::Allow
    );
    // a name that contradicts the field selector
    let mut named = list("ns", vec![]);
    named.name = "x".into();
    named.field_selector = vec![requirement("metadata.name", "In", &["y"])];
    assert_ne!(
        decide(&configuration, &oracle, &named).await,
        Decision::Allow
    );
}

#[test]
fn dropping_an_unfinished_answer_outside_a_runtime_does_not_panic() {
    // The guard of a running query is dropped by a plain thread after the runtime is gone. With the real `PoolSource` the
    // solver is a `PooledSolver`, whose drop calls `tokio::spawn` (solver_pool.rs:305) and panics without a runtime; a
    // `LocalSolver` does not, so only this source exercises the fix. The timeout points are all before cvc5 answers
    // (a solver is held by then); `assert!(pending)` fails the test if one is not.
    for millis in [2u64, 5, 10] {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let configuration = Box::leak(Box::new(configuration(&[
            ("tier-a", TIER_A),
            ("forbid-restricted", FORBID_RESTRICTED),
        ])));
        let open = Box::leak(Box::new(open_read(
            configuration,
            &list("ns", vec![requirement("tier", "In", &["a"])]),
        )));
        let schema = &configuration.schema;
        let oracle = Box::leak(Box::new(runtime.block_on(oracle())));
        let mut answer = Box::pin(oracle.answer(schema, open));
        let pending = runtime.block_on(async {
            tokio::time::timeout(Duration::from_millis(millis), &mut answer)
                .await
                .is_err()
        });
        assert!(
            pending,
            "the answer finished within {millis} ms: no solver was held"
        );
        drop(runtime);
        let dropped = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| drop(answer)));
        assert!(
            dropped.is_ok(),
            "dropping the answer outside a runtime panicked ({millis} ms)"
        );
    }
}
