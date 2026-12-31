//! The solver side of a read: the questions about the objects a read can return.
//!
//! A read whose decision partial evaluation left open is judged by asking SymCC, in the request environment of the
//! read and over every schema-valid object:
//!
//! * **Q-forbid**: for every object the selection policy matches, every `forbid` residual evaluates to exactly
//!   `false` (no `forbid` is true **or errors**: Kubernetes semantics). The query is the single-policy check
//!   `check_always_matches` of `permit(principal, action, resource) when { !(sel && (f_1 || f_2 ...)) }`, which
//!   holds on an object iff `sel && F` is exactly `false`: an error of a `forbid` on a selected object makes it fail.
//! * **Q-permit**: for every object the selection policy matches, some `permit` residual is true:
//!   `check_implies([selection], permits)` (Cedar's `isAuthorized` of the permits alone, in which a `permit`
//!   that errors does not allow).
//!
//! `Ok(true)` is `Holds`, `Ok(false)` is `Fails`. **Every other outcome is `NoAnswer`** and never allows a read: an
//! error, `unknown`, a timeout, a pool that cannot give a solver, a residual that does not compile. A solver that timed
//! out or errored is discarded (killed) so that its late answer cannot be read as the answer to the next query;
//! after an error the query is asked once more on another solver, within the same deadline. No counterexample is asked
//! for.
//!
//! Limits, stated: the solver quantifies over objects that satisfy the schema, so an object the schema types more
//! narrowly than the stored data (a CRD that preserves unknown fields) is outside what a `Holds` covers. One compiled
//! schema serves every read of an oracle (a webhook has one schema; `warm` compiles it at start). A slot is held while
//! its query runs, at most `QUERY_TIMEOUT`: a timed-out solver is killed and its slot freed at once.
//!
//! Trust: a `Holds` verdict trusts cvc5, Cedar's SMT encoder and the Rust verifier of `cedar-policy-symcc`.

use std::future::Future;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use cedar_policy::{Policy, PolicySet, RequestEnv, Schema};
use cedar_policy_symcc::err::SolverError;
use cedar_policy_symcc::solver::Solver;
use cedar_policy_symcc::solver::{Decision, DecisionWithModel, LocalSolver};
use cedar_policy_symcc::SmtLibScript;
use cedar_policy_symcc::{CedarSymCompiler, CompiledPolicy, CompiledPolicySet, CompiledSchema};
use kca_core::selector::QueryAnswer;
use tokio::sync::Semaphore;
use tokio::time::Instant;

/// The age at which a solver is retired. cvc5 is started with `--tlimit=60000`, a limit on the whole process, not on
/// one query: a warm solver older than a minute answers no more. No solver older than this is handed out, so a query
/// on one ends (`2 * QUERY_TIMEOUT + 500 ms` at most) well inside the limit.
pub const SOLVER_RETIREMENT_AGE: Duration = Duration::from_secs(40);

/// The number of solvers the webhook runs at most, and the slots of the oracle: one number for both.
pub const SOLVER_SLOTS: usize = 4;

/// The bound on one query of a read. A read asks at most three queries; its whole answer is bounded by twice this
/// plus half a second, below the timeout of the webhook entry in the API server's authorization configuration.
pub const QUERY_TIMEOUT: Duration = Duration::from_secs(2);

/// The configuration of the pool: the solvers started at once, and the idle ones kept at most.
#[derive(Clone, Debug)]
pub struct PoolConfig {
    pub min_solvers: usize,
    pub max_solvers: usize,
}

impl Default for PoolConfig {
    fn default() -> Self {
        PoolConfig {
            min_solvers: 1,
            max_solvers: SOLVER_SLOTS,
        }
    }
}

/// Where solvers come from. The real source is `PoolSource`; tests inject doubles.
pub trait SolverSource: Send + Sync {
    type Solver: Solver + Send + 'static;

    /// A solver, or why none could be had (pool exhausted, cvc5 missing).
    fn acquire(&self) -> impl Future<Output = Result<Self::Solver, String>> + Send;

    /// The solver is in an unknown state (a timeout, an error): do not reuse it.
    fn discard(solver: &mut Self::Solver);
}

