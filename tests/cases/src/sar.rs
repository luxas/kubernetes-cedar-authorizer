//! The SubjectAccessReview of the tests: the official type of `k8s-openapi`, plus what Kubernetes v1.38.0-rc.0 adds.
//!
//! Checked against `k8s-openapi` 0.25.0 with the feature `v1_33` (the version `kube` 1.1.0 is built for):
//! `api::authorization::v1::SubjectAccessReviewStatus` has `allowed`, `denied`, `evaluationError` and `reason`.
//! It lacks the conditional-authorization fields of v1.38.0-rc.0 (`types.go` at `3e91cbd`): `spec.authorizationOptions`
//! and `status.conditionalDecision` (a `ConditionsAwareDecision`: a `type` and its member, here a `conditionsMap` of
//! `denyConditions`, `noOpinionConditions` and `allowConditions`, each condition with `id`, `condition`, `type` and
//! `description`, or a `union` of the decisions of several authorizers). Only those are hand-written
//! (`ConditionsAwareDecision`, `ConditionsMap`, `Condition`, `UnionedDecision`). `SubjectAccessReview`, its spec, its
//! status and the `SelfSubjectAccessReview` are `k8s-openapi`'s.
//!
//! The decode is strict on the wire so that a renamed or dropped field fails a test (the server's own type and
//! a decode into it share the same serde code, so a round trip alone would not notice): the body is checked as
//! raw JSON for the keys of `status` and for `allowed`, `k8s-openapi` requires the `apiVersion` and `kind`, and the
//! extension rejects unknown fields.

use k8s_openapi::api::authorization::v1::{
    SubjectAccessReview, SubjectAccessReviewSpec, SubjectAccessReviewStatus,
};
use k8s_openapi::apimachinery::pkg::apis::meta::v1::ObjectMeta;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Go `ConditionsAwareDecision`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ConditionsAwareDecision {
    pub r#type: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conditions_map: Option<ConditionsMap>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub union: Option<Vec<UnionedDecision>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allow: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deny: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub no_opinion: Option<Value>,
}

/// One authorizer's decision in a `Union`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UnionedDecision {
    #[serde(default)]
    pub authorizer_name: String,
    pub decision: ConditionsAwareDecision,
}

/// Go `ConditionsMap`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ConditionsMap {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub deny_conditions: Vec<Condition>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub no_opinion_conditions: Vec<Condition>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allow_conditions: Vec<Condition>,
}

/// Go `Condition`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Condition {
    pub id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub condition: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub r#type: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

impl ConditionsMap {
    /// The map as the tests compare it. The server does not fix two things, and a case cannot state them:
    /// the order of the conditions in a list (the API says each is a set keyed by `id`), and the uuid that the
    /// Cedar translation puts in the name of an entity (`meta::V1ObjectMeta::"<uuid>"`) in each answer. The
    /// conditions are sorted by `id` and the uuids are numbered by their first appearance in a condition.
    pub fn normalized(&self) -> ConditionsMap {
        let mut map = self.clone();
        for list in [
            &mut map.deny_conditions,
            &mut map.no_opinion_conditions,
            &mut map.allow_conditions,
        ] {
            list.sort_by(|a, b| a.id.cmp(&b.id));
            for c in list {
                c.condition = number_uuids(&c.condition);
            }
        }
        map
    }

    pub fn is_empty(&self) -> bool {
        self.deny_conditions.is_empty()
            && self.no_opinion_conditions.is_empty()
            && self.allow_conditions.is_empty()
    }
}

impl ConditionsAwareDecision {
    /// The leaves of the decision, depth first, with the name of the authorizer of each (empty at the top).
    pub fn leaves(&self) -> Vec<(String, &ConditionsAwareDecision)> {
        match &self.union {
            Some(union) if self.r#type == "Union" => union
                .iter()
                .flat_map(|unioned| {
                    unioned
                        .decision
                        .leaves()
                        .into_iter()
                        .map(|(name, leaf)| {
                            let name = if name.is_empty() {
                                unioned.authorizer_name.clone()
                            } else {
                                name
                            };
                            (name, leaf)
                        })
                        .collect::<Vec<_>>()
                })
                .collect(),
            _ => vec![(String::new(), self)],
        }
    }

