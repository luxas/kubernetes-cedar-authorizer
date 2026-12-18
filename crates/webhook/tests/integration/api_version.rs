//! The `apiVersion` of the object of a write, as the built request carries it: `<group>/<version>` for a named
//! group, `<version>` for the core group. On the generated schema.

use std::path::Path;

use k8s_openapi::api::authorization::v1::{ResourceAttributes, SubjectAccessReviewSpec};
use kca_cases::sar;

use crate::support::server;

const POLICIES: &str = r#"
permit (principal, action == k8s::Action::"create", resource is apps::deployments)
when { resource has request && resource.request.apiVersion == "apps/v1" };

permit (principal, action == k8s::Action::"create", resource is core::configmaps)
when { resource has request && resource.request.apiVersion == "v1" };
"#;

#[test]
fn the_object_of_a_write_has_the_api_version_of_its_group() {
    let policies = Path::new(env!("CARGO_TARGET_TMPDIR")).join("api_version.cedar");
    std::fs::write(&policies, POLICIES).unwrap();
    let server = server::Server::start_with(Path::new(server::SCHEMA), &policies, &[]);
    for (group, resource) in [("apps", "deployments"), ("", "configmaps")] {
        let spec = SubjectAccessReviewSpec {
            user: Some("alice".into()),
            resource_attributes: Some(ResourceAttributes {
                verb: Some("create".into()),
                group: Some(group.into()),
                version: Some("v1".into()),
                resource: Some(resource.into()),
                namespace: Some("ns".into()),
                ..Default::default()
            }),
            ..Default::default()
        };
        let (code, body) = server.post(
            "/authorize",
            &serde_json::to_string(&sar::request(spec)).unwrap(),
        );
        assert_eq!(code, 200, "{group}/{resource}: {body}");
        assert!(
            body.contains(r#""allowed":true"#),
            "{group}/{resource}: {body}"
        );
    }
}
