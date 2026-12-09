//! Reads through `POST /authorize`: no conditions, selectors reach the builder, the solver (a double here) decides
//! what partial evaluation leaves open, and a read is never allowed when the solver does not answer.

mod common;

use kca_core::authorizer::{OpenRead, QueryAnswer};
use kca_core::cedar_adapter::Schema;
use kca_webhook::config::{self, Config};
use kca_webhook::service::{ReadOracle, Reply, Service};
use serde_json::{json, Value};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

const SCHEMA: &str = r#"
namespace meta { type Labels = { "tier"?: String, "restricted"?: String }; type ObjectMeta = { "name"?: String, "namespace"?: String, "labels"?: Labels }; type Extra = { "mfa"?: Set<String> }; }
namespace k8s {
  entity User = { "username": String, "groups": Set<String>, "uid"?: String, "extra": meta::Extra };
  entity ServiceAccount = { "username": String, "groups": Set<String>, "uid"?: String, "extra": meta::Extra, "serviceAccountNamespace": String, "serviceAccountName": String };
  entity Node = { "username": String, "groups": Set<String>, "uid"?: String, "extra": meta::Extra, "nodeName": String };
  action "create", "update", "delete", "get", "list", "watch", "unsafe-delete-ignore-read-errors" appliesTo { principal: [User, ServiceAccount, Node], resource: [core::ConfigMap], context: {} };
  action "patch" in ["update"] appliesTo { principal: [User, ServiceAccount, Node], resource: [core::ConfigMap], context: {} };
  action "deletecollection" in ["delete"] appliesTo { principal: [User, ServiceAccount, Node], resource: [core::ConfigMap], context: {} };
}
namespace core {
  type ConfigMapV1 = { "metadata"?: meta::ObjectMeta };
  type Versioned = { "v1"?: ConfigMapV1 };
  entity ConfigMap = { "apiGroup": String, "resource": String, "subresource"?: String, "namespace"?: String, "name"?: String, "request"?: Versioned, "stored"?: Versioned };
}
"#;

/// `reader` may list the ConfigMaps of tier a (needs the object); `blocked` is forbidden to list those labelled
/// restricted (needs the object); `everyone` is decided by partial evaluation alone.
const POLICIES: &str = r#"
permit(principal is k8s::User, action == k8s::Action::"list", resource is core::ConfigMap)
when { principal.username == "reader" && resource has stored && resource.stored has v1 && resource.stored.v1 has metadata && resource.stored.v1.metadata has labels && resource.stored.v1.metadata.labels has tier && resource.stored.v1.metadata.labels.tier == "a" };
permit(principal is k8s::User, action == k8s::Action::"list", resource is core::ConfigMap)
when { principal.username == "blocked" };
forbid(principal is k8s::User, action == k8s::Action::"list", resource is core::ConfigMap)
when { principal.username == "blocked" && resource has stored && resource.stored has v1 && resource.stored.v1 has metadata && resource.stored.v1.metadata has labels && resource.stored.v1.metadata.labels has restricted && resource.stored.v1.metadata.labels.restricted == "yes" };
permit(principal is k8s::User, action == k8s::Action::"get", resource is core::ConfigMap) when { principal.username == "everyone" };
forbid(principal is k8s::User, action == k8s::Action::"watch", resource is core::ConfigMap) when { principal.username == "nobody" };
"#;

fn service(test: &str) -> Service {
    let dir = common::directory(test);
    common::write(&dir, "schema.cedarschema", SCHEMA);
    common::write(&dir, "resource-types.json", common::RESOURCE_TYPES);
    common::write(&dir.join("policies"), "case.cedar", POLICIES);
    let environment = [
        ("TLS_CERT_PATH", "/unused/server.crt".to_string()),
        ("TLS_KEY_PATH", "/unused/server.key".to_string()),
        ("CEDAR_SCHEMA_FILE", dir.join("schema.cedarschema").display().to_string()),
        ("CEDAR_POLICY_DIR", dir.join("policies").display().to_string()),
        ("CEDAR_RESOURCE_TYPES_FILE", dir.join("resource-types.json").display().to_string()),
    ];
    let config = Config::from_lookup(|name| environment.iter().find(|(key, _)| *key == name).map(|(_, value)| value.clone())).unwrap();
    Service::new(config::load(&config).unwrap(), false)
}

