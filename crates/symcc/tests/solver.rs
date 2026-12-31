//! The read decision through the engine with the real solver (cvc5 through `PoolSource`) and with solvers that
//! fail. Needs cvc5 at the version the repository tests with (`CVC5`, or `cvc5` on `PATH`).
//!
//! The schema is `simple.cedarschema` here (the schema of the old fixture `tests/testfiles/simple`) with `name` and `namespace` in the object metadata, so that the
//! tie of a read's name and namespace to its objects can be seen.

use std::collections::{BTreeMap, HashSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use cedar_policy_symcc::solver::LocalSolver;
use kca_core::cedar_adapter::{PolicySet, Schema, SchemaFormat};
use kca_core::cedar_authorizer::CedarKubeAuthorizer;
use kca_core::k8s_authorizer::{
    Attributes, Decision, KubernetesAuthorizer, RequestType, ResourceAttributes, Selector,
    SelectorPredicate, UserInfo, Verb,
};
use kca_core::selector::QueryAnswer;
use kca_symcc::{
    cvc5, PoolConfig, PoolSource, Question, SelectorChecker, SolverSource, SymccOracle,
};
use tokio::process::Command;

fn schema() -> Schema {
    let text = include_str!("simple.cedarschema").replace(
        r#"    "uid"?: __cedar::String
  };"#,
        r#"    "uid"?: __cedar::String,
    "name"?: __cedar::String,
    "namespace"?: __cedar::String
  };"#,
    );
    assert!(text.contains(r#""namespace"?: __cedar::String"#));
    Schema::parse(&text, SchemaFormat::Cedar).unwrap()
}

fn authorizer<Source: SolverSource>(
    policies: &[&str],
    oracle: SymccOracle<Source>,
) -> CedarKubeAuthorizer<SelectorChecker<Source>> {
    let policies = PolicySet::from_str(&policies.join("\n"), Arc::new(schema())).unwrap();
    CedarKubeAuthorizer::new(policies, SelectorChecker::new(oracle))
}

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

fn requirement(key: &str, op: &str, values: &[&str]) -> Selector {
    let values: HashSet<String> = values.iter().map(|v| v.to_string()).collect();
    Selector {
        key: key.to_string(),
        op: match op {
            "In" => SelectorPredicate::In(values),
            "NotIn" => SelectorPredicate::NotIn(values),
            "Exists" => SelectorPredicate::Exists,
            _ => SelectorPredicate::NotExists,
        },
    }
}

/// A `verb` of the secrets of `namespace` ("" is every namespace) by alice, with the label and field requirements.
fn read(verb: Verb, namespace: &str, labels: Vec<Selector>, fields: Vec<Selector>) -> Attributes {
    Attributes {
        user: UserInfo {
            name: "alice".to_string(),
            uid: None,
            groups: HashSet::from(["system:authenticated".to_string()]),
            extra: BTreeMap::new(),
        },
        verb,
        request_type: RequestType::Resource(ResourceAttributes {
            namespace: namespace.parse().unwrap(),
            resource: "secrets".parse().unwrap(),
            name: "".parse().unwrap(),
            api_group: "".parse().unwrap(),
            api_version: "v1".parse().unwrap(),
            field_selector: (!fields.is_empty()).then_some(fields),
            label_selector: (!labels.is_empty()).then_some(labels),
        }),
    }
}

fn list(namespace: &str, labels: Vec<Selector>) -> Attributes {
    read(Verb::List, namespace, labels, vec![])
}

/// The answer of the engine: `Allow`, `NoOpinion`, or `Error` (HTTP 500 at the webhook).
async fn decide<Source: SolverSource>(
    authorizer: &CedarKubeAuthorizer<SelectorChecker<Source>>,
    attributes: Attributes,
) -> &'static str {
    // a regression that makes a step wait for ever is a failed test, not a hung suite
    let answer = tokio::time::timeout(
        Duration::from_secs(90),
        authorizer.is_authorized(attributes),
    )
    .await
    .expect("the engine answers within 90 s");
    match answer {
        Ok(response) => match response.decision {
            Decision::Allow => "Allow",
            Decision::NoOpinion => "NoOpinion",
            other => panic!("a read answered {other:?}"),
        },
        Err(_) => "Error",
    }
}

const TIER_A: &str = r#"permit (principal is k8s::User, action == k8s::Action::"list", resource is core::secrets) when {
  resource has stored.metadata.labels && resource.stored.metadata.labels.hasTag("tier") &&
  resource.stored.metadata.labels.getTag("tier") == "a"
};"#;

