use std::sync::Arc;

use cedar_policy_core::ast;
use cedar_policy_core::{
    ast::Annotations,
    tpe,
    tpe::residual::{Residual, ResidualKind},
};

use super::EarlyEvaluationError;
use crate::decision::{self, Effect, Outcome, Permits, PolicyId, ResidualPolicy, ResidualState};

#[derive(Clone)]
pub(super) struct PartialResponseNew<'a> {
    pub(super) schema: Arc<super::Schema>,
    pub tpe_response: tpe::response::Response<'a>,
}

/// The answer of the policies, before the adapter adds what the residual policies are about.
pub(super) enum Decided {
    Deny(Vec<PolicyId>),
    Conditional(super::PolicySet),
    Allow(Vec<PolicyId>),
    NoOpinion,
}

impl<'a> PartialResponseNew<'a> {
    /// The state of each policy that partial evaluation did not drop: forbids first, then permits, each in the order
    /// of the response.
    pub(super) fn residual_policies(&self) -> Vec<ResidualPolicy> {
        let resp = &self.tpe_response;
        let id =
            |p: &tpe::response::ResidualPolicy| AsRef::<str>::as_ref(p.get_policy_id()).to_string();
        let residual = |effect: Effect, p: &tpe::response::ResidualPolicy| ResidualPolicy {
            id: id(p),
            effect,
            state: match residual_bool_value_ignoring_potential_errors(p.as_residual()) {
                Ok(Some(false)) => ResidualState::False,
                Ok(Some(true) | None) => ResidualState::Residual,
                Err(_) => ResidualState::Error,
            },
        };
        let with_state = |effect: Effect, state: ResidualState| {
            move |p: &tpe::response::ResidualPolicy| ResidualPolicy {
                id: id(p),
                effect,
                state,
            }
        };
        // What the fork called the non-trivial policies is the residual and the error ones here.
        resp.true_forbids()
            .map(with_state(Effect::Forbid, ResidualState::True))
            .chain(resp.residual_forbids().map(|p| residual(Effect::Forbid, p)))
            .chain(
                resp.error_forbids()
                    .map(with_state(Effect::Forbid, ResidualState::Error)),
            )
            .chain(
                resp.true_permits()
                    .map(with_state(Effect::Permit, ResidualState::True)),
            )
            .chain(resp.residual_permits().map(|p| residual(Effect::Permit, p)))
            .chain(
                resp.error_permits()
                    .map(with_state(Effect::Permit, ResidualState::Error)),
            )
            .collect()
    }

    /// The answer: the rule of [`crate::decision`], on the state of each policy.
    pub(super) fn decision(&self) -> Result<Decided, super::SchemaError> {
        let policies = self.residual_policies();
        let ids =
            |ids: Vec<&str>| -> Vec<PolicyId> { ids.into_iter().map(PolicyId::from).collect() };
        let outcome = decision::decide(&policies).map_err(|decision::UnexpectedResidualForm| {
            EarlyEvaluationError::UnexpectedResidualForm
        })?;
        Ok(match outcome {
            Outcome::Deny(forbids) => Decided::Deny(ids(forbids)),
            Outcome::Allow(permits) => Decided::Allow(ids(permits)),
            Outcome::NoOpinion => Decided::NoOpinion,
            Outcome::Conditional { forbids, permits } => {
                let mut residual_policies = self.residual_policy_set(&forbids)?;
                let permits = match permits {
                    // A permit that is true stands in the conditions as `permit when { true }`.
                    Permits::True(permit_ids) => super::PolicySet::new(
                        &ast::PolicySet::try_from_iter(permit_ids.into_iter().map(|id| {
                            ast::Policy::from_when_clause_annos(
                                ast::Effect::Permit,
                                ast::Expr::val(true).into(),
                                ast::PolicyID::from_string(id),
                                None,
                                Annotations::new().into(),
                            )
                        }))?,
                        self.schema.clone(),
                    )?,
                    Permits::Residual(permit_ids) => self.residual_policy_set(&permit_ids)?,
                };
                if residual_policies.is_empty() {
                    residual_policies = permits;
                } else {
                    residual_policies.merge_policyset(&permits, false)?; // TODO: Figure out how to handle policy IDs
                }
                Decided::Conditional(residual_policies)
            }
        })
    }

