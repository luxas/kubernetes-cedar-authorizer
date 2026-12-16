//! The requests of Kubernetes authorization, as the authorizer sees them.

use serde_json::Value;
use std::collections::BTreeMap;

pub use crate::facade::KubernetesAuthorizer;

/// One requirement of a field or label selector, as the SubjectAccessReview carries it
/// (`metav1.FieldSelectorRequirement`, `metav1.LabelSelectorRequirement`): the operator is `In`, `NotIn`,
/// `Exists` or `DoesNotExist`.
#[derive(Debug, Clone, PartialEq)]
pub struct SelectorRequirement {
    pub key: String,
    pub operator: String,
    pub values: Vec<String>,
}

/// Go `user.Info`, as far as policies see it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct UserInfo {
    pub username: String,
    pub uid: String,
    pub groups: Vec<String>,
    /// Go `user.Info.GetExtra`: SubjectAccessReview `spec.extra`, AdmissionRequest `userInfo.extra`.
    pub extra: BTreeMap<String, Vec<String>>,
}

/// Go `authorizer.Attributes` of a resource request.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Attributes {
    pub user: UserInfo,
    pub verb: String,
    pub api_group: String,
    pub resource: String,
    pub subresource: String,
    pub name: String,
    pub namespace: String,
    /// SubjectAccessReview `resourceAttributes.version`: the API version of the request, the version the
    /// objects of a read are shown to policies in.
    pub api_version: String,
    /// The requirements of the field and label selectors of a `list` or `watch` (AND'd). Requirements
    /// the webhook client could not express were already dropped there, since selectors only narrow.
    pub field_selector: Vec<SelectorRequirement>,
    pub label_selector: Vec<SelectorRequirement>,
}

/// What an `AuthorizationConditionsReview` carries: the fields of the `AdmissionRequest` the authorizer
/// reads. It has the admission operation, not the verb.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ConditionsData {
    pub user_info: UserInfo,
    /// `requestKind`: the group and version `object` and `oldObject` are in.
    pub request_kind_group: String,
    pub request_kind_version: String,
    /// `requestResource` and `requestSubResource`: what the request was made against.
    pub request_resource_group: String,
    pub request_resource: String,
    pub request_sub_resource: String,
    pub name: String,
    pub namespace: String,
    pub operation: String,
    /// `object`, JSON null if there is none.
    pub object: Value,
    /// `oldObject`, JSON null if there is none.
    pub old_object: Value,
}

/// Which resources the schema describes, and with which entity type.
#[derive(Debug, Clone, PartialEq)]
pub struct ResourceType {
    pub api_group: String,
    pub resource: String,
    pub subresource: String,
    /// Fully qualified entity type name, such as `core::configmaps`.
    pub entity_type: String,
}
