//! The SubjectAccessReview of the tests: the request is the official type of `k8s-openapi`, plus what Kubernetes
//! v1.38.0 adds, and the answer is parsed into a [`Decision`].
//!
//! Checked against `k8s-openapi` 0.25.0 with the feature `v1_33` (the version `kube` 1.1.0 is built for):
//! `api::authorization::v1::SubjectAccessReviewStatus` has `allowed`, `denied`, `evaluationError` and `reason`.
//! It lacks the conditional-authorization fields of v1.38.0 (`types.go` at `bc998a1`): `spec.authorizationOptions`
//! and `status.conditionalDecision`, a `ConditionsAwareDecision`: a `type` and its member, here a `conditionsMap` of
//! `denyConditions`, `noOpinionConditions` and `allowConditions`, each condition with `id`, `condition`, `type` and
//! `description`, or a `union` of the decisions of several authorizers. So the request of a client that handles
//! conditional decisions is written as JSON ([`conditional_request`]), and the status is parsed by the types here.
//!
//! The parse is strict on the wire so that a renamed or dropped field fails a test (the server's own type and
//! a decode into it share the same serde code, so a round trip alone would not notice): an unknown key fails,
//! `allowed` is required, and `k8s-openapi` requires the `apiVersion` and `kind` of a SubjectAccessReview.

use k8s_openapi::api::authorization::v1::{SubjectAccessReview, SubjectAccessReviewSpec};
use k8s_openapi::apimachinery::pkg::apis::meta::v1::ObjectMeta;
use serde::{Deserialize, Deserializer};
use serde_json::Value;

/// A decision: an answer of the webhook or the API server, or what a case expects. An answer is the expected one when
/// the two are equal: the kind, the reason and the evaluation error, or the conditions.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Decision {
    Allow(UnconditionalDecisionData),
    Deny(UnconditionalDecisionData),
    NoOpinion(UnconditionalDecisionData),
    /// The `ConditionsMap` of a conditional decision, the answer to a client that handles conditions.
    Conditional(ConditionsMap),
    /// The webhook answers HTTP 500 with this body instead of a SubjectAccessReview.
    HttpError(String),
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

/// Go `ConditionsMap`, as a case writes it: `deny`, `no_opinion` and `allow` for `denyConditions`,
/// `noOpinionConditions` and `allowConditions`. At least one condition; each list sorted by `id`, as the API says
/// each is a set keyed by `id`, and an `id` at most once in the map.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(try_from = "CaseConditionsMap")]
pub struct ConditionsMap {
    pub deny: Vec<Condition>,
    pub no_opinion: Vec<Condition>,
    pub allow: Vec<Condition>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CaseConditionsMap {
    #[serde(default)]
    deny: Vec<Condition>,
    #[serde(default)]
    no_opinion: Vec<Condition>,
    #[serde(default)]
    allow: Vec<Condition>,
}

impl TryFrom<CaseConditionsMap> for ConditionsMap {
    type Error = String;

    fn try_from(m: CaseConditionsMap) -> Result<ConditionsMap, String> {
        ConditionsMap::new(m.deny, m.no_opinion, m.allow)
    }
}

impl ConditionsMap {
    fn new(
        deny: Vec<Condition>,
        no_opinion: Vec<Condition>,
        allow: Vec<Condition>,
    ) -> Result<ConditionsMap, String> {
        let mut map = ConditionsMap {
            deny,
            no_opinion,
            allow,
        };
        let mut ids: Vec<&str> = vec![];
        for list in [&mut map.deny, &mut map.no_opinion, &mut map.allow] {
            list.sort_by(|a, b| a.id.cmp(&b.id));
        }
        for c in map.deny.iter().chain(&map.no_opinion).chain(&map.allow) {
            if ids.contains(&c.id.as_str()) {
                return Err(format!("the condition id {:?} appears twice", c.id));
            }
            ids.push(&c.id);
        }
        if ids.is_empty() {
            return Err("a ConditionsMap without conditions".into());
        }
        Ok(map)
    }
}

/// Go `Condition`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Condition {
    pub id: String,
    pub r#type: String,
    /// The uuids in the text are numbered, see [`number_uuids`].
    #[serde(deserialize_with = "numbered_uuids")]
    pub condition: String,
    #[serde(default)]
    pub description: Option<String>,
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

/// Go `ConditionsAwareDecision` on the wire: a `type` and the member of that type. Only a `ConditionsMap` carries
/// conditions; a `Union` holds the decisions of several authorizers, which the API server writes when more than one
/// decided.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ConditionsAwareDecision {
    pub r#type: String,
    #[serde(default)]
    conditions_map: Option<WireConditionsMap>,
    #[serde(default)]
    pub union: Option<Vec<UnionedDecision>>,
    #[serde(default)]
    allow: Option<Value>,
    #[serde(default)]
    deny: Option<Value>,
    #[serde(default)]
    no_opinion: Option<Value>,
}

