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
use std::net::SocketAddr;
use std::path::{Path, PathBuf};

/// The address the webhook listens on unless `LISTEN_ADDR` or `PORT` says otherwise: loopback.
pub const DEFAULT_LISTEN_ADDRESS: &str = "127.0.0.1:8443";

/// Where the policies come from.
#[derive(Debug, Clone, PartialEq)]
pub enum PolicySource {
    /// `CEDAR_POLICY_DIR`: the `*.cedar` files of a directory.
    Directory(PathBuf),
    /// `CEDAR_POLICY_FILE`: one file.
    File(PathBuf),
}

/// The environment of the webhook.
#[derive(Debug, Clone)]
pub struct Config {
    /// `LISTEN_ADDR`; `PORT` alone means `127.0.0.1:$PORT`. Default `127.0.0.1:8443`.
    pub listen_address: SocketAddr,
    pub tls_cert_path: PathBuf,
    pub tls_key_path: PathBuf,
    /// `CEDAR_CLIENT_CA_FILE`: if set, a client must present a certificate this CA signed.
    pub client_ca_file: Option<PathBuf>,
    /// Set by `CEDAR_ALLOW_UNAUTHENTICATED=1`: a non-loopback address without a client CA.
    pub allow_unauthenticated: bool,
    pub schema_file: PathBuf,
    pub policies: PolicySource,
    /// `GET /debug/counters`: off unless `CEDAR_DEBUG_COUNTERS=1`.
    pub debug_counters: bool,
    /// The bound on one solver query of a read, `CEDAR_READ_SOLVER_TIMEOUT_MS` (default 2000). A read asks up to two
    /// queries, and its whole answer is bounded by twice this plus half a second: that must stay below the `timeout` of
    /// the webhook entry in the API server's authorization configuration (10 s by default).
    pub read_solver_timeout_milliseconds: u64,
}

impl Config {
    /// Reads the configuration from a lookup function (the environment, or a map in tests). An empty
    /// value counts as unset. An error names the variable.
    pub fn from_lookup(lookup: impl Fn(&str) -> Option<String>) -> Result<Config, String> {
        let get = |name: &str| lookup(name).filter(|value| !value.is_empty());
        let listen_address = match (get("LISTEN_ADDR"), get("PORT")) {
            (Some(_), Some(_)) => {
                return Err("LISTEN_ADDR and PORT are both set: set only LISTEN_ADDR".into())
            }
            (Some(address), None) => address
                .parse()
                .map_err(|error| format!("LISTEN_ADDR {address:?}: {error}"))?,
            (None, Some(port)) => {
                let port: u16 = port
                    .parse()
                    .map_err(|error| format!("PORT {port:?}: {error}"))?;
                SocketAddr::from(([127, 0, 0, 1], port))
            }
            (None, None) => DEFAULT_LISTEN_ADDRESS.parse().expect("a valid address"),
        };
        let policies = match (get("CEDAR_POLICY_DIR"), get("CEDAR_POLICY_FILE")) {
            (Some(_), Some(_)) => return Err(
                "CEDAR_POLICY_DIR and CEDAR_POLICY_FILE are both set: set only CEDAR_POLICY_DIR"
                    .into(),
            ),
            (Some(directory), None) => PolicySource::Directory(directory.into()),
            (None, Some(file)) => PolicySource::File(file.into()),
            (None, None) => PolicySource::File("policies.cedar".into()),
        };
        let config = Config {
            listen_address,
            tls_cert_path: get("TLS_CERT_PATH")
                .unwrap_or_else(|| "./kubernetes-cedar-authorizer.crt".into())
                .into(),
            tls_key_path: get("TLS_KEY_PATH")
                .unwrap_or_else(|| "./kubernetes-cedar-authorizer.key".into())
                .into(),
            client_ca_file: get("CEDAR_CLIENT_CA_FILE").map(PathBuf::from),
            allow_unauthenticated: get("CEDAR_ALLOW_UNAUTHENTICATED").as_deref() == Some("1"),
            schema_file: get("CEDAR_SCHEMA_FILE")
                .unwrap_or_else(|| "k8s.cedarschema".into())
                .into(),
            policies,
            debug_counters: get("CEDAR_DEBUG_COUNTERS").as_deref() == Some("1"),
            read_solver_timeout_milliseconds: get("CEDAR_READ_SOLVER_TIMEOUT_MS")
                .map(|value| {
                    value
                        .parse()
                        .map_err(|error| format!("CEDAR_READ_SOLVER_TIMEOUT_MS {value:?}: {error}"))
                })
                .transpose()?
                .unwrap_or(2000),
        };
        // A read asks up to two queries, and its whole answer takes up to twice this plus half a second: that
        // must stay below the API server's webhook timeout.
        let timeout = config.read_solver_timeout_milliseconds;
        if timeout == 0 || timeout > 3000 {
            return Err(format!(
                "CEDAR_READ_SOLVER_TIMEOUT_MS {timeout}: must be between 1 and 3000 (a read takes up to twice this plus half a second, plus compiling its policies, and the API server's webhook timeout is 10 s)"
            ));
        }
        // Off loopback, a caller must prove who it is, unless the operator says otherwise.
        if !config.listen_address.ip().is_loopback()
            && config.client_ca_file.is_none()
            && !config.allow_unauthenticated
        {
            return Err(format!(
                "LISTEN_ADDR {} is not loopback: set CEDAR_CLIENT_CA_FILE, or CEDAR_ALLOW_UNAUTHENTICATED=1 to serve any client",
                config.listen_address
            ));
        }
        Ok(config)
    }
}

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

