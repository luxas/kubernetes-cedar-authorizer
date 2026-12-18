#![allow(dead_code)]
//! The schema of the kind cluster and the policies of `tests/testfiles/admin-and-a-namespace-forbid`, which the TLS
//! and configuration tests load.

pub const SCHEMA: &str = include_str!("../../../../demo/e2e.cedarschema");
pub const POLICIES: &str =
    include_str!("../../../../tests/testfiles/admin-and-a-namespace-forbid.cedar");
