//! The authorization engine of the webhook. It has no HTTP, no files, no process and no Kubernetes client.
//!
//! - [`request`]: the attributes of a request, read from a SubjectAccessReview.
//! - [`k8s_authorizer`]: the interface. A [`k8s_authorizer::KubernetesAuthorizer`] gets the attributes of a
//!   request and gives a [`k8s_authorizer::Response`]. Nothing of the interface names a Cedar type.
//! - [`review`]: the answer to a SubjectAccessReview, from any authorizer.
//! - [`decision`]: which policies decide a request, from the state of each policy after partial evaluation.
//! - [`cedar_adapter`]: Cedar itself: the schema and the policies with their refusals, partial evaluation, the
//!   state of each residual policy, and the conditions written as Cedar or CEL.
//! - [`cedar_authorizer`]: the authorizer that decides with Cedar policies. It needs a solver for the requests
//!   that are decided from their selectors; the caller provides the solver process.

pub mod cedar_adapter;
pub mod cedar_authorizer;
pub mod decision;
pub mod k8s_authorizer;
mod names;
mod reading;
pub mod request;
pub mod review;
pub(crate) mod util;
