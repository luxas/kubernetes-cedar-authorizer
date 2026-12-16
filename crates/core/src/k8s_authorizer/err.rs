/// Why a request could not be evaluated. It carries text only: what failed inside an authorizer is in the text
/// of `Evaluation`, as that authorizer's own error says it.
#[derive(Debug, thiserror::Error)]
pub enum AuthorizerError {
    #[error("verb {0} is not supported")]
    UnsupportedVerb(String),
    #[error("invalid principal '{0}': {1}")]
    InvalidPrincipal(String, String),
    #[error("{0}")]
    Evaluation(String),
    #[error(transparent)]
    AuthorizerParseError(#[from] k8s_apiserver_authz::ParseError),
    #[error("Unexpected schema shape: {0}")]
    UnexpectedSchemaShape(String),
}
