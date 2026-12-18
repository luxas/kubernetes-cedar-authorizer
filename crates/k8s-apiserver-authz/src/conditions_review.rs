//! The `AuthorizationConditionsReview` (`authorization.k8s.io/v1alpha1`) of Kubernetes v1.38.0-rc.0, which the API
//! server sends to `/conditionsreview` to have the conditions of a conditional decision evaluated against the object
//! of a write, and the evaluation of a `ConditionsMap`.
//!
//! Go: `staging/src/k8s.io/api/authorization/v1alpha1/types.go` at `3e91cbd` (`AuthorizationConditionsReview`,
//! `AuthorizationConditionsRequest`, `AuthorizationConditionsResponse`), the fields of `admission/v1.AdmissionRequest`
//! that the evaluation reads, and `staging/src/k8s.io/apiserver/pkg/authorization/authorizer/evaluate.go`
//! (`ConditionsMap.Evaluate`).

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{Condition, ConditionsAwareDecision, ConditionsMap, UnconditionalDecision};

/// Go `AuthorizationConditionsReview`. The metadata is not read.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthorizationConditionsReview {
    #[serde(default)]
    pub api_version: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request: Option<AuthorizationConditionsRequest>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub response: Option<AuthorizationConditionsResponse>,
}

/// Go `AuthorizationConditionsRequest`: the decision this webhook gave at authorization, and the admission request
/// of the write.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthorizationConditionsRequest {
    pub decision: ConditionsAwareDecision,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub admission_request: Option<AdmissionRequest>,
}

/// Go `AuthorizationConditionsResponse`: the decision evaluated, which is `Allow`, `Deny` or `NoOpinion`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthorizationConditionsResponse {
    pub uid: String,
    pub decision: ConditionsAwareDecision,
}

/// The fields of Go `admission/v1.AdmissionRequest` that the evaluation reads; the others are ignored.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdmissionRequest {
    #[serde(default)]
    pub uid: String,
    /// The resource of the request as the client named it (`requestResource` is the one after conversion).
    #[serde(default)]
    pub resource: GroupVersionResource,
    #[serde(default)]
    pub sub_resource: String,
    /// The resource the client asked for, before the API server converted it to `resource`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request_resource: Option<GroupVersionResource>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request_sub_resource: Option<String>,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub namespace: String,
    /// `CREATE`, `UPDATE`, `DELETE` or `CONNECT`.
    #[serde(default)]
    pub operation: String,
    #[serde(default)]
    pub user_info: AdmissionUserInfo,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub object: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub old_object: Option<Value>,
}

/// Go `metav1.GroupVersionResource`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct GroupVersionResource {
    #[serde(default)]
    pub group: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub resource: String,
}

/// Go `authentication/v1.UserInfo`, the user of an admission request.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AdmissionUserInfo {
    #[serde(default)]
    pub username: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uid: Option<String>,
    #[serde(default)]
    pub groups: Vec<String>,
    #[serde(default)]
    pub extra: std::collections::BTreeMap<String, Vec<String>>,
}

impl ConditionsAwareDecision {
    /// Go `ConditionsAwareDecisionAllow`.
    pub fn allow(reason: String) -> Self {
        Self {
            r#type: "Allow".to_string(),
            allow: Some(UnconditionalDecision::reason(reason, None)),
            ..Default::default()
        }
    }

    /// Go `ConditionsAwareDecisionDeny`.
    pub fn deny(reason: String, evaluation_error: Option<String>) -> Self {
        Self {
            r#type: "Deny".to_string(),
            deny: Some(UnconditionalDecision::reason(reason, evaluation_error)),
            ..Default::default()
        }
    }

    /// Go `ConditionsAwareDecisionNoOpinion`.
    pub fn no_opinion(reason: String, evaluation_error: Option<String>) -> Self {
        Self {
            r#type: "NoOpinion".to_string(),
            no_opinion: Some(UnconditionalDecision::reason(reason, evaluation_error)),
            ..Default::default()
        }
    }
}

impl UnconditionalDecision {
    fn reason(reason: String, evaluation_error: Option<String>) -> Self {
        Self {
            reason: Some(reason),
            evaluation_error,
        }
    }
}

