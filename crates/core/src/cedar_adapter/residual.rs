use std::collections::HashMap;
use std::sync::Arc;

use cedar_policy_core::ast::{self, EntityUID};
use cedar_policy_core::{
    ast::Annotations,
    tpe,
    tpe::residual::{Residual, ResidualKind},
};

use super::EarlyEvaluationError;
use crate::decision::{self, Effect, Outcome, Permits, ResidualPolicy, ResidualState};

#[derive(Clone)]
pub struct PartialResponseNew<'a> {
    pub(super) schema: Arc<super::Schema>,
    pub tpe_response: tpe::response::Response<'a>,
}

// TODO: Make cloning O(1) using Arc?
pub enum DetailedDecision {
    // If the request is denied with this non-empty enum, then at least one deny rule matched
    Deny(Vec<ast::PolicyID>),
    // If we got to conditional, then either we got a conditional deny policy and at least some true or conditional allow policies.
    Conditional(super::PolicySet, HashMap<String, EntityUID>),
    // If we are allowed, then we know that there were no deny policies that were either true or residual that did not fold to false,
    // AND we had at least one allow policy that was always true.
    Allow(Vec<ast::PolicyID>),
    // No allow rule matched
    NoOpinion,
}

impl<'a> PartialResponseNew<'a> {
    /// The state of each policy that partial evaluation did not drop: forbids first, then permits, each in the order
    /// of the response.
    pub fn residual_policies(&self) -> Vec<ResidualPolicy> {
        let resp = &self.tpe_response;
        let residual = |effect: Effect, id: &ast::PolicyID| ResidualPolicy {
            id: AsRef::<str>::as_ref(id).to_string(),
            effect,
            state: match resp
                .get_residual(id)
                .map(residual_bool_value_ignoring_potential_errors)
            {
                Some(Ok(Some(false))) => ResidualState::False,
                Some(Ok(Some(true) | None)) => ResidualState::Residual,
                Some(Err(_)) | None => ResidualState::Error,
            },
        };
        let satisfied = |effect: Effect, id: &ast::PolicyID| ResidualPolicy {
            id: AsRef::<str>::as_ref(id).to_string(),
            effect,
            state: ResidualState::True,
        };
        resp.satisfied_forbids()
            .map(|id| satisfied(Effect::Forbid, id))
            .chain(
                resp.non_trival_forbids()
                    .map(|id| residual(Effect::Forbid, id)),
            )
            .chain(
                resp.satisfied_permits()
                    .map(|id| satisfied(Effect::Permit, id)),
            )
            .chain(
                resp.non_trival_permits()
                    .map(|id| residual(Effect::Permit, id)),
            )
            .collect()
    }

    /// The answer: the rule of [`crate::decision`], on the state of each policy.
    pub fn decision(&self) -> Result<DetailedDecision, super::SchemaError> {
        let policies = self.residual_policies();
        let ids = |ids: Vec<&str>| -> Vec<ast::PolicyID> {
            ids.into_iter().map(ast::PolicyID::from_string).collect()
        };
        let outcome = decision::decide(&policies).map_err(|decision::UnexpectedResidualForm| {
            EarlyEvaluationError::UnexpectedResidualForm
        })?;
        Ok(match outcome {
            Outcome::Deny(forbids) => DetailedDecision::Deny(ids(forbids)),
            Outcome::Allow(permits) => DetailedDecision::Allow(ids(permits)),
            Outcome::NoOpinion => DetailedDecision::NoOpinion,
            Outcome::Conditional { forbids, permits } => {
                let mut residual_policies = self.residual_policy_set(&forbids)?;
                let permits = match permits {
                    // A permit that is true stands in the conditions as `permit when { true }`.
                    Permits::True(permit_ids) => super::PolicySet::new(
                        &ast::PolicySet::try_from_iter(ids(permit_ids).into_iter().map(|id| {
                            ast::Policy::from_when_clause_annos(
                                ast::Effect::Permit,
                                ast::Expr::val(true).into(),
                                id,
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
                DetailedDecision::Conditional(residual_policies, HashMap::new())
            }
        })
    }

    /// The residual policies with these ids, in this order.
    fn residual_policy_set(&self, ids: &[&str]) -> Result<super::PolicySet, super::SchemaError> {
        let residuals = self.tpe_response.residual_policies();
        let ps = ast::PolicySet::try_from_iter(ids.iter().map(|id| {
            residuals
                .iter()
                .find(|p| p.id().as_ref() == *id)
                .cloned()
                .expect("INVARIANT: the ids are of residual policies of this response")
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

            ResidualKind::HasAttr { .. } => None,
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
