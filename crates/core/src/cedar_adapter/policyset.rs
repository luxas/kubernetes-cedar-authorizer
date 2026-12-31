use std::{
    collections::HashMap,
    fmt::{Debug, Display},
    sync::Arc,
};

use cedar_policy_core::{
    ast::{self, Expr, ExprKind},
    tpe::{entities::PartialEntities, request::PartialRequest},
};

use super::{
    err::{EarlyEvaluationError, SchemaError},
    residual::PartialResponseNew,
};

use itertools::Itertools;

/// PolicySet is a newtype wrapping Cedar's ast::PolicySet, but adding three important invariants:
/// 1. Deny policies must never error, i.e. arithmetic and extension function calls cannot be used.
/// 2. Using "is k8s::Resource" in a policy is disallowed, as it would fail to match typed resources like "core::pods".
/// 3. Only static policies are allowed for now, i.e. policies that do not contain any slots. A template is refused,
///    linked or not.
///
/// The policies are kept as written, with `has a.b` desugared into `has` steps.
// TODO: Consider if it's worth taking the schema as a reference here, or just owning it.
#[derive(Clone)]
pub struct PolicySet {
    pub(super) policies: ast::PolicySet,
    schema: Arc<super::Schema>,
}

impl PolicySet {
    pub fn new(policies: &ast::PolicySet, schema: Arc<super::Schema>) -> Result<Self, SchemaError> {
        // INVARIANT: Make sure that there are no templates. `policies()` yields only linked policies, so an
        // unlinked template would otherwise load and never apply (a forbid template would not forbid). A linked
        // policy keeps its template in the same set, so this also refuses every policy with slots.
        if let Some(template) = policies.templates().map(|t| t.id()).min() {
            return Err(SchemaError::PolicyIsNotStatic(template.clone()));
        }
        for p in policies.policies() {
            // INVARIANT: Make sure that no deny policies could error.
            if p.effect() == ast::Effect::Forbid && Self::expr_could_error(&p.condition()) {
                // TODO: Instead of returning an error, we should just remove the policy, and return warnings about what policies were skipped.
                // The caller can then decide on how serious it is if some policy errored.
                return Err(SchemaError::PolicyCouldError(p.id().clone()));
            }

            // INVARIANT: Make sure that no policies (regardless of effect) contain "is k8s::Resource".
            if Self::expr_has_in_k8s_resource(&p.condition()) {
                return Err(SchemaError::IsK8sResourceDisallowed(p.id().clone()));
            }

            // INVARIANT: The id of each policy makes a condition id the API server takes (`validateConditions`).
            if !super::is_label_key_name(p.id().as_ref()) {
                return Err(SchemaError::PolicyIdIsNotAConditionId(p.id().clone()));
            }

            // INVARIANT: Make sure that there are no 'resource.<attr> like "*"' expressions.
            // Also make sure that when like is used, it can only match prefix or suffixes.
            // TODO: This is not yet implemented.
        }

        // The policies as written, with `has a.b` desugared.
        let substituted_policies = ast::PolicySet::try_from_iter(policies.policies().map(|p| {
            ast::Policy::from_when_clause(
                p.effect(),
                schema.desugar_extended_has(&p.condition()),
                p.id().clone(),
                p.loc().cloned(),
            )
        }))?;

        Ok(Self {
            policies: substituted_policies,
            schema,
        })
    }

    /// Parses the policies in Cedar syntax, and refuses them as [`PolicySet::new`] does.
    pub fn from_str(s: &str, schema: Arc<super::Schema>) -> Result<Self, SchemaError> {
        let policies: cedar_policy::PolicySet = s
            .parse()
            .map_err(|e: cedar_policy::ParseErrors| SchemaError::Parse(e.to_string()))?;
        Self::new(policies.as_ref(), schema)
    }

