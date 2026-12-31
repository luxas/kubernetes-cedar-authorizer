//! The selection of a read: a Cedar expression over `resource` that holds for exactly the objects the request can
//! return, as far as the schema can say it. The read is allowed only if no forbid applies to an object of the
//! selection and some permit holds for each (`oracle.rs`).
//!
//! - The objects partial evaluation knew to exist (the stored object of a read) are there.
//! - The name and the namespace of the object's metadata are those of the request (known) or of the resource
//!   (unknown, which is what ties a policy about `resource.name` to the object), where the metadata declares them as
//!   strings. The namespace of a cluster-scoped request is not one (it is ignored).
//! - Every field and label requirement that the schema can express holds. A requirement it cannot express (an
//!   undeclared field, a label key the labels record does not declare, a field of a version `*` read) is left out:
//!   selectors only narrow, so the selection then holds for more objects, and the answer is the answer for the broader
//!   read.
//! - An absent field reads as "", as Go reads it (`fields.Set.Get`): `In [""]` selects the objects without the field
//!   and those whose field is present and "" (Kubernetes writes some selectable fields without `omitempty`, such as
//!   the `reportingComponent` of an Event).
//!
//! The size is bounded: at most [`MAX_LABEL_REQUIREMENTS`] label requirements and [`MAX_FIELD_REQUIREMENTS`] field
//! requirements are read (the first ones), a requirement with more than [`MAX_REQUIREMENT_VALUES`] values is left out
//! whole, and so is one that would pass [`MAX_TOTAL_VALUES`] over all requirements. Leaving
//! a requirement out only broadens the selection, so it makes an allow harder, never easier. A value of a requirement
//! is never dropped alone, because `In` with fewer values would narrow the selection. The clauses are joined as a
//! balanced tree, so that compiling the selection recurses only as deep as the logarithm of its size.

use std::collections::HashSet;

use cedar_policy_core::ast::{self, EntityType, EntityUID, Expr};
use cedar_policy_core::validator::types::{Attributes, EntityKind, Type};
use cedar_policy_core::validator::ValidatorSchema;
use itertools::Itertools;
use kca_core::k8s_authorizer::{
    EmptyWildcardStringSelector, Selector, SelectorPredicate, StarWildcardStringSelector,
};
use kca_core::selector::Selection;
use smol_str::SmolStr;

/// The most label requirements the selection reads. Each label key the solver must consider adds to its work: over 16
/// label requirements a question took up to 2 s, the time of a query.
pub const MAX_LABEL_REQUIREMENTS: usize = 8;
/// The most field requirements the selection reads.
pub const MAX_FIELD_REQUIREMENTS: usize = 16;
/// The most values a requirement may have for the selection to read it.
pub const MAX_REQUIREMENT_VALUES: usize = 16;
/// The most values of all requirements together that the selection reads, an `Exists` or `DoesNotExist` counting as
/// one: the label requirements first, then the field ones, each that would pass it left out whole. The solver's work
/// grows with the values and the requirements: on the generated schema with 23 forbids, the hardest selection within
/// these limits takes up to about 0.9 s in a release build, while 48 values took up to 1.65 s and 384 (the other
/// limits alone) up to 2 s, the time of a query (`tests/integration/selector_limits.rs` of the webhook).
pub const MAX_TOTAL_VALUES: usize = 32;

/// What a requirement counts against [`MAX_TOTAL_VALUES`].
fn values_of(requirement: &Selector) -> usize {
    match &requirement.op {
        SelectorPredicate::In(values) | SelectorPredicate::NotIn(values) => values.len().max(1),
        _ => 1,
    }
}

/// The type of an attribute, as far as the selection needs it.
enum Shape<'s> {
    String,
    /// A record, or an entity with attributes: its attributes, and the tags of the entity.
    Object(&'s Attributes, Option<&'s Type>),
    Other,
}

struct Types<'s> {
    schema: &'s ValidatorSchema,
}

