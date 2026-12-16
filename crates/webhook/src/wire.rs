//! The wire types of the two reviews, as Kubernetes v1.38.0-rc.0 sends and reads them.
//!
//! Go: `staging/src/k8s.io/api/authorization/v1/types.go` (`SubjectAccessReview`,
//! `ConditionsAwareDecision`, `Condition`), `authorization/v1alpha1/types.go`
//! (`AuthorizationConditionsReview`), `authorization/v1/util.go` (`SupportsConditionalAuthorization`),
//! `admission/v1` (`AdmissionRequest`). Only what the authorizer reads is declared; unknown fields are
//! ignored, as the Go decoder does.

use kca_core::conditions_aware_decision::ConditionsAwareDecision;
use kca_core::conditions_map::{Condition, ConditionsMap};
use kca_core::decision::Decision;
use kca_core::kubernetes::{Attributes, ConditionsData, SelectorRequirement, UserInfo};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

pub const SAR_API_VERSION: &str = "authorization.k8s.io/v1";
pub const SAR_KIND: &str = "SubjectAccessReview";
pub const ACR_API_VERSION: &str = "authorization.k8s.io/v1alpha1";
pub const ACR_KIND: &str = "AuthorizationConditionsReview";

/// `conditionsmap.go` `MaxConditionsPerMap`: at most 128 conditions in the three lists together.
pub const MAXIMUM_CONDITIONS: usize = 128;
/// `types.go` `Condition.condition`: `maxBytes=10240`.
pub const MAXIMUM_CONDITION_BYTES: usize = 10240;
/// `types.go` `Condition.description`: `maxBytes=1024`.
pub const MAXIMUM_DESCRIPTION_BYTES: usize = 1024;

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct TypeMeta {
    pub api_version: String,
    pub kind: String,
}