/// One authorizer's decision in a `Union`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UnionedDecision {
    #[serde(default)]
    pub authorizer_name: String,
    pub decision: ConditionsAwareDecision,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct WireConditionsMap {
    #[serde(default)]
    deny_conditions: Vec<Condition>,
    #[serde(default)]
    no_opinion_conditions: Vec<Condition>,
    #[serde(default)]
    allow_conditions: Vec<Condition>,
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
    pub fn conditions_map(&self) -> Result<Option<ConditionsMap>, String> {
        match (self.r#type.as_str(), &self.conditions_map) {
            ("ConditionsMap", Some(m)) => ConditionsMap::new(
                m.deny_conditions.clone(),
                m.no_opinion_conditions.clone(),
                m.allow_conditions.clone(),
            )
            .map(Some),
            ("ConditionsMap", None) => {
                Err("a ConditionsMap decision without a conditionsMap".into())
            }
            _ => Ok(None),
        }
    }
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
    conditional_decision: Option<ConditionsAwareDecision>,
}

/// A parsed answer: the decision, and the conditional decision of the API server as it is (a `Union` when more
/// than one authorizer decided), which a decision has only when it is a single `ConditionsMap`.
#[derive(Debug, Clone, PartialEq)]
pub struct Answer {
    pub decision: Decision,
    pub conditional_decision: Option<ConditionsAwareDecision>,
}

impl TryFrom<WireStatus> for Answer {
    type Error = String;

    fn try_from(s: WireStatus) -> Result<Answer, String> {
        let data = UnconditionalDecisionData {
            // a reason can name an entity by its uuid too, as the conditions do
            reason: Some(number_uuids(&s.reason)).filter(|r| !r.is_empty()),
            evaluation_error: Some(s.evaluation_error).filter(|e| !e.is_empty()),
        };
        if s.allowed && s.denied {
            return Err("allowed and denied at once".into());
        }
        let map = match &s.conditional_decision {
            Some(decision) => {
                if s.allowed || s.denied {
                    return Err("a conditionalDecision needs allowed and denied false".into());
                }
                decision.conditions_map()?
            }
            None => None,
        };
        // the order is denied, conditional, allowed, no opinion; the checks above make them exclusive
        let decision = if s.denied {
            Decision::Deny(data)
        } else if let Some(map) = map {
            Decision::Conditional(map)
        } else if s.allowed {
            Decision::Allow(data)
        } else {
            Decision::NoOpinion(data)
        };
        Ok(Answer {
            decision,
            conditional_decision: s.conditional_decision,
        })
    }
}

impl Answer {
    /// Parses the `status` of the body of any review.
    pub fn decode(body: &str) -> Result<Answer, String> {
        let raw: Value = serde_json::from_str(body).map_err(|e| format!("{e}: {body}"))?;
        let status = raw
            .get("status")
            .ok_or_else(|| format!("no status in {body}"))?;
        let status: WireStatus =
            serde_json::from_value(status.clone()).map_err(|e| format!("{e}: {body}"))?;
        Answer::try_from(status).map_err(|e| format!("{e}: {body}"))
    }
}

impl Decision {
    /// Parses the `status` of the body of any review. A conditional decision that is not a single `ConditionsMap`
    /// (a `Union`) is no opinion here: [`Answer`] has it.
    pub fn decode(body: &str) -> Result<Decision, String> {
        Ok(Answer::decode(body)?.decision)
    }

    /// Parses the body of the answer to a SubjectAccessReview: `k8s-openapi`'s type, which needs the right
    /// `apiVersion` and `kind`, and the decision in it.
    pub fn decode_review(body: &str) -> Result<(SubjectAccessReview, Decision), String> {
        let review: SubjectAccessReview =
            serde_json::from_str(body).map_err(|e| format!("{e}: {body}"))?;
        Ok((review, Decision::decode(body)?))
    }

    pub fn is_conditional(&self) -> bool {
        matches!(self, Decision::Conditional(_))
    }
}

/// A request body of a client that does not handle conditional decisions: the spec in an official
/// `SubjectAccessReview`, which serializes `apiVersion` and `kind`. A conditional decision is answered to it as the
/// decision it fails closed to.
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

#[cfg(test)]
mod tests {
    use super::*;

    const ALLOW: &str = r#"{"apiVersion":"authorization.k8s.io/v1","kind":"SubjectAccessReview","spec":{},"status":{"allowed":true}}"#;

