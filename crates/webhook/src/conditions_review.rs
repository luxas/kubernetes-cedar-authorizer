//! `/conditionsreview`: the `AuthorizationConditionsReview` (`authorization.k8s.io/v1alpha1`) of Kubernetes
//! v1.38.0-rc.0, which the API server sends to have the conditions of a conditional decision evaluated against the
//! object of the request. The API server asks for conditional decisions only when this route is configured
//! (`conditionsReview` in the authorization configuration). CEL conditions never come here: the API server
//! evaluates them itself.
//!
//! The webhook evaluates the `cedar` conditions it wrote at authorization on the object of the admission request
//! (`CedarKubeAuthorizer::evaluate_conditions`), with the Namespace of the write when they need it
//! (`namespaces.rs`), and answers Allow, Deny or NoOpinion.

use std::sync::Arc;

use axum::{extract::Json, extract::State, http::StatusCode};
use kca_core::k8s_authorizer::{AuthorizationConditionsResponse, AuthorizationConditionsReview};

use crate::namespaces::Namespaces;
use crate::CedarKubeAuthorizer;

pub async fn conditions_review_handler(
    State((authorizer, namespaces)): State<(Arc<CedarKubeAuthorizer>, Arc<Namespaces>)>,
    Json(review): Json<AuthorizationConditionsReview>,
) -> Result<Json<AuthorizationConditionsReview>, (StatusCode, &'static str)> {
    let request = review.request.ok_or((
        StatusCode::BAD_REQUEST,
        "an AuthorizationConditionsReview without a request",
    ))?;
    let admission = request.admission_request.as_ref();
    let decision = authorizer
        .evaluate_conditions(&request.decision, admission, namespaces.as_ref())
        .await;
    Ok(Json(AuthorizationConditionsReview {
        api_version: review.api_version,
        kind: review.kind,
        request: None,
        response: Some(AuthorizationConditionsResponse {
            uid: admission.map(|a| a.uid.clone()).unwrap_or_default(),
            decision,
        }),
    }))
}
