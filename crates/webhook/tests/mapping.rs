//! Every wire field the webhook maps into `kca-core` reaches the entities: one SubjectAccessReview
//! and one set of AuthorizationConditionsReviews with a distinct, non-default value in each field,
//! and a `forbid` per field that applies when the field is lost.

use kubernetes_cedar_authorizer::config;
use kubernetes_cedar_authorizer::service::Service;
use serde_json::{json, Value};

const SCHEMA: &str = r#"
namespace meta {
  type Labels = { "tier"?: String };
  type ObjectMeta = { "name"?: String, "labels"?: Labels };
  type Extra = { "k"?: Set<String> };
}
namespace k8s {
  entity User = { "username": String, "groups": Set<String>, "uid"?: String, "extra": meta::Extra };
  entity ServiceAccount = { "username": String, "groups": Set<String>, "uid"?: String, "extra": meta::Extra, "serviceAccountNamespace": String, "serviceAccountName": String };
  entity Node = { "username": String, "groups": Set<String>, "uid"?: String, "extra": meta::Extra, "nodeName": String };
  action "create", "update", "delete" appliesTo { principal: [User, ServiceAccount, Node], resource: [core::configmaps, core::configmaps_status, core::namespaces, apps::deployments], context: {} };
}
@apiGroup("")
namespace core {
  type V = { "metadata"?: meta::ObjectMeta };
  entity configmaps = { "apiGroup": String, "resource": String, "subresource"?: String, "namespace"?: String, "name"?: String,
                       "request"?: { "v1"?: V }, "stored"?: { "v1"?: V } };
  entity configmaps_status = { "apiGroup": String, "resource": String, "subresource"?: String, "namespace"?: String, "name"?: String,
                             "request"?: { "v1"?: V, "v2"?: V }, "stored"?: { "v1"?: V, "v2"?: V } };
  entity namespaces = { "apiGroup": String, "resource": String, "subresource"?: String, "namespace"?: String, "name"?: String,
                       "request"?: { "v1"?: V }, "stored"?: { "v1"?: V } };
}
@apiGroup("apps")
namespace apps {
  entity deployments = { "apiGroup": String, "resource": String, "subresource"?: String, "namespace"?: String, "name"?: String,
                        "request"?: { "v1"?: core::V }, "stored"?: { "v1"?: core::V } };
}
"#;

/// `e2e-sar`: decided at authorization, one forbid per SubjectAccessReview field.
/// `e2e-acr`: decided at admission, one forbid per AdmissionRequest field.
const POLICIES: &str = r#"
permit(principal is k8s::User, action == k8s::Action::"update", resource is core::configmaps_status) when { principal.username == "e2e-sar" };
forbid(principal, action, resource) when { principal.username == "e2e-sar" } unless { principal has uid && principal.uid == "u-9" };
forbid(principal, action, resource) when { principal.username == "e2e-sar" } unless { principal.groups.contains("g9") };
forbid(principal, action, resource) when { principal.username == "e2e-sar" } unless { principal.extra has k && principal.extra.k.contains("v9") };
forbid(principal, action, resource) when { principal.username == "e2e-sar" } unless { resource has name && resource.name == "n9" };
forbid(principal, action, resource) when { principal.username == "e2e-sar" } unless { resource has namespace && resource.namespace == "ns9" };
forbid(principal, action, resource) when { principal.username == "e2e-sar" } unless { resource has subresource && resource.subresource == "status" };

permit(principal is k8s::User, action == k8s::Action::"update", resource is core::configmaps_status)
  when { principal.username == "e2e-acr" && resource has request && resource.request has v2 && resource.request.v2 has metadata
         && resource.request.v2.metadata has labels && resource.request.v2.metadata.labels has tier && resource.request.v2.metadata.labels.tier == "new9" };
forbid(principal, action == k8s::Action::"update", resource is core::configmaps_status) when { principal.username == "e2e-acr" }
  unless { resource has stored && resource.stored has v2 && resource.stored.v2 has metadata && resource.stored.v2.metadata has labels
           && resource.stored.v2.metadata.labels has tier && resource.stored.v2.metadata.labels.tier == "old9" };