    /// The same policies with each condition mapped by `f`.
    pub(super) fn map_conditions(&self, f: impl Fn(&Expr) -> Expr) -> Result<Self, SchemaError> {
        let policies = ast::PolicySet::try_from_iter(self.policies.policies().map(|p| {
            // A residual policy has no scope constraints: its whole condition is the `when` clause.
            let when = p
                .non_scope_constraints()
                .cloned()
                .unwrap_or_else(|| Expr::val(true));
            ast::Policy::from_when_clause(p.effect(), f(&when), p.id().clone(), p.loc().cloned())
        }))?;
        Ok(Self {
            policies,
            schema: self.schema.clone(),
        })
    }

    pub fn schema(&self) -> Arc<super::Schema> {
        self.schema.clone()
    }

    pub fn schema_ref(&self) -> &super::Schema {
        self.schema.as_ref()
    }

    /// expr_could_error checks if an expression could error, i.e. if it contains an arithmetic or extension function call.
    /// This is used to ensure that all deny policies are always true, i.e. they do not error.
    fn expr_could_error(expr: &Expr) -> bool {
        match expr.expr_kind() {
            ExprKind::And { left, right } => {
                Self::expr_could_error(left) || Self::expr_could_error(right)
            }
            ExprKind::BinaryApp { op, arg1, arg2 } => match op {
                // Arithmetic operations could error
                ast::BinaryOp::Add => true,
                ast::BinaryOp::Mul => true,
                ast::BinaryOp::Sub => true,

                // These operations only error if their sub-expr does
                ast::BinaryOp::Contains => {
                    Self::expr_could_error(arg1) || Self::expr_could_error(arg2)
                }
                ast::BinaryOp::ContainsAll => {
                    Self::expr_could_error(arg1) || Self::expr_could_error(arg2)
                }
                ast::BinaryOp::ContainsAny => {
                    Self::expr_could_error(arg1) || Self::expr_could_error(arg2)
                }
                ast::BinaryOp::Eq => Self::expr_could_error(arg1) || Self::expr_could_error(arg2),
                ast::BinaryOp::GetTag => {
                    Self::expr_could_error(arg1) || Self::expr_could_error(arg2)
                }
                ast::BinaryOp::HasTag => {
                    Self::expr_could_error(arg1) || Self::expr_could_error(arg2)
                }
                ast::BinaryOp::In => Self::expr_could_error(arg1) || Self::expr_could_error(arg2),
                ast::BinaryOp::Less => Self::expr_could_error(arg1) || Self::expr_could_error(arg2),
                ast::BinaryOp::LessEq => {
                    Self::expr_could_error(arg1) || Self::expr_could_error(arg2)
                }
            },
            // Extension functions could error
            ExprKind::ExtensionFunctionApp { .. } => true,

            ExprKind::GetAttr { expr, .. } => Self::expr_could_error(expr),
            ExprKind::HasAttr { expr, .. } | ExprKind::ExtHasAttr { expr, .. } => {
                Self::expr_could_error(expr)
            }

            ExprKind::If {
                test_expr,
                then_expr,
                else_expr,
            } => {
                Self::expr_could_error(test_expr)
                    || Self::expr_could_error(then_expr)
                    || Self::expr_could_error(else_expr)
            }
            ExprKind::Is { expr, .. } => Self::expr_could_error(expr),
            ExprKind::Like { expr, .. } => Self::expr_could_error(expr),
            ExprKind::Or { left, right } => {
                Self::expr_could_error(left) || Self::expr_could_error(right)
            }
            ExprKind::Record(attrs) => attrs.iter().any(|(_, e)| Self::expr_could_error(e)),

            ExprKind::Set(items) => items.iter().any(Self::expr_could_error),
            ExprKind::UnaryApp { op, arg } => match op {
                ast::UnaryOp::IsEmpty => Self::expr_could_error(arg),
                ast::UnaryOp::Neg => true, // TODO: Could this error?
                ast::UnaryOp::Not => Self::expr_could_error(arg),
            },
            ExprKind::Var(_) => false,
            ExprKind::Lit(_) => false,
            ExprKind::Slot(_) => false,
            ExprKind::Unknown(_) => false,
        }
    }

