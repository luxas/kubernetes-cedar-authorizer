//! The requests of Kubernetes authorization, as the authorizer sees them, and the entity builder for
//! Kubernetes write requests: attributes to a partial request, admission data to a concrete request.
//!
//! What the authorizer needs of the builder: for a real request, the concrete request and entities built
//! from the admission data, with the action of the verb, are valid for the schema and agree with the
//! partial ones built from the attributes (`cedar_adapter::consistent`). `tests/kubernetes_shapes.rs`
//! checks that on the shape corpus.
//!
//! What is known when:
//!
//! | attribute of the resource entity | create | update, patch | delete | deletecollection |
//! |---|---|---|---|---|
//! | `apiGroup`, `resource`, `subresource`, `namespace` | value | value | value | value |
//! | `name` | unknown without a subresource, else value | value | value | unknown |
//! | `request` (new object) | present | present | absent | absent |
//! | `stored` (old object) | absent | unknown | unknown | unknown |
//!
//! `unsafe-delete-ignore-read-errors` is like `delete` (no `request`, `stored` unknown); `impersonate`
//! has the name only. `request` and `stored` are records with one optional attribute per API version;
//! at admission the object is put under the version of `requestKind`.
//!
//! The principal's `extra` is a record whose keys the schema declares. In a partial request Cedar
//! treats a record as open, so `principal.extra has k` stays unknown for a key the user lacks; the
//! builder therefore marks each declared key the user lacks as absent.

use crate::authorizer::{EntityBuilder, ToPartial};
use crate::cedar_adapter::{AdapterError, ConcreteInput, PartialInput, Schema, Uid};
use crate::object_converter::{SchemaType, SchemaTypes};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

pub use crate::facade::KubernetesAuthorizer;

/// The principal type of `system:anonymous`, if the schema declares it (the generator does).
pub const UNAUTHENTICATED_USER: &str = "k8s::UnauthenticatedUser";

/// The id of the resource entity of every request: one fixed reserved id per resource type, never a
/// valid Kubernetes name. Policies cannot name it.
pub const RESERVED_RESOURCE_ID: &str = "@conditional-request";

/// The entity type of actions; the action id is the verb.
pub const ACTION_ENTITY_TYPE: &str = "k8s::Action";

/// The attributes of the per-version record of `request` and `stored` that are not versions: the
/// schema generator puts the object's `apiVersion`, `kind` and `metadata` beside the versions.
const OBJECT_ATTRIBUTES: [&str; 3] = ["apiVersion", "kind", "metadata"];

/// The verbs the builder handles: the write verbs, `unsafe-delete-ignore-read-errors` (the API server
/// asks the unconditional authorizer for it before it deletes an object it cannot read) and
/// `impersonate`. Both of the latter carry only attributes, no object. Every other verb is out of scope.
pub const WRITE_VERBS: [&str; 7] = [
    "create",
    "update",
    "patch",
    "delete",
    "deletecollection",
    "unsafe-delete-ignore-read-errors",
    "impersonate",
];

/// The verbs of a read: `get`, `list`, `watch`. The authorization filter does not classify them conditional
/// (`conditionalRequestClassifier`, `config.go:299-326`): they are authorized with `Authorize`, and no
/// enforcement point evaluates conditions for them, so their decision is unconditional.
pub const READ_VERBS: [&str; 3] = ["get", "list", "watch"];

/// One requirement of a field or label selector, as the SubjectAccessReview carries it
/// (`metav1.FieldSelectorRequirement`, `metav1.LabelSelectorRequirement`): the operator is `In`, `NotIn`,
/// `Exists` or `DoesNotExist`.
#[derive(Debug, Clone, PartialEq)]
pub struct SelectorRequirement {
    pub key: String,
    pub operator: String,
    pub values: Vec<String>,
}

/// Go `user.Info`, as far as policies see it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct UserInfo {
    pub username: String,
    pub uid: String,
    pub groups: Vec<String>,
    /// Go `user.Info.GetExtra`: SubjectAccessReview `spec.extra`, AdmissionRequest `userInfo.extra`.
    pub extra: BTreeMap<String, Vec<String>>,
}

/// Go `authorizer.Attributes` of a resource request.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Attributes {
    pub user: UserInfo,
    pub verb: String,
    pub api_group: String,
    pub resource: String,
    pub subresource: String,
    pub name: String,
    pub namespace: String,
    /// SubjectAccessReview `resourceAttributes.version`: the API version of the request, the version the
    /// objects of a read are shown to policies in.
    pub api_version: String,
    /// The requirements of the field and label selectors of a `list` or `watch` (AND'd). Requirements
    /// the webhook client could not express were already dropped there, since selectors only narrow.
    pub field_selector: Vec<SelectorRequirement>,
    pub label_selector: Vec<SelectorRequirement>,
}

/// What an `AuthorizationConditionsReview` carries: the fields of the `AdmissionRequest` the authorizer
/// reads. It has the admission operation, not the verb.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ConditionsData {
    pub user_info: UserInfo,
    /// `requestKind`: the group and version `object` and `oldObject` are in.
    pub request_kind_group: String,
    pub request_kind_version: String,
    /// `requestResource` and `requestSubResource`: what the request was made against.
    pub request_resource_group: String,
    pub request_resource: String,
    pub request_sub_resource: String,
    pub name: String,
    pub namespace: String,
    pub operation: String,
    /// `object`, JSON null if there is none.
    pub object: Value,
    /// `oldObject`, JSON null if there is none.
    pub old_object: Value,
}

