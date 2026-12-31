//! What the authorizer answers, and why. The policy outcome (`kube_invariants::Outcome`) says which policies are
//! true or residual; the verdict adds what the request can carry (conditions, a selector check) and the cause of the
//! answer; `respond` turns it into the answer on the wire, with the reason rendered from the cause.

use crate::cedar_adapter::{ConditionFormat, Residuals};
use crate::decision::PolicyId;
use crate::k8s_authorizer::{AuthorizerError, Response};

pub enum Verdict {
    Allow(AllowCause),
    NoOpinion(NoOpinionCause),
    Conditional(Box<Residuals>),
    // A Deny variant goes here when forbid-as-Deny lands.
}

pub enum AllowCause {
    /// These permits are true, and no forbid is true or residual.
    Permits(Vec<PolicyId>),
    /// The selector check: the policies allow every object that the selectors select.
    EverySelectedObject,
}

pub enum NoOpinionCause {
    /// No permit is true or residual.
    NoPermit,
    /// These forbids are true. That is NoOpinion: the policies do not allow the request, and the authorizers after
    /// this one decide. (A forbid mode that answers Deny would choose here.)
    Forbidden(Vec<PolicyId>),
    /// The selector check: the selectors also select objects that the policies do not allow. One solver question
    /// cannot tell a forbid from a missing permit.
    NotEverySelectedObject,
    /// The answer depends on conditions that the request cannot carry.
    ConditionsUnsupported {
        why: Unsupported,
        conditions: Box<Residuals>,
    },
    /// A condition reads a request or stored object that the schema types as another shape than the object of the
    /// request, so it cannot be sent.
    ObjectTypeMismatch(String),
    /// A policy that can apply reads a request or stored object that is not built for this request (the connect
    /// options of a connect subresource); the text says which.
    ConnectOptionsNotBuilt(String),
    /// The schema has no action for the verb, so no policy can allow it.
    UnknownAction,
    /// The verb `*`: this action is not allowed.
    NotAllowedForAction {
        action: String,
        cause: Box<NoOpinionCause>,
    },
}

/// Why a request cannot carry conditions.
pub enum Unsupported {
    NonResourceRequest,
    /// No exact group, version and resource, or selectors.
    InexactResource,
    /// The action has no object to put conditions on, and no selectors (get, impersonate, a custom verb).
    ActionCannotCarryConditions,
    /// The verb `*` is allowed only if every action is allowed unconditionally.
    VerbAny,
    /// The conditions read an entity of which only the id is known, which nothing can evaluate.
    UnknownEntity,
}

impl AllowCause {
    fn reason(&self, action: &str) -> String {
        match self {
            AllowCause::Permits(ids) => format!("action {action} allowed by policies {ids:?}"),
            AllowCause::EverySelectedObject => {
                format!(
                    "action {action}: the policies allow every object that the selectors select"
                )
            }
        }
    }
}

impl NoOpinionCause {
    fn reason(&self, action: &str) -> String {
        match self {
            NoOpinionCause::NoPermit => format!("no allow policy matched action {action}"),
            NoOpinionCause::Forbidden(ids) => format!(
                "action {action}: no allow policy matched, or a forbid policy matched (forbid policies {ids:?})"
            ),
            NoOpinionCause::NotEverySelectedObject => format!(
                "action {action}: the selectors also select objects that the policies do not allow"
            ),
            NoOpinionCause::ConditionsUnsupported { why, conditions } => {
                let request = match why {
                    Unsupported::NonResourceRequest => "a non-resource request".to_string(),
                    Unsupported::InexactResource => {
                        "a request without an exact group, version and resource, or selectors".to_string()
                    }
                    Unsupported::ActionCannotCarryConditions => format!("the verb {action}"),
                    Unsupported::VerbAny => {
                        return format!(
                            "action {action} is not unconditionally allowed. conditions: '{}'",
                            conditions
                        )
                    }
                    Unsupported::UnknownEntity => {
                        let forbids = conditions.forbids();
                        return match forbids.is_empty() {
                            true => format!(
                                "action {action}: the answer depends on conditions on an entity of which only the id is known, which nothing can evaluate"
                            ),
                            false => format!(
                                "action {action}: a forbid policy matches on conditions on an entity of which only the id is known (forbid policies {forbids:?}), which nothing can evaluate"
                            ),
                        };
                    }
                };
                let forbids = conditions.forbids();
                if forbids.is_empty() {
                    format!("action {action}: the answer depends on conditions, which {request} cannot carry")
                } else {
                    format!(
                        "action {action}: a forbid policy matches on conditions (forbid policies {forbids:?}), which {request} cannot carry"
                    )
                }
            }
            NoOpinionCause::ObjectTypeMismatch(mismatch) => format!(
                "action {action}: the conditions read an object that the schema types wrongly ({mismatch})"
            ),
            NoOpinionCause::ConnectOptionsNotBuilt(what) => format!("action {action}: {what}"),
            NoOpinionCause::UnknownAction => {
                format!("no allow policy matched action {action}: the schema has no such action")
            }
            NoOpinionCause::NotAllowedForAction { action, cause } => cause.reason(action),
        }
    }
}