const TIER_B: &str = r#"permit (principal is k8s::User, action == k8s::Action::"list", resource is core::secrets) when {
  resource has stored.metadata.labels && resource.stored.metadata.labels.hasTag("tier") &&
  resource.stored.metadata.labels.getTag("tier") == "b"
};"#;

const FORBID_RESTRICTED: &str = r#"forbid (principal is k8s::User, action == k8s::Action::"list", resource is core::secrets) when {
  resource has stored.metadata.labels && resource.stored.metadata.labels.hasTag("restricted") &&
  resource.stored.metadata.labels.getTag("restricted") == "yes"
};"#;

const FORBID_SECRET_X: &str = r#"forbid (principal is k8s::User, action == k8s::Action::"list", resource is core::secrets) when {
  resource.name == "x"
};"#;

const PERMIT_LIST: &str =
    r#"permit (principal is k8s::User, action == k8s::Action::"list", resource is core::secrets);"#;

// ---- subset holds, subset fails by one object, forbid overlap

#[tokio::test]
async fn subset_holds_every_selected_object_is_allowed() {
    let authorizer = authorizer(&[TIER_A], oracle().await);
    let selector = vec![requirement("tier", "In", &["a"])];
    assert_eq!(decide(&authorizer, list("ns", selector)).await, "Allow");
}

/// A read that no forbid applies to and that some permit allows for some selected objects but not all: the selection
/// is not all allowed. One that no permit allows for any selected object: no allow policy matched. Neither names a
/// forbid.
#[tokio::test]
async fn the_reason_of_a_read_says_whether_a_permit_holds_for_some_selected_object() {
    let reason = |policies: &'static [&'static str], tiers: &'static [&'static str]| async move {
        let response = authorizer(policies, oracle().await)
            .is_authorized(list("ns", vec![requirement("tier", "In", tiers)]))
            .await
            .unwrap();
        assert_eq!(response.decision, Decision::NoOpinion);
        response.reason.to_string()
    };
    assert_eq!(
        reason(&[TIER_A], &["a", "b"]).await,
        "action list: the selectors also select objects that the policies do not allow"
    );
    assert_eq!(
        reason(&[TIER_A], &["b"]).await,
        "no allow policy matched action list"
    );
    assert!(reason(&[PERMIT_LIST, FORBID_RESTRICTED], &["a", "b"])
        .await
        .contains("the selectors also select objects that the policies do not allow"));
}

#[tokio::test]
async fn subset_fails_by_one_object_is_no_opinion() {
    let authorizer = authorizer(&[TIER_A], oracle().await);
    // tier "b" objects are selected too and no permit covers them
    let selector = vec![requirement("tier", "In", &["a", "b"])];
    assert_eq!(decide(&authorizer, list("ns", selector)).await, "NoOpinion");
}

#[tokio::test]
async fn a_forbid_that_may_apply_to_a_selected_object_is_no_opinion() {
    let authorizer = authorizer(&[TIER_A, FORBID_RESTRICTED], oracle().await);
    // objects of tier a with restricted=yes are selected: the forbid overlaps the selection
    let selector = vec![requirement("tier", "In", &["a"])];
    assert_eq!(decide(&authorizer, list("ns", selector)).await, "NoOpinion");
}

#[tokio::test]
async fn a_selector_that_excludes_the_forbid_removes_the_overlap() {
    let authorizer = authorizer(&[TIER_A, FORBID_RESTRICTED], oracle().await);
    for (excluding, want) in [
        (requirement("restricted", "DoesNotExist", &[]), "Allow"),
        (requirement("restricted", "NotIn", &["yes"]), "Allow"),
        (requirement("restricted", "In", &["no"]), "Allow"),
        // a selector that still admits restricted=yes does not
        (requirement("restricted", "NotIn", &["no"]), "NoOpinion"),
    ] {
        let selector = vec![requirement("tier", "In", &["a"]), excluding];
        assert_eq!(decide(&authorizer, list("ns", selector)).await, want);
    }
}

#[tokio::test]
async fn no_selector_means_the_policies_must_allow_everything_in_scope() {
    let authorizer = authorizer(&[TIER_A], oracle().await);
    assert_eq!(decide(&authorizer, list("ns", vec![])).await, "NoOpinion");
    let everything = authorizer_with_everything().await;
    assert_eq!(decide(&everything, list("ns", vec![])).await, "Allow");
}

