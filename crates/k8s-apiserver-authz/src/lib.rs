//! What mirrors the Kubernetes API server's authorization interface: the attributes of a request (Go
//! `authorizer.Attributes`), its selectors, the SubjectAccessReview with the fields that conditional authorization
//! adds to its status, and the reading of a review into attributes.
//!
//! Until the engine has a crate of its own, this crate also holds the webhook's own reading of a review, which
//! Kubernetes does not have: the wildcards `*` and `""` as any value, the name rules of a verb and a resource, a
//! resource with its subresource (`CombinedResource`), the verb `constrainedimpersonate`, the operator `NotExists`,
//! the typed resource, the folding of a name and a namespace from the field selectors, and the anonymous user as any
//! user. They move to the engine's crate with it.
//!
//! The interface is the one of the Kubernetes branch the webhook is tested against (see `tests/e2e`). When that
//! version changes, this crate changes with it.

mod attributes;
mod err;
mod extended_sar;
mod from_review;
mod selectors;

pub use attributes::*;
pub use err::*;
pub use extended_sar::*;
pub use selectors::*;
