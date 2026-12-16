//! The SubjectAccessReview of Kubernetes v1.38.0, with the fields conditional authorization adds:
//! `spec.authorizationOptions` and `status.conditionalDecision`.
//!
//! Go: `staging/src/k8s.io/api/authorization/v1/types.go` at `bc998a1` (`SubjectAccessReviewStatus`,
//! `AuthorizationOptions`, `ConditionsAwareDecision`, `ConditionsMap`, `Condition`). The spec is the one of
//! `k8s-openapi`, which does not have `authorizationOptions`; that field is read and written beside it.

use k8s_openapi::api::authorization::v1::SubjectAccessReviewSpec;
use k8s_openapi::apimachinery::pkg::apis::meta::v1::ObjectMeta;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Go `SubjectAccessReviewStatus`. When `conditional_decision` is set, `allowed` is false and `denied` is unset.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubjectAccessReviewStatus {
    /// True if the action would be allowed, false otherwise.
    #[serde(default)]
    pub allowed: bool,

    /// True if the action would be denied, otherwise false.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub denied: Option<bool>,

    /// An indication that some error occurred during the authorization check.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub evaluation_error: Option<String>,

    /// Why a request was allowed or denied.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,

    /// The conditional decision of the authorizer. May only be set if `spec.authorizationOptions` says that the
    /// client handles it ([`AuthorizationOptions::supports_conditional_authorization`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conditional_decision: Option<ConditionsAwareDecision>,
}

/// Go `AuthorizationOptions`: the decision types the client handles.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthorizationOptions {
    #[serde(default)]
    pub handled_decision_types: Vec<String>,
}

/// Go `ConditionalAuthorizationDecisionTypesList`: what a client that handles conditions handles.
pub const CONDITIONAL_DECISION_TYPES: [&str; 5] =
    ["Allow", "ConditionsMap", "Deny", "NoOpinion", "Union"];

impl AuthorizationOptions {
    /// The options of a client that handles conditions.
    pub fn conditional() -> Self {
        Self {
            handled_decision_types: CONDITIONAL_DECISION_TYPES.map(String::from).to_vec(),
        }
    }

    /// Go `SupportsConditionalAuthorization`: the client handles `Allow`, `ConditionsMap`, `Deny`, `NoOpinion` and
    /// `Union`. A client that does not must get an unconditional decision.
    pub fn supports_conditional_authorization(&self) -> bool {
        CONDITIONAL_DECISION_TYPES
            .iter()
            .all(|t| self.handled_decision_types.iter().any(|h| h == t))
    }
}

/// Go `ConditionsAwareDecision`: an enum, with `type` as the discriminator and the member of that type set.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConditionsAwareDecision {
    /// `Allow`, `Deny`, `NoOpinion`, `ConditionsMap` or `Union`.
    pub r#type: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deny: Option<UnconditionalDecision>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub no_opinion: Option<UnconditionalDecision>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allow: Option<UnconditionalDecision>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conditions_map: Option<ConditionsMap>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub union: Option<Vec<UnionedDecision>>,
}

/// Go `UnconditionalDecision`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UnconditionalDecision {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub evaluation_error: Option<String>,
}

/// One authorizer's decision in a `Union`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UnionedDecision {
    #[serde(default)]
    pub authorizer_name: String,
    pub decision: ConditionsAwareDecision,
}

/// Go `ConditionsMap`: the conditions of one authorizer, by effect. If a Deny condition is true or fails, the map
/// is Deny; else if a NoOpinion condition is true or fails, NoOpinion; else if an Allow condition is true, Allow;
/// else NoOpinion.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConditionsMap {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub deny_conditions: Vec<Condition>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub no_opinion_conditions: Vec<Condition>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allow_conditions: Vec<Condition>,
}

/// Go `Condition`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Condition {
    /// Unique within the map; a domain-prefixed label key (`validateConditions` refuses anything else).
    pub id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub condition: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub r#type: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

impl ConditionsAwareDecision {
    pub fn conditions_map(map: ConditionsMap) -> Self {
        Self {
            r#type: "ConditionsMap".to_string(),
            conditions_map: Some(map),
            ..Default::default()
        }
    }

    /// Go `ConditionsAwareDecision.FailureDecision`: Deny when the decision is or could become Deny, else
    /// NoOpinion. What a client that cannot evaluate the decision answers.
    pub fn failure_decision(&self) -> FailureDecision {
        if self.could_deny() {
            FailureDecision::Deny
        } else {
            FailureDecision::NoOpinion
        }
    }