forbid(principal, action == k8s::Action::"update", resource is core::configmaps_status) when { principal.username == "e2e-acr" }
  unless { resource has name && resource.name == "n9" };
forbid(principal, action == k8s::Action::"update", resource) when { principal.username == "e2e-acr" } unless { principal has uid && principal.uid == "u-9" };
forbid(principal, action == k8s::Action::"update", resource) when { principal.username == "e2e-acr" } unless { principal.groups.contains("g9") };
forbid(principal, action == k8s::Action::"update", resource) when { principal.username == "e2e-acr" } unless { principal.extra has k && principal.extra.k.contains("v9") };

permit(principal is k8s::User, action == k8s::Action::"create", resource is core::configmaps)
  when { principal.username == "e2e-acr" && resource has name && resource.name == "obj9" };

permit(principal is k8s::User, action == k8s::Action::"create", resource is core::namespaces)
  when { principal.username == "e2e-ns" && resource has name && resource.name like "team-*" };
forbid(principal is k8s::User, action == k8s::Action::"create", resource is core::namespaces)
  when { principal.username == "e2e-ns" && resource has namespace && resource.namespace == "team-locked" };

permit(principal is k8s::User, action == k8s::Action::"create", resource is apps::deployments)
  when { principal.username == "e2e-dep" && resource has request && resource.request has v1 && resource.request.v1 has metadata
         && resource.request.v1.metadata has name && resource.request.v1.metadata.name == "d9" };
"#;

fn service() -> Service {
    Service::new(config::load_texts(SCHEMA, POLICIES).unwrap(), false)
}

const FIVE: [&str; 5] = ["Allow", "Deny", "NoOpinion", "ConditionsMap", "Union"];

fn sar(user: &str, verb: &str, subresource: &str, name: &str, namespace: &str) -> Value {
    sar_for(user, verb, subresource, name, namespace, true)
}

/// `aware`: the client handles conditions; otherwise it gets the fold.
fn sar_for(
    user: &str,
    verb: &str,
    subresource: &str,
    name: &str,
    namespace: &str,
    aware: bool,
) -> Value {
    let mut body = json!({"apiVersion": "authorization.k8s.io/v1", "kind": "SubjectAccessReview", "spec": {
        "user": user, "uid": "u-9", "groups": ["g9"], "extra": {"k": ["v9"]},
        "resourceAttributes": {"verb": verb, "group": "", "version": "v1", "resource": "configmaps",
                               "subresource": subresource, "name": name, "namespace": namespace},
        "authorizationOptions": {"handledDecisionTypes": FIVE},
    }});
    if !aware {
        body["spec"]
            .as_object_mut()
            .unwrap()
            .remove("authorizationOptions");
    }
    body
}

fn status(service: &Service, body: &Value) -> Value {
    let reply = service.authorize(&serde_json::to_vec(body).unwrap());
    assert_eq!(reply.status, 200);
    serde_json::from_slice::<Value>(&reply.body).unwrap()["status"].clone()
}

fn decision_of_status(status: &Value) -> &'static str {
    if status.get("conditionalDecision").is_some() {
        "Conditional"
    } else if status["allowed"] == true {
        "Allow"
    } else if status["denied"] == true
        || status["reason"] == "no allow policy matched, or a forbid policy matched"
    {
        // a Deny of the policies is answered NoOpinion with this reason
        "Deny"
    } else {
        "NoOpinion"
    }
}