/// Which resources the schema describes, and with which entity type.
#[derive(Debug, Clone, PartialEq)]
pub struct ResourceType {
    pub api_group: String,
    pub resource: String,
    pub subresource: String,
    /// Fully qualified entity type name, such as `core::configmaps`.
    pub entity_type: String,
}

/// The entity builder for Kubernetes write requests.
pub struct KubernetesEntityBuilder {
    schema: Schema,
    schema_types: SchemaTypes,
    resource_types: Vec<ResourceType>,
}

/// The principal of a user: entity type from the username prefix, id from the uid or, if there is
/// none, a digest of the username (deterministic, the same in both phases). The
/// attributes are `username`, `groups`, `uid` (if there is one) and `extra`, and for a service account
/// `serviceAccountNamespace` and `serviceAccountName`, for a node `nodeName`.
struct Principal {
    uid: Uid,
    attributes: Value,
    /// The child entities of the attributes: an `extra` map, a namespace.
    entities: Vec<Value>,
}

impl KubernetesEntityBuilder {
    /// `extra` is converted to the type the schema gives the attribute, so keys the schema does not
    /// declare are dropped, as undeclared fields of an object are. An error if a value does not fit
    /// (the caller fails closed).
    fn principal_of(&self, user: &UserInfo) -> Result<Principal, AdapterError> {
        let id = if user.uid.is_empty() {
            Sha256::digest(user.username.as_bytes())
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect()
        } else {
            user.uid.clone()
        };
        let service_account = user
            .username
            .strip_prefix("system:serviceaccount:")
            .map(|rest| rest.split_once(':').unwrap_or(("", rest)));
        let node_name = user.username.strip_prefix("system:node:");
        let entity_type = if service_account.is_some() {
            "k8s::ServiceAccount"
        } else if node_name.is_some() {
            "k8s::Node"
        } else if user.username == "system:anonymous"
            && self.schema_types.entity_shape(UNAUTHENTICATED_USER).is_ok()
        {
            UNAUTHENTICATED_USER
        } else {
            "k8s::User"
        };
        let mut fields = serde_json::Map::new();
        let mut entities = Vec::new();
        let mut put = |name: &str, value: Value| -> Result<(), AdapterError> {
            if self.declares(entity_type, name)? {
                fields.insert(name.into(), value);
            }
            Ok(())
        };
        put("username", json!(user.username))?;
        put("groups", json!(user.groups))?;
        if !user.uid.is_empty() {
            put("uid", json!(user.uid))?;
        }
        if let Some((namespace, name)) = service_account {
            put("serviceAccountNamespace", json!(namespace))?;
            put("serviceAccountName", json!(name))?;
            put("name", json!(name))?;
        }
        if let Some(node_name) = node_name {
            put("nodeName", json!(node_name))?;
            put("name", json!(node_name))?;
        }
        if let Some((namespace, _)) = service_account {
            // the generator's shape: the service account's namespace as a `k8s::Namespace` entity
            match self
                .schema_types
                .attribute_type(entity_type, "namespace")
                .map_err(|error| AdapterError(error.0))?
            {
                Some(SchemaType::Entity(namespace_type)) => {
                    fields.insert(
                        "namespace".into(),
                        self.namespace_entity(&namespace_type, namespace, &mut entities)?,
                    );
                }
                Some(_) => {
                    fields.insert("namespace".into(), json!(namespace));
                }
                None => {}
            }
        }
        let extra_type = self
            .schema_types
            .attribute_type(entity_type, "extra")
            .map_err(|error| AdapterError(error.0))?;
        if let Some(extra_type) = extra_type {
            let extra: serde_json::Map<String, Value> = user
                .extra
                .iter()
                .map(|(key, values)| (key.clone(), json!(values)))
                .collect();
            let mut dropped = Vec::new();
            let converted = self
                .schema_types
                .convert_with_entities(
                    &extra_type,
                    &Value::Object(extra),
                    "extra",
                    &mut dropped,
                    &mut entities,
                )
                .map_err(|error| AdapterError(error.0))?;
            if let Some(converted) = converted {
                fields.insert("extra".into(), converted);
            }
        }
        Ok(Principal {
            uid: Uid::new(entity_type, &id),
            attributes: Value::Object(fields),
            entities,
        })
    }

    /// The entity of a namespace: its id is the namespace name, and its only attribute `name`.
    fn namespace_entity(
        &self,
        namespace_type: &str,
        namespace: &str,
        entities: &mut Vec<Value>,
    ) -> Result<Value, AdapterError> {
        let mut attributes = serde_json::Map::new();
        if self.declares(namespace_type, "name")? {
            attributes.insert("name".into(), json!(namespace));
        }
        let uid = Uid::new(namespace_type, namespace);
        let namespace_entity = entity(&uid, Value::Object(attributes));
        if !entities.contains(&namespace_entity) {
            entities.push(namespace_entity);
        }
        Ok(json!({"__entity": {"type": namespace_type, "id": namespace}}))
    }
}