    fn could_deny(&self) -> bool {
        match self.r#type.as_str() {
            "Allow" | "NoOpinion" => false,
            "ConditionsMap" => self
                .conditions_map
                .as_ref()
                .is_some_and(|map| !map.deny_conditions.is_empty()),
            "Union" => self
                .union
                .iter()
                .flatten()
                .any(|unioned| unioned.decision.could_deny()),
            // Deny, and a type this version does not know: fail closed.
            _ => true,
        }
    }
}

impl ConditionsMap {
    /// Go `ConditionsMap.FailureDecision`.
    pub fn failure_decision(&self) -> FailureDecision {
        if self.deny_conditions.is_empty() {
            FailureDecision::NoOpinion
        } else {
            FailureDecision::Deny
        }
    }
}

/// The unconditional decision a conditional one fails closed to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FailureDecision {
    Deny,
    NoOpinion,
}

/// A condition of an authorizer's answer, with the effect that says in which list of a [`ConditionsMap`] it is.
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
    /// Allow means the condition allows the request: `allowConditions`.
    Allow,
    /// DenyRequest means the condition denies the request: `denyConditions`.
    DenyRequest,
    /// DenyNoOpinion means that the authorizer has no opinion when the condition holds: `noOpinionConditions`.
    DenyNoOpinion,
}

impl FromIterator<SubjectAccessReviewCondition> for ConditionsMap {
    /// The conditions in the list of their effect, in the order given.
    fn from_iter<I: IntoIterator<Item = SubjectAccessReviewCondition>>(conditions: I) -> Self {
        let mut map = ConditionsMap::default();
        for c in conditions {
            let list = match c.effect {
                SubjectAccessReviewConditionEffect::Allow => &mut map.allow_conditions,
                SubjectAccessReviewConditionEffect::DenyRequest => &mut map.deny_conditions,
                SubjectAccessReviewConditionEffect::DenyNoOpinion => &mut map.no_opinion_conditions,
            };
            list.push(Condition {
                id: c.id,
                condition: c.condition,
                r#type: c.r#type,
                description: c.description,
            });
        }
        map
    }
}

/// The SubjectAccessReview, with the extended status and the authorization options of the spec.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SubjectAccessReview {
    /// Standard list metadata.
    pub metadata: ObjectMeta,

    /// Spec holds information about the request being evaluated
    pub spec: SubjectAccessReviewSpec,

    /// `spec.authorizationOptions`: what the client handles. None: unconditional decisions only.
    pub authorization_options: Option<AuthorizationOptions>,

    /// Status is filled in by the server and indicates whether the request is allowed or not
    pub status: Option<SubjectAccessReviewStatus>,
}

impl SubjectAccessReview {
    /// The client handles a conditional decision.
    pub fn handles_conditions(&self) -> bool {
        self.authorization_options
            .as_ref()
            .is_some_and(AuthorizationOptions::supports_conditional_authorization)
    }
}

impl Serialize for SubjectAccessReview {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        use serde::ser::{Error, SerializeStruct};

        let mut spec = serde_json::to_value(&self.spec).map_err(S::Error::custom)?;
        if let (Some(options), Some(spec)) = (&self.authorization_options, spec.as_object_mut()) {
            spec.insert(
                "authorizationOptions".to_string(),
                serde_json::to_value(options).map_err(S::Error::custom)?,
            );
        }

        let field_count = 4 // apiVersion, kind, metadata, spec
            + self.status.as_ref().map_or(0, |_| 1);

        let mut state = serializer.serialize_struct("SubjectAccessReview", field_count)?;
        state.serialize_field("apiVersion", "authorization.k8s.io/v1")?;
        state.serialize_field("kind", "SubjectAccessReview")?;
        state.serialize_field("metadata", &self.metadata)?;
        state.serialize_field("spec", &spec)?;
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
                use serde::de::Error;

                let mut value_metadata: Option<ObjectMeta> = None;
                let mut value_spec: Option<serde_json::Value> = None;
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

