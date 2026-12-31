//! What the schema says about the resource of a request, as data: the engine builds the request from it and names
//! no Cedar type.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use cedar_policy_core::ast::{self, Annotation, AnyId, InternalName, Name, UnreservedId};
use cedar_policy_core::validator::json_schema::{self, CommonTypeId, NamespaceDefinition};
use cedar_policy_core::validator::{RawName, ValidatorSchema};
use smol_str::SmolStr;

use super::schema::{ActionCapability, K8S_NONRESOURCE_NS, K8S_NS};
use super::Schema;
use crate::k8s_authorizer::AuthorizerError;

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

    /// The typed resource of `api_group` and `resource` (`resource/subresource` for a subresource) that `action`
    /// applies to, if the schema has one. A typed entity the action does not apply to (in the schema, get on
    /// pods/log is connect, not get), or one whose versions are not entity types, is none: such a request is
    /// authorized as the untyped `k8s::Resource`.
    pub fn typed_resource(
        &self,
        action: &str,
        api_group: &str,
        resource: &str,
    ) -> Result<Option<ResourceType>, AuthorizerError> {
        let action_entity_uid: ast::EntityUID = format!(r#"k8s::Action::"{action}""#).parse()?;
        let Some((ns_name, _, id, entity_type)) = self
            .find_schema_entity_for_api_group_and_resource(api_group, resource)
            .filter(|(ns_name, _, id, _)| self.action_applies_to(&action_entity_uid, ns_name, id))
        else {
            return Ok(None);
        };
        let record = entity_to_record(entity_type)?;
        let objects = |attr: &str| -> Result<Option<ObjectVersions>, AuthorizerError> {
            if !record.attributes.contains_key(attr) {
                return Ok(None);
            }
            // An attribute that does not refer to a Versioned<Kind> record has no versions that are entities: the
            // object is not built, as for connect options, and an action without that object never reads it.
            let Ok((versioned_ns_name, versioned_record)) =
                self.versioned_record(ns_name, record, attr)
            else {
                return Ok(Some(ObjectVersions {
                    attributes: BTreeMap::new(),
                    has_metadata: false,
                    versions_are_entities: false,
                }));
            };
            Ok(Some(ObjectVersions {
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
                versions_are_entities: self.versions_are_entities(ns_name, record, attr),
            }))
        };
        Ok(Some(ResourceType {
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
        }))
    }

    /// The record type Versioned<Kind> that the attribute attr ("request" or "stored") of a resource entity
    /// refers to, and the namespace it is in. A subresource can refer to a type in another namespace:
    /// core::serviceaccounts_token has "request"?: io::k8s::authentication::VersionedTokenRequest.
    fn versioned_record<'a>(
        &'a self,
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
        let common_type = self
            .get_fragment()
            .0
            .get(&ns_name)
            .and_then(|ns| ns.common_types.get(&CommonTypeId::new(basename).ok()?))
            .ok_or_else(err)?;
        Ok((ns_name, type_to_record(&common_type.ty)?))
    }

    /// Whether the schema lets the action apply to the resource entity type ns_name::id.
    fn action_applies_to(
        &self,
        action_entity_uid: &ast::EntityUID,
        ns_name: &Option<Name>,
        id: &UnreservedId,
    ) -> bool {
        let validator_schema: &ValidatorSchema = self.as_ref();
        let ty = ast::EntityType::from(
            Name::unqualified_name(id.clone()).qualify_with_name(ns_name.as_ref()),
        );
        validator_schema
            .get_action_id(action_entity_uid)
            .is_some_and(|a| a.is_applicable_resource_type(&ty))
    }

    /// Whether each version of the type of the attribute attr ("request" or "stored") of a resource entity is an
    /// entity type, so that it can be left unknown. It is not for connect options: "v1"?: V1PodExecOptions is a
    /// record type; then the typed entity is built without that attribute.
    fn versions_are_entities(
        &self,
        ns_name: &Option<Name>,
        record: &json_schema::RecordType<RawName>,
        attr: &str,
    ) -> bool {
        let Ok((versioned_ns_name, versioned_record)) =
            self.versioned_record(ns_name, record, attr)
        else {
            return false;
        };
        versioned_record
            .attributes
            .iter()
            .filter(|(name, _)| !["apiVersion", "kind", "metadata"].contains(&name.as_str()))
            .all(|(_, version)| {
                referenced_name(&version.ty, &versioned_ns_name).is_some_and(|name| {
                    let ns_name: Option<Name> = name.namespace().parse().ok();
                    UnreservedId::try_from(name.basename().clone()).is_ok_and(|id| {
                        self.get_fragment()
                            .0
                            .get(&ns_name)
                            .is_some_and(|ns| ns.entity_types.contains_key(&id))
                    })
                })
            })
    }

    fn find_schema_entity_for_api_group_and_resource<'a>(
        &'a self,
        api_group: &str,
        resource: &str,
    ) -> Option<(
        &'a Option<Name>,
        &'a NamespaceDefinition<RawName>,
        UnreservedId,
        &'a json_schema::EntityType<RawName>,
    )> {
        let (ns_name, ns) = self.get_fragment().0.iter().find(|(_, entity)| {
            match entity.annotations.0.get(&API_GROUP_ANNOTATION) {
                Some(Some(Annotation { val, .. })) => val.as_str() == api_group,
                _ => false,
            }
        })?;

        // TODO: If unwrap is used, at least replace them all with an expect.
        let resource_cedar_compatible_name =
            resource.replace("/", "_").parse::<UnreservedId>().unwrap();
        ns.entity_types
            .get(&resource_cedar_compatible_name)
            .map(|entity_type| (ns_name, ns, resource_cedar_compatible_name, entity_type))
    }
}

/// The name a type reference in the schema points to, qualified with the namespace the reference is in.
fn referenced_name(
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
