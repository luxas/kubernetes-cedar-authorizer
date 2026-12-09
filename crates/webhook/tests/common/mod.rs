#![allow(dead_code)]
//! A small schema, policies and resource types written to a temporary directory.

use kca_webhook::config::{self, Config};
use std::path::{Path, PathBuf};

pub const SCHEMA: &str = r#"
namespace meta { type Labels = { "tier"?: String }; type ObjectMeta = { "name"?: String, "labels"?: Labels }; type Extra = { "mfa"?: Set<String> }; }
namespace k8s {
  entity User = { "username": String, "groups": Set<String>, "uid"?: String, "extra": meta::Extra };
  entity ServiceAccount = { "username": String, "groups": Set<String>, "uid"?: String, "extra": meta::Extra, "serviceAccountNamespace": String, "serviceAccountName": String };
  entity Node = { "username": String, "groups": Set<String>, "uid"?: String, "extra": meta::Extra, "nodeName": String };
  action "create", "update", "delete", "unsafe-delete-ignore-read-errors" appliesTo { principal: [User, ServiceAccount, Node], resource: [core::ConfigMap], context: {} };
  action "patch" in ["update"] appliesTo { principal: [User, ServiceAccount, Node], resource: [core::ConfigMap], context: {} };
  action "deletecollection" in ["delete"] appliesTo { principal: [User, ServiceAccount, Node], resource: [core::ConfigMap], context: {} };
}
namespace core {
  type ConfigMapV1 = { "metadata"?: meta::ObjectMeta };
  type Versioned = { "v1"?: ConfigMapV1 };
  entity ConfigMap = { "apiGroup": String, "resource": String, "subresource"?: String, "namespace"?: String, "name"?: String, "request"?: Versioned, "stored"?: Versioned };
}
"#;

pub const RESOURCE_TYPES: &str = r#"[{"apiGroup": "", "resource": "configmaps", "entityType": "core::ConfigMap"}]"#;

/// Policies of the user `e2e-a`: a permit that needs the object, a forbid on the label, and
/// unconditional ones by name.
pub const POLICIES: &str = r#"
permit(principal is k8s::User, action == k8s::Action::"create", resource is core::ConfigMap)
when { principal.username == "e2e-a" && resource has request && resource.request has v1 && resource.request.v1 has metadata && resource.request.v1.metadata has name };
forbid(principal is k8s::User, action == k8s::Action::"create", resource is core::ConfigMap)
when { principal.username == "e2e-a" && resource has request && resource.request has v1 && resource.request.v1 has metadata && resource.request.v1.metadata has labels && resource.request.v1.metadata.labels has tier && resource.request.v1.metadata.labels.tier == "bad" };
permit(principal is k8s::User, action == k8s::Action::"delete", resource is core::ConfigMap) when { principal.username == "e2e-allow" };
forbid(principal is k8s::User, action == k8s::Action::"delete", resource is core::ConfigMap) when { principal.username == "e2e-deny" };
"#;

pub fn write(dir: &Path, name: &str, text: &str) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, text).unwrap();
    path
}

/// A fresh directory for one call, under the target directory (not the system temp directory).
/// Unique per call: the process id and a counter. Tests run in parallel threads of one process, so
/// a name per test (or per file) would let one test delete what another is loading. The only
/// directory ever removed is this call's own name, which can only be left over from an earlier
/// process that had the same id.
pub fn directory(test: &str) -> PathBuf {
    static CALLS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let call = CALLS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("kca-webhook-{test}-{}-{call}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("policies")).unwrap();
    dir
}

pub fn config_in(dir: &Path, policies: &str) -> Config {
    write(dir, "schema.cedarschema", SCHEMA);
    write(dir, "resource-types.json", RESOURCE_TYPES);
    write(&dir.join("policies"), "case.cedar", policies);
    let environment = [
        ("TLS_CERT_PATH", "/unused/server.crt".to_string()),
        ("TLS_KEY_PATH", "/unused/server.key".to_string()),
        ("CEDAR_SCHEMA_FILE", dir.join("schema.cedarschema").display().to_string()),
        ("CEDAR_POLICY_DIR", dir.join("policies").display().to_string()),
        ("CEDAR_RESOURCE_TYPES_FILE", dir.join("resource-types.json").display().to_string()),
    ];
    Config::from_lookup(|name| environment.iter().find(|(key, _)| *key == name).map(|(_, value)| value.clone())).unwrap()
}

pub fn service(test: &str, counters: bool) -> kca_webhook::service::Service {
    let dir = directory(test);
    let config = config_in(&dir, POLICIES);
    kca_webhook::service::Service::new(config::load(&config).unwrap(), counters)
}
