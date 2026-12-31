//! The errors of the selector check. They reach the engine as the text of an `AuthorizerError`.

#[derive(Debug, thiserror::Error)]
pub enum SymbolicEvaluationError {
    #[error(transparent)]
    SymccError(Box<cedar_policy_symcc::err::Error>),
    #[error(transparent)]
    PolicySetError(Box<cedar_policy::PolicySetError>),
    #[error(transparent)]
    ResidualPolicySetError(#[from] cedar_policy_core::ast::PolicySetError),
    #[error(transparent)]
    SolverFactoryError(#[from] crate::check::SolverFactoryError),
}

impl From<cedar_policy_symcc::err::Error> for SymbolicEvaluationError {
    fn from(error: cedar_policy_symcc::err::Error) -> Self {
        SymbolicEvaluationError::SymccError(Box::new(error))
    }
}

impl From<cedar_policy::PolicySetError> for SymbolicEvaluationError {
    fn from(error: cedar_policy::PolicySetError) -> Self {
        SymbolicEvaluationError::PolicySetError(Box::new(error))
    }
}