    fn status(s: &str) -> Result<Decision, String> {
        Decision::decode(&ALLOW.replace(r#""allowed":true"#, s))
    }

    fn condition(id: &str) -> String {
        format!(r#"{{"id":"{id}","type":"t","condition":"c"}}"#)
    }

    fn map(lists: &str) -> String {
        format!(
            r#""allowed":false,"conditionalDecision":{{"type":"ConditionsMap","conditionsMap":{{{lists}}}}}"#
        )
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
        let lists = format!(
            r#""noOpinionConditions":[{}],"allowConditions":[{}]"#,
            condition("a"),
            condition("b")
        );
        let Decision::Conditional(map) = status(&map(&lists)).unwrap() else {
            panic!("not conditional")
        };
        assert_eq!(map.no_opinion[0].id, "a");
        assert_eq!(map.allow[0].id, "b");
        assert!(map.deny.is_empty());
    }

    #[test]
    fn a_missing_allowed_fails() {
        assert!(status(r#""reason":"x""#).is_err());
    }

    #[test]
    fn a_renamed_field_fails() {
        let e = status(r#""allowed":false,"conditionsChain":[]"#).unwrap_err();
        assert!(e.contains("unknown field"), "{e}");
        let e = status(&map(&format!(r#""allowConditionz":[{}]"#, condition("a")))).unwrap_err();
        assert!(e.contains("unknown field"), "{e}");
    }

    #[test]
    fn exclusive_fields_fail() {
        assert!(status(r#""allowed":true,"denied":true"#).is_err());
        let lists = format!(r#""allowConditions":[{}]"#, condition("a"));
        assert!(status(&map(&lists).replace(r#""allowed":false"#, r#""allowed":true"#)).is_err());
        assert!(status(
            &map(&lists).replace(r#""allowed":false"#, r#""allowed":false,"denied":true"#)
        )
        .is_err());
        assert!(status(&map("")).is_err(), "no conditions");
        let twice = format!(
            r#""noOpinionConditions":[{}],"allowConditions":[{}]"#,
            condition("a"),
            condition("a")
        );
        assert!(status(&map(&twice)).unwrap_err().contains("twice"));
    }

    #[test]
    fn a_union_is_no_opinion_and_kept_as_it_is() {
        let lists = format!(r#""allowConditions":[{}]"#, condition("a"));
        let body = ALLOW.replace(
            r#""allowed":true"#,
            &format!(
                r#""allowed":false,"conditionalDecision":{{"type":"Union","union":[{{"authorizerName":"cedar","decision":{{"type":"ConditionsMap","conditionsMap":{{{lists}}}}}}},{{"authorizerName":"rbac","decision":{{"type":"NoOpinion","noOpinion":{{}}}}}}]}}"#
            ),
        );
        let answer = Answer::decode(&body).unwrap();
        assert!(matches!(answer.decision, Decision::NoOpinion(_)));
        let decision = answer.conditional_decision.unwrap();
        let leaves = decision.leaves();
        assert_eq!(leaves.len(), 2);
        assert_eq!(leaves[0].0, "cedar");
        let map = leaves[0].1.conditions_map().unwrap().unwrap();
        assert_eq!(map.allow[0].id, "a");
        assert_eq!(leaves[1].1.conditions_map().unwrap(), None);
    }

    #[test]
    fn a_map_equals_only_the_same_map() {
        let one = |list: &str, id: &str, text: &str| {
            status(&map(&format!(
                r#""{list}":[{{"id":"{id}","type":"t","condition":"{text}"}}]"#
            )))
            .unwrap()
        };
        let want = one("allowConditions", "a", "c");
        assert_eq!(one("allowConditions", "a", "c"), want);
        assert_ne!(one("allowConditions", "a", "other"), want, "condition text");
        assert_ne!(one("noOpinionConditions", "a", "c"), want, "effect");
        assert_ne!(one("allowConditions", "b", "c"), want, "id");
    }

    #[test]
    fn conditions_are_sorted_and_uuids_numbered() {
        let u1 = "1f89ea9d-aa78-4b45-a9d4-9655eae67013";
        let u2 = "2F89EA9D-aa78-4b45-a9d4-9655eae67013";
        assert_eq!(
            number_uuids(&format!("a\"{u1}\" b\"{u2}\" c\"{u1}\" é 12-34")),
            "a\"<uuid1>\" b\"<uuid2>\" c\"<uuid1>\" é 12-34"
        );
        let lists = format!(
            r#""allowConditions":[{},{}]"#,
            condition("policy4"),
            condition("policy3")
        );
        let Decision::Conditional(map) = status(&map(&lists)).unwrap() else {
            panic!("not conditional")
        };
        let ids: Vec<_> = map.allow.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, ["policy3", "policy4"]);
        let reason = format!(r#""allowed":false,"reason":"a \"{u1}\" b""#);
        let Decision::NoOpinion(data) = status(&reason).unwrap() else {
            panic!("not no opinion")
        };
        assert_eq!(data.reason.as_deref(), Some("a \"<uuid1>\" b"));
    }

    #[test]
    fn a_decision_equals_only_the_same_reason_and_error() {
        let got = status(r#""allowed":false,"reason":"denied by policies","evaluationError":"e""#)
            .unwrap();
        let want = |reason: Option<&str>, error: Option<&str>| {
            Decision::NoOpinion(UnconditionalDecisionData {
                reason: reason.map(String::from),
                evaluation_error: error.map(String::from),
            })
        };
        assert_eq!(got, want(Some("denied by policies"), Some("e")));
        assert_ne!(got, want(None, Some("e")), "an unstated reason");
        assert_ne!(
            got,
            want(Some("denied by"), Some("e")),
            "a part of the reason"
        );
        assert_ne!(
            got,
            want(Some("denied by policies"), None),
            "an unstated error"
        );
        assert_ne!(
            got,
            want(Some("denied by policies"), Some("f")),
            "another error"
        );
        assert_ne!(got, Decision::Allow(Default::default()));
    }
}
