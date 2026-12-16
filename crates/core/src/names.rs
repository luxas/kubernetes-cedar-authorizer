//! The names of the namespaces and entity types that every schema of this authorizer has, as the schema generator
//! (`kca-schema`) names them.

use cedar_policy_core::ast::Name;
use std::sync::LazyLock;

fn name(text: &str) -> Name {
    text.parse().expect("a valid Cedar name")
}

/// The namespace of the principals, the actions and the untyped resource.
pub static K8S_NS: LazyLock<Option<Name>> = LazyLock::new(|| Some(name("k8s")));
/// The namespace of the non-resource requests.
pub static K8S_NONRESOURCE_NS: LazyLock<Option<Name>> =
    LazyLock::new(|| Some(name("k8s::nonresource")));

pub static PRINCIPAL_USER: LazyLock<Name> = LazyLock::new(|| name("k8s::User"));
pub static PRINCIPAL_UNAUTHENTICATEDUSER: LazyLock<Name> =
    LazyLock::new(|| name("k8s::UnauthenticatedUser"));
pub static PRINCIPAL_SERVICEACCOUNT: LazyLock<Name> = LazyLock::new(|| name("k8s::ServiceAccount"));
pub static PRINCIPAL_NODE: LazyLock<Name> = LazyLock::new(|| name("k8s::Node"));

/// The resource of a request for a resource the schema has no type for.
pub static RESOURCE_RESOURCE: LazyLock<Name> = LazyLock::new(|| name("k8s::Resource"));
/// The resource of a non-resource request.
pub static RESOURCE_NONRESOURCEURL: LazyLock<Name> =
    LazyLock::new(|| name("k8s::nonresource::NonResourceURL"));

pub static ENTITY_OBJECTMETA: LazyLock<Name> = LazyLock::new(|| name("meta::V1ObjectMeta"));
pub static MAP_STRINGSTRINGSET: LazyLock<Name> =
    LazyLock::new(|| name("meta::StringToStringSetMap"));
