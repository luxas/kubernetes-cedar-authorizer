use std::{collections::HashMap, sync::LazyLock};

use cedar_policy_core::{
    ast::{self, Expr, ExprKind},
    validator::{RawName, ValidatorSchema},
};

use cedar_policy_core::ast::Name;
use cedar_policy_core::validator::json_schema::{self, Fragment};

use crate::k8s_authorizer::ResourceAttributes;
use crate::names;

use super::err::SchemaError;
use super::object::NumericStrings;
use super::resource_types::ResourceTypes;

/// The namespace of the principals, the actions and the untyped resource.
pub(super) static K8S_NS: LazyLock<Option<Name>> =
    LazyLock::new(|| Some(names::K8S_NS.parse().expect("a valid Cedar name")));
/// The namespace of the non-resource requests.
pub(super) static K8S_NONRESOURCE_NS: LazyLock<Option<Name>> = LazyLock::new(|| {
    Some(
        names::K8S_NONRESOURCE_NS
            .parse()
            .expect("a valid Cedar name"),
    )
});

#[derive(Clone)]
pub struct Schema {
    schema: Fragment<RawName>,
    public_api_schema: cedar_policy::Schema,
    action_capabilities: HashMap<(Option<ast::Name>, &'static str), ActionCapability>,
    resource_types: ResourceTypes,
    numeric_strings: NumericStrings,
}

/// The syntax of a schema file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SchemaFormat {
    /// The Cedar schema syntax (`.cedarschema`).
    Cedar,
    Json,
}

impl Schema {
    /// Parses a schema and checks it as [`Schema::new`] does. Warnings of the parser are dropped.
    pub fn parse(text: &str, format: SchemaFormat) -> Result<Self, SchemaError> {
        let fragment = match format {
            SchemaFormat::Cedar => {
                Fragment::from_cedarschema_str(
                    text,
                    cedar_policy_core::extensions::Extensions::all_available(),
                )
                .map_err(|e| SchemaError::Parse(e.to_string()))?
                .0
            }
            SchemaFormat::Json => Fragment::from_json_str(text)?,
        };
        Self::new(fragment)
    }

    pub fn new(schema: Fragment<RawName>) -> Result<Self, SchemaError> {
        let validator_schema: cedar_policy_core::validator::ValidatorSchema =
            schema.clone().try_into()?;

        Ok(Self {
            resource_types: ResourceTypes::load(&schema, &validator_schema),
            numeric_strings: NumericStrings::load(&schema),
            schema,
            public_api_schema: validator_schema.into(),
            // TODO: Compute this from the schema, so that extension verbs can utilize the capabilities.
            action_capabilities: HashMap::from([
                // Get, list, watch and deletecollection are reads: decided from the objects they select (a get selects
                // the object of its name), and list, watch and deletecollection support selectors.
                ((K8S_NS.clone(), "get"), ActionCapability::with_selectors()),
                ((K8S_NS.clone(), "list"), ActionCapability::with_selectors()),
                (
                    (K8S_NS.clone(), "watch"),
                    ActionCapability::with_selectors(),
                ),
                (
                    (K8S_NS.clone(), "deletecollection"),
                    ActionCapability::with_selectors(),
                ),
                // Create and connect only have a request object.
                (
                    (K8S_NS.clone(), "create"),
                    ActionCapability::with_objects(true, false),
                ),
                (
                    (K8S_NS.clone(), "connect"),
                    ActionCapability::with_objects(true, false),
                ),
                // Update and patch have both a request object and a stored object.
                (
                    (K8S_NS.clone(), "update"),
                    ActionCapability::with_objects(true, true),
                ),
                (
                    (K8S_NS.clone(), "patch"),
                    ActionCapability::with_objects(true, true),
                ),
                // Delete only has a stored object.
                (
                    (K8S_NS.clone(), "delete"),
                    ActionCapability::with_objects(false, true),
                ),
                // "impersonate" cannot return conditions
                // Anything not in this list supports none of these capabilities.
                // For example, none of the non-resource actions supports any of these capabilities.
            ]),
        })
    }

    pub(super) fn get_namespace(
        &self,
        namespace: &Option<ast::Name>,
    ) -> Option<&json_schema::NamespaceDefinition<RawName>> {
        self.schema.0.get(namespace)
    }

    pub(super) fn get_action_capabilities(
        &self,
        namespace: &Option<ast::Name>,
        action: &str,
    ) -> ActionCapability {
        self.action_capabilities
            .get(&(namespace.clone(), action))
            .cloned()
            .unwrap_or_default()
    }

