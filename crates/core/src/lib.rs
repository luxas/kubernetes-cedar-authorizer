//! Pure core of the Kubernetes Cedar authorizer: no Cedar, no I/O.
//!
//! [`decision`], [`conditions_map`] and [`conditions_aware_decision`] are the decision types of
//! Kubernetes conditional authorization. [`kubernetes`] has the request types and the
//! [`kubernetes::KubernetesAuthorizer`] interface, which fails closed until a later change gives it
//! an implementation.

pub mod conditions_aware_decision;
pub mod conditions_map;
pub mod decision;
pub mod facade;
pub mod kubernetes;