impl<'s> Types<'s> {
    fn shape(&self, ty: &'s Type) -> Shape<'s> {
        match ty {
            Type::String => Shape::String,
            Type::Record { attrs, .. } => Shape::Object(attrs, None),
            Type::Entity(EntityKind::Entity(lub)) => match lub.get_single_entity() {
                Some(entity_type) => match self.schema.get_entity_type(entity_type) {
                    Some(declared) => Shape::Object(declared.attributes(), declared.tag_type()),
                    None => Shape::Other,
                },
                None => Shape::Other,
            },
            _ => Shape::Other,
        }
    }

    /// The shape at `path` below the entity type `of`.
    fn at(&self, of: &EntityType, path: &[&str]) -> Shape<'s> {
        let Some(declared) = self.schema.get_entity_type(of) else {
            return Shape::Other;
        };
        let mut shape = Shape::Object(declared.attributes(), declared.tag_type());
        for name in path {
            let Shape::Object(attrs, _) = shape else {
                return Shape::Other;
            };
            let Some(attr) = attrs.get_attr(name) else {
                return Shape::Other;
            };
            shape = self.shape(&attr.attr_type);
        }
        shape
    }
}

fn resource() -> Expr {
    Expr::var(ast::Var::Resource)
}

fn get(base: Expr, path: &[&str]) -> Expr {
    path.iter()
        .fold(base, |e, name| Expr::get_attr(e, SmolStr::new(name)))
}

/// `base has a && base.a has b && ...`: every step of the path present.
fn present(base: Expr, path: &[&str]) -> Expr {
    let mut clauses = Vec::new();
    let mut current = base;
    for name in path {
        clauses.push(Expr::has_attr(current.clone(), SmolStr::new(name)));
        current = Expr::get_attr(current, SmolStr::new(name));
    }
    and_all(clauses)
}

fn and_all(clauses: Vec<Expr>) -> Expr {
    clauses
        .into_iter()
        .reduce(Expr::and)
        .unwrap_or(Expr::val(true))
}

fn set(values: impl IntoIterator<Item = Expr>) -> Expr {
    Expr::set(values)
}

fn strings<'v>(values: impl IntoIterator<Item = &'v String>) -> Expr {
    set(values.into_iter().sorted().map(|v| Expr::val(v.as_str())))
}

/// `a && b && ...` as a balanced tree, `((a && b) && (c && d))`: Cedar and SymCC recurse over the tree, and a chain
/// as deep as the number of clauses overflows the stack of a thread long before the selector limits.
fn conjunction(clauses: &[Expr]) -> Expr {
    match clauses {
        [] => Expr::val(true),
        [clause] => clause.clone(),
        _ => {
            let (left, right) = clauses.split_at(clauses.len() / 2);
            Expr::and(conjunction(left), conjunction(right))
        }
    }
}

/// A requirement of a selector, with its values within the limit; None for one that is left out.
fn bounded(requirement: &Selector) -> Option<&Selector> {
    match &requirement.op {
        SelectorPredicate::In(values) | SelectorPredicate::NotIn(values)
            if values.len() > MAX_REQUIREMENT_VALUES =>
        {
            None
        }
        _ => Some(requirement),
    }
}

/// The key of a field requirement, without a leading dot.
fn field_key(requirement: &Selector) -> &str {
    requirement
        .key
        .strip_prefix('.')
        .unwrap_or(requirement.key.as_str())
}

/// The test that a value is one of the listed ones.
type Member<'a> = Box<dyn Fn(&HashSet<String>) -> Expr + 'a>;

/// The clause of `In` or `NotIn` over a value that may be absent: `has`, and `member` (the value is one of the
/// listed values). An absent attribute reads as "", as Go reads it: a listed "" selects it, beside a present "".
fn membership(
    op: &SelectorPredicate,
    has: Expr,
    member: impl Fn(&HashSet<String>) -> Expr,
) -> Option<Expr> {
    let (values, inside) = match op {
        SelectorPredicate::In(values) => (values, true),
        SelectorPredicate::NotIn(values) => (values, false),
        _ => return None,
    };
    if values.is_empty() {
        return None;
    }
    let listed: HashSet<String> = values.iter().cloned().collect();
    let empty_listed = listed.contains("");
    let member = member(&listed);
    let is_member = Expr::and(has.clone(), member.clone());
    let not_member = Expr::and(has.clone(), Expr::not(member));
    let absent = Expr::not(has);
    Some(match (inside, empty_listed) {
        (true, false) => is_member,
        (true, true) => Expr::or(is_member, absent),
        (false, false) => Expr::or(not_member, absent),
        (false, true) => not_member,
    })
}

