use std::collections::HashMap;
use std::fmt::Display;

use crate::cedar_authorizer::kube_invariants;

use super::err::AuthorizerError;
use cedar_policy_core::ast::{self, EntityUID};
use k8s_apiserver_authz::Attributes;

pub trait KubernetesAuthorizer: Sync {
    /// Determines whether the request is authorized.
    /// Returns a Response object with the decision, reason, and errors, or an unexpected error.
    fn is_authorized(
        &self,
        attrs: Attributes,
    ) -> impl std::future::Future<Output = Result<Response, AuthorizerError>> + Send;

    /// Convenience method that converts the Result<Response, AuthorizerError> into a Response.
    /// If the Result is an unexpected error, NoOpinion is returned, and the errors are added to the Response.
    /// If the Result is ok, the Response is returned as is.
    fn is_authorized_response(
        &self,
        attrs: Attributes,
    ) -> impl std::future::Future<Output = Response> + Send {
        async move { self.is_authorized(attrs).await.into() }
    }
}

#[derive(Debug)]
pub struct Response {
    pub decision: Decision,
    pub reason: Reason,
    pub errors: Vec<AuthorizerError>,
}

#[derive(Debug, PartialEq, Default)]
pub struct Reason(Option<String>);

impl Reason {
    pub fn unexpected_error() -> Self {
        "Got unexpected error".to_string().into()
    }
    pub fn allowed_by_policies(action: &str, policy_ids: &Vec<ast::PolicyID>) -> Self {
        format!("action {action} allowed by policies {policy_ids:?}").into()
    }
    /// A forbid matched outright. That is NoOpinion, not Deny: the policies did not allow the request, and the
    /// authorizers after this one decide.
    pub fn no_allow_or_forbid_matched(action: &str, policy_ids: &Vec<ast::PolicyID>) -> Self {
        format!(
            "action {action}: no allow policy matched, or a forbid policy matched (forbid policies {policy_ids:?})"
        )
        .into()
    }
    pub fn no_allow_policy_match(action: &str) -> Self {
        format!("no allow policy matched action {action}").into()
    }
    pub fn not_unconditionally_allowed(
        action: &str,
        conditions: &kube_invariants::PolicySet,
    ) -> Self {
        format!("action {action} is not unconditionally allowed. conditions: '{conditions}'").into()
    }
    pub fn with_cause(self, cause: Reason) -> Self {
        match (&self.0, &cause.0) {
            (Some(reason), Some(cause)) => format!("{reason}: {cause}").into(),
            (None, _) => cause,
            (_, None) => self,
        }
    }
}

impl From<String> for Reason {
    fn from(value: String) -> Self {
        Self(Some(value))
    }
}

impl Display for Reason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0.as_ref().unwrap_or(&"".to_string()))
    }
}

impl From<Result<Response, AuthorizerError>> for Response {
    fn from(value: Result<Response, AuthorizerError>) -> Self {
        match value {
            Ok(r) => r,
            Err(e) => Response {
                decision: Decision::NoOpinion,
                reason: Reason::unexpected_error(),
                errors: vec![e],
            },
        }
    }
}

impl Response {
    pub fn no_opinion() -> Self {
        Response {
            decision: Decision::NoOpinion,
            reason: Default::default(),
            errors: Default::default(),
        }
    }
    pub fn allow() -> Self {
        Response {
            decision: Decision::Allow,
            reason: Default::default(),
            errors: Default::default(),
        }
    }
    pub fn with_reason(self, reason: Reason) -> Self {
        Self {
            decision: self.decision,
            reason,
            errors: self.errors,
        }
    }
    pub fn with_errors(self, errors: impl IntoIterator<Item = AuthorizerError>) -> Self {
        Self {
            decision: self.decision,
            reason: self.reason,
            errors: errors.into_iter().collect(),
        }
    }
    pub fn conditional(
        policies: kube_invariants::PolicySet,
        unknown_jsonpaths_to_uid: HashMap<String, EntityUID>,
    ) -> Self {
        Self {
            decision: Decision::Conditional(policies, unknown_jsonpaths_to_uid),
            reason: Default::default(),
            errors: Default::default(),
        }
    }
}

#[derive(Debug, PartialEq)]
pub enum Decision {
    Allow,
    Conditional(kube_invariants::PolicySet, HashMap<String, EntityUID>),
    Deny,
    NoOpinion,
}

impl Display for Decision {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Decision::Allow => write!(f, "Decision::Allow"),
            Decision::Conditional(policies, unknown_jsonpaths_to_uid) => write!(
                f,
                r#"Decision::Conditional: {policies} ({unknown_jsonpaths_to_uid:?})"#
            ),
            Decision::Deny => write!(f, "Decision::Deny"),
            Decision::NoOpinion => write!(f, "Decision::NoOpinion"),
        }
    }
}
