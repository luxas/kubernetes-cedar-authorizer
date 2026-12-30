/*
    Rewrites of the AST to support partially-unknown attributes of simple values, when Cedar TPE only supports that through entity references.

    The attributes that can be partially unknown of resources are:
    Of k8s::Resource:
    - (simple) resource.apiGroup                (during SubjectAccessReviews for *)
    - (simple) resource.resourceCombined        (during SubjectAccessReviews for *)
    - (simple) resource.name                    (during SubjectAccessReviews for *, or list/watch/deletecollection without fieldSelector .metadata.name)
    - (entityref) resource.namespace            (during SubjectAccessReviews for *, or cluster-wide list/watch/deletecollection for a namespaced resource)

    Of typed resources, e.g. core::secrets:
    - (simple) resource.name                    (during list/watch/deletecollection (without fieldSelector .metadata.name), and creates)
    - (entityref) resource.namespace            (during cluster-wide list/watch/deletecollection (without fieldSelector .metadata.namespace) for a namespaced resource)
      Note: Kubernetes disallows POST /api/v1/pods, i.e. a cluster-wide create request for a namespaced resource, so we always have the
      namespace available for creates if applicable.
    - (entityref) resource.request              (during create/update/patch requests)
    - (entityref) resource.stored               (during update/patch/delete/deletecollection requests)

    We will thus:
    - For each entity that is a resource accessible from some action in the Cedar k8s namespace, which also has the
      attribute resource.apiGroup, resource.resourceCombined, and resource.name, we will create a new entityref




    For the general case, if we have a policy which:
    - is relevant both in a request environment which this code cares about (i.e. has a resource type which is rewritten)
        and in a request environment which is not rewritten, and
    - actually references the rewritten value, e.g. resource.apiGroup
    - then we need to guard the change with an "if" statement as follows:
        resource.apiGroup => if (resource is k8s::Resource || resource is core::secrets) { resource.apiGroup.value } else { resource.apiGroup }
        (or the other way, depending on which set of resource types is bigger)
    - This means that the policy will typecheck afterwards in our rewritten policies, as well as all other ones.

    If a policy does not match any request environments that are NOT rewritten, then we can remove the if statement and just substitute
      resource.apiGroup => resource.apiGroup.value

    In our case, we will rewrite the same fields for all resource types, and we can enforce the invariant that policies cannot apply to
      any non-rewritten resource types for now.
*/

pub mod cel;
mod conditions;
mod err;
mod fork;
mod input;
mod policyset;
mod residual;
mod resource_types;
mod schema;

pub use conditions::ConditionFormat;
pub use fork::construct_exprs_extended_has;

pub use err::*;
pub use input::{DetailedDecision, Residuals};
pub use policyset::PolicySet;
pub use resource_types::{ObjectVersions, RequestKind, ResourceType};
pub use schema::ActionCapability;
pub use schema::{Schema, SchemaFormat};

use crate::k8s_authorizer::{SubjectAccessReviewCondition, SubjectAccessReviewConditionEffect};
use cedar_policy_core::ast;
use serde::{Deserialize, Serialize};

/// Condition type for Cedar policies
pub const CEDAR_CONDITION_TYPE: &str = "cedarpolicy.com/authorization-cedar";

/// Go `ConditionTypeAuthorizationCEL`: the type of a CEL condition, which the API server evaluates itself.
pub const CEL_CONDITION_TYPE: &str = "authorizer.kubernetes.io/cel";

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

/// Convert a policy set to a conditions chain without converting to CEL expressions.
/// Returns serialized Cedar policies as conditions.
pub fn residual_policy_set_to_conditions_chain(
    policy_set: &PolicySet,
) -> Option<Vec<SubjectAccessReviewCondition>> {
    if policy_set.is_empty() {
        return None;
    }
    // Convert each policy to a SubjectAccessReviewCondition
    let conditions: Vec<SubjectAccessReviewCondition> = policy_set
        .as_ref()
        .policies()
        .map(|policy| {
            // Serialize the entire policy as a Cedar policy string
            let policy_string = policy.to_string();

            // Map Cedar effect to Kubernetes condition effect
            let effect = match policy.effect() {
                ast::Effect::Permit => SubjectAccessReviewConditionEffect::Allow,
                // A forbid that is residual is NoOpinion when it matches, not Deny (like a forbid that matches outright):
                // the authorizers after this one decide.
                ast::Effect::Forbid => SubjectAccessReviewConditionEffect::DenyNoOpinion,
            };

            SubjectAccessReviewCondition {
                id: condition_id(policy.id()),
                effect,
                r#type: CEDAR_CONDITION_TYPE.to_string(),
                condition: policy_string,
                description: None,
            }
        })
        .collect();
    Some(conditions)
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(transparent)]
pub struct AuthorizationConditions(pub Vec<AuthorizationCELCondition>);

