//! AuthorizationConditionsReview types
//!
//! These types correspond to the Kubernetes AuthorizationConditionsReview API
//! for evaluating authorization conditions.

use k8s_openapi::apimachinery::pkg::apis::meta::v1::{ObjectMeta, Status};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

use super::extended_sar::SubjectAccessReviewConditionSet;

/// GroupVersionKind contains a group, version, and kind.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GroupVersionKind {
    /// Group is the API group.
    pub group: String,
    /// Version is the API version.
    pub version: String,
    /// Kind is the API kind.
    pub kind: String,
}

/// GroupVersionResource contains a group, version, and resource.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GroupVersionResource {
    /// Group is the API group.
    pub group: String,
    /// Version is the API version.
    pub version: String,
    /// Resource is the API resource.
    pub resource: String,
}

/// AuthorizationConditionsReview describes a request to evaluate authorization conditions.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthorizationConditionsReview {
    /// Standard object metadata.
    pub metadata: ObjectMeta,

    /// Request describes the attributes for the authorization conditions request.
    /// +optional
    #[serde(skip_serializing_if = "Option::is_none")]
    pub request: Option<AuthorizationConditionsRequest>,

    /// Response describes the attributes for the authorization conditions response.
    /// +optional
    #[serde(skip_serializing_if = "Option::is_none")]
    pub response: Option<AuthorizationConditionsResponse>,
}

/// AuthorizationConditionsRequest describes the authorization conditions request.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthorizationConditionsRequest {
    /// UID is an identifier for the individual request/response. It allows us to distinguish instances of requests which are
    /// otherwise identical (parallel requests, requests when earlier requests did not modify etc)
    /// The UID is meant to track the round trip (request/response) between the KAS and the WebHook, not the user request.
    /// It is suitable for correlating log entries between the webhook and apiserver, for either auditing or debugging.
    #[serde(rename = "UID")]
    pub uid: String,

    /// Kind is the fully-qualified type of object being submitted (for example, v1.Pod or autoscaling.v1.Scale)
    pub kind: GroupVersionKind,

    /// Resource is the fully-qualified resource being requested (for example, v1.pods)
    pub resource: GroupVersionResource,

    /// SubResource is the subresource being requested, if any (for example, "status" or "scale")
    /// +optional
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sub_resource: Option<String>,

    /// RequestKind is the fully-qualified type of the original API request (for example, v1.Pod or autoscaling.v1.Scale).
    /// If this is specified and differs from the value in "kind", an equivalent match and conversion was performed.
    ///
    /// For example, if deployments can be modified via apps/v1 and apps/v1beta1, and a webhook registered a rule of
    /// `apiGroups:["apps"], apiVersions:["v1"], resources: ["deployments"]` and `matchPolicy: Equivalent`,
    /// an API request to apps/v1beta1 deployments would be converted and sent to the webhook
    /// with `kind: {group:"apps", version:"v1", kind:"Deployment"}` (matching the rule the webhook registered for),
    /// and `requestKind: {group:"apps", version:"v1beta1", kind:"Deployment"}` (indicating the kind of the original API request).
    ///
    /// See documentation for the "matchPolicy" field in the webhook configuration type for more details.
    /// +optional
    #[serde(skip_serializing_if = "Option::is_none")]
    pub request_kind: Option<GroupVersionKind>,

    /// RequestResource is the fully-qualified resource of the original API request (for example, v1.pods).
    /// If this is specified and differs from the value in "resource", an equivalent match and conversion was performed.
    ///
    /// For example, if deployments can be modified via apps/v1 and apps/v1beta1, and a webhook registered a rule of
    /// `apiGroups:["apps"], apiVersions:["v1"], resources: ["deployments"]` and `matchPolicy: Equivalent`,
    /// an API request to apps/v1beta1 deployments would be converted and sent to the webhook
    /// with `resource: {group:"apps", version:"v1", resource:"deployments"}` (matching the resource the webhook registered for),
    /// and `requestResource: {group:"apps", version:"v1beta1", resource:"deployments"}` (indicating the resource of the original API request).
    ///
    /// See documentation for the "matchPolicy" field in the webhook configuration type.
    /// +optional
    #[serde(skip_serializing_if = "Option::is_none")]
    pub request_resource: Option<GroupVersionResource>,

    /// RequestSubResource is the name of the subresource of the original API request, if any (for example, "status" or "scale")
    /// If this is specified and differs from the value in "subResource", an equivalent match and conversion was performed.
    /// See documentation for the "matchPolicy" field in the webhook configuration type.
    /// +optional
    #[serde(skip_serializing_if = "Option::is_none")]
    pub request_sub_resource: Option<String>,

    /// Name is the name of the object as presented in the request.  On a CREATE operation, the client may omit name and
    /// rely on the server to generate the name.  If that is the case, this field will contain an empty string.
    /// +optional
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,

    /// Namespace is the namespace associated with the request (if any).
    /// +optional
    #[serde(skip_serializing_if = "Option::is_none")]
    pub namespace: Option<String>,

    /// Operation is the operation being performed. This may be different than the operation
    /// requested. e.g. a patch can result in either a CREATE or UPDATE Operation.
    pub operation: String,

    /// AuthorizationVerb is the verb used for authorization.
    pub authorization_verb: String,

    /// UserInfo is information about the requesting user
    pub user_info: k8s_openapi::api::authentication::v1::UserInfo,

    /// Object is the object from the incoming request.
    /// +optional
    #[serde(skip_serializing_if = "Option::is_none")]
    pub object: Option<serde_json::Value>,

    /// OldObject is the existing object. Only populated for DELETE and UPDATE requests.
    /// +optional
    #[serde(skip_serializing_if = "Option::is_none")]
    pub old_object: Option<serde_json::Value>,

    /// DryRun indicates that modifications will definitely not be persisted for this request.
    /// Defaults to false.
    /// +optional
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dry_run: Option<bool>,

    /// Options is the operation option structure of the operation being performed.
    /// e.g. `meta.k8s.io/v1.DeleteOptions` or `meta.k8s.io/v1.CreateOptions`. This may be
    /// different than the options the caller provided. e.g. for a patch request the performed
    /// Operation might be a CREATE, in which case the Options will a
    /// `meta.k8s.io/v1.CreateOptions` even though the caller provided `meta.k8s.io/v1.PatchOptions`.
    /// +optional
    #[serde(skip_serializing_if = "Option::is_none")]
    pub options: Option<serde_json::Value>,

    /// ConditionSet is the condition set to evaluate.
    pub condition_set: SubjectAccessReviewConditionSet,
}


