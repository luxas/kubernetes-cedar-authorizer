//! The SubjectAccessReview of the tests: the request is the official type of `k8s-openapi`, and the answer is parsed
//! into a [`Decision`].
//!
//! Checked against `k8s-openapi` 0.25.0 with the feature `v1_33` (the version `kube` 1.1.0 is built for):
//! `api::authorization::v1::SubjectAccessReviewStatus` has `allowed`, `denied`, `evaluationError` and `reason`.
//! It lacks the proposed conditional-authorization field `status.conditionsChain` (a list of condition sets, each
//! with `allowed`, `denied`, `failureMode` and `conditions` of `id`, `effect`, `type`, `condition`,
//! `description`), so the status is parsed by the types here. The tests never see `failureMode`, so it is not
//! modelled, and an answer that has it fails to parse.
//!
//! The parse is strict on the wire so that a renamed or dropped field fails a test (the server's own type and
//! a decode into it share the same serde code, so a round trip alone would not notice): an unknown key fails,
//! `allowed` is required, and `k8s-openapi` requires the `apiVersion` and `kind` of a SubjectAccessReview.

use k8s_openapi::api::authorization::v1::{
    SelfSubjectAccessReview, SelfSubjectAccessReviewSpec, SubjectAccessReview,
    SubjectAccessReviewSpec,
};
use k8s_openapi::apimachinery::pkg::apis::meta::v1::ObjectMeta;
use nonempty::NonEmpty;
use serde::{Deserialize, Deserializer};
use serde_json::Value;

/// A decision: an answer of the webhook or the API server, or what a case expects.
///
/// The reason and the evaluation error of an unconditional decision are not compared yet unless a case states
/// them; that comes later.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Decision {
    Allow(UnconditionalDecisionData),
    Deny(UnconditionalDecisionData),
    NoOpinion(UnconditionalDecisionData),
    /// The conditions chain, one condition set for each authorizer that answered with conditions or after them.
    Conditional(NonEmpty<ConditionSet>),
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnconditionalDecisionData {
    /// If Some, never empty.
    #[serde(default, deserialize_with = "non_empty")]
    pub reason: Option<String>,
    /// If Some, never empty.
    #[serde(default, deserialize_with = "non_empty")]
    pub evaluation_error: Option<String>,
}

fn non_empty<'de, D: Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    let s = String::deserialize(d)?;
    if s.is_empty() {
        return Err(serde::de::Error::custom(
            "an empty string: leave the field out",
        ));
    }
    Ok(Some(s))
}

/// A condition set of the chain: exactly one of unconditionally allowed, unconditionally denied, and conditions.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(try_from = "WireConditionSet")]
pub enum ConditionSet {
    Allowed,
    Denied,
    /// Sorted by `id`: the API says the conditions are an unordered set keyed by `id`.
    Conditions(NonEmpty<Condition>),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WireConditionSet {
    #[serde(default)]
    allowed: bool,
    #[serde(default)]
    denied: bool,
    #[serde(default)]
    conditions: Vec<Condition>,
}

impl TryFrom<WireConditionSet> for ConditionSet {
    type Error = String;