async fn authorizer_with_everything() -> CedarKubeAuthorizer<SelectorChecker<Arc<PoolSource>>> {
    authorizer(&[PERMIT_LIST], oracle().await)
}

#[tokio::test]
async fn label_selector_semantics_follow_go() {
    // permits the objects without the label "tier", or of tier a
    let not_b = r#"permit (principal is k8s::User, action == k8s::Action::"list", resource is core::secrets) when {
  resource has stored.metadata && !(resource.stored.metadata has labels && resource.stored.metadata.labels.hasTag("tier") &&
  resource.stored.metadata.labels.getTag("tier") == "b")
};"#;
    let authorizer = authorizer(&[not_b], oracle().await);
    for (selector, want) in [
        // NotIn also selects the objects without the key: none of them is of tier b
        (requirement("tier", "NotIn", &["b"]), "Allow"),
        (requirement("tier", "DoesNotExist", &[]), "Allow"),
        (requirement("tier", "In", &["a", "c"]), "Allow"),
        (requirement("tier", "Exists", &[]), "NoOpinion"),
        (requirement("tier", "NotIn", &["a"]), "NoOpinion"),
    ] {
        assert_eq!(decide(&authorizer, list("ns", vec![selector])).await, want);
    }
}

// ---- the scope ties

#[tokio::test]
async fn a_field_selector_on_the_name_scopes_the_objects() {
    let authorizer = authorizer(&[PERMIT_LIST, FORBID_SECRET_X], oracle().await);
    let by_name = |op, values: &[&str]| {
        read(
            Verb::List,
            "ns",
            vec![],
            vec![requirement("metadata.name", op, values)],
        )
    };
    assert_eq!(decide(&authorizer, by_name("NotIn", &["x"])).await, "Allow");
    assert_eq!(
        decide(&authorizer, by_name("NotIn", &["y"])).await,
        "NoOpinion"
    );
    assert_eq!(decide(&authorizer, list("ns", vec![])).await, "NoOpinion");
}

/// The name of the objects of a list is the name of the resource: a policy on the object's metadata name decides by
/// the field selector on `metadata.name`.
#[tokio::test]
async fn the_name_of_a_list_comes_from_the_field_selector_through_the_tie() {
    let by_object_name = r#"permit (principal is k8s::User, action == k8s::Action::"list", resource is core::secrets) when {
  resource has stored.metadata.name && resource.stored.metadata.name == "s1"
};"#;
    let authorizer = authorizer(&[by_object_name], oracle().await);
    let by_name = |values: &[&str]| {
        read(
            Verb::List,
            "ns",
            vec![],
            vec![requirement("metadata.name", "In", values)],
        )
    };
    assert_eq!(decide(&authorizer, by_name(&["s1"])).await, "Allow");
    assert_eq!(
        decide(&authorizer, by_name(&["s1", "s2"])).await,
        "NoOpinion"
    );
}

/// A get is a read: decided from the object of its name.
#[tokio::test]
async fn a_get_is_decided_from_the_object_of_its_name() {
    let by_object_name = r#"permit (principal is k8s::User, action == k8s::Action::"get", resource is core::secrets) when {
  resource has stored.metadata.name && resource.stored.metadata.name == "s1"
};"#;
    let authorizer = authorizer(&[by_object_name], oracle().await);
    let get = |name: &str| {
        let mut attributes = read(Verb::Get, "ns", vec![], vec![]);
        let RequestType::Resource(resource) = &mut attributes.request_type else {
            unreachable!()
        };
        resource.name = name.parse().unwrap();
        attributes
    };
    assert_eq!(decide(&authorizer, get("s1")).await, "Allow");
    assert_eq!(decide(&authorizer, get("s2")).await, "NoOpinion");
}

/// A list in any version is still narrowed by its labels, which are in the metadata beside the versions.
#[tokio::test]
async fn a_list_in_any_version_is_narrowed_by_its_labels() {
    let authorizer = authorizer(&[TIER_A], oracle().await);
    let any = |labels| {
        let mut attributes = list("ns", labels);
        let RequestType::Resource(resource) = &mut attributes.request_type else {
            unreachable!()
        };
        resource.api_version = "*".parse().unwrap();
        attributes
    };
    assert_eq!(
        decide(&authorizer, any(vec![requirement("tier", "In", &["a"])])).await,
        "Allow"
    );
    assert_eq!(decide(&authorizer, any(vec![])).await, "NoOpinion");
}

