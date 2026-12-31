//! `/conditionsreview`: the `cedar` conditions a conditional answer carries, evaluated on the object of the write,
//! and the answers that fail closed. On the generated schema, except where a test says otherwise.

use std::collections::{BTreeMap, HashSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use serde_json::{json, Value};

use super::CedarKubeAuthorizer;
use crate::cedar_adapter::{self, ConditionFormat, Schema, SchemaFormat};
use crate::k8s_authorizer::{
    AdmissionRequest, AdmissionUserInfo, Attributes, AuthorizerError, Condition,
    ConditionsAwareDecision, ConditionsMap, Decision, GroupVersionResource, KubernetesAuthorizer,
    RequestType, ResourceAttributes, UserInfo, Verb,
};
use crate::namespaces::{LookupError, NamespaceSource, NoNamespaceSource};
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
            &NoNamespaceSource,
        )
        .await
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
    let decision = authorizer
        .evaluate_conditions(
            &ConditionsAwareDecision::conditions_map(map),
            Some(&admission),
            &NoNamespaceSource,
        )
        .await;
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

async fn evaluate(
    map: ConditionsMap,
    admission: Option<&AdmissionRequest>,
) -> ConditionsAwareDecision {
    authorizer()
        .evaluate_conditions(
            &ConditionsAwareDecision::conditions_map(map),
            admission,
            &NoNamespaceSource,
        )
        .await
}

