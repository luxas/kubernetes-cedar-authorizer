#![allow(dead_code)]
//! Shared setup of the read tests: the schema of the kind end-to-end cases, a set of policies about ConfigMaps, and
//! the whole read path (plan, solver, finish) as the webhook runs it.

use kca_core::authorizer::{CedarConfiguration, OpenRead, QueryAnswer, ReadPlan};
use kca_core::cedar_adapter::{Policies, Schema};
use kca_core::decision::Decision;
use kca_core::kubernetes::{
    Attributes, KubernetesEntityBuilder, ResourceType, SelectorRequirement, UserInfo,
};
use kca_symcc::{SolverSource, SymccOracle};
use serde_json::Value;

pub fn schema_text() -> String {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/schema.cedarschema");
    std::fs::read_to_string(path).expect("the schema of the end-to-end cases")
}

pub fn resource_types() -> Vec<ResourceType> {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/data/resource-types.json"
    );
    let entries: Value =
        serde_json::from_str(&std::fs::read_to_string(path).expect("resource types"))
            .expect("JSON");
    entries
        .as_array()
        .expect("a list")
        .iter()
        .map(|entry| ResourceType {
            api_group: entry["apiGroup"].as_str().unwrap_or("").to_string(),
            resource: entry["resource"].as_str().unwrap_or("").to_string(),
            subresource: entry["subresource"].as_str().unwrap_or("").to_string(),
            entity_type: entry["entityType"]
                .as_str()
                .expect("entityType")
                .to_string(),
        })
        .collect()
}

pub fn configuration(policies: &[(&str, &str)]) -> CedarConfiguration<KubernetesEntityBuilder> {
    let text = schema_text();
    let schema = Schema::parse(&text).expect("schema");
    let parsed = Policies::parse(policies).expect("policies");
    parsed
        .validate(&schema)
        .expect("the policies validate against the schema");
    CedarConfiguration {
        schema,
        policies: parsed,
        builder: KubernetesEntityBuilder::new(&text, resource_types()).expect("builder"),
        condition_limit: 128,
    }
}

pub fn alice() -> UserInfo {
    UserInfo {
        username: "alice".into(),
        uid: "u-alice".into(),
        groups: vec!["devs".into()],
        extra: Default::default(),
    }
}

pub fn requirement(key: &str, operator: &str, values: &[&str]) -> SelectorRequirement {
    SelectorRequirement {
        key: key.into(),
        operator: operator.into(),
        values: values.iter().map(|v| v.to_string()).collect(),
    }
}

/// A `list configmaps` in `namespace` with the given label requirements.
pub fn list(namespace: &str, labels: Vec<SelectorRequirement>) -> Attributes {
    Attributes {
        user: alice(),
        verb: "list".into(),
        resource: "configmaps".into(),
        namespace: namespace.into(),
        api_version: "v1".into(),
        label_selector: labels,
        ..Default::default()
    }
}

/// The whole read path: partial evaluation, the solver if the read is open, the decision.
pub async fn decide<Source: SolverSource>(
    configuration: &CedarConfiguration<KubernetesEntityBuilder>,
    oracle: &SymccOracle<Source>,
    attributes: &Attributes,
) -> Decision {
    match configuration.plan_read(attributes) {
        ReadPlan::Decided(decision) => decision,
        ReadPlan::Open(open) => {
            // a regression that makes a step wait for ever is a failed test, not a hung suite
            let (forbid, permit): (QueryAnswer, QueryAnswer) = tokio::time::timeout(
                std::time::Duration::from_secs(60),
                oracle.answer(&configuration.schema, &open),
            )
            .await
            .expect("the oracle answers within a minute");
            CedarConfiguration::<KubernetesEntityBuilder>::finish_read(&open, forbid, permit)
        }
    }
}

pub fn open_read(
    configuration: &CedarConfiguration<KubernetesEntityBuilder>,
    attributes: &Attributes,
) -> OpenRead {
    match configuration.plan_read(attributes) {
        ReadPlan::Open(open) => open,
        ReadPlan::Decided(decision) => {
            panic!("expected an open read, partial evaluation decided {decision:?}")
        }
    }
}

pub const TIER_A: &str = r#"permit (principal, action == k8s::Action::"list", resource is core::configmaps) when {
  resource has stored && resource.stored has v1 && resource.stored.v1 has metadata &&
  resource.stored.v1.metadata has labels && resource.stored.v1.metadata.labels has tier &&
  resource.stored.v1.metadata.labels.tier == "a"
};"#;

pub const FORBID_RESTRICTED: &str = r#"forbid (principal, action == k8s::Action::"list", resource is core::configmaps) when {
  resource has stored && resource.stored has v1 && resource.stored.v1 has metadata &&
  resource.stored.v1.metadata has labels && resource.stored.v1.metadata.labels has restricted &&
  resource.stored.v1.metadata.labels.restricted == "yes"
};"#;
