//! A read of a cluster-scoped type (one the schema gives no `namespace`) has no namespace, so a policy on
//! `resource.namespace` cannot apply to it. For a namespaced type, a read in all namespaces leaves the
//! namespace open.

use kca_core::authorizer::ReadPlan;
use kca_core::decision::Decision;
use kca_core::kubernetes::{Attributes, KubernetesAuthorizer, ResourceType, UserInfo};

const SCHEMA: &str = r#"
namespace meta { type ObjectMeta = { "name"?: String, "namespace"?: String }; type Extra = {}; }
namespace k8s {
  entity User = { "username": String, "groups": Set<String>, "uid"?: String, "extra": meta::Extra };
  entity ServiceAccount = { "username": String, "groups": Set<String>, "uid"?: String, "extra": meta::Extra, "serviceAccountNamespace": String, "serviceAccountName": String };
  entity Node = { "username": String, "groups": Set<String>, "uid"?: String, "extra": meta::Extra, "nodeName": String };
  action "get", "list" appliesTo { principal: [User, ServiceAccount, Node], resource: [core::nodes, core::pods], context: {} };
}
namespace core {
  type ObjectV1 = { "metadata"?: meta::ObjectMeta };
  type Versioned = { "v1"?: ObjectV1 };
  entity nodes = { "apiGroup": String, "resource": String, "subresource"?: String, "name"?: String, "request"?: Versioned, "stored"?: Versioned };
  entity pods = { "apiGroup": String, "resource": String, "subresource"?: String, "namespace"?: String, "name"?: String, "request"?: Versioned, "stored"?: Versioned };
}
"#;

const POLICIES: &[(&str, &str)] = &[
    (
        "secret-namespace",
        r#"forbid (principal, action, resource) when { resource has namespace && resource.namespace == "secret" };"#,
    ),
    (
        "node-n1",
        r#"permit (principal, action, resource is core::nodes) when { resource has name && resource.name == "n1" };"#,
    ),
];

fn authorizer() -> KubernetesAuthorizer {
    let resource_types = vec![
        ResourceType {
            api_group: "".into(),
            resource: "nodes".into(),
            subresource: "".into(),
            entity_type: "core::nodes".into(),
        },
        ResourceType {
            api_group: "".into(),
            resource: "pods".into(),
            subresource: "".into(),
            entity_type: "core::pods".into(),
        },
    ];
    KubernetesAuthorizer::new(SCHEMA, POLICIES, resource_types, 128).unwrap()
}

fn get(resource: &str, namespace: &str, name: &str) -> Attributes {
    Attributes {
        user: UserInfo {
            username: "alice".into(),
            ..Default::default()
        },
        verb: "get".into(),
        api_group: "".into(),
        resource: resource.into(),
        namespace: namespace.into(),
        name: name.into(),
        api_version: "v1".into(),
        ..Default::default()
    }
}

fn decided(plan: ReadPlan) -> Option<Decision> {
    match plan {
        ReadPlan::Decided(decision) => Some(decision),
        ReadPlan::Open(_) => None,
    }
}

#[test]
fn a_read_of_a_cluster_scoped_type_has_no_namespace() {
    let authorizer = authorizer();
    // the forbid on the namespace cannot apply, and the permit decides on the known name
    assert_eq!(
        decided(authorizer.plan_read(&get("nodes", "", "n2"))),
        Some(Decision::NoOpinion)
    );
    assert_eq!(
        decided(authorizer.plan_read(&get("nodes", "", "n1"))),
        Some(Decision::Allow)
    );
}

#[test]
fn a_namespace_on_a_cluster_scoped_type_fails_closed() {
    assert_eq!(
        decided(authorizer().plan_read(&get("nodes", "secret", "n1"))),
        Some(Decision::Deny)
    );
}

#[test]
fn a_read_in_all_namespaces_of_a_namespaced_type_leaves_the_forbid_open() {
    match authorizer().plan_read(&get("pods", "", "p")) {
        ReadPlan::Open(open) => assert!(open.forbid_open, "the namespace may be secret"),
        ReadPlan::Decided(decision) => panic!("decided {decision:?} without the solver"),
    }
}
