//! The interface of the Kubernetes authorizer: the Cedar authorizer over the Kubernetes entity builder. Writes
//! can get conditions; a read (`get`, `list`, `watch`) gets an unconditional decision, with what partial
//! evaluation leaves open answered by a solver outside this crate.

use crate::authorizer::{CedarConfiguration, OpenRead, QueryAnswer, ReadPlan};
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

    /// Whether the request is a read: it gets no conditions.
    pub fn is_read(&self, attributes: &Attributes) -> bool {
        self.configuration.builder_is_read(attributes)
    }

    /// The plan for a read: what partial evaluation decided, or the open read to hand to the solver.
    pub fn plan_read(&self, attributes: &Attributes) -> ReadPlan {
        self.configuration.plan_read(attributes)
    }

    /// The decision of an open read from the solver's answers to its two queries.
    pub fn finish_read(open: &OpenRead, forbid: QueryAnswer, permit: QueryAnswer) -> Decision {
        CedarConfiguration::<KubernetesEntityBuilder>::finish_read(open, forbid, permit)
    }

    /// The schema the policies are validated against, for the solver of the reads.
    pub fn schema(&self) -> &Schema {
        &self.configuration.schema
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
