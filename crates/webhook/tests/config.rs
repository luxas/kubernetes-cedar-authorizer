//! The environment of the webhook: the loopback rule, the aliases `PORT` and `CEDAR_POLICY_FILE`, and the
//! policy directory.

mod common;

use kca_webhook::config::{self, Config, PolicySource};
use std::path::{Path, PathBuf};

fn from(environment: &[(&str, &str)]) -> Result<Config, String> {
    Config::from_lookup(|name| {
        environment
            .iter()
            .find(|(key, _)| *key == name)
            .map(|(_, value)| value.to_string())
    })
}

fn directory(test: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("config-{test}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn the_default_address_is_loopback_and_port_alone_stays_on_loopback() {
    assert_eq!(
        from(&[]).unwrap().listen_address.to_string(),
        "127.0.0.1:8443"
    );
    assert_eq!(
        from(&[("PORT", "9443")])
            .unwrap()
            .listen_address
            .to_string(),
        "127.0.0.1:9443"
    );
    assert_eq!(
        from(&[("LISTEN_ADDR", "[::1]:9443")])
            .unwrap()
            .listen_address
            .to_string(),
        "[::1]:9443"
    );
    let both = from(&[("LISTEN_ADDR", "127.0.0.1:1"), ("PORT", "2")]).unwrap_err();
    assert!(both.contains("LISTEN_ADDR and PORT"), "{both}");
    assert!(from(&[("PORT", "x")]).unwrap_err().starts_with("PORT"));
}

#[test]
fn off_loopback_a_client_ca_or_the_explicit_opt_in_is_required() {
    for address in ["0.0.0.0:8443", "[::]:8443", "192.0.2.1:8443"] {
        let error = from(&[("LISTEN_ADDR", address)]).unwrap_err();
        assert!(
            error.contains("is not loopback") && error.contains("CEDAR_CLIENT_CA_FILE"),
            "{address}: {error}"
        );
        // only the value 1 opts in
        assert!(from(&[
            ("LISTEN_ADDR", address),
            ("CEDAR_ALLOW_UNAUTHENTICATED", "true")
        ])
        .is_err());
        let with_ca = from(&[
            ("LISTEN_ADDR", address),
            ("CEDAR_CLIENT_CA_FILE", "/ca.crt"),
        ])
        .unwrap();
        assert_eq!(with_ca.client_ca_file, Some(PathBuf::from("/ca.crt")));
        let opted_in = from(&[
            ("LISTEN_ADDR", address),
            ("CEDAR_ALLOW_UNAUTHENTICATED", "1"),
        ])
        .unwrap();
        assert!(opted_in.allow_unauthenticated && opted_in.client_ca_file.is_none());
    }
}

#[test]
fn the_policies_come_from_a_directory_or_from_one_file() {
    assert_eq!(
        from(&[("CEDAR_POLICY_DIR", "/p")]).unwrap().policies,
        PolicySource::Directory("/p".into())
    );
    assert_eq!(
        from(&[("CEDAR_POLICY_FILE", "/p.cedar")]).unwrap().policies,
        PolicySource::File("/p.cedar".into())
    );
    let both = from(&[
        ("CEDAR_POLICY_DIR", "/p"),
        ("CEDAR_POLICY_FILE", "/p.cedar"),
    ])
    .unwrap_err();
    assert!(
        both.contains("CEDAR_POLICY_DIR and CEDAR_POLICY_FILE"),
        "{both}"
    );
}

#[test]
fn the_policies_of_a_directory_have_ids_per_file() {
    let dir = directory("ids");
    std::fs::write(
        dir.join("b.cedar"),
        "permit(principal, action, resource);\nforbid(principal, action, resource);",
    )
    .unwrap();
    std::fs::write(dir.join("a.cedar"), "permit(principal, action, resource);").unwrap();
    std::fs::write(dir.join("notes.txt"), "not a policy").unwrap();
    let mut ids: Vec<String> = config::policies_of_directory(&dir)
        .unwrap()
        .policies()
        .map(|p| p.id().to_string())
        .collect();
    ids.sort();
    assert_eq!(ids, ["a.policy0", "b.policy0", "b.policy1"]);
    // a policy that is no policy names its file
    std::fs::write(dir.join("c.cedar"), "permit(principal, action, resource)").unwrap();
    let error = config::policies_of_directory(&dir).unwrap_err();
    assert!(error.contains("c.cedar"), "{error}");
}

#[test]
fn a_directory_without_policies_is_refused() {
    let dir = directory("empty");
    let error = config::policies_of_directory(&dir).unwrap_err();
    assert!(error.contains("no policies"), "{error}");
    std::fs::write(
        dir.join("readme.md"),
        "permit(principal, action, resource);",
    )
    .unwrap();
    std::fs::write(dir.join("empty.cedar"), "// nothing\n").unwrap();
    let error = config::policies_of_directory(&dir).unwrap_err();
    assert!(error.contains("no policies"), "{error}");
    let missing = config::policies_of_directory(&dir.join("missing")).unwrap_err();
    assert!(missing.contains("missing"), "{missing}");
}

#[test]
fn load_reads_the_schema_and_a_policy_directory() {
    let dir = directory("load");
    std::fs::write(dir.join("schema.cedarschema"), common::SCHEMA).unwrap();
    std::fs::create_dir_all(dir.join("policies")).unwrap();
    std::fs::write(dir.join("policies/case.cedar"), common::POLICIES).unwrap();
    let schema = dir.join("schema.cedarschema").display().to_string();
    let policies = dir.join("policies").display().to_string();
    let cfg = from(&[
        ("CEDAR_SCHEMA_FILE", &schema),
        ("CEDAR_POLICY_DIR", &policies),
    ])
    .unwrap();
    config::load(&cfg).unwrap();
    // a policy the engine refuses (a forbid that could error) is named by the file's policy id
    std::fs::write(
        dir.join("policies/wrong.cedar"),
        "forbid(principal, action, resource) when { 9223372036854775807 + 1 > 0 };",
    )
    .unwrap();
    let error = config::load(&cfg).err().unwrap();
    assert!(error.contains("wrong.policy0"), "{error}");
    let missing = from(&[("CEDAR_SCHEMA_FILE", "/missing.cedarschema")]).unwrap();
    assert!(config::load(&missing)
        .err()
        .unwrap()
        .contains("/missing.cedarschema"));
}

#[test]
fn an_entry_named_cedar_that_is_not_a_readable_file_is_refused() {
    let dir = directory("unreadable");
    std::fs::write(dir.join("a.cedar"), "permit(principal, action, resource);").unwrap();
    std::fs::write(dir.join("other.txt"), "ignored").unwrap();
    config::policies_of_directory(&dir).unwrap();
    // a directory
    std::fs::create_dir(dir.join("sub.cedar")).unwrap();
    let error = config::policies_of_directory(&dir).unwrap_err();
    assert!(error.contains("sub.cedar: not a regular file"), "{error}");
    std::fs::remove_dir(dir.join("sub.cedar")).unwrap();
    // a dangling link
    std::os::unix::fs::symlink(dir.join("missing"), dir.join("dangling.cedar")).unwrap();
    let error = config::policies_of_directory(&dir).unwrap_err();
    assert!(error.contains("dangling.cedar"), "{error}");
}

/// A template in a policy directory is refused at start: it would otherwise be dropped without a word.
#[test]
fn a_template_in_a_policy_directory_is_refused() {
    let dir = directory("template");
    std::fs::write(dir.join("a.cedar"), "permit(principal, action, resource);").unwrap();
    std::fs::write(
        dir.join("t.cedar"),
        "permit(principal == ?principal, action, resource);",
    )
    .unwrap();
    let error = config::policies_of_directory(&dir).unwrap_err();
    assert!(
        error.contains("t.cedar") && error.contains("template"),
        "{error}"
    );
}
