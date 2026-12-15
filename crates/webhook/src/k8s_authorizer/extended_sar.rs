//! Extended SubjectAccessReview and SubjectAccessReviewStatus types
//!
//! These are copies of the k8s-openapi types with additional fields added.
//! This is simpler than composition when you need to modify the types directly.

use k8s_openapi::api::authorization::v1::SubjectAccessReviewSpec;
use k8s_openapi::apimachinery::pkg::apis::meta::v1::ObjectMeta;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Extended SubjectAccessReviewStatus with additional fields
///
/// This is a copy of `k8s_openapi::api::authorization::v1::SubjectAccessReviewStatus`
/// with your new fields added.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SubjectAccessReviewStatus {
    /// Allowed is required. True if the action would be allowed, false otherwise.
    pub allowed: bool,

    /// Denied is optional. True if the action would be denied, otherwise false.
    pub denied: Option<bool>,

    /// EvaluationError is an indication that some error occurred during the authorization check.
    pub evaluation_error: Option<String>,

    /// Reason is optional. It indicates why a request was allowed or denied.
    pub reason: Option<String>,

    /// ConditionsChain is an ordered list of condition sets, where every item of the list represents one authorizer's ConditionSet response.
    /// When evaluating the conditions, the first condition set must be evaluated as a whole first, and only if that condition set
    /// evaluates to NoOpinion, can the subsequent condition sets be evaluated.
    ///
    /// When ConditionsChain is non-null, Allowed and Denied must be false.
    ///
    /// +optional
    pub conditions_chain: Option<Vec<SubjectAccessReviewConditionSet>>,
}

/// SubjectAccessReviewConditionSet represents one authorizer's condition set response.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubjectAccessReviewConditionSet {
    /// Allowed specifies whether this condition set is unconditionally allowed.
    /// Mutually exclusive with Denied and Conditions.
    pub allowed: bool,

    /// Denied specifies whether this condition set is unconditionally denied.
    /// Mutually exclusive with Allowed and Conditions.
    pub denied: bool,

    /// FailureMode specifies the failure mode for this condition set.
    /// Only relevant if the conditions are non-null.
    /// +optional
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failure_mode: Option<String>,

    /// Conditions is an unordered set of conditions that should be evaluated against admission attributes, to determine
    /// whether this authorizer allows the request.
    /// Mutually exclusive with Allowed and Denied.
    ///
    /// +optional
    #[serde(skip_serializing_if = "Option::is_none")]
    pub conditions: Option<Vec<SubjectAccessReviewCondition>>,
}

/// SubjectAccessReviewCondition represents a single condition that should be evaluated.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubjectAccessReviewCondition {
    /// ID is a unique identifier for this condition.
    pub id: String,

    /// Effect specifies the effect of this condition.
    pub effect: SubjectAccessReviewConditionEffect,

    /// Type is the type of condition.
    pub r#type: String,

    /// Condition is the CEL expression or other condition string that should be evaluated.
    pub condition: String,

    /// Description is an optional human-readable description of the condition.
    /// +optional
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// SubjectAccessReviewConditionEffect specifies the effect of a condition.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub enum SubjectAccessReviewConditionEffect {
    /// Allow means the condition allows the request.
    Allow,
    /// DenyRequest means the condition denies the request (short-circuit).
    DenyRequest,
    /// DenyNoOpinion means the condition denies the request but doesn't short-circuit.
    DenyNoOpinion,
}

impl Serialize for SubjectAccessReviewStatus {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        use serde::ser::SerializeStruct;

        let field_count = 1 // allowed
            + self.denied.as_ref().map_or(0, |_| 1)
            + self.evaluation_error.as_ref().map_or(0, |_| 1)
            + self.reason.as_ref().map_or(0, |_| 1)
            + self.conditions_chain.as_ref().map_or(0, |_| 1);

        let mut state = serializer.serialize_struct("SubjectAccessReviewStatus", field_count)?;
        state.serialize_field("allowed", &self.allowed)?;
        if let Some(value) = &self.denied {
            state.serialize_field("denied", value)?;
        }
        if let Some(value) = &self.evaluation_error {
            state.serialize_field("evaluationError", value)?;
        }
        if let Some(value) = &self.reason {
            state.serialize_field("reason", value)?;
        }
        if let Some(value) = &self.conditions_chain {
            state.serialize_field("conditionsChain", value)?;
        }
        state.end()
    }
}

impl<'de> Deserialize<'de> for SubjectAccessReviewStatus {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        #[allow(non_camel_case_types)]
        enum Field {
            Key_allowed,
            Key_denied,
            Key_evaluation_error,
            Key_reason,
            Key_conditions_chain,
            Other,
        }

        impl<'de> Deserialize<'de> for Field {
            fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
            where
                D: Deserializer<'de>,
            {
                struct Visitor;

                impl serde::de::Visitor<'_> for Visitor {
                    type Value = Field;

                    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                        f.write_str("field identifier")
                    }

