use std::marker::PhantomData;

use cedar_policy_core::ast;
use cedar_policy_symcc::{err::SolverError, solver::Solver, CedarSymCompiler};
use itertools::Itertools;
use kca_core::{
    cedar_adapter,
    k8s_authorizer::{self, AuthorizerError, StarWildcardStringSelector},
    selector::{OpenRead, SelectorCheck},
};
use nonempty::NonEmpty;
use smol_str::{SmolStr, ToSmolStr};

use crate::err::SymbolicEvaluationError;

#[derive(Debug, thiserror::Error)]
pub enum SolverFactoryError {
    #[error(transparent)]
    SolverError(#[from] SolverError),
    #[error(transparent)]
    ParserError(Box<cedar_policy_symcc::err::Error>),
}

impl From<cedar_policy_symcc::err::Error> for SolverFactoryError {
    fn from(error: cedar_policy_symcc::err::Error) -> Self {
        SolverFactoryError::ParserError(Box::new(error))
    }
}

pub trait SolverFactory<S: Solver> {
    fn new_solver(&self) -> Result<S, SolverFactoryError>;

    fn new_sym_compiler(&self) -> Result<CedarSymCompiler<S>, SolverFactoryError> {
        Ok(CedarSymCompiler::new(self.new_solver()?)?)
    }
}

/// Checks with a new solver from `F` for each read.
pub struct SelectorChecker<F: SolverFactory<S>, S: Solver> {
    symcc_factory: F,
    _marker: PhantomData<S>,
}

impl<F: SolverFactory<S> + Send + Sync, S: Solver + Send + Sync> SelectorCheck
    for SelectorChecker<F, S>
{
    async fn all_selected_authorized(
        &self,
        schema: &cedar_adapter::Schema,
        open: OpenRead<'_>,
    ) -> Result<bool, AuthorizerError> {
        self.selector_conditions_are_authorized(schema, open)
            .await
            .map_err(|e| AuthorizerError::Evaluation(e.to_string()))
    }
}

impl<F: SolverFactory<S>, S: Solver> SelectorChecker<F, S> {
    pub fn new(symcc_factory: F) -> Self {
        Self {
            symcc_factory,
            _marker: PhantomData,
        }
    }

