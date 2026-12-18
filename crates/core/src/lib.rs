//! The authorization engine of the webhook. It has no HTTP, no files, no process and no Kubernetes client.
//!
//! - [`request`]: the attributes of a request, read from a SubjectAccessReview.
//! - [`k8s_authorizer`]: the interface. A [`k8s_authorizer::KubernetesAuthorizer`] gets the attributes of a
//!   request and gives a [`k8s_authorizer::Response`]. Nothing of the interface names a Cedar type.
//! - [`review`]: the answer to a SubjectAccessReview, from any authorizer.
//! - [`decision`]: which policies decide a request, from the state of each policy after partial evaluation.
//! - [`cedar_adapter`]: Cedar itself: the schema and the policies with their refusals, partial evaluation, the
//!   state of each residual policy, and the conditions written as Cedar or CEL.
//! - [`partial_input`]: what the engine knows of a request, as data.
//! - [`selector`]: the seam for the reads that are decided from their selectors; the caller provides the check.
//! - [`namespaces`]: the seam for the Namespace of a write at `/conditionsreview`; the caller looks it up.
//! - [`cedar_authorizer`]: the authorizer that decides with Cedar policies. It names no Cedar type: it builds the
//!   request as data and asks [`cedar_adapter`].

pub mod cedar_adapter;
pub mod cedar_authorizer;
pub mod decision;
pub mod k8s_authorizer;
mod names;
pub mod namespaces;
pub mod partial_input;
mod reading;
pub mod request;
pub mod review;
pub mod selector;
