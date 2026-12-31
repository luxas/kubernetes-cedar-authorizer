//! Integration tests of the HTTP contract of the real binary, as the API server and the kubelet use it: the
//! probes, and the SubjectAccessReview request and response shape. Starts the binary over TLS (see
//! `support/server.rs`).

use std::collections::BTreeMap;

use serde_json::json;

use crate::support::apiserver::ApiServer;
use crate::support::server;
use k8s_openapi::api::authorization::v1::{ResourceAttributes, SubjectAccessReviewSpec};
use kca_symcc::cvc5;
use testcases::sar::{self, Answer, Decision};

#[test]
fn healthz_answers_200() {
    let server = server::Server::start("admin-and-a-namespace-forbid", &[]);
    assert_eq!(server.get("/healthz").0, 200);
}

#[test]
fn readyz_answers_200() {
    let server = server::Server::start("admin-and-a-namespace-forbid", &[]);
    assert_eq!(server.get("/readyz").0, 200);
}

#[test]
fn a_body_that_is_not_json_is_a_bad_request() {
    let server = server::Server::start("admin-and-a-namespace-forbid", &[]);
    let (code, _) = server.post("/authorize", "this is not json");
    // the axum `Json` extractor answers a syntax error with 400
    assert_eq!(code, 400);
}

#[test]
fn a_review_gets_a_review_back() {
    cvc5::require_cvc5();
    let server = server::Server::start("admin-and-a-namespace-forbid", &[]);
    let spec = SubjectAccessReviewSpec {
        user: Some("superadmin".into()),
        resource_attributes: Some(ResourceAttributes {
            verb: Some("get".into()),
            version: Some("v1".into()),
            resource: Some("pods".into()),
            ..Default::default()
        }),
        ..Default::default()
    };
    let review = sar::request(spec.clone());
    let (code, body) = server.post("/authorize", &serde_json::to_string(&review).unwrap());
    assert_eq!(code, 200, "{body}");
    // the official type decodes only `apiVersion: authorization.k8s.io/v1` and `kind: SubjectAccessReview`
    let (review, _) = Decision::decode_review(&body).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(review.spec, spec, "the spec is echoed");
}

/// A conditional answer: a `ConditionsMap` in `status.conditionalDecision` for a client that handles conditions
/// (`spec.authorizationOptions`), and the decision it fails closed to, NoOpinion here, for a client that does not.
#[test]
fn a_conditional_answer_is_a_conditions_map_only_for_a_client_that_handles_it() {
    cvc5::require_cvc5();
    let server = server::Server::start("serviceaccount-namespace", &[]);
    let spec = SubjectAccessReviewSpec {
        user: Some("system:serviceaccount:foo:bar".into()),
        resource_attributes: Some(ResourceAttributes {
            verb: Some("create".into()),
            version: Some("v1".into()),
            resource: Some("pods".into()),
            namespace: Some("foo".into()),
            ..Default::default()
        }),
        ..Default::default()
    };
    let body = serde_json::to_string(&sar::conditional_request(spec.clone())).unwrap();
    let (code, body) = server.post("/authorize", &body);
    assert_eq!(code, 200, "{body}");
    let (_, decision) = Decision::decode_review(&body).unwrap_or_else(|e| panic!("{e}"));
    let Decision::Conditional(map) = decision else {
        panic!("not a ConditionsMap: {body}")
    };
    assert!(!map.allow.is_empty(), "{body}");
    for c in map.allow.iter().chain(&map.no_opinion) {
        assert!(
            c.id.starts_with("kubernetes.cedarpolicy.com/"),
            "a condition id is a domain-prefixed label key: {body}"
        );
    }

    let (code, body) = post_review(&server, spec.clone());
    assert_eq!(code, 200, "{body}");
    let answer = Answer::decode(&body).unwrap_or_else(|e| panic!("{e}"));
    assert!(answer.conditional_decision.is_none(), "{body}");
    assert!(matches!(answer.decision, Decision::NoOpinion(_)), "{body}");

    // Go `SupportsConditionalAuthorization` needs all five types: a client that lists every one but Union gets
    // no conditions either.
    let mut review = serde_json::to_value(sar::conditional_request(spec)).unwrap();
    review["spec"]["authorizationOptions"]["handledDecisionTypes"] =
        serde_json::json!(["Allow", "ConditionsMap", "Deny", "NoOpinion"]);
    let (code, body) = server.post("/authorize", &review.to_string());
    assert_eq!(code, 200, "{body}");
    let answer = Answer::decode(&body).unwrap_or_else(|e| panic!("{e}"));
    assert!(answer.conditional_decision.is_none(), "{body}");
    assert!(matches!(answer.decision, Decision::NoOpinion(_)), "{body}");
}

