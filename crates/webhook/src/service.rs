//! The two reviews the webhook answers, from the bytes of a request body to the status and body of the reply,
//! without HTTP: `/authorize` (a SubjectAccessReview) and `/conditionsreview` (the `AuthorizationConditionsReview`,
//! `authorization.k8s.io/v1alpha1`, of Kubernetes v1.38.0-rc.0, which the API server sends to have the conditions of
//! a conditional decision evaluated against the object of the request; it asks for conditional decisions only when
//! that route is configured, `conditionsReview` in the authorization configuration). A body that is not such a
//! review is HTTP 400; a review the authorizer cannot evaluate is HTTP 500, with the error as the body.

use kca_core::cedar_adapter::PolicySet;
use kca_core::cedar_authorizer;
use kca_core::k8s_authorizer::{
    AuthorizationConditionsResponse, AuthorizationConditionsReview, SubjectAccessReview,
};
use kca_symcc::{PoolSource, SelectorChecker};

use crate::namespaces::Namespaces;

pub type CedarKubeAuthorizer = cedar_authorizer::CedarKubeAuthorizer<SelectorChecker<PoolSource>>;

/// The status and the body of a reply.
pub struct Reply {
    pub status: u16,
    pub body: Vec<u8>,
    /// The body is JSON, else text.
    pub json: bool,
}

impl Reply {
    fn json(value: &impl serde::Serialize) -> Reply {
        match serde_json::to_vec(value) {
            Ok(body) => Reply {
                status: 200,
                body,
                json: true,
            },
            Err(error) => Reply::text(500, error.to_string()),
        }
    }

    pub fn text(status: u16, text: impl Into<String>) -> Reply {
        Reply {
            status,
            body: text.into().into_bytes(),
            json: false,
        }
    }
}

pub struct Service {
    authorizer: CedarKubeAuthorizer,
    namespaces: Namespaces,
}

impl Service {
    /// `reads` asks the solver about the objects of the reads that partial evaluation leaves open.
    pub fn new(
        policies: PolicySet,
        reads: SelectorChecker<PoolSource>,
        namespaces: Namespaces,
    ) -> Service {
        Service {
            authorizer: CedarKubeAuthorizer::new(policies, reads),
            namespaces,
        }
    }

    pub async fn authorize(&self, body: &[u8]) -> Reply {
        let review: SubjectAccessReview = match serde_json::from_slice(body) {
            Ok(review) => review,
            Err(error) => return Reply::text(400, error.to_string()),
        };
        match kca_core::review::authorize(review, &self.authorizer).await {
            Ok(answer) => Reply::json(&answer),
            Err(error) => {
                tracing::error!("/authorize: {error}");
                Reply::text(500, error.to_string())
            }
        }
    }

    /// The conditions this webhook wrote at authorization, evaluated on the object of the write, with the Namespace
    /// of the write when they need it (`CedarKubeAuthorizer::evaluate_conditions`): Allow, Deny or NoOpinion.
    pub async fn conditions_review(&self, body: &[u8]) -> Reply {
        let review: AuthorizationConditionsReview = match serde_json::from_slice(body) {
            Ok(review) => review,
            Err(error) => return Reply::text(400, error.to_string()),
        };
        let Some(request) = review.request else {
            return Reply::text(400, "an AuthorizationConditionsReview without a request");
        };
        let admission = request.admission_request.as_ref();
        let decision = self
            .authorizer
            .evaluate_conditions(&request.decision, admission, &self.namespaces)
            .await;
        Reply::json(&AuthorizationConditionsReview {
            api_version: review.api_version,
            kind: review.kind,
            request: None,
            response: Some(AuthorizationConditionsResponse {
                uid: admission.map(|a| a.uid.clone()).unwrap_or_default(),
                decision,
            }),
        })
    }
}