impl<Source: SolverSource> SolverSource for Arc<Source> {
    type Solver = Source::Solver;

    fn acquire(&self) -> impl Future<Output = Result<Self::Solver, String>> + Send {
        self.as_ref().acquire()
    }

    fn discard(solver: &mut Self::Solver) {
        Source::discard(solver)
    }
}

/// Warm cvc5 processes. A solver that ended its query with an answer is reset and kept for the next one, unless it is
/// `SOLVER_RETIREMENT_AGE` old or `max_solvers` are kept already; a discarded one (a timeout, an error) is killed, so
/// that it no longer runs and its slot can go to the next read at once. The number of solvers that run is bounded by
/// the slots of the oracle; a new one is started when none is kept.
/// (Not the `SolverPool` of `cedar-policy-symcc`: its solvers cannot be killed, and they do not say their age.)
pub struct PoolSource {
    idle: Arc<std::sync::Mutex<Vec<(LocalSolver, Instant)>>>,
    keep: usize,
    retire_after: Duration,
    start: fn() -> Result<LocalSolver, String>,
    started: Arc<std::sync::atomic::AtomicUsize>,
}

fn cvc5() -> Result<LocalSolver, String> {
    LocalSolver::cvc5().map_err(|error| error.to_string())
}

impl PoolSource {
    /// `CVC5` names the cvc5 binary (default `cvc5` on `PATH`).
    pub async fn new(config: PoolConfig) -> Result<PoolSource, String> {
        Self::with(config, SOLVER_RETIREMENT_AGE, cvc5)
    }

    fn with(
        config: PoolConfig,
        retire_after: Duration,
        start: fn() -> Result<LocalSolver, String>,
    ) -> Result<PoolSource, String> {
        let source = PoolSource {
            idle: Arc::default(),
            keep: config.max_solvers,
            retire_after,
            start,
            started: Arc::default(),
        };
        let mut idle = Vec::new();
        for _ in 0..config.min_solvers.min(config.max_solvers) {
            idle.push((source.spawn()?, Instant::now()));
        }
        *source.idle.lock().expect("the pool's lock") = idle;
        Ok(source)
    }

    fn spawn(&self) -> Result<LocalSolver, String> {
        self.started
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        (self.start)()
    }
}

/// Kills a solver in a task of its own (killing waits for the process), or, without a runtime, drops it: its input
/// closes, and an idle cvc5 exits.
fn kill(mut solver: LocalSolver) {
    if let Ok(handle) = tokio::runtime::Handle::try_current() {
        handle.spawn(async move {
            let _ = solver.clean_up().await;
        });
    }
}

impl SolverSource for PoolSource {
    type Solver = PoolSolver;

    async fn acquire(&self) -> Result<PoolSolver, String> {
        let kept = {
            let mut idle = self.idle.lock().expect("the pool's lock");
            let mut found = None;
            while let Some((solver, born)) = idle.pop() {
                if born.elapsed() < self.retire_after {
                    found = Some((solver, born));
                    break;
                }
                kill(solver);
            }
            found
        };
        let (solver, born) = match kept {
            Some(kept) => kept,
            None => (self.spawn()?, Instant::now()),
        };
        Ok(PoolSolver {
            solver: Some(solver),
            born,
            failed: false,
            idle: self.idle.clone(),
            keep: self.keep,
            retire_after: self.retire_after,
            sink: tokio::io::sink(),
        })
    }

    fn discard(solver: &mut PoolSolver) {
        solver.failed = true;
    }
}

/// A solver of the pool, for one query. Dropped, it goes back to the pool, or is killed (see `PoolSource`).
pub struct PoolSolver {
    solver: Option<LocalSolver>,
    born: Instant,
    failed: bool,
    idle: Arc<std::sync::Mutex<Vec<(LocalSolver, Instant)>>>,
    keep: usize,
    retire_after: Duration,
    /// The input of a solver that is gone: what is written there is dropped, and the next check is an error.
    sink: tokio::io::Sink,
}

impl Solver for PoolSolver {
    fn smtlib_input(&mut self) -> &mut (dyn tokio::io::AsyncWrite + Unpin + Send) {
        match &mut self.solver {
            Some(solver) => solver.smtlib_input(),
            None => &mut self.sink,
        }
    }

