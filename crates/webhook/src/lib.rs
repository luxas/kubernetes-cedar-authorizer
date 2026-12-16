//! The webhook server's own code: the solver process. The authorization engine is the crate `kca-core`.

pub mod solver;

/// Test helper: checks the version of cvc5. Public so that the integration tests can use it.
pub mod cvc5;
