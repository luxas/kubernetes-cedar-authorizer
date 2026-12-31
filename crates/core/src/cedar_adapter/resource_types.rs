//! What the schema says about the resource of a request, as data: the engine builds the request from it and names
//! no Cedar type.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use cedar_policy_core::ast::{self, Annotation, AnyId, Eid, InternalName, Name, UnreservedId};
use cedar_policy_core::validator::json_schema::{self, CommonTypeId, Fragment};
use cedar_policy_core::validator::{RawName, ValidatorSchema};
use smol_str::SmolStr;

use super::schema::{ActionCapability, K8S_NONRESOURCE_NS, K8S_NS};
use super::Schema;
use crate::k8s_authorizer::AuthorizerError;
use crate::names;

static API_GROUP_ANNOTATION: LazyLock<AnyId> = LazyLock::new(|| "apiGroup".parse().unwrap());

/// Which actions a request is for: the actions on resources, or the actions on non-resource URLs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RequestKind {
    Resource,
    NonResource,
}

impl RequestKind {
    fn namespace(self) -> &'static Option<Name> {
        match self {
            RequestKind::Resource => &K8S_NS,
            RequestKind::NonResource => &K8S_NONRESOURCE_NS,
        }
    }
}

/// A resource type of the schema that an action applies to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResourceType {
    /// The entity type, for example `core::pods` or `core::pods_status`.
    pub entity_type: String,
    /// The type has a `namespace` attribute: the resource is namespaced.
    pub has_namespace: bool,
    pub has_namespace_metadata: bool,
    /// The `kind` annotation of the type.
    pub kind: Option<String>,
    /// The versions of the object of a write, if the type has `request`.
    pub request: Option<ObjectVersions>,
    /// The versions of the stored object, if the type has `stored`.
    pub stored: Option<ObjectVersions>,
}

/// The attributes of a `Versioned<Kind>` record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ObjectVersions {
    /// Each attribute of the record (a version such as `v1`, or `apiVersion`, `kind`, `metadata`) with the entity
    /// type it refers to, or the error to answer when it is read as a version and is not an entity type.
    pub attributes: BTreeMap<String, Result<String, String>>,
    pub has_metadata: bool,
    /// Each version is an entity type, so that the object can be left unknown. It is not for connect options:
    /// "v1"?: V1PodExecOptions is a record type; then the typed entity is built without that object.
    pub versions_are_entities: bool,
}

impl Schema {
    /// The actions of the kind of request, in the order of the schema.
    pub fn actions(&self, kind: RequestKind) -> Result<Vec<String>, AuthorizerError> {
        let namespace = kind.namespace();
        let ns = self.get_namespace(namespace).ok_or_else(|| {
            AuthorizerError::UnexpectedSchemaShape(format!(
                "schema should have {namespace:?} namespace registered"
            ))
        })?;
        Ok(ns.actions.keys().map(|a| a.to_string()).collect())
    }

    pub fn action_capabilities(&self, kind: RequestKind, action: &str) -> ActionCapability {
        self.get_action_capabilities(kind.namespace(), action)
    }

    /// The typed resource of `api_group`, `resource` and `subresource` (empty for none) that `action` applies to,
    /// if the schema has one: a lookup in the map [`ResourceTypes::load`] made. A typed entity the action does not
    /// apply to (in the schema, get on pods/log is connect, not get) is none: such a request is authorized as the
    /// untyped `k8s::Resource`.
    pub fn typed_resource(
        &self,
        action: &str,
        api_group: &str,
        resource: &str,
        subresource: &str,
    ) -> Option<ResourceType> {
        self.resource_types()
            .get(action, api_group, resource, subresource)
    }
}