/// A solver that answers what it is told and remembers what it was asked.
struct Double {
    answers: (QueryAnswer, QueryAnswer),
    asked: Mutex<Vec<OpenRead>>,
}

impl Double {
    fn new(forbid: QueryAnswer, permit: QueryAnswer) -> Arc<Double> {
        Arc::new(Double { answers: (forbid, permit), asked: Mutex::new(Vec::new()) })
    }
}

impl ReadOracle for Double {
    fn answer<'a>(&'a self, _: &'a Schema, open: &'a OpenRead) -> Pin<Box<dyn Future<Output = (QueryAnswer, QueryAnswer)> + Send + 'a>> {
        self.asked.lock().unwrap().push(open.clone());
        let answers = self.answers;
        Box::pin(async move { answers })
    }
}

fn sar(user: &str, verb: &str, selectors: Value, opt_in: bool) -> Vec<u8> {
    let mut resource_attributes = json!({"verb": verb, "group": "", "version": "v1", "resource": "configmaps", "namespace": "ns"});
    for (key, value) in selectors.as_object().cloned().unwrap_or_default() {
        resource_attributes[key] = value;
    }
    let mut spec = json!({"user": user, "groups": ["g"], "uid": "u-1", "resourceAttributes": resource_attributes});
    if opt_in {
        spec["authorizationOptions"] = json!({"handledDecisionTypes": ["Allow", "Deny", "NoOpinion", "ConditionsMap", "Union"]});
    }
    serde_json::to_vec(&json!({"apiVersion": "authorization.k8s.io/v1", "kind": "SubjectAccessReview", "spec": spec})).unwrap()
}

fn tier_a() -> Value {
    json!({"labelSelector": {"requirements": [{"key": "tier", "operator": "In", "values": ["a"]}]}})
}

async fn status(service: &Arc<Service>, body: Vec<u8>) -> Value {
    let service = service.clone();
    let reply: Reply = tokio::task::spawn_blocking(move || service.authorize(&body)).await.unwrap();
    assert_eq!(reply.status, 200);
    serde_json::from_slice::<Value>(&reply.body).unwrap()["status"].clone()
}

fn allowed(status: &Value) -> bool {
    status["allowed"] == json!(true)
}

