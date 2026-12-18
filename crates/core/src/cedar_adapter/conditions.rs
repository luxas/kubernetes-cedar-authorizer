//! Tests of the conditions a SubjectAccessReview carries: the residual policies in Cedar's JSON policy format
//! (`residual_policy_set_to_conditions_chain`).

#[cfg(test)]
mod tests {
    use crate::cedar_adapter::{residual_policy_set_to_conditions_chain, PolicySet};
    use crate::k8s_authorizer::SubjectAccessReviewConditionEffect;
    use cedar_policy_core::extensions::Extensions;
    use cedar_policy_core::validator::json_schema::Fragment;
    use std::sync::Arc;

    #[test]
    fn a_permit_allows_and_a_forbid_denies_without_an_opinion() {
        let (schema, _) = Fragment::from_cedarschema_str(
            include_str!("../../../../tests/testfiles/simple.cedarschema"),
            Extensions::all_available(),
        )
        .unwrap();
        let schema = Arc::new(crate::cedar_adapter::Schema::new(schema).unwrap());
        let policies = PolicySet::from_str(
            "permit(principal, action, resource);\nforbid(principal, action, resource);",
            schema,
        )
        .unwrap();
        let conditions = residual_policy_set_to_conditions_chain(&policies).unwrap();
        // The order of the chain is the order of the policy set, which is not the order of the text.
        let mut written: Vec<_> = conditions
            .iter()
            .map(|c| {
                (
                    c.id.as_str(),
                    c.effect.clone(),
                    c.r#type.as_str(),
                    serde_json::from_str::<serde_json::Value>(&c.condition).unwrap()["effect"]
                        .as_str()
                        .unwrap()
                        .to_string(),
                )
            })
            .collect();
        written.sort_by_key(|w| w.0);
        assert_eq!(
            written,
            vec![
                (
                    "kubernetes.cedarpolicy.com/policy0",
                    SubjectAccessReviewConditionEffect::Allow,
                    "kubernetes.cedarpolicy.com/residual-policy",
                    "permit".to_string()
                ),
                (
                    "kubernetes.cedarpolicy.com/policy1",
                    SubjectAccessReviewConditionEffect::DenyNoOpinion,
                    "kubernetes.cedarpolicy.com/residual-policy",
                    "forbid".to_string()
                ),
            ]
        );
    }

    /// A residual policy whose JSON is longer than the API server takes is written without text: the condition then
    /// evaluates as an error, which closes its effect, and it is not dropped from the map.
    #[test]
    fn a_residual_over_the_limit_is_a_condition_without_text() {
        let (schema, _) = Fragment::from_cedarschema_str(
            include_str!("../../../../tests/testfiles/simple.cedarschema"),
            Extensions::all_available(),
        )
        .unwrap();
        let schema = Arc::new(crate::cedar_adapter::Schema::new(schema).unwrap());
        let long = "x".repeat(super::super::MAXIMUM_CONDITION_BYTES);
        let policies = PolicySet::from_str(
            &format!(
                "permit(principal, action, resource) when {{ principal has uid && principal.uid == \"{long}\" }};\n\
                 forbid(principal, action, resource) when {{ principal has uid && principal.uid == \"short\" }};"
            ),
            schema,
        )
        .unwrap();
        let mut conditions = residual_policy_set_to_conditions_chain(&policies).unwrap();
        conditions.sort_by(|a, b| a.id.cmp(&b.id));
        assert_eq!(conditions.len(), 2);
        assert_eq!(conditions[0].condition, "");
        assert!(!conditions[1].condition.is_empty());
        assert!(conditions[1].condition.len() <= super::super::MAXIMUM_CONDITION_BYTES);
    }

    /// The limit is inclusive: a text of exactly 10,240 bytes is kept, one byte more is dropped.
    #[test]
    fn a_residual_of_exactly_the_limit_keeps_its_text() {
        let (schema, _) = Fragment::from_cedarschema_str(
            include_str!("../../../../tests/testfiles/simple.cedarschema"),
            Extensions::all_available(),
        )
        .unwrap();
        let schema = Arc::new(crate::cedar_adapter::Schema::new(schema).unwrap());
        let text = |n: usize| {
            let long = "x".repeat(n);
            let policies = PolicySet::from_str(
                &format!(
                    "permit(principal, action, resource) when {{ principal has uid && principal.uid == \"{long}\" }};"
                ),
                schema.clone(),
            )
            .unwrap();
            residual_policy_set_to_conditions_chain(&policies).unwrap()[0]
                .condition
                .clone()
        };
        let base = text(0).len();
        let limit = super::super::MAXIMUM_CONDITION_BYTES;
        assert_eq!(text(limit - base).len(), limit);
        assert_eq!(text(limit - base + 1), "");
    }
}