/// The resource types of a schema, read once when the schema is loaded: from `(group, resource, subresource)` to the
/// entity type and its shape, and the actions that apply to it. The group is the `@apiGroup` of a namespace; the
/// resource and the subresource are the entity type's name, `<resource>` or `<resource>_<subresource>`
/// (`core::pods`, `core::pods_status`). Only the first namespace of a group, in the order of the schema, is read,
/// as the lookup per request did before. A type whose objects are not entity types (connect options:
/// `"v1"?: V1PodExecOptions` is a record type) is read with `versions_are_entities` false.
#[derive(Clone, Debug, Default)]
pub(super) struct ResourceTypes(BTreeMap<(String, String, String), Loaded>);

#[derive(Clone, Debug)]
struct Loaded {
    resource_type: ResourceType,
    actions: BTreeSet<String>,
}

impl ResourceTypes {
    pub(super) fn load(fragment: &Fragment<RawName>, validator_schema: &ValidatorSchema) -> Self {
        let mut map = BTreeMap::new();
        let mut groups = BTreeSet::new();
        for (ns_name, ns) in &fragment.0 {
            let Some(Some(Annotation { val: api_group, .. })) =
                ns.annotations.0.get(&API_GROUP_ANNOTATION)
            else {
                continue;
            };
            if !groups.insert(api_group.to_string()) {
                continue;
            }
            for (id, entity_type) in &ns.entity_types {
                let Some(resource_type) = load_type(fragment, ns_name, id, entity_type) else {
                    continue;
                };
                let ty = ast::EntityType::from(
                    Name::unqualified_name(id.clone()).qualify_with_name(ns_name.as_ref()),
                );
                let actions = validator_schema
                    .action_ids()
                    .filter(|a| {
                        a.name().entity_type().to_string() == format!("{}::Action", names::K8S_NS)
                            && a.is_applicable_resource_type(&ty)
                    })
                    .map(|a| <Eid as AsRef<str>>::as_ref(a.name().eid()).to_string())
                    .collect();
                // A name with an empty part (`pods_`) is no resource a request can name.
                let name: &str = id.as_ref();
                let (resource, subresource) = match name.split_once('_') {
                    None => (name, ""),
                    Some(("", _) | (_, "")) => continue,
                    Some(parts) => parts,
                };
                map.insert(
                    (
                        api_group.to_string(),
                        resource.to_string(),
                        subresource.to_string(),
                    ),
                    Loaded {
                        resource_type,
                        actions,
                    },
                );
            }
        }
        Self(map)
    }

    fn get(
        &self,
        action: &str,
        api_group: &str,
        resource: &str,
        subresource: &str,
    ) -> Option<ResourceType> {
        self.0
            .get(&(
                api_group.to_string(),
                resource.to_string(),
                subresource.to_string(),
            ))
            .filter(|loaded| loaded.actions.contains(action))
            .map(|loaded| loaded.resource_type.clone())
    }
}