#[test]
fn every_subject_access_review_field_reaches_the_principal_and_the_resource() {
    let service = service();
    let decide = |body: Value| decision_of_status(&status(&service, &body));
    // a client without conditions: the decision is the fold (an attribute the partial request
    // leaves out, such as an absent uid, can leave a residual, which then folds)
    let all = sar_for("e2e-sar", "update", "status", "n9", "ns9", false);
    assert_eq!(
        decide(all.clone()),
        "Allow",
        "every field as the policies want it"
    );
    // each row: one field lost or changed, the decision it must give
    let rows: Vec<(&str, Box<dyn Fn(&mut Value)>, &str)> = vec![
        ("uid", Box::new(|b| b["spec"]["uid"] = json!("")), "Deny"),
        (
            "groups",
            Box::new(|b| b["spec"]["groups"] = json!([])),
            "Deny",
        ),
        (
            "extra",
            Box::new(|b| b["spec"]["extra"] = json!({})),
            "Deny",
        ),
        (
            "name",
            Box::new(|b| b["spec"]["resourceAttributes"]["name"] = json!("other")),
            "Deny",
        ),
        (
            "namespace",
            Box::new(|b| b["spec"]["resourceAttributes"]["namespace"] = json!("other")),
            "Deny",
        ),
        // without the subresource the request is on core::configmaps, where no permit is
        (
            "subresource",
            Box::new(|b| b["spec"]["resourceAttributes"]["subresource"] = json!("")),
            "Deny",
        ),
        (
            "verb",
            Box::new(|b| b["spec"]["resourceAttributes"]["verb"] = json!("delete")),
            "NoOpinion",
        ),
        (
            "resource",
            Box::new(|b| b["spec"]["resourceAttributes"]["resource"] = json!("secrets")),
            "NoOpinion",
        ),
        (
            "group",
            Box::new(|b| b["spec"]["resourceAttributes"]["group"] = json!("apps")),
            "NoOpinion",
        ),
        (
            "user",
            Box::new(|b| b["spec"]["user"] = json!("e2e-other")),
            "NoOpinion",
        ),
    ];
    for (field, change, expected) in rows {
        let mut body = all.clone();
        change(&mut body);
        assert_eq!(decide(body), expected, "SubjectAccessReview field {field}");
    }
}

fn admission(
    operation: &str,
    sub_resource: &str,
    name: &str,
    object: Value,
    old_object: Value,
) -> Value {
    json!({
        "uid": "req-9", "operation": operation, "name": name, "namespace": "ns9",
        // a converted request: the kind's version is not the resource's (Kubernetes does this for
        // a resource served in several versions)
        "requestKind": {"group": "", "version": object["apiVersion"].as_str().unwrap_or("v1"), "kind": "ConfigMap"},
        "requestResource": {"group": "", "version": "v1", "resource": "configmaps"},
        "requestSubResource": sub_resource,
        "userInfo": {"username": "e2e-acr", "uid": "u-9", "groups": ["g9"], "extra": {"k": ["v9"]}},
        "object": object, "oldObject": old_object,
    })
}

fn evaluate(service: &Service, decision: &Value, admission_request: &Value) -> String {
    let body = json!({"apiVersion": "authorization.k8s.io/v1alpha1", "kind": "AuthorizationConditionsReview",
                      "request": {"decision": decision, "admissionRequest": admission_request}});
    let reply = service.conditions_review(&serde_json::to_vec(&body).unwrap());
    assert_eq!(reply.status, 200);
    let answer: Value = serde_json::from_slice(&reply.body).unwrap();
    assert_eq!(answer["response"]["uid"], "req-9");
    answer["response"]["decision"]["type"]
        .as_str()
        .unwrap()
        .to_string()
}

fn labelled(version: &str, tier: &str) -> Value {
    json!({"apiVersion": version, "kind": "ConfigMap", "metadata": {"labels": {"tier": tier}}})
}