    async fn enable_models(&mut self) -> Result<(), SolverError> {
        match &mut self.solver {
            Some(solver) => solver.enable_models().await,
            None => Err(SolverError::SolverMarkedFailed),
        }
    }

    async fn check_sat(&mut self) -> Result<Decision, SolverError> {
        match &mut self.solver {
            Some(solver) => solver.check_sat().await,
            None => Err(SolverError::SolverMarkedFailed),
        }
    }

    async fn check_sat_with_model(&mut self) -> Result<DecisionWithModel, SolverError> {
        match &mut self.solver {
            Some(solver) => solver.check_sat_with_model().await,
            None => Err(SolverError::SolverMarkedFailed),
        }
    }
}

impl Drop for PoolSolver {
    fn drop(&mut self) {
        let Some(mut solver) = self.solver.take() else {
            return;
        };
        // `acquire` checks the age again and kills an old solver; killing it here only keeps it from taking an
        // idle place.
        if self.failed || self.born.elapsed() >= self.retire_after {
            kill(solver);
            return;
        }
        let (idle, keep, born) = (self.idle.clone(), self.keep, self.born);
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            handle.spawn(async move {
                if solver.smtlib_input().reset().await.is_ok() {
                    let mut kept = idle.lock().expect("the pool's lock");
                    if kept.len() < keep {
                        kept.push((solver, born));
                        return;
                    }
                }
                let _ = solver.clean_up().await;
            });
        }
    }
}

/// The questions of an open read, as Cedar policies over the request environment of the read.
pub struct Question {
    pub env: RequestEnv,
    /// `permit (principal, action, resource) when { <the objects of the read> };`
    pub selection: Policy,
    /// The forbid residuals and the permit residuals, as permit policies of their conditions.
    pub forbids: Vec<Policy>,
    pub permits: Vec<Policy>,
}

/// The oracle: answers the two queries of an open read.
pub struct SymccOracle<Source: SolverSource> {
    source: Source,
    /// The bound on one query, and on each wait for a slot and for a solver.
    query_timeout: Duration,
    /// One slot per solver that may be running. A solver that timed out is discarded, and its slot is free at once:
    /// the pool kills a discarded solver, so it no longer runs.
    slots: Arc<Semaphore>,
    /// The schema compiled once: it is the same for every read (a webhook has one schema). `None`: it does not compile.
    compiled_schema: OnceLock<Option<CompiledSchema>>,
}

/// One compiled question.
struct Queries {
    forbid: Option<Result<CompiledPolicy, ()>>,
    permit: Result<(CompiledPolicySet, CompiledPolicySet), ()>,
}

/// `permit (principal, action, resource) when { <the condition of policy> };`, named `id`.
fn condition_of(policy: &Policy) -> Result<cedar_policy_core::ast::Expr, ()> {
    let ast: &cedar_policy_core::ast::Policy = policy.as_ref();
    Ok(ast.condition())
}

fn permit_of(id: &str, condition: cedar_policy_core::ast::Expr) -> Policy {
    cedar_policy_core::ast::Policy::from_when_clause(
        cedar_policy_core::ast::Effect::Permit,
        condition,
        cedar_policy_core::ast::PolicyID::from_string(id),
        None,
    )
    .into()
}

impl<Source: SolverSource> SymccOracle<Source> {
    pub fn new(source: Source, query_timeout: Duration, slots: usize) -> SymccOracle<Source> {
        SymccOracle {
            source,
            query_timeout,
            slots: Arc::new(Semaphore::new(slots.max(1))),
            compiled_schema: OnceLock::new(),
        }
    }

