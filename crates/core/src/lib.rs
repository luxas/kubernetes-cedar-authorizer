//! Pure core of the Kubernetes Cedar authorizer: no I/O. All Cedar-facing code lives in [`cedar_adapter`],
//! the only module that names Cedar crate items.
//!
//! - [`decision`], [`conditions_map`] and [`conditions_aware_decision`]: the decision types of Kubernetes
//!   conditional authorization.
//! - [`cedar_adapter`]: Cedar's partial evaluation, evaluation outcomes and the policy codec.
//! - [`authorizer`]: Cedar as an authorizer for writes, over an [`authorizer::EntityBuilder`].
//! - [`kubernetes`]: the request types and the [`kubernetes::KubernetesAuthorizer`] interface, which
//!   fails closed until a later change gives it an implementation.

pub mod authorizer;
pub mod cedar_adapter;
pub mod conditions_aware_decision;
pub mod conditions_map;
pub mod decision;
pub mod facade;
pub mod kubernetes;
pub mod object_converter;