#[test]
fn every_admission_request_field_reaches_the_entities() {
    let service = service();
    // an update of configmaps/status whose name is not known at authorization: everything about
    // the object, the name and the stored object is decided at admission
    let issued = status(&service, &sar("e2e-acr", "update", "status", "", "ns9"));
    assert_eq!(decision_of_status(&issued), "Conditional", "{issued}");
    let decision = issued["conditionalDecision"].clone();
    let all = admission(
        "UPDATE",
        "status",
        "n9",
        labelled("v2", "new9"),
        labelled("v2", "old9"),
    );
    assert_eq!(all["requestKind"]["version"], "v2");
    assert_eq!(all["requestResource"]["version"], "v1");
    assert_eq!(
        evaluate(&service, &decision, &all),
        "Allow",
        "every field as the policies want it"
    );
    let rows: Vec<(&str, Box<dyn Fn(&mut Value)>, &str)> = vec![
        (
            "name",
            Box::new(|a| a["name"] = json!("other")),
            "NoOpinion",
        ),
        (
            "oldObject",
            Box::new(|a| a["oldObject"] = labelled("v2", "other")),
            "NoOpinion",
        ),
        (
            "object",
            Box::new(|a| a["object"] = labelled("v2", "other")),
            "NoOpinion",
        ),
        // the object is in the version of requestKind, not requestResource
        (
            "requestKind",
            Box::new(|a| a["requestKind"]["version"] = json!("v1")),
            "NoOpinion",
        ),
        (
            "requestResource",
            Box::new(|a| a["requestResource"]["resource"] = json!("secrets")),
            "NoOpinion",
        ),
        (
            "requestSubResource",
            Box::new(|a| a["requestSubResource"] = json!("")),
            "NoOpinion",
        ),
    ];
    for (field, change, expected) in rows {
        let mut body = all.clone();
        change(&mut body);
        assert_eq!(
            evaluate(&service, &decision, &body),
            expected,
            "AdmissionRequest field {field}"
        );
    }

    // a create: the name comes from the object because the operation is CREATE
    let issued = status(&service, &sar("e2e-acr", "create", "", "", "ns9"));
    assert_eq!(decision_of_status(&issued), "Conditional", "{issued}");
    let decision = issued["conditionalDecision"].clone();
    let named = json!({"apiVersion": "v1", "kind": "ConfigMap", "metadata": {"name": "obj9"}});
    let create = admission("CREATE", "", "", named, Value::Null);
    assert_eq!(evaluate(&service, &decision, &create), "Allow");
    let mut other_operation = create.clone();
    other_operation["operation"] = json!("UPDATE");
    assert_eq!(
        evaluate(&service, &decision, &other_operation),
        "NoOpinion",
        "AdmissionRequest field operation"
    );
}

/// The `groups` and `extra` of the AdmissionRequest's `userInfo` reach the principal the conditions are
/// evaluated for. A residual made by this webhook never reads them (see the next test), but the
/// endpoint takes the residual from the request, so it is given one that does: a `forbid` that applies
/// to a user in the group `g9` and to a user with the extra value `v9`.
#[test]
fn the_groups_and_extra_of_the_admission_request_reach_the_principal() {
    let service = service();
    let forbid_when = |body: Value| {
        let policy = json!({"effect": "forbid", "principal": {"op": "All"}, "action": {"op": "All"},
            "resource": {"op": "All"}, "conditions": [{"kind": "when", "body": body}]});
        json!({"type": "ConditionsMap", "conditionsMap": {"denyConditions": [{
            "id": "kubernetes.cedarpolicy.com/p-test",
            "type": "kubernetes.cedarpolicy.com/residual-policy",
            "condition": policy.to_string(), "description": "test"}]}})
    };
    let attribute = |name: &str| json!({".": {"left": {"Var": "principal"}, "attr": name}});
    let contains =
        |left: Value, value: &str| json!({"contains": {"left": left, "right": {"Value": value}}});
    let in_group = forbid_when(contains(attribute("groups"), "g9"));
    let has_extra = forbid_when(json!({"&&": {
        "left": {"has": {"left": attribute("extra"), "attr": "k"}},
        "right": contains(json!({".": {"left": attribute("extra"), "attr": "k"}}), "v9"),
    }}));
    let create = admission(
        "CREATE",
        "",
        "",
        json!({"apiVersion": "v1", "kind": "ConfigMap"}),
        Value::Null,
    );
    for (decision, field) in [(&in_group, "groups"), (&has_extra, "extra")] {
        assert_eq!(
            evaluate(&service, decision, &create),
            "Deny",
            "userInfo.{field} reaches the principal"
        );
        let mut without = create.clone();
        without["userInfo"][field] = Value::Null;
        assert_eq!(
            evaluate(&service, decision, &without),
            "NoOpinion",
            "without userInfo.{field} the forbid does not apply"
        );
    }
}

