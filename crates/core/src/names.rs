//! The names of the namespaces and entity types that every schema of this authorizer has, as the schema generator
//! (`kca-schema`) names them.

/// The namespace of the principals, the actions and the untyped resource.
pub const K8S_NS: &str = "k8s";
/// The namespace of the non-resource requests.
pub const K8S_NONRESOURCE_NS: &str = "k8s::nonresource";

pub const PRINCIPAL_USER: &str = "k8s::User";
pub const PRINCIPAL_UNAUTHENTICATEDUSER: &str = "k8s::UnauthenticatedUser";
pub const PRINCIPAL_SERVICEACCOUNT: &str = "k8s::ServiceAccount";
pub const PRINCIPAL_NODE: &str = "k8s::Node";

/// The resource of a request for a resource the schema has no type for.
pub const RESOURCE_RESOURCE: &str = "k8s::Resource";
/// The resource of a non-resource request.
pub const RESOURCE_NONRESOURCEURL: &str = "k8s::nonresource::NonResourceURL";

pub const ENTITY_OBJECTMETA: &str = "meta::V1ObjectMeta";
pub const ENTITY_UNKNOWNSTRING: &str = "meta::UnknownString";
pub const MAP_STRINGSTRINGSET: &str = "meta::StringToStringSetMap";