/// A decision that is not a conditions map this webhook wrote gets its failure decision, also one that would allow:
/// Deny for a type the API server does not know or a map with a Deny condition, else NoOpinion.
#[tokio::test]
async fn a_decision_this_webhook_did_not_write_is_its_failure_decision() {
    let (map, admission) = opaque_create().await;
    let mut with_deny = map.clone();
    with_deny.deny_conditions = with_deny.allow_conditions.clone();
    for (decision, want) in [
        (json!({"type": "Allow", "allow": {}}), "NoOpinion"),
        (json!({"type": "NoOpinion", "noOpinion": {}}), "NoOpinion"),
        (
            json!({"type": "Union", "union": [{"authorizerName": "a", "decision": {"type": "Allow", "allow": {}}}]}),
            "NoOpinion",
        ),
        (json!({"type": "Deny", "deny": {}}), "Deny"),
        (json!({"type": "Frobnicate"}), "Deny"),
        (json!({"type": "ConditionsMap"}), "NoOpinion"),
        (
            json!({"type": "ConditionsMap", "conditionsMap": map, "allow": {}}),
            "NoOpinion",
        ),
        (
            json!({"type": "ConditionsMap", "conditionsMap": with_deny, "allow": {}}),
            "Deny",
        ),
    ] {
        let parsed: ConditionsAwareDecision = serde_json::from_value(decision.clone()).unwrap();
        let answer = authorizer()
            .evaluate_conditions(&parsed, Some(&admission), &NoNamespaceSource)
            .await;
        assert_eq!(answer.r#type, want, "{decision}");
    }
    let mut other_type = map.clone();
    other_type.allow_conditions[0].r#type = "authorizer.kubernetes.io/cel".to_string();
    let mut not_a_policy = map.clone();
    not_a_policy.allow_conditions[0].condition = "true".to_string();
    for map in [other_type, not_a_policy] {
        let mut with_deny = map.clone();
        with_deny.deny_conditions = with_deny.allow_conditions.clone();
        assert_eq!(evaluate(map, Some(&admission)).await.r#type, "NoOpinion");
        assert_eq!(evaluate(with_deny, Some(&admission)).await.r#type, "Deny");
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
        let decision = evaluate(map.clone(), admission).await;
        assert_eq!(decision.r#type, "NoOpinion", "{admission:?}");
        assert!(decision.no_opinion.unwrap().evaluation_error.is_some());
    }
    // With a Deny condition, the failure decision is Deny.
    let mut with_deny = map.clone();
    with_deny.deny_conditions = with_deny.allow_conditions.clone();
    assert_eq!(evaluate(with_deny, Some(&wrong_type)).await.r#type, "Deny");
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
        assert_eq!(evaluate(deny, Some(&admission)).await.r#type, "Deny");
        let no_opinion = ConditionsMap {
            no_opinion_conditions: vec![failing.clone()],
            allow_conditions: vec![holds.clone()],
            ..Default::default()
        };
        assert_eq!(
            evaluate(no_opinion, Some(&admission)).await.r#type,
            "NoOpinion"
        );
        let allow = ConditionsMap {
            allow_conditions: vec![failing],
            ..Default::default()
        };
        assert_eq!(evaluate(allow, Some(&admission)).await.r#type, "NoOpinion");
    }
    assert_eq!(evaluate(map, Some(&admission)).await.r#type, "Allow");
}

/// A source with one answer, which counts its lookups.
struct Fake {
    answer: fn() -> Result<Value, LookupError>,
    lookups: AtomicUsize,
}

impl Fake {
    fn new(answer: fn() -> Result<Value, LookupError>) -> Self {
        Self {
            answer,
            lookups: AtomicUsize::new(0),
        }
    }

    fn lookups(&self) -> usize {
        self.lookups.load(Ordering::SeqCst)
    }
}

impl NamespaceSource for Fake {
    async fn metadata(&self, namespace: &str) -> Result<Value, LookupError> {
        assert_eq!(namespace, "ns");
        self.lookups.fetch_add(1, Ordering::SeqCst);
        (self.answer)()
    }
}

fn labelled() -> Result<Value, LookupError> {
    Ok(json!({"name": "ns", "labels": {"serviceaccounts-allowed": "true"}}))
}

fn unlabelled() -> Result<Value, LookupError> {
    Ok(json!({"name": "ns", "labels": {}}))
}

fn locked() -> Result<Value, LookupError> {
    Ok(json!({"name": "ns", "labels": {"locked": ""}}))
}

type Answer = fn() -> Result<Value, LookupError>;

/// Each way a lookup fails.
const FAILED: [Answer; 4] = [
    || Err(LookupError::Failed("connection refused".to_string())),
    || Err(LookupError::Timeout),
    || Err(LookupError::NotFound),
    || Err(LookupError::NoSource),
];

/// The answer to the conditions review of a create of a pod in `ns` by the service account `ns:sa` on the
/// schema of the kind cluster, whose pods declare `namespaceMetadata`, with the Namespace from `namespaces`.
async fn review_pod_create(policies: &str, namespaces: &Fake) -> ConditionsAwareDecision {
    let authorizer = authorizer_on(include_str!("../../../../demo/e2e.cedarschema"), policies);
    let (mut attributes, mut admission) = write(
        "CREATE",
        "pods",
        Some(json!({"apiVersion": "v1", "kind": "Pod", "metadata": {"name": "o-1"}})),
        None,
    );
    attributes.user.name = "system:serviceaccount:ns:sa".to_string();
    admission.user_info.username = "system:serviceaccount:ns:sa".to_string();
    let map = map_of(&authorizer, attributes).await;
    authorizer
        .evaluate_conditions(
            &ConditionsAwareDecision::conditions_map(map),
            Some(&admission),
            namespaces,
        )
        .await
}

/// `serviceaccount-namespace.cedar` lets a service account create pods in its namespace when the Namespace has the label
/// `serviceaccounts-allowed: "true"`: the looked-up Namespace decides, in one lookup.
#[tokio::test]
async fn the_label_of_the_looked_up_namespace_decides() {
    let policies = include_str!("../../../../tests/testfiles/serviceaccount-namespace.cedar");
    for (answer, want) in [(labelled as Answer, "Allow"), (unlabelled, "NoOpinion")] {
        let namespaces = Fake::new(answer);
        let decision = review_pod_create(policies, &namespaces).await;
        assert_eq!(decision.r#type, want, "{decision:?}");
        assert_eq!(namespaces.lookups(), 1);
    }
}

/// A broad permit, and a forbid guarded by `resource has namespaceMetadata`.
const GUARDED_FORBID: &str = r#"
permit (principal is k8s::ServiceAccount, action == k8s::Action::"create", resource is core::pods);
forbid (principal, action == k8s::Action::"create", resource is core::pods)
when { resource has namespaceMetadata && resource.namespaceMetadata has labels &&
       resource.namespaceMetadata.labels.hasTag("locked") };
"#;

/// A failed lookup (an error, a timeout, a 404, no source) is the failure decision of the map, without evaluating
/// a condition: NoOpinion (a forbid is a NoOpinion condition), for the permit that needs the label and for a broad
/// permit with a forbid guarded by `has`. Reading a failed lookup as a Namespace without metadata would make the
/// guarded forbid not apply, and the broad permit allow.
#[tokio::test]
async fn a_failed_lookup_is_the_failure_decision() {
    let policies = include_str!("../../../../tests/testfiles/serviceaccount-namespace.cedar");
    for answer in FAILED {
        let namespaces = Fake::new(answer);
        let decision = review_pod_create(policies, &namespaces).await;
        assert_eq!(decision.r#type, "NoOpinion", "{decision:?}");
        let error = decision.no_opinion.unwrap().evaluation_error.unwrap();
        assert!(error.contains("the Namespace \"ns\""), "{error}");

        let decision = review_pod_create(GUARDED_FORBID, &namespaces).await;
        assert_eq!(decision.r#type, "NoOpinion", "{decision:?}");
        assert!(decision.no_opinion.unwrap().evaluation_error.is_some());
    }
    // The same forbid applies to a locked Namespace and not to another.
    for (answer, want) in [(locked as Answer, "NoOpinion"), (unlabelled, "Allow")] {
        let decision = review_pod_create(GUARDED_FORBID, &Fake::new(answer)).await;
        assert_eq!(decision.r#type, want, "{decision:?}");
    }
}

/// No lookup for a type that does not declare `namespaceMetadata` when no condition reads the namespace, nor for a
/// cluster-scoped request.
#[tokio::test]
async fn no_lookup_where_the_namespace_is_not_read() {
    let namespaces = Fake::new(|| panic!("no lookup"));
    let authorizer = authorizer();
    let (attributes, admission) = write("CREATE", "secrets", Some(secret("Opaque")), None);
    let map = map_of(&authorizer, attributes).await;
    let decision = authorizer
        .evaluate_conditions(
            &ConditionsAwareDecision::conditions_map(map),
            Some(&admission),
            &namespaces,
        )
        .await;
    assert_eq!(decision.r#type, "Allow");

    let authorizer = authorizer_on(
        include_str!("../../../../tests/testfiles/generated.cedarschema"),
        r#"permit (principal, action == k8s::Action::"create", resource is core::namespaces)
           when { resource has request.metadata.labels && resource.request.metadata.labels.hasTag("team") };"#,
    );
    let namespace = json!({"apiVersion": "v1", "kind": "Namespace",
        "metadata": {"name": "o-1", "labels": {"team": "a"}}});
    let (mut attributes, mut admission) = write("CREATE", "namespaces", Some(namespace), None);
    let RequestType::Resource(resource) = &mut attributes.request_type else {
        unreachable!()
    };
    resource.namespace = "".parse().unwrap();
    admission.namespace = String::new();
    let map = map_of(&authorizer, attributes).await;
    let decision = authorizer
        .evaluate_conditions(
            &ConditionsAwareDecision::conditions_map(map),
            Some(&admission),
            &namespaces,
        )
        .await;
    assert_eq!(decision.r#type, "Allow");
    assert_eq!(namespaces.lookups(), 0);
}

/// On the generated schema the namespace is the entity `k8s::Namespace`. A write whose policy reads its name or
/// its metadata is conditional, on `resource.namespace`; a conditions review fills the entity from the looked-up
/// Namespace, in one lookup, and a failed lookup is the failure decision.
#[tokio::test]
async fn the_namespace_entity_is_filled_from_the_lookup() {
    let authorizer = authorizer_on(
        include_str!("../../../../tests/testfiles/generated.cedarschema"),
        r#"permit (principal, action == k8s::Action::"create", resource is core::configmaps)
           when { resource has namespace && resource.namespace.name == "ns" &&
                  resource.namespace.metadata has labels &&
                  resource.namespace.metadata.labels.hasTag("serviceaccounts-allowed") };"#,
    );
    let (attributes, admission) = write(
        "CREATE",
        "configmaps",
        Some(configmap(json!({}), json!({}))),
        None,
    );
    let map = map_of(&authorizer, attributes).await;
    let condition = &map.allow_conditions[0].condition;
    assert!(
        condition.contains(r#"{".":{"left":{"Var":"resource"},"attr":"namespace"}}"#)
            && !condition.contains("k8s::Namespace"),
        "{condition}"
    );
    let answers = [(labelled as Answer, "Allow"), (unlabelled, "NoOpinion")]
        .into_iter()
        .chain(FAILED.map(|f| (f, "NoOpinion")));
    for (answer, want) in answers {
        let namespaces = Fake::new(answer);
        let decision = authorizer
            .evaluate_conditions(
                &ConditionsAwareDecision::conditions_map(map.clone()),
                Some(&admission),
                &namespaces,
            )
            .await;
        assert_eq!(decision.r#type, want, "{decision:?}");
        assert_eq!(namespaces.lookups(), 1);
    }
}

/// A forbid that reads the namespace entity through an `if` is looked up as well: the Namespace has metadata, so the
/// forbid guarded by `has metadata` applies. Without the lookup the entity would have no attributes, `has` would be
/// false, and the broad permit would allow.
#[tokio::test]
async fn a_namespace_read_under_an_if_is_looked_up() {
    let authorizer = authorizer_on(
        include_str!("../../../../tests/testfiles/generated.cedarschema"),
        r#"permit (principal, action == k8s::Action::"create", resource is core::configmaps);
           forbid (principal, action == k8s::Action::"create", resource is core::configmaps)
           when { resource has request &&
                  (if resource.request.metadata.labels.hasTag("k") then resource.namespace else resource.namespace)
                      has metadata };"#,
    );
    let (attributes, admission) = write(
        "CREATE",
        "configmaps",
        Some(configmap(json!({}), json!({}))),
        None,
    );
    let map = map_of(&authorizer, attributes).await;
    let answers = [(locked as Answer, "NoOpinion")]
        .into_iter()
        .chain(FAILED.map(|f| (f, "NoOpinion")));
    for (answer, want) in answers {
        let namespaces = Fake::new(answer);
        let decision = authorizer
            .evaluate_conditions(
                &ConditionsAwareDecision::conditions_map(map.clone()),
                Some(&admission),
                &namespaces,
            )
            .await;
        assert_eq!(decision.r#type, want, "{decision:?}");
        assert_eq!(namespaces.lookups(), 1);
    }
}

/// A type that declares `namespaceMetadata` but has no namespace (a schema that gives it to a cluster-scoped type):
/// nothing to look up, the failure decision.
#[tokio::test]
async fn namespace_metadata_without_a_namespace_is_the_failure_decision() {
    let schema = include_str!("../../../../tests/testfiles/generated.cedarschema").replace(
        r#"  entity nodes = {
    "apiGroup": __cedar::String,
    "name": __cedar::String,
    "request"?: VersionedNode,"#,
        r#"  entity nodes = {
    "apiGroup": __cedar::String,
    "name": __cedar::String,
    "namespaceMetadata"?: meta::V1ObjectMeta,
    "request"?: VersionedNode,"#,
    );
    assert!(schema.contains(
        r#""namespaceMetadata"?: meta::V1ObjectMeta,
    "request"?: VersionedNode,"#
    ));
    let authorizer = authorizer_on(
        &schema,
        r#"permit (principal, action == k8s::Action::"create", resource is core::nodes)
           when { resource has namespaceMetadata.labels && resource.namespaceMetadata.labels.hasTag("x") };"#,
    );
    let (mut attributes, mut admission) = write(
        "CREATE",
        "nodes",
        Some(json!({"apiVersion": "v1", "kind": "Node", "metadata": {"name": "o-1"}})),
        None,
    );
    let RequestType::Resource(resource) = &mut attributes.request_type else {
        unreachable!()
    };
    resource.namespace = "".parse().unwrap();
    admission.namespace = String::new();
    let map = map_of(&authorizer, attributes).await;
    let namespaces = Fake::new(labelled);
    let decision = authorizer
        .evaluate_conditions(
            &ConditionsAwareDecision::conditions_map(map),
            Some(&admission),
            &namespaces,
        )
        .await;
    assert_eq!(decision.r#type, "NoOpinion", "{decision:?}");
    let error = decision.no_opinion.unwrap().evaluation_error.unwrap();
    assert!(error.contains("without a namespace"), "{error}");
    assert_eq!(namespaces.lookups(), 0);
}

/// A write whose policy reads an attribute or a tag of a fixed entity, other than the request's namespace, is
/// NoOpinion: by an attribute, by `has`, by a tag, and through an `if`. The request's own namespace literal is read by
/// its path, and the write is conditional.
#[tokio::test]
async fn a_write_that_reads_another_entity_is_no_opinion() {
    let decide = async |condition: &str| {
        let authorizer = authorizer_on(
            include_str!("../../../../tests/testfiles/generated.cedarschema"),
            &format!(
                r#"permit (principal, action == k8s::Action::"create", resource is core::configmaps)
                   when {{ resource has request && {condition} }};"#
            ),
        );
        let (attributes, _) = write("CREATE", "configmaps", None, None);
        authorizer.is_authorized(attributes).await.unwrap().decision
    };
    for condition in [
        r#"k8s::Namespace::"other".name == "other""#,
        r#"k8s::Namespace::"other" has metadata"#,
        r#"meta::StringToStringMap::"m".hasTag("x")"#,
        r#"(if resource.request.metadata.labels.hasTag("k") then k8s::Namespace::"a" else k8s::Namespace::"b").name == "a""#,
    ] {
        assert_eq!(decide(condition).await, Decision::NoOpinion, "{condition}");
    }
    let own = decide(r#"k8s::Namespace::"ns".name == "ns""#).await;
    assert!(matches!(own, Decision::Conditional(_)), "{own:?}");
}

/// The operation of the admission request is the verb the condition is evaluated for: CONNECT is `connect`.
#[tokio::test]
async fn the_operation_is_the_verb_of_the_condition() {
    let condition = |verb: &str| Condition {
        id: format!("kubernetes.cedarpolicy.com/{verb}"),
        condition: format!(r#"permit (principal, action == k8s::Action::"{verb}", resource);"#)
            .parse::<cedar_policy::Policy>()
            .unwrap()
            .to_json()
            .unwrap()
            .to_string(),
        r#type: cedar_adapter::CEDAR_CONDITION_TYPE.to_string(),
        description: None,
    };
    let (_, mut admission) = write("CREATE", "pods/exec", None, None);
    admission.resource.resource = "pods".to_string();
    admission.sub_resource = "exec".to_string();
    admission.operation = "CONNECT".to_string();
    for (verb, want) in [("connect", "Allow"), ("create", "NoOpinion")] {
        let map = ConditionsMap {
            allow_conditions: vec![condition(verb)],
            ..Default::default()
        };
        assert_eq!(evaluate(map, Some(&admission)).await.r#type, want, "{verb}");
    }
}

/// The ids of the child entities do not depend on the order of the keys of an object: two label maps of equal
/// content in another order are equal.
#[tokio::test]
async fn the_order_of_the_keys_does_not_matter() {
    let old = configmap(json!({"a": "1", "b": "2"}), json!({}));
    let new = configmap(json!({"b": "2", "a": "1"}), json!({}));
    assert_eq!(
        review("UPDATE", "configmaps", Some(new), Some(old)).await,
        "Allow"
    );
}

/// The child entities are kept in a set: an object with many of them is converted in time linear in their number.
#[tokio::test]
async fn many_child_entities_take_linear_time() {
    let authorizer = authorizer_on(
        include_str!("../../../../tests/testfiles/generated.cedarschema"),
        r#"permit (principal, action == k8s::Action::"create", resource is core::pods)
           when { resource has request.metadata.labels && resource.request.metadata.labels.hasTag("team") };"#,
    );
    let pod = |n: usize| {
        let containers: Vec<Value> = (0..n)
            .map(|i| {
                json!({"name": format!("c{i}"), "image": "busybox", "args": [format!("--n={i}")],
                       "env": [{"name": "N", "value": format!("{i}")}]})
            })
            .collect();
        json!({"apiVersion": "v1", "kind": "Pod", "metadata": {"name": "o-1", "labels": {"team": "a"}},
               "spec": {"containers": containers}})
    };
    let (attributes, _) = write("CREATE", "pods", None, None);
    let map = map_of(&authorizer, attributes).await;
    let time = async |n: usize| {
        let (_, admission) = write("CREATE", "pods", Some(pod(n)), None);
        let start = std::time::Instant::now();
        let decision = authorizer
            .evaluate_conditions(
                &ConditionsAwareDecision::conditions_map(map.clone()),
                Some(&admission),
                &NoNamespaceSource,
            )
            .await;
        assert_eq!(decision.r#type, "Allow", "{decision:?}");
        start.elapsed()
    };
    time(10).await;
    let (small, large) = (time(250).await, time(2000).await);
    // 8 times the children: about 8 times the time when linear, 64 times with a scan of the children per child.
    assert!(
        large < small * 24,
        "250 containers took {small:?}, 2,000 took {large:?}"
    );
}

/// A resource type that declares `namespaceMetadata` (every namespaced type of `demo/e2e.cedarschema`) is
/// evaluated without it, and without a lookup, when no condition reads it: an Opaque secret is allowed, a basic-auth
/// one is not.
#[tokio::test]
async fn a_type_with_namespace_metadata_is_evaluated_without_a_lookup_when_no_condition_reads_it() {
    let authorizer = authorizer_on(include_str!("../../../../demo/e2e.cedarschema"), POLICIES);
    for (secret_type, want) in [
        ("Opaque", "Allow"),
        ("kubernetes.io/basic-auth", "NoOpinion"),
    ] {
        let namespaces = Fake::new(unlabelled);
        let (attributes, admission) = write("CREATE", "secrets", Some(secret(secret_type)), None);
        let map = map_of(&authorizer, attributes).await;
        let decision = authorizer
            .evaluate_conditions(
                &ConditionsAwareDecision::conditions_map(map),
                Some(&admission),
                &namespaces,
            )
            .await;
        assert_eq!(decision.r#type, want, "{secret_type}: {decision:?}");
        assert_eq!(namespaces.lookups(), 0);
    }
}