impl KubernetesEntityBuilder {
    /// In a partial request Cedar treats a record as open, so without a marker `principal.extra has k` is
    /// unknown for a declared key `k` that the user lacks. Each such key is marked absent. Only in the
    /// partial request: in the concrete one the record is closed.
    fn mark_absent_extra_keys(
        &self,
        principal: &mut Principal,
        user: &UserInfo,
    ) -> Result<(), AdapterError> {
        let extra_type = self
            .schema_types
            .attribute_type(&principal.uid.entity_type, "extra")
            .map_err(|error| AdapterError(error.0))?;
        let Some(SchemaType::Record {
            attributes: keys, ..
        }) = extra_type
        else {
            return Ok(());
        };
        let fields = principal.attributes.as_object_mut().expect("an object");
        let extra = fields.entry("extra").or_insert_with(|| json!({}));
        let extra = extra
            .as_object_mut()
            .ok_or_else(|| AdapterError("extra: not a record".into()))?;
        for (key, _, _) in &keys {
            if !user.extra.contains_key(key) {
                extra.insert(key.clone(), partial_marker("absent"));
            }
        }
        Ok(())
    }
}

fn entity(uid: &Uid, attributes: Value) -> Value {
    json!({"uid": {"type": uid.entity_type, "id": uid.id}, "attrs": attributes, "parents": []})
}

/// A `namespace` of an entity type may declare only `name`: neither review carries the namespace object.
fn check_namespace_type(schema_types: &SchemaTypes, entity_type: &str) -> Result<(), AdapterError> {
    if let Some(SchemaType::Entity(namespace_type)) = schema_types
        .attribute_type(entity_type, "namespace")
        .map_err(|error| AdapterError(format!("{entity_type}: {error}")))?
    {
        let only_name = match schema_types.entity_shape(&namespace_type) {
            Ok(SchemaType::Record { attributes, .. }) => attributes
                .iter()
                .all(|(name, t, _)| name == "name" && *t == SchemaType::String),
            _ => false,
        };
        if !only_name {
            return Err(AdapterError(format!(
                "{entity_type}: the namespace type {namespace_type} may declare only name: String; the authorizer is not shown the namespace object"
            )));
        }
    }
    Ok(())
}

fn partial_marker(state: &str) -> Value {
    json!({"__extn": {"fn": "partial", "arg": state}})
}

impl KubernetesEntityBuilder {
    /// `cedarschema_text` is the schema in Cedar schema syntax; `resource_types` says which resources
    /// it describes.
    ///
    /// An error if the shape of the entity type of a resource, or of an entity type it reaches, cannot
    /// be resolved (an extension-typed attribute, an unknown type, an entity type with tags and other
    /// attributes): the converter could not show the object to policies, and a `forbid` about the
    /// object would silently never apply.
    pub fn new(
        cedarschema_text: &str,
        resource_types: Vec<ResourceType>,
    ) -> Result<KubernetesEntityBuilder, AdapterError> {
        let schema_types = SchemaTypes::from_schema_json(&Schema::to_json(cedarschema_text)?);
        // the principal types the builder fills: what they reach must be fillable, as for resources
        for principal_type in [
            "k8s::User",
            "k8s::ServiceAccount",
            "k8s::Node",
            UNAUTHENTICATED_USER,
        ] {
            if let Ok(shape) = schema_types.entity_shape(principal_type) {
                schema_types
                    .check_reachable(&shape)
                    .map_err(|error| AdapterError(format!("{principal_type}: {error}")))?;
                check_namespace_type(&schema_types, principal_type)?;
            }
        }
        for resource_type in &resource_types {
            let shape = schema_types
                .entity_shape(&resource_type.entity_type)
                .and_then(|shape| schema_types.check_reachable(&shape).map(|()| shape))
                .map_err(|error| AdapterError(format!("{}: {error}", resource_type.entity_type)))?;
            // the namespace object is in neither the SubjectAccessReview nor the AdmissionRequest: a type
            // that declared it could not be filled, and a `has` guard on it would silently be false
            check_namespace_type(&schema_types, &resource_type.entity_type)?;
            if schema_types
                .attribute_type(&resource_type.entity_type, "namespaceMetadata")
                .map_err(|error| AdapterError(format!("{}: {error}", resource_type.entity_type)))?
                .is_some()
            {
                return Err(AdapterError(format!(
                    "{}: namespaceMetadata cannot be filled; the authorizer is not shown the namespace object",
                    resource_type.entity_type
                )));
            }
            // `request` and `stored` must be optional: one of them is absent on every write
            // (see the table above), and a required one would be upgraded from `unknown` to `present`
            if let crate::object_converter::SchemaType::Record { attributes, .. } = shape {
                for (name, _, required) in attributes {
                    if required && (name == "request" || name == "stored") {
                        return Err(AdapterError(format!(
                            "{}: {name} must be optional",
                            resource_type.entity_type
                        )));
                    }
                }
            }
        }
        Ok(KubernetesEntityBuilder {
            schema: Schema::parse(cedarschema_text)?,
            schema_types,
            resource_types,
        })
    }