/// A list in any version may return its objects in v1, so a forbid on a typed field of v1 keeps it from Allow there as
/// in v1, with a permit on the labels and with a permit without a condition. A forbid on the labels applies in both.
/// The typed version may also be absent: the object may be returned in a version the schema does not declare.
#[tokio::test]
async fn a_forbid_on_a_typed_field_applies_to_a_list_in_any_version() {
    let forbid_tls = r#"forbid (principal is k8s::User, action == k8s::Action::"list", resource is core::secrets) when {
  resource has stored.v1 && resource.stored.v1.type == "kubernetes.io/tls"
};"#;
    let in_version = |version: &str| {
        let mut attributes = list("ns", vec![requirement("tier", "In", &["a"])]);
        let RequestType::Resource(resource) = &mut attributes.request_type else {
            unreachable!()
        };
        resource.api_version = version.parse().unwrap();
        attributes
    };
    // (the first two were Allow in any version while its stored object had no typed version)
    for policies in [
        &[TIER_A, forbid_tls][..],
        &[PERMIT_LIST, forbid_tls][..],
        &[PERMIT_LIST, FORBID_RESTRICTED][..],
    ] {
        let authorizer = authorizer(policies, oracle().await);
        for version in ["v1", "*"] {
            assert_eq!(
                decide(&authorizer, in_version(version)).await,
                "NoOpinion",
                "{policies:?} in {version}"
            );
        }
    }
    // the object may be returned in another version than v1: a permit that needs v1 allows the read in v1 only
    let in_v1 = r#"permit (principal is k8s::User, action == k8s::Action::"list", resource is core::secrets) when {
  resource has stored.v1
};"#;
    let authorizer = authorizer(&[in_v1], oracle().await);
    assert_eq!(decide(&authorizer, in_version("v1")).await, "Allow");
    assert_eq!(decide(&authorizer, in_version("*")).await, "NoOpinion");
}

/// A requirement the schema cannot express (an undeclared field) is left out: the read is judged as the broader one,
/// and is answered.
#[tokio::test]
async fn a_requirement_that_cannot_be_expressed_is_dropped_and_the_read_judged_as_broader() {
    let authorizer = authorizer(&[TIER_A], oracle().await);
    let undeclared = vec![requirement("spec.undeclared", "In", &["x"])];
    let tier_a = vec![requirement("tier", "In", &["a"])];
    assert_eq!(
        decide(&authorizer, read(Verb::List, "ns", tier_a, undeclared)).await,
        "Allow"
    );
    let undeclared = vec![requirement("spec.undeclared", "In", &["x"])];
    assert_eq!(
        decide(&authorizer, read(Verb::List, "ns", vec![], undeclared)).await,
        "NoOpinion"
    );
}

#[tokio::test]
async fn two_permits_together_cover_the_selection() {
    let authorizer = authorizer(&[TIER_A, TIER_B], oracle().await);
    let both = vec![requirement("tier", "In", &["a", "b"])];
    assert_eq!(decide(&authorizer, list("ns", both)).await, "Allow");
    let three = vec![requirement("tier", "In", &["a", "b", "c"])];
    assert_eq!(decide(&authorizer, list("ns", three)).await, "NoOpinion");
}

#[tokio::test]
async fn every_open_forbid_counts_not_only_the_first() {
    let authorizer = authorizer(
        &[PERMIT_LIST, FORBID_SECRET_X, FORBID_RESTRICTED],
        oracle().await,
    );
    let not_x = || requirement("metadata.name", "NotIn", &["x"]);
    let not_restricted = vec![requirement("restricted", "DoesNotExist", &[])];
    assert_eq!(
        decide(
            &authorizer,
            read(Verb::List, "ns", not_restricted, vec![not_x()])
        )
        .await,
        "Allow"
    );
    // each forbid alone keeps the read from Allow: the first and the last of the two in the order of their ids
    assert_eq!(
        decide(&authorizer, read(Verb::List, "ns", vec![], vec![not_x()])).await,
        "NoOpinion"
    );
    let not_restricted = vec![requirement("restricted", "DoesNotExist", &[])];
    assert_eq!(
        decide(&authorizer, read(Verb::List, "ns", not_restricted, vec![])).await,
        "NoOpinion"
    );
}

// ---- the solver fails: never Allow, an error of the request (HTTP 500)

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
    policies: &[&str],
    labels: Vec<Selector>,
) -> &'static str {
    let authorizer = authorizer(
        policies,
        SymccOracle::new(source, Duration::from_millis(500), 2),
    );
    decide(&authorizer, list("ns", labels)).await
}

