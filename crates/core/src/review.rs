//! The answer to a SubjectAccessReview, from any authorizer.

use crate::k8s_authorizer::{
    Attributes, AuthorizerError, Decision, KubernetesAuthorizer, SubjectAccessReview,
    SubjectAccessReviewConditionSet, SubjectAccessReviewStatus,
};

/// Asks the authorizer about the request of the review, and returns the review with its status set.
///
/// An error is a request the authorizer could not evaluate: the caller answers it as a failure, not as a review.
pub async fn authorize(
    review: SubjectAccessReview,
    authorizer: &impl KubernetesAuthorizer,
) -> Result<SubjectAccessReview, AuthorizerError> {
    let attrs = Attributes::from_subject_access_review(&review)?;
    let response = authorizer.is_authorized(attrs).await?;

    let status = Some(SubjectAccessReviewStatus {
        allowed: response.decision == Decision::Allow,
        denied: match response.decision {
            Decision::Deny => Some(true),
            Decision::Allow | Decision::Conditional(_) | Decision::NoOpinion => None,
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
        conditions_chain: match response.decision {
            Decision::Conditional(conditions) => Some(vec![SubjectAccessReviewConditionSet {
                allowed: false,
                denied: false,
                failure_mode: None,
                conditions: Some(conditions),
            }]),
            Decision::Allow | Decision::Deny | Decision::NoOpinion => None,
        },
    });
    // TODO: Handle generateName precision; we cannot do an exact match, but we can do a prefix match.
    // Or try it out, most likely the server already generated a name from the prefix at the time AdmissionReview is sent.
    Ok(SubjectAccessReview { status, ..review })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::k8s_authorizer::{
        Reason, Response, SubjectAccessReviewCondition, SubjectAccessReviewConditionEffect,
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
        assert!(status.conditions_chain.is_none());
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
        assert!(status.conditions_chain.is_none());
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
        assert!(status.conditions_chain.is_none());
    }

    #[tokio::test]
    async fn a_conditional_answer_is_one_condition_set_that_neither_allows_nor_denies() {
        let condition = SubjectAccessReviewCondition {
            id: "policy0".to_string(),
            effect: SubjectAccessReviewConditionEffect::Allow,
            r#type: "example.com/a-type".to_string(),
            condition: "a condition".to_string(),
            description: None,
        };
        let status = status_of(Ok(Response::conditional(vec![condition]))).await;
        assert!(!status.allowed);
        assert_eq!(status.denied, None);
        assert_eq!(status.reason.as_deref(), Some(""));
        let chain = status.conditions_chain.unwrap();
        assert_eq!(chain.len(), 1);
        assert!(!chain[0].allowed && !chain[0].denied);
        assert!(chain[0].failure_mode.is_none());
        let conditions = chain[0].conditions.as_ref().unwrap();
        assert_eq!(conditions.len(), 1);
        assert_eq!(conditions[0].id, "policy0");
        assert_eq!(
            conditions[0].effect,
            SubjectAccessReviewConditionEffect::Allow
        );
        assert_eq!(conditions[0].r#type, "example.com/a-type");
        assert_eq!(conditions[0].condition, "a condition");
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