    /// Compile the queries. A failure is `Err(())` for that query: `NoAnswer`.
    /// shortcut: compiling the policies of a read is CPU work on the calling thread, outside every deadline (the
    /// schema is compiled once, but the residual policies of each read are not); move it to `spawn_blocking` if policy
    /// sets grow large.
    fn compile(&self, schema: &Schema, question: &Question) -> Result<Queries, ()> {
        let env = &question.env;
        let compiled_schema = self
            .compiled_schema
            .get_or_init(|| CompiledSchema::new(schema).ok())
            .as_ref()
            .ok_or(())?;
        let selection = condition_of(&question.selection)?;
        let forbid = (!question.forbids.is_empty()).then(|| {
            let mut forbids = Vec::new();
            for forbid in &question.forbids {
                forbids.push(condition_of(forbid)?);
            }
            let any_forbid = forbids
                .into_iter()
                .reduce(cedar_policy_core::ast::Expr::or)
                .ok_or(())?;
            let checker = permit_of(
                "forbid-checker",
                cedar_policy_core::ast::Expr::not(cedar_policy_core::ast::Expr::and(
                    selection.clone(),
                    any_forbid,
                )),
            );
            CompiledPolicy::compile(&checker, env, compiled_schema).map_err(|_| ())
        });
        let permit = (|| -> Result<(CompiledPolicySet, CompiledPolicySet), ()> {
            let mut selected = PolicySet::new();
            selected.add(question.selection.clone()).map_err(|_| ())?;
            let mut permits = PolicySet::new();
            for (number, permit) in question.permits.iter().enumerate() {
                permits
                    .add(permit_of(&format!("permit{number}"), condition_of(permit)?))
                    .map_err(|_| ())?;
            }
            Ok((
                CompiledPolicySet::compile(&selected, env, compiled_schema).map_err(|_| ())?,
                CompiledPolicySet::compile(&permits, env, compiled_schema).map_err(|_| ())?,
            ))
        })();
        Ok(Queries { forbid, permit })
    }

    /// Compile the schema now (at start), so that no read pays for it inside its deadline. `false`: it does not
    /// compile (every read is then answered `NoAnswer`).
    pub fn warm(&self, schema: &Schema) -> bool {
        self.compiled_schema
            .get_or_init(|| CompiledSchema::new(schema).ok())
            .is_some()
    }

    /// The time a step may take: at most `query_timeout`, and never past the deadline of the whole answer.
    fn step_deadline(&self, deadline: Instant) -> Instant {
        (Instant::now() + self.query_timeout).min(deadline)
    }

    /// Run one query; a solver that answers with an error (a pooled cvc5 past its time limit, a dead pipe) is discarded
    /// and the query asked once more, on another solver, within the same deadline.
    async fn run(&self, query: Query<'_>, deadline: Instant) -> QueryAnswer {
        match self.run_once(query, deadline).await {
            Attempt::Answered(answer) => answer,
            Attempt::Errored => match self.run_once(query, deadline).await {
                Attempt::Answered(answer) => answer,
                Attempt::Errored => QueryAnswer::NoAnswer,
            },
        }
    }

    /// Run one query on a solver, every step bounded by `step_deadline`; a solver that timed out or errored is
    /// discarded (the source kills it) and its slot freed. No step outlives `deadline`, so the future is never
    /// cancelled from outside with a solver in an unknown state.
    async fn run_once(&self, query: Query<'_>, deadline: Instant) -> Attempt {
        // no slot (every solver busy with a query) must not hold a read for ever either
        let Ok(Ok(permit)) = tokio::time::timeout_at(
            self.step_deadline(deadline),
            self.slots.clone().acquire_owned(),
        )
        .await
        else {
            return Attempt::Answered(QueryAnswer::NoAnswer);
        };
        // a pool with no free solver must not hold a read for ever
        let Ok(Ok(solver)) =
            tokio::time::timeout_at(self.step_deadline(deadline), self.source.acquire()).await
        else {
            return Attempt::Answered(QueryAnswer::NoAnswer);
        };
        // (`CedarSymCompiler::new` takes the solver and cannot fail today; if it did, the solver would be dropped
        // with it)
        let Ok(compiler) = CedarSymCompiler::new(solver) else {
            return Attempt::Answered(QueryAnswer::NoAnswer);
        };
        // the guard owns the solver and the slot: whatever ends this function (a timeout, an error, the future being
        // dropped, a panic), a solver that was not seen to finish its query is discarded (killed) and its slot freed
        let mut running = Running::<Source> {
            compiler: Some(compiler),
            permit: Some(permit),
        };
        let outcome = tokio::time::timeout_at(self.step_deadline(deadline), async {
            let compiler = running
                .compiler
                .as_mut()
                .expect("the compiler is in the guard");
            match query {
                Query::Forbid(policy) => compiler.check_always_matches_opt(policy).await,
                Query::Permit(selected, permits) => {
                    compiler.check_implies_opt(selected, permits).await
                }
                Query::NoPermit(selected, permits) => {
                    compiler.check_disjoint_opt(selected, permits).await
                }
            }
        })
        .await;
        match outcome {
            Ok(Ok(true)) => {
                running.finish();
                Attempt::Answered(QueryAnswer::Holds)
            }
            Ok(Ok(false)) => {
                running.finish();
                Attempt::Answered(QueryAnswer::Fails)
            }
            Ok(Err(_)) => {
                // the solver answered with an error: it is in an unknown state and is discarded, but it is not running
                // (assumes that the verifier returns an error only when cvc5 is not solving: a dead pipe, `unknown`, an
                // encoding error. None of the pinned cedar-policy-symcc returns one while the solver runs.)
                running.discard_now();
                Attempt::Errored
            }
            // a timeout: dropping the guard discards (kills) the solver and frees the slot
            Err(_) => Attempt::Answered(QueryAnswer::NoAnswer),
        }
    }