/// The resource type of the entity type `ns_name::id`, if its shape is the one of a resource type.
fn load_type(
    fragment: &Fragment<RawName>,
    ns_name: &Option<Name>,
    id: &UnreservedId,
    entity_type: &json_schema::EntityType<RawName>,
) -> Option<ResourceType> {
    let record = entity_to_record(entity_type).ok()?;
    let objects = |attr: &str| -> Option<Option<ObjectVersions>> {
        if !record.attributes.contains_key(attr) {
            return Some(None);
        }
        // An attribute that does not refer to a Versioned<Kind> record has no versions that are entities: the
        // object is not built, as for connect options, and an action without that object never reads it.
        let Ok((versioned_ns_name, versioned_record)) =
            versioned_record(fragment, ns_name, record, attr)
        else {
            return Some(Some(ObjectVersions {
                attributes: BTreeMap::new(),
                has_metadata: false,
                versions_are_entities: false,
            }));
        };
        let versions_are_entities = versioned_record
            .attributes
            .iter()
            .filter(|(name, _)| !["apiVersion", "kind", "metadata"].contains(&name.as_str()))
            .all(|(_, version)| {
                referenced_name(&version.ty, &versioned_ns_name).is_some_and(|name| {
                    let ns_name: Option<Name> = name.namespace().parse().ok();
                    UnreservedId::try_from(name.basename().clone()).is_ok_and(|id| {
                        fragment
                            .0
                            .get(&ns_name)
                            .is_some_and(|ns| ns.entity_types.contains_key(&id))
                    })
                })
            });
        Some(Some(ObjectVersions {
            attributes: versioned_record
                .attributes
                .iter()
                .map(|(name, version)| {
                    let entity_type = referenced_name(&version.ty, &versioned_ns_name)
                        .and_then(|name| Name::try_from(name).ok())
                        .map(|name| name.to_string())
                        .ok_or_else(|| {
                            format!(
                                "a version of a Versioned<Kind> type should be an entity type, got {:?}",
                                version.ty
                            )
                        });
                    (name.to_string(), entity_type)
                })
                .collect(),
            has_metadata: versioned_record.attributes.contains_key("metadata"),
            versions_are_entities,
        }))
    };
    Some(ResourceType {
        entity_type: Name::unqualified_name(id.clone())
            .qualify_with_name(ns_name.as_ref())
            .to_string(),
        has_namespace: record.attributes.contains_key("namespace"),
        has_namespace_metadata: record.attributes.contains_key("namespaceMetadata"),
        kind: get_kind_from_record(entity_type)
            .ok()
            .map(|kind| kind.to_string()),
        request: objects("request")?,
        stored: objects("stored")?,
    })
}

/// The record type Versioned<Kind> that the attribute attr ("request" or "stored") of a resource entity refers to,
/// and the namespace it is in. A subresource can refer to a type in another namespace: core::serviceaccounts_token
/// has "request"?: io::k8s::authentication::VersionedTokenRequest.
fn versioned_record<'a>(
    fragment: &'a Fragment<RawName>,
    resource_ns_name: &Option<Name>,
    record: &json_schema::RecordType<RawName>,
    attr: &str,
) -> Result<(Option<Name>, &'a json_schema::RecordType<RawName>), AuthorizerError> {
    let err = || {
        AuthorizerError::UnexpectedSchemaShape(format!(
            "attribute {attr} of a resource entity should refer to a common type Versioned<Kind>"
        ))
    };
    let name = referenced_name(
        &record.attributes.get(attr).ok_or_else(err)?.ty,
        resource_ns_name,
    )
    .ok_or_else(err)?;
    let ns_name: Option<Name> = match name.namespace().as_str() {
        "" => None,
        ns => Some(ns.parse().map_err(|_| err())?),
    };
    let basename = UnreservedId::try_from(name.basename().clone()).map_err(|_| err())?;
    let common_type = fragment
        .0
        .get(&ns_name)
        .and_then(|ns| ns.common_types.get(&CommonTypeId::new(basename).ok()?))
        .ok_or_else(err)?;
    Ok((ns_name, type_to_record(&common_type.ty)?))
}

/// The name a type reference in the schema points to, qualified with the namespace the reference is in.
pub(super) fn referenced_name(
    ty: &json_schema::Type<RawName>,
    ns_name: &Option<Name>,
) -> Option<InternalName> {
    match ty {
        json_schema::Type::CommonTypeRef { type_name, .. }
        | json_schema::Type::Type {
            ty: json_schema::TypeVariant::EntityOrCommon { type_name },
            ..
        } => Some(type_name.clone().qualify_with_name(ns_name.as_ref())),
        _ => None,
    }
}

fn entity_to_record(
    entity: &json_schema::EntityType<RawName>,
) -> Result<&json_schema::RecordType<RawName>, AuthorizerError> {
    match &entity.kind {
        json_schema::EntityTypeKind::Standard(standard_type) => {
            type_to_record(&standard_type.shape.0)
        }
        _ => Err(AuthorizerError::UnexpectedSchemaShape(format!(
            "Expected record type, got {entity:?}"
        ))),
    }
}

