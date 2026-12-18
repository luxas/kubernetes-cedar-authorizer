//! The webhook server: its environment and the loading of the schema and the policies (`config`), the two reviews
//! it answers (`service`), the TLS listener (`server`), and the Namespace lookup of `/conditionsreview`
//! (`namespaces`). The binary `kubernetes-cedar-authorizer` (`main.rs`) puts them together.

pub mod config;
pub mod namespaces;
pub mod server;
pub mod service;