    /// The `ConditionsMap` of the decision, when it is one.
    pub fn conditions_map(&self) -> Option<&ConditionsMap> {
        (self.r#type == "ConditionsMap")
            .then_some(self.conditions_map.as_ref())
            .flatten()
    }
}

/// The map as the tests compare it: see `ConditionsMap::normalized`.
pub fn normalized(map: Option<&ConditionsMap>) -> Option<ConditionsMap> {
    map.map(ConditionsMap::normalized)
}

/// Replaces each uuid (8-4-4-4-12 hex digits) with `<uuid1>`, `<uuid2>`, ... by first appearance.
fn number_uuids(text: &str) -> String {
    const GROUPS: [usize; 5] = [8, 4, 4, 4, 12];
    let bytes = text.as_bytes();
    let (mut out, mut seen, mut i) = (String::new(), Vec::<&str>::new(), 0);
    'scan: while i < bytes.len() {
        let mut end = i;
        for (n, len) in GROUPS.iter().enumerate() {
            let group = bytes.get(end..end + len);
            if !group.is_some_and(|g| g.iter().all(u8::is_ascii_hexdigit)) {
                out.push(text[i..].chars().next().unwrap());
                i += text[i..].chars().next().unwrap().len_utf8();
                continue 'scan;
            }
            end += len;
            if n < 4 {
                if bytes.get(end) != Some(&b'-') {
                    out.push(text[i..].chars().next().unwrap());
                    i += text[i..].chars().next().unwrap().len_utf8();
                    continue 'scan;
                }
                end += 1;
            }
        }
        let uuid = &text[i..end];
        let n = seen.iter().position(|u| *u == uuid).unwrap_or_else(|| {
            seen.push(uuid);
            seen.len() - 1
        });
        out.push_str(&format!("<uuid{}>", n + 1));
        i = end;
    }
    out
}

/// The keys `status` may have: the four of `k8s-openapi` and `conditionalDecision`.
const STATUS_KEYS: [&str; 5] = [
    "allowed",
    "denied",
    "reason",
    "evaluationError",
    "conditionalDecision",
];

/// The kind of an answer, as the tests state it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Allow,
    Deny,
    Conditional,
    NoOpinion,
}

/// A decoded answer: the official status and the conditional decision, which the official status lacks.
#[derive(Debug, Clone)]
pub struct Answer {
    pub status: SubjectAccessReviewStatus,
    pub conditional_decision: Option<ConditionsAwareDecision>,
}

/// A request body: the spec in an official `SubjectAccessReview`, which serializes `apiVersion` and `kind`.
pub fn request(spec: SubjectAccessReviewSpec) -> SubjectAccessReview {
    SubjectAccessReview {
        metadata: ObjectMeta::default(),
        spec,
        status: None,
    }
}

/// A request body of a client that handles conditional decisions: `spec.authorizationOptions` with the decision types
/// of Go `ConditionalAuthorizationDecisionTypesList`. An answer to it may have `status.conditionalDecision`.
pub fn conditional_request(spec: SubjectAccessReviewSpec) -> Value {
    let mut body = serde_json::to_value(request(spec)).expect("a review serializes");
    body["spec"]["authorizationOptions"] = serde_json::json!({
        "handledDecisionTypes": ["Allow", "ConditionsMap", "Deny", "NoOpinion", "Union"]
    });
    body
}

impl Answer {
    /// Decodes the `status` of the body of any review (a SubjectAccessReview or a SelfSubjectAccessReview). Fails on
    /// a missing `status` or `status.allowed`, an unknown key of `status` and an unknown field of a condition.
    pub fn decode(body: &str) -> Result<Answer, String> {
        let raw: Value = serde_json::from_str(body).map_err(|e| format!("{e}: {body}"))?;
        let status = raw
            .get("status")
            .and_then(Value::as_object)
            .ok_or_else(|| format!("no status in {body}"))?;
        if let Some(key) = status.keys().find(|k| !STATUS_KEYS.contains(&k.as_str())) {
            return Err(format!("unknown key {key:?} in status: {body}"));
        }
        // `k8s-openapi` reads a missing `allowed` as false, so an answer that omits `allowed: false` is caught here
        if !status.contains_key("allowed") {
            return Err(format!("status has no allowed: {body}"));
        }
        let conditional_decision = match status.get("conditionalDecision") {
            Some(chain) => {
                Some(serde_json::from_value(chain.clone()).map_err(|e| format!("{e}: {body}"))?)
            }
            None => None,
        };
        let status = serde_json::from_value(Value::Object(status.clone()))
            .map_err(|e| format!("{e}: {body}"))?;
        Ok(Answer {
            status,
            conditional_decision,
        })
    }

    /// Decodes the body of the answer to a SubjectAccessReview: `k8s-openapi`'s type, which needs the right
    /// `apiVersion` and `kind`, and the answer in it.
    pub fn decode_review(body: &str) -> Result<(SubjectAccessReview, Answer), String> {
        let review: SubjectAccessReview =
            serde_json::from_str(body).map_err(|e| format!("{e}: {body}"))?;
        Ok((review, Answer::decode(body)?))
    }