    fn try_from(set: WireConditionSet) -> Result<ConditionSet, String> {
        let mut conditions = set.conditions;
        conditions.sort_by(|a, b| a.id.cmp(&b.id));
        if let Some(w) = conditions.windows(2).find(|w| w[0].id == w[1].id) {
            return Err(format!("the condition id {:?} appears twice", w[0].id));
        }
        match (set.allowed, set.denied, NonEmpty::from_vec(conditions)) {
            (true, false, None) => Ok(ConditionSet::Allowed),
            (false, true, None) => Ok(ConditionSet::Denied),
            (false, false, Some(conditions)) => Ok(ConditionSet::Conditions(conditions)),
            _ => Err(
                "a condition set has exactly one of allowed: true, denied: true and conditions"
                    .into(),
            ),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Condition {
    pub id: String,
    pub effect: ConditionEffect,
    pub r#type: String,
    /// The uuids in the text are numbered, see [`number_uuids`].
    #[serde(deserialize_with = "numbered_uuids")]
    pub condition: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub enum ConditionEffect {
    Allow,
    DenyRequest,
    DenyNoOpinion,
}

fn numbered_uuids<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    Ok(number_uuids(&String::deserialize(d)?))
}

/// Replaces each uuid (8-4-4-4-12 hex digits) with `<uuid1>`, `<uuid2>`, ... by first appearance. The Cedar form of
/// a condition names an entity by a uuid that the server makes anew for each answer
/// (`core::V1Secret::"<uuid>"`), which a case cannot state.
fn number_uuids(text: &str) -> String {
    let uuid = regex::Regex::new(
        "[[:xdigit:]]{8}-[[:xdigit:]]{4}-[[:xdigit:]]{4}-[[:xdigit:]]{4}-[[:xdigit:]]{12}",
    )
    .unwrap();
    let mut seen: Vec<String> = vec![];
    uuid.replace_all(text, |m: &regex::Captures| {
        let u = &m[0];
        let n = seen.iter().position(|s| s == u).unwrap_or_else(|| {
            seen.push(u.to_string());
            seen.len() - 1
        });
        format!("<uuid{}>", n + 1)
    })
    .into_owned()
}

/// The `status` of a review on the wire.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct WireStatus {
    // no default: `k8s-openapi` reads a missing `allowed` as false, so an answer that omits `allowed: false` fails here
    allowed: bool,
    #[serde(default)]
    denied: bool,
    #[serde(default)]
    reason: String,
    #[serde(default)]
    evaluation_error: String,
    conditions_chain: Option<Vec<ConditionSet>>,
}

impl TryFrom<WireStatus> for Decision {
    type Error = String;

    fn try_from(s: WireStatus) -> Result<Decision, String> {
        let data = UnconditionalDecisionData {
            reason: Some(s.reason).filter(|r| !r.is_empty()),
            evaluation_error: Some(s.evaluation_error).filter(|e| !e.is_empty()),
        };
        if s.allowed && s.denied {
            return Err("allowed and denied at once".into());
        }
        let chain = match s.conditions_chain {
            Some(chain) => {
                if s.allowed || s.denied {
                    return Err("a conditionsChain needs allowed and denied false".into());
                }
                Some(NonEmpty::from_vec(chain).ok_or("an empty conditionsChain")?)
            }
            None => None,
        };
        // the order is denied, conditional, allowed, no opinion; the checks above make them exclusive
        Ok(if s.denied {
            Decision::Deny(data)
        } else if let Some(chain) = chain {
            Decision::Conditional(chain)
        } else if s.allowed {
            Decision::Allow(data)
        } else {
            Decision::NoOpinion(data)
        })
    }
}

impl Decision {
    /// Parses the `status` of the body of any review (a SubjectAccessReview or a SelfSubjectAccessReview).
    pub fn decode(body: &str) -> Result<Decision, String> {
        let raw: Value = serde_json::from_str(body).map_err(|e| format!("{e}: {body}"))?;
        let status = raw
            .get("status")
            .ok_or_else(|| format!("no status in {body}"))?;
        let status: WireStatus =
            serde_json::from_value(status.clone()).map_err(|e| format!("{e}: {body}"))?;
        Decision::try_from(status).map_err(|e| format!("{e}: {body}"))
    }

    /// Parses the body of the answer to a SubjectAccessReview: `k8s-openapi`'s type, which needs the right
    /// `apiVersion` and `kind`, and the decision in it.
    pub fn decode_review(body: &str) -> Result<(SubjectAccessReview, Decision), String> {
        let review: SubjectAccessReview =
            serde_json::from_str(body).map_err(|e| format!("{e}: {body}"))?;
        Ok((review, Decision::decode(body)?))
    }

    /// Whether this decision is the `expected` one: the same kind, the same chain, and for an unconditional
    /// decision the reason and the evaluation error where `expected` states them (exactly).
    pub fn matches(&self, expected: &Decision) -> bool {
        use Decision::*;
        let data = |got: &UnconditionalDecisionData, want: &UnconditionalDecisionData| {
            want.reason
                .as_ref()
                .is_none_or(|r| got.reason.as_ref() == Some(r))
                && want
                    .evaluation_error
                    .as_ref()
                    .is_none_or(|e| got.evaluation_error.as_ref() == Some(e))
        };
        match (self, expected) {
            (Allow(got), Allow(want))
            | (Deny(got), Deny(want))
            | (NoOpinion(got), NoOpinion(want)) => data(got, want),
            (Conditional(got), Conditional(want)) => got == want,
            _ => false,
        }
    }

    pub fn is_conditional(&self) -> bool {
        matches!(self, Decision::Conditional(_))
    }
}

/// A request body: the spec in an official `SubjectAccessReview`, which serializes `apiVersion` and `kind`.
pub fn request(spec: SubjectAccessReviewSpec) -> SubjectAccessReview {
    SubjectAccessReview {
        metadata: ObjectMeta::default(),
        spec,
        status: None,
    }
}

/// The SelfSubjectAccessReview of the spec: its attributes, without the user, which is the one that sends it.
pub fn self_request(spec: &SubjectAccessReviewSpec) -> SelfSubjectAccessReview {
    SelfSubjectAccessReview {
        metadata: ObjectMeta::default(),
        spec: SelfSubjectAccessReviewSpec {
            resource_attributes: spec.resource_attributes.clone(),
            non_resource_attributes: spec.non_resource_attributes.clone(),
        },
        status: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALLOW: &str = r#"{"apiVersion":"authorization.k8s.io/v1","kind":"SubjectAccessReview","spec":{},"status":{"allowed":true}}"#;

    fn status(s: &str) -> Result<Decision, String> {
        Decision::decode(&ALLOW.replace(r#""allowed":true"#, s))
    }

    fn condition(id: &str, effect: &str) -> String {
        format!(r#"{{"id":"{id}","effect":"{effect}","type":"t","condition":"c"}}"#)
    }

    #[test]
    fn the_four_decisions_parse() {
        assert_eq!(
            status(r#""allowed":true,"reason":"r""#).unwrap(),
            Decision::Allow(UnconditionalDecisionData {
                reason: Some("r".into()),
                evaluation_error: None
            })
        );
        assert!(matches!(
            status(r#""allowed":false,"denied":true"#).unwrap(),
            Decision::Deny(_)
        ));
        assert!(matches!(
            status(r#""allowed":false,"reason":"""#).unwrap(),
            Decision::NoOpinion(UnconditionalDecisionData { reason: None, .. })
        ));
        let chain = format!(
            r#""allowed":false,"conditionsChain":[{{"conditions":[{}]}},{{"allowed":true}}]"#,
            condition("a", "DenyNoOpinion")
        );
        let Decision::Conditional(chain) = status(&chain).unwrap() else {
            panic!("not conditional")
        };
        let ConditionSet::Conditions(conditions) = &chain[0] else {
            panic!("no conditions")
        };
        assert_eq!(conditions[0].effect, ConditionEffect::DenyNoOpinion);
        assert_eq!(chain[1], ConditionSet::Allowed);
    }

    #[test]
    fn a_missing_allowed_fails() {
        assert!(status(r#""reason":"x""#).is_err());
    }

    #[test]
    fn a_renamed_chain_fails() {
        let e = status(r#""allowed":false,"conditionChain":[]"#).unwrap_err();
        assert!(e.contains("unknown field"), "{e}");
    }

    #[test]
    fn exclusive_fields_fail() {
        assert!(status(r#""allowed":true,"denied":true"#).is_err());
        let chain = format!(
            r#""conditionsChain":[{{"conditions":[{}]}}]"#,
            condition("a", "Allow")
        );
        assert!(status(&format!(r#""allowed":true,{chain}"#)).is_err());
        assert!(status(&format!(r#""allowed":false,"denied":true,{chain}"#)).is_err());
        assert!(status(r#""allowed":false,"conditionsChain":[]"#).is_err());
        assert!(
            status(r#""allowed":false,"conditionsChain":[{"allowed":true,"denied":true}]"#)
                .is_err()
        );
        assert!(status(r#""allowed":false,"conditionsChain":[{}]"#).is_err());
        let a = condition("a", "Allow");
        assert!(status(&format!(
            r#""allowed":false,"conditionsChain":[{{"allowed":true,"conditions":[{a}]}}]"#
        ))
        .is_err());
        assert!(status(&format!(
            r#""allowed":false,"conditionsChain":[{{"denied":true,"conditions":[{a}]}}]"#
        ))
        .is_err());
        let twice = format!(
            r#""allowed":false,"conditionsChain":[{{"conditions":[{},{}]}}]"#,
            condition("a", "Allow"),
            condition("a", "Allow")
        );
        assert!(status(&twice).unwrap_err().contains("twice"));
    }

    #[test]
    fn the_wire_names_of_the_effects() {
        let effect = |s: &str| serde_json::from_value::<ConditionEffect>(Value::String(s.into()));
        assert_eq!(effect("Allow").unwrap(), ConditionEffect::Allow);
        assert_eq!(effect("DenyRequest").unwrap(), ConditionEffect::DenyRequest);
        assert_eq!(
            effect("DenyNoOpinion").unwrap(),
            ConditionEffect::DenyNoOpinion
        );
        assert!(effect("Deny").is_err());
    }

    #[test]
    fn a_chain_matches_only_the_same_chain() {
        let chain = |text: &str, effect: &str, id: &str, tail: &str| {
            status(&format!(
                r#""allowed":false,"conditionsChain":[{{"conditions":[{{"id":"{id}","effect":"{effect}","type":"t","condition":"{text}"}}]}}{tail}]"#
            ))
            .unwrap()
        };
        let want = chain("c", "Allow", "a", "");
        assert!(chain("c", "Allow", "a", "").matches(&want));
        assert!(
            !chain("other", "Allow", "a", "").matches(&want),
            "condition text"
        );
        assert!(!chain("c", "DenyRequest", "a", "").matches(&want), "effect");
        assert!(!chain("c", "Allow", "b", "").matches(&want), "id");
        assert!(
            !chain("c", "Allow", "a", r#",{"allowed":true}"#).matches(&want),
            "a trailing set"
        );
        assert!(!want.matches(&chain("c", "Allow", "a", r#",{"allowed":true}"#)));
    }

    #[test]
    fn conditions_are_sorted_and_uuids_numbered() {
        let u1 = "1f89ea9d-aa78-4b45-a9d4-9655eae67013";
        let u2 = "2F89EA9D-aa78-4b45-a9d4-9655eae67013";
        assert_eq!(
            number_uuids(&format!("a\"{u1}\" b\"{u2}\" c\"{u1}\" é 12-34")),
            "a\"<uuid1>\" b\"<uuid2>\" c\"<uuid1>\" é 12-34"
        );
        let chain = format!(
            r#""allowed":false,"conditionsChain":[{{"conditions":[{},{}]}}]"#,
            condition("policy4", "Allow"),
            condition("policy3", "Allow")
        );
        let Decision::Conditional(chain) = status(&chain).unwrap() else {
            panic!("not conditional")
        };
        let ConditionSet::Conditions(conditions) = &chain[0] else {
            panic!("no conditions")
        };
        let ids: Vec<_> = conditions.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, ["policy3", "policy4"]);
    }

    #[test]
    fn a_decision_matches_the_stated_reason_only() {
        let got = status(r#""allowed":false,"reason":"denied by policies""#).unwrap();
        let want = |reason: Option<&str>| {
            Decision::NoOpinion(UnconditionalDecisionData {
                reason: reason.map(String::from),
                evaluation_error: None,
            })
        };
        assert!(got.matches(&want(None)));
        assert!(got.matches(&want(Some("denied by policies"))));
        assert!(!got.matches(&want(Some("denied by"))));
        assert!(!got.matches(&Decision::Allow(Default::default())));
    }
}