    /// The answers to the two queries of an open read: `(forbid, permit)`. The `forbid` query is asked only if a forbid
    /// residual is left (otherwise `Holds`), the `permit` query only if the first holds (otherwise the read is not
    /// allowed whatever it answers, and `NoAnswer` is returned for it). A permit query that fails is asked once more
    /// whether any selected object is permitted, only to pick the reason: `Never` when none is, else `Fails`, also
    /// when that query has no answer or no time is left. The whole answer has one deadline,
    /// `2 * query_timeout + 500 ms` after the compile, that every step respects.
    pub async fn answer(&self, schema: &Schema, question: &Question) -> (QueryAnswer, QueryAnswer) {
        let Ok(queries) = self.compile(schema, question) else {
            return (QueryAnswer::NoAnswer, QueryAnswer::NoAnswer);
        };
        // the deadline starts after the compile (CPU on this thread, see `compile`): the waits and the solver get all
        // of it
        let deadline = Instant::now() + self.query_timeout * 2 + Duration::from_millis(500);
        let forbid = match &queries.forbid {
            None => QueryAnswer::Holds,
            Some(Ok(policy)) => self.run(Query::Forbid(policy), deadline).await,
            Some(Err(())) => QueryAnswer::NoAnswer,
        };
        if forbid != QueryAnswer::Holds {
            return (forbid, QueryAnswer::NoAnswer);
        }
        let permit = match &queries.permit {
            // no permit that is not false: nothing allows the read. The query "the selection implies a permit" would
            // hold for a selection that matches no object (contradictory selectors) and allow it with no grant at all.
            // With an open permit the same empty selection is allowed (every object of it is permitted, vacuously): a
            // read of no object, so no access either way
            Ok(_) if question.permits.is_empty() => QueryAnswer::Never,
            Ok((selected, permits)) => {
                match self.run(Query::Permit(selected, permits), deadline).await {
                    // which reason: no selected object is permitted, or only some are. No answer to that keeps the
                    // weaker `Fails`; the read is not allowed either way
                    QueryAnswer::Fails => {
                        match self.run(Query::NoPermit(selected, permits), deadline).await {
                            QueryAnswer::Holds => QueryAnswer::Never,
                            _ => QueryAnswer::Fails,
                        }
                    }
                    answer => answer,
                }
            }
            Err(()) => QueryAnswer::NoAnswer,
        };
        (forbid, permit)
    }
}

/// A solver and a slot in use by one query. Dropped before `finish` or `discard_now`, it discards the solver (it may be
/// in the middle of a query: a pooled cvc5 that went back would answer the next query with the old verdict) and frees
/// the slot: the source kills a discarded solver.
struct Running<Source: SolverSource> {
    compiler: Option<CedarSymCompiler<Source::Solver>>,
    permit: Option<tokio::sync::OwnedSemaphorePermit>,
}

impl<Source: SolverSource> Running<Source> {
    /// The query ended with an answer: the solver is idle and goes back to where it came from.
    fn finish(&mut self) {
        self.compiler.take();
        self.permit.take();
    }

