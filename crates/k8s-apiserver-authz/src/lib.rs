//! What mirrors the Kubernetes API server's authorization interface, and nothing else: the attributes of a
//! request (Go `authorizer.Attributes`), its selectors, and the SubjectAccessReview with the fields that
//! conditional authorization adds to its status.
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