#[tokio::test]
async fn a_read_with_a_forbid_open_is_an_error_when_the_solver_fails_never_allowed() {
    let policies = [TIER_A, FORBID_RESTRICTED];
    let selector = || {
        vec![
            requirement("tier", "In", &["a"]),
            requirement("restricted", "DoesNotExist", &[]),
        ]
    };
    // with a working solver this read is Allow: so each failure below changes the answer
    assert_eq!(
        decide(
            &authorizer(&policies, oracle().await),
            list("ns", selector())
        )
        .await,
        "Allow"
    );
    assert_eq!(
        failing(Unavailable, &policies, selector()).await,
        "Error",
        "no solver"
    );
    assert_eq!(
        failing(CommandSource("false", &[]), &policies, selector()).await,
        "Error",
        "the solver errors"
    );
    assert_eq!(
        failing(CommandSource("sleep", &["30"]), &policies, selector()).await,
        "Error",
        "the solver times out"
    );
    assert_eq!(
        failing(Exhausted, &policies, selector()).await,
        "Error",
        "the pool has no free solver"
    );
}

#[tokio::test]
async fn a_read_with_only_permits_open_is_an_error_when_the_solver_fails_never_allowed() {
    let policies = [TIER_A];
    let selector = || vec![requirement("tier", "In", &["a"])];
    assert_eq!(
        decide(
            &authorizer(&policies, oracle().await),
            list("ns", selector())
        )
        .await,
        "Allow"
    );
    assert_eq!(
        failing(Unavailable, &policies, selector()).await,
        "Error",
        "no solver"
    );
    assert_eq!(
        failing(CommandSource("false", &[]), &policies, selector()).await,
        "Error",
        "the solver errors"
    );
    assert_eq!(
        failing(CommandSource("sleep", &["30"]), &policies, selector()).await,
        "Error",
        "the solver times out"
    );
    assert_eq!(
        failing(Exhausted, &policies, selector()).await,
        "Error",
        "the pool has no free solver"
    );
}

/// One solver in the pool: the first read times out and discards it; the next read gets a fresh solver and its own
/// answer, not the late verdict of the first.
#[tokio::test]
async fn a_timeout_leaves_no_stale_verdict_for_the_next_read() {
    cvc5::require_cvc5();
    let source = Arc::new(
        PoolSource::new(PoolConfig {
            min_solvers: 1,
            max_solvers: 1,
        })
        .await
        .unwrap(),
    );
    let impatient = authorizer(
        &[TIER_A],
        SymccOracle::new(source.clone(), Duration::from_nanos(1), 4),
    );
    assert_eq!(
        decide(
            &impatient,
            list("ns", vec![requirement("tier", "In", &["a"])])
        )
        .await,
        "Error"
    );
    let patient = authorizer(
        &[TIER_A],
        SymccOracle::new(source, Duration::from_secs(30), 4),
    );
    assert_eq!(
        decide(
            &patient,
            list("ns", vec![requirement("tier", "In", &["a", "b"])])
        )
        .await,
        "NoOpinion"
    );
    assert_eq!(
        decide(
            &patient,
            list("ns", vec![requirement("tier", "In", &["a"])])
        )
        .await,
        "Allow"
    );
}

/// Counts the solvers it starts; each `sleep`s and never answers.
struct CountingSleep(Arc<AtomicUsize>);

impl SolverSource for CountingSleep {
    type Solver = LocalSolver;
    async fn acquire(&self) -> Result<LocalSolver, String> {
        self.0.fetch_add(1, Ordering::SeqCst);
        LocalSolver::from_command(Command::new("sleep").args(["30"]))
            .map_err(|error| error.to_string())
    }
    fn discard(_: &mut LocalSolver) {}
}

/// A solver that timed out is discarded (the pool kills it) and its slot is free at once: the next read gets the slot,
/// starts a solver of its own, and gives no answer within its own deadline.
#[tokio::test]
async fn the_slot_of_a_solver_that_timed_out_is_free_at_once() {
    let started = Arc::new(AtomicUsize::new(0));
    let authorizer = authorizer(
        &[TIER_A],
        SymccOracle::new(
            CountingSleep(started.clone()),
            Duration::from_millis(200),
            1,
        ),
    );
    let selector = || vec![requirement("tier", "In", &["a"])];
    assert_eq!(decide(&authorizer, list("ns", selector())).await, "Error");
    let start = Instant::now();
    assert_eq!(decide(&authorizer, list("ns", selector())).await, "Error");
    assert!(
        start.elapsed() < Duration::from_secs(5),
        "{:?}",
        start.elapsed()
    );
    assert_eq!(
        started.load(Ordering::SeqCst),
        2,
        "the second read did not get the slot"
    );
}