impl Verdict {
    /// The verdict of the verb `*` from the verdicts of its actions, in the order they were checked: Allow if every
    /// action is allowed (the permits of all of them), else NoOpinion for the first action that is not allowed. A
    /// conditional action is not allowed: the verb `*` carries no conditions.
    pub fn all_of(verdicts: Vec<(String, Verdict)>) -> Verdict {
        let mut ids: Vec<PolicyId> = Vec::new();
        for (action, verdict) in verdicts {
            let cause = match verdict {
                Verdict::Allow(AllowCause::Permits(permits)) => {
                    ids.extend(permits);
                    continue;
                }
                Verdict::Allow(AllowCause::EverySelectedObject) => continue,
                Verdict::NoOpinion(cause) => cause,
                Verdict::Conditional(conditions) => NoOpinionCause::ConditionsUnsupported {
                    why: Unsupported::VerbAny,
                    conditions,
                },
            };
            return Verdict::NoOpinion(NoOpinionCause::NotAllowedForAction {
                action,
                cause: Box::new(cause),
            });
        }
        ids.sort_by_key(|id| id.0.clone());
        ids.dedup();
        Verdict::Allow(AllowCause::Permits(ids))
    }
}

/// The answer on the wire for the verdict of `action`, with the conditions of a conditional verdict written in
/// `format`.
pub fn respond(
    action: &str,
    verdict: Verdict,
    format: ConditionFormat,
) -> Result<Response, AuthorizerError> {
    Ok(match verdict {
        Verdict::Allow(cause) => Response::allow().with_reason(cause.reason(action).into()),
        Verdict::NoOpinion(cause) => {
            Response::no_opinion().with_reason(cause.reason(action).into())
        }
        Verdict::Conditional(conditions) => Response::conditional(conditions.conditions(format)?),
    })
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use cedar_policy_core::extensions::Extensions;
    use cedar_policy_core::validator::json_schema::Fragment;

    use super::*;
    use crate::cedar_adapter::{PolicySet, Schema};
    use crate::k8s_authorizer::{Decision, Reason};

    fn id(s: &str) -> PolicyId {
        PolicyId::from(s)
    }

    /// Conditions of one residual permit `policy0`, and of the residual forbid `policy1` if `forbid`.
    fn conditions(forbid: bool) -> Box<Residuals> {
        let (fragment, _) = Fragment::from_cedarschema_str(
            include_str!("../../../../tests/testfiles/e2e.cedarschema"),
            Extensions::all_available(),
        )
        .unwrap();
        let schema = Arc::new(Schema::new(fragment).unwrap());
        let mut text =
            "permit (principal, action, resource) when { resource.name == \"a\" };".to_string();
        if forbid {
            text += "\nforbid (principal, action, resource) when { resource.name == \"b\" };";
        }
        Box::new(Residuals::of_policies(
            PolicySet::from_str(&text, schema).unwrap(),
        ))
    }

    fn no_opinion(reason: &str) -> (Decision, Reason) {
        (Decision::NoOpinion, reason.to_string().into())
    }

    fn answer(action: &str, verdict: Verdict) -> (Decision, Reason) {
        let response = respond(action, verdict, ConditionFormat::Cedar).unwrap();
        (response.decision, response.reason)
    }

    #[test]
    fn respond_renders_the_reason_from_the_cause() {
        assert_eq!(
            answer(
                "get",
                Verdict::Allow(AllowCause::Permits(vec![id("p0"), id("p1")]))
            ),
            (
                Decision::Allow,
                r#"action get allowed by policies [PolicyID("p0"), PolicyID("p1")]"#
                    .to_string()
                    .into()
            )
        );
        assert_eq!(
            answer("list", Verdict::Allow(AllowCause::EverySelectedObject)),
            (
                Decision::Allow,
                "action list: the policies allow every object that the selectors select"
                    .to_string()
                    .into()
            )
        );
        assert_eq!(
            answer("get", Verdict::NoOpinion(NoOpinionCause::NoPermit)),
            no_opinion("no allow policy matched action get")
        );
        assert_eq!(
            answer(
                "get",
                Verdict::NoOpinion(NoOpinionCause::Forbidden(vec![id("f0")]))
            ),
            no_opinion(
                r#"action get: no allow policy matched, or a forbid policy matched (forbid policies [PolicyID("f0")])"#
            )
        );
        assert_eq!(
            answer(
                "watch",
                Verdict::NoOpinion(NoOpinionCause::NotEverySelectedObject)
            ),
            no_opinion(
                "action watch: the selectors also select objects that the policies do not allow"
            )
        );
        assert_eq!(
            answer(
                "get",
                Verdict::NoOpinion(NoOpinionCause::ConditionsUnsupported {
                    why: Unsupported::NonResourceRequest,
                    conditions: conditions(false),
                })
            ),
            no_opinion("action get: the answer depends on conditions, which a non-resource request cannot carry")
        );
        assert_eq!(
            answer(
                "get",
                Verdict::NoOpinion(NoOpinionCause::ConditionsUnsupported {
                    why: Unsupported::InexactResource,
                    conditions: conditions(true),
                })
            ),
            no_opinion(
                r#"action get: a forbid policy matches on conditions (forbid policies [PolicyID("policy1")]), which a request without an exact group, version and resource, or selectors cannot carry"#
            )
        );
        assert_eq!(
            answer(
                "get",
                Verdict::NoOpinion(NoOpinionCause::ConditionsUnsupported {
                    why: Unsupported::ActionCannotCarryConditions,
                    conditions: conditions(false),
                })
            ),
            no_opinion(
                "action get: the answer depends on conditions, which the verb get cannot carry"
            )
        );
        assert_eq!(
            answer(
                "get",
                Verdict::NoOpinion(NoOpinionCause::ConditionsUnsupported {
                    why: Unsupported::ActionCannotCarryConditions,
                    conditions: conditions(true),
                })
            ),
            no_opinion(
                r#"action get: a forbid policy matches on conditions (forbid policies [PolicyID("policy1")]), which the verb get cannot carry"#
            )
        );
        let policies = conditions(false).to_string();
        assert_eq!(
            answer(
                "update",
                Verdict::NoOpinion(NoOpinionCause::ConditionsUnsupported {
                    why: Unsupported::VerbAny,
                    conditions: conditions(false),
                })
            ),
            no_opinion(&format!(
                "action update is not unconditionally allowed. conditions: '{policies}'"
            ))
        );
        assert_eq!(
            answer(
                "update",
                Verdict::NoOpinion(NoOpinionCause::ObjectTypeMismatch("m".to_string()))
            ),
            no_opinion(
                "action update: the conditions read an object that the schema types wrongly (m)"
            )
        );
        assert_eq!(
            answer(
                "create",
                Verdict::NoOpinion(NoOpinionCause::ConnectOptionsNotBuilt("w".to_string()))
            ),
            no_opinion("action create: w")
        );
        assert_eq!(
            answer("gett", Verdict::NoOpinion(NoOpinionCause::UnknownAction)),
            no_opinion("no allow policy matched action gett: the schema has no such action")
        );
        // The action of the cause is named, not the verb `*`, and the cause is kept.
        assert_eq!(
            answer(
                "*",
                Verdict::NoOpinion(NoOpinionCause::NotAllowedForAction {
                    action: "create".to_string(),
                    cause: Box::new(NoOpinionCause::Forbidden(vec![id("f0")])),
                })
            ),
            no_opinion(
                r#"action create: no allow policy matched, or a forbid policy matched (forbid policies [PolicyID("f0")])"#
            )
        );
        // A conditional verdict is sent as conditions, with no reason. (One policy: a policy set does not keep the
        // order of its policies, and compares by text.)
        let response = respond(
            "get",
            Verdict::Conditional(conditions(false)),
            ConditionFormat::Cedar,
        )
        .unwrap();
        let written = conditions(false)
            .conditions(ConditionFormat::Cedar)
            .unwrap();
        assert_eq!(response.decision, Decision::Conditional(written));
        assert_eq!(response.reason, Reason::default());
    }

    fn allow(ids: &[&str]) -> Verdict {
        Verdict::Allow(AllowCause::Permits(ids.iter().map(|s| id(s)).collect()))
    }

    #[test]
    fn all_of_allows_only_if_every_action_is_allowed() {
        let all = |verdicts: Vec<(&str, Verdict)>| {
            answer(
                "*",
                Verdict::all_of(
                    verdicts
                        .into_iter()
                        .map(|(a, v)| (a.to_string(), v))
                        .collect(),
                ),
            )
        };
        // The permits of every action, once each, in order.
        assert_eq!(
            all(vec![
                ("create", allow(&["p2", "p0"])),
                ("list", Verdict::Allow(AllowCause::EverySelectedObject)),
                ("get", allow(&["p0", "p1"])),
            ]),
            (
                Decision::Allow,
                r#"action * allowed by policies [PolicyID("p0"), PolicyID("p1"), PolicyID("p2")]"#
                    .to_string()
                    .into()
            )
        );
        // The first action that is not allowed is named, with its cause.
        assert_eq!(
            all(vec![
                ("create", allow(&["p0"])),
                ("delete", Verdict::NoOpinion(NoOpinionCause::NoPermit)),
                (
                    "get",
                    Verdict::NoOpinion(NoOpinionCause::Forbidden(vec![id("f0")]))
                ),
            ]),
            no_opinion("no allow policy matched action delete")
        );
        // A conditional action is not allowed, also when the other actions are.
        let policies = conditions(false).to_string();
        assert_eq!(
            all(vec![
                ("create", allow(&["p0"])),
                ("update", Verdict::Conditional(conditions(false))),
                ("get", allow(&["p0"])),
            ]),
            no_opinion(&format!(
                "action update is not unconditionally allowed. conditions: '{policies}'"
            ))
        );
    }
}