    /// The residual policies with these ids, in this order.
    fn residual_policy_set(&self, ids: &[&str]) -> Result<super::PolicySet, super::SchemaError> {
        let ps = ast::PolicySet::try_from_iter(ids.iter().map(|id| {
            ast::Policy::from(
                self.tpe_response
                    .get_residual_policy(&ast::PolicyID::from_string(*id))
                    .cloned()
                    .expect("INVARIANT: the ids are of residual policies of this response"),
            )
        }))?;
        super::PolicySet::new(&ps, self.schema.clone())
    }
}

// TODO: We could probably already rely on the TPE to have validated all of this correctly,
// and just return None if the residual form is unexpected, it "shouldn't" happen.
fn residual_bool_value_ignoring_potential_errors(
    r: &Residual,
) -> Result<Option<bool>, super::EarlyEvaluationError> {
    Ok(match r {
        Residual::Partial { kind, .. } => match kind {
            // Always boolean return-value expressions
            ResidualKind::And { left, right } => match (
                residual_bool_value_ignoring_potential_errors(left)?,
                residual_bool_value_ignoring_potential_errors(right)?,
            ) {
                (Some(true), Some(true)) => Some(true),
                (Some(false), _) | (_, Some(false)) => Some(false),
                (None, _) | (_, None) => None,
            },
            ResidualKind::Or { left, right } => match (
                residual_bool_value_ignoring_potential_errors(left)?,
                residual_bool_value_ignoring_potential_errors(right)?,
            ) {
                (Some(true), _) | (_, Some(true)) => Some(true),
                (Some(false), Some(false)) => Some(false),
                (None, _) | (_, None) => None,
            },

            ResidualKind::HasAttr { .. } | ResidualKind::ExtHasAttr { .. } => None,
            ResidualKind::Is { .. } => None,
            ResidualKind::Like { .. } => None,

            // Potentially boolean return-value expressions
            ResidualKind::If {
                then_expr,
                else_expr,
                ..
            } => match (
                residual_bool_value_ignoring_potential_errors(then_expr)?,
                residual_bool_value_ignoring_potential_errors(else_expr)?,
            ) {
                (Some(true), Some(true)) => Some(true),
                (Some(false), Some(false)) => Some(false),
                _ => None,
            },
            ResidualKind::BinaryApp { op, .. } => match op {
                ast::BinaryOp::Contains => None,
                ast::BinaryOp::ContainsAll => None,
                ast::BinaryOp::ContainsAny => None,
                ast::BinaryOp::Eq => None,
                ast::BinaryOp::HasTag => None,
                ast::BinaryOp::In => None,
                ast::BinaryOp::Less => None,
                ast::BinaryOp::LessEq => None,

                // Non-boolean return values error; this function should only be called on boolean-typed residuals
                ast::BinaryOp::Add => return Err(EarlyEvaluationError::UnexpectedResidualForm),
                ast::BinaryOp::Mul => return Err(EarlyEvaluationError::UnexpectedResidualForm),
                ast::BinaryOp::Sub => return Err(EarlyEvaluationError::UnexpectedResidualForm),
                ast::BinaryOp::GetTag => return Err(EarlyEvaluationError::UnexpectedResidualForm),
            },
            ResidualKind::UnaryApp { op, arg } => match op {
                ast::UnaryOp::Not => match residual_bool_value_ignoring_potential_errors(arg)? {
                    Some(true) => Some(false),
                    Some(false) => Some(true),
                    None => None,
                },
                ast::UnaryOp::IsEmpty => None,
                // Non-boolean return values error; this function should only be called on boolean-typed residuals
                ast::UnaryOp::Neg => return Err(EarlyEvaluationError::UnexpectedResidualForm),
            },

            // Non-boolean return values error; this function should only be called on boolean-typed residuals
            ResidualKind::GetAttr { .. } => {
                return Err(EarlyEvaluationError::UnexpectedResidualForm)
            }
            ResidualKind::ExtensionFunctionApp { .. } => {
                return Err(EarlyEvaluationError::UnexpectedResidualForm)
            }
            ResidualKind::Var(_) => return Err(EarlyEvaluationError::UnexpectedResidualForm),
            ResidualKind::Record(_) => return Err(EarlyEvaluationError::UnexpectedResidualForm),
            ResidualKind::Set(_) => return Err(EarlyEvaluationError::UnexpectedResidualForm),
        },
        Residual::Concrete { value, .. } => match value.value_kind() {
            ast::ValueKind::Lit(ast::Literal::Bool(true)) => Some(true),
            ast::ValueKind::Lit(ast::Literal::Bool(false)) => Some(false),
            _ => return Err(EarlyEvaluationError::UnexpectedResidualForm),
        },
        Residual::Error(_) => return Err(EarlyEvaluationError::UnexpectedResidualForm),
    })
}
