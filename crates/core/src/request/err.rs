/// A SubjectAccessReview that cannot be read as the attributes of a request.
#[derive(Debug, thiserror::Error)]
pub enum ParseError {
    #[error("invalid verb '{0}': {1}")]
    InvalidVerb(String, String),
    #[error("invalid value selector (where wildcard is denoted by *) '{0}': {1}")]
    InvalidStarWildcardSelector(String, String),
    #[error("invalid resource '{0}': {1}")]
    InvalidResource(String, String),
    #[error("invalid subresource '{0}': {1}")]
    InvalidSubresource(String, String),
    #[error("invalid username '{0}': {1}")]
    InvalidUsername(String, String),
    #[error("invalid subject access review: {0}")]
    InvalidSubjectAccessReview(String),
    #[error("invalid field selector requirement: {0}")]
    InvalidFieldSelectorRequirement(String),
    #[error("invalid label selector requirement: {0}")]
    InvalidLabelSelectorRequirement(String),
}
