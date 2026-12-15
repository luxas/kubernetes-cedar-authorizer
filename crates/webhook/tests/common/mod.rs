#![allow(dead_code)]
//! A small schema with its resource annotations, and policies.

use kubernetes_cedar_authorizer::config;
use kubernetes_cedar_authorizer::service::Service;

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
@apiGroup("")
namespace core {
  type ConfigMapV1 = { "metadata"?: meta::ObjectMeta };
  type Versioned = { "v1"?: ConfigMapV1 };
  @resource("configmaps") entity ConfigMap = { "apiGroup": String, "resource": String, "subresource"?: String, "namespace"?: String, "name"?: String, "request"?: Versioned, "stored"?: Versioned };
}
"#;

pub const POLICIES: &str = r#"
permit(principal is k8s::User, action == k8s::Action::"create", resource is core::ConfigMap)
when { principal.username == "e2e-a" && resource has request && resource.request has v1 && resource.request.v1 has metadata && resource.request.v1.metadata has name };
forbid(principal is k8s::User, action == k8s::Action::"create", resource is core::ConfigMap)
when { principal.username == "e2e-a" && resource has request && resource.request has v1 && resource.request.v1 has metadata && resource.request.v1.metadata has labels && resource.request.v1.metadata.labels has tier && resource.request.v1.metadata.labels.tier == "bad" };
permit(principal is k8s::User, action == k8s::Action::"delete", resource is core::ConfigMap) when { principal.username == "e2e-allow" };
forbid(principal is k8s::User, action == k8s::Action::"delete", resource is core::ConfigMap) when { principal.username == "e2e-deny" };
"#;

pub fn service(_test: &str, counters: bool) -> Service {
    service_with(POLICIES, counters)
}

pub fn service_with(policies: &str, counters: bool) -> Service {
    Service::new(config::load_texts(SCHEMA, policies).unwrap(), counters)
}