    pub fn kind(&self) -> Kind {
        let status = &self.status;
        if self.conditional_decision.is_some() {
            Kind::Conditional
        } else if status.allowed {
            Kind::Allow
        } else if status.denied == Some(true) {
            Kind::Deny
        } else {
            Kind::NoOpinion
        }
    }

    pub fn reason(&self) -> &str {
        self.status.reason.as_deref().unwrap_or_default()
    }

    /// Checks the shape of the answer: a conditional answer neither allows nor denies at the top, and has no
    /// reason and no evaluation error (Go: they must have their zero values), and `allowed` and `denied` are not
    /// both true.
    pub fn check_shape(&self) -> Result<(), String> {
        let status = &self.status;
        if status.allowed && status.denied == Some(true) {
            return Err("allowed and denied at once".into());
        }
        if self.kind() == Kind::Conditional && (status.allowed || status.denied == Some(true)) {
            return Err("a conditional answer must have allowed false and denied unset".into());
        }
        if self.kind() == Kind::Conditional
            && (!self.reason().is_empty()
                || !status
                    .evaluation_error
                    .as_deref()
                    .unwrap_or_default()
                    .is_empty())
        {
            return Err("a conditional answer must have no reason and no evaluation error".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALLOW: &str = r#"{"apiVersion":"authorization.k8s.io/v1","kind":"SubjectAccessReview","spec":{},"status":{"allowed":true}}"#;

    #[test]
    fn an_allow_decodes() {
        let a = Answer::decode(ALLOW).unwrap();
        assert_eq!(a.kind(), Kind::Allow);
        a.check_shape().unwrap();
    }

    #[test]
    fn a_missing_allowed_fails() {
        let body = ALLOW.replace(r#""allowed":true"#, r#""reason":"x""#);
        assert!(Answer::decode(&body).is_err());
    }

    #[test]
    fn a_renamed_decision_fails() {
        let body = ALLOW.replace(
            r#""allowed":true"#,
            r#""allowed":false,"conditionsDecision":{}"#,
        );
        assert!(Answer::decode(&body).unwrap_err().contains("unknown key"));
    }

    #[test]
    fn uuids_are_numbered_and_conditions_sorted() {
        let u1 = "1f89ea9d-aa78-4b45-a9d4-9655eae67013";
        let u2 = "2f89ea9d-aa78-4b45-a9d4-9655eae67013";
        assert_eq!(
            number_uuids(&format!("a\"{u1}\" b\"{u2}\" c\"{u1}\" é 12-34")),
            "a\"<uuid1>\" b\"<uuid2>\" c\"<uuid1>\" é 12-34"
        );
        let c = |id: &str| Condition {
            id: id.into(),
            r#type: "t".into(),
            condition: "c".into(),
            description: None,
        };
        let map = ConditionsMap {
            allow_conditions: vec![c("policy4"), c("policy3")],
            ..Default::default()
        };
        let ids: Vec<_> = map
            .normalized()
            .allow_conditions
            .iter()
            .map(|c| c.id.clone())
            .collect();
        assert_eq!(ids, ["policy3", "policy4"]);
    }

    #[test]
    fn a_conditions_map_is_conditional() {
        let decision = r#""allowed":false,"conditionalDecision":{"type":"ConditionsMap","conditionsMap":{"noOpinionConditions":[{"id":"example.com/a","type":"t","condition":"c"}]}}"#;
        let a = Answer::decode(&ALLOW.replace(r#""allowed":true"#, decision)).unwrap();
        assert_eq!(a.kind(), Kind::Conditional);
        a.check_shape().unwrap();
        let decision = a.conditional_decision.unwrap();
        assert_eq!(
            decision.conditions_map().unwrap().no_opinion_conditions[0].id,
            "example.com/a"
        );
        assert_eq!(decision.leaves().len(), 1);
    }

    #[test]
    fn the_leaves_of_a_union_are_named_by_their_authorizer() {
        let decision: ConditionsAwareDecision = serde_json::from_value(serde_json::json!({
            "type": "Union",
            "union": [
                {"authorizerName": "cedar", "decision": {"type": "ConditionsMap", "conditionsMap": {}}},
                {"authorizerName": "rbac", "decision": {"type": "Allow", "allow": {}}}
            ]
        }))
        .unwrap();
        let leaves: Vec<_> = decision
            .leaves()
            .into_iter()
            .map(|(name, leaf)| (name, leaf.r#type.clone()))
            .collect();
        assert_eq!(
            leaves,
            [
                ("cedar".to_string(), "ConditionsMap".to_string()),
                ("rbac".to_string(), "Allow".to_string())
            ]
        );
    }
}
