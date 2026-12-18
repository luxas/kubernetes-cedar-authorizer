//! The solver side of a read: the two questions about the objects a read can return.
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
//! out or errored is discarded (`mark_failed`) so that its late answer cannot be read as the answer to the next query;
//! after an error the query is asked once more on another solver, within the same deadline. No counterexample is asked
//! for.
//!
//! Limits, stated: the solver quantifies over objects that satisfy the schema, so an object the schema types more
//! narrowly than the stored data (a CRD that preserves unknown fields) is outside what a `Holds` covers. One compiled
//! schema serves every read of an oracle (a webhook has one schema; `warm` compiles it at start). The slots of
//! timed-out queries are held for a minute, so four slow queries make the reads that need a solver wait one timeout and
//! then give no answer for that minute.
//!
//! Trust: a `Holds` verdict trusts cvc5, Cedar's SMT encoder and the Rust verifier of `cedar-policy-symcc`.

use std::future::Future;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use cedar_policy::{Policy, PolicySet, RequestEnv, Schema};
use cedar_policy_symcc::solver::Solver;
use cedar_policy_symcc::solver_pool::{PooledSolver, SolverPool, SolverPoolConfig};
use cedar_policy_symcc::{CedarSymCompiler, CompiledPolicy, CompiledPolicySet, CompiledSchema};
use kca_core::selector::QueryAnswer;
use tokio::sync::Semaphore;
use tokio::time::Instant;

/// How long a solver that timed out may still be running: cvc5 of `SolverPool` is started with `--tlimit=60000`
/// and the pool cannot change it, and a discarded solver is not killed.
/// shortcut: the pool hides the cvc5 process, so a timed-out one is left to its time limit instead of killed; kill it
/// when cedar-policy-symcc gives a way to.
pub const DISCARDED_SOLVER_LIFETIME: Duration = Duration::from_secs(60);

/// The age at which the solvers of a `SolverPool` are retired. `--tlimit=60000` limits the whole cvc5 process, not
/// one query: a warm solver older than a minute answers no more. A pool is replaced by a new one at this age, so no
/// solver is handed out past it, and a query on one ends (`2 * QUERY_TIMEOUT + 500 ms` at most) well inside the limit.
pub const SOLVER_RETIREMENT_AGE: Duration = Duration::from_secs(40);

/// The number of solvers the webhook runs at most, and the slots of the oracle: one number for both.
pub const SOLVER_SLOTS: usize = 4;

/// The bound on one query of a read. A read asks at most two queries; its whole answer is bounded by twice this
/// plus half a second, below the timeout of the webhook entry in the API server's authorization configuration.
pub const QUERY_TIMEOUT: Duration = Duration::from_secs(2);

/// The configuration of the `SolverPool` (re-exported so that the webhook need not depend on `cedar-policy-symcc`).
pub use cedar_policy_symcc::solver_pool::SolverPoolConfig as PoolConfig;

/// Where solvers come from. The real source is the `SolverPool`; tests inject doubles.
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

/// The `SolverPool` of `cedar-policy-symcc`: warm cvc5 processes, at most `max_solvers` at once. The pool is replaced
/// by a new one at `SOLVER_RETIREMENT_AGE`; the solvers of the old one finish their queries and are then dropped with
/// it (an idle cvc5 exits when its input closes).
pub struct PoolSource {
    config: SolverPoolConfig,
    retire_after: Duration,
    /// The pool, and when it was made: no solver of it is older.
    pool: tokio::sync::Mutex<(Arc<SolverPool>, Instant)>,
}

impl PoolSource {
    /// `CVC5` names the cvc5 binary (default `cvc5` on `PATH`).
    pub async fn new(config: SolverPoolConfig) -> Result<PoolSource, String> {
        Self::retiring_after(config, SOLVER_RETIREMENT_AGE).await
    }

    async fn retiring_after(
        config: SolverPoolConfig,
        retire_after: Duration,
    ) -> Result<PoolSource, String> {
        let pool = Self::pool(&config).await?;
        Ok(PoolSource {
            config,
            retire_after,
            pool: tokio::sync::Mutex::new((pool, Instant::now())),
        })
    }

    async fn pool(config: &SolverPoolConfig) -> Result<Arc<SolverPool>, String> {
        Ok(Arc::new(
            SolverPool::new(config.clone())
                .await
                .map_err(|error| error.to_string())?,
        ))
    }