    fn expr_has_in_k8s_resource(expr: &Expr) -> bool {
        match expr.expr_kind() {
            ExprKind::And { left, right } => {
                Self::expr_has_in_k8s_resource(left) || Self::expr_has_in_k8s_resource(right)
            }
            ExprKind::BinaryApp { arg1, arg2, .. } => {
                Self::expr_has_in_k8s_resource(arg1) || Self::expr_has_in_k8s_resource(arg2)
            }
            ExprKind::ExtensionFunctionApp { args, .. } => {
                args.iter().any(Self::expr_has_in_k8s_resource)
            }
            ExprKind::GetAttr { expr, .. } => Self::expr_has_in_k8s_resource(expr),
            ExprKind::HasAttr { expr, .. } | ExprKind::ExtHasAttr { expr, .. } => {
                Self::expr_has_in_k8s_resource(expr)
            }

            ExprKind::If {
                test_expr,
                then_expr,
                else_expr,
            } => {
                Self::expr_has_in_k8s_resource(test_expr)
                    || Self::expr_has_in_k8s_resource(then_expr)
                    || Self::expr_has_in_k8s_resource(else_expr)
            }
            ExprKind::Is { expr, entity_type } => {
                Self::expr_has_in_k8s_resource(expr)
                    || match entity_type {
                        ast::EntityType::EntityType(name) => name.to_string() == "k8s::Resource",
                    }
            }
            ExprKind::Like { expr, .. } => Self::expr_has_in_k8s_resource(expr),
            ExprKind::Or { left, right } => {
                Self::expr_has_in_k8s_resource(left) || Self::expr_has_in_k8s_resource(right)
            }
            ExprKind::Record(attrs) => attrs.iter().any(|(_, e)| Self::expr_has_in_k8s_resource(e)),

            ExprKind::Set(items) => items.iter().any(Self::expr_has_in_k8s_resource),
            ExprKind::UnaryApp { arg, .. } => Self::expr_has_in_k8s_resource(arg),
            ExprKind::Var(_) => false,
            ExprKind::Lit(_) => false,
            ExprKind::Slot(_) => false,
            ExprKind::Unknown(_) => false,
        }
    }

    /// Whether a condition reads the attribute `attr` (`request` or `stored`) of the resource. As in
    /// [`Self::reads_body`], any attribute of that name counts, whatever expression it is read from (an if or a
    /// record can reach the resource), which over-approximates and fails closed.
    pub(super) fn reads_resource_attr(&self, attr: &str) -> bool {
        self.policies.policies().any(|p| {
            p.condition().subexpressions().any(|e| match e.expr_kind() {
                ExprKind::GetAttr { attr: a, .. } | ExprKind::HasAttr { attr: a, .. } => a == attr,
                _ => false,
            })
        })
    }

    /// Whether expr reads resource.request or resource.stored (or asks whether they are there). Any attribute
    /// named request or stored counts, whatever expression it is read from: resource can also be reached through
    /// an if or a record ({r: resource}.r.request). This over-approximates (a nested record field with that name
    /// counts too), which fails closed: the caller answers NoOpinion.
    fn reads_body(expr: &Expr) -> bool {
        expr.subexpressions().any(|e| match e.expr_kind() {
            ExprKind::GetAttr { attr, .. } | ExprKind::HasAttr { attr, .. } => {
                attr == "request" || attr == "stored"
            }
            _ => false,
        })
    }

    /// expr made true wherever its value could depend on the request or stored object, so that a policy that
    /// would read them applies whatever they hold. Structure is kept only where it is monotone: `&&`, `||`, and
    /// the branches of an `if` whose test does not read the body. An `if` whose test reads the body may take
    /// either branch, so it becomes `then || else`. Any other node that reads the body anywhere inside it (`!`,
    /// `==`, comparisons, `contains`, `like`, `has`, calls, records, sets, ...) becomes `true` as a whole. This is a
    /// deliberate over-approximation that fails closed: a policy it keeps as applying gives NoOpinion.
    fn without_body(expr: &Expr) -> Expr {
        if !Self::reads_body(expr) {
            return expr.clone();
        }
        match expr.expr_kind() {
            ExprKind::And { left, right } => {
                Expr::and(Self::without_body(left), Self::without_body(right))
            }
            ExprKind::Or { left, right } => {
                Expr::or(Self::without_body(left), Self::without_body(right))
            }
            ExprKind::If {
                test_expr,
                then_expr,
                else_expr,
            } if Self::reads_body(test_expr) => {
                Expr::or(Self::without_body(then_expr), Self::without_body(else_expr))
            }
            ExprKind::If {
                test_expr,
                then_expr,
                else_expr,
            } => Expr::ite(
                test_expr.as_ref().clone(),
                Self::without_body(then_expr),
                Self::without_body(else_expr),
            ),
            _ => Expr::val(true),
        }
    }