    fn entity_type_of(&self, api_group: &str, resource: &str, subresource: &str) -> Option<&str> {
        self.resource_types
            .iter()
            .find(|t| {
                t.api_group == api_group && t.resource == resource && t.subresource == subresource
            })
            .map(|t| t.entity_type.as_str())
    }

    fn declares(&self, entity_type: &str, attribute: &str) -> Result<bool, AdapterError> {
        match self.schema_types.attribute_type(entity_type, attribute) {
            Ok(schema_type) => Ok(schema_type.is_some()),
            Err(error) => Err(AdapterError(error.0)),
        }
    }

    /// Whether the entity type declares `attribute` as required.
    fn requires(&self, entity_type: &str, attribute: &str) -> Result<bool, AdapterError> {
        match self.schema_types.entity_shape(entity_type) {
            Ok(SchemaType::Record { attributes, .. }) => Ok(attributes
                .iter()
                .any(|(name, _, required)| name == attribute && *required)),
            Ok(_) => Ok(false),
            Err(error) => Err(AdapterError(error.0)),
        }
    }

    /// The attributes of the resource entity that come from the request line, each only if the entity
    /// type declares it: `apiGroup`, `resource`, `subresource`, `resourceCombined` (`resource` or
    /// `resource/subresource`, the generator's shape) and `namespace`. A `namespace` of an entity type
    /// is that entity, with the namespace name as its id (so that a policy can name it, as in
    /// `resource.namespace == k8s::Namespace::"kube-system"`), added to `entities`. Without a namespace a
    /// required `namespace` is unknown in the partial request and missing in the concrete one, which
    /// does not build.
    #[allow(clippy::too_many_arguments)]
    fn resource_attributes(
        &self,
        entity_type: &str,
        api_group: &str,
        resource: &str,
        subresource: &str,
        namespace: &str,
        partial: bool,
        read: bool,
        entities: &mut Vec<Value>,
    ) -> Result<Value, AdapterError> {
        let mut fields = serde_json::Map::new();
        if self.declares(entity_type, "apiGroup")? {
            fields.insert("apiGroup".into(), json!(api_group));
        }
        if self.declares(entity_type, "resource")? {
            fields.insert("resource".into(), json!(resource));
        }
        if !subresource.is_empty() && self.declares(entity_type, "subresource")? {
            fields.insert("subresource".into(), json!(subresource));
        }
        if self.declares(entity_type, "resourceCombined")? {
            let combined = if subresource.is_empty() {
                resource.to_string()
            } else {
                format!("{resource}/{subresource}")
            };
            fields.insert("resourceCombined".into(), json!(combined));
        }
        let namespace_type = self
            .schema_types
            .attribute_type(entity_type, "namespace")
            .map_err(|error| AdapterError(error.0))?;
        if !namespace.is_empty() {
            match namespace_type {
                Some(SchemaType::Entity(namespace_type)) => {
                    fields.insert(
                        "namespace".into(),
                        self.namespace_entity(&namespace_type, namespace, entities)?,
                    );
                }
                // a cluster-scoped type declares no namespace: the request does not build (a Deny)
                _ => {
                    fields.insert("namespace".into(), json!(namespace));
                }
            }
        } else if partial
            && (self.requires(entity_type, "namespace")?
                || (read && self.declares(entity_type, "namespace")?))
        {
            // for a read, namespace "" means ALL namespaces (SubjectAccessReview `namespace`): unknown, not absent. At the
            // pinned Cedar rev a missing optional attribute of a partial entity is kept open by partial evaluation anyway
            // (crates/symcc/tests/selection.rs pins that); the marker states the meaning and does not depend on it.
            // A type the schema gives no `namespace` is cluster-scoped: its namespace is absent. A request that names a
            // namespace for such a type does not build (the schema refuses the attribute), which is a Deny.
            fields.insert("namespace".into(), partial_marker("unknown"));
        }
        Ok(Value::Object(fields))
    }

    fn build_partial(
        &self,
        attributes: &Attributes,
        entity_type: &str,
    ) -> Result<PartialInput, AdapterError> {
        let mut principal = self.principal_of(&attributes.user)?;
        self.mark_absent_extra_keys(&mut principal, &attributes.user)?;
        let verb = attributes.verb.as_str();
        let name_known = match verb {
            // the name of a create without a subresource is in the body, which is not known yet
            "create" => !attributes.subresource.is_empty() && !attributes.name.is_empty(),
            "deletecollection" => false,
            _ => !attributes.name.is_empty(),
        };
        let writes_object = matches!(verb, "create" | "update" | "patch");
        let mut entities = vec![];
        let mut resource = self.resource_attributes(
            entity_type,
            &attributes.api_group,
            &attributes.resource,
            &attributes.subresource,
            &attributes.namespace,
            true,
            READ_VERBS.contains(&verb),
            &mut entities,
        )?;
        let fields = resource.as_object_mut().expect("an object");
        if self.declares(entity_type, "name")? {
            fields.insert(
                "name".into(),
                if name_known {
                    json!(attributes.name)
                } else {
                    partial_marker("unknown")
                },
            );
        }
        if self.declares(entity_type, "request")? {
            fields.insert(
                "request".into(),
                partial_marker(if writes_object { "present" } else { "absent" }),
            );
        }
        if self.declares(entity_type, "stored")? {
            fields.insert(
                "stored".into(),
                partial_marker(if verb == "create" {
                    "absent"
                } else {
                    "unknown"
                }),
            );
        }
        let resource_uid = Uid::new(entity_type, RESERVED_RESOURCE_ID);
        for child in principal.entities {
            if !entities.contains(&child) {
                entities.push(child);
            }
        }
        entities.push(entity(&principal.uid, principal.attributes));
        entities.push(entity(&resource_uid, resource));
        PartialInput::new(
            &self.schema,
            &principal.uid,
            &Uid::new(ACTION_ENTITY_TYPE, verb),
            &resource_uid,
            Value::Array(entities),
        )
    }