/// `/conditionsreview` evaluates the `cedar` conditions of the webhook's answer on the object of the admission
/// request, and answers with the uid of the admission request. A decision with a condition the webhook did not
/// write gets the failure decision of its map (NoOpinion without a Deny condition).
#[test]
fn a_conditions_review_evaluates_the_conditions_on_the_object() {
    cvc5::require_cvc5();
    // the schema of the kind cluster declares namespaceMetadata on secrets: the webhook reads the Namespace
    let apiserver = ApiServer::start(BTreeMap::from([("e2e-ns".to_string(), json!({}))]), false);
    let server = server::Server::start(
        "secret-type-in-the-body-and-in-a-field-selector",
        &[("KUBECONFIG", apiserver.kubeconfig.to_str().unwrap())],
    );
    let (code, body) = post_conditional_review(
        &server,
        SubjectAccessReviewSpec {
            user: Some("e2e-alice".into()),
            resource_attributes: Some(ResourceAttributes {
                verb: Some("create".into()),
                version: Some("v1".into()),
                resource: Some("secrets".into()),
                namespace: Some("e2e-ns".into()),
                ..Default::default()
            }),
            ..Default::default()
        },
    );
    assert_eq!(code, 200, "{body}");
    let answer: serde_json::Value = serde_json::from_str(&body).unwrap();
    let decision = &answer["status"]["conditionalDecision"];
    let review = |decision: &serde_json::Value, secret_type: &str| {
        serde_json::json!({
            "apiVersion": "authorization.k8s.io/v1alpha1",
            "kind": "AuthorizationConditionsReview",
            "request": {
                "decision": decision,
                "admissionRequest": {
                    "uid": "u-1",
                    "resource": {"group": "", "version": "v1", "resource": "secrets"},
                    "namespace": "e2e-ns", "operation": "CREATE",
                    "userInfo": {"username": "e2e-alice"},
                    "object": {"apiVersion": "v1", "kind": "Secret", "metadata": {"name": "s"}, "type": secret_type}
                }
            }
        })
        .to_string()
    };
    let not_written = serde_json::json!({"type": "ConditionsMap", "conditionsMap": {"allowConditions": [
        {"id": "kubernetes.cedarpolicy.com/policy0", "condition": "c"}]}});
    for (decision, secret_type, want) in [
        (decision, "kubernetes.io/basic-auth", "Allow"),
        (decision, "Opaque", "NoOpinion"),
        (&not_written, "Opaque", "NoOpinion"),
    ] {
        let (code, body) = server.post("/conditionsreview", &review(decision, secret_type));
        assert_eq!(code, 200, "{body}");
        let answer: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert_eq!(answer["kind"], "AuthorizationConditionsReview", "{body}");
        assert_eq!(answer["response"]["uid"], "u-1", "{body}");
        // Go's validation needs the member of the type to be set (`allow`, `noOpinion` or `deny`).
        let member = match want {
            "Allow" => "allow",
            "Deny" => "deny",
            _ => "noOpinion",
        };
        assert_eq!(answer["response"]["decision"]["type"], want, "{body}");
        assert!(answer["response"]["decision"][member].is_object(), "{body}");
        assert_eq!(
            answer["apiVersion"], "authorization.k8s.io/v1alpha1",
            "{body}"
        );
        assert!(answer.get("metadata").is_none(), "{body}");
    }
}

fn post_review(server: &server::Server, spec: SubjectAccessReviewSpec) -> (u16, String) {
    server.post(
        "/authorize",
        &serde_json::to_string(&sar::request(spec)).unwrap(),
    )
}

/// As the API server asks: as a client that handles conditional decisions.
fn post_conditional_review(
    server: &server::Server,
    spec: SubjectAccessReviewSpec,
) -> (u16, String) {
    server.post(
        "/authorize",
        &serde_json::to_string(&sar::conditional_request(spec)).unwrap(),
    )
}

