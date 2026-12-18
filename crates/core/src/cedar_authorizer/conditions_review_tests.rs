//! `/conditionsreview`: the `cedar` conditions a conditional answer carries, evaluated on the object of the write,
//! and the answers that fail closed. On the generated schema, except where a test says otherwise.

use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

use serde_json::{json, Value};

use super::CedarKubeAuthorizer;
use crate::cedar_adapter::{self, ConditionFormat, Schema, SchemaFormat};
use crate::k8s_authorizer::{
    AdmissionRequest, AdmissionUserInfo, Attributes, AuthorizerError, Condition,
    ConditionsAwareDecision, ConditionsMap, Decision, GroupVersionResource, KubernetesAuthorizer,
    RequestType, ResourceAttributes, UserInfo, Verb,
};
use crate::selector::{OpenRead, SelectorCheck};

struct NoSelectorCheck;

impl SelectorCheck for NoSelectorCheck {
    async fn all_selected_authorized(
        &self,
        _schema: &Schema,
        _open: OpenRead<'_>,
    ) -> Result<bool, AuthorizerError> {
        unreachable!("no read is evaluated here")
    }
}

const POLICIES: &str = r#"
// An Opaque secret may be created, unless its data has the key "danger".
permit (principal, action == k8s::Action::"create", resource is core::secrets)
when { resource has request.v1.type && resource.request.v1.type == "Opaque" };

forbid (principal, action == k8s::Action::"create", resource is core::secrets)
when { resource has request.v1.data && resource.request.v1.data.hasTag("danger") };

// An Opaque secret may be deleted.
permit (principal, action == k8s::Action::"delete", resource is core::secrets)
when { resource has stored.v1.type && resource.stored.v1.type == "Opaque" };

// A configmap may be updated when its data does not change.
permit (principal, action == k8s::Action::"update", resource is core::configmaps)
when { resource has request.v1.data && resource has stored.v1.data && resource.request.v1.data == resource.stored.v1.data };

// A configmap may be created when it has the label "team"; the labels are required in the schema.
permit (principal, action == k8s::Action::"create", resource is core::configmaps)
when { resource has request && resource.request.metadata.labels.hasTag("team") };
"#;

fn authorizer_on(schema: &str, policies: &str) -> CedarKubeAuthorizer<NoSelectorCheck> {
    let schema = Schema::parse(schema, SchemaFormat::Cedar).unwrap();
    let policies = cedar_adapter::PolicySet::from_str(policies, Arc::new(schema)).unwrap();
    CedarKubeAuthorizer::new(policies, NoSelectorCheck, ConditionFormat::Cedar)
}

fn authorizer() -> CedarKubeAuthorizer<NoSelectorCheck> {
    authorizer_on(
        include_str!("../../../../tests/testfiles/generated.cedarschema"),
        POLICIES,
    )
}

fn verb_of(operation: &str) -> Verb {
    operation.to_lowercase().parse().unwrap()
}

/// A write of `user` in the namespace `ns`, and the admission request of it.
fn write(
    operation: &str,
    resource: &str,
    object: Option<Value>,
    old_object: Option<Value>,
) -> (Attributes, AdmissionRequest) {
    let name = "o-1".to_string();
    let attributes = Attributes {
        user: UserInfo {
            name: "alice".to_string(),
            uid: None,
            groups: HashSet::from(["system:authenticated".to_string()]),
            extra: BTreeMap::new(),
        },
        verb: verb_of(operation),
        request_type: RequestType::Resource(ResourceAttributes {
            namespace: "ns".parse().unwrap(),
            resource: resource.parse().unwrap(),
            name: match operation {
                "CREATE" => "".parse().unwrap(),
                _ => name.parse().unwrap(),
            },
            api_group: "".parse().unwrap(),
            api_version: "v1".parse().unwrap(),
            field_selector: None,
            label_selector: None,
        }),
    };
    let admission = AdmissionRequest {
        uid: "u-1".to_string(),
        resource: GroupVersionResource {
            group: String::new(),
            version: "v1".to_string(),
            resource: resource.to_string(),
        },
        name,
        namespace: "ns".to_string(),
        operation: operation.to_string(),
        user_info: AdmissionUserInfo {
            username: "alice".to_string(),
            groups: vec!["system:authenticated".to_string()],
            ..Default::default()
        },
        object,
        old_object,
        ..Default::default()
    };
    (attributes, admission)
}