fn type_to_record(
    ty: &json_schema::Type<RawName>,
) -> Result<&json_schema::RecordType<RawName>, AuthorizerError> {
    match ty {
        json_schema::Type::Type { ty, .. } => match ty {
            json_schema::TypeVariant::Record(record) => Ok(record),
            _ => Err(AuthorizerError::UnexpectedSchemaShape(format!(
                "Expected record type, got {ty:?}"
            ))),
        },
        _ => Err(AuthorizerError::UnexpectedSchemaShape(format!(
            "Expected record type, got {ty:?}"
        ))),
    }
}

fn get_kind_from_record(
    record: &json_schema::EntityType<RawName>,
) -> Result<SmolStr, AuthorizerError> {
    record
        .annotations
        .0
        .get(&"kind".parse().unwrap())
        .into_iter()
        .flatten()
        .map(|a| a.val.clone())
        .next()
        .ok_or_else(|| {
            AuthorizerError::UnexpectedSchemaShape(
                "schema should have kind annotation registered at GVR resource entity".to_string(),
            )
        })
}

#[cfg(test)]
mod tests {
    use super::super::{Schema, SchemaFormat};

    fn schema(namespaces: &str) -> Schema {
        let text = format!(
            r#"namespace k8s {{
  entity User = {{ "username": String }};
  action "get" appliesTo {{ principal: [User], resource: [core::configmaps, core::configmaps_status, core::serviceaccounts_token, apps::deployments, io::k8s::authorization::rbac::roles], context: {{}} }};
  action "create" appliesTo {{ principal: [User], resource: [core::configmaps], context: {{}} }};
}}
{namespaces}"#
        );
        Schema::parse(&text, SchemaFormat::Cedar).unwrap()
    }

    const NAMESPACES: &str = r#"@apiGroup("")
