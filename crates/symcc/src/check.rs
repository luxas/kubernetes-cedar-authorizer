//! The engine's [`SelectorCheck`]: the open read as the questions of the oracle.

use cedar_policy_core::ast;
use kca_core::cedar_adapter;
use kca_core::selector::{OpenRead, QueryAnswer, SelectorCheck};

use crate::oracle::{Question, SolverSource, SymccOracle};
use crate::selection::selection;

/// Asks the oracle about the objects of each open read.
pub struct SelectorChecker<Source: SolverSource> {
    oracle: SymccOracle<Source>,
}

impl<Source: SolverSource> SelectorChecker<Source> {
    pub fn new(oracle: SymccOracle<Source>) -> Self {
        Self { oracle }
    }

    /// Compile the schema now (at start). `false`: it does not compile, and no read gets an answer.
    pub fn warm(&self, schema: &cedar_adapter::Schema) -> bool {
        self.oracle.warm(schema.as_ref())
    }
}

/// `e has a && e.a has b ...` for a path below `resource`.
fn present(path: &[String]) -> ast::Expr {
    let mut clauses = Vec::new();
    let mut current = ast::Expr::var(ast::Var::Resource);
    for name in path {
        clauses.push(ast::Expr::has_attr(current.clone(), name.into()));
        current = ast::Expr::get_attr(current, name.into());
    }
    clauses
        .into_iter()
        .reduce(ast::Expr::and)
        .unwrap_or(ast::Expr::val(true))
}

/// The open read as the questions of the oracle. None when its residuals cannot be read.
fn question(schema: &cedar_adapter::Schema, open: OpenRead<'_>) -> Option<Question> {
    let OpenRead {
        residuals,
        selection: requested,
    } = open;
    let env = residuals.request_env();
    let resource_type: ast::EntityType = residuals.resource_type().parse().ok()?;
    // The objects partial evaluation knew to exist (the stored object of a read) are read by the residuals without the
    // `has` that partial evaluation folded to true. The residuals and the selection get that `has` back: it makes
    // them well typed, and it holds of the request.
    let known_to_exist = residuals
        .present_paths()
        .iter()
        .map(|path| present(path))
        .fold(ast::Expr::val(true), ast::Expr::and);
    let objects = selection(
        schema.as_ref(),
        &resource_type,
        known_to_exist.clone(),
        &requested,
    );
    let (mut forbids, mut permits) = (Vec::new(), Vec::new());
    // In the order of their ids, so that the questions are the same from run to run.
    let policies = residuals.into_policies();
    let mut policies: Vec<_> = policies.as_ref().policies().collect();
    policies.sort_by_key(|policy| policy.id().to_string());
    for policy in policies {
        let guarded = ast::Policy::from_when_clause(
            ast::Effect::Permit,
            ast::Expr::and(known_to_exist.clone(), policy.condition()),
            policy.id().clone(),
            None,
        );
        match policy.effect() {
            ast::Effect::Forbid => forbids.push(guarded.into()),
            ast::Effect::Permit => permits.push(guarded.into()),
        }
    }
    Some(Question {
        env,
        selection: ast::Policy::from_when_clause(
            ast::Effect::Permit,
            objects,
            ast::PolicyID::from_string("selection"),
            None,
        )
        .into(),
        forbids,
        permits,
    })
}

impl<Source: SolverSource> SelectorCheck for SelectorChecker<Source> {
    async fn all_selected_authorized(
        &self,
        schema: &cedar_adapter::Schema,
        open: OpenRead<'_>,
    ) -> (QueryAnswer, QueryAnswer) {
        self.answer(schema, question(schema, open)).await
    }
}

impl<Source: SolverSource> SelectorChecker<Source> {
    /// The answers to a question. No question (residuals that cannot be read) is no answer to either query, never a
    /// `Holds` that would allow the read.
    async fn answer(
        &self,
        schema: &cedar_adapter::Schema,
        question: Option<Question>,
    ) -> (QueryAnswer, QueryAnswer) {
        match question {
            Some(question) => self.oracle.answer(schema.as_ref(), &question).await,
            None => (QueryAnswer::NoAnswer, QueryAnswer::NoAnswer),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use cedar_policy_symcc::solver::LocalSolver;
    use kca_core::cedar_adapter::{Schema, SchemaFormat};
    use kca_core::selector::QueryAnswer;

    use super::SelectorChecker;
    use crate::oracle::{SolverSource, SymccOracle};

    struct NoSolver;

    impl SolverSource for NoSolver {
        type Solver = LocalSolver;
        async fn acquire(&self) -> Result<LocalSolver, String> {
            Err("no solver".into())
        }
        fn discard(_: &mut LocalSolver) {}
    }

    /// A question that cannot be built (today unreachable: the resource type of a residual always parses) gives no
    /// answer to either query.
    #[tokio::test]
    async fn a_question_that_cannot_be_built_gives_no_answer() {
        let schema = Schema::parse(
            include_str!("../tests/simple.cedarschema"),
            SchemaFormat::Cedar,
        )
        .unwrap();
        let checker = SelectorChecker::new(SymccOracle::new(NoSolver, Duration::from_secs(1), 1));
        assert_eq!(
            checker.answer(&schema, None).await,
            (QueryAnswer::NoAnswer, QueryAnswer::NoAnswer)
        );
    }
}
