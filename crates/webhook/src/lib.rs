//! The Kubernetes webhook of the Cedar authorizer: `POST /authorize` (SubjectAccessReview),
//! `POST /conditionsreview` (AuthorizationConditionsReview), `GET /readyz`.
//!
//! All decisions come from `kca-core`; this crate is wire types, configuration and a TLS listener.

pub mod config;
pub mod server;
pub mod service;
pub mod wire;

/// Crate name, used by the skeleton test.
pub fn name() -> &'static str {
    "kca-webhook"
}

#[cfg(test)]
mod tests {
    #[test]
    fn name_is_stable() {
        assert_eq!(super::name(), "kca-webhook");
    }
}
