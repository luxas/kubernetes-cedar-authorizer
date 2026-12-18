//! The environment of the webhook, and the loading of its schema and policies. Everything is checked at start: an
//! unreadable file, a schema or a policy the engine refuses, ends the process with an error naming what is wrong, so
//! that the port is bound only for a loaded authorizer.

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::Arc;

use kca_core::cedar_adapter::{self, SchemaFormat};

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
    /// `CEDAR_CLIENT_CA_FILE`: if set, a client must present a certificate one of these CAs signed.
    pub client_ca_file: Option<PathBuf>,
    /// Set by `CEDAR_ALLOW_UNAUTHENTICATED=1`: a non-loopback address without a client CA.
    pub allow_unauthenticated: bool,
    pub schema_file: PathBuf,
    pub policies: PolicySource,
}

impl Config {
    /// Reads the configuration from a lookup function (the environment, or a map in tests). An empty value counts as
    /// unset. An error names the variable.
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
        };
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

/// The policies of the `*.cedar` files of a directory. The id of a policy is
/// `<file stem>.policy<n>`, with `n` counting from 0 in that file (Cedar's own numbering of one file). A directory
/// without any policy is an error: an empty directory, or a mount that failed, would otherwise answer NoOpinion to
/// everything.
pub fn policies_of_directory(directory: &Path) -> Result<cedar_policy::PolicySet, String> {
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
        // A dangling link, a directory or an unreadable entry named *.cedar is an error, not a policy set without
        // that file.
        let metadata =
            std::fs::metadata(&path).map_err(|error| format!("{}: {error}", path.display()))?;
        if !metadata.is_file() {
            return Err(format!("{}: not a regular file", path.display()));
        }
        files.push(path);
    }
    // Sorted only so that runs read the files alike: the answers do not depend on the order of the policies.
    files.sort();
    let mut policies = cedar_policy::PolicySet::new();
    for file in files {
        let stem = file
            .file_stem()
            .and_then(|stem| stem.to_str())
            .ok_or_else(|| format!("{}: not a UTF-8 file name", file.display()))?;
        let in_file = cedar_policy::PolicySet::from_str(&read(&file)?)
            .map_err(|error| format!("{}: {error}", file.display()))?;
        for policy in in_file.policies() {
            let id = cedar_policy::PolicyId::new(format!("{stem}.{}", policy.id()));
            policies
                .add(policy.new_id(id))
                .map_err(|error| format!("{}: {error}", file.display()))?;
        }
        if in_file.templates().next().is_some() {
            return Err(format!("{}: a template is not a policy", file.display()));
        }
    }
    if policies.is_empty() {
        return Err(format!(
            "{}: no policies (no *.cedar file with a policy)",
            directory.display()
        ));
    }
    Ok(policies)
}

fn read(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))
}

/// Loads and checks the schema file and the policies of a configuration.
pub fn load(config: &Config) -> Result<cedar_adapter::PolicySet, String> {
    let schema_format = match config.schema_file.extension() {
        Some(e) if e == "cedarschema" => SchemaFormat::Cedar,
        _ => SchemaFormat::Json,
    };
    let schema = cedar_adapter::Schema::parse(&read(&config.schema_file)?, schema_format)
        .map_err(|error| format!("{}: {error}", config.schema_file.display()))?;
    let schema = Arc::new(schema);
    match &config.policies {
        PolicySource::Directory(directory) => {
            cedar_adapter::PolicySet::new(policies_of_directory(directory)?.as_ref(), schema)
                .map_err(|error| format!("{}: {error}", directory.display()))
        }
        PolicySource::File(file) => cedar_adapter::PolicySet::from_str(&read(file)?, schema)
            .map_err(|error| format!("{}: {error}", file.display())),
    }
}
