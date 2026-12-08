//! Pure core of the Kubernetes Cedar authorizer.
//!
//! No I/O. All Cedar-facing code lives in [`cedar_adapter`], the only module that
//! names Cedar crate items (Lean counterpart: `CedarK8s/Adapter.lean`).
//!
//! | module | Lean |
//! |---|---|
//! | [`decision`] | `K8sAuthz/Spec/Decision.lean` |
//! | [`conditions_map`] | `K8sAuthz/Spec/ConditionsMap.lean`, `K8sAuthz/Spec/Evaluate.lean` |
//! | [`conditions_aware_decision`] | `K8sAuthz/Spec/ConditionsAwareDecision.lean` |
//! | [`cedar_adapter`] | `CedarK8s/Adapter.lean`, the `ResidualCodec` |
//! | [`authorizer`] | `CedarK8s/Spec/Authorizer.lean` |

pub mod authorizer;
pub mod cedar_adapter;
pub mod conditions_aware_decision;
pub mod conditions_map;
pub mod decision;