/// A resource whose plural has a hyphen (`foo-bars`, as a CRD may have) or a digit (`v1things`), and a subresource
/// with a hyphen (`pods/foo-bar`), are refused by the parser of the review, which takes only the letters a to z,
/// before the schema is asked: HTTP 500, for a user no policy names and for `superadmin`, whom
/// `admin-and-a-namespace-forbid.cedar` allows everything. Without the hyphen, `superadmin` is allowed.
#[test]
fn a_resource_with_a_hyphen_in_its_plural_is_a_500() {
    cvc5::require_cvc5();
    let server = server::Server::start("admin-and-a-namespace-forbid", &[]);
    let spec = |user: &str, resource: &str| {
        let (resource, subresource) = resource.split_once('/').unwrap_or((resource, ""));
        SubjectAccessReviewSpec {
            user: Some(user.into()),
            resource_attributes: Some(ResourceAttributes {
                verb: Some("get".into()),
                group: Some(String::new()),
                version: Some("v1".into()),
                resource: Some(resource.into()),
                subresource: (!subresource.is_empty()).then(|| subresource.into()),
                namespace: Some("default".into()),
                ..Default::default()
            }),
            ..Default::default()
        }
    };
    for user in ["nobody", "superadmin"] {
        for resource in ["foo-bars", "v1things", "pods/foo-bar"] {
            let (code, body) = post_review(&server, spec(user, resource));
            assert_eq!(code, 500, "{user} {resource}: {body}");
            assert!(
                body.contains("must be lowercase ascii"),
                "{user} {resource}: {body}"
            );
        }
    }
    let (code, body) = post_review(&server, spec("superadmin", "foobars"));
    assert_eq!(code, 200, "{body}");
    assert!(body.contains(r#""allowed":true"#), "{body}");
}

/// A plural that is a Cedar keyword (`if`, `in`) passes the parser and is no entity type name: it has no type, and is
/// answered as the untyped resource, as `foobars` is.
#[test]
fn a_plural_that_is_a_cedar_keyword_is_an_untyped_resource() {
    cvc5::require_cvc5();
    let server = server::Server::start("admin-and-a-namespace-forbid", &[]);
    let spec = |user: &str, resource: &str| SubjectAccessReviewSpec {
        user: Some(user.into()),
        resource_attributes: Some(ResourceAttributes {
            verb: Some("get".into()),
            group: Some(String::new()),
            version: Some("v1".into()),
            resource: Some(resource.into()),
            namespace: Some("default".into()),
            ..Default::default()
        }),
        ..Default::default()
    };
    for resource in ["if", "in"] {
        let (code, body) = post_review(&server, spec("superadmin", resource));
        assert_eq!(code, 200, "{resource}: {body}");
        assert!(body.contains(r#""allowed":true"#), "{resource}: {body}");
        let (code, body) = post_review(&server, spec("nobody", resource));
        assert_eq!(code, 200, "{resource}: {body}");
        assert!(!body.contains(r#""allowed":true"#), "{resource}: {body}");
    }
}

/// A residual forbid that the engine cannot read (here a Bool attribute of the object, read without a
/// comparison) is answered with HTTP 500, not read as false: a forbid read as false would let the permit allow.
#[test]
fn a_forbid_on_a_bool_attribute_of_the_object_is_a_500() {
    cvc5::require_cvc5();
    let policies = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("forbid-on-a-bool.cedar");
    std::fs::write(
        &policies,
        r#"permit(principal is k8s::User, action == k8s::Action::"create", resource is core::configmaps)
when { principal.username == "e2e-writer" };
forbid(principal is k8s::User, action == k8s::Action::"create", resource is core::configmaps)
when { resource has request.v1.immutable && resource.request.v1.immutable };"#,
    )
    .unwrap();
    let server = server::Server::start_with(std::path::Path::new(server::SCHEMA), &policies, &[]);
    let (code, body) = post_conditional_review(
        &server,
        SubjectAccessReviewSpec {
            user: Some("e2e-writer".into()),
            resource_attributes: Some(ResourceAttributes {
                verb: Some("create".into()),
                version: Some("v1".into()),
                resource: Some("configmaps".into()),
                namespace: Some("default".into()),
                ..Default::default()
            }),
            ..Default::default()
        },
    );
    assert_eq!(code, 500, "{body}");
    assert_eq!(body, "Unexpected residual form");
}

/// A forbid whose body is a bare Bool attribute of the Namespace's metadata makes a read HTTP 500 too: a read has
/// the metadata of the Namespace as an unknown, and the engine cannot read that residual. This fails closed.
#[test]
fn a_forbid_on_a_bool_attribute_of_the_namespace_metadata_makes_a_read_a_500() {
    cvc5::require_cvc5();
    let policies =
        std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("forbid-on-a-namespace-bool.cedar");
    std::fs::write(
        &policies,
        r#"permit(principal is k8s::User, action, resource is core::configmaps)
when { principal.username == "e2e-reader" };
forbid(principal is k8s::User, action, resource is core::configmaps)
when { resource has namespaceMetadata && resource.namespaceMetadata.deleted };"#,
    )
    .unwrap();
    let server = server::Server::start_with(std::path::Path::new(server::SCHEMA), &policies, &[]);
    for (verb, name) in [("get", Some("c")), ("list", None)] {
        let (code, body) = post_conditional_review(
            &server,
            SubjectAccessReviewSpec {
                user: Some("e2e-reader".into()),
                resource_attributes: Some(ResourceAttributes {
                    verb: Some(verb.into()),
                    version: Some("v1".into()),
                    resource: Some("configmaps".into()),
                    namespace: Some("default".into()),
                    name: name.map(Into::into),
                    ..Default::default()
                }),
                ..Default::default()
            },
        );
        assert_eq!(code, 500, "{verb}: {body}");
        assert_eq!(body, "Unexpected residual form", "{verb}");
    }
}

/// A residual permit whose value is true when its unknowns are ignored is still a condition, not an allow: only
/// a permit that partial evaluation satisfied allows outright.
#[test]
fn a_residual_permit_that_folds_to_true_is_conditional() {
    cvc5::require_cvc5();
    let policies = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("folds-to-true.cedar");
    std::fs::write(
        &policies,
        r#"permit(principal is k8s::User, action == k8s::Action::"create", resource is core::configmaps)
when { principal.username == "e2e-writer" &&
  ((resource has request.v1.data && resource.request.v1.data.hasTag("a")) || true) };"#,
    )
    .unwrap();
    let server = server::Server::start_with(std::path::Path::new(server::SCHEMA), &policies, &[]);
    let (code, body) = post_conditional_review(
        &server,
        SubjectAccessReviewSpec {
            user: Some("e2e-writer".into()),
            resource_attributes: Some(ResourceAttributes {
                verb: Some("create".into()),
                version: Some("v1".into()),
                resource: Some("configmaps".into()),
                namespace: Some("default".into()),
                ..Default::default()
            }),
            ..Default::default()
        },
    );
    assert_eq!(code, 200, "{body}");
    let (_, decision) = Decision::decode_review(&body).unwrap_or_else(|e| panic!("{e}"));
    assert!(decision.is_conditional(), "{body}");
    // The residual keeps the disjunction: `... || true` in Cedar's JSON policy format.
    assert!(
        body.contains(r#"{\"||\":{\"left\":"#) && body.contains(r#"\"right\":{\"Value\":true}"#),
        "{body}"
    );
}

/// A deployment that still asks for CEL conditions is refused at start, with an error that says why.
#[test]
fn a_cel_response_type_is_refused_at_start() {
    // an empty value too
    for value in ["cel", ""] {
        let output = std::process::Command::new(env!("CARGO_BIN_EXE_kubernetes-cedar-authorizer"))
            .env("AUTHORIZATION_RESPONSE_TYPE", value)
            .env("CEDAR_SCHEMA_FILE", "/nonexistent.cedarschema")
            .output()
            .unwrap();
        assert!(!output.status.success(), "{value:?}");
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            stdout.contains("CEL conditions were removed"),
            "{value:?}: {stdout}"
        );
    }
}

/// `cedar`, in any letter case, and no value at all pass the check of the response type: the binary goes on and fails
/// only later, at the schema file that does not exist.
#[test]
fn the_cedar_response_type_and_none_are_accepted_at_start() {
    for value in [Some("cedar"), Some("CEDAR"), Some("Cedar"), None] {
        let mut command =
            std::process::Command::new(env!("CARGO_BIN_EXE_kubernetes-cedar-authorizer"));
        command.env("CEDAR_SCHEMA_FILE", "/nonexistent.cedarschema");
        match value {
            Some(value) => command.env("AUTHORIZATION_RESPONSE_TYPE", value),
            None => command.env_remove("AUTHORIZATION_RESPONSE_TYPE"),
        };
        let output = command.output().unwrap();
        assert!(!output.status.success(), "{value:?}");
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(stdout.contains("Setup failed"), "{value:?}: {stdout}");
        assert!(
            !stdout.contains("CEL conditions were removed"),
            "{value:?}: {stdout}"
        );
    }
}

/// A read the solver cannot answer (here a "cvc5" that exits at once) is an HTTP 500, so that the API server's
/// `failurePolicy` decides; with the solver the same read is allowed.
#[test]
fn a_read_the_solver_cannot_answer_is_a_500() {
    cvc5::require_cvc5();
    let review = serde_json::json!({
        "apiVersion": "authorization.k8s.io/v1", "kind": "SubjectAccessReview",
        "spec": {"user": "system:serviceaccount:foo:contour", "resourceAttributes": {
            "verb": "list", "version": "v1", "resource": "secrets",
            "labelSelector": {"requirements": [
                {"key": "allowed-ingress", "operator": "In", "values": ["contour", "*"]},
                {"key": "clearancelevel", "operator": "Exists"},
                {"key": "clearancelevel", "operator": "NotIn", "values": ["supersecret", "confidential"]},
            ]},
            "fieldSelector": {"requirements": [
                {"key": "metadata.namespace", "operator": "NotIn", "values": ["supersecret"]},
            ]},
        }},
    })
    .to_string();
    let (code, body) =
        server::Server::start("secret-labels-by-label-selector", &[]).post("/authorize", &review);
    assert_eq!(code, 200, "{body}");
    assert!(body.contains(r#""allowed":true"#), "{body}");
    let (code, body) =
        server::Server::start("secret-labels-by-label-selector", &[("CVC5", "false")])
            .post("/authorize", &review);
    assert_eq!(code, 500, "{body}");
    assert!(body.contains("the solver gave no answer"), "{body}");
}

/// Reads whose solvers time out cost only themselves: their solvers are killed and their slots freed at once, so a
/// read after them is answered. The "cvc5" here hangs while the file `hang` exists (the warm solver and those of four
/// reads at the same time, every slot), then is cvc5.
#[test]
fn a_read_after_reads_that_timed_out_is_answered() {
    cvc5::require_cvc5();
    let real = std::env::var("CVC5").unwrap_or_else(|_| "cvc5".to_string());
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("timed-out-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let script = dir.join("cvc5");
    let hang = dir.join("hang");
    std::fs::write(&hang, "").unwrap();
    std::fs::write(
        &script,
        format!(
            "#!/bin/sh\nif [ -e '{hang}' ]; then exec sleep 30; fi\nexec '{real}' \"$@\"\n",
            hang = hang.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&script, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let review = serde_json::json!({
        "apiVersion": "authorization.k8s.io/v1", "kind": "SubjectAccessReview",
        "spec": {"user": "system:serviceaccount:foo:contour", "resourceAttributes": {
            "verb": "list", "version": "v1", "resource": "secrets",
            "labelSelector": {"requirements": [
                {"key": "allowed-ingress", "operator": "In", "values": ["contour", "*"]},
                {"key": "clearancelevel", "operator": "Exists"},
                {"key": "clearancelevel", "operator": "NotIn", "values": ["supersecret", "confidential"]},
            ]},
            "fieldSelector": {"requirements": [
                {"key": "metadata.namespace", "operator": "NotIn", "values": ["supersecret"]},
            ]},
        }},
    })
    .to_string();
    let server = server::Server::start(
        "secret-labels-by-label-selector",
        &[("CVC5", script.to_str().unwrap())],
    );
    let timed_out = std::thread::scope(|scope| {
        let reads: Vec<_> = (0..4)
            .map(|_| scope.spawn(|| server.post("/authorize", &review)))
            .collect();
        reads
            .into_iter()
            .map(|read| read.join().unwrap())
            .filter(|(code, body)| *code == 500 && body.contains("the solver gave no answer"))
            .count()
    });
    assert_eq!(timed_out, 4);
    std::fs::remove_file(&hang).unwrap();
    let start = std::time::Instant::now();
    let (code, body) = server.post("/authorize", &review);
    assert_eq!(code, 200, "{body}");
    assert!(body.contains(r#""allowed":true"#), "{body}");
    assert!(
        start.elapsed() < std::time::Duration::from_secs(4),
        "{:?}",
        start.elapsed()
    );
}
