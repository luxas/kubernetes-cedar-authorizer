//! The check of the reads that are decided from the objects they select: a get, list, watch or deletecollection is
//! allowed when no forbid applies to an object it selects and some permit holds for each. It implements the engine's
//! [`kca_core::selector::SelectorCheck`] with Cedar's symbolic compiler and a pool of cvc5 processes.
//!
//! - `selection`: the objects of a read, as a Cedar expression.
//! - `oracle`: the two questions about them, asked of the solver with a timeout.
//! - `check`: the open read of the engine as those questions.

mod check;
mod oracle;
mod selection;

/// Test helper: checks the version of cvc5. Public so that the tests of the other crates can use it.
pub mod cvc5;

pub use check::SelectorChecker;
pub use oracle::{
    PoolConfig, PoolSource, Question, SolverSource, SymccOracle, DISCARDED_SOLVER_LIFETIME,
    QUERY_TIMEOUT, SOLVER_SLOTS,
};
pub use selection::{
    selection, MAX_FIELD_REQUIREMENTS, MAX_LABEL_REQUIREMENTS, MAX_REQUIREMENT_VALUES,
};
