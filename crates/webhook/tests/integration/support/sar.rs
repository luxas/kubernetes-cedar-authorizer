//! A SubjectAccessReview as the API server sends and receives it, derived by hand from the
//! `authorization.k8s.io/v1` API of Kubernetes v1.38 (`status.conditionalDecision`, `ConditionsAwareDecision`).
//!
//! The tests use this type, not the server's own, so that a renamed or dropped wire field fails them: the
//! server's type and a decode into it share the same serde code. Unknown fields are an error for the same
//! reason. The spec and the metadata are the types of `k8s-openapi`.
//!
//! shortcut: hand-derived. Use the SubjectAccessReview of kube-rs once it has the conditions fields.

use k8s_openapi::api::authorization::v1::SubjectAccessReviewSpec;
use k8s_openapi::apimachinery::pkg::apis::meta::v1::ObjectMeta;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const API_VERSION: &str = "authorization.k8s.io/v1";
pub const KIND: &str = "SubjectAccessReview";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SubjectAccessReview {
    pub api_version: String,
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metadata: Option<ObjectMeta>,
    /// The spec as a JSON value: the v1.38 `authorizationOptions` are not in the spec type of `k8s-openapi`.
    /// The webhook's answer carries no spec.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spec: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<SubjectAccessReviewStatus>,
}

impl SubjectAccessReview {
    /// A request: the `apiVersion` and `kind` of the API, the spec and no status.
    pub fn request(spec: &SubjectAccessReviewSpec) -> Self {
        Self {
            api_version: API_VERSION.into(),
            kind: KIND.into(),
            metadata: None,
            spec: Some(serde_json::to_value(spec).unwrap()),
            status: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SubjectAccessReviewStatus {
    pub allowed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub denied: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub evaluation_error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conditional_decision: Option<ConditionsAwareDecision>,
}

/// Go `ConditionsAwareDecision`: the member of its `type` is set.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ConditionsAwareDecision {
    pub r#type: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allow: Option<Empty>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deny: Option<Empty>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub no_opinion: Option<Empty>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conditions_map: Option<ConditionsMap>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub union: Option<Vec<ConditionsAwareDecision>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Empty {}

/// Go `ConditionsMap`: Deny > NoOpinion > Allow.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ConditionsMap {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deny_conditions: Option<Vec<Condition>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub no_opinion_conditions: Option<Vec<Condition>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allow_conditions: Option<Vec<Condition>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Condition {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub r#type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub condition: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}
