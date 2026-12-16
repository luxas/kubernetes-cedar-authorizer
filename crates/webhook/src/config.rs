//! Loading of the schema, the resource mapping and the policies of the webhook. Everything is checked at
//! start: a policy that does not validate against the schema, an unreadable file or a bad annotation ends
//! the process with an error naming what is wrong, so `/readyz` never answers for a half-loaded
//! authorizer.
//!
//! The resource mapping comes from the schema, named as the schema generator (`crates/schema`) names it:
//! - a namespace carries `@apiGroup("<group>")` (`""` for the core group);
//! - in such a namespace, an entity type named `<resource>` describes the resource, and one named
//!   `<resource>_<subresource>` its subresource (`core::pods`, `core::pods_exec`,
//!   `core::serviceaccounts_token`). Resource and subresource names are lower-case letters and digits;
//!   an entity type whose name is not of that form (`V1Pod`, `StringToStringMap`) is no resource.
//!
//! Start-up errors: an `@apiGroup` that cannot be an API group; a `@resource` or `@subresource`
//! annotation (the name carries the resource); an entity type that has the attributes of a resource
//! (`apiGroup`) in a namespace without `@apiGroup` other than `k8s`, `k8s::nonresource` and `meta`, since
//! no request would ever reach it; and a schema without any resource type.

use kca_core::cedar_adapter::{split_policies, Policies, Schema};
use kca_core::kubernetes::{KubernetesAuthorizer, ResourceType};
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::Path;

/// The greatest number of conditions of one `ConditionsMap` (`+k8s:maxItems=128`, `conditionsmap.go`).
pub const CONDITION_LIMIT: usize = 128;

/// The namespaces without `@apiGroup` that may declare entity types with resource attributes: the
/// principals and the untyped resource of the generator, its non-resource URLs, and its object types.
const NAMESPACES_WITHOUT_GROUP: [&str; 3] = ["k8s", "k8s::nonresource", "meta"];

/// The resource types a schema (Cedar schema syntax) describes, read from `@apiGroup` and the entity type
/// names.
pub fn resource_types_of_schema(schema_text: &str) -> Result<Vec<ResourceType>, String> {
    let json = Schema::to_json(schema_text).map_err(|error| format!("schema: {error}"))?;
    let namespaces = json.as_object().ok_or("schema: not a JSON object")?;
    let mut resource_types = Vec::new();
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
            for key in ["resource", "subresource"] {
                if annotation(entity_type, key).is_some() {
                    return Err(format!(
                        "schema: {entity_type_name} has @{key}: the entity type name carries the resource ({namespace}::<resource> or {namespace}::<resource>_<subresource>); remove the annotation"
                    ));
                }
            }
            let Some(api_group) = api_group.clone() else {
                let resource_shaped = entity_type["shape"]["attributes"]
                    .as_object()
                    .is_some_and(|attributes| attributes.contains_key("apiGroup"));
                if resource_shaped && !NAMESPACES_WITHOUT_GROUP.contains(&namespace.as_str()) {
                    return Err(format!(
                        "schema: {entity_type_name} has the attributes of a resource, but its namespace has no @apiGroup: no request would reach it"
                    ));
                }
                continue;
            };
            let Some((resource, subresource)) = resource_of_name(name) else {
                continue;
            };
            resource_types.push(ResourceType {
                api_group,
                resource,
                subresource,
                entity_type: entity_type_name,
            });
        }
    }
    if resource_types.is_empty() {
        return Err("schema: no resource type: no namespace with @apiGroup declares an entity type named <resource> or <resource>_<subresource>".into());
    }
    Ok(resource_types)
}

/// `<resource>` or `<resource>_<subresource>`, each lower-case letters and digits: the generator's name
/// of the entity type of a resource (`resource.replace("/", "_")`).
fn resource_of_name(name: &str) -> Option<(String, String)> {
    let part = |value: &str| {
        !value.is_empty()
            && value
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
    };
    let (resource, subresource) = name.split_once('_').unwrap_or((name, ""));
    let subresource_ok = subresource.is_empty() && !name.contains('_') || part(subresource);
    (part(resource) && subresource_ok).then(|| (resource.to_string(), subresource.to_string()))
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