/// The selection of the read of `resource_type`. `known_to_exist` holds the objects partial evaluation knew to exist.
pub fn selection(
    schema: &ValidatorSchema,
    resource_type: &EntityType,
    known_to_exist: Expr,
    selection: &Selection,
) -> Expr {
    let types = Types { schema };
    let declared = |path: &[&str]| types.at(resource_type, path);
    let mut clauses = vec![known_to_exist];
    let fields: Vec<&Selector> = selection
        .field_selector
        .map(|s| {
            s.iter()
                .take(MAX_FIELD_REQUIREMENTS)
                .filter_map(bounded)
                .collect()
        })
        .unwrap_or_default();
    let labels: Vec<&Selector> = selection
        .label_selector
        .map(|s| {
            s.iter()
                .take(MAX_LABEL_REQUIREMENTS)
                .filter_map(bounded)
                .collect()
        })
        .unwrap_or_default();
    let mut total = 0;
    let mut within_the_total = |requirement: &&Selector| {
        let fits = total + values_of(requirement) <= MAX_TOTAL_VALUES;
        if fits {
            total += values_of(requirement);
        }
        fits
    };
    let labels: Vec<&Selector> = labels.into_iter().filter(&mut within_the_total).collect();
    let fields: Vec<&Selector> = fields.into_iter().filter(&mut within_the_total).collect();
    // metadata.name and metadata.namespace select by the resource's own name and namespace.
    for requirement in &fields {
        let attribute = match field_key(requirement) {
            "metadata.name" => "name",
            "metadata.namespace" if selection.namespace_scoped => "namespace",
            // the namespace of a cluster-scoped request: nothing has one, nothing is narrowed (as before)
            "metadata.namespace" => {
                if let Some(clause) =
                    membership(&requirement.op, Expr::val(false), |_| Expr::val(false))
                {
                    clauses.push(clause);
                }
                continue;
            }
            _ => continue,
        };
        let value = get(resource(), &[attribute]);
        let has = Expr::has_attr(resource(), SmolStr::new(attribute));
        let member: Member<'_> = match (
            declared(&[attribute]),
            entity_type_of(schema, resource_type, attribute),
        ) {
            (Shape::String, _) => Box::new(|listed| Expr::contains(strings(listed), value.clone())),
            // the namespace entity of the generator: its id is the namespace name
            (_, Some(namespace_type)) => {
                let value = value.clone();
                Box::new(move |listed| {
                    let uids = set(listed.iter().sorted().map(|v| {
                        Expr::val(EntityUID::from_components(
                            namespace_type.clone(),
                            ast::Eid::new(v.as_str()),
                            None,
                        ))
                    }));
                    Expr::contains(uids, value.clone())
                })
            }
            _ => continue,
        };
        if let Some(clause) = membership(&requirement.op, has, member) {
            clauses.push(clause);
        }
    }

    // The metadata beside the versions (any version), and the name and namespace of the object.
    if let Shape::Object(_, _) = declared(&["stored", "metadata"]) {
        let metadata = get(resource(), &["stored", "metadata"]);
        for (attribute, known) in [("name", selection.name), ("namespace", selection.namespace)] {
            if attribute == "namespace" && !selection.namespace_scoped {
                continue;
            }
            if !matches!(declared(&["stored", "metadata", attribute]), Shape::String) {
                continue;
            }
            let object_has = Expr::has_attr(metadata.clone(), SmolStr::new(attribute));
            let object_value = get(metadata.clone(), &[attribute]);
            match known {
                EmptyWildcardStringSelector::Exact(known) if !known.is_empty() => {
                    clauses.push(Expr::and(
                        object_has,
                        Expr::is_eq(object_value, Expr::val(known.as_str())),
                    ));
                }
                _ if matches!(declared(&[attribute]), Shape::String) => {
                    let resource_has = Expr::has_attr(resource(), SmolStr::new(attribute));
                    let resource_value = get(resource(), &[attribute]);
                    clauses.push(Expr::or(
                        and_all(vec![
                            resource_has.clone(),
                            object_has.clone(),
                            Expr::is_eq(resource_value, object_value),
                        ]),
                        Expr::and(Expr::not(resource_has), Expr::not(object_has)),
                    ));
                }
                _ => {}
            }
        }

        // label requirements: over a labels record with declared keys, or over a labels map (an entity whose tags
        // are the labels)
        let label_form = match declared(&["stored", "metadata", "labels"]) {
            Shape::Object(keys, None) => Some((Some(keys), false)),
            Shape::Object(_, Some(Type::String)) => Some((None, true)),
            _ => None,
        };
        if let Some((keys, tagged)) = label_form {
            let labels_at = get(metadata.clone(), &["labels"]);
            for requirement in &labels {
                if keys.is_some_and(|keys| keys.get_attr(&requirement.key).is_none()) {
                    continue;
                }
                let key = SmolStr::new(&requirement.key);
                let labels_present = Expr::has_attr(metadata.clone(), SmolStr::new("labels"));
                let (has, value) = if tagged {
                    (
                        Expr::and(
                            labels_present,
                            Expr::has_tag(labels_at.clone(), Expr::val(key.clone())),
                        ),
                        Expr::get_tag(labels_at.clone(), Expr::val(key)),
                    )
                } else {
                    (
                        Expr::and(
                            labels_present,
                            Expr::has_attr(labels_at.clone(), key.clone()),
                        ),
                        Expr::get_attr(labels_at.clone(), key),
                    )
                };
                match &requirement.op {
                    SelectorPredicate::In(values) if !values.is_empty() => {
                        clauses.push(Expr::and(has, Expr::contains(strings(values), value)))
                    }
                    SelectorPredicate::NotIn(values) if !values.is_empty() => {
                        clauses.push(Expr::ite(
                            has,
                            Expr::not(Expr::contains(strings(values), value)),
                            Expr::val(true),
                        ))
                    }
                    SelectorPredicate::Exists => clauses.push(has),
                    SelectorPredicate::NotExists => clauses.push(Expr::not(has)),
                    _ => {}
                }
            }
        }
    }

    // field requirements: the field path below the object of the version
    if let StarWildcardStringSelector::Exact(version) = selection.api_version {
        if let Shape::Object(_, _) = declared(&["stored", version.as_str()]) {
            let object = get(resource(), &["stored", version.as_str()]);
            for requirement in &fields {
                let key = field_key(requirement);
                if key.starts_with("metadata.") {
                    continue;
                }
                let path: Vec<&str> = key.split('.').collect();
                let mut full_path = vec!["stored", version.as_str()];
                full_path.extend(path.iter().copied());
                if path.iter().any(|part| part.is_empty())
                    || !matches!(declared(&full_path), Shape::String)
                {
                    continue;
                }
                let has = present(object.clone(), &path);
                let value = get(object.clone(), &path);
                let clause = match &requirement.op {
                    SelectorPredicate::Exists => Some(has),
                    SelectorPredicate::NotExists => Some(Expr::not(has)),
                    op => membership(op, has, |listed| {
                        Expr::contains(strings(listed), value.clone())
                    }),
                };
                clauses.extend(clause);
            }
        }
    }
    conjunction(&clauses)
}

