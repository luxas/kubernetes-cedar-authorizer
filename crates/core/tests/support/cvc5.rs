//! Checks that cvc5 is installed at the version the repository tests with. A copy of
//! `crates/webhook/tests/support/cvc5.rs`, so that the tests of this crate do not depend on that crate.
//! A version change changes both copies.

/// The cvc5 version the repository tests with.
pub const REQUIRED_CVC5_VERSION: &str = "1.4.1";

/// Panics with a clear message unless cvc5 (`$CVC5`, default `cvc5` on `PATH`) is installed and is
/// version 1.4.1.
pub fn require_cvc5() {
    let bin = std::env::var("CVC5").unwrap_or_else(|_| "cvc5".into());
    let out = std::process::Command::new(&bin)
        .arg("--version")
        .output()
        .unwrap_or_else(|e| {
            panic!(
                "cvc5 not found: put it on PATH or set CVC5 (tried `{bin}`: {e}); \
                 version {REQUIRED_CVC5_VERSION} is required"
            )
        });
    let stdout = String::from_utf8_lossy(&out.stdout);
    let first_line = stdout.lines().next().unwrap_or_default();
    // The first line looks like "cvc5 1.4.1 [git 2b2e844 on branch HEAD]".
    let version = first_line
        .split_whitespace()
        .find(|t| t.chars().next().is_some_and(|c| c.is_ascii_digit()));
    assert_eq!(
        version,
        Some(REQUIRED_CVC5_VERSION),
        "cvc5 {REQUIRED_CVC5_VERSION} is required, but `{bin} --version` printed `{first_line}`"
    );
}