    /// Whether a policy that reads resource.request or resource.stored can apply to this request whatever the
    /// object holds. The authorizer asks this when it cannot build the object of the request (the connect options
    /// of a connect subresource are records, not entities): such a policy would otherwise never see the object.
    /// An evaluation error counts as yes.
    pub fn reads_an_object_not_built_in(
        &self,
        request: &PartialRequest,
        entities: &PartialEntities,
    ) -> bool {
        // The policies that read the request or stored object, with each part of their condition that reads it
        // replaced by true. shortcut: built for each such request, which only a connect type with a policy on its
        // body reaches; keep them in the policy set if that gets frequent.
        let Ok(body_readers) = ast::PolicySet::try_from_iter(
            self.policies
                .policies()
                .filter(|p| Self::reads_body(&p.condition()))
                .map(|p| {
                    ast::Policy::from_when_clause(
                        p.effect(),
                        Self::without_body(&p.condition()),
                        p.id().clone(),
                        p.loc().cloned(),
                    )
                }),
        ) else {
            return true;
        };
        if body_readers.is_empty() {
            return false;
        }
        match cedar_policy_core::tpe::is_authorized(
            &body_readers,
            request,
            entities,
            self.schema.as_ref().as_ref(),
        ) {
            Ok(res) => {
                res.false_permits().count() + res.false_forbids().count()
                    < body_readers.policies().count()
            }
            Err(_) => true,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.policies.is_empty()
    }

    /// Merges this `PolicySet` with another `PolicySet`.
    /// This `PolicySet` is modified while the other `PolicySet`
    /// remains unchanged.
    ///
    /// The flag `rename_duplicates` controls the expected behavior
    /// when a `PolicyID` in this and the other `PolicySet` conflict.
    ///
    /// When `rename_duplicates` is false, conflicting `PolicyID`s result
    /// in a occupied `PolicySetError`.
    ///
    /// Otherwise, when `rename_duplicates` is true, conflicting `PolicyID`s from
    /// the other `PolicySet` are automatically renamed to avoid conflict.
    /// This renaming is returned as a Hashmap from the old `PolicyID` to the
    /// renamed `PolicyID`.
    pub fn merge_policyset(
        &mut self,
        other: &PolicySet,
        rename_duplicates: bool,
    ) -> Result<HashMap<ast::PolicyID, ast::PolicyID>, ast::PolicySetError> {
        self.policies
            .merge_policyset(other.as_ref(), rename_duplicates)
            .map(|renames| renames.into_iter().collect())
    }

    pub(super) fn tpe<'a>(
        &'a self,
        request: &'a PartialRequest,
        entities: &'a PartialEntities,
    ) -> Result<PartialResponseNew<'a>, EarlyEvaluationError> {
        use cedar_policy_core::tpe::is_authorized;
        let res: cedar_policy_core::tpe::response::Response<'a> = is_authorized(
            &self.policies,
            request,
            entities,
            self.schema.as_ref().as_ref(),
        )?;

        // TODO: Add res.is_error() instead of this matches!()
        let erroring_forbids = res
            .error_forbids()
            .map(|p| p.get_policy_id().clone())
            .collect::<Vec<_>>();
        if !erroring_forbids.is_empty() {
            return Err(EarlyEvaluationError::PolicyCouldError(erroring_forbids));
        }

        // TODO: Surface erroring allow policies better.
        Ok(PartialResponseNew {
            schema: self.schema.clone(),
            tpe_response: res,
        })
    }
}

impl AsRef<ast::PolicySet> for PolicySet {
    fn as_ref(&self) -> &ast::PolicySet {
        &self.policies
    }
}

