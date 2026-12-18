//! What mirrors the Kubernetes API server's authorization interface: the SubjectAccessReview, with the fields that
//! conditional authorization adds to its status. The engine (`kca-core`) reads a review into the attributes of a
//! request.
//!
//! The interface is the one of the Kubernetes branch the webhook is tested against (see `tests/e2e`). When that
//! version changes, this crate changes with it.

mod conditions_review;
mod extended_sar;

pub use conditions_review::*;
pub use extended_sar::*;