/// AuthorizationConditionsResponse describes an authorization conditions response.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthorizationConditionsResponse {
    /// UID is an identifier for the individual request/response.
    /// This must be copied over from the corresponding AuthorizationConditionsRequest.
    pub uid: String,

    /// Allowed indicates whether or not the request is authorized according to the authorization conditions.
    /// Mutually exclusive with Denied.
    /// Allowed=false and Denied=false means that the authorizer has no NoOpinion on the request.
    pub allowed: bool,

    /// Denied indicates whether or not the request is denied according to the authorization conditions.
    /// Mutually exclusive with Allowed.
    /// Allowed=false and Denied=false means that the authorizer has no NoOpinion on the request.
    pub denied: bool,

    /// Result contains extra details into why an authorization conditions request was denied.
    /// This field IS NOT consulted in any way if "Allowed" is "true".
    /// +optional
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Status>,

    /// AuditAnnotations is an unstructured key value map set by remote admission controller (e.g. error=image-blacklisted).
    /// MutatingAdmissionWebhook and ValidatingAdmissionWebhook admission controller will prefix the keys with
    /// admission webhook name (e.g. imagepolicy.example.com/error=image-blacklisted). AuditAnnotations will be provided by
    /// the admission webhook to add additional context to the audit log for this request.
    /// +optional
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audit_annotations: Option<HashMap<String, String>>,

    /// Warnings is a list of warning messages to return to the requesting API client.
    /// Warning messages describe a problem the client making the API request should correct or be aware of.
    /// Limit warnings to 120 characters if possible.
    /// Warnings over 256 characters and large numbers of warnings may be truncated.
    /// +optional
    #[serde(skip_serializing_if = "Option::is_none")]
    pub warnings: Option<Vec<String>>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_serialization() {
        let review = AuthorizationConditionsReview {
            metadata: ObjectMeta::default(),
            request: Some(AuthorizationConditionsRequest {
                uid: "test-uid".to_string(),
                kind: GroupVersionKind {
                    group: "apps".to_string(),
                    version: "v1".to_string(),
                    kind: "Deployment".to_string(),
                },
                resource: GroupVersionResource {
                    group: "apps".to_string(),
                    version: "v1".to_string(),
                    resource: "deployments".to_string(),
                },
                sub_resource: None,
                request_kind: None,
                request_resource: None,
                request_sub_resource: None,
                name: Some("test-deployment".to_string()),
                namespace: Some("default".to_string()),
                operation: "CREATE".to_string(),
                authorization_verb: "create".to_string(),
                user_info: k8s_openapi::api::authentication::v1::UserInfo {
                    username: Some("test-user".to_string()),
                    uid: Some("user-uid".to_string()),
                    groups: Some(vec!["system:authenticated".to_string()]),
                    extra: None,
                },
                object: Some(serde_json::json!({"apiVersion": "apps/v1", "kind": "Deployment"})),
                old_object: None,
                dry_run: None,
                options: None,
                condition_set: SubjectAccessReviewConditionSet {
                    allowed: false,
                    denied: false,
                    failure_mode: None,
                    conditions: None,
                },
            }),
            response: Some(AuthorizationConditionsResponse {
                uid: "test-uid".to_string(),
                allowed: true,
                denied: false,
                result: None,
                audit_annotations: None,
                warnings: None,
            }),
        };

        let json = serde_json::to_string(&review).unwrap();
        println!("Serialized: {}", json);

        let deserialized: AuthorizationConditionsReview = serde_json::from_str(&json).unwrap();
        assert_eq!(review, deserialized);
    }
}