    fn build_concrete(&self, data: &ConditionsData) -> Result<ConcreteInput, AdapterError> {
        let entity_type = self
            .entity_type_of(
                &data.request_resource_group,
                &data.request_resource,
                &data.request_sub_resource,
            )
            .ok_or_else(|| AdapterError("the resource is out of scope".into()))?;
        let principal = self.principal_of(&data.user_info)?;
        let mut children = Vec::new();
        let mut resource = self.resource_attributes(
            entity_type,
            &data.request_resource_group,
            &data.request_resource,
            &data.request_sub_resource,
            &data.namespace,
            false,
            false,
            &mut children,
        )?;
        let fields = resource.as_object_mut().expect("an object");
        // a create's name is unknown at authorization; at admission it is the object's (`create.go:152-154`
        // fills the request's from `metadata.name`; with `generateName` the request's name, and for a
        // Namespace its namespace, `create.go:155-157`, stay empty: the name is set at `store.go:619`)
        // and the name of a deletecollection is empty in the admission request of each object it deletes
        // (`AdmissionToValidateObjectDeleteFunc` keeps the static attributes): it is the stored object's
        let name = if data.operation == "CREATE" && data.request_sub_resource.is_empty() {
            data.object["metadata"]["name"].as_str().unwrap_or("")
        } else if data.operation == "DELETE"
            && data.name.is_empty()
            && data.request_sub_resource.is_empty()
        {
            data.old_object["metadata"]["name"].as_str().unwrap_or("")
        } else {
            data.name.as_str()
        };
        // a required `name` (the generator's shape) is `""` when the request has none, as the
        // SubjectAccessReview shows it; an optional one is absent
        if !name.is_empty() || self.requires(entity_type, "name")? {
            fields.insert("name".into(), json!(name));
        }
        // `object` and `oldObject` are in the request version (`requestKind`), not the storage version
        let api_version = if data.request_kind_group.is_empty() {
            data.request_kind_version.clone()
        } else {
            format!("{}/{}", data.request_kind_group, data.request_kind_version)
        };
        for (object, attribute) in [(&data.object, "request"), (&data.old_object, "stored")] {
            if object.is_null() {
                continue;
            }
            if object["apiVersion"].as_str() != Some(api_version.as_str()) {
                return Err(AdapterError(format!(
                    "{attribute}: apiVersion is not {api_version}"
                )));
            }
            // an entity type that does not declare the attribute cannot show the object to policies
            let Some(schema_type) = self
                .schema_types
                .attribute_type(entity_type, attribute)
                .map_err(|error| AdapterError(error.0))?
            else {
                continue;
            };
            // the attribute is a record with one optional attribute per API version, and possibly
            // `apiVersion`, `kind` and `metadata` of the object beside them. The object goes under the
            // version of `requestKind`. In a version the schema does not declare it is shown without a
            // typed version (`has request.v1` is false) and with `apiVersion`, `kind` and `metadata`, as
            // in any version: the version alone never denies, as RBAC does not look at it either. An
            // empty `requestKind` version names no version: the data cannot be built.
            let version = data.request_kind_version.as_str();
            if version.is_empty() {
                return Err(AdapterError(format!(
                    "{attribute}: requestKind has no version"
                )));
            }
            let SchemaType::Record {
                attributes: versions,
                ..
            } = &schema_type
            else {
                return Err(AdapterError(format!(
                    "{attribute}: the schema type is not a record of versions"
                )));
            };
            let typed_version = versions
                .iter()
                .find(|(name, _, _)| name == version && !OBJECT_ATTRIBUTES.contains(&version));
            let mut dropped = Vec::new();
            let mut converted = serde_json::Map::new();
            for (name, attribute_type, _) in versions {
                if OBJECT_ATTRIBUTES.contains(&name.as_str()) {
                    if let Some(value) = self
                        .schema_types
                        .convert_with_entities(
                            attribute_type,
                            &object[name.as_str()],
                            &format!("{attribute}.{name}"),
                            &mut dropped,
                            &mut children,
                        )
                        .map_err(|error| AdapterError(error.0))?
                    {
                        converted.insert(name.clone(), value);
                    }
                }
            }
            if let Some((version_key, version_type, _)) = typed_version {
                if let Some(value) = self
                    .schema_types
                    .convert_with_entities(
                        version_type,
                        object,
                        attribute,
                        &mut dropped,
                        &mut children,
                    )
                    .map_err(|error| AdapterError(error.0))?
                {
                    converted.insert(version_key.clone(), value);
                }
            }
            fields.insert(attribute.to_string(), Value::Object(converted));
        }
        let resource_uid = Uid::new(entity_type, RESERVED_RESOURCE_ID);
        let mut entities = vec![
            entity(&principal.uid, principal.attributes),
            entity(&resource_uid, resource),
        ];
        for child in children.into_iter().chain(principal.entities) {
            if !entities.contains(&child) {
                entities.push(child);
            }
        }
        ConcreteInput::new(
            &self.schema,
            &principal.uid,
            &resource_uid,
            Value::Array(entities),
        )
    }
}