impl TryFrom<PolicySet> for cedar_policy::PolicySet {
    type Error = cedar_policy::PolicySetError;
    fn try_from(ps: PolicySet) -> Result<Self, Self::Error> {
        Ok(ps.policies.into())
    }
}

impl Display for PolicySet {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.is_empty() {
            write!(f, "<empty policyset>")
        } else {
            write!(f, "{}", self.policies.static_policies().join("\n"),)
        }
    }
}

impl Debug for PolicySet {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(&self, f)
    }
}

// TODO: This needs better thought, as it's not really a good idea to compare policies by string equality.
impl PartialEq for PolicySet {
    fn eq(&self, other: &Self) -> bool {
        self.policies.to_string() == other.policies.to_string()
            && self.schema.get_fragment() == other.schema.get_fragment()
    }
}

/*#[derive(Serialize, Deserialize)]
struct PartialEntityWithDebug {
    uid: ast::EntityUID,
    attrs: BTreeMap<SmolStr, ast::Value>,
    ancestors: Option<HashSet<ast::EntityUID>>,
    tags: Option<BTreeMap<SmolStr, ast::Value>>,
}*/

mod test {
    #[test]
    fn test_expr_has_in_k8s_resource() {
        use super::PolicySet;
        use cedar_policy_core::ast::Expr;

        // Walk the AST regardless of the actual values, in a nested way.
        let expr: Expr<()> = r#"false && (true || resource is k8s::Resource)"#.parse().unwrap();
        assert!(PolicySet::expr_has_in_k8s_resource(&expr));

        let expr: Expr<()> = r#"(resource is k8s::Resource || true) && false"#.parse().unwrap();
        assert!(PolicySet::expr_has_in_k8s_resource(&expr));

        let expr: Expr<()> = r#"resource.apiGroup == "foo""#.parse().unwrap();
        assert!(!PolicySet::expr_has_in_k8s_resource(&expr));

        let expr: Expr<()> = r#"resource is k8s::nonresource::NonResourceURL"#.parse().unwrap();
        assert!(!PolicySet::expr_has_in_k8s_resource(&expr));

        let expr: Expr<()> = r#"(if resource is k8s::Resource then resource else resource) is k8s::nonresource::NonResourceURL"#.parse().unwrap();
        assert!(PolicySet::expr_has_in_k8s_resource(&expr));
    }

    #[cfg(test)]
    fn load_set(
        policies: &cedar_policy::PolicySet,
    ) -> Result<super::PolicySet, super::SchemaError> {
        use cedar_policy_core::extensions::Extensions;
        use cedar_policy_core::validator::json_schema::Fragment;
        use std::sync::Arc;

        let (fragment, _warnings) = Fragment::from_cedarschema_str(
            include_str!("../../../../demo/e2e.cedarschema"),
            Extensions::all_available(),
        )
        .unwrap();
        let schema = Arc::new(super::super::Schema::new(fragment).unwrap());
        super::PolicySet::new(policies.as_ref(), schema)
    }

    #[cfg(test)]
    fn load(policies: &str) -> Result<super::PolicySet, super::SchemaError> {
        load_set(&policies.parse().unwrap())
    }