/// Counts the solvers it starts; each is `false`, which errors at once.
struct ErroringCounting(Arc<AtomicUsize>);

impl SolverSource for ErroringCounting {
    type Solver = LocalSolver;
    async fn acquire(&self) -> Result<LocalSolver, String> {
        self.0.fetch_add(1, Ordering::SeqCst);
        LocalSolver::from_command(&mut Command::new("false")).map_err(|error| error.to_string())
    }
    fn discard(_: &mut LocalSolver) {}
}

/// A solver that answered with an error is not running: its slot is free for the next read at once. (Each read asks
/// twice: the query is asked once more on another solver after an error.)
#[tokio::test]
async fn a_solver_that_errors_does_not_keep_its_slot() {
    let started = Arc::new(AtomicUsize::new(0));
    let authorizer = authorizer(
        &[TIER_A],
        SymccOracle::new(ErroringCounting(started.clone()), Duration::from_secs(5), 1),
    );
    for _ in 0..3 {
        assert_eq!(
            decide(
                &authorizer,
                list("ns", vec![requirement("tier", "In", &["a"])])
            )
            .await,
            "Error"
        );
    }
    assert_eq!(started.load(Ordering::SeqCst), 6);
}

static ERROR_DISCARDS: AtomicUsize = AtomicUsize::new(0);

/// Each solver is `false`, which errors at once; counts the discards.
struct ErroringDiscards;

impl SolverSource for ErroringDiscards {
    type Solver = LocalSolver;
    async fn acquire(&self) -> Result<LocalSolver, String> {
        LocalSolver::from_command(&mut Command::new("false")).map_err(|error| error.to_string())
    }
    fn discard(_: &mut LocalSolver) {
        ERROR_DISCARDS.fetch_add(1, Ordering::SeqCst);
    }
}

/// A solver that answered with an error is discarded, not given back: the first and the one the query is asked again
/// on.
#[tokio::test]
async fn a_solver_that_answered_with_an_error_is_discarded() {
    let authorizer = authorizer(
        &[TIER_A, FORBID_RESTRICTED],
        SymccOracle::new(ErroringDiscards, Duration::from_secs(5), 2),
    );
    assert_eq!(
        decide(
            &authorizer,
            list("ns", vec![requirement("tier", "In", &["a"])])
        )
        .await,
        "Error"
    );
    assert_eq!(ERROR_DISCARDS.load(Ordering::SeqCst), 2);
}

/// The first solver errors at once (a pooled cvc5 past its time limit); the others are cvc5.
struct FirstFails(Arc<AtomicUsize>);

impl SolverSource for FirstFails {
    type Solver = LocalSolver;
    async fn acquire(&self) -> Result<LocalSolver, String> {
        let solver = match self.0.fetch_add(1, Ordering::SeqCst) {
            0 => LocalSolver::from_command(&mut Command::new("false")),
            _ => LocalSolver::cvc5(),
        };
        solver.map_err(|error| error.to_string())
    }
    fn discard(_: &mut LocalSolver) {}
}

/// A solver that errors before it answers is replaced, and the read is answered on the next one within its deadline.
#[tokio::test]
async fn a_read_whose_first_solver_fails_is_answered_on_another() {
    cvc5::require_cvc5();
    for policies in [&[TIER_A][..], &[TIER_A, FORBID_RESTRICTED][..]] {
        let started = Arc::new(AtomicUsize::new(0));
        let authorizer = authorizer(
            policies,
            SymccOracle::new(FirstFails(started.clone()), Duration::from_secs(30), 4),
        );
        let selector = vec![
            requirement("tier", "In", &["a"]),
            requirement("restricted", "DoesNotExist", &[]),
        ];
        assert_eq!(
            decide(&authorizer, list("ns", selector)).await,
            "Allow",
            "{policies:?}"
        );
        assert!(started.load(Ordering::SeqCst) >= 2);
    }
}

static ALTERNATING_ACQUIRES: AtomicUsize = AtomicUsize::new(0);
static ALTERNATING_DISCARDS: AtomicUsize = AtomicUsize::new(0);

/// The first solver is cvc5 (answers at once), the others never answer; each is slow to be handed out.
struct Alternating(Duration);

