//! Shared by the integration tests (`crates/webhook/tests/integration`) and the kind end-to-end tests
//! (`tests/e2e`): the case files of `tests/testfiles`, the decisions of SubjectAccessReviews, and the certificates
//! of the webhook.

pub mod case;
pub mod certs;
pub mod sar;