/// The entity type of the attribute `attribute` of `resource_type`, when it is one.
fn entity_type_of(
    schema: &ValidatorSchema,
    resource_type: &EntityType,
    attribute: &str,
) -> Option<EntityType> {
    match &schema
        .get_entity_type(resource_type)?
        .attributes()
        .get_attr(attribute)?
        .attr_type
        .as_ref()
    {
        Type::Entity(EntityKind::Entity(lub)) => lub.get_single_entity().cloned(),
        _ => None,
    }
}

/// The selection evaluated on concrete objects with Cedar, over a small schema: the generated schema's shapes (the
/// metadata beside the versions, labels as tags) and a type whose labels are a record.
#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::str::FromStr;

    use cedar_policy::{Authorizer, Context, Decision, Entities, EntityUid, PolicySet, Request};
    use cedar_policy_core::ast;
    use kca_core::k8s_authorizer::{
        EmptyWildcardStringSelector, Selector, SelectorPredicate, StarWildcardStringSelector,
    };
    use kca_core::selector::Selection;
    use serde_json::{json, Value};

    use super::{
        selection, MAX_FIELD_REQUIREMENTS, MAX_LABEL_REQUIREMENTS, MAX_REQUIREMENT_VALUES,
        MAX_TOTAL_VALUES,
    };

    const SCHEMA: &str = r#"