impl EntityBuilder for KubernetesEntityBuilder {
    type Attributes = Attributes;
    type ConditionsData = ConditionsData;

    /// Out of scope: a verb that is no write, or a resource the schema does not describe.
    fn to_partial(&self, attributes: &Attributes) -> ToPartial {
        if !WRITE_VERBS.contains(&attributes.verb.as_str())
            && !READ_VERBS.contains(&attributes.verb.as_str())
        {
            return ToPartial::OutOfScope;
        }
        let Some(entity_type) = self.entity_type_of(
            &attributes.api_group,
            &attributes.resource,
            &attributes.subresource,
        ) else {
            return ToPartial::OutOfScope;
        };
        // a read whose action the schema does not declare is out of scope (no opinion), not an error: a schema
        // written for writes only keeps answering reads as before
        if READ_VERBS.contains(&attributes.verb.as_str())
            && !self
                .schema
                .declares_action(&Uid::new(ACTION_ENTITY_TYPE, &attributes.verb))
        {
            return ToPartial::OutOfScope;
        }
        match self.build_partial(attributes, entity_type) {
            Ok(partial_input) => ToPartial::Built(partial_input),
            Err(error) => ToPartial::Failed(error.0),
        }
    }

    fn to_concrete(&self, conditions_data: &ConditionsData) -> Option<ConcreteInput> {
        self.build_concrete(conditions_data).ok()
    }

    fn is_read(&self, attributes: &Attributes) -> bool {
        READ_VERBS.contains(&attributes.verb.as_str())
    }

    fn selection(&self, attributes: &Attributes) -> Option<String> {
        let entity_type = self.entity_type_of(
            &attributes.api_group,
            &attributes.resource,
            &attributes.subresource,
        )?;
        Some(self.selection_policy(attributes, entity_type))
    }
}

