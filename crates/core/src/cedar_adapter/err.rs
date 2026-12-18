use cedar_policy_core::ast;
use cedar_policy_core::tpe::err::TpeError;

#[derive(Debug, thiserror::Error)]
pub enum SchemaError {
    #[error("{0}")]
    Parse(String),
    #[error(transparent)]
    SchemaError(Box<cedar_policy_core::validator::SchemaError>),
    #[error(transparent)]
    PolicySetError(#[from] cedar_policy_core::ast::PolicySetError),
    #[error("Schema rewrite error: {0}")]
    SchemaRewriteError(String),
    #[error("Resource type {0} not found in schema")]
    MissingResourceType(String),
    #[error("Policy {0} could error, although not allowed to")]
    PolicyCouldError(ast::PolicyID),
    #[error("Policy {0} contains the disallowed expression 'is k8s::Resource'")]
    IsK8sResourceDisallowed(ast::PolicyID),
    #[error("Policy {0} is not static, only static policies are allowed for now")]
    PolicyIsNotStatic(ast::PolicyID),
    #[error(
        "Policy {0} has an id that is not the name of a label key (at most 63 characters: letters, digits, '-', '_' or '.', with a letter or digit at both ends), so the API server would refuse its condition"
    )]
    PolicyIdIsNotAConditionId(ast::PolicyID),
    #[error(transparent)]
    EarlyEvaluationError(#[from] EarlyEvaluationError),
}

#[derive(Debug, thiserror::Error)]
pub enum EarlyEvaluationError {
    #[error("Unexpected residual form")]
    UnexpectedResidualForm,
    #[error("Policies could error, although not allowed to: {0:?}")]
    PolicyCouldError(Vec<ast::PolicyID>),
    #[error("TPE error: {0}")]
    TPEError(#[from] TpeError),
}

impl From<cedar_policy_core::validator::SchemaError> for SchemaError {
    fn from(errors: cedar_policy_core::validator::SchemaError) -> Self {
        SchemaError::SchemaError(Box::new(errors))
    }
}

// The errors of Cedar and of this adapter, as the text of an `AuthorizerError`: the interface of an authorizer names
// no Cedar type.
macro_rules! evaluation_error {
    ($($error:ty),* $(,)?) => {
        $(impl From<$error> for crate::k8s_authorizer::AuthorizerError {
            fn from(error: $error) -> Self {
                crate::k8s_authorizer::AuthorizerError::Evaluation(error.to_string())
            }
        })*
    };
}

evaluation_error!(
    cedar_policy_core::parser::err::ParseErrors,
    cedar_policy_core::validator::RequestValidationError,
    cedar_policy_core::tpe::err::TpeError,
    cedar_policy_core::tpe::err::EntitiesError,
    cedar_policy_core::ast::EntityAttrEvaluationError,
    EarlyEvaluationError,
    SchemaError,
    super::cel::CedarToCelError,
    serde_json::Error,
);