    /// The entity type an attribute of an entity type is declared as, if it is declared as one entity type (the
    /// `namespace` of a resource type of the generated schema is `k8s::Namespace`).
    pub fn attribute_entity_type(&self, entity_type: &str, attribute: &str) -> Option<String> {
        let entity_type: ast::EntityType = entity_type.parse().ok()?;
        let validator_schema: &ValidatorSchema = self.as_ref();
        match validator_schema
            .get_entity_type(&entity_type)?
            .attributes()
            .get_attr(attribute)?
            .attr_type
            .as_ref()
        {
            cedar_policy_core::validator::types::Type::Entity(
                cedar_policy_core::validator::types::EntityKind::Entity(lub),
            ) => lub.get_single_entity().map(|t| t.to_string()),
            _ => None,
        }
    }

    pub(super) fn resource_types(&self) -> &ResourceTypes {
        &self.resource_types
    }

    pub(super) fn numeric_strings(&self) -> &NumericStrings {
        &self.numeric_strings
    }

    pub(super) fn get_fragment(&self) -> &Fragment<RawName> {
        &self.schema
    }

    /// Desugars every `has a.b` (`ExtHasAttr`) into `has a` steps, as the parser of the fork did. It is needed: the
    /// check that a policy reads the request object of a connect subresource, and the check of a read of an unknown
    /// entity (`input.rs`), have no `ExtHasAttr` arm. Without it, a forbid on `resource has request.v1 && ...`
    /// beside a permit gives Allow on 12 connect cases of the case files (subresource-connect-body-not, -or, -if-test
    /// and -nested-if), where they are NoOpinion.
    pub(super) fn desugar_extended_has(&self, expr: &Expr) -> Expr {
        match expr.expr_kind() {
            ExprKind::And { left, right } => Expr::and(
                self.desugar_extended_has(left),
                self.desugar_extended_has(right),
            ),
            ExprKind::BinaryApp { op, arg1, arg2 } => Expr::binary_app(
                *op,
                self.desugar_extended_has(arg1),
                self.desugar_extended_has(arg2),
            ),
            ExprKind::ExtensionFunctionApp { fn_name, args } => Expr::call_extension_fn(
                fn_name.clone(),
                args.iter().map(|a| self.desugar_extended_has(a)).collect(),
            ),
            ExprKind::GetAttr {
                expr: get_expr,
                attr,
            } => Expr::get_attr(self.desugar_extended_has(get_expr), attr.clone()),
            ExprKind::HasAttr { expr, attr } => {
                Expr::has_attr(self.desugar_extended_has(expr), attr.clone())
            }
            // `e has a.b.c` is `e has a && e.a has b && e.a.b has c`, as the parser of the fork built it.
            ExprKind::ExtHasAttr { expr, attrs } => {
                let base = self.desugar_extended_has(expr);
                let (first, rest) = attrs.split_first();
                let start = (
                    Expr::has_attr(base.clone(), first.clone()),
                    Expr::get_attr(base, first.clone()),
                );
                rest.iter()
                    .fold(start, |(has, get), attr| {
                        (
                            Expr::and(has, Expr::has_attr(get.clone(), attr.clone())),
                            Expr::get_attr(get, attr.clone()),
                        )
                    })
                    .0
            }

            ExprKind::If {
                test_expr,
                then_expr,
                else_expr,
            } => Expr::ite(
                self.desugar_extended_has(test_expr),
                self.desugar_extended_has(then_expr),
                self.desugar_extended_has(else_expr),
            ),
            ExprKind::Is { expr, entity_type } => {
                Expr::is_entity_type(self.desugar_extended_has(expr), entity_type.clone())
            }
            ExprKind::Like { expr, pattern } => {
                Expr::like(self.desugar_extended_has(expr), pattern.clone())
            }
            ExprKind::Or { left, right } => Expr::or(
                self.desugar_extended_has(left),
                self.desugar_extended_has(right),
            ),
            ExprKind::Record(attrs) => Expr::record(
                attrs
                    .iter()
                    .map(|(k, v)| (k.clone(), self.desugar_extended_has(v))),
            )
            .unwrap(),
            ExprKind::Set(items) => Expr::set(items.iter().map(|e| self.desugar_extended_has(e))),
            ExprKind::UnaryApp { op, arg } => Expr::unary_app(*op, self.desugar_extended_has(arg)),
            ExprKind::Var(var) => Expr::var(*var),
            ExprKind::Lit(lit) => Expr::val(lit.clone()),
            ExprKind::Slot(slot_id) => Expr::slot(*slot_id),
            ExprKind::Unknown(unknown) => Expr::unknown(unknown.clone()),
        }
        .with_maybe_source_loc(expr.source_loc().cloned())
    }
}