    /// A forbid that errors when it is evaluated would not apply, so a forbid that could error is refused when
    /// the policies are loaded. A permit may: an error only makes it not allow.
    #[test]
    fn a_forbid_that_could_error_is_refused() {
        use super::SchemaError;

        let arithmetic = r#"forbid(principal, action, resource) when { 1 + 1 == 2 };"#;
        assert!(matches!(
            load(arithmetic),
            Err(SchemaError::PolicyCouldError(_))
        ));
        let extension_call =
            r#"forbid(principal, action, resource) when { ip("10.0.0.1").isLoopback() };"#;
        assert!(matches!(
            load(extension_call),
            Err(SchemaError::PolicyCouldError(_))
        ));
        // Also inside a `has` of a path (`ExtHasAttr`).
        let in_a_path = r#"forbid(principal, action, resource) when { (if 1 + 1 == 2 then resource else resource) has stored.v1 };"#;
        assert!(matches!(
            load(in_a_path),
            Err(SchemaError::PolicyCouldError(_))
        ));
        assert!(load(r#"permit(principal, action, resource) when { 1 + 1 == 2 };"#).is_ok());
        assert!(
            load(r#"forbid(principal, action, resource) when { principal has username };"#).is_ok()
        );
    }

    /// A template is refused: unlinked, it would never apply.
    #[test]
    fn a_template_is_refused() {
        use super::SchemaError;

        for template in [
            r#"permit(principal == ?principal, action, resource);"#,
            r#"forbid(principal, action, resource in ?resource);
            permit(principal, action, resource);"#,
        ] {
            assert!(
                matches!(load(template), Err(SchemaError::PolicyIsNotStatic(_))),
                "{template}"
            );
        }
    }

    #[test]
    fn a_linked_template_is_refused() {
        use super::SchemaError;
        use cedar_policy::{EntityUid, PolicyId, SlotId, Template};
        use std::collections::HashMap;

        let mut policies = cedar_policy::PolicySet::new();
        let template = Template::parse(
            Some(PolicyId::new("template")),
            r#"forbid(principal == ?principal, action, resource);"#,
        )
        .unwrap();
        policies.add_template(template).unwrap();
        let user: EntityUid = r#"k8s::User::"alice""#.parse().unwrap();
        policies
            .link(
                PolicyId::new("template"),
                PolicyId::new("linked"),
                HashMap::from([(SlotId::principal(), user)]),
            )
            .unwrap();
        assert!(matches!(
            load_set(&policies),
            Err(SchemaError::PolicyIsNotStatic(_))
        ));
    }

    #[test]
    fn a_policy_about_the_untyped_resource_type_is_refused() {
        use super::SchemaError;

        assert!(matches!(
            load(r#"permit(principal, action, resource) when { resource is k8s::Resource };"#),
            Err(SchemaError::IsK8sResourceDisallowed(_))
        ));
        // Also inside a `has` of a path (`ExtHasAttr`).
        assert!(matches!(
            load(
                r#"permit(principal, action, resource) when { (if resource is k8s::Resource then resource else resource) has stored.v1 };"#
            ),
            Err(SchemaError::IsK8sResourceDisallowed(_))
        ));
    }
    /// The condition of a policy has the id `kubernetes.cedarpolicy.com/<policy id>`, and the API server refuses a
    /// map with an id that is not a label key. A policy whose id cannot make one is refused when it is loaded.
    #[test]
    fn a_policy_whose_id_cannot_be_a_condition_id_is_refused() {
        use super::SchemaError;
        use cedar_policy_core::ast;
        use cedar_policy_core::extensions::Extensions;
        use cedar_policy_core::validator::json_schema::Fragment;
        use std::sync::Arc;

        let (fragment, _warnings) = Fragment::from_cedarschema_str(
            include_str!("../../../../demo/e2e.cedarschema"),
            Extensions::all_available(),
        )
        .unwrap();
        let schema = Arc::new(super::super::Schema::new(fragment).unwrap());
        let with_id = |id: &str| {
            let policy = cedar_policy_core::parser::parse_policy(
                Some(ast::PolicyID::from_string(id)),
                "permit(principal, action, resource);",
            )
            .unwrap();
            let policies = ast::PolicySet::try_from_iter([policy.into()]).unwrap();
            super::PolicySet::new(&policies, schema.clone())
        };
        assert!(with_id("policy0").is_ok());
        assert!(with_id("a-policy_with.dots").is_ok());
        assert!(with_id(&"p".repeat(63)).is_ok());
        for id in [
            "",
            "not a label",
            "-policy",
            "policy-",
            &"p".repeat(64),
            "pölicy",
            "a/b",
        ] {
            assert!(
                matches!(with_id(id), Err(SchemaError::PolicyIdIsNotAConditionId(_))),
                "{id:?} is refused"
            );
        }
        // Ids from the policy file are policy0, policy1, ... and always taken.
        assert_eq!(
            super::super::condition_id(&ast::PolicyID::from_string("policy14")),
            "kubernetes.cedarpolicy.com/policy14"
        );
    }
}