impl SolverSource for Alternating {
    type Solver = LocalSolver;
    async fn acquire(&self) -> Result<LocalSolver, String> {
        tokio::time::sleep(self.0).await;
        let solver = match ALTERNATING_ACQUIRES.fetch_add(1, Ordering::SeqCst) {
            0 => LocalSolver::cvc5(),
            _ => LocalSolver::from_command(Command::new("sleep").args(["30"])),
        };
        solver.map_err(|error| error.to_string())
    }
    fn discard(_: &mut LocalSolver) {
        ALTERNATING_DISCARDS.fetch_add(1, Ordering::SeqCst);
    }
}

/// The query timeout is 2 s and the whole answer's deadline 4.5 s. The forbid query is answered at about 1.6 s; the
/// permit query gets its solver at about 3.2 s and hangs: the whole deadline falls inside it, before its own 2 s are
/// up (5.2 s), and the solver is discarded, not given back.
#[tokio::test]
async fn the_deadline_of_the_whole_answer_falls_inside_a_query_and_the_solver_is_discarded() {
    cvc5::require_cvc5();
    let authorizer = authorizer(
        &[TIER_A, FORBID_RESTRICTED],
        SymccOracle::new(
            Alternating(Duration::from_millis(1600)),
            Duration::from_secs(2),
            4,
        ),
    );
    let selector = vec![
        requirement("tier", "In", &["a"]),
        requirement("restricted", "DoesNotExist", &[]),
    ];
    let start = Instant::now();
    assert_eq!(decide(&authorizer, list("ns", selector)).await, "Error");
    assert!(
        start.elapsed() < Duration::from_millis(4850),
        "{:?}",
        start.elapsed()
    );
    assert_eq!(ALTERNATING_DISCARDS.load(Ordering::SeqCst), 1);
}

/// The questions share one deadline: a read against solvers that never answer ends within twice the query timeout
/// and half a second.
#[tokio::test]
async fn the_whole_answer_has_one_deadline() {
    let authorizer = authorizer(
        &[TIER_A, FORBID_RESTRICTED],
        SymccOracle::new(
            CommandSource("sleep", &["30"]),
            Duration::from_millis(500),
            4,
        ),
    );
    let start = Instant::now();
    assert_eq!(
        decide(
            &authorizer,
            list("ns", vec![requirement("tier", "In", &["a"])])
        )
        .await,
        "Error"
    );
    assert!(
        start.elapsed() < Duration::from_millis(1500) + Duration::from_millis(500),
        "{:?}",
        start.elapsed()
    );
}

// ---- the oracle alone

fn question(forbids: &[&str], permits: &[&str], selection: &str) -> Question {
    let policy = |id: &str, text: &str| {
        cedar_policy::Policy::parse(Some(cedar_policy::PolicyId::new(id)), text).unwrap()
    };
    let condition = |text: &str| format!("permit (principal, action, resource) when {{ {text} }};");
    let resource = "resource has stored.metadata && ";
    Question {
        env: cedar_policy::RequestEnv::new(
            "k8s::User".parse().unwrap(),
            r#"k8s::Action::"list""#.parse().unwrap(),
            "core::secrets".parse().unwrap(),
        ),
        selection: policy("selection", &condition(&format!("{resource}{selection}"))),
        forbids: forbids.iter().map(|f| policy("f", &condition(f))).collect(),
        permits: permits.iter().map(|p| policy("p", &condition(p))).collect(),
    }
}

/// Contradictory selectors select no object: without a permit that is not false, nothing allows the read, rather than
/// a vacuous Allow.
#[tokio::test]
async fn contradictory_selectors_are_not_allowed_without_a_permit() {
    let oracle = oracle().await;
    let schema = schema();
    let empty = r#"resource.name == "a" && resource.name == "b""#;
    assert_eq!(
        oracle
            .answer(schema.as_ref(), &question(&[], &[], empty))
            .await,
        (QueryAnswer::Holds, QueryAnswer::Never)
    );
    assert_eq!(
        oracle
            .answer(schema.as_ref(), &question(&[], &["true"], empty))
            .await,
        (QueryAnswer::Holds, QueryAnswer::Holds)
    );
}

/// A permit question that fails says whether a permit holds for some selected object (`Fails`) or for none (`Never`).
#[tokio::test]
async fn a_failing_permit_question_tells_some_from_none() {
    let oracle = oracle().await;
    let schema = schema();
    let a = r#"resource.name == "a""#;
    let a_or_b = r#"resource.name == "a" || resource.name == "b""#;
    let c = r#"resource.name == "c""#;
    assert_eq!(
        oracle
            .answer(schema.as_ref(), &question(&[], &[a], a_or_b))
            .await,
        (QueryAnswer::Holds, QueryAnswer::Fails)
    );
    assert_eq!(
        oracle
            .answer(schema.as_ref(), &question(&[], &[c], a_or_b))
            .await,
        (QueryAnswer::Holds, QueryAnswer::Never)
    );
}