                    fn visit_str<E>(self, v: &str) -> Result<Self::Value, E>
                    where
                        E: serde::de::Error,
                    {
                        Ok(match v {
                            "allowed" => Field::Key_allowed,
                            "denied" => Field::Key_denied,
                            "evaluationError" => Field::Key_evaluation_error,
                            "reason" => Field::Key_reason,
                            "conditionsChain" => Field::Key_conditions_chain,
                            _ => Field::Other,
                        })
                    }
                }

                deserializer.deserialize_identifier(Visitor)
            }
        }

        struct Visitor;

        impl<'de> serde::de::Visitor<'de> for Visitor {
            type Value = SubjectAccessReviewStatus;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("SubjectAccessReviewStatus")
            }

            fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
            where
                A: serde::de::MapAccess<'de>,
            {
                let mut value_allowed: Option<bool> = None;
                let mut value_denied: Option<bool> = None;
                let mut value_evaluation_error: Option<String> = None;
                let mut value_reason: Option<String> = None;
                let mut value_conditions_chain: Option<Vec<SubjectAccessReviewConditionSet>> = None;

                while let Some(key) = serde::de::MapAccess::next_key::<Field>(&mut map)? {
                    match key {
                        Field::Key_allowed => {
                            value_allowed = Some(serde::de::MapAccess::next_value(&mut map)?)
                        }
                        Field::Key_denied => {
                            value_denied = Some(serde::de::MapAccess::next_value(&mut map)?)
                        }
                        Field::Key_evaluation_error => {
                            value_evaluation_error =
                                Some(serde::de::MapAccess::next_value(&mut map)?)
                        }
                        Field::Key_reason => {
                            value_reason = Some(serde::de::MapAccess::next_value(&mut map)?)
                        }
                        Field::Key_conditions_chain => {
                            value_conditions_chain =
                                Some(serde::de::MapAccess::next_value(&mut map)?)
                        }
                        Field::Other => {
                            let _: serde::de::IgnoredAny =
                                serde::de::MapAccess::next_value(&mut map)?;
                        }
                    }
                }

                Ok(SubjectAccessReviewStatus {
                    allowed: value_allowed.unwrap_or_default(),
                    denied: value_denied,
                    evaluation_error: value_evaluation_error,
                    reason: value_reason,
                    conditions_chain: value_conditions_chain,
                })
            }
        }

        deserializer.deserialize_struct(
            "SubjectAccessReviewStatus",
            &[
                "allowed",
                "denied",
                "evaluationError",
                "reason",
                "conditionsChain",
            ],
            Visitor,
        )
    }
}

/// Extended SubjectAccessReview that uses the extended status
///
/// This is a copy of `k8s_openapi::api::authorization::v1::SubjectAccessReview`
/// but uses our extended `SubjectAccessReviewStatus` type.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SubjectAccessReview {
    /// Standard list metadata.
    pub metadata: ObjectMeta,

    /// Spec holds information about the request being evaluated
    pub spec: SubjectAccessReviewSpec,

    /// Status is filled in by the server and indicates whether the request is allowed or not
    pub status: Option<SubjectAccessReviewStatus>,
}

impl Serialize for SubjectAccessReview {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        use serde::ser::SerializeStruct;

        let field_count = 4 // apiVersion, kind, metadata, spec
            + self.status.as_ref().map_or(0, |_| 1);

        let mut state = serializer.serialize_struct("SubjectAccessReview", field_count)?;
        state.serialize_field("apiVersion", "authorization.k8s.io/v1")?;
        state.serialize_field("kind", "SubjectAccessReview")?;
        state.serialize_field("metadata", &self.metadata)?;
        state.serialize_field("spec", &self.spec)?;
        if let Some(value) = &self.status {
            state.serialize_field("status", value)?;
        }
        state.end()
    }
}

impl<'de> Deserialize<'de> for SubjectAccessReview {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        #[allow(non_camel_case_types)]
        enum Field {
            Key_api_version,
            Key_kind,
            Key_metadata,
            Key_spec,
            Key_status,
            Other,
        }

        impl<'de> Deserialize<'de> for Field {
            fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
            where
                D: Deserializer<'de>,
            {
                struct Visitor;

                impl serde::de::Visitor<'_> for Visitor {
                    type Value = Field;

                    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                        f.write_str("field identifier")
                    }

                    fn visit_str<E>(self, v: &str) -> Result<Self::Value, E>
                    where
                        E: serde::de::Error,
                    {
                        Ok(match v {
                            "apiVersion" => Field::Key_api_version,
                            "kind" => Field::Key_kind,
                            "metadata" => Field::Key_metadata,
                            "spec" => Field::Key_spec,
                            "status" => Field::Key_status,
                            _ => Field::Other,
                        })
                    }
                }