namespace meta {
  entity Labels = { "keys": Set<String> } tags String;
  entity ObjectMeta = { "name"?: String, "namespace"?: String, "labels"?: Labels };
  type RecordLabels = { "tier"?: String };
  entity RecordMeta = { "name"?: String, "labels"?: RecordLabels };
}
namespace k8s {
  entity User;
  action "list" appliesTo { principal: [User], resource: [core::secrets, core::things], context: {} };
}
namespace core {
  type V1Secret = { "type"?: String, "spec"?: { "nodeName"?: String } };
  type VersionedSecret = { "metadata": meta::ObjectMeta, "v1"?: V1Secret };
  entity secrets = { "name": String, "namespace": String, "stored"?: VersionedSecret };
  type VersionedThing = { "metadata": meta::RecordMeta };
  entity things = { "name": String, "stored"?: VersionedThing };
}
"#;

    fn schema() -> cedar_policy::Schema {
        cedar_policy::Schema::from_cedarschema_str(SCHEMA)
            .unwrap()
            .0
    }

    fn requirement(key: &str, op: &str, values: &[&str]) -> Selector {
        let values: HashSet<String> = values.iter().map(|v| v.to_string()).collect();
        Selector {
            key: key.to_string(),
            op: match op {
                "In" => SelectorPredicate::In(values),
                "NotIn" => SelectorPredicate::NotIn(values),
                "Exists" => SelectorPredicate::Exists,
                _ => SelectorPredicate::NotExists,
            },
        }
    }

    struct Read {
        fields: Vec<Selector>,
        labels: Vec<Selector>,
        version: StarWildcardStringSelector,
        namespaced: bool,
        name: EmptyWildcardStringSelector,
        namespace: EmptyWildcardStringSelector,
    }

    fn read(fields: Vec<Selector>, labels: Vec<Selector>) -> Read {
        Read {
            fields,
            labels,
            version: StarWildcardStringSelector::Exact("v1".to_string()),
            namespaced: true,
            name: EmptyWildcardStringSelector::Any,
            namespace: EmptyWildcardStringSelector::Any,
        }
    }

    fn expression(of: &str, read: &Read) -> ast::Expr {
        let schema = schema();
        selection(
            schema.as_ref(),
            &of.parse().unwrap(),
            ast::Expr::val(true),
            &Selection {
                field_selector: Some(&read.fields),
                label_selector: Some(&read.labels),
                api_version: &read.version,
                namespace_scoped: read.namespaced,
                name: &read.name,
                namespace: &read.namespace,
            },
        )
    }

    /// A secret named `name` in `namespace`, whose metadata has that name and namespace, `metadata` over them, and the
    /// labels `labels` (none: no labels), and whose version v1 is `v1` (none: absent).
    fn secret(
        name: &str,
        namespace: &str,
        metadata: Value,
        labels: Option<Value>,
        v1: Option<Value>,
    ) -> Value {
        // the metadata has the name and the namespace of the resource unless `metadata` says otherwise
        let mut meta_attrs = json!({"name": name, "namespace": namespace});
        for (key, value) in metadata.as_object().unwrap() {
            meta_attrs[key] = value.clone();
        }
        let mut entities = vec![];
        if let Some(labels) = labels {
            let keys: Vec<&String> = labels.as_object().unwrap().keys().collect();
            entities.push(json!({"uid": {"type": "meta::Labels", "id": "l"}, "attrs": {"keys": keys}, "parents": [],
                                 "tags": labels}));
            meta_attrs["labels"] = json!({"__entity": {"type": "meta::Labels", "id": "l"}});
        }
        entities.push(json!({"uid": {"type": "meta::ObjectMeta", "id": "m"}, "attrs": meta_attrs, "parents": []}));
        let mut stored = json!({"metadata": {"__entity": {"type": "meta::ObjectMeta", "id": "m"}}});
        if let Some(v1) = v1 {
            stored["v1"] = v1;
        }
        entities.push(json!({"uid": {"type": "core::secrets", "id": "r"},
                             "attrs": {"name": name, "namespace": namespace, "stored": stored}, "parents": []}));
        Value::Array(entities)
    }

    fn labelled(labels: Value) -> Value {
        secret("s", "ns", json!({}), Some(labels), Some(json!({})))
    }

    /// Whether the selection holds for the entities, whose resource is `<type>::"r"`.
    fn selects(of: &str, read: &Read, entities: Value) -> bool {
        let schema = schema();
        let policy: cedar_policy::Policy = ast::Policy::from_when_clause(
            ast::Effect::Permit,
            expression(of, read),
            ast::PolicyID::from_string("selection"),
            None,
        )
        .into();
        let policies = PolicySet::from_policies([policy]).unwrap();
        let entities = Entities::from_json_value(entities, Some(&schema)).unwrap();
        let request = Request::new(
            EntityUid::from_str(r#"k8s::User::"u""#).unwrap(),
            EntityUid::from_str(r#"k8s::Action::"list""#).unwrap(),
            EntityUid::from_str(&format!(r#"{of}::"r""#)).unwrap(),
            Context::empty(),
            Some(&schema),
        )
        .unwrap();
        let response = Authorizer::new().is_authorized(&request, &policies, &entities);
        assert!(
            response.diagnostics().errors().next().is_none(),
            "{:?}",
            response.diagnostics().errors().collect::<Vec<_>>()
        );
        response.decision() == Decision::Allow
    }

    /// Label requirements over a labels map, as Kubernetes selects: `NotIn` and `DoesNotExist` also match an object
    /// without the key, or without labels at all.
    #[test]
    fn label_requirements_over_tags_follow_go() {
        let a = labelled(json!({"tier": "a"}));
        let b = labelled(json!({"tier": "b"}));
        let none = labelled(json!({}));
        let unlabelled = secret("s", "ns", json!({}), None, Some(json!({})));
        for (op, values, want) in [
            ("In", &["a"][..], [true, false, false, false]),
            ("NotIn", &["a"][..], [false, true, true, true]),
            ("Exists", &[][..], [true, true, false, false]),
            ("DoesNotExist", &[][..], [false, false, true, true]),
        ] {
            let r = read(vec![], vec![requirement("tier", op, values)]);
            let got = [&a, &b, &none, &unlabelled].map(|e| selects("core::secrets", &r, e.clone()));
            assert_eq!(got, want, "{op} {values:?}");
        }
    }

    /// Labels that are a record: a declared key is an attribute; a requirement on an undeclared key is left out.
    #[test]
    fn label_requirements_over_a_record_read_the_declared_keys() {
        let thing = |tier: Option<&str>| {
            let labels = tier.map(|t| json!({"tier": t})).unwrap_or(json!({}));
            json!([{"uid": {"type": "meta::RecordMeta", "id": "m"}, "attrs": {"name": "t", "labels": labels}, "parents": []},
                   {"uid": {"type": "core::things", "id": "r"},
                    "attrs": {"name": "t", "stored": {"metadata": {"__entity": {"type": "meta::RecordMeta", "id": "m"}}}},
                    "parents": []}])
        };
        let tier_a = read(vec![], vec![requirement("tier", "In", &["a"])]);
        assert!(selects("core::things", &tier_a, thing(Some("a"))));
        assert!(!selects("core::things", &tier_a, thing(Some("b"))));
        assert!(!selects("core::things", &tier_a, thing(None)));
        let undeclared = read(vec![], vec![requirement("team", "In", &["x"])]);
        assert!(selects("core::things", &undeclared, thing(None)));
    }

    /// An absent field reads as "", as Go reads it: a listed "" selects the objects without the field and those whose
    /// field is present and "".
    #[test]
    fn an_empty_field_value_selects_an_absent_field_and_a_present_empty_one() {
        let scheduled = secret(
            "s",
            "ns",
            json!({}),
            None,
            Some(json!({"spec": {"nodeName": "n1"}})),
        );
        let unscheduled = secret("s", "ns", json!({}), None, Some(json!({"spec": {}})));
        let empty = secret(
            "s",
            "ns",
            json!({}),
            None,
            Some(json!({"spec": {"nodeName": ""}})),
        );
        for (op, values, want) in [
            ("In", &[""][..], [false, true, true]),
            ("NotIn", &[""][..], [true, false, false]),
            ("In", &["", "n1"][..], [true, true, true]),
            ("NotIn", &["n1"][..], [false, true, true]),
            ("In", &["n1"][..], [true, false, false]),
        ] {
            let r = read(vec![requirement("spec.nodeName", op, values)], vec![]);
            let got =
                [&scheduled, &unscheduled, &empty].map(|e| selects("core::secrets", &r, e.clone()));
            assert_eq!(got, want, "{op} {values:?}");
        }
    }

    /// The name of the object's metadata is the name of the request when it is known, and is tied to the resource's
    /// name when it is not.
    #[test]
    fn the_name_of_the_object_is_the_name_of_the_request() {
        let named = |resource_name: &str, object_name: &str| {
            secret(
                resource_name,
                "ns",
                json!({"name": object_name}),
                None,
                Some(json!({})),
            )
        };
        let mut known = read(vec![], vec![]);
        known.name = EmptyWildcardStringSelector::Exact("s1".to_string());
        assert!(selects("core::secrets", &known, named("s1", "s1")));
        assert!(!selects("core::secrets", &known, named("s1", "s2")));
        let unknown = read(vec![], vec![]);
        assert!(selects("core::secrets", &unknown, named("s2", "s2")));
        assert!(!selects("core::secrets", &unknown, named("s1", "s2")));
    }

    /// The namespace of a cluster-scoped request is ignored: nothing is tied to it, and a field requirement on it
    /// selects as for an object that has none.
    #[test]
    fn the_namespace_of_a_cluster_scoped_request_is_ignored() {
        let object = secret("s", "x", json!({"namespace": "y"}), None, Some(json!({})));
        let mut namespaced = read(vec![], vec![]);
        namespaced.namespace = EmptyWildcardStringSelector::Exact("x".to_string());
        assert!(!selects("core::secrets", &namespaced, object.clone()));
        let mut cluster = read(vec![], vec![]);
        cluster.namespaced = false;
        cluster.namespace = EmptyWildcardStringSelector::Exact("x".to_string());
        assert!(selects("core::secrets", &cluster, object.clone()));
        let mut not_in = read(
            vec![requirement("metadata.namespace", "NotIn", &["y"])],
            vec![],
        );
        not_in.namespaced = false;
        assert!(selects("core::secrets", &not_in, object));
    }

    /// The first 8 label requirements are read (and the first 16 field ones); a requirement with more than 16 values is
    /// left out whole.
    #[test]
    fn requirements_beyond_the_limits_are_left_out() {
        let object = labelled(json!({"tier": "a"}));
        let labels = |first: &str, last: &str| {
            let mut labels = vec![requirement("tier", "In", &[first])];
            labels.extend((1..MAX_LABEL_REQUIREMENTS).map(|_| requirement("tier", "In", &["a"])));
            labels.push(requirement("tier", "In", &[last]));
            labels
        };
        // the 9th requirement is not read, the first is
        assert!(selects(
            "core::secrets",
            &read(vec![], labels("a", "b")),
            object.clone()
        ));
        assert!(!selects(
            "core::secrets",
            &read(vec![], labels("b", "a")),
            object.clone()
        ));
        let many: Vec<String> = (0..=MAX_REQUIREMENT_VALUES)
            .map(|n| format!("v{n}"))
            .collect();
        let many: Vec<&str> = many.iter().map(String::as_str).collect();
        let wide = read(vec![], vec![requirement("tier", "In", &many)]);
        assert!(selects("core::secrets", &wide, object.clone()));
        let at_limit = read(
            vec![],
            vec![requirement("tier", "In", &many[..MAX_REQUIREMENT_VALUES])],
        );
        assert!(!selects("core::secrets", &at_limit, object));
    }

    /// A requirement that would pass the total of values is left out whole, and the label requirements count first:
    /// after two of 16 values, a third label requirement and a field requirement are not read.
    #[test]
    fn a_requirement_past_the_total_of_values_is_left_out_whole() {
        assert_eq!(MAX_TOTAL_VALUES, 2 * MAX_REQUIREMENT_VALUES);
        let object = labelled(json!({"tier": "a"}));
        let sixteen: Vec<String> = (0..MAX_REQUIREMENT_VALUES)
            .map(|n| {
                if n == 0 {
                    "a".to_string()
                } else {
                    format!("v{n}")
                }
            })
            .collect();
        let sixteen: Vec<&str> = sixteen.iter().map(String::as_str).collect();
        let full = || {
            vec![
                requirement("tier", "In", &sixteen),
                requirement("tier", "In", &sixteen),
            ]
        };
        let mut labels = full();
        labels.push(requirement("tier", "In", &["b"]));
        assert!(selects(
            "core::secrets",
            &read(vec![], labels),
            object.clone()
        ));
        let fields = vec![requirement("metadata.name", "In", &["other"])];
        assert!(selects(
            "core::secrets",
            &read(fields, full()),
            object.clone()
        ));
        // within the total, the same requirement is read
        let mut labels = full();
        labels.truncate(1);
        labels.push(requirement("tier", "In", &["b"]));
        assert!(!selects("core::secrets", &read(vec![], labels), object));
    }

    fn depth(expr: &ast::Expr) -> usize {
        match expr.expr_kind() {
            ast::ExprKind::And { left, right } => 1 + depth(left).max(depth(right)),
            _ => 0,
        }
    }

    /// The clauses are joined as a balanced tree: 24 requirements and the guard make a tree of depth 5, not 25.
    #[test]
    fn the_clauses_are_a_balanced_tree() {
        let fields = (0..MAX_FIELD_REQUIREMENTS)
            .map(|_| requirement("spec.nodeName", "In", &["n"]))
            .collect();
        let labels = (0..MAX_LABEL_REQUIREMENTS)
            .map(|_| requirement("tier", "Exists", &[]))
            .collect();
        let expr = expression("core::secrets", &read(fields, labels));
        assert!(depth(&expr) <= 8, "depth {}", depth(&expr));
    }

    /// A read in any version: a field requirement on the object of a version is left out, the labels in the metadata
    /// beside the versions still narrow.
    #[test]
    fn a_read_in_any_version_is_narrowed_by_its_labels() {
        let object = secret("s", "ns", json!({}), Some(json!({"tier": "a"})), None);
        let mut any = read(
            vec![requirement("spec.nodeName", "In", &["n1"])],
            vec![requirement("tier", "In", &["a"])],
        );
        any.version = StarWildcardStringSelector::Any;
        assert!(selects("core::secrets", &any, object.clone()));
        any.labels = vec![requirement("tier", "In", &["b"])];
        assert!(!selects("core::secrets", &any, object));
    }
}