impl AuthorizationConditions {
    pub fn from_policy_set<M: cel::EntityToCelVariableMapper>(
        policy_set: &PolicySet,
        entity_uid_mapper: &mut M,
    ) -> Result<Self, cel::CedarToCelError> {
        let cel_conditions = policy_set
            .as_ref()
            .policies()
            .map(|p| AuthorizationCELCondition::new_from_policy(p, entity_uid_mapper))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Self(cel_conditions))
    }

    pub fn to_conditions_chain(&self) -> Vec<SubjectAccessReviewCondition> {
        self.0
            .iter()
            .map(|c| SubjectAccessReviewCondition {
                id: condition_id(&c.id),
                effect: match c.effect {
                    AuthorizationCELConditionEffect::Allow => {
                        SubjectAccessReviewConditionEffect::Allow
                    }
                    AuthorizationCELConditionEffect::Deny => {
                        SubjectAccessReviewConditionEffect::DenyNoOpinion
                    }
                },
                r#type: CEL_CONDITION_TYPE.to_string(),
                condition: c.condition.to_string(),
                description: None,
            })
            .collect()
    }

    pub fn map_cel_exprs<F: Fn(&cel::CELExpression) -> cel::CELExpression>(&self, f: F) -> Self {
        Self(self.0.iter().map(|c| c.map_cel_expr(&f)).collect())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuthorizationCELCondition {
    pub id: ast::PolicyID,
    pub condition: cel::CELExpression,
    pub effect: AuthorizationCELConditionEffect,
}

impl AuthorizationCELCondition {
    pub fn new(id: ast::PolicyID, condition: cel::CELExpression, effect: ast::Effect) -> Self {
        Self {
            id,
            condition,
            effect: match effect {
                ast::Effect::Permit => AuthorizationCELConditionEffect::Allow,
                ast::Effect::Forbid => AuthorizationCELConditionEffect::Deny,
            },
        }
    }
    pub fn new_from_policy<M: cel::EntityToCelVariableMapper>(
        policy: &ast::Policy,
        entity_uid_mapper: &mut M,
    ) -> Result<Self, cel::CedarToCelError> {
        Ok(Self::new(
            policy.id().clone(),
            cel::cedar_to_cel(&policy.condition(), entity_uid_mapper)?,
            policy.effect(),
        ))
    }
    pub fn map_cel_expr<F: Fn(&cel::CELExpression) -> cel::CELExpression>(&self, f: F) -> Self {
        Self {
            id: self.id.clone(),
            condition: f(&self.condition),
            effect: self.effect.clone(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum AuthorizationCELConditionEffect {
    Allow,
    Deny,
}

#[cfg(test)]
mod test {
    use super::*;
    use std::sync::Arc;

    /// A residual permit is sent with the effect Allow, a residual forbid with DenyNoOpinion, in both forms.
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

        let cel = |id: &str, effect| {
            AuthorizationCELCondition::new(
                ast::PolicyID::from_string(id),
                serde_json::from_value(serde_json::json!("true")).unwrap(),
                effect,
            )
        };
        let chain = AuthorizationConditions(vec![
            cel("p", ast::Effect::Permit),
            cel("f", ast::Effect::Forbid),
        ])
        .to_conditions_chain();
        let effects: Vec<_> = chain.into_iter().map(|c| (c.id, c.effect)).collect();
        assert_eq!(
            effects,
            [
                (
                    "kubernetes.cedarpolicy.com/p".to_string(),
                    SubjectAccessReviewConditionEffect::Allow
                ),
                (
                    "kubernetes.cedarpolicy.com/f".to_string(),
                    SubjectAccessReviewConditionEffect::DenyNoOpinion
                ),
            ]
        );
    }
}