fn secret(secret_type: &str) -> Value {
    json!({"apiVersion": "v1", "kind": "Secret", "metadata": {"name": "o-1", "labels": {}, "annotations": {},
        "finalizers": []}, "type": secret_type})
}

fn configmap(data: Value, labels: Value) -> Value {
    json!({"apiVersion": "v1", "kind": "ConfigMap", "metadata": {"name": "o-1", "labels": labels}, "data": data})
}

/// The conditions map the authorizer answers for the write.
async fn map_of(
    authorizer: &CedarKubeAuthorizer<NoSelectorCheck>,
    attributes: Attributes,
) -> ConditionsMap {
    let response = authorizer.is_authorized(attributes).await.unwrap();
    match response.decision {
        Decision::Conditional(conditions) => conditions.into_iter().collect(),
        other => panic!("expected a conditional answer, got {other:?}"),
    }
}

/// The answer to the conditions review of the write.
async fn review(
    operation: &str,
    resource: &str,
    object: Option<Value>,
    old: Option<Value>,
) -> String {
    let authorizer = authorizer();
    let (attributes, admission) = write(operation, resource, object, old);
    let map = map_of(&authorizer, attributes).await;
    authorizer
        .evaluate_conditions(
            &ConditionsAwareDecision::conditions_map(map),
            Some(&admission),
        )
        .r#type
}

#[tokio::test]
async fn the_object_of_a_create_decides() {
    assert_eq!(
        review("CREATE", "secrets", Some(secret("Opaque")), None).await,
        "Allow"
    );
    assert_eq!(
        review(
            "CREATE",
            "secrets",
            Some(secret("kubernetes.io/basic-auth")),
            None
        )
        .await,
        "NoOpinion"
    );
}

#[tokio::test]
async fn a_forbid_on_the_object_keeps_the_permit_from_allowing() {
    let mut object = secret("Opaque");
    object["data"] = json!({"danger": "eA=="});
    assert_eq!(
        review("CREATE", "secrets", Some(object), None).await,
        "NoOpinion"
    );
}

#[tokio::test]
async fn the_stored_object_of_a_delete_decides() {
    assert_eq!(
        review("DELETE", "secrets", None, Some(secret("Opaque"))).await,
        "Allow"
    );
    assert_eq!(
        review(
            "DELETE",
            "secrets",
            None,
            Some(secret("kubernetes.io/basic-auth"))
        )
        .await,
        "NoOpinion"
    );
}

/// Two objects of equal content are equal, as in CEL.
#[tokio::test]
async fn objects_of_equal_content_are_equal() {
    let old = configmap(json!({"a": "1"}), json!({}));
    assert_eq!(
        review(
            "UPDATE",
            "configmaps",
            Some(configmap(json!({"a": "1"}), json!({}))),
            Some(old.clone())
        )
        .await,
        "Allow"
    );
    assert_eq!(
        review(
            "UPDATE",
            "configmaps",
            Some(configmap(json!({"a": "2"}), json!({}))),
            Some(old)
        )
        .await,
        "NoOpinion"
    );
}

/// The labels are required in the schema; an object without them makes the permit that reads them an error, not
/// false and not an Allow.
#[tokio::test]
async fn a_permit_that_reads_a_field_the_object_lacks_does_not_allow() {
    let with = configmap(json!({}), json!({"team": "a"}));
    assert_eq!(
        review("CREATE", "configmaps", Some(with), None).await,
        "Allow"
    );
    let mut without = configmap(json!({}), json!({}));
    without["metadata"]
        .as_object_mut()
        .unwrap()
        .remove("labels");
    assert_eq!(
        review("CREATE", "configmaps", Some(without), None).await,
        "NoOpinion"
    );
}

