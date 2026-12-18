//! Integration tests of the real `kubernetes-cedar-authorizer` binary, over HTTPS. One test target, so
//! `cargo test --test integration` runs them all.

mod api_version;
mod authorize_cases;
mod condition_texts_agree;
mod conditions_review_cases;
mod http_contract;
mod namespace_lookup;
mod selector_limits;
mod support;