fn denied(status: &Value) -> bool {
    status["denied"] == json!(true)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_read_that_opts_in_gets_no_conditions_whatever_the_policies_leave_open() {
    let oracle = Double::new(QueryAnswer::Holds, QueryAnswer::Holds);
    let service = Arc::new(service("opt-in").with_read_oracle(oracle.clone()));
    for verb in ["list"] {
        let reply = status(&service, sar("reader", verb, tier_a(), true)).await;
        assert!(allowed(&reply), "{reply}");
        assert!(reply.get("conditionalDecision").is_none(), "{reply}");
    }
    // the same request as a write would have been conditional: reads never are
    let reply = status(&service, sar("reader", "list", json!({}), true)).await;
    assert!(reply.get("conditionalDecision").is_none(), "{reply}");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_answers_of_the_solver_decide_what_partial_evaluation_left_open() {
    let selectors = tier_a();
    for (forbid, permit, allow, deny) in [
        (QueryAnswer::Holds, QueryAnswer::Holds, true, false),
        (QueryAnswer::Holds, QueryAnswer::Fails, false, false),
        (QueryAnswer::Holds, QueryAnswer::NoAnswer, false, false),
        // the user `blocked` has an open forbid: its query decides
        (QueryAnswer::Fails, QueryAnswer::Holds, false, true),
        (QueryAnswer::NoAnswer, QueryAnswer::Holds, false, true),
    ] {
        let user = if forbid == QueryAnswer::Holds { "reader" } else { "blocked" };
        let service = Arc::new(service("answers").with_read_oracle(Double::new(forbid, permit)));
        let reply = status(&service, sar(user, "list", selectors.clone(), false)).await;
        assert_eq!((allowed(&reply), denied(&reply)), (allow, deny), "{forbid:?} {permit:?} {reply}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn without_a_solver_a_read_that_needs_one_is_never_allowed() {
    let service = Arc::new(service("no-solver"));
    // only a permit is open: NoOpinion
    let reply = status(&service, sar("reader", "list", tier_a(), false)).await;
    assert_eq!((allowed(&reply), denied(&reply)), (false, false), "{reply}");
    // a forbid is open: Deny
    let reply = status(&service, sar("blocked", "list", tier_a(), false)).await;
    assert_eq!((allowed(&reply), denied(&reply)), (false, true), "{reply}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_read_that_partial_evaluation_decides_does_not_ask_the_solver() {
    let oracle = Double::new(QueryAnswer::Holds, QueryAnswer::Holds);
    let service = Arc::new(service("decided").with_read_oracle(oracle.clone()));
    assert!(allowed(&status(&service, sar("everyone", "get", json!({}), false)).await));
    assert!(denied(&status(&service, sar("nobody", "watch", json!({}), true)).await));
    assert_eq!(oracle.asked.lock().unwrap().len(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn selectors_reach_the_selection_policy_and_the_raw_selector_does_not() {
    let oracle = Double::new(QueryAnswer::Holds, QueryAnswer::Holds);
    let service = Arc::new(service("selectors").with_read_oracle(oracle.clone()));
    let with_requirements = json!({
        "labelSelector": {"rawSelector": "tier=a", "requirements": [{"key": "tier", "operator": "In", "values": ["a"]}]},
        "fieldSelector": {"requirements": [{"key": "metadata.name", "operator": "NotIn", "values": ["secret"]}]},
    });
    status(&service, sar("reader", "list", with_requirements, false)).await;
    let only_raw = json!({"labelSelector": {"rawSelector": "tier=a"}});
    status(&service, sar("reader", "list", only_raw, false)).await;
    let asked = oracle.asked.lock().unwrap();
    assert_eq!(asked.len(), 2);
    let first = asked[0].selection.clone().unwrap();
    assert!(first.contains(r#"["a"].contains("#), "{first}");
    assert!(first.contains(r#"["secret"].contains("#), "{first}");
    let second = asked[1].selection.clone().unwrap();
    assert!(!second.contains(r#"["a"].contains("#), "the raw selector is ignored: {second}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_panic_while_deciding_a_read_is_a_deny() {
    let service = Arc::new(service("panic").panicking_for_tests());
    let reply = status(&service, sar("reader", "list", tier_a(), true)).await;
    assert!(denied(&reply), "{reply}");
}

#[test]
fn the_solver_timeout_is_validated() {
    let lookup = |timeout: Option<&'static str>| {
        let mut environment = vec![
            ("TLS_CERT_PATH", "/unused/c"),
            ("TLS_KEY_PATH", "/unused/k"),
            ("CEDAR_SCHEMA_FILE", "/unused/s"),
            ("CEDAR_POLICY_DIR", "/unused/p"),
            ("CEDAR_RESOURCE_TYPES_FILE", "/unused/r"),
        ];
        if let Some(timeout) = timeout {
            environment.push(("CEDAR_READ_SOLVER_TIMEOUT_MS", timeout));
        }
        Config::from_lookup(move |name| environment.iter().find(|(key, _)| *key == name).map(|(_, value)| value.to_string()))
    };
    assert_eq!(lookup(None).unwrap().read_solver_timeout_milliseconds, 2000);
    assert_eq!(lookup(Some("4749")).unwrap().read_solver_timeout_milliseconds, 4749);
    for bad in ["0", "4750", "60000", "abc", "-1"] {
        assert!(lookup(Some(bad)).is_err(), "{bad}");
    }
}