/// An optional principal attribute the SubjectAccessReview does not carry (no `uid`) is left open by
/// Cedar's partial evaluation, and the residual names the principal by its id (the digest of the
/// username when there is no uid). At admission the principal is built from `userInfo`: the same user
/// gives the same id. Another uid gives another entity id, so the principal the residual names is not
/// in the entities; for this policy (`forbid ... unless { principal has uid && ... }`) the `has` is
/// then false and the forbid applies. A forbid of the form `when { principal has uid && ... }` would
/// not apply in that case. Only a pair of reviews that disagree about the user reaches this; the API
/// server sends the same user in both.
#[test]
fn a_principal_left_open_at_authorization_is_rebuilt_from_the_user_info() {
    let service = service();
    let mut body = sar("e2e-acr", "update", "status", "", "ns9");
    body["spec"]["uid"] = json!("");
    let issued = status(&service, &body);
    assert_eq!(decision_of_status(&issued), "Conditional", "{issued}");
    let decision = issued["conditionalDecision"].clone();
    let mut same_user = admission(
        "UPDATE",
        "status",
        "n9",
        labelled("v2", "new9"),
        labelled("v2", "old9"),
    );
    same_user["userInfo"]["uid"] = json!("");
    // the same user without a uid: the forbid on the uid applies (a forbid condition is NoOpinion)
    assert_eq!(evaluate(&service, &decision, &same_user), "NoOpinion");
    let mut other_uid = same_user.clone();
    other_uid["userInfo"]["uid"] = json!("u-9");
    assert_eq!(
        evaluate(&service, &decision, &other_uid),
        "NoOpinion",
        "another principal than the one authorized"
    );
}