/// A Cedar string literal. Cedar has no `\b`, `\f` or `\uXXXX`: control characters are `\u{..}`.
fn cedar_string(text: &str) -> String {
    let mut out = String::from("\"");
    for character in text.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 || c as u32 == 0x7f => {
                out.push_str(&format!("\\u{{{:x}}}", c as u32))
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn cedar_set(values: &[String]) -> String {
    format!(
        "[{}]",
        values
            .iter()
            .map(|value| cedar_string(value))
            .collect::<Vec<_>>()
            .join(", ")
    )
}

/// `base["a"]["b"]`.
fn cedar_path(base: &str, path: &[&str]) -> String {
    path.iter().fold(base.to_string(), |expression, name| {
        format!("{expression}[{}]", cedar_string(name))
    })
}

/// `base has "a" && base["a"] has "b" && ...`: every step of the path present.
fn cedar_present(base: &str, path: &[&str]) -> String {
    let mut clauses = Vec::new();
    let mut current = base.to_string();
    for name in path {
        clauses.push(format!("{current} has {}", cedar_string(name)));
        current = format!("{current}[{}]", cedar_string(name));
    }
    clauses.join(" && ")
}

/// The most label requirements, and the most field requirements, that `selection_policy` reads.
pub const MAX_SELECTOR_REQUIREMENTS: usize = 16;
/// The most values a requirement may have for `selection_policy` to read it.
pub const MAX_REQUIREMENT_VALUES: usize = 16;

impl KubernetesEntityBuilder {
    /// The **selection policy** of a read: a Cedar policy whose `when` clause holds for exactly
    /// the objects the request can return, over the version of the request: the object is present, its metadata name
    /// and namespace are those of the request (known) or of the resource (unknown, which is what ties a policy about
    /// `resource.namespace` to the object), and every requirement of the selectors that the schema can express holds.
    /// A requirement the schema cannot express (an undeclared field, a label key the labels record does not
    /// declare, an operator Go drops) is left out: selectors only narrow, so the policy then holds for more
    /// objects, and the answer is the answer for the broader read.
    ///
    /// The size of the policy is bounded: at most [`MAX_SELECTOR_REQUIREMENTS`] label requirements and as many
    /// field requirements are read (the first ones), and a requirement with more than
    /// [`MAX_REQUIREMENT_VALUES`] values is left out whole. Leaving a requirement out can only broaden the
    /// selection, because the selection is the conjunction of its clauses and a conjunction with a clause
    /// removed holds for every object the original holds for. The read is allowed only if every object of the
    /// selection is authorized and no forbid applies to any of them, so what holds for the broader selection
    /// holds for the narrower one: dropping makes an allow harder, never easier. A value of a requirement is
    /// never dropped alone, because `In` with fewer values would narrow the selection.
    pub fn selection_policy(&self, attributes: &Attributes, entity_type: &str) -> String {
        let resource = format!("{entity_type}::{}", cedar_string(RESERVED_RESOURCE_ID));
        let declared = |path: &[&str]| self.schema_types.path_type(entity_type, path);
        // an object is a record or, in the schema generator's shape, an entity
        let is_object = |t: Option<SchemaType>| {
            matches!(
                t,
                Some(SchemaType::Record { .. }) | Some(SchemaType::Entity(_))
            )
        };
        // a type the schema gives no `stored` (a subresource, a review) has no object to select: the selection is everything
        // of that type. Requiring `has "stored"` there would make it empty and every question about it vacuously true.
        if !matches!(declared(&["stored"]), Some(SchemaType::Record { .. })) {
            return "permit (principal, action, resource) when { true };".to_string();
        }
        let mut clauses: Vec<String> = vec![format!("{resource} has \"stored\"")];
        let version = attributes.api_version.as_str();
        let version_ok = !version.is_empty()
            && version != "*"
            && !OBJECT_ATTRIBUTES.contains(&version)
            && is_object(declared(&["stored", version]));
        if version_ok {
            clauses.push(format!(
                "{resource}[\"stored\"] has {}",
                cedar_string(version)
            ));
        }
        // the metadata: beside the versions in the generator's shape (any version), else in the object of the version
        let metadata_at: Option<Vec<&str>> = if is_object(declared(&["stored", "metadata"])) {
            Some(vec!["stored"])
        } else if version_ok && is_object(declared(&["stored", version, "metadata"])) {
            Some(vec!["stored", version])
        } else {
            None
        };
        // the field selectors on metadata.name and metadata.namespace select by the resource's own name and namespace,
        // which are those of the object: this is what ties a policy about `resource.name` or `resource.namespace` to the
        // objects of a read, also where the object's metadata does not declare them
        for requirement in attributes
            .field_selector
            .iter()
            .take(MAX_SELECTOR_REQUIREMENTS)
        {
            let attribute = match requirement.key.as_str() {
                "metadata.name" => "name",
                "metadata.namespace" => "namespace",
                _ => continue,
            };
            if requirement.values.len() > MAX_REQUIREMENT_VALUES {
                continue;
            }
            let resource_has = format!("{resource} has {}", cedar_string(attribute));
            let value = format!("{resource}[{}]", cedar_string(attribute));
            let listed: Vec<String> = requirement
                .values
                .iter()
                .filter(|value| !value.is_empty())
                .cloned()
                .collect();
            // `value` is one of the listed (non-empty) values
            // `members`: each is "value is one of the listed (non-empty) values" over one view of the value; In
            // needs all of them, NotIn none of them
            let members: Vec<String> = match declared(&[attribute]) {
                Some(SchemaType::String) => {
                    vec![format!("{}.contains({value})", cedar_set(&listed))]
                }
                // the namespace entity of the generator: its id is the namespace name, and so is its `name` where it
                // declares one; both hold for every object of the read, and a policy may compare either
                // (`resource.namespace == k8s::Namespace::"kube-system"`, `resource.namespace.name == "kube-system"`)
                Some(SchemaType::Entity(namespace_type)) => {
                    let uids: Vec<String> = listed
                        .iter()
                        .map(|value| format!("{namespace_type}::{}", cedar_string(value)))
                        .collect();
                    let mut members = vec![format!("[{}].contains({value})", uids.join(", "))];
                    if matches!(
                        self.schema_types
                            .path_type_of_entity(&namespace_type, &["name"]),
                        Some(SchemaType::String)
                    ) {
                        members.push(format!(
                            "{}.contains({value}[\"name\"])",
                            cedar_set(&listed)
                        ));
                    }
                    members
                }
                _ => continue,
            };
            let all_in = members.join(" && ");
            let none_in = members
                .iter()
                .map(|member| format!("!({member})"))
                .collect::<Vec<_>>()
                .join(" && ");
            let empty_listed = listed.len() < requirement.values.len();
            // an empty value stands for "no such attribute" (the field of a missing object is "", as in Go)
            match requirement.operator.as_str() {
                "In" if !requirement.values.is_empty() => clauses.push(if empty_listed {
                    format!("(({resource_has} && {all_in}) || !({resource_has}))")
                } else {
                    format!("({resource_has} && {all_in})")
                }),
                "NotIn" if !requirement.values.is_empty() => clauses.push(if empty_listed {
                    format!("({resource_has} && {none_in})")
                } else {
                    format!("(({resource_has} && {none_in}) || !({resource_has}))")
                }),
                _ => {}
            }
        }
        if let Some(base_path) = &metadata_at {
            let base = cedar_path(&resource, base_path);
            clauses.push(format!("{base} has \"metadata\""));
            let metadata = cedar_path(&base, &["metadata"]);
            let mut metadata_path = base_path.clone();
            metadata_path.push("metadata");
            let at = |rest: &[&str]| {
                let mut path = metadata_path.clone();
                path.extend_from_slice(rest);
                declared(&path)
            };
            // name and namespace of the object, where its metadata declares them, are those of the request (known) or
            // of the resource (unknown, which is what ties a policy about `resource.namespace` to the object)
            for (attribute, known) in [
                ("name", &attributes.name),
                ("namespace", &attributes.namespace),
            ] {
                if !matches!(at(&[attribute]), Some(SchemaType::String)) {
                    continue;
                }
                let object_has = format!("{metadata} has {}", cedar_string(attribute));
                let object_value = format!("{metadata}[{}]", cedar_string(attribute));
                let resource_has = format!("{resource} has {}", cedar_string(attribute));
                let resource_value = format!("{resource}[{}]", cedar_string(attribute));
                if known.is_empty()
                    && (attribute == "namespace" || READ_VERBS.contains(&attributes.verb.as_str()))
                    && matches!(declared(&[attribute]), Some(SchemaType::String))
                {
                    clauses.push(format!(
                        "(({resource_has} && {object_has} && {resource_value} == {object_value}) || (!({resource_has}) && !({object_has})))"
                    ));
                } else if !known.is_empty() {
                    clauses.push(format!(
                        "{object_has} && {object_value} == {}",
                        cedar_string(known)
                    ));
                }
            }
            // label requirements: over a labels record with declared keys, or over the labels map of the generator
            // (an entity whose tags are the labels)
            let labels = cedar_path(&metadata, &["labels"]);
            let label_form = match at(&["labels"]) {
                Some(SchemaType::Record {
                    attributes: keys, ..
                }) => Some((Some(keys), false)),
                Some(SchemaType::Entity(map_type))
                    if matches!(
                        self.schema_types.entity_tags(&map_type),
                        Ok(Some(SchemaType::String))
                    ) =>
                {
                    Some((None, true))
                }
                _ => None,
            };
            if let Some((keys, tagged)) = label_form {
                for requirement in attributes
                    .label_selector
                    .iter()
                    .take(MAX_SELECTOR_REQUIREMENTS)
                {
                    let declared_key = keys.as_ref().is_none_or(|keys| {
                        keys.iter().any(|(name, _, _)| name == &requirement.key)
                    });
                    if requirement.values.len() > MAX_REQUIREMENT_VALUES || !declared_key {
                        continue;
                    }
                    let key = cedar_string(&requirement.key);
                    let (has, value) = if tagged {
                        (
                            format!("{metadata} has \"labels\" && {labels}.hasTag({key})"),
                            format!("{labels}.getTag({key})"),
                        )
                    } else {
                        (
                            format!("{metadata} has \"labels\" && {labels} has {key}"),
                            format!("{labels}[{key}]"),
                        )
                    };
                    let values = cedar_set(&requirement.values);
                    match requirement.operator.as_str() {
                        "In" if !requirement.values.is_empty() => {
                            clauses.push(format!("({has} && {values}.contains({value}))"))
                        }
                        "NotIn" if !requirement.values.is_empty() => clauses.push(format!(
                            "(({has} && !({values}.contains({value}))) || !({has}))"
                        )),
                        "Exists" => clauses.push(format!("({has})")),
                        "DoesNotExist" => clauses.push(format!("(!({has}))")),
                        _ => {}
                    }
                }
            }
        }
        // field requirements: the field path below the object of the version; the field of a missing object is "" (Go).
        // The key is taken to be the JSON path of the object, as the schema generator names attributes (a built-in whose
        // field selector key differs from its JSON path, such as Event `source`, is not expressed: no declared String at
        // that path). metadata.name and metadata.namespace were read above.
        if version_ok {
            let object = cedar_path(&resource, &["stored", version]);
            for requirement in attributes
                .field_selector
                .iter()
                .take(MAX_SELECTOR_REQUIREMENTS)
            {
                let path: Vec<&str> = requirement.key.split('.').collect();
                let mut full_path = vec!["stored", version];
                full_path.extend(path.iter().copied());
                if requirement.values.len() > MAX_REQUIREMENT_VALUES
                    || path.iter().any(|part| part.is_empty())
                    || !matches!(declared(&full_path), Some(SchemaType::String))
                {
                    continue;
                }
                let has = cedar_present(&object, &path);
                let value = cedar_path(&object, &path);
                let values = cedar_set(&requirement.values);
                let empty_listed = requirement.values.iter().any(|value| value.is_empty());
                match requirement.operator.as_str() {
                    "In" if !requirement.values.is_empty() => clauses.push(if empty_listed {
                        format!("(({has} && {values}.contains({value})) || !({has}))")
                    } else {
                        format!("({has} && {values}.contains({value}))")
                    }),
                    "NotIn" if !requirement.values.is_empty() => clauses.push(if empty_listed {
                        format!("({has} && !({values}.contains({value})))")
                    } else {
                        format!("(({has} && !({values}.contains({value}))) || !({has}))")
                    }),
                    _ => {}
                }
            }
        }
        format!(
            "permit (principal, action, resource) when {{ {} }};",
            conjunction(&clauses)
        )
    }
}

/// `a && b && ...` as a balanced tree, `((a && b) && (c && d))`: Cedar and SymCC recurse over the tree, and a
/// chain as deep as the number of clauses overflows the stack of a thread long before the selector limits.
fn conjunction(clauses: &[String]) -> String {
    match clauses {
        [] => "true".to_string(),
        [clause] => clause.clone(),
        _ => {
            let (left, right) = clauses.split_at(clauses.len() / 2);
            format!("({}) && ({})", conjunction(left), conjunction(right))
        }
    }
}