/// The policies of a policy text: `(id, text)` pairs in text order. The id is the policy's `@id`
/// annotation if it has one, else `default_id(n)` with `n` counting from 0 (Cedar's own numbering).
fn policies_of(
    text: &str,
    default_id: impl Fn(usize) -> String,
) -> Result<Vec<(String, String)>, String> {
    let texts = split_policies(text).map_err(|error| error.to_string())?;
    Ok(texts
        .into_iter()
        .enumerate()
        .map(|(n, text)| (id_annotation(&text).unwrap_or_else(|| default_id(n)), text))
        .collect())
}

/// An error if an id is empty, has a backslash or is used twice.
fn unique(policies: Vec<(String, String)>) -> Result<Vec<(String, String)>, String> {
    let mut ids = BTreeSet::new();
    for (n, (id, _)) in policies.iter().enumerate() {
        // an escape would end the text scan of `id_annotation` early: an id with one is not read as written
        if id.is_empty() || id.contains('\\') {
            return Err(format!(
                "policies: policy {n} has the id {id:?}, which is empty or has a backslash"
            ));
        }
        if !ids.insert(id.clone()) {
            return Err(format!("policies: the id {id:?} is used twice"));
        }
    }
    Ok(policies)
}

/// The policies of a policy file: `(id, text)` pairs in file order. The id is the policy's `@id`
/// annotation if it has one, else `policy<n>` with `n` counting from 0 (Cedar's own numbering).
pub fn policies_of_text(text: &str) -> Result<Vec<(String, String)>, String> {
    let policies = unique(
        policies_of(text, |n| format!("policy{n}"))
            .map_err(|error| format!("policies: {error}"))?,
    )?;
    if policies.is_empty() {
        return Err("policies: the file has no policy".into());
    }
    Ok(policies)
}

/// The policies of the `*.cedar` files of a directory, in the order of the file names. The id of a
/// policy is its `@id` annotation if it has one, else `<file stem>.policy<n>`, with `n` counting from 0
/// in that file. Ids are unique across the files. A directory without any policy is an error: an empty
/// directory, or a mount that failed, would otherwise answer NoOpinion to everything.
pub fn policies_of_directory(directory: &Path) -> Result<Vec<(String, String)>, String> {
    let mut files: Vec<PathBuf> = Vec::new();
    for entry in
        std::fs::read_dir(directory).map_err(|error| format!("{}: {error}", directory.display()))?
    {
        let path = entry
            .map_err(|error| format!("{}: {error}", directory.display()))?
            .path();
        if path.extension().is_none_or(|e| e != "cedar") {
            continue;
        }
        // A dangling link, a directory or an unreadable entry named *.cedar is an error, not a policy
        // set without that file.
        let metadata =
            std::fs::metadata(&path).map_err(|error| format!("{}: {error}", path.display()))?;
        if !metadata.is_file() {
            return Err(format!("{}: not a regular file", path.display()));
        }
        files.push(path);
    }
    files.sort();
    let mut policies = Vec::new();
    for file in files {
        let stem = file
            .file_stem()
            .and_then(|stem| stem.to_str())
            .ok_or_else(|| format!("{}: not a UTF-8 file name", file.display()))?
            .to_string();
        policies.extend(
            policies_of(&read(&file)?, |n| format!("{stem}.policy{n}"))
                .map_err(|error| format!("{}: {error}", file.display()))?,
        );
    }
    let policies = unique(policies)?;
    if policies.is_empty() {
        return Err(format!(
            "{}: no policies (no *.cedar file with a policy)",
            directory.display()
        ));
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

/// Load and check the schema file and the policies of a configuration.
pub fn load(config: &Config) -> Result<KubernetesAuthorizer, String> {
    let schema_text = read(&config.schema_file)?;
    let policies = match &config.policies {
        PolicySource::Directory(directory) => policies_of_directory(directory)?,
        PolicySource::File(file) => policies_of_text(&read(file)?)?,
    };
    load_policies(&schema_text, &policies)
}

/// Load and check a schema and policies given as text.
pub fn load_texts(schema_text: &str, policy_text: &str) -> Result<KubernetesAuthorizer, String> {
    load_policies(schema_text, &policies_of_text(policy_text)?)
}

fn load_policies(
    schema_text: &str,
    policies: &[(String, String)],
) -> Result<KubernetesAuthorizer, String> {
    let resource_types = resource_types_of_schema(schema_text)?;
    let pairs: Vec<(&str, &str)> = policies
        .iter()
        .map(|(id, text)| (id.as_str(), text.as_str()))
        .collect();
    let schema = Schema::parse(schema_text).map_err(|error| format!("schema: {error}"))?;
    Policies::parse(&pairs)
        .and_then(|policies| policies.validate(&schema))
        .map_err(|error| format!("policies: {error}"))?;
    KubernetesAuthorizer::new(schema_text, &pairs, resource_types, CONDITION_LIMIT)
}