                deserializer.deserialize_identifier(Visitor)
            }
        }

        struct Visitor;

        impl<'de> serde::de::Visitor<'de> for Visitor {
            type Value = SubjectAccessReview;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("SubjectAccessReview")
            }

            fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
            where
                A: serde::de::MapAccess<'de>,
            {
                let mut value_metadata: Option<ObjectMeta> = None;
                let mut value_spec: Option<SubjectAccessReviewSpec> = None;
                let mut value_status: Option<SubjectAccessReviewStatus> = None;

                while let Some(key) = serde::de::MapAccess::next_key::<Field>(&mut map)? {
                    match key {
                        Field::Key_api_version => {
                            let value_api_version: String =
                                serde::de::MapAccess::next_value(&mut map)?;
                            if value_api_version != "authorization.k8s.io/v1" {
                                return Err(serde::de::Error::invalid_value(
                                    serde::de::Unexpected::Str(&value_api_version),
                                    &"authorization.k8s.io/v1",
                                ));
                            }
                        }
                        Field::Key_kind => {
                            let value_kind: String = serde::de::MapAccess::next_value(&mut map)?;
                            if value_kind != "SubjectAccessReview" {
                                return Err(serde::de::Error::invalid_value(
                                    serde::de::Unexpected::Str(&value_kind),
                                    &"SubjectAccessReview",
                                ));
                            }
                        }
                        Field::Key_metadata => {
                            value_metadata = Some(serde::de::MapAccess::next_value(&mut map)?)
                        }
                        Field::Key_spec => {
                            value_spec = Some(serde::de::MapAccess::next_value(&mut map)?)
                        }
                        Field::Key_status => {
                            value_status = Some(serde::de::MapAccess::next_value(&mut map)?)
                        }
                        Field::Other => {
                            let _: serde::de::IgnoredAny =
                                serde::de::MapAccess::next_value(&mut map)?;
                        }
                    }
                }

                Ok(SubjectAccessReview {
                    metadata: value_metadata.unwrap_or_default(),
                    spec: value_spec.unwrap_or_default(),
                    status: value_status,
                })
            }
        }

        deserializer.deserialize_struct(
            "SubjectAccessReview",
            &["apiVersion", "kind", "metadata", "spec", "status"],
            Visitor,
        )
    }
}

// Conversion helpers to/from k8s-openapi types

impl From<k8s_openapi::api::authorization::v1::SubjectAccessReviewStatus>
    for SubjectAccessReviewStatus
{
    fn from(base: k8s_openapi::api::authorization::v1::SubjectAccessReviewStatus) -> Self {
        Self {
            allowed: base.allowed,
            denied: base.denied,
            evaluation_error: base.evaluation_error,
            reason: base.reason,
            conditions_chain: None,
        }
    }
}

impl From<SubjectAccessReviewStatus>
    for k8s_openapi::api::authorization::v1::SubjectAccessReviewStatus
{
    fn from(extended: SubjectAccessReviewStatus) -> Self {
        Self {
            allowed: extended.allowed,
            denied: extended.denied,
            evaluation_error: extended.evaluation_error,
            reason: extended.reason,
        }
    }
}

impl From<k8s_openapi::api::authorization::v1::SubjectAccessReview> for SubjectAccessReview {
    fn from(base: k8s_openapi::api::authorization::v1::SubjectAccessReview) -> Self {
        Self {
            metadata: base.metadata,
            spec: base.spec,
            status: base.status.map(SubjectAccessReviewStatus::from),
        }
    }
}

impl From<SubjectAccessReview> for k8s_openapi::api::authorization::v1::SubjectAccessReview {
    fn from(extended: SubjectAccessReview) -> Self {
        Self {
            metadata: extended.metadata,
            spec: extended.spec,
            status: extended.status.map(|s| s.into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_status_serialization() {
        let status = SubjectAccessReviewStatus {
            allowed: true,
            denied: None,
            reason: Some("test".to_string()),
            evaluation_error: None,
            conditions_chain: Some(vec![SubjectAccessReviewConditionSet {
                allowed: false,
                denied: false,
                failure_mode: None,
                conditions: Some(vec![SubjectAccessReviewCondition {
                    id: "policy-1".to_string(),
                    effect: SubjectAccessReviewConditionEffect::Allow,
                    r#type: "CEL".to_string(),
                    condition: "true".to_string(),
                    description: None,
                }]),
            }]),
        };

        let json = serde_json::to_string(&status).unwrap();
        println!("Serialized status: {}", json);

        let deserialized: SubjectAccessReviewStatus = serde_json::from_str(&json).unwrap();
        assert_eq!(status, deserialized);
    }

    #[test]
    fn test_conversion_from_k8s_openapi() {
        let base = k8s_openapi::api::authorization::v1::SubjectAccessReviewStatus {
            allowed: true,
            denied: None,
            reason: Some("test".to_string()),
            evaluation_error: None,
        };

        let extended: SubjectAccessReviewStatus = base.clone().into();
        assert_eq!(extended.allowed, base.allowed);
        assert_eq!(extended.denied, base.denied);
        assert_eq!(extended.reason, base.reason);
        assert_eq!(extended.conditions_chain, None);

        let back: k8s_openapi::api::authorization::v1::SubjectAccessReviewStatus = extended.into();
        assert_eq!(back.allowed, base.allowed);
        assert_eq!(back.denied, base.denied);
        assert_eq!(back.reason, base.reason);
    }
}