impl AsRef<Fragment<RawName>> for Schema {
    fn as_ref(&self) -> &Fragment<RawName> {
        &self.schema
    }
}

impl AsRef<ValidatorSchema> for Schema {
    fn as_ref(&self) -> &ValidatorSchema {
        self.public_api_schema.as_ref()
    }
}

impl AsRef<cedar_policy::Schema> for Schema {
    fn as_ref(&self) -> &cedar_policy::Schema {
        &self.public_api_schema
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
/// Capabilities of an action.
/// The selectors capability specifies whether the action supports label and field selectors.
/// The request_object capability specifies whether the action contains a request object.
/// The stored_object capability specifies whether the action contains a stored object.
/// The selectors and request/stored_object capabilities are mutually exclusive.
#[derive(Default)]
pub struct ActionCapability {
    selectors: bool,
    request_object: bool,
    stored_object: bool,
    always_conditional_decision_supported: bool,
}

impl ActionCapability {
    pub fn supports_conditional_decision(&self, resource_attrs: &ResourceAttributes) -> bool {
        // Conditional Authorization is only supported for typed resources.
        // Thus, fold any untyped resource request residual into NoOpinion.
        // TODO: If the resource is an untyped resource request, it might still need symcc,
        // because of the 'resource.resourceCombined like "*/scale"' expressions.
        // https://github.com/upbound/kubernetes-cedar-authorizer/issues/38
        // However, that could also be solved without symcc, by manual traversal for the specific use-case.
        if !crate::reading::is_typed_resource(resource_attrs) {
            return false;
        }

        if self.always_conditional_decision_supported {
            return true;
        }

        // Conditional Authorization via admission control is only supported for an exact apiGroup, resource, and apiVersion.
        resource_attrs.api_version.is_exact() && (self.request_object || self.stored_object)
    }

    pub fn supports_selectors(&self, resource_attrs: &ResourceAttributes) -> bool {
        // Selector authorization is only supported for typed resources.
        // Thus, fold any untyped resource request residual into NoOpinion.
        // TODO: If the resource is an untyped resource request, it might still need symcc,
        // because of the 'resource.resourceCombined like "*/scale"' expressions.
        // https://github.com/upbound/kubernetes-cedar-authorizer/issues/38
        // However, that could also be solved without symcc, by manual traversal for the specific use-case.
        crate::reading::is_typed_resource(resource_attrs) && self.selectors
    }

    pub fn has_request_object(&self) -> bool {
        self.request_object
    }

    pub fn has_stored_object(&self) -> bool {
        self.stored_object || self.selectors
    }

    /// Whether a write of the action has a stored object (an update, a patch, a delete); a read's is not counted.
    pub fn writes_a_stored_object(&self) -> bool {
        self.stored_object
    }

    pub fn with_selectors() -> Self {
        Self {
            selectors: true,
            request_object: false,
            stored_object: false,
            always_conditional_decision_supported: false,
        }
    }

    pub fn with_objects(request_object: bool, stored_object: bool) -> Self {
        Self {
            selectors: false,
            request_object,
            stored_object,
            always_conditional_decision_supported: true,
        }
    }
}

mod test {
    /// The same schema in the two syntaxes is the same schema.
    #[test]
    fn a_schema_in_json_is_read_as_json() {
        use super::{Schema, SchemaFormat};

        let text = include_str!("../../../../demo/e2e.cedarschema");
        let cedar = Schema::parse(text, SchemaFormat::Cedar).unwrap();
        let (fragment, _) =
            cedar_policy_core::validator::json_schema::Fragment::from_cedarschema_str(
                text,
                cedar_policy_core::extensions::Extensions::all_available(),
            )
            .unwrap();
        let json = serde_json::to_string(&fragment).unwrap();
        let from_json = Schema::parse(&json, SchemaFormat::Json).unwrap();
        assert!(cedar.get_fragment() == from_json.get_fragment());
        assert!(Schema::parse(&json, SchemaFormat::Cedar).is_err());
    }
}
