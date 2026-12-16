//! The attributes of a request (Go `authorizer.Attributes`) as the engine reads them from a SubjectAccessReview.
//!
//! The reading is the engine's own, and Kubernetes does not have all of it: the wildcards `*` and `""` read as any
//! value, a verb of at most 64 characters, a verb and a resource in lowercase ASCII, a resource with its subresource
//! as one value (`CombinedResource`), the verb `constrainedimpersonate`, and the selector operator `NotExists`.

mod attributes;
mod err;
mod from_review;
mod selectors;

pub use attributes::*;
pub use err::*;
pub use selectors::*;
