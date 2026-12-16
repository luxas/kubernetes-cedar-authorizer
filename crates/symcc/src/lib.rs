//! The check of the reads that are authorized by their selectors: a list, watch or deletecollection is allowed when
//! every object the selectors select is authorized by the residual policies. It implements the engine's
//! [`kca_core::selector::SelectorCheck`] with Cedar's symbolic compiler and a cvc5 process.

mod check;
mod err;
mod fork;
pub mod solver;

/// Test helper: checks the version of cvc5. Public so that the tests of the other crates can use it.
pub mod cvc5;

pub use check::{SelectorChecker, SolverFactory, SolverFactoryError};
pub use err::SymbolicEvaluationError;
