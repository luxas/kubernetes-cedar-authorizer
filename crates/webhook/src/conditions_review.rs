//! `/conditionsreview`: the `AuthorizationConditionsReview` (`authorization.k8s.io/v1alpha1`) of Kubernetes
//! v1.38.0-rc.0, which the API server sends to have the conditions of a conditional decision evaluated against the
//! object of the request. The API server asks for conditional decisions only when this route is configured
//! (`conditionsReview` in the authorization configuration). CEL conditions never come here: the API server
//! evaluates them itself.
//!
//! shortcut: the webhook does not evaluate its Cedar conditions yet; every review is answered with the decision
//! the conditions fail closed to (Deny if one could deny, else NoOpinion). Evaluating them is a later step.

use axum::{extract::Json, http::StatusCode};
use kca_core::k8s_authorizer::{ConditionsAwareDecision, FailureDecision};
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthorizationConditionsReview {
    api_version: String,
    kind: String,
    request: Option<AuthorizationConditionsRequest>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AuthorizationConditionsRequest {
    decision: ConditionsAwareDecision,
    admission_request: Option<AdmissionRequest>,
}

#[derive(Deserialize)]
struct AdmissionRequest {
    #[serde(default)]
    uid: String,
}

pub async fn conditions_review_handler(
    Json(review): Json<AuthorizationConditionsReview>,
) -> Result<Json<Value>, (StatusCode, &'static str)> {
    let request = review.request.ok_or((
        StatusCode::BAD_REQUEST,
        "an AuthorizationConditionsReview without a request",
    ))?;
    let uid = request
        .admission_request
        .map(|admission| admission.uid)
        .unwrap_or_default();
    let decision = match request.decision.failure_decision() {
        FailureDecision::Deny => json!({"type": "Deny", "deny": {}}),
        FailureDecision::NoOpinion => json!({"type": "NoOpinion", "noOpinion": {}}),
    };
    Ok(Json(json!({
        "apiVersion": review.api_version,
        "kind": review.kind,
        "response": {"uid": uid, "decision": decision},
    })))
}