impl ConditionsMap {
    /// Go `ConditionsMap.Evaluate` with an evaluator that evaluates every condition (it never answers
    /// "unevaluatable"): Deny before NoOpinion before Allow. Within the conditions of one effect, the first that
    /// holds decides; a condition that fails to evaluate makes a Deny condition Deny, a NoOpinion condition
    /// NoOpinion, and an Allow condition NoOpinion. When nothing holds, NoOpinion.
    pub fn evaluate(
        &self,
        mut evaluate: impl FnMut(&Condition) -> Result<bool, String>,
    ) -> ConditionsAwareDecision {
        let mut effect = |conditions: &[Condition], name: &str, applied: &str| {
            let mut errors = vec![];
            for c in conditions {
                match evaluate(c) {
                    Ok(true) => return Some(Ok(format!("condition {:?} {applied}", c.id))),
                    Ok(false) => {}
                    Err(e) => errors.push(format!(
                        "condition {:?} with effect={name} evaluated to an error: {e}",
                        c.id
                    )),
                }
            }
            (!errors.is_empty()).then(|| Err(errors.join(", ")))
        };
        const ERRORS: &str = "one or more conditional evaluation errors occurred";
        match effect(&self.deny_conditions, "Deny", "denied the request") {
            Some(Ok(reason)) => return ConditionsAwareDecision::deny(reason, None),
            Some(Err(errors)) => return ConditionsAwareDecision::deny(ERRORS.into(), Some(errors)),
            None => {}
        }
        match effect(
            &self.no_opinion_conditions,
            "NoOpinion",
            "evaluated to NoOpinion",
        ) {
            Some(Ok(reason)) => return ConditionsAwareDecision::no_opinion(reason, None),
            Some(Err(errors)) => {
                return ConditionsAwareDecision::no_opinion(ERRORS.into(), Some(errors))
            }
            None => {}
        }
        match effect(&self.allow_conditions, "Allow", "allowed the request") {
            Some(Ok(reason)) => ConditionsAwareDecision::allow(reason),
            Some(Err(errors)) => ConditionsAwareDecision::no_opinion(ERRORS.into(), Some(errors)),
            None => ConditionsAwareDecision::no_opinion("no conditions matched".into(), None),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn condition(id: &str) -> Condition {
        Condition {
            id: id.to_string(),
            condition: id.to_string(),
            ..Default::default()
        }
    }

    fn map(deny: &[&str], no_opinion: &[&str], allow: &[&str]) -> ConditionsMap {
        ConditionsMap {
            deny_conditions: deny.iter().map(|c| condition(c)).collect(),
            no_opinion_conditions: no_opinion.iter().map(|c| condition(c)).collect(),
            allow_conditions: allow.iter().map(|c| condition(c)).collect(),
        }
    }

    /// Each condition is named by its result: `t` holds, `f` does not, `e` fails to evaluate.
    fn decide(m: &ConditionsMap) -> String {
        m.evaluate(|c| match &c.condition[..1] {
            "t" => Ok(true),
            "f" => Ok(false),
            _ => Err("failed".into()),
        })
        .r#type
    }

    /// The table of `evaluate.go`: Deny before NoOpinion before Allow, an error closed for its effect.
    #[test]
    fn a_map_is_evaluated_as_the_api_server_evaluates_it() {
        for (m, want) in [
            (map(&["t1"], &["t2"], &["t3"]), "Deny"),
            (map(&["e1"], &[], &["t2"]), "Deny"),
            (map(&["f1", "e2"], &[], &["t3"]), "Deny"),
            (map(&["f1"], &["t2"], &["t3"]), "NoOpinion"),
            (map(&["f1"], &["e2"], &["t3"]), "NoOpinion"),
            (map(&["f1"], &["f2"], &["t3"]), "Allow"),
            (map(&[], &[], &["e1", "t2"]), "Allow"),
            (map(&[], &[], &["e1", "f2"]), "NoOpinion"),
            (map(&[], &[], &["f1"]), "NoOpinion"),
            (map(&["f1"], &["f2"], &[]), "NoOpinion"),
        ] {
            assert_eq!(decide(&m), want, "{m:?}");
        }
    }

    /// The first condition that holds decides, and the ones after it are not evaluated.
    #[test]
    fn the_first_condition_that_holds_decides() {
        let mut seen = vec![];
        let decision = map(&[], &[], &["f1", "t2", "t3"]).evaluate(|c| {
            seen.push(c.id.clone());
            Ok(c.id.starts_with('t'))
        });
        assert_eq!(decision.r#type, "Allow");
        assert_eq!(
            decision.allow.unwrap().reason.unwrap(),
            r#"condition "t2" allowed the request"#
        );
        assert_eq!(seen, ["f1", "t2"]);
    }

    #[test]
    fn a_review_reads_the_fields_of_the_admission_request() {
        let review: AuthorizationConditionsReview = serde_json::from_value(serde_json::json!({
            "apiVersion": "authorization.k8s.io/v1alpha1",
            "kind": "AuthorizationConditionsReview",
            "request": {
                "decision": {"type": "ConditionsMap", "conditionsMap": {"allowConditions": [
                    {"id": "kubernetes.cedarpolicy.com/policy0", "type": "t", "condition": "c"}]}},
                "admissionRequest": {
                    "uid": "u-1",
                    "kind": {"group": "", "version": "v1", "kind": "Secret"},
                    "resource": {"group": "", "version": "v1", "resource": "secrets"},
                    "requestKind": {"group": "", "version": "v1", "kind": "Secret"},
                    "name": "s-1", "namespace": "ns", "operation": "CREATE",
                    "userInfo": {"username": "alice", "groups": ["g"], "extra": {"k": ["v"]}},
                    "object": {"type": "Opaque"}, "oldObject": null, "dryRun": false
                }
            }
        }))
        .unwrap();
        let request = review.request.unwrap();
        let admission = request.admission_request.unwrap();
        assert_eq!(request.decision.r#type, "ConditionsMap");
        assert_eq!(
            (admission.uid.as_str(), admission.operation.as_str()),
            ("u-1", "CREATE")
        );
        assert_eq!(admission.resource.resource, "secrets");
        assert_eq!(admission.user_info.username, "alice");
        assert_eq!(
            admission.object,
            Some(serde_json::json!({"type": "Opaque"}))
        );
        assert_eq!(admission.old_object, None);
    }
}