    async fn selector_conditions_are_authorized(
        &self,
        schema: &cedar_adapter::Schema,
        open: OpenRead<'_>,
    ) -> Result<bool, SymbolicEvaluationError> {
        let OpenRead {
            residuals,
            selection,
        } = open;
        let reqenv = &residuals.request_env();
        // The namespace is a string, or (on the generated schema) an entity whose id is the name.
        let namespace_type = schema.attribute_entity_type(&residuals.resource_type(), "namespace");
        // The objects partial evaluation knew to exist (the stored object of a read) are read by the residuals
        // without the `has` that partial evaluation folded to true. Both sides of the query get that `has` back:
        // it makes the residuals well typed, and it holds of the request.
        let known_to_exist = residuals
            .present_paths()
            .iter()
            .filter_map(|path| NonEmpty::collect(path.iter().map(|p| p.to_smolstr())))
            .map(|path| {
                kca_core::cedar_adapter::construct_exprs_extended_has::<ast::ExprBuilder<()>>(
                    resource(),
                    &path,
                    None,
                )
            })
            .fold(ast::Expr::val(true), |guard, has| guard.and(has));
        let is_authorized = ast::PolicySet::try_from_iter(
            residuals.into_policies().as_ref().policies().map(|p| {
                ast::Policy::from_when_clause(
                    p.effect(),
                    known_to_exist.clone().and(p.condition()),
                    p.id().clone(),
                    None,
                )
            }),
        )?;
        let cedar_public_api_schema_ref: &cedar_policy::Schema = schema.as_ref();
        let symenv = cedar_policy_symcc::SymEnv::new(cedar_public_api_schema_ref, reqenv)?;

        // TODO: Can we make registering unknowns type-safe by using an enum?

        // TODO: Figure out how errors are handled when a well-typed Cedar PolicySet is
        // mapped into an SMT Term. Do the semantics of "one allow policy erroring does not affect other allow policies"
        // hold also in the translation?

        // IMPORTANT: If there are no other requirements in object_selected, it must default to "true", just in case.
        // Cedar by default turns PolicySets into SMT Terms through the "is_authorized" function, and naturally,
        // whether an PolicySet authorizes a principal is a static false. However, if object_selected == false, it means
        // object_selected => is_authorized is a tautology, regardless of is_authorized. In our case, it is kind of the
        // opposite: absence of restrictions on the request object means that every object selected, and thus should
        // object_selected == true. However, if object_selected == true, then the invariant "object_selected => is_authorized"
        // is equivalent to "is_authorized". However, if we got here, we kind of already know that is_authorized is not
        // true, in that case a condition wouldn't most likely have been returned in the first place. However, there can still
        // be some weird corner cases where this happens, e.g. in "resource.name == resource.name" for create requests where it is
        // kept unknown; and thus in order to keep precision, we invoke the SMT solver anyways to check.
        let mut object_selected_expr: ast::Expr<()> = known_to_exist.clone();

        // The following values can be unknown today:
        // For resource requests:
        // - resource.apiGroup: "any" if unknown => no restrictions in object_selected
        // - resource.resourceCombined: "any" if unknown => no restrictions in object_selected
        // - resource.namespace: either "any" or In/NotIn semantics from the field selector.
        // - resource.namespaceMetadata: The SAR request does not support enforcing any conditions on this, so needs to be kept as "any".
        // - resource.name: "any" or In/NotIn semantics from the field selector.
        // - resource.request.metadata: not supported, selectors operate only on data in storage
        // - resource.request.vX: not supported, selectors operate only on data in storage
        // - resource.stored.vX.metadata: field and label selectors can apply, but only to namespace and name.
        // - resource.stored.vX: field and label selectors can apply to any selectable field.
        // For non-resource requests:
        // - resource.path: "any" if unknown => no restrictions in object_selected

        object_selected_expr = apply_field_selectors_to_expr(
            object_selected_expr,
            selection.field_selector,
            namespace_type.as_deref(),
            selection.api_version,
            selection.namespace_scoped,
        );

        object_selected_expr =
            apply_label_selectors_to_expr(object_selected_expr, selection.label_selector);

        //println!("object_selected_expr: {object_selected_expr}");
        //println!("is_authorized: {is_authorized}");

        // TODO: Cedar to implement FromStr for PolicyID, and then use that.
        let object_selected =
            cedar_policy::PolicySet::from_policies([ast::Policy::from_when_clause(
                ast::Effect::Permit,
                object_selected_expr,
                ast::PolicyID::from_string("object_selected"),
                None,
            )
            .into()])?;

        let well_typed_object_selected = cedar_policy_symcc::WellTypedPolicies::from_policies(
            &object_selected,
            reqenv,
            cedar_public_api_schema_ref,
        )?;
        let is_authorized: cedar_policy::PolicySet = is_authorized.into();
        let well_typed_is_authorized = cedar_policy_symcc::WellTypedPolicies::from_policies(
            &is_authorized,
            reqenv,
            cedar_public_api_schema_ref,
        )?;
        // Enforce invariant that object_selected => is_authorized.
        // TODO: If some debug logging (or request-level, even, up to some DoS budget) is enabled,
        // then give a concrete counterexample too.
        let mut symcc = self.symcc_factory.new_sym_compiler()?;

        let selectors_authorized = symcc
            .check_implies_with_counterexample(
                &well_typed_object_selected,
                &well_typed_is_authorized,
                &symenv,
            )
            .await?;
        Ok(match selectors_authorized {
            Some(_counterexample) => {
                //let mut buf = Vec::new();
                //counterexample.entities.write_to_json(&mut buf).unwrap();
                //println!("counterexample: {}", String::from_utf8_lossy(&buf));
                false
            }
            None => true,
        })
    }
}

fn apply_field_selectors_to_expr(
    mut object_selected_expr: ast::Expr<()>,
    field_selectors: Option<&Vec<k8s_authorizer::Selector>>,
    namespace_type: Option<&str>,
    api_version: &StarWildcardStringSelector,
    namespace_scoped: bool,
) -> ast::Expr<()> {
    if let Some(field_selectors) = field_selectors {
        for field_selector in field_selectors {
            if let Some(expr) = field_selector_to_expr(
                field_selector,
                namespace_type,
                api_version,
                namespace_scoped,
            ) {
                object_selected_expr = object_selected_expr.and(expr);
            }
        }
    }
    object_selected_expr
}

/// `resource`, the variable the residual policies read the request through.
fn resource() -> ast::Expr<()> {
    ast::Expr::var(ast::Var::Resource)
}

/// The value of a requirement on the namespace: a string, or the entity of that type whose id is the name.
fn namespace_value(namespace_type: Option<&str>, value: &str) -> ast::Expr<()> {
    match namespace_type.and_then(|t| {
        format!(r#"{t}::"{}""#, value.escape_default())
            .parse::<ast::EntityUID>()
            .ok()
    }) {
        Some(uid) => ast::Expr::val(uid),
        None => ast::Expr::val(value),
    }
}

fn field_selector_to_expr(
    field_selector: &k8s_authorizer::Selector,
    namespace_type: Option<&str>,
    api_version: &StarWildcardStringSelector,
    namespace_scoped: bool,
) -> Option<ast::Expr<()>> {
    // Trim "." prefix, if any. TODO: This invariant should probably be in the parsing layer.
    let key = field_selector
        .key
        .strip_prefix(".")
        .unwrap_or(field_selector.key.as_str());

    // `field_exists`: whether the object has the field. metadata.name is always set, and metadata.namespace is set
    // for a namespaced resource only.
    let (field_exists, field) = match key.strip_prefix("metadata.") {
        Some("name") => (ast::Expr::val(true), resource().get_attr("name")),
        // TODO: Is the handling of namespace/cluster-scoped resources here correct?
        Some("namespace") => (
            ast::Expr::val(namespace_scoped),
            resource().get_attr("namespace"),
        ),
        // TODO: Do we need to support other metadata fields?
        // For now, ignoring the requirement here is sound, because objectSelected becomes wider than if this was implemented.
        // TODO: Check if there are any metadata fieldselectors.
        Some(_) => return None,
        _ => {
            let api_version = match api_version {
                StarWildcardStringSelector::Exact(api_version) => api_version,
                // If the api_version is unknown, then we can't apply the field selector.
                // This is still sound, because it means that objectSelected(o) returns true for a wider
                // range of objects, compared to if this field selector was applied.
                StarWildcardStringSelector::Any => return None,
            };
            // resource has stored.<version>.<key> guards resource.stored.<version>.<key>.
            let path = ["stored", api_version.as_str()]
                .into_iter()
                .chain(key.split("."))
                .map(|s| s.to_smolstr());
            let field_exists =
                kca_core::cedar_adapter::construct_exprs_extended_has::<ast::ExprBuilder<()>>(
                    resource(),
                    &NonEmpty::collect(path).expect("the path has at least two parts"),
                    None,
                );

            let mut field = resource().get_attr("stored").get_attr(api_version.as_str());
            for field_part in key.split(".") {
                field = field.get_attr(field_part);
            }

            (field_exists, field)
        }
    };

    // As Kubernetes reads a field selector: a field the object does not have reads as "" (fields.Set.Get), and
    // In and NotIn compare that value (hasTerm, notHasTerm in apimachinery fields/selector.go). NotIn is built as the
    // negation of In only.
    let value = |v: &String| match key {
        "metadata.namespace" => namespace_value(namespace_type, v),
        _ => ast::Expr::val(v.as_str()),
    };
    let field_in = |values: &std::collections::HashSet<String>| {
        // TODO: Implement more than just string support; needs to check the type of the variable from the schema.
        let specified_set = ast::Expr::set(values.iter().sorted().map(value));
        // ["node1", "node2"].contains(if object has spec.nodeName then object.spec.nodeName else "")
        specified_set.contains(ast::Expr::ite(
            field_exists.clone(),
            field.clone(),
            value(&String::new()),
        ))
    };
    match &field_selector.op {
        k8s_authorizer::SelectorPredicate::Exists => {
            // object has spec.nodeName
            Some(field_exists)
        }
        k8s_authorizer::SelectorPredicate::NotExists => {
            // !(object has spec.nodeName)
            Some(field_exists.not())
        }
        k8s_authorizer::SelectorPredicate::In(values) => Some(field_in(values)),
        k8s_authorizer::SelectorPredicate::NotIn(values) => Some(field_in(values).not()),
    }
}

fn apply_label_selectors_to_expr(
    mut object_selected_expr: ast::Expr<()>,
    label_selectors: Option<&Vec<k8s_authorizer::Selector>>,
) -> ast::Expr<()> {
    if let Some(label_selectors) = label_selectors {
        // An object without labels has no label at all: NotIn and DoesNotExist select it, so the guard is part of
        // each requirement, not of the whole selection.
        let labels_guard =
            kca_core::cedar_adapter::construct_exprs_extended_has::<ast::ExprBuilder<()>>(
                resource(),
                &NonEmpty::collect(["stored", "metadata", "labels"].map(SmolStr::new))
                    .expect("three parts"),
                None,
            );
        let labels_entity = resource()
            .get_attr("stored")
            .get_attr("metadata")
            .get_attr("labels");
        for label_selector in label_selectors {
            let label_expr =
                label_selector_to_expr(label_selector, labels_entity.clone(), labels_guard.clone());
            object_selected_expr = object_selected_expr.and(label_expr);
        }
    }
    object_selected_expr
}

fn label_selector_to_expr(
    label_selector: &k8s_authorizer::Selector,
    labels_entity: ast::Expr<()>,
    labels_guard: ast::Expr<()>,
) -> ast::Expr<()> {
    // As Kubernetes matches a label requirement (labels.Requirement.Matches in apimachinery labels/selector.go):
    // In and Exists need the label, NotIn and DoesNotExist are their negations, so they also select an object
    // without the label or without labels. A label with the value "" is set.
    let label = ast::Expr::val(label_selector.key.to_smolstr());
    // metadata has labels && labels.hasTag(key)
    let label_exists = labels_guard.and(labels_entity.clone().has_tag(label.clone()));
    let label_in = |values: &std::collections::HashSet<String>| {
        // TODO: We might want to optimize this when values.len() == 1 to use == or !=
        let specified_set =
            ast::Expr::set(values.iter().sorted().map(|v| ast::Expr::val(v.as_str())));
        // metadata has labels && labels.hasTag(key) && ["node1", "node2"].contains(labels.getTag(key))
        label_exists
            .clone()
            .and(specified_set.contains(labels_entity.clone().get_tag(label.clone())))
    };
    match &label_selector.op {
        k8s_authorizer::SelectorPredicate::Exists => label_exists,
        k8s_authorizer::SelectorPredicate::NotExists => label_exists.not(),
        k8s_authorizer::SelectorPredicate::In(values) => label_in(values),
        k8s_authorizer::SelectorPredicate::NotIn(values) => label_in(values).not(),
    }
}

trait WithExprBuilder: Sized {
    fn and<T: Into<ast::Expr<()>>>(self, other: T) -> Self;
    fn get_attr<T: Into<SmolStr>>(self, attr: T) -> Self;
    fn not(self) -> Self;
    fn contains<T: Into<ast::Expr<()>>>(self, value: T) -> Self;
    fn has_tag<T: Into<ast::Expr<()>>>(self, tag: T) -> Self;
    fn get_tag<T: Into<ast::Expr<()>>>(self, tag: T) -> Self;
}

impl WithExprBuilder for ast::Expr<()> {
    fn and<T: Into<ast::Expr<()>>>(self, other: T) -> Self {
        ast::Expr::and(self, other.into())
    }
    fn get_attr<T: Into<SmolStr>>(self, attr: T) -> Self {
        ast::Expr::get_attr(self, attr.into())
    }
    fn not(self) -> Self {
        ast::Expr::not(self)
    }
    fn contains<T: Into<ast::Expr<()>>>(self, value: T) -> Self {
        ast::Expr::contains(self, value.into())
    }
    fn has_tag<T: Into<ast::Expr<()>>>(self, tag: T) -> Self {
        ast::Expr::has_tag(self, tag.into())
    }
    fn get_tag<T: Into<ast::Expr<()>>>(self, tag: T) -> Self {
        ast::Expr::get_tag(self, tag.into())
    }
}

mod test {

    #[test]
    fn test_field_selector_to_expr() {
        use kca_core::k8s_authorizer;
        use kca_core::k8s_authorizer::StarWildcardStringSelector;
        use std::collections::HashSet;
        let tests = vec![
            (
                "metadata.name, with In predicate and leading dot",
                k8s_authorizer::Selector{
                    key: ".metadata.name".to_string(),
                    op: k8s_authorizer::SelectorPredicate::In(HashSet::from(["node1".to_string(), "node2".to_string()])),
                },
                None,
                StarWildcardStringSelector::Any,
                true,
                Some(r#"["node1", "node2"].contains(if true then resource.name else "")"#.to_string()),
            ),
            (
                "metadata.namespace, with In predicate and leading dot, for a namespace-scoped resource",
                k8s_authorizer::Selector{
                    key: ".metadata.namespace".to_string(),
                    op: k8s_authorizer::SelectorPredicate::In(HashSet::from(["ns1".to_string(), "ns2".to_string()])),
                },
                None,
                StarWildcardStringSelector::Any,
                true,
                Some(r#"["ns1", "ns2"].contains(if true then resource.namespace else "")"#.to_string()),
            ),
            (
                "metadata.namespace where the namespace is an entity (the generated schema): the entity of that name",
                k8s_authorizer::Selector{
                    key: "metadata.namespace".to_string(),
                    op: k8s_authorizer::SelectorPredicate::NotIn(HashSet::from(["ns1".to_string()])),
                },
                Some("k8s::Namespace"),
                StarWildcardStringSelector::Any,
                true,
                Some(r#"![k8s::Namespace::"ns1"].contains(if true then resource.namespace else k8s::Namespace::"")"#.to_string()),
            ),
            (
                "metadata.namespace, with In predicate and leading dot, for a cluster-scoped resource",
                k8s_authorizer::Selector{
                    key: ".metadata.namespace".to_string(),
                    op: k8s_authorizer::SelectorPredicate::In(HashSet::from(["ns1".to_string(), "ns2".to_string()])),
                },
                None,
                StarWildcardStringSelector::Any,
                false,
                Some(r#"["ns1", "ns2"].contains(if false then resource.namespace else "")"#.to_string()),
            ),
            (
                "spec.nodeName, with In predicate",
                k8s_authorizer::Selector{
                    key: ".spec.nodeName".to_string(),
                    op: k8s_authorizer::SelectorPredicate::In(HashSet::from(["node1".to_string(), "node2".to_string()])),
                },
                None,
                StarWildcardStringSelector::Exact("v1".to_string()),
                true,
                Some(r#"["node1", "node2"].contains(if (resource has stored) && (resource.stored has v1) && (resource.stored.v1 has spec) && (resource.stored.v1.spec has nodeName) then resource.stored.v1.spec.nodeName else "")"#.to_string()),
            ),
            (
                "spec.nodeName with NotIn also selects an object without the field",
                k8s_authorizer::Selector{
                    key: "spec.nodeName".to_string(),
                    op: k8s_authorizer::SelectorPredicate::NotIn(HashSet::from(["node1".to_string()])),
                },
                None,
                StarWildcardStringSelector::Exact("v1".to_string()),
                true,
                Some(r#"!["node1"].contains(if (resource has stored) && (resource.stored has v1) && (resource.stored.v1 has spec) && (resource.stored.v1.spec has nodeName) then resource.stored.v1.spec.nodeName else "")"#.to_string()),
            ),
            (
                "spec.nodeName with In and the empty value also selects an object without the field",
                k8s_authorizer::Selector{
                    key: "spec.nodeName".to_string(),
                    op: k8s_authorizer::SelectorPredicate::In(HashSet::from(["".to_string()])),
                },
                None,
                StarWildcardStringSelector::Exact("v1".to_string()),
                true,
                Some(r#"[""].contains(if (resource has stored) && (resource.stored has v1) && (resource.stored.v1 has spec) && (resource.stored.v1.spec has nodeName) then resource.stored.v1.spec.nodeName else "")"#.to_string()),
            ),
            (
                "spec.nodeName with NotIn and the empty value selects only objects that have the field",
                k8s_authorizer::Selector{
                    key: "spec.nodeName".to_string(),
                    op: k8s_authorizer::SelectorPredicate::NotIn(HashSet::from(["".to_string()])),
                },
                None,
                StarWildcardStringSelector::Exact("v1".to_string()),
                true,
                Some(r#"![""].contains(if (resource has stored) && (resource.stored has v1) && (resource.stored.v1 has spec) && (resource.stored.v1.spec has nodeName) then resource.stored.v1.spec.nodeName else "")"#.to_string()),
            ),
            (
                "metadata.namespace with NotIn selects every object of a cluster-scoped resource",
                k8s_authorizer::Selector{
                    key: "metadata.namespace".to_string(),
                    op: k8s_authorizer::SelectorPredicate::NotIn(HashSet::from(["ns1".to_string()])),
                },
                None,
                StarWildcardStringSelector::Any,
                false,
                Some(r#"!["ns1"].contains(if false then resource.namespace else "")"#.to_string()),
            ),
            (
                "metadata.namespace with NotIn reads the namespace of a namespaced resource",
                k8s_authorizer::Selector{
                    key: "metadata.namespace".to_string(),
                    op: k8s_authorizer::SelectorPredicate::NotIn(HashSet::from(["ns1".to_string()])),
                },
                None,
                StarWildcardStringSelector::Any,
                true,
                Some(r#"!["ns1"].contains(if true then resource.namespace else "")"#.to_string()),
            ),
            (
                "metadata.name with In and the empty value reads the name, which is always set",
                k8s_authorizer::Selector{
                    key: "metadata.name".to_string(),
                    op: k8s_authorizer::SelectorPredicate::In(HashSet::from(["".to_string()])),
                },
                None,
                StarWildcardStringSelector::Any,
                true,
                Some(r#"[""].contains(if true then resource.name else "")"#.to_string()),
            ),
            (
                "spec.nodeName, with In predicate, but unknown apiVersion",
                k8s_authorizer::Selector{
                    key: ".spec.nodeName".to_string(),
                    op: k8s_authorizer::SelectorPredicate::In(HashSet::from(["node1".to_string(), "node2".to_string()])),
                },
                None,
                StarWildcardStringSelector::Any,
                true,
                None,
            ),
        ];
        for (
            test_name,
            field_selector,
            namespace_type,
            api_version,
            namespace_scoped,
            expected_expr,
        ) in tests
        {
            println!("test_name: {test_name}");
            let got = super::field_selector_to_expr(
                &field_selector,
                namespace_type,
                &api_version,
                namespace_scoped,
            );
            if let Some(expr) = got.clone() {
                println!("got: {expr}");
            }
            assert_eq!(got.map(|e| e.to_string()), expected_expr);
        }
    }

    #[test]
    fn test_apply_label_selectors_to_expr() {
        use cedar_policy_core::ast;
        use kca_core::k8s_authorizer;
        use std::collections::HashSet;
        let tests = vec![
            (
                "Simple case, with In predicate",
                vec![k8s_authorizer::Selector {
                    key: "foo".to_string(),
                    op: k8s_authorizer::SelectorPredicate::In(HashSet::from([
                        "bar".to_string(),
                        "baz".to_string(),
                    ])),
                }],
                r#"true && ((resource has stored) && (resource.stored has metadata) && (resource.stored.metadata has labels) && resource.stored.metadata.labels.hasTag("foo") && ["bar", "baz"].contains(resource.stored.metadata.labels.getTag("foo")))"#,
            ),
            (
                "One In and one NotIn predicate: NotIn also selects an object without the label",
                vec![
                    k8s_authorizer::Selector {
                        key: "foo".to_string(),
                        op: k8s_authorizer::SelectorPredicate::In(HashSet::from([
                            "bar".to_string(),
                            "baz".to_string(),
                        ])),
                    },
                    k8s_authorizer::Selector {
                        key: "bar".to_string(),
                        op: k8s_authorizer::SelectorPredicate::NotIn(HashSet::from([
                            "qux".to_string(),
                            "quux".to_string(),
                        ])),
                    },
                ],
                r#"true && ((resource has stored) && (resource.stored has metadata) && (resource.stored.metadata has labels) && resource.stored.metadata.labels.hasTag("foo") && ["bar", "baz"].contains(resource.stored.metadata.labels.getTag("foo"))) && (!((resource has stored) && (resource.stored has metadata) && (resource.stored.metadata has labels) && resource.stored.metadata.labels.hasTag("bar") && ["quux", "qux"].contains(resource.stored.metadata.labels.getTag("bar"))))"#,
            ),
            (
                "DoesNotExist also selects an object that has no labels at all",
                vec![k8s_authorizer::Selector {
                    key: "foo".to_string(),
                    op: k8s_authorizer::SelectorPredicate::NotExists,
                }],
                r#"true && (!((resource has stored) && (resource.stored has metadata) && (resource.stored.metadata has labels) && resource.stored.metadata.labels.hasTag("foo")))"#,
            ),
        ];
        for (test_name, label_selectors, expected_expr) in tests {
            println!("test_name: {test_name}");
            let object_selected_expr =
                super::apply_label_selectors_to_expr(ast::Expr::val(true), Some(&label_selectors));
            println!("got: {object_selected_expr}");
            assert_eq!(
                remove_whitespace(object_selected_expr.to_string()),
                remove_whitespace(expected_expr.to_string())
            );
        }
    }

    /// Evaluates a selection expression against concrete entities (entity JSON with tags), as a policy condition.
    #[cfg(test)]
    fn holds(expr: &cedar_policy_core::ast::Expr<()>, entities: serde_json::Value) -> bool {
        use cedar_policy::{Authorizer, Context, Decision, Entities, PolicySet, Request};
        let policies: PolicySet = format!("permit(principal, action, resource) when {{ {expr} }};")
            .parse()
            .unwrap();
        let entities = Entities::from_json_value(entities, None).unwrap();
        let request = Request::new(
            r#"P::"p""#.parse().unwrap(),
            r#"A::"a""#.parse().unwrap(),
            r#"R::"r""#.parse().unwrap(),
            Context::empty(),
            None,
        )
        .unwrap();
        let response = Authorizer::new().is_authorized(&request, &policies, &entities);
        assert!(
            response.diagnostics().errors().next().is_none(),
            "{expr}: {response:?}"
        );
        response.decision() == Decision::Allow
    }

    /// Each operator holds where Kubernetes selects the object (labels.Requirement.Matches, fields hasTerm and
    /// notHasTerm with Set.Get giving "" for a missing key), and NotIn and DoesNotExist are the negations of In and
    /// Exists: for a label with the value "", an absent label, absent labels, and an absent field.
    #[test]
    fn negative_operators_are_the_negation_of_the_positive_ones() {
        use super::WithExprBuilder;
        use cedar_policy_core::ast;
        use kca_core::k8s_authorizer::{Selector, SelectorPredicate, StarWildcardStringSelector};
        use serde_json::json;
        use std::collections::HashMap;
        use std::collections::HashSet;
        let set = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<HashSet<_>>();
        let ops = |values: &[&str]| {
            [
                ("In", SelectorPredicate::In(set(values))),
                ("NotIn", SelectorPredicate::NotIn(set(values))),
                ("Exists", SelectorPredicate::Exists),
                ("DoesNotExist", SelectorPredicate::NotExists),
            ]
        };

        // labels: (object, k in (""), k in (v), k exists). The resource has the stored object's metadata, as the
        // residuals read it (resource.stored.metadata.labels).
        let metadata = |labels: Option<serde_json::Value>| {
            let mut metadata = json!({});
            let mut out = vec![];
            if let Some(tags) = labels {
                metadata = json!({"labels": {"__entity": {"type": "meta::Labels", "id": "l"}}});
                out.push(json!({"uid": {"type": "meta::Labels", "id": "l"}, "attrs": {}, "parents": [], "tags": tags}));
            }
            out.push(json!({"uid": {"type": "R", "id": "r"}, "attrs": {"stored": {"metadata": metadata}}, "parents": []}));
            serde_json::Value::Array(out)
        };
        let labels = [
            (
                "a label with the value \"\"",
                metadata(Some(json!({"k": ""}))),
                true,
                false,
                true,
            ),
            (
                "an absent label",
                metadata(Some(json!({"other": "v"}))),
                false,
                false,
                false,
            ),
            ("absent labels", metadata(None), false, false, false),
        ];
        let path =
            super::NonEmpty::collect(["stored", "metadata", "labels"].map(super::SmolStr::new))
                .unwrap();
        let labels_guard = kca_core::cedar_adapter::construct_exprs_extended_has::<
            ast::ExprBuilder<()>,
        >(super::resource(), &path, None);
        let labels_entity = super::resource()
            .get_attr("stored")
            .get_attr("metadata")
            .get_attr("labels");
        for (object, entities, in_empty, in_v, exists) in labels {
            for (values, want_in) in [(&[""][..], in_empty), (&["v"][..], in_v)] {
                let got: HashMap<&str, bool> = ops(values)
                    .into_iter()
                    .map(|(name, op)| {
                        let selector = Selector {
                            key: "k".to_string(),
                            op,
                        };
                        let e = super::label_selector_to_expr(
                            &selector,
                            labels_entity.clone(),
                            labels_guard.clone(),
                        );
                        (name, holds(&e, entities.clone()))
                    })
                    .collect();
                assert_eq!(got["In"], want_in, "{object}: In {values:?}");
                assert_eq!(got["NotIn"], !got["In"], "{object}: NotIn {values:?}");
                assert_eq!(got["Exists"], exists, "{object}: Exists");
                assert_eq!(
                    got["DoesNotExist"], !got["Exists"],
                    "{object}: DoesNotExist"
                );
            }
        }

        // fields: an absent field reads as ""
        // the stored object of the resource (resource.stored.v1)
        let node = |spec: serde_json::Value| json!([{"uid": {"type": "R", "id": "r"}, "attrs": {"stored": {"v1": spec}}, "parents": []}]);
        let fields = [
            (
                "a field with the value \"\"",
                node(json!({"spec": {"nodeName": ""}})),
                true,
            ),
            ("an absent field", node(json!({"spec": {}})), true),
            ("an absent parent of the field", node(json!({})), true),
            (
                "a field with a value",
                node(json!({"spec": {"nodeName": "n"}})),
                false,
            ),
        ];
        for (object, entities, in_empty) in fields {
            for (values, want_in) in [(&[""][..], in_empty), (&["m"][..], false)] {
                let eval = |op| {
                    let selector = Selector {
                        key: "spec.nodeName".to_string(),
                        op,
                    };
                    let e = super::field_selector_to_expr(
                        &selector,
                        None,
                        &StarWildcardStringSelector::Exact("v1".to_string()),
                        true,
                    )
                    .unwrap();
                    holds(&e, entities.clone())
                };
                let got_in = eval(SelectorPredicate::In(set(values)));
                assert_eq!(got_in, want_in, "{object}: In {values:?}");
                assert_eq!(
                    eval(SelectorPredicate::NotIn(set(values))),
                    !got_in,
                    "{object}: NotIn {values:?}"
                );
            }
        }
    }

    #[cfg(test)]
    fn remove_whitespace(current: String) -> String {
        current.chars().filter(|c| !c.is_whitespace()).collect()
    }
}
