//! What the engine knows of a request, as data: the principal and the resource entity with their attributes, where
//! each attribute is a value or a marker for what is not known. The Cedar adapter turns it into what Cedar evaluates.

use std::collections::{BTreeMap, BTreeSet};

/// The request: who asks, for which action, on which resource.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PartialInput {
    pub principal: EntityData,
    pub action: String,
    pub resource: EntityData,
}

/// One entity of the request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EntityData {
    /// The entity type, for example `k8s::User` or `core::pods`.
    pub entity_type: String,
    /// The attributes; none when nothing is known of the entity (a request for any user).
    pub attrs: Option<BTreeMap<String, Attr>>,
}

/// The value of an attribute. An attribute that is not set is not in the map (the marker "absent").
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Attr {
    String(String),
    StringSet(BTreeSet<String>),
    /// A map from a string to a list of strings, such as the `extra` of a user.
    StringSetMap(BTreeMap<String, Vec<String>>),
    Record(BTreeMap<String, Attr>),
    /// The marker "unknown" for a string: the request names a wildcard (any name, any namespace).
    UnknownString,
    /// The marker "unknown" for an object of this entity type: the object of a write, the stored object, the
    /// metadata of the namespace.
    UnknownEntity(String),
    /// Like [`Attr::UnknownEntity`], for an attribute that may also be absent: a typed version of an object of a
    /// request in any version (`*`), the object of a write or the stored object, which the object may or may not
    /// be in.
    MaybeUnknownEntity(String),
    /// A Kubernetes object, as JSON, where the schema declares its type: the object of a write in a conditions
    /// review.
    Object(serde_json::Value),
}

impl EntityData {
    /// An entity with these attributes.
    pub fn new(entity_type: &str, attrs: impl IntoIterator<Item = (&'static str, Attr)>) -> Self {
        Self {
            entity_type: entity_type.to_string(),
            attrs: Some(
                attrs
                    .into_iter()
                    .map(|(key, value)| (key.to_string(), value))
                    .collect(),
            ),
        }
    }

    /// An entity of which nothing is known.
    pub fn unknown_attrs(entity_type: &str) -> Self {
        Self {
            entity_type: entity_type.to_string(),
            attrs: None,
        }
    }

    /// Sets an attribute; `None` leaves it absent.
    pub fn set(&mut self, key: &str, value: impl Into<Option<Attr>>) {
        if let Some(value) = value.into() {
            self.attrs
                .get_or_insert_with(BTreeMap::new)
                .insert(key.to_string(), value);
        }
    }
}

impl Attr {
    /// A string that is known, or the marker "unknown" when it is not.
    pub fn string_or_unknown(value: Option<String>) -> Self {
        value.map_or(Attr::UnknownString, Attr::String)
    }
}
