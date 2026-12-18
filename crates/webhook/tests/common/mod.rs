#![allow(dead_code)]
//! The schema and the policies of `tests/testfiles/simple`, which the TLS and configuration tests load.

pub const SCHEMA: &str = include_str!("../../../../tests/testfiles/simple.cedarschema");
pub const POLICIES: &str = include_str!("../../../../tests/testfiles/simple.cedar");
