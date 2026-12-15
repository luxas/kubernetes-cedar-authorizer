//! The interface of the Kubernetes authorizer: the Cedar authorizer for writes over the Kubernetes entity
//! builder.

use crate::authorizer::CedarConfiguration;
use crate::cedar_adapter::{Policies, Schema};
use crate::conditions_aware_decision::ConditionsAwareDecision;
use crate::decision::Decision;
use crate::kubernetes::{Attributes, ConditionsData, KubernetesEntityBuilder, ResourceType};

pub struct KubernetesAuthorizer {
    configuration: CedarConfiguration<KubernetesEntityBuilder>,
}

impl KubernetesAuthorizer {
    /// `schema_text` is a Cedar schema in the Cedar syntax, `policies` are `(id, text)` pairs,
    /// `resource_types` say which entity type describes which resource, and `condition_limit` is the
    /// greatest number of conditions of one `ConditionsMap` (128 in Kubernetes). An error if the schema,
    /// a policy or the shape of a resource type cannot be read.
    pub fn new(
        schema_text: &str,
        policies: &[(&str, &str)],
        resource_types: Vec<ResourceType>,
        condition_limit: usize,
    ) -> Result<Self, String> {
        Ok(Self {
            configuration: CedarConfiguration {
                schema: Schema::parse(schema_text).map_err(|e| e.0)?,
                policies: Policies::parse(policies).map_err(|e| e.0)?,
                builder: KubernetesEntityBuilder::new(schema_text, resource_types)
                    .map_err(|e| e.0)?,
                condition_limit,
            },
        })
    }

    /// What a caller that does not ask for conditions gets.
    pub fn authorize(&self, attributes: &Attributes) -> Decision {
        self.configuration.authorize(attributes)
    }

    /// The decision of an authorizer that can issue conditions.
    pub fn conditions_aware_authorize(&self, attributes: &Attributes) -> ConditionsAwareDecision {
        self.configuration.conditions_aware_authorize(attributes)
    }

    /// Evaluates the conditions of a decision on the data of the request. Fails closed.
    pub fn evaluate_conditions(
        &self,
        decision: &ConditionsAwareDecision,
        conditions_data: &ConditionsData,
    ) -> Decision {
        self.configuration
            .evaluate_conditions(decision, conditions_data)
    }
}
