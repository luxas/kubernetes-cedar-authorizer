//! The adapter to Cedar: the schema and the policies as written, with the start-up refusals; partial evaluation of
//! the builder's data (`input.rs`); the residual policies; and the condition writer. An attribute that is not
//! known at authorization is the pin's partial marker (`present`); a residual reads it through the request's path, and
//! a `cedar` condition is that residual in Cedar's JSON policy format.
#[cfg(test)]
mod conditions;
mod err;
mod fork;
mod input;
mod object;
mod partial_json;
mod policyset;
mod residual;
mod resource_types;
mod schema;

pub use fork::construct_exprs_extended_has;

pub use err::*;
pub use input::{
    reads_the_namespace, reads_the_namespace_metadata, ConcreteInput, DetailedDecision, Residuals,
};
pub use policyset::PolicySet;
pub use resource_types::{ObjectVersions, RequestKind, ResourceType};
pub use schema::ActionCapability;
pub use schema::{Schema, SchemaFormat};

use crate::k8s_authorizer::{
    AuthorizerError, SubjectAccessReviewCondition, SubjectAccessReviewConditionEffect,
};
use cedar_policy_core::ast;

/// The type of a Cedar condition: the residual policy, over the paths of the request, in Cedar's JSON policy format.
pub const CEDAR_CONDITION_TYPE: &str = "kubernetes.cedarpolicy.com/residual-policy";

/// Whether `text` is a policy in Cedar's JSON policy format, as a `cedar` condition is written.
pub fn is_residual_policy(text: &str) -> bool {
    serde_json::from_str(text)
        .ok()
        .is_some_and(|json| cedar_policy::Policy::from_json(None, json).is_ok())
}

/// The greatest length of the text of one condition, in bytes (the API server's limit). A residual policy whose
/// JSON is longer is written without text: a condition without text evaluates as an error, which closes its effect
/// (a forbid without text keeps a permit from allowing), and it is not dropped from the map.
pub const MAXIMUM_CONDITION_BYTES: usize = 10240;

/// The domain of the condition ids: the API server takes an id that is a domain-prefixed label key only.
pub const CONDITION_ID_PREFIX: &str = "kubernetes.cedarpolicy.com/";

/// The id of the condition of a policy. [`PolicySet::new`] refuses a policy whose id cannot be one.
pub fn condition_id(policy_id: &ast::PolicyID) -> String {
    format!("{CONDITION_ID_PREFIX}{}", AsRef::<str>::as_ref(policy_id))
}

/// Go `IsQualifiedName`, the name part of a label key: at most 63 characters, alphanumeric at both ends, and
/// alphanumeric, `-`, `_` or `.` in between.
pub(crate) fn is_label_key_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    !bytes.is_empty()
        && bytes.len() <= 63
        && bytes[0].is_ascii_alphanumeric()
        && bytes[bytes.len() - 1].is_ascii_alphanumeric()
        && bytes
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

/// The text of a condition: the residual policy's JSON, or no text when that is longer than the limit.
fn condition_text(json: String) -> String {
    match json.len() <= MAXIMUM_CONDITION_BYTES {
        true => json,
        false => String::new(),
    }
}

/// The residual policies as conditions, each in Cedar's JSON policy format. A residual that cannot be written as
/// JSON is an error.
pub fn residual_policy_set_to_conditions_chain(
    policy_set: &PolicySet,
) -> Result<Vec<SubjectAccessReviewCondition>, AuthorizerError> {
    policy_set
        .as_ref()
        .policies()
        .map(|policy| {
            let policy_string = condition_text(
                serde_json::to_string(&cedar_policy_core::est::Policy::from(policy.clone()))
                    .map_err(|e| AuthorizerError::Evaluation(e.to_string()))?,
            );

            // Map Cedar effect to Kubernetes condition effect
            let effect = match policy.effect() {
                ast::Effect::Permit => SubjectAccessReviewConditionEffect::Allow,
                // A forbid that is residual is NoOpinion when it matches, not Deny (like a forbid that matches outright):
                // the authorizers after this one decide.
                ast::Effect::Forbid => SubjectAccessReviewConditionEffect::DenyNoOpinion,
            };

            Ok(SubjectAccessReviewCondition {
                id: condition_id(policy.id()),
                effect,
                r#type: CEDAR_CONDITION_TYPE.to_string(),
                condition: policy_string,
                description: None,
            })
        })
        .collect()
}

#[cfg(test)]
mod test {
    use super::*;
    use std::sync::Arc;

    /// A residual permit is sent with the effect Allow, a residual forbid with DenyNoOpinion.
    #[test]
    fn residual_effects() {
        use cedar_policy_core::extensions::Extensions;
        use cedar_policy_core::validator::json_schema::Fragment;

        let (fragment, _) = Fragment::from_cedarschema_str(
            include_str!("../../../../tests/testfiles/e2e.cedarschema"),
            Extensions::all_available(),
        )
        .unwrap();
        let schema = Arc::new(Schema::new(fragment).unwrap());
        let policies = PolicySet::from_str(
            "permit (principal, action, resource);\nforbid (principal, action, resource);",
            schema,
        )
        .unwrap();
        // the policy set does not keep the order of the policies
        let mut effects: Vec<_> = residual_policy_set_to_conditions_chain(&policies)
            .unwrap()
            .into_iter()
            .map(|c| (c.id, c.effect))
            .collect();
        effects.sort_by(|a, b| a.0.cmp(&b.0));
        assert_eq!(
            effects,
            [
                (
                    "kubernetes.cedarpolicy.com/policy0".to_string(),
                    SubjectAccessReviewConditionEffect::Allow
                ),
                (
                    "kubernetes.cedarpolicy.com/policy1".to_string(),
                    SubjectAccessReviewConditionEffect::DenyNoOpinion
                ),
            ]
        );
    }
}