    /// The pool to take a solver from: a new one when the current one is `retire_after` old.
    async fn current(&self) -> Result<Arc<SolverPool>, String> {
        let mut current = self.pool.lock().await;
        if current.1.elapsed() >= self.retire_after {
            *current = (Self::pool(&self.config).await?, Instant::now());
        }
        Ok(current.0.clone())
    }
}

impl SolverSource for PoolSource {
    type Solver = PooledSolver;

    async fn acquire(&self) -> Result<PooledSolver, String> {
        self.current()
            .await?
            .acquire()
            .await
            .map_err(|error| error.to_string())
    }

    fn discard(solver: &mut PooledSolver) {
        solver.mark_failed();
    }
}

/// The two questions of an open read, as Cedar policies over the request environment of the read.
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
    /// One slot per solver that may be running: a slot of a solver that timed out is held for
    /// `DISCARDED_SOLVER_LIFETIME`, so that a burst of timeouts cannot start more cvc5 processes than `slots`.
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
    /// discarded and, after a timeout, its slot held for the time it may keep running. No step outlives `deadline`, so
    /// the future is never cancelled from outside with a solver in an unknown state.
    async fn run_once(&self, query: Query<'_>, deadline: Instant) -> Attempt {
        // no slot (solvers that timed out may still be running) must not hold a read for ever either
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
        // dropped, a panic), a solver that was not seen to finish its query is discarded and its slot held while cvc5
        // may still run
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
            // a timeout: dropping the guard discards the solver and holds the slot
            Err(_) => Attempt::Answered(QueryAnswer::NoAnswer),
        }
    }

    /// The answers to the two queries of an open read: `(forbid, permit)`. The `forbid` query is asked only if a forbid
    /// residual is left (otherwise `Holds`), the `permit` query only if the first holds (otherwise the read is not
    /// allowed whatever it answers, and `NoAnswer` is returned for it). The whole answer has one deadline,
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
            Ok(_) if question.permits.is_empty() => QueryAnswer::Fails,
            Ok((selected, permits)) => self.run(Query::Permit(selected, permits), deadline).await,
            Err(()) => QueryAnswer::NoAnswer,
        };
        (forbid, permit)
    }
}

/// A solver and a slot in use by one query. Dropped before `finish` or `discard_now`, it discards the solver (it may be
/// in the middle of a query: a pooled cvc5 that went back would answer the next query with the old verdict) and holds
/// the slot for `DISCARDED_SOLVER_LIFETIME`, since the discarded cvc5 may keep running.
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
        let Some(mut compiler) = self.compiler.take() else {
            return;
        };
        Source::discard(compiler.solver_mut());
        match tokio::runtime::Handle::try_current() {
            Ok(handle) => {
                drop(compiler);
                if let Some(permit) = self.permit.take() {
                    handle.spawn(async move {
                        tokio::time::sleep(DISCARDED_SOLVER_LIFETIME).await;
                        drop(permit);
                    });
                }
            }
            // no runtime: dropping a pooled solver spawns a task (it would panic), and nothing can time the hold. Leak
            // both: the slot stays taken and the solver is never put back (fewer solvers, never more). The leak also
            // keeps the cvc5 process and its pipes alive until the host process exits (`discard` marks the solver
            // failed, it does not kill the process). Reached only when a read is in flight as the runtime shuts down.
            Err(_) => {
                std::mem::forget(compiler);
                if let Some(permit) = self.permit.take() {
                    std::mem::forget(permit);
                }
            }
        }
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
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A pool is replaced at its retirement age, so that no solver is handed out past it.
    #[tokio::test]
    async fn the_pool_is_replaced_at_its_retirement_age() {
        crate::cvc5::require_cvc5();
        let config = SolverPoolConfig {
            min_solvers: 1,
            max_solvers: 1,
            acquire_timeout: Some(Duration::from_secs(5)),
        };
        let source = PoolSource::retiring_after(config, Duration::from_millis(300))
            .await
            .unwrap();
        let first = source.current().await.unwrap();
        assert!(Arc::ptr_eq(&first, &source.current().await.unwrap()));
        tokio::time::sleep(Duration::from_millis(400)).await;
        let second = source.current().await.unwrap();
        assert!(!Arc::ptr_eq(&first, &second));
        drop(source.acquire().await.unwrap());
    }
}
