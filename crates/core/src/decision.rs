//! Which policies decide a request, from the state each policy is in after partial evaluation. No Cedar type:
//! the Cedar adapter says the state of each policy, and builds the answer from the outcome.
//!
//! - If a forbid is true, the request is denied.
//! - If a forbid is residual (it does not fold to false), the answer is conditional on the forbids and on the
//!   permits that are true (or, if none is, on the residual permits); with no such permit, there is no opinion.
//! - Otherwise, if a permit is true, the request is allowed; if a permit is residual, the answer is conditional on
//!   the residual permits; else there is no opinion.
//!
//! A policy whose state is an error stops the decision only where its effect is looked at: a forbid when no forbid is
//! true, a permit when, in addition, no permit is true.

/// The id of a policy. It prints as Cedar prints a policy id, `PolicyID("policy0")`, which is how the ids appear in a
/// reason.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct PolicyId(pub String);

impl std::fmt::Debug for PolicyId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "PolicyID({:?})", self.0)
    }
}

impl From<&str> for PolicyId {
    fn from(id: &str) -> Self {
        Self(id.to_string())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    Permit,
    Forbid,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResidualState {
    /// The policy applies.
    True,
    /// The policy does not apply, or its residual folds to false.
    False,
    /// The policy depends on what is not known. A residual that folds to true is still residual.
    Residual,
    /// The residual is not of a form the decision can read.
    Error,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResidualPolicy {
    pub id: String,
    pub effect: Effect,
    pub state: ResidualState,
}

/// The policies an answer is made of, by id, in the order they were given.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome<'a> {
    Deny(Vec<&'a str>),
    Allow(Vec<&'a str>),
    Conditional {
        forbids: Vec<&'a str>,
        permits: Permits<'a>,
    },
    NoOpinion,
}

/// The permits of a conditional answer.
#[derive(Debug, PartialEq, Eq)]
pub enum Permits<'a> {
    /// Permits that are true: the condition is on the forbids only.
    True(Vec<&'a str>),
    Residual(Vec<&'a str>),
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
#[error("Unexpected residual form")]
pub struct UnexpectedResidualForm;

pub fn decide(policies: &[ResidualPolicy]) -> Result<Outcome<'_>, UnexpectedResidualForm> {
    let ids = |effect: Effect, state: ResidualState| -> Vec<&str> {
        policies
            .iter()
            .filter(|p| p.effect == effect && p.state == state)
            .map(|p| p.id.as_str())
            .collect()
    };
    let any_error = |effect: Effect| {
        policies
            .iter()
            .any(|p| p.effect == effect && p.state == ResidualState::Error)
    };

    let true_forbids = ids(Effect::Forbid, ResidualState::True);
    if !true_forbids.is_empty() {
        return Ok(Outcome::Deny(true_forbids));
    }
    if any_error(Effect::Forbid) {
        return Err(UnexpectedResidualForm);
    }
    let forbids = ids(Effect::Forbid, ResidualState::Residual);

    let true_permits = ids(Effect::Permit, ResidualState::True);
    let permits = if !true_permits.is_empty() {
        Permits::True(true_permits)
    } else if any_error(Effect::Permit) {
        return Err(UnexpectedResidualForm);
    } else {
        let residual_permits = ids(Effect::Permit, ResidualState::Residual);
        if residual_permits.is_empty() {
            return Ok(Outcome::NoOpinion);
        }
        Permits::Residual(residual_permits)
    };

    Ok(match (forbids.is_empty(), permits) {
        (true, Permits::True(ids)) => Outcome::Allow(ids),
        (_, permits) => Outcome::Conditional { forbids, permits },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use Effect::{Forbid, Permit};
    use ResidualState::{Error, False, Residual, True};

    fn policies(policies: &[(&str, Effect, ResidualState)]) -> Vec<ResidualPolicy> {
        policies
            .iter()
            .map(|(id, effect, state)| ResidualPolicy {
                id: id.to_string(),
                effect: *effect,
                state: *state,
            })
            .collect()
    }

    #[test]
    fn no_policy_is_no_opinion() {
        assert_eq!(decide(&[]), Ok(Outcome::NoOpinion));
        assert_eq!(
            decide(&policies(&[("p", Permit, False), ("f", Forbid, False)])),
            Ok(Outcome::NoOpinion)
        );
    }

    #[test]
    fn a_true_forbid_denies_whatever_else_holds() {
        assert_eq!(
            decide(&policies(&[
                ("p", Permit, True),
                ("f0", Forbid, Residual),
                ("f1", Forbid, True),
                ("f2", Forbid, Error),
                ("f3", Forbid, True),
                ("p1", Permit, Error),
            ])),
            Ok(Outcome::Deny(vec!["f1", "f3"]))
        );
    }

    #[test]
    fn true_permits_allow_when_no_forbid_is_true_or_residual() {
        assert_eq!(
            decide(&policies(&[
                ("p0", Permit, True),
                ("p1", Permit, Residual),
                ("p2", Permit, True),
                ("p3", Permit, Error),
                ("f", Forbid, False),
            ])),
            Ok(Outcome::Allow(vec!["p0", "p2"]))
        );
    }

    #[test]
    fn residual_permits_are_conditional() {
        assert_eq!(
            decide(&policies(&[
                ("p0", Permit, Residual),
                ("p1", Permit, False),
                ("p2", Permit, Residual)
            ])),
            Ok(Outcome::Conditional {
                forbids: vec![],
                permits: Permits::Residual(vec!["p0", "p2"]),
            })
        );
    }

    #[test]
    fn a_residual_forbid_makes_true_permits_conditional() {
        assert_eq!(
            decide(&policies(&[
                ("p0", Permit, True),
                ("p1", Permit, Residual),
                ("f0", Forbid, Residual)
            ])),
            Ok(Outcome::Conditional {
                forbids: vec!["f0"],
                permits: Permits::True(vec!["p0"]),
            })
        );
    }

    #[test]
    fn a_residual_forbid_with_residual_permits_is_conditional_on_both() {
        assert_eq!(
            decide(&policies(&[
                ("f0", Forbid, Residual),
                ("p0", Permit, Residual),
                ("f1", Forbid, Residual)
            ])),
            Ok(Outcome::Conditional {
                forbids: vec!["f0", "f1"],
                permits: Permits::Residual(vec!["p0"]),
            })
        );
    }

    #[test]
    fn a_residual_forbid_without_a_permit_is_no_opinion() {
        assert_eq!(
            decide(&policies(&[
                ("f0", Forbid, Residual),
                ("p0", Permit, False)
            ])),
            Ok(Outcome::NoOpinion)
        );
    }

    #[test]
    fn an_error_counts_only_where_its_effect_is_looked_at() {
        // A forbid in error, with no true forbid.
        assert_eq!(
            decide(&policies(&[("f0", Forbid, Error), ("p0", Permit, True)])),
            Err(UnexpectedResidualForm)
        );
        // A permit in error, with no true permit.
        assert_eq!(
            decide(&policies(&[
                ("p0", Permit, Error),
                ("p1", Permit, Residual)
            ])),
            Err(UnexpectedResidualForm)
        );
        // A permit in error, next to a true permit.
        assert_eq!(
            decide(&policies(&[("p0", Permit, Error), ("p1", Permit, True)])),
            Ok(Outcome::Allow(vec!["p1"]))
        );
    }
}