/// When the SubjectAccessReview carries every principal attribute, partial evaluation resolves them
/// all at authorization and the residual policies carry no reference to the principal: then the
/// AdmissionRequest principal fields cannot change an evaluation. `groups` and `extra` are required
/// attributes, always present at authorization (an `extra` key that is absent is known absent), so
/// `userInfo.groups` and `userInfo.extra` can never change one. This test pins that premise.
#[test]
fn residual_policies_carry_no_principal_reference() {
    let service = service();
    let issued = status(&service, &sar("e2e-acr", "update", "status", "", "ns9"));
    let map = &issued["conditionalDecision"]["conditionsMap"];
    let mut texts = 0;
    for list in ["denyConditions", "noOpinionConditions", "allowConditions"] {
        for condition in map[list].as_array().into_iter().flatten() {
            let text = condition["condition"].as_str().unwrap();
            texts += 1;
            assert!(
                !text.contains(r#"{"Var":"principal"}"#) && !text.contains("k8s::User"),
                "{text}"
            );
            // a namespace the SubjectAccessReview carries is folded: no residual reads it (an empty one
            // stays open and is read from the AdmissionRequest, see the next test)
            assert!(!text.contains(r#""attr":"namespace""#), "{text}");
        }
    }
    assert_eq!(texts, 3, "{map}");
}

/// The namespace: when the SubjectAccessReview has none (`""`), the resource entity has no
/// `namespace` attribute at authorization, Cedar leaves `resource has namespace` open, and the
/// residual is decided by the AdmissionRequest's `namespace`. The API server
/// sends the same namespace in both reviews except when a Namespace is created with
/// `metadata.name`: the SubjectAccessReview then has none and the AdmissionRequest carries the
/// object's name as its namespace (`handlers/create.go:152-157`, see the next test). With
/// `generateName` both stay empty. This pair (a ConfigMapStatus with namespaces that differ) does not
/// occur; it shows that the field is mapped.
#[test]
fn an_empty_namespace_at_authorization_is_read_from_the_admission_request() {
    let service = service();
    let issued = status(&service, &sar("e2e-sar", "update", "status", "n9", ""));
    assert_eq!(decision_of_status(&issued), "Conditional", "{issued}");
    let decision = issued["conditionalDecision"].clone();
    let mut with_namespace = admission(
        "UPDATE",
        "status",
        "n9",
        labelled("v2", "new9"),
        labelled("v2", "old9"),
    );
    with_namespace["userInfo"]["username"] = json!("e2e-sar");
    assert_eq!(with_namespace["namespace"], "ns9");
    assert_eq!(evaluate(&service, &decision, &with_namespace), "Allow");
    let mut without = with_namespace.clone();
    without["namespace"] = json!("");
    assert_eq!(evaluate(&service, &decision, &without), "NoOpinion");
}

/// Creating a Namespace with `metadata.name`: the SubjectAccessReview has no namespace and no name
/// (`POST /api/v1/namespaces`), the AdmissionRequest has both set to the object's name
/// (`create.go:152-154` takes the name from the object, `:155-157` sets `namespace = name` for the
/// namespaces resource). The forbid on the namespace is decided at admission from that value. With `generateName` and no `metadata.name` both stay empty in the
/// AdmissionRequest (the name is generated later, `registry/generic/registry/store.go:619-625`); only
/// the object has the name, so a policy on a Namespace create should test `resource.name`, not
/// `resource.namespace`.
#[test]
fn a_namespace_create_gets_its_namespace_from_the_admission_request() {
    let service = service();
    let mut body = sar("e2e-ns", "create", "", "", "");
    body["spec"]["resourceAttributes"]["resource"] = json!("namespaces");
    let issued = status(&service, &body);
    assert_eq!(decision_of_status(&issued), "Conditional", "{issued}");
    let decision = issued["conditionalDecision"].clone();
    let create = |name: &str| {
        let mut a = admission(
            "CREATE",
            "",
            name,
            json!({"apiVersion": "v1", "kind": "Namespace", "metadata": {"name": name}}),
            Value::Null,
        );
        a["namespace"] = json!(name);
        a["requestKind"] = json!({"group": "", "version": "v1", "kind": "Namespace"});
        a["requestResource"] = json!({"group": "", "version": "v1", "resource": "namespaces"});
        a["userInfo"]["username"] = json!("e2e-ns");
        a
    };
    assert_eq!(evaluate(&service, &decision, &create("team-a")), "Allow");
    // the forbid reads the namespace the AdmissionRequest carries (a forbid condition is NoOpinion)
    assert_eq!(
        evaluate(&service, &decision, &create("team-locked")),
        "NoOpinion"
    );
    assert_eq!(evaluate(&service, &decision, &create("other")), "NoOpinion");
}

/// A resource in a named API group: `requestResource.group` selects the entity type and
/// `requestKind.group` is part of the `apiVersion` the object must carry (`apps/v1`). Dropping either
/// group loses the object.
#[test]
fn the_api_groups_of_the_admission_request_reach_the_entities() {
    let service = service();
    let mut body = sar("e2e-dep", "create", "", "", "ns9");
    body["spec"]["resourceAttributes"]["group"] = json!("apps");
    body["spec"]["resourceAttributes"]["resource"] = json!("deployments");
    let issued = status(&service, &body);
    assert_eq!(decision_of_status(&issued), "Conditional", "{issued}");
    let decision = issued["conditionalDecision"].clone();
    let mut create = admission(
        "CREATE",
        "",
        "",
        json!({"apiVersion": "apps/v1", "kind": "Deployment", "metadata": {"name": "d9"}}),
        Value::Null,
    );
    create["requestKind"] = json!({"group": "apps", "version": "v1", "kind": "Deployment"});
    create["requestResource"] =
        json!({"group": "apps", "version": "v1", "resource": "deployments"});
    create["userInfo"]["username"] = json!("e2e-dep");
    assert_eq!(evaluate(&service, &decision, &create), "Allow");
    for (field, change) in [
        (
            "requestKind.group",
            Box::new(|a: &mut Value| a["requestKind"]["group"] = json!(""))
                as Box<dyn Fn(&mut Value)>,
        ),
        (
            "requestResource.group",
            Box::new(|a: &mut Value| a["requestResource"]["group"] = json!("")),
        ),
    ] {
        let mut body = create.clone();
        change(&mut body);
        assert_eq!(
            evaluate(&service, &decision, &body),
            "NoOpinion",
            "AdmissionRequest field {field}"
        );
    }
}
