//! The errors of Cedar and of this authorizer's use of it, as the text of an `AuthorizerError`: the interface of
//! an authorizer names no Cedar type.

use crate::k8s_authorizer::AuthorizerError;

#[derive(Debug, thiserror::Error)]
pub enum SymbolicEvaluationError {
    #[error(transparent)]
    SymccError(Box<cedar_policy_symcc::err::Error>),
    #[error(transparent)]
    PolicySetError(Box<cedar_policy::PolicySetError>),
    #[error(transparent)]
    SolverFactoryError(#[from] super::symcc::SolverFactoryError),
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

macro_rules! evaluation_error {
    ($($error:ty),* $(,)?) => {
        $(impl From<$error> for AuthorizerError {
            fn from(error: $error) -> Self {
                AuthorizerError::Evaluation(error.to_string())
            }
        })*
    };
}

evaluation_error!(
    cedar_policy_core::parser::err::ParseErrors,
    cedar_policy_core::validator::RequestValidationError,
    cedar_policy_core::tpe::err::TPEError,
    cedar_policy_core::tpe::err::EntitiesError,
    cedar_policy_core::ast::EntityAttrEvaluationError,
    crate::cedar_adapter::EarlyEvaluationError,
    crate::cedar_adapter::SchemaError,
    crate::cedar_adapter::cel::CedarToCelError,
    serde_json::Error,
    SymbolicEvaluationError,
);