static THIRD_ACQUIRES: AtomicUsize = AtomicUsize::new(0);

/// cvc5 for the first query; no solver for any after it.
struct NoThirdSolver;

impl SolverSource for NoThirdSolver {
    type Solver = LocalSolver;
    async fn acquire(&self) -> Result<LocalSolver, String> {
        match THIRD_ACQUIRES.fetch_add(1, Ordering::SeqCst) {
            0 => LocalSolver::cvc5().map_err(|error| error.to_string()),
            _ => Err("no solver".to_string()),
        }
    }
    fn discard(_: &mut LocalSolver) {}
}

/// The third query only picks the reason: without an answer to it, a read whose permit question failed is NoOpinion
/// with the reason that the selection is not all allowed, never an error, even where no permit holds for any
/// selected object.
#[tokio::test]
async fn no_answer_to_the_third_query_keeps_the_decision_and_the_weaker_reason() {
    cvc5::require_cvc5();
    let authorizer = authorizer(
        &[TIER_A],
        SymccOracle::new(NoThirdSolver, Duration::from_secs(30), 4),
    );
    let response = authorizer
        .is_authorized(list("ns", vec![requirement("tier", "In", &["b"])]))
        .await
        .unwrap();
    assert_eq!(response.decision, Decision::NoOpinion);
    assert_eq!(
        response.reason.to_string(),
        "action list: the selectors also select objects that the policies do not allow"
    );
    // no forbid is left, so the forbid question takes no solver: the permit query had the first, the third none
    assert_eq!(THIRD_ACQUIRES.load(Ordering::SeqCst), 2);
}

/// A permit that errors on an object does not allow it, but takes nothing from another permit that does.
#[tokio::test]
async fn a_permit_that_errors_takes_nothing_from_the_permit_that_allows() {
    let oracle = oracle().await;
    let schema = schema();
    // well typed, and an error on every object (an overflow)
    let erroring = r#"9223372036854775807 + 1 > 0"#;
    let answer = oracle
        .answer(
            schema.as_ref(),
            &question(
                &[],
                &[erroring, r#"resource.name == "a""#],
                r#"resource.name == "a""#,
            ),
        )
        .await;
    assert_eq!(answer, (QueryAnswer::Holds, QueryAnswer::Holds));
}

/// A forbid that errors on a selected object counts as applying (Kubernetes fails closed).
#[tokio::test]
async fn a_forbid_that_errors_on_a_selected_object_fails_the_forbid_question() {
    let oracle = oracle().await;
    let schema = schema();
    // well typed, and an error on every object (an overflow)
    let erroring = r#"9223372036854775807 + 1 > 0"#;
    let answer = oracle
        .answer(schema.as_ref(), &question(&[erroring], &["true"], "true"))
        .await;
    assert_eq!(answer.0, QueryAnswer::Fails);
}

/// A policy that does not compile against the schema gives no answer for each question it is in.
#[tokio::test]
async fn a_policy_that_does_not_compile_gives_no_answer_for_each_query() {
    let oracle = oracle().await;
    let schema = schema();
    let undeclared = r#"resource.undeclared == "x""#;
    assert_eq!(
        oracle
            .answer(schema.as_ref(), &question(&[undeclared], &["true"], "true"))
            .await,
        (QueryAnswer::NoAnswer, QueryAnswer::NoAnswer)
    );
    assert_eq!(
        oracle
            .answer(schema.as_ref(), &question(&[], &[undeclared], "true"))
            .await,
        (QueryAnswer::Holds, QueryAnswer::NoAnswer)
    );
}

/// An answer dropped outside a runtime (as the runtime shuts down) leaks its solver and slot instead of panicking.
#[test]
fn dropping_an_unfinished_answer_outside_a_runtime_does_not_panic() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let oracle = SymccOracle::new(CommandSource("sleep", &["30"]), Duration::from_secs(30), 1);
    let schema = schema();
    let q = question(&[], &["true"], "true");
    let mut answer = Box::pin(oracle.answer(schema.as_ref(), &q));
    runtime.block_on(async {
        // start the query, then stop polling it
        let _ = tokio::time::timeout(Duration::from_millis(300), &mut answer).await;
    });
    drop(runtime);
    drop(answer);
}