/// A condition that fails names the child entity it read by its id, and the API server returns the error to the
/// client that made the write: the id holds no value of the object. `deleted` is required in the schema and no
/// object has it.
#[tokio::test]
async fn the_error_of_a_failing_condition_holds_no_value_of_the_object() {
    let authorizer = authorizer_on(
        include_str!("../../../../demo/e2e.cedarschema"),
        r#"permit (principal is k8s::User, action == k8s::Action::"delete", resource is core::secrets)
when { resource has stored.metadata && resource.stored.metadata.deleted == false };"#,
    );
    let old = json!({"apiVersion": "v1", "kind": "Secret", "metadata": {"name": "o-1", "annotations": {
        "kubectl.kubernetes.io/last-applied-configuration": "{\"data\":{\"password\":\"SUPERSECRET\"}}"}},
        "data": {"password": "U1VQRVJTRUNSRVQ="}});
    let (attributes, admission) = write("DELETE", "secrets", None, Some(old));
    let map = map_of(&authorizer, attributes).await;
    let decision = authorizer.evaluate_conditions(
        &ConditionsAwareDecision::conditions_map(map),
        Some(&admission),
    );
    let text = serde_json::to_string(&decision).unwrap();
    assert_eq!(decision.r#type, "NoOpinion", "{text}");
    assert!(text.contains("evaluated to an error"), "{text}");
    for value in [
        "SUPERSECRET",
        "U1VQRVJTRUNSRVQ=",
        "last-applied-configuration",
        "o-1",
    ] {
        assert!(!text.contains(value), "{value} in {text}");
    }
}

/// The map of a create of an Opaque secret, and its admission request.
async fn opaque_create() -> (ConditionsMap, AdmissionRequest) {
    let (attributes, admission) = write("CREATE", "secrets", Some(secret("Opaque")), None);
    (map_of(&authorizer(), attributes).await, admission)
}

fn evaluate(map: ConditionsMap, admission: Option<&AdmissionRequest>) -> ConditionsAwareDecision {
    authorizer().evaluate_conditions(&ConditionsAwareDecision::conditions_map(map), admission)
}

/// A decision that is not a conditions map this webhook wrote is Deny, also one that would allow.
#[tokio::test]
async fn a_decision_this_webhook_did_not_write_is_deny() {
    let (map, admission) = opaque_create().await;
    for decision in [
        json!({"type": "Allow", "allow": {}}),
        json!({"type": "NoOpinion", "noOpinion": {}}),
        json!({"type": "Union", "union": [{"authorizerName": "a", "decision": {"type": "Allow", "allow": {}}}]}),
        json!({"type": "Frobnicate"}),
        json!({"type": "ConditionsMap"}),
        json!({"type": "ConditionsMap", "conditionsMap": map, "allow": {}}),
    ] {
        let decision: ConditionsAwareDecision = serde_json::from_value(decision.clone()).unwrap();
        assert_eq!(
            authorizer()
                .evaluate_conditions(&decision, Some(&admission))
                .r#type,
            "Deny",
            "{decision:?}"
        );
    }
    let mut other_type = map.clone();
    other_type.allow_conditions[0].r#type = "authorizer.kubernetes.io/cel".to_string();
    let mut not_a_policy = map.clone();
    not_a_policy.allow_conditions[0].condition = "true".to_string();
    for map in [other_type, not_a_policy] {
        assert_eq!(evaluate(map, Some(&admission)).r#type, "Deny");
    }
}

/// When the request cannot be built, the failure decision of the map, which is never Allow.
#[tokio::test]
async fn a_request_that_cannot_be_built_is_the_failure_decision() {
    let (map, admission) = opaque_create().await;
    let mut wrong_type = admission.clone();
    wrong_type.object = Some(json!({"metadata": {}, "type": 5}));
    let mut no_object = admission.clone();
    no_object.object = None;
    let mut converted = admission.clone();
    converted.request_resource = Some(GroupVersionResource {
        group: String::new(),
        version: "v2".to_string(),
        resource: "secrets".to_string(),
    });
    let mut operation = admission.clone();
    operation.operation = "PATCH".to_string();
    for admission in [
        None,
        Some(&wrong_type),
        Some(&no_object),
        Some(&converted),
        Some(&operation),
    ] {
        let decision = evaluate(map.clone(), admission);
        assert_eq!(decision.r#type, "NoOpinion", "{admission:?}");
        assert!(decision.no_opinion.unwrap().evaluation_error.is_some());
    }
    // With a Deny condition, the failure decision is Deny.
    let mut with_deny = map.clone();
    with_deny.deny_conditions = with_deny.allow_conditions.clone();
    assert_eq!(evaluate(with_deny, Some(&wrong_type)).r#type, "Deny");
}

/// A condition that fails to evaluate is an error of its effect: Deny for a Deny condition, NoOpinion for the
/// others. A condition without text (too long to be written) is one.
#[tokio::test]
async fn a_condition_that_fails_is_closed_for_its_effect() {
    let (map, admission) = opaque_create().await;
    let holds = map.allow_conditions[0].clone();
    let erroring = Condition {
        id: "kubernetes.cedarpolicy.com/failing".to_string(),
        condition:
            r#"forbid (principal, action, resource) when { resource.request.v1.missing == "x" };"#
                .parse::<cedar_policy::Policy>()
                .unwrap()
                .to_json()
                .unwrap()
                .to_string(),
        r#type: cedar_adapter::CEDAR_CONDITION_TYPE.to_string(),
        description: None,
    };
    let without_text = Condition {
        condition: String::new(),
        ..erroring.clone()
    };
    for failing in [erroring, without_text] {
        let deny = ConditionsMap {
            deny_conditions: vec![failing.clone()],
            allow_conditions: vec![holds.clone()],
            ..Default::default()
        };
        assert_eq!(evaluate(deny, Some(&admission)).r#type, "Deny");
        let no_opinion = ConditionsMap {
            no_opinion_conditions: vec![failing.clone()],
            allow_conditions: vec![holds.clone()],
            ..Default::default()
        };
        assert_eq!(evaluate(no_opinion, Some(&admission)).r#type, "NoOpinion");
        let allow = ConditionsMap {
            allow_conditions: vec![failing],
            ..Default::default()
        };
        assert_eq!(evaluate(allow, Some(&admission)).r#type, "NoOpinion");
    }
    assert_eq!(evaluate(map, Some(&admission)).r#type, "Allow");
}

/// A condition on `namespaceMetadata` gets the failure decision: nothing can look the Namespace up yet.
/// `serviceaccount-namespace.cedar` lets a service account create pods in its namespace when it has a label.
#[tokio::test]
async fn a_condition_on_namespace_metadata_is_the_failure_decision() {
    let authorizer = authorizer_on(
        include_str!("../../../../demo/e2e.cedarschema"),
        include_str!("../../../../tests/testfiles/serviceaccount-namespace.cedar"),
    );
    let (mut attributes, mut admission) = write(
        "CREATE",
        "pods",
        Some(json!({"apiVersion": "v1", "kind": "Pod", "metadata": {"name": "o-1"}})),
        None,
    );
    attributes.user.name = "system:serviceaccount:ns:sa".to_string();
    admission.user_info.username = "system:serviceaccount:ns:sa".to_string();
    let map = map_of(&authorizer, attributes).await;
    let decision = authorizer.evaluate_conditions(
        &ConditionsAwareDecision::conditions_map(map),
        Some(&admission),
    );
    assert_eq!(decision.r#type, "NoOpinion");
    assert!(decision
        .no_opinion
        .unwrap()
        .reason
        .unwrap()
        .contains("namespaceMetadata"));
}

/// A resource type that declares `namespaceMetadata` (every namespaced type of `demo/e2e.cedarschema`) is
/// evaluated when no condition reads it: an Opaque secret is allowed, a basic-auth one is not.
#[tokio::test]
async fn a_type_with_namespace_metadata_is_evaluated_without_it() {
    let authorizer = authorizer_on(include_str!("../../../../demo/e2e.cedarschema"), POLICIES);
    for (secret_type, want) in [
        ("Opaque", "Allow"),
        ("kubernetes.io/basic-auth", "NoOpinion"),
    ] {
        let (attributes, admission) = write("CREATE", "secrets", Some(secret(secret_type)), None);
        let map = map_of(&authorizer, attributes).await;
        let decision = authorizer.evaluate_conditions(
            &ConditionsAwareDecision::conditions_map(map),
            Some(&admission),
        );
        assert_eq!(decision.r#type, want, "{secret_type}: {decision:?}");
    }
}
