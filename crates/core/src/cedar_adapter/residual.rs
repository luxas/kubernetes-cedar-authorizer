use std::collections::HashMap;
use std::sync::Arc;

use cedar_policy_core::ast::{self, EntityUID};
use cedar_policy_core::{
    ast::Annotations,
    tpe,
    tpe::residual::{Residual, ResidualKind},
};

use super::EarlyEvaluationError;
use crate::decision::{self, Effect, ResidualPolicy, ResidualState};

#[derive(Clone)]
pub struct PartialResponseNew<'a> {
    pub(super) schema: Arc<super::Schema>,
    pub tpe_response: tpe::response::Response<'a>,
}

/// What the policies conclude for one request, before it is known what the request can carry.
pub enum Outcome {
    /// A forbid policy is true.
    Deny(Vec<ast::PolicyID>),
    /// No forbid is true or residual (one that does not fold to false), and these permits are true.
    Allow(Vec<ast::PolicyID>),
    /// A forbid is residual, or no permit is true and a permit is residual.
    Conditional(Box<Conditions>),
    /// No permit is true or residual.
    NoOpinion,
}

/// The conditions of an answer: the residual forbids and the policies that are sent.
pub struct Conditions {
    /// The forbid policies among `policies`. (The permits, true or residual, would go here when a reason names them.)
    pub forbids: Vec<ast::PolicyID>,
    /// The residual forbids, and the true permits (as `when { true }`) or else the residual permits.
    pub policies: super::PolicySet,
    pub unknown_jsonpaths_to_uid: HashMap<String, EntityUID>,
}

impl Conditions {
    fn new(policies: super::PolicySet) -> Self {
        let forbids = policies
            .as_ref()
            .policies()
            .filter(|p| p.effect() == ast::Effect::Forbid)
            .map(|p| p.id().clone())
            .collect();
        Self {
            forbids,
            policies,
            unknown_jsonpaths_to_uid: HashMap::new(),
        }
    }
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

    /// What the policies conclude: the rule of [`crate::decision`], on the state of each policy.
    pub fn decision(&self) -> Result<Outcome, super::SchemaError> {
        let policies = self.residual_policies();
        let ids = |ids: Vec<&str>| -> Vec<ast::PolicyID> {
            ids.into_iter().map(ast::PolicyID::from_string).collect()
        };
        let outcome = decision::decide(&policies).map_err(|decision::UnexpectedResidualForm| {
            EarlyEvaluationError::UnexpectedResidualForm
        })?;
        Ok(match outcome {
            decision::Outcome::Deny(forbids) => Outcome::Deny(ids(forbids)),
            decision::Outcome::Allow(permits) => Outcome::Allow(ids(permits)),
            decision::Outcome::NoOpinion => Outcome::NoOpinion,
            decision::Outcome::Conditional { forbids, permits } => {
                let mut residual_policies = self.residual_policy_set(&forbids)?;
                let permit_policies = match permits {
                    // A permit that is true stands in the conditions as `permit when { true }`.
                    decision::Permits::True(permit_ids) => {
                        let permit_ids = ids(permit_ids);
                        let policies = super::PolicySet::new(
                            &ast::PolicySet::try_from_iter(permit_ids.iter().cloned().map(|id| {
                                ast::Policy::from_when_clause_annos(
                                    ast::Effect::Permit,
                                    ast::Expr::val(true).into(),
                                    id,
                                    None,
                                    Annotations::new().into(),
                                )
                            }))?,
                            self.schema.clone(),
                        )?;
                        policies
                    }
                    decision::Permits::Residual(permit_ids) => {
                        self.residual_policy_set(&permit_ids)?
                    }
                };
                if residual_policies.is_empty() {
                    residual_policies = permit_policies;
                } else {
                    residual_policies.merge_policyset(&permit_policies, false)?;
                    // TODO: Figure out how to handle policy IDs
                }
                Outcome::Conditional(Box::new(Conditions::new(residual_policies)))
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