                let mut spec = value_spec.unwrap_or_else(|| serde_json::json!({}));
                let authorization_options = match spec
                    .as_object_mut()
                    .and_then(|spec| spec.remove("authorizationOptions"))
                {
                    None | Some(serde_json::Value::Null) => None,
                    Some(options) => {
                        Some(serde_json::from_value(options).map_err(A::Error::custom)?)
                    }
                };
                Ok(SubjectAccessReview {
                    metadata: value_metadata.unwrap_or_default(),
                    spec: serde_json::from_value(spec).map_err(A::Error::custom)?,
                    authorization_options,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_conditional_status_round_trips() {
        let status = SubjectAccessReviewStatus {
            allowed: false,
            denied: None,
            reason: Some(String::new()),
            evaluation_error: Some(String::new()),
            conditional_decision: Some(ConditionsAwareDecision::conditions_map(ConditionsMap {
                allow_conditions: vec![Condition {
                    id: "example.com/policy0".to_string(),
                    condition: "true".to_string(),
                    r#type: "example.com/a-type".to_string(),
                    description: None,
                }],
                ..Default::default()
            })),
        };

        let json = serde_json::to_value(&status).unwrap();
        assert_eq!(
            json,
            serde_json::json!({
                "allowed": false,
                "evaluationError": "",
                "reason": "",
                "conditionalDecision": {
                    "type": "ConditionsMap",
                    "conditionsMap": {"allowConditions": [
                        {"id": "example.com/policy0", "condition": "true", "type": "example.com/a-type"}
                    ]}
                }
            })
        );
        let back: SubjectAccessReviewStatus = serde_json::from_value(json).unwrap();
        assert_eq!(status, back);
    }

    #[test]
    fn the_authorization_options_are_read_beside_the_spec_and_written_back() {
        let json = serde_json::json!({
            "apiVersion": "authorization.k8s.io/v1",
            "kind": "SubjectAccessReview",
            "spec": {
                "user": "lucas",
                "authorizationOptions": {"handledDecisionTypes": ["Allow", "Deny", "NoOpinion", "ConditionsMap", "Union"]}
            }
        });
        let review: SubjectAccessReview = serde_json::from_value(json.clone()).unwrap();
        assert!(review.handles_conditions());
        assert_eq!(review.spec.user.as_deref(), Some("lucas"));
        assert_eq!(
            serde_json::to_value(&review).unwrap()["spec"]["authorizationOptions"],
            json["spec"]["authorizationOptions"]
        );

        // Without ConditionsMap and Union, the client handles unconditional decisions only.
        let review: SubjectAccessReview = serde_json::from_value(serde_json::json!({
            "spec": {"authorizationOptions": {"handledDecisionTypes": ["Allow", "Deny", "NoOpinion"]}}
        }))
        .unwrap();
        assert!(!review.handles_conditions());
        let review: SubjectAccessReview =
            serde_json::from_value(serde_json::json!({"spec": {}})).unwrap();
        assert!(!review.handles_conditions());

        // Go needs every one of the five types, in any order, and ignores the others.
        for (types, handles) in [
            (
                serde_json::json!(["Allow", "ConditionsMap", "Deny", "NoOpinion"]),
                false,
            ),
            (
                serde_json::json!(["Union", "NoOpinion", "Deny", "ConditionsMap", "Allow"]),
                true,
            ),
            (
                serde_json::json!([
                    "Allow",
                    "ConditionsMap",
                    "Other",
                    "Deny",
                    "NoOpinion",
                    "Union"
                ]),
                true,
            ),
        ] {
            let review: SubjectAccessReview = serde_json::from_value(serde_json::json!({
                "spec": {"authorizationOptions": {"handledDecisionTypes": types}}
            }))
            .unwrap();
            assert_eq!(review.handles_conditions(), handles, "{types}");
        }
    }

    #[test]
    fn a_decision_fails_closed_to_deny_only_when_it_could_deny() {
        let condition = |id: &str| Condition {
            id: id.to_string(),
            ..Default::default()
        };
        let allow_only = ConditionsMap {
            allow_conditions: vec![condition("example.com/a")],
            no_opinion_conditions: vec![condition("example.com/b")],
            ..Default::default()
        };
        assert_eq!(allow_only.failure_decision(), FailureDecision::NoOpinion);
        let with_deny = ConditionsMap {
            deny_conditions: vec![condition("example.com/c")],
            ..allow_only.clone()
        };
        assert_eq!(with_deny.failure_decision(), FailureDecision::Deny);

        let union = |maps: Vec<ConditionsMap>| ConditionsAwareDecision {
            r#type: "Union".to_string(),
            union: Some(
                maps.into_iter()
                    .map(|map| UnionedDecision {
                        authorizer_name: "a".to_string(),
                        decision: ConditionsAwareDecision::conditions_map(map),
                    })
                    .collect(),
            ),
            ..Default::default()
        };
        assert_eq!(
            union(vec![allow_only.clone()]).failure_decision(),
            FailureDecision::NoOpinion
        );
        assert_eq!(
            union(vec![allow_only, with_deny]).failure_decision(),
            FailureDecision::Deny
        );
    }
}
