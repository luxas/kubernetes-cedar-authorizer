//! Loading of the schema, the resource mapping and the policies of the webhook. Everything is checked at
//! start: a policy that does not validate against the schema, an unreadable file or a bad annotation ends
//! the process with an error naming what is wrong, so `/readyz` never answers for a half-loaded
//! authorizer.
//!
//! The resource mapping comes from annotations of the schema:
//! - a namespace carries `@apiGroup("<group>")` (`""` for the core group);
//! - an entity type that describes a resource carries `@resource("<plural>")` and, for a subresource,
//!   `@subresource("<name>")`.
//!
//! An entity type with `@resource` in a namespace without `@apiGroup`, a `@resource` or `@subresource`
//! that is empty or cannot be a resource name (lower-case letters, digits, `-` and `.`), an `@apiGroup`
//! that cannot be an API group, a `@subresource` without `@resource`, and two entity types for the same
//! `(group, resource, subresource)`, are start-up errors.

use kca_core::cedar_adapter::{split_policies, Policies, Schema};
use kca_core::kubernetes::{KubernetesAuthorizer, ResourceType};
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::Path;

/// The greatest number of conditions of one `ConditionsMap` (`+k8s:maxItems=128`, `conditionsmap.go`).
pub const CONDITION_LIMIT: usize = 128;

/// The resource types the annotations of a schema (Cedar schema syntax) describe.
pub fn resource_types_of_schema(schema_text: &str) -> Result<Vec<ResourceType>, String> {
    let json = Schema::to_json(schema_text).map_err(|error| format!("schema: {error}"))?;
    let namespaces = json.as_object().ok_or("schema: not a JSON object")?;
    let mut resource_types = Vec::new();
    let mut seen = BTreeSet::new();
    for (namespace, definition) in namespaces {
        let api_group = annotation(definition, "apiGroup");
        if let Some(group) = &api_group {
            check_name(group, "@apiGroup", namespace, true)?;
        }
        let Some(entity_types) = definition["entityTypes"].as_object() else {
            continue;
        };
        for (name, entity_type) in entity_types {
            let entity_type_name = if namespace.is_empty() {
                name.clone()
            } else {
                format!("{namespace}::{name}")
            };
            let Some(resource) = annotation(entity_type, "resource") else {
                if annotation(entity_type, "subresource").is_some() {
                    return Err(format!(
                        "schema: {entity_type_name} has @subresource, but no @resource"
                    ));
                }
                continue;
            };
            check_name(&resource, "@resource", &entity_type_name, false)?;
            let Some(api_group) = api_group.clone() else {
                return Err(format!(
                    "schema: {entity_type_name} has @resource, but its namespace has no @apiGroup"
                ));
            };
            let subresource = annotation(entity_type, "subresource").unwrap_or_default();
            if annotation(entity_type, "subresource").is_some() {
                check_name(&subresource, "@subresource", &entity_type_name, false)?;
            }
            if !seen.insert((api_group.clone(), resource.clone(), subresource.clone())) {
                return Err(format!(
                    "schema: two entity types for group {api_group:?}, resource {resource:?}, subresource {subresource:?}"
                ));
            }
            resource_types.push(ResourceType {
                api_group,
                resource,
                subresource,
                entity_type: entity_type_name,
            });
        }
    }
    if resource_types.is_empty() {
        return Err("schema: no entity type has a @resource annotation".into());
    }
    Ok(resource_types)
}

/// An error unless `value` can be the name of a resource, a subresource or (if `may_be_empty`) an API
/// group: lower-case letters, digits, `-` and `.`, and not empty.
fn check_name(value: &str, key: &str, owner: &str, may_be_empty: bool) -> Result<(), String> {
    let valid = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '.';
    if (value.is_empty() && !may_be_empty) || !value.chars().all(valid) {
        return Err(format!(
            "schema: {owner}: {key}({value:?}) is not a valid name"
        ));
    }
    Ok(())
}

fn annotation(definition: &Value, key: &str) -> Option<String> {
    definition["annotations"][key].as_str().map(str::to_string)
}

/// The policies of a policy file: `(id, text)` pairs in file order. The id is the policy's `@id`
/// annotation if it has one, else `policy<n>` with `n` counting from 0 (Cedar's own numbering).
pub fn policies_of_text(text: &str) -> Result<Vec<(String, String)>, String> {
    let texts = split_policies(text).map_err(|error| format!("policies: {error}"))?;
    let mut ids = BTreeSet::new();
    let mut policies = Vec::new();
    for (n, text) in texts.into_iter().enumerate() {
        let id = id_annotation(&text).unwrap_or_else(|| format!("policy{n}"));
        // an escape would end the text scan of `id_annotation` early: an id with one is not read as written
        if id.is_empty() || id.contains('\\') {
            return Err(format!(
                "policies: policy {n} has the id {id:?}, which is empty or has a backslash"
            ));
        }
        if !ids.insert(id.clone()) {
            return Err(format!("policies: the id {id:?} is used twice"));
        }
        policies.push((id, text));
    }
    if policies.is_empty() {
        return Err("policies: the file has no policy".into());
    }
    Ok(policies)
}

/// The value of an `@id("...")` annotation of a policy text, if it has one.
fn id_annotation(text: &str) -> Option<String> {
    let start = text.find("@id(")? + "@id(".len();
    let rest = text[start..].trim_start().strip_prefix('"')?;
    Some(rest[..rest.find('"')?].to_string())
}

fn read(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))
}

/// Load and check the schema file and the policy file.
pub fn load(schema_file: &Path, policy_file: &Path) -> Result<KubernetesAuthorizer, String> {
    load_texts(&read(schema_file)?, &read(policy_file)?)
}

/// Load and check a schema and policies given as text.
pub fn load_texts(schema_text: &str, policy_text: &str) -> Result<KubernetesAuthorizer, String> {
    let resource_types = resource_types_of_schema(schema_text)?;
    let texts = policies_of_text(policy_text)?;
    let pairs: Vec<(&str, &str)> = texts
        .iter()
        .map(|(id, text)| (id.as_str(), text.as_str()))
        .collect();
    let schema = Schema::parse(schema_text).map_err(|error| format!("schema: {error}"))?;
    Policies::parse(&pairs)
        .and_then(|policies| policies.validate(&schema))
        .map_err(|error| format!("policies: {error}"))?;
    KubernetesAuthorizer::new(schema_text, &pairs, resource_types, CONDITION_LIMIT)
}
