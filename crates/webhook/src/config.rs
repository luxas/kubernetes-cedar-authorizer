//! What the webhook is configured with, and loading of the schema, the resource types and the
//! policies. Everything is checked at start: a policy that does not validate against the schema, an
//! unreadable file or a missing certificate ends the process with an error naming what is wrong, so
//! `/readyz` never answers for a half-loaded authorizer.

use kca_core::authorizer::CedarConfiguration;
use kca_core::cedar_adapter::{split_policies, Policies, Schema};
use kca_core::kubernetes::{KubernetesEntityBuilder, ResourceType};
use serde::Deserialize;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};

/// The greatest number of conditions of one `ConditionsMap` (`+k8s:maxItems=128`, `conditionsmap.go`).
pub const CONDITION_LIMIT: usize = 128;

/// The environment of the webhook (the contract in `e2e/README.md`).
#[derive(Debug, Clone)]
pub struct Config {
    pub tls_cert_path: PathBuf,
    pub tls_key_path: PathBuf,
    /// Loopback unless told otherwise.
    pub listen_address: SocketAddr,
    pub schema_file: PathBuf,
    pub policy_directory: PathBuf,
    pub resource_types_file: PathBuf,
    /// If set, a client must present a certificate this CA signed.
    pub client_ca_file: Option<PathBuf>,
    /// `GET /debug/counters`: off unless `CEDAR_DEBUG_COUNTERS=1`.
    pub debug_counters: bool,
    /// The bound on one solver query of a read, `CEDAR_READ_SOLVER_TIMEOUT_MS` (default 2000). A read asks up to two
    /// queries, and its whole answer is bounded by twice this plus half a second: that must stay below the `timeout` of
    /// the webhook entry in the API server's authorization configuration (10 s by default).
    pub read_solver_timeout_milliseconds: u64,
}

impl Config {
    /// Read the configuration from a lookup function (the environment, or a map in tests).
    pub fn from_lookup(lookup: impl Fn(&str) -> Option<String>) -> Result<Config, String> {
        let required = |name: &str| lookup(name).filter(|value| !value.is_empty()).ok_or_else(|| format!("{name} is not set"));
        let listen = lookup("LISTEN_ADDR").filter(|value| !value.is_empty()).unwrap_or_else(|| "127.0.0.1:8443".into());
        Ok(Config {
            tls_cert_path: required("TLS_CERT_PATH")?.into(),
            tls_key_path: required("TLS_KEY_PATH")?.into(),
            listen_address: listen.parse().map_err(|error| format!("LISTEN_ADDR {listen:?}: {error}"))?,
            schema_file: required("CEDAR_SCHEMA_FILE")?.into(),
            policy_directory: required("CEDAR_POLICY_DIR")?.into(),
            resource_types_file: required("CEDAR_RESOURCE_TYPES_FILE")?.into(),
            client_ca_file: lookup("CEDAR_CLIENT_CA_FILE").filter(|value| !value.is_empty()).map(PathBuf::from),
            debug_counters: lookup("CEDAR_DEBUG_COUNTERS").as_deref() == Some("1"),
            read_solver_timeout_milliseconds: lookup("CEDAR_READ_SOLVER_TIMEOUT_MS")
                .filter(|value| !value.is_empty())
                .map(|value| value.parse().map_err(|error| format!("CEDAR_READ_SOLVER_TIMEOUT_MS {value:?}: {error}")))
                .transpose()?
                .unwrap_or(2000),
        })
        .and_then(|config: Config| {
            // a read asks up to two queries, and its whole answer takes up to 2T + 500 ms: under the API server's webhook timeout
            let timeout = config.read_solver_timeout_milliseconds;
            if timeout == 0 || timeout > 3000 {
                return Err(format!("CEDAR_READ_SOLVER_TIMEOUT_MS {timeout}: must be between 1 and 3000 (a read takes up to twice this plus half a second, plus compiling its policies, and the API server's webhook timeout is 10 s)"));
            }
            Ok(config)
        })
        .and_then(|config: Config| {
            // off loopback, a caller must prove who it is, unless the operator says otherwise
            if !config.listen_address.ip().is_loopback()
                && config.client_ca_file.is_none()
                && lookup("CEDAR_ALLOW_UNAUTHENTICATED").as_deref() != Some("1")
            {
                return Err(format!(
                    "LISTEN_ADDR {} is not loopback: set CEDAR_CLIENT_CA_FILE, or CEDAR_ALLOW_UNAUTHENTICATED=1 to serve any client",
                    config.listen_address
                ));
            }
            Ok(config)
        })
    }
}

/// One entry of the resource types file: which (group, resource, subresource) is which entity type.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ResourceTypeEntry {
    api_group: String,
    resource: String,
    #[serde(default)]
    subresource: String,
    entity_type: String,
}

pub fn parse_resource_types(text: &str) -> Result<Vec<ResourceType>, String> {
    let entries: Vec<ResourceTypeEntry> = serde_json::from_str(text).map_err(|error| format!("resource types: {error}"))?;
    if entries.is_empty() {
        return Err("resource types: the list is empty".into());
    }
    Ok(entries
        .into_iter()
        .map(|e| ResourceType { api_group: e.api_group, resource: e.resource, subresource: e.subresource, entity_type: e.entity_type })
        .collect())
}

fn read(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))
}

/// The policies of the files `*.cedar` of the directory, in the order of the file names. The policy ids are
/// `<file stem>.policy<n>`, n counting from 0 in file order (Cedar's own numbering of the policies of a
/// text), so that they are unique across files and stable across restarts.
pub fn read_policies(directory: &Path) -> Result<Vec<(String, String)>, String> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(directory)
        .map_err(|error| format!("{}: {error}", directory.display()))?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.is_file() && path.extension().is_some_and(|extension| extension == "cedar"))
        .collect();
    files.sort();
    let mut policies = Vec::new();
    for file in files {
        let stem = file.file_stem().and_then(|stem| stem.to_str()).ok_or_else(|| format!("{}: not a UTF-8 file name", file.display()))?;
        let texts = split_policies(&read(&file)?).map_err(|error| format!("{}: {error}", file.display()))?;
        for (n, text) in texts.into_iter().enumerate() {
            policies.push((format!("{stem}.policy{n}"), text));
        }
    }
    Ok(policies)
}

/// Load and check everything. An error names the policies that do not validate against the schema.
pub fn load(config: &Config) -> Result<CedarConfiguration<KubernetesEntityBuilder>, String> {
    let schema_text = read(&config.schema_file)?;
    let resource_types = parse_resource_types(&read(&config.resource_types_file)?)?;
    let schema = Schema::parse(&schema_text).map_err(|error| format!("schema: {error}"))?;
    let builder = KubernetesEntityBuilder::new(&schema_text, resource_types).map_err(|error| format!("schema: {error}"))?;
    let texts = read_policies(&config.policy_directory)?;
    // an empty directory (or a mount that failed) would serve NoOpinion for everything in scope
    if texts.is_empty() {
        return Err(format!("{}: no policies (no *.cedar file with a policy)", config.policy_directory.display()));
    }
    let pairs: Vec<(&str, &str)> = texts.iter().map(|(id, text)| (id.as_str(), text.as_str())).collect();
    let policies = Policies::parse(&pairs).map_err(|error| format!("policies: {error}"))?;
    policies.validate(&schema).map_err(|error| format!("policies: {error}"))?;
    Ok(CedarConfiguration { schema, policies, builder, condition_limit: CONDITION_LIMIT })
}
