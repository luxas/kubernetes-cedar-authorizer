//! Writes the residual policies of a conditional answer as the conditions a SubjectAccessReview carries.

use std::collections::HashMap;

use cedar_policy_core::ast::EntityUID;

use super::cel::DefaultEntityToCelVariableMapper;
use super::kube_invariants::{self, AuthorizationConditions};
use crate::k8s_authorizer::{AuthorizerError, SubjectAccessReviewCondition};

/// The language the conditions are written in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ConditionFormat {
    /// Each residual policy as Cedar policy text.
    #[default]
    Cedar,
    /// Each residual policy as a CEL expression over the variables of a ValidatingAdmissionPolicy.
    Cel,
}

impl ConditionFormat {
    /// `policies` are the residual policies; `jsonpaths_to_uid` says which unknown entity stands for which path
    /// of the request (for example `resource.request.metadata`).
    pub(super) fn write(
        self,
        policies: &kube_invariants::PolicySet,
        jsonpaths_to_uid: &HashMap<String, EntityUID>,
    ) -> Result<Vec<SubjectAccessReviewCondition>, AuthorizerError> {
        match self {
            ConditionFormat::Cedar => Ok(kube_invariants::residual_policy_set_to_conditions_chain(
                policies,
            )
            .unwrap_or_default()),
            ConditionFormat::Cel => {
                let uid_to_celvar = jsonpaths_to_uid.iter().map(|(jsonpath, uid)| {
                    (
                        uid.clone(),
                        match jsonpath.as_str() {
                            "resource.namespace.metadata" => "namespaceObject.metadata".to_string(),
                            "resource.namespace" => "namespaceObject".to_string(),
                            "resource.request.metadata" => "object.metadata".to_string(),
                            "resource.stored.metadata" => "oldObject.metadata".to_string(),
                            _ => match (
                                jsonpath.strip_prefix("resource.request.v"),
                                jsonpath.strip_prefix("resource.stored.v"),
                            ) {
                                (Some(_), None) => "object".to_string(),
                                (None, Some(_)) => "oldObject".to_string(),
                                _ => jsonpath.clone(),
                            },
                        },
                    )
                });
                let fixup_mappings = HashMap::from([
                    (
                        "resource.name.value".to_string(),
                        "request.name".to_string(),
                    ),
                    // TODO: Figure out if how to deal with implicit conversions from e.g. v1beta1 deployments to v1 deployments
                    // That is the difference between CEL's request.reuestResource and request.resource
                    (
                        "resource.apiGroup.value".to_string(),
                        "request.requestResource.group".to_string(),
                    ),
                    // TODO: Split resourceCombined into resource and subresource
                    (
                        "namespaceObject.name".to_string(),
                        "namespaceObject.metadata.name".to_string(),
                    ),
                ]);
                let mut entity_uid_mapper = DefaultEntityToCelVariableMapper::new(uid_to_celvar);
                let cel_conditions =
                    AuthorizationConditions::from_policy_set(policies, &mut entity_uid_mapper)?;
                let cel_conditions =
                    cel_conditions.map_cel_exprs(|c| c.rename_variables(&fixup_mappings));
                Ok(cel_conditions.to_conditions_chain())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
        let schema = Arc::new(kube_invariants::Schema::new(schema).unwrap());
        let policies = kube_invariants::PolicySet::from_str(
            "permit(principal, action, resource);\nforbid(principal, action, resource);",
            schema,
        )
        .unwrap();
        let conditions = ConditionFormat::Cedar
            .write(&policies, &HashMap::new())
            .unwrap();
        // The order of the chain is the order of the policy set, which is not the order of the text.
        let mut written: Vec<_> = conditions
            .iter()
            .map(|c| {
                (
                    c.id.as_str(),
                    c.effect.clone(),
                    c.r#type.as_str(),
                    c.condition.split('(').next().unwrap(),
                )
            })
            .collect();
        written.sort_by_key(|w| w.0);
        assert_eq!(
            written,
            vec![
                (
                    "policy0",
                    SubjectAccessReviewConditionEffect::Allow,
                    "cedarpolicy.com/authorization-cedar",
                    "permit"
                ),
                (
                    "policy1",
                    SubjectAccessReviewConditionEffect::DenyNoOpinion,
                    "cedarpolicy.com/authorization-cedar",
                    "forbid"
                ),
            ]
        );
    }
}