namespace core {
  entity configmaps = { "apiGroup": String };
  entity configmaps_status = { "apiGroup": String };
  entity serviceaccounts_token = { "apiGroup": String };
  entity V1ConfigMap = { "x": String };
}
@apiGroup("apps")
namespace apps {
  entity deployments = { "apiGroup": String };
}
@apiGroup("rbac.authorization.k8s.io")
namespace io::k8s::authorization::rbac {
  entity roles = { "apiGroup": String };
}"#;

    fn entity_type(
        schema: &Schema,
        action: &str,
        group: &str,
        resource: &str,
        sub: &str,
    ) -> Option<String> {
        schema
            .typed_resource(action, group, resource, sub)
            .map(|t| t.entity_type)
    }

    /// The group is the `@apiGroup` of the namespace; the resource and the subresource are the entity type's name.
    #[test]
    fn the_names_give_the_resource_types() {
        let schema = schema(NAMESPACES);
        for (group, resource, sub, want) in [
            ("", "configmaps", "", "core::configmaps"),
            ("", "configmaps", "status", "core::configmaps_status"),
            (
                "",
                "serviceaccounts",
                "token",
                "core::serviceaccounts_token",
            ),
            ("apps", "deployments", "", "apps::deployments"),
            (
                "rbac.authorization.k8s.io",
                "roles",
                "",
                "io::k8s::authorization::rbac::roles",
            ),
        ] {
            assert_eq!(
                entity_type(&schema, "get", group, resource, sub).as_deref(),
                Some(want),
                "{group} {resource} {sub}"
            );
        }
    }

    /// A request names no type the schema does not have, nor one an action does not apply to, and a name that is no
    /// entity type name (a hyphen in the plural) is looked up as any other: it has no type.
    #[test]
    fn other_requests_have_no_type() {
        let schema = schema(NAMESPACES);
        for (action, group, resource, sub) in [
            ("get", "", "pods", ""),
            ("get", "", "configmaps", "scale"),
            ("get", "apps", "configmaps", ""),
            ("get", "", "foo-bars", ""),
            ("get", "", "configmaps", "foo-bar"),
            ("get", "", "V1ConfigMap", ""),
            // a plural that is a Cedar keyword is no entity type name
            ("get", "", "if", ""),
            ("get", "", "in", ""),
            ("create", "", "configmaps", "status"),
            ("create", "apps", "deployments", ""),
        ] {
            assert_eq!(
                entity_type(&schema, action, group, resource, sub),
                None,
                "{action} {group} {resource} {sub}"
            );
        }
        assert_eq!(
            entity_type(&schema, "create", "", "configmaps", "").as_deref(),
            Some("core::configmaps")
        );
    }

    /// Two namespaces with the same `@apiGroup`: the first in the order of the schema is the group's, as the lookup
    /// per request read it before.
    #[test]
    fn the_first_namespace_of_a_group_is_read() {
        let schema = Schema::parse(
            r#"namespace k8s {
  entity User = { "username": String };
  action "get" appliesTo { principal: [User], resource: [core::configmaps, zzz::secrets], context: {} };
}
@apiGroup("")
namespace core {
  entity configmaps = { "apiGroup": String };
}
@apiGroup("")
namespace zzz {
  entity secrets = { "apiGroup": String };
}"#,
            SchemaFormat::Cedar,
        )
        .unwrap();
        assert_eq!(
            entity_type(&schema, "get", "", "configmaps", "").as_deref(),
            Some("core::configmaps")
        );
        assert_eq!(entity_type(&schema, "get", "", "secrets", ""), None);
    }

    /// A type whose objects are not entity types (connect options: a version that is a record type) is typed, with
    /// objects whose versions are not entities: the typed entity is built without them. A type beside it whose
    /// versions are entity types has objects whose versions are entities.
    #[test]
    fn a_type_whose_versions_are_records_is_typed_without_entity_versions() {
        let schema = Schema::parse(
            r#"namespace k8s {
  entity User = { "username": String };
  action "connect" appliesTo { principal: [User], resource: [core::pods_exec, core::pods_attach], context: {} };
}
@apiGroup("")
namespace core {
  type V1PodExecOptions = { "command"?: Set<String> };
  type VersionedPodExecOptions = { "apiVersion": String, "kind": String, "v1"?: V1PodExecOptions };
  entity V1PodAttachOptions = { "container"?: String };
  type VersionedPodAttachOptions = { "apiVersion": String, "kind": String, "v1"?: V1PodAttachOptions };
  entity pods_exec = { "apiGroup": String, "request"?: VersionedPodExecOptions };
  entity pods_attach = { "apiGroup": String, "request"?: VersionedPodAttachOptions };
}"#,
            SchemaFormat::Cedar,
        )
        .unwrap();
        let request = |subresource: &str| {
            let ty = schema
                .typed_resource("connect", "", "pods", subresource)
                .unwrap();
            (ty.entity_type, ty.request.map(|r| r.versions_are_entities))
        };
        assert_eq!(
            request("exec"),
            ("core::pods_exec".to_string(), Some(false))
        );
        assert_eq!(
            request("attach"),
            ("core::pods_attach".to_string(), Some(true))
        );
    }

    /// A name with an empty part (`pods_`) is no resource: it does not take the place of `pods`.
    #[test]
    fn a_name_with_an_empty_part_is_skipped() {
        let schema = Schema::parse(
            r#"namespace k8s {
  entity User = { "username": String };
  action "get" appliesTo { principal: [User], resource: [core::pods, core::pods_], context: {} };
}
@apiGroup("")
namespace core {
  entity pods = { "apiGroup": String };
  entity pods_ = { "apiGroup": String };
}"#,
            SchemaFormat::Cedar,
        )
        .unwrap();
        assert_eq!(
            entity_type(&schema, "get", "", "pods", "").as_deref(),
            Some("core::pods")
        );
    }
}