// ---------------------------------------------------------------------------------------------
// SubjectAccessReview

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct SubjectAccessReview {
    #[serde(flatten)]
    pub type_meta: TypeMeta,
    pub spec: SubjectAccessReviewSpec,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct SubjectAccessReviewSpec {
    pub resource_attributes: Option<ResourceAttributes>,
    pub user: Option<String>,
    pub groups: Option<Vec<String>>,
    pub extra: Option<BTreeMap<String, Option<Vec<String>>>>,
    pub uid: Option<String>,
    pub authorization_options: Option<AuthorizationOptions>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ResourceAttributes {
    pub namespace: Option<String>,
    pub verb: Option<String>,
    pub group: Option<String>,
    pub resource: Option<String>,
    pub subresource: Option<String>,
    pub name: Option<String>,
    pub version: Option<String>,
    pub field_selector: Option<SelectorAttributes>,
    pub label_selector: Option<SelectorAttributes>,
}

/// `FieldSelectorAttributes` and `LabelSelectorAttributes`: the `requirements`; `rawSelector` is ignored (the
/// API server's webhook client always sends the parsed requirements, and webhooks are told to ignore the raw form).
#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct SelectorAttributes {
    pub requirements: Option<Vec<SelectorRequirementWire>>,
}

/// `metav1.FieldSelectorRequirement` / `metav1.LabelSelectorRequirement`.
#[derive(Deserialize, Default)]
#[serde(default)]
pub struct SelectorRequirementWire {
    pub key: Option<String>,
    pub operator: Option<String>,
    pub values: Option<Vec<String>>,
}

fn requirements(selector: Option<SelectorAttributes>) -> Vec<SelectorRequirement> {
    selector
        .and_then(|selector| selector.requirements)
        .unwrap_or_default()
        .into_iter()
        .map(|requirement| SelectorRequirement {
            key: requirement.key.unwrap_or_default(),
            operator: requirement.operator.unwrap_or_default(),
            values: requirement.values.unwrap_or_default(),
        })
        .collect()
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct AuthorizationOptions {
    pub handled_decision_types: Option<Vec<String>>,
}

impl AuthorizationOptions {
    /// Go `SupportsConditionalAuthorization`: a superset of `{Allow, Deny, NoOpinion, ConditionsMap,
    /// Union}`. Anything less is a client that understands no conditions: it gets the fold.
    pub fn supports_conditional_authorization(options: &Option<AuthorizationOptions>) -> bool {
        let Some(types) = options
            .as_ref()
            .and_then(|options| options.handled_decision_types.as_ref())
        else {
            return false;
        };
        let handled: BTreeSet<&str> = types.iter().map(String::as_str).collect();
        ["Allow", "Deny", "NoOpinion", "ConditionsMap", "Union"]
            .iter()
            .all(|required| handled.contains(required))
    }
}

fn user_info(
    username: Option<String>,
    uid: Option<String>,
    groups: Option<Vec<String>>,
    extra: Option<BTreeMap<String, Option<Vec<String>>>>,
) -> UserInfo {
    UserInfo {
        username: username.unwrap_or_default(),
        uid: uid.unwrap_or_default(),
        groups: groups.unwrap_or_default(),
        extra: extra
            .unwrap_or_default()
            .into_iter()
            .map(|(key, values)| (key, values.unwrap_or_default()))
            .collect(),
    }
}

impl SubjectAccessReviewSpec {
    /// The attributes of a resource request; `None` for a non-resource request (out of scope).
    pub fn into_attributes(self) -> Option<Attributes> {
        let resource_attributes = self.resource_attributes?;
        Some(Attributes {
            user: user_info(self.user, self.uid, self.groups, self.extra),
            verb: resource_attributes.verb.unwrap_or_default(),
            api_group: resource_attributes.group.unwrap_or_default(),
            resource: resource_attributes.resource.unwrap_or_default(),
            subresource: resource_attributes.subresource.unwrap_or_default(),
            name: resource_attributes.name.unwrap_or_default(),
            namespace: resource_attributes.namespace.unwrap_or_default(),
            api_version: resource_attributes.version.unwrap_or_default(),
            field_selector: requirements(resource_attributes.field_selector),
            label_selector: requirements(resource_attributes.label_selector),
        })
    }
}

/// The `status` of an unconditional decision: Go `SubjectAccessReviewStatus`.
pub fn unconditional_status(decision: Decision) -> Value {
    match decision {
        Decision::Allow => json!({"allowed": true, "reason": "allowed by the Cedar policies"}),
        Decision::Deny => {
            json!({"allowed": false, "denied": true, "reason": "denied by the Cedar policies"})
        }
        Decision::NoOpinion => json!({"allowed": false}),
    }
}

/// The `status` of a conditional decision. `allowed`, `denied`, `reason` and `evaluationError` have
/// their zero values (`validation.go`), the decision is in `conditionalDecision`.
pub fn conditional_status(conditions_map: &ConditionsMap) -> Value {
    json!({"allowed": false, "conditionalDecision": conditions_map_json(conditions_map)})
}

// ---------------------------------------------------------------------------------------------
// ConditionsAwareDecision

fn condition_json(condition: &Condition) -> Value {
    let mut fields = serde_json::Map::new();
    fields.insert("id".into(), json!(condition.id));
    if !condition.r#type.is_empty() {
        fields.insert("type".into(), json!(condition.r#type));
    }
    if !condition.condition.is_empty() {
        fields.insert("condition".into(), json!(condition.condition));
    }
    if !condition.description.is_empty() {
        fields.insert("description".into(), json!(condition.description));
    }
    Value::Object(fields)
}

/// Go `ConditionsAwareDecision` of type `ConditionsMap`.
pub fn conditions_map_json(conditions_map: &ConditionsMap) -> Value {
    let mut map = serde_json::Map::new();
    for (name, conditions) in [
        ("denyConditions", &conditions_map.deny_conditions),
        ("noOpinionConditions", &conditions_map.no_opinion_conditions),
        ("allowConditions", &conditions_map.allow_conditions),
    ] {
        if !conditions.is_empty() {
            map.insert(
                name.into(),
                Value::Array(conditions.iter().map(condition_json).collect()),
            );
        }
    }
    json!({"type": "ConditionsMap", "conditionsMap": Value::Object(map)})
}

/// Go `ConditionsAwareDecision` of an unconditional decision: the member of its type is set (`{}`).
pub fn unconditional_decision_json(decision: Decision) -> Value {
    match decision {
        Decision::Allow => json!({"type": "Allow", "allow": {}}),
        Decision::Deny => json!({"type": "Deny", "deny": {}}),
        Decision::NoOpinion => json!({"type": "NoOpinion", "noOpinion": {}}),
    }
}

/// Is `value` a domain-prefixed label key (`prefix/name`, Go `validation.IsDomainPrefixedKey`)?
fn is_domain_prefixed_key(value: &str) -> bool {
    let name_ok = |name: &str| {
        let bytes = name.as_bytes();
        !bytes.is_empty()
            && bytes.len() <= 63
            && bytes[0].is_ascii_alphanumeric()
            && bytes[bytes.len() - 1].is_ascii_alphanumeric()
            && bytes
                .iter()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
    };
    let prefix_ok = |prefix: &str| {
        !prefix.is_empty()
            && prefix.len() <= 253
            && prefix.split('.').all(|label| {
                let bytes = label.as_bytes();
                !bytes.is_empty()
                    && bytes[0].is_ascii_lowercase() | bytes[0].is_ascii_digit()
                    && bytes[bytes.len() - 1].is_ascii_lowercase()
                        | bytes[bytes.len() - 1].is_ascii_digit()
                    && bytes
                        .iter()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-')
            })
    };
    match value.split_once('/') {
        Some((prefix, name)) => prefix_ok(prefix) && name_ok(name),
        None => false,
    }
}

/// Is the map one the API server accepts as it is (Go `ConditionsAwareDecisionConditionsMap` and
/// `validateConditions`, `conditionsmap.go`)? At most 128 conditions in total, at least one Deny or
/// Allow condition (a map of NoOpinion conditions only is NoOpinion), ids unique across the three
/// lists, ids and set types domain-prefixed label keys, the text at most 10240 bytes, the
/// description at most 1024. A map that is not is not sent: the caller folds it instead.
pub fn conditions_map_is_valid(conditions_map: &ConditionsMap) -> bool {
    let lists = [
        &conditions_map.deny_conditions,
        &conditions_map.no_opinion_conditions,
        &conditions_map.allow_conditions,
    ];
    let total: usize = lists.iter().map(|list| list.len()).sum();
    if total > MAXIMUM_CONDITIONS
        || (conditions_map.deny_conditions.is_empty() && conditions_map.allow_conditions.is_empty())
    {
        return false;
    }
    let mut ids = BTreeSet::new();
    for list in lists {
        for condition in list {
            if !is_domain_prefixed_key(&condition.id)
                || !ids.insert(condition.id.as_str())
                || !(condition.r#type.is_empty() || is_domain_prefixed_key(&condition.r#type))
                || condition.condition.len() > MAXIMUM_CONDITION_BYTES
                || condition.description.len() > MAXIMUM_DESCRIPTION_BYTES
            {
                return false;
            }
        }
    }
    true
}

// ---------------------------------------------------------------------------------------------
// AuthorizationConditionsReview

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct AuthorizationConditionsReview {
    #[serde(flatten)]
    pub type_meta: TypeMeta,
    pub request: Option<AuthorizationConditionsRequest>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct AuthorizationConditionsRequest {
    pub decision: Option<WireDecision>,
    pub admission_request: Option<AdmissionRequest>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct WireDecision {
    pub r#type: String,
    pub conditions_map: Option<WireConditionsMap>,
    pub union: Option<Vec<NamedDecision>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NamedDecision {
    pub authorizer_name: String,
    pub decision: WireDecision,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct WireConditionsMap {
    pub deny_conditions: Option<Vec<WireCondition>>,
    pub no_opinion_conditions: Option<Vec<WireCondition>>,
    pub allow_conditions: Option<Vec<WireCondition>>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct WireCondition {
    pub id: String,
    pub condition: String,
    pub r#type: String,
    pub description: String,
}

impl WireConditionsMap {
    fn into_core(self) -> ConditionsMap {
        let convert = |list: Option<Vec<WireCondition>>| {
            list.unwrap_or_default()
                .into_iter()
                .map(|c| Condition {
                    id: c.id,
                    r#type: c.r#type,
                    condition: c.condition,
                    description: c.description,
                })
                .collect()
        };
        ConditionsMap {
            deny_conditions: convert(self.deny_conditions),
            no_opinion_conditions: convert(self.no_opinion_conditions),
            allow_conditions: convert(self.allow_conditions),
        }
    }
}

impl WireDecision {
    /// The decision as the core type; `None` for a type this version does not know or a variant
    /// whose member is missing.
    pub fn into_core(self) -> Option<ConditionsAwareDecision> {
        match self.r#type.as_str() {
            "Allow" => Some(ConditionsAwareDecision::Unconditional(Decision::Allow)),
            "Deny" => Some(ConditionsAwareDecision::Unconditional(Decision::Deny)),
            "NoOpinion" => Some(ConditionsAwareDecision::Unconditional(Decision::NoOpinion)),
            "ConditionsMap" => self
                .conditions_map
                .map(|map| ConditionsAwareDecision::ConditionsMap(map.into_core())),
            "Union" => {
                let mut inner = Vec::new();
                for named in self.union? {
                    inner.push((named.authorizer_name, named.decision.into_core()?));
                }
                Some(ConditionsAwareDecision::Union(inner))
            }
            _ => None,
        }
    }
}

/// `admission/v1` `AdmissionRequest`, as far as the conditions are evaluated against it.
#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct AdmissionRequest {
    pub uid: String,
    pub request_kind: Option<GroupVersion>,
    pub request_resource: Option<GroupVersion>,
    pub request_sub_resource: Option<String>,
    pub name: Option<String>,
    pub namespace: Option<String>,
    pub operation: Option<String>,
    pub user_info: Option<WireUserInfo>,
    pub object: Value,
    pub old_object: Value,
}

/// `GroupVersionKind` and `GroupVersionResource`: the one a request has the fields of.
#[derive(Deserialize, Default)]
#[serde(default)]
pub struct GroupVersion {
    pub group: String,
    pub version: String,
    pub resource: String,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct WireUserInfo {
    pub username: Option<String>,
    pub uid: Option<String>,
    pub groups: Option<Vec<String>>,
    pub extra: Option<BTreeMap<String, Option<Vec<String>>>>,
}

impl AdmissionRequest {
    pub fn username(&self) -> String {
        self.user_info
            .as_ref()
            .and_then(|user| user.username.clone())
            .unwrap_or_default()
    }

    pub fn into_conditions_data(self) -> ConditionsData {
        let user = self.user_info.unwrap_or_default();
        let kind = self.request_kind.unwrap_or_default();
        let resource = self.request_resource.unwrap_or_default();
        ConditionsData {
            user_info: user_info(user.username, user.uid, user.groups, user.extra),
            request_kind_group: kind.group,
            request_kind_version: kind.version,
            request_resource_group: resource.group,
            request_resource: resource.resource,
            request_sub_resource: self.request_sub_resource.unwrap_or_default(),
            name: self.name.unwrap_or_default(),
            namespace: self.namespace.unwrap_or_default(),
            operation: self.operation.unwrap_or_default(),
            object: self.object,
            old_object: self.old_object,
        }
    }
}

/// The body of the answer to an `AuthorizationConditionsReview`: `apiVersion` and `kind` echoed, the
/// uid copied, an unconditional decision.
pub fn conditions_response(api_version: &str, kind: &str, uid: &str, decision: Decision) -> Value {
    json!({
        "apiVersion": api_version,
        "kind": kind,
        "response": {"uid": uid, "decision": unconditional_decision_json(decision)},
    })
}