    /// The solver answered with an error: discard it; it is not running, so the slot is free.
    fn discard_now(&mut self) {
        if let Some(compiler) = self.compiler.as_mut() {
            Source::discard(compiler.solver_mut());
        }
        self.compiler.take();
        self.permit.take();
    }
}

impl<Source: SolverSource> Drop for Running<Source> {
    fn drop(&mut self) {
        if let Some(mut compiler) = self.compiler.take() {
            Source::discard(compiler.solver_mut());
        }
        self.permit.take();
    }
}

/// How one query on one solver ended.
enum Attempt {
    /// An answer, or no answer that another solver would not change (a timeout, no slot, no solver).
    Answered(QueryAnswer),
    /// The solver answered with an error.
    Errored,
}

#[derive(Clone, Copy)]
enum Query<'q> {
    Forbid(&'q CompiledPolicy),
    Permit(&'q CompiledPolicySet, &'q CompiledPolicySet),
    /// No selected object is permitted: the selection and the permits allow no request in common.
    NoPermit(&'q CompiledPolicySet, &'q CompiledPolicySet),
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sleeping() -> Result<LocalSolver, String> {
        LocalSolver::from_command(tokio::process::Command::new("sleep").arg("30"))
            .map_err(|error| error.to_string())
    }

    /// A solver that no other test starts: `sleep 31`.
    fn sleeping_31() -> Result<LocalSolver, String> {
        LocalSolver::from_command(tokio::process::Command::new("sleep").arg("31"))
            .map_err(|error| error.to_string())
    }

    /// The `sleep 31` processes this test process runs.
    fn sleeps() -> usize {
        let mut children = Vec::new();
        for task in std::fs::read_dir("/proc/self/task").unwrap().flatten() {
            if let Ok(text) = std::fs::read_to_string(task.path().join("children")) {
                children.extend(text.split_whitespace().map(str::to_string));
            }
        }
        children
            .iter()
            .filter(|pid| {
                std::fs::read(format!("/proc/{pid}/cmdline")).is_ok_and(|c| c == b"sleep\x0031\x00")
            })
            .count()
    }

    /// A solver that is no older than the retirement age goes back to the pool and is handed out again; an older one
    /// is not: a new one is started.
    #[tokio::test]
    async fn no_solver_past_its_retirement_age_is_handed_out() {
        let config = PoolConfig {
            min_solvers: 0,
            max_solvers: 1,
        };
        let source = PoolSource::with(config, Duration::from_millis(300), sleeping).unwrap();
        drop(source.acquire().await.unwrap());
        tokio::time::sleep(Duration::from_millis(100)).await;
        drop(source.acquire().await.unwrap());
        assert_eq!(source.started.load(std::sync::atomic::Ordering::SeqCst), 1);
        tokio::time::sleep(Duration::from_millis(400)).await;
        drop(source.acquire().await.unwrap());
        assert_eq!(source.started.load(std::sync::atomic::Ordering::SeqCst), 2);
    }

    /// A discarded solver is killed: it does not run on after its query.
    #[tokio::test]
    async fn a_discarded_solver_is_killed() {
        let config = PoolConfig {
            min_solvers: 0,
            max_solvers: 4,
        };
        let source = PoolSource::with(config, SOLVER_RETIREMENT_AGE, sleeping_31).unwrap();
        let before = sleeps();
        let mut solvers = Vec::new();
        for _ in 0..3 {
            solvers.push(source.acquire().await.unwrap());
        }
        assert_eq!(sleeps(), before + 3);
        for mut solver in solvers {
            PoolSource::discard(&mut solver);
        }
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(sleeps(), before);
    }

    /// No solver is handed out past cvc5's time limit of the whole process (`--tlimit=60000`), counting the longest
    /// answer of a read on it.
    #[test]
    fn a_solver_ends_its_last_query_inside_the_time_limit_of_cvc5() {
        let longest_answer = QUERY_TIMEOUT * 2 + Duration::from_millis(500);
        assert!(
            SOLVER_RETIREMENT_AGE + longest_answer + Duration::from_secs(10)
                < Duration::from_secs(60)
        );
    }
}
