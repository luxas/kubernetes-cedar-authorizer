//! The answer to a SubjectAccessReview, from any authorizer.

use crate::k8s_authorizer::{
    Attributes, AuthorizerError, ConditionsAwareDecision, ConditionsMap, Decision, FailureDecision,
    KubernetesAuthorizer, SubjectAccessReview, SubjectAccessReviewStatus,
};

/// Asks the authorizer about the request of the review, and returns the review with its status set.
///
/// An error is a request the authorizer could not evaluate: the caller answers it as a failure, not as a review.
///
/// A conditional decision is a `ConditionsMap` in `status.conditionalDecision` when the client handles conditions
/// (`spec.authorizationOptions`); a client that does not gets the decision it fails closed to (Go
/// `FailureDecision`): Deny if a condition could deny, else NoOpinion.
pub async fn authorize(
    review: SubjectAccessReview,
    authorizer: &impl KubernetesAuthorizer,
) -> Result<SubjectAccessReview, AuthorizerError> {
    let attrs = Attributes::from_subject_access_review(&review)?;
    let response = authorizer.is_authorized(attrs).await?;

    let conditional_decision = match response.decision {
        Decision::Conditional(ref conditions) => Some(ConditionsAwareDecision::conditions_map(
            conditions.iter().cloned().collect::<ConditionsMap>(),
        )),
        Decision::Allow | Decision::Deny | Decision::NoOpinion => None,
    };
    // What a client that does not handle conditions gets instead.
    let (conditional_decision, failed_closed) = match conditional_decision {
        Some(decision) if !review.handles_conditions() => (None, Some(decision.failure_decision())),
        decision => (decision, None),
    };

    let status = Some(SubjectAccessReviewStatus {
        allowed: response.decision == Decision::Allow,
        denied: match (&response.decision, failed_closed) {
            (Decision::Deny, _) | (_, Some(FailureDecision::Deny)) => Some(true),
            _ => None,
        },
        reason: Some(response.reason.to_string()),
        evaluation_error: Some(
            response
                .errors
                .iter()
                .map(|e| e.to_string())
                .collect::<Vec<_>>()
                .join("\n"),
        ),
        conditional_decision,
    });
    // TODO: Handle generateName precision; we cannot do an exact match, but we can do a prefix match.
    // Or try it out, most likely the server already generated a name from the prefix at the time AdmissionReview is sent.
    Ok(SubjectAccessReview { status, ..review })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::k8s_authorizer::{
        AuthorizationOptions, Condition, Reason, Response, SubjectAccessReviewCondition,
        SubjectAccessReviewConditionEffect,
    };

    /// Gives the answer it was made with, once.
    struct Fake(std::sync::Mutex<Option<Result<Response, AuthorizerError>>>);

    impl Fake {
        fn new(answer: Result<Response, AuthorizerError>) -> Self {
            Self(std::sync::Mutex::new(Some(answer)))
        }
    }

    impl KubernetesAuthorizer for Fake {
        async fn is_authorized(&self, _attrs: Attributes) -> Result<Response, AuthorizerError> {
            self.0.lock().unwrap().take().expect("asked once")
        }
    }

    fn review(spec: serde_json::Value) -> SubjectAccessReview {
        serde_json::from_value(serde_json::json!({
            "apiVersion": "authorization.k8s.io/v1",
            "kind": "SubjectAccessReview",
            "spec": spec,
        }))
        .unwrap()
    }

    fn get_pods() -> SubjectAccessReview {
        review(serde_json::json!({
            "user": "lucas",
            "resourceAttributes": {"verb": "get", "version": "v1", "resource": "pods", "namespace": "default"},
        }))
    }

    async fn status_of(answer: Result<Response, AuthorizerError>) -> SubjectAccessReviewStatus {
        authorize(get_pods(), &Fake::new(answer))
            .await
            .unwrap()
            .status
            .unwrap()
    }

    #[tokio::test]
    async fn an_allow_is_allowed_and_keeps_the_request() {
        let answered = authorize(
            get_pods(),
            &Fake::new(Ok(
                Response::allow().with_reason("allowed by policy0".to_string().into())
            )),
        )
        .await
        .unwrap();
        assert_eq!(
            serde_json::to_value(&answered.spec).unwrap(),
            serde_json::to_value(&get_pods().spec).unwrap()
        );
        let status = answered.status.unwrap();
        assert!(status.allowed);
        assert_eq!(status.denied, None);
        assert_eq!(status.reason.as_deref(), Some("allowed by policy0"));
        assert_eq!(status.evaluation_error.as_deref(), Some(""));
        assert!(status.conditional_decision.is_none());
    }

    #[tokio::test]
    async fn a_forbid_is_no_opinion_with_the_reason() {
        let status = status_of(Ok(
            Response::no_opinion().with_reason(Reason::from(
                r#"action get: no allow policy matched, or a forbid policy matched (forbid policies ["policy3"])"#
                    .to_string()
            ))
        ))
        .await;
        assert!(!status.allowed);
        assert_eq!(status.denied, None);
        assert_eq!(
            status.reason.as_deref(),
            Some(
                r#"action get: no allow policy matched, or a forbid policy matched (forbid policies ["policy3"])"#
            )
        );
        assert!(status.conditional_decision.is_none());
    }

    fn conditions() -> Vec<SubjectAccessReviewCondition> {
        let condition = |id: &str, effect| SubjectAccessReviewCondition {
            id: id.to_string(),
            effect,
            r#type: "example.com/a-type".to_string(),
            condition: format!("the condition of {id}"),
            description: None,
        };
        vec![
            condition(
                "example.com/policy0",
                SubjectAccessReviewConditionEffect::Allow,
            ),
            condition(
                "example.com/policy1",
                SubjectAccessReviewConditionEffect::DenyNoOpinion,
            ),
            condition(
                "example.com/policy2",
                SubjectAccessReviewConditionEffect::Allow,
            ),
        ]
    }

    #[tokio::test]
    async fn a_deny_is_denied() {
        let status = status_of(Ok(Response {
            decision: Decision::Deny,
            reason: Default::default(),
            errors: Default::default(),
        }))
        .await;
        assert!(!status.allowed);
        assert_eq!(status.denied, Some(true));
        assert!(status.conditional_decision.is_none());
    }

    #[tokio::test]
    async fn a_conditional_answer_is_a_conditions_map_for_a_client_that_handles_conditions() {
        let mut get_pods = get_pods();
        get_pods.authorization_options = Some(AuthorizationOptions::conditional());
        let status = authorize(
            get_pods,
            &Fake::new(Ok(Response::conditional(conditions()))),
        )
        .await
        .unwrap()
        .status
        .unwrap();
        assert!(!status.allowed);
        assert_eq!(status.denied, None);
        assert_eq!(status.reason.as_deref(), Some(""));
        let decision = status.conditional_decision.unwrap();
        assert_eq!(decision.r#type, "ConditionsMap");
        let map = decision.conditions_map.unwrap();
        let ids = |list: &[Condition]| list.iter().map(|c| c.id.clone()).collect::<Vec<_>>();
        assert_eq!(
            ids(&map.allow_conditions),
            ["example.com/policy0", "example.com/policy2"]
        );
        assert_eq!(ids(&map.no_opinion_conditions), ["example.com/policy1"]);
        assert!(map.deny_conditions.is_empty());
        assert_eq!(map.allow_conditions[0].r#type, "example.com/a-type");
        assert_eq!(
            map.allow_conditions[0].condition,
            "the condition of example.com/policy0"
        );
    }

    #[tokio::test]
    async fn a_client_that_does_not_handle_conditions_gets_the_failure_decision() {
        // No authorizationOptions: unconditional decisions only. No condition can deny: NoOpinion.
        let status = status_of(Ok(Response::conditional(conditions()))).await;
        assert!(!status.allowed);
        assert_eq!(status.denied, None);
        assert!(status.conditional_decision.is_none());
        // A condition that could deny: Deny.
        let mut deny = conditions();
        deny[1].effect = SubjectAccessReviewConditionEffect::DenyRequest;
        let status = status_of(Ok(Response::conditional(deny))).await;
        assert!(!status.allowed);
        assert_eq!(status.denied, Some(true));
        assert!(status.conditional_decision.is_none());
    }

    #[tokio::test]
    async fn an_error_of_the_authorizer_is_an_error_and_not_a_review() {
        let error = authorize(
            get_pods(),
            &Fake::new(Err(AuthorizerError::Evaluation(
                "the schema has no type for frobnicate".to_string(),
            ))),
        )
        .await
        .unwrap_err();
        assert_eq!(error.to_string(), "the schema has no type for frobnicate");
    }

    #[tokio::test]
    async fn a_review_without_a_request_is_an_error_and_the_authorizer_is_not_asked() {
        // Neither resourceAttributes nor nonResourceAttributes.
        let fake = Fake::new(Ok(Response::allow()));
        let result = authorize(review(serde_json::json!({"user": "lucas"})), &fake).await;
        assert!(matches!(
            result,
            Err(AuthorizerError::AuthorizerParseError(_))
        ));
        assert!(fake.0.lock().unwrap().is_some(), "the authorizer was asked");
    }
}
