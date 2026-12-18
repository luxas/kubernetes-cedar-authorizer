//! Sends the same SubjectAccessReviews to two builds of the webhook and prints the answers that differ.
//!
//! `kca-parity <base binary> <head binary> [--all-types]`, run from the repository root (see `run.sh`).
//!
//! For every policy set of `tests/testfiles` it starts both binaries with the same schema and policies and
//! `AUTHORIZATION_RESPONSE_TYPE=cedar` (a build without CEL conditions refuses any other value at start; a base with
//! them answers `cedar` conditions to it), and sends each:
//! - the SubjectAccessReview of every case of the set;
//! - variants of those: the verb, the group, the resource and the version as `*`, and without a name, a
//!   namespace and selectors;
//! - a sweep: resource types of the schema (with `--all-types` every one, otherwise the subresources and
//!   their parents) with every verb, as the users of the set's cases and as a user no policy names;
//! - non-resource requests.
//!
//! Two answers are the same if the HTTP status is the same and the `status` of the review is the same JSON,
//! with generated ids replaced, and conditions and the policy ids of a reason sorted. Exit code 0: no answer differs. 1: some do.

use k8s_openapi::api::authorization::v1::{
    NonResourceAttributes, ResourceAttributes, SubjectAccessReviewSpec,
};
use kca_cases::case::{self, PolicySet};
use serde_json::Value;
use std::collections::BTreeSet;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const SCHEMA: &str = "localdev/mount/e2e.cedarschema";
const TESTFILES: &str = "tests/testfiles";
const VERBS: [&str; 9] = [
    "get",
    "list",
    "watch",
    "create",
    "update",
    "patch",
    "delete",
    "deletecollection",
    "*",
];

struct Server {
    child: Child,
    port: u16,
    client: reqwest::blocking::Client,
}

impl Server {
    fn start(
        binary: &Path,
        dir: &Path,
        schema: &Path,
        policies: &Path,
        response_type: &str,
        cvc5: Option<&str>,
    ) -> Server {
        std::fs::create_dir_all(dir).unwrap();
        let (cert, key) = (dir.join("server.crt"), dir.join("server.key"));
        let certified = rcgen::generate_simple_self_signed(vec![
            "localhost".to_string(),
            "127.0.0.1".to_string(),
        ])
        .unwrap();
        std::fs::write(&cert, certified.cert.pem()).unwrap();
        std::fs::write(&key, certified.key_pair.serialize_pem()).unwrap();
        let client = reqwest::blocking::Client::builder()
            .tls_built_in_root_certs(false)
            .add_root_certificate(
                reqwest::Certificate::from_pem(certified.cert.pem().as_bytes()).unwrap(),
            )
            .timeout(Duration::from_secs(120))
            .build()
            .unwrap();
        for _ in 0..5 {
            let port = TcpListener::bind("127.0.0.1:0")
                .unwrap()
                .local_addr()
                .unwrap()
                .port();
            let mut command = Command::new(binary);
            if let Some(cvc5) = cvc5 {
                command.env("CVC5", cvc5);
            }
            let child = command
                .env("PORT", port.to_string())
                .env("TLS_CERT_PATH", &cert)
                .env("TLS_KEY_PATH", &key)
                .env("CEDAR_SCHEMA_FILE", schema)
                .env("CEDAR_POLICY_FILE", policies)
                .env("AUTHORIZATION_RESPONSE_TYPE", response_type)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .unwrap_or_else(|e| panic!("{}: {e}", binary.display()));
            let mut server = Server {
                child,
                port,
                client: client.clone(),
            };
            let end = Instant::now() + Duration::from_secs(15);
            while Instant::now() < end && server.child.try_wait().unwrap().is_none() {
                let ready = server
                    .client
                    .get(format!("https://127.0.0.1:{port}/readyz"))
                    .send();
                if ready.is_ok_and(|r| r.status().as_u16() == 200) {
                    return server;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        }
        panic!("{} did not start", binary.display());
    }

    /// The HTTP status and the normalized `status` of the review (or the body, if it is no review).
    fn ask(&self, spec: &SubjectAccessReviewSpec) -> (u16, Value) {
        let body = kca_cases::sar::conditional_request(spec.clone()).to_string();
        let response = self
            .client
            .post(format!("https://127.0.0.1:{}/authorize", self.port))
            .header("content-type", "application/json")
            .body(body)
            .send()
            .unwrap_or_else(|e| panic!("no answer: {e}"));
        let code = response.status().as_u16();
        let text = response.text().unwrap_or_default();
        let answer = match serde_json::from_str::<Value>(&text) {
            Ok(mut review) => review
                .get_mut("status")
                .map(|status| with_one_shape_of_conditions(status.take()))
                .unwrap_or(review),
            Err(_) => Value::String(text),
        };
        (code, normalized(answer))
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The domain the condition ids have from Kubernetes v1.38.0-rc.0 on.
const CONDITION_ID_PREFIX: &str = "kubernetes.cedarpolicy.com/";
/// The type of a CEL condition: `conditional_authz_4`, and v1.38.0-rc.0.
const OLD_CEL_CONDITION_TYPE: &str = "k8s.io/authorization-cel";
const CEL_CONDITION_TYPE: &str = "authorizer.kubernetes.io/cel";

/// The conditions of a status as `conditions`: a list of `{id, effect, type, condition}`, from either shape. The
/// `conditionsChain` of the `conditional_authz_4` branch (one set with `id`, `effect`, `type`, `condition`) and the
/// `conditionalDecision` of v1.38.0-rc.0 (a `ConditionsMap`: the effect is the list, the id has a domain) say the same
/// conditions. A condition of the old shape is written as v1.38.0-rc.0 writes it: its id gets the domain, and the
/// CEL type its new name. A condition of the new shape is compared as it is, so a missing domain or an old type in
/// it is a difference.
fn with_one_shape_of_conditions(mut status: Value) -> Value {
    let Some(fields) = status.as_object_mut() else {
        return status;
    };
    let one = |c: &Value, effect: &str| {
        serde_json::json!({
            "id": c["id"],
            "effect": effect,
            "type": c["type"],
            "condition": c["condition"],
        })
    };
    let mut conditions = vec![];
    if let Some(chain) = fields.remove("conditionsChain") {
        for set in chain.as_array().into_iter().flatten() {
            for c in set["conditions"].as_array().into_iter().flatten() {
                let mut c = c.clone();
                c["id"] = format!(
                    "{CONDITION_ID_PREFIX}{}",
                    c["id"].as_str().unwrap_or_default()
                )
                .into();
                if c["type"] == OLD_CEL_CONDITION_TYPE {
                    c["type"] = CEL_CONDITION_TYPE.into();
                }
                conditions.push(one(&c, c["effect"].as_str().unwrap_or_default()));
            }
        }
    }
    if let Some(decision) = fields.remove("conditionalDecision") {
        for (list, effect) in [
            ("denyConditions", "DenyRequest"),
            ("noOpinionConditions", "DenyNoOpinion"),
            ("allowConditions", "Allow"),
        ] {
            for c in decision["conditionsMap"][list]
                .as_array()
                .into_iter()
                .flatten()
            {
                conditions.push(one(c, effect));
            }
        }
        if decision["type"] != "ConditionsMap" {
            fields.insert(
                "conditionalDecisionType".to_string(),
                decision["type"].clone(),
            );
        }
    }
    if !conditions.is_empty() {
        fields.insert("conditions".to_string(), Value::Array(conditions));
    }
    status
}

fn is_uuid(text: &[u8]) -> bool {
    text.len() == 36
        && text.iter().enumerate().all(|(i, c)| match i {
            8 | 13 | 18 | 23 => *c == b'-',
            _ => c.is_ascii_hexdigit(),
        })
}

/// Replaces every uuid by `<uuid>`: the ids of unknown entities are generated per request.
fn without_uuids(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = String::new();
    let mut i = 0;
    while i < bytes.len() {
        if i + 36 <= bytes.len() && is_uuid(&bytes[i..i + 36]) {
            out.push_str("<uuid>");
            i += 36;
        } else {
            let end = (i + 1..=bytes.len())
                .find(|&e| text.is_char_boundary(e))
                .unwrap();
            out.push_str(&text[i..end]);
            i = end;
        }
    }
    out
}

/// Sorts the policy ids a reason lists (`PolicyID("policy2"), PolicyID("policy0")`): the server lists them in no
/// fixed order.
fn with_sorted_policy_ids(text: &str) -> String {
    const OPEN: &str = "PolicyID(\"";
    let parts: Vec<&str> = text.split(OPEN).collect();
    let mut ids: Vec<&str> = parts[1..]
        .iter()
        .map(|part| part.split('"').next().unwrap_or_default())
        .collect();
    ids.sort();
    let mut out = parts[0].to_string();
    for (part, id) in parts[1..].iter().zip(ids) {
        out.push_str(OPEN);
        out.push_str(id);
        out.push_str(part.find('"').map_or("", |end| &part[end..]));
    }
    out
}

/// The error of an entity that has an attribute its type does not declare names one of those attributes, and which
/// one is not fixed from run to run (two runs of the same build differ): the name is replaced by `<attribute>`.
fn without_the_unordered_attribute(text: &str) -> String {
    const OPEN: &str = "attribute `";
    if !text.contains("` should not exist") {
        return text.to_string();
    }
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find(OPEN) {
        let after = &rest[start + OPEN.len()..];
        match after.find("` on `") {
            Some(end) => {
                out.push_str(&rest[..start + OPEN.len()]);
                out.push_str("<attribute>");
                rest = &after[end..];
            }
            None => break,
        }
    }
    out.push_str(rest);
    out
}

/// Uuids replaced, the policy ids of a reason sorted, the attribute an error names at random replaced, and every
/// list of objects that have an `id` sorted by it (the server fixes no order).
fn normalized(value: Value) -> Value {
    match value {
        Value::String(text) => Value::String(with_sorted_policy_ids(&without_uuids(
            &without_the_unordered_attribute(&text),
        ))),
        Value::Array(items) => {
            let mut items: Vec<Value> = items.into_iter().map(normalized).collect();
            if items.iter().all(|item| item.get("id").is_some()) {
                items.sort_by_key(|item| item["id"].to_string());
            }
            Value::Array(items)
        }
        Value::Object(map) => {
            Value::Object(map.into_iter().map(|(k, v)| (k, normalized(v))).collect())
        }
        other => other,
    }
}

/// `(group, resource, subresource)` of every resource entity type of a generated schema: the lower-case entity
/// types of the namespaces that carry `@apiGroup`.
fn resource_types(schema: &str) -> Vec<(String, String, String)> {
    let mut types = vec![];
    let mut annotated: Option<String> = None;
    let mut group: Option<String> = None;
    for line in schema.lines() {
        let line = line.trim_end();
        if let Some(rest) = line.strip_prefix("@apiGroup(\"") {
            annotated = rest.strip_suffix("\")").map(str::to_string);
        } else if line.starts_with("namespace ") {
            group = annotated.take();
        } else if let (Some(group), Some(rest)) = (&group, line.strip_prefix("  entity ")) {
            let name = rest.split([' ', ';']).next().unwrap_or_default();
            if name.starts_with(|c: char| c.is_ascii_lowercase()) {
                let (resource, subresource) = name.split_once('_').unwrap_or((name, ""));
                types.push((group.clone(), resource.to_string(), subresource.to_string()));
            }
        }
    }
    types
}

fn resource_request(
    user: &str,
    verb: &str,
    (group, resource, subresource): &(String, String, String),
) -> SubjectAccessReviewSpec {
    SubjectAccessReviewSpec {
        user: Some(user.to_string()),
        resource_attributes: Some(ResourceAttributes {
            verb: Some(verb.to_string()),
            group: Some(group.clone()),
            version: Some("v1".to_string()),
            resource: Some(resource.clone()),
            subresource: Some(subresource.clone()).filter(|s| !s.is_empty()),
            namespace: Some(case::NAMESPACE.to_string()),
            name: Some("parity-1".to_string()),
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// The variants of the request of a case that the old code treats in a way of its own.
fn variants(spec: &SubjectAccessReviewSpec) -> Vec<SubjectAccessReviewSpec> {
    let Some(attributes) = &spec.resource_attributes else {
        return vec![];
    };
    let with = |change: &dyn Fn(&mut ResourceAttributes)| {
        let mut attributes = attributes.clone();
        change(&mut attributes);
        SubjectAccessReviewSpec {
            resource_attributes: Some(attributes),
            ..spec.clone()
        }
    };
    vec![
        with(&|a| a.verb = Some("*".into())),
        with(&|a| a.group = Some("*".into())),
        with(&|a| a.resource = Some("*".into())),
        with(&|a| a.version = Some("*".into())),
        with(&|a| a.version = Some("v1".into())),
        with(&|a| a.name = None),
        with(&|a| a.namespace = None),
        with(&|a| (a.field_selector, a.label_selector) = (None, None)),
    ]
}

fn requests(set: &PolicySet, schema: &str, all_types: bool) -> Vec<SubjectAccessReviewSpec> {
    let mut requests: Vec<SubjectAccessReviewSpec> = vec![];
    let mut users: BTreeSet<String> = BTreeSet::new();
    for case in set.runnable() {
        let spec = case.spec();
        users.extend(spec.user.clone());
        requests.extend(variants(&spec));
        requests.push(spec);
    }
    let mut users: Vec<String> = users.into_iter().take(5).collect();
    users.push("parity-nobody".to_string());

    let types = resource_types(schema);
    let parents: BTreeSet<(&String, &String)> = types
        .iter()
        .filter(|(_, _, subresource)| !subresource.is_empty())
        .map(|(group, resource, _)| (group, resource))
        .collect();
    for resource_type in &types {
        if all_types || parents.contains(&(&resource_type.0, &resource_type.1)) {
            for user in &users {
                for verb in VERBS {
                    requests.push(resource_request(user, verb, resource_type));
                }
            }
        }
    }
    // a resource the schema does not know, and the non-resource requests
    let unknown = (
        "parity.example".to_string(),
        "widgets".to_string(),
        String::new(),
    );
    for user in &users {
        for verb in VERBS {
            requests.push(resource_request(user, verb, &unknown));
        }
        for path in ["/healthz", "/openapi/v2", "/metrics", "*"] {
            for verb in ["get", "post", "*"] {
                requests.push(SubjectAccessReviewSpec {
                    user: Some(user.clone()),
                    non_resource_attributes: Some(NonResourceAttributes {
                        path: Some(path.to_string()),
                        verb: Some(verb.to_string()),
                    }),
                    ..Default::default()
                });
            }
        }
    }
    requests
}

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let all_types = arguments.iter().any(|a| a == "--all-types");
    let binaries: Vec<PathBuf> = arguments
        .iter()
        .filter(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .collect();
    let [base, head] = binaries.as_slice() else {
        eprintln!("usage: kca-parity <base binary> <head binary> [--all-types]");
        std::process::exit(2);
    };
    let sets = case::load_files(&case::case_files(Path::new(TESTFILES)).expect(TESTFILES))
        .unwrap_or_else(|e| panic!("{e}"));
    let work = std::env::temp_dir().join(format!("kca-parity-{}", std::process::id()));
    let (mut sent, mut different) = (0usize, 0usize);
    for set in &sets {
        let schema_file = set.schema_file.clone().unwrap_or(PathBuf::from(SCHEMA));
        let schema = std::fs::read_to_string(&schema_file).expect("the schema");
        let requests = requests(set, &schema, all_types);
        {
            let response_type = "cedar";
            let start = |binary: &Path, name: &str, cvc5: Option<&str>| {
                Server::start(
                    binary,
                    &work.join(name),
                    &schema_file,
                    &set.policy_file,
                    response_type,
                    cvc5,
                )
            };
            // `BASE_CVC5`: the cvc5 of the base build, when it needs another version than this tree (`CVC5`).
            let base_cvc5 = std::env::var("BASE_CVC5").ok();
            let (base_server, head_server) = (
                start(base, "base", base_cvc5.as_deref()),
                start(head, "head", None),
            );
            let (base_answers, head_answers) = std::thread::scope(|scope| {
                let base_thread = scope.spawn(|| {
                    requests
                        .iter()
                        .map(|r| base_server.ask(r))
                        .collect::<Vec<_>>()
                });
                let head_answers: Vec<_> = requests.iter().map(|r| head_server.ask(r)).collect();
                (base_thread.join().unwrap(), head_answers)
            });
            let mut different_here = 0;
            for ((request, base_answer), head_answer) in
                requests.iter().zip(&base_answers).zip(&head_answers)
            {
                if base_answer != head_answer {
                    different_here += 1;
                    println!(
                        "DIFFERENT {}/{response_type}\n  request: {}\n  base: {} {}\n  head: {} {}",
                        set.name,
                        serde_json::to_string(request).unwrap(),
                        base_answer.0,
                        base_answer.1,
                        head_answer.0,
                        head_answer.1
                    );
                }
            }
            println!(
                "{}/{response_type}: {} requests, {different_here} different",
                set.name,
                requests.len()
            );
            sent += requests.len();
            different += different_here;
        }
    }
    let _ = std::fs::remove_dir_all(&work);
    println!("total: {sent} requests to each build, {different} different");
    std::process::exit(if different == 0 { 0 } else { 1 });
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn generated_ids_and_the_order_of_conditions_do_not_count() {
        let a = json!({"conditions": [
            {"id": "policy1", "condition": "core::V1Secret::\"0b7f7f0e-3c5e-4f58-9d0a-2f6a0c0d1e2f\" has type"},
            {"id": "policy0", "condition": "true"}]});
        let b = json!({"conditions": [
            {"id": "policy0", "condition": "true"},
            {"id": "policy1", "condition": "core::V1Secret::\"11111111-2222-3333-4444-555555555555\" has type"}]});
        assert_eq!(normalized(a.clone()), normalized(b));
        let other = json!({"conditions": [{"id": "policy0", "condition": "false"}]});
        assert_ne!(normalized(a), normalized(other));

        let reason =
            |ids: &str| json!({"reason": format!("action get allowed by policies [{ids}]")});
        assert_eq!(
            normalized(reason(r#"PolicyID("policy2"), PolicyID("policy0")"#)),
            normalized(reason(r#"PolicyID("policy0"), PolicyID("policy2")"#))
        );
        assert_ne!(
            normalized(reason(r#"PolicyID("policy2"), PolicyID("policy0")"#)),
            normalized(reason(r#"PolicyID("policy0"), PolicyID("policy3")"#))
        );
    }

    #[test]
    fn the_resource_types_are_the_lower_case_entities_of_the_api_groups() {
        let schema = "namespace k8s {\n  entity User;\n}\n@apiGroup(\"\")\nnamespace core {\n  entity V1Pod;\n  entity pods = {\n  };\n  entity pods_status = {\n  };\n}\n@apiGroup(\"apps\")\nnamespace apps {\n  entity deployments;\n}\n";
        let named = |g: &str, r: &str, s: &str| (g.to_string(), r.to_string(), s.to_string());
        assert_eq!(
            resource_types(schema),
            vec![
                named("", "pods", ""),
                named("", "pods", "status"),
                named("apps", "deployments", "")
            ]
        );
    }

    #[test]
    fn a_conditions_chain_and_a_conditions_map_with_the_same_conditions_compare_equal() {
        let chain = serde_json::json!({
            "allowed": false,
            "reason": "",
            "conditionsChain": [{"allowed": false, "denied": false, "conditions": [
                {"id": "policy1", "effect": "DenyNoOpinion", "type": "k8s.io/authorization-cel", "condition": "a"},
                {"id": "policy0", "effect": "Allow", "type": "k8s.io/authorization-cel", "condition": "b"}
            ]}]
        });
        let map = serde_json::json!({
            "allowed": false,
            "reason": "",
            "conditionalDecision": {"type": "ConditionsMap", "conditionsMap": {
                "allowConditions": [
                    {"id": "kubernetes.cedarpolicy.com/policy0", "type": "authorizer.kubernetes.io/cel", "condition": "b"}
                ],
                "noOpinionConditions": [
                    {"id": "kubernetes.cedarpolicy.com/policy1", "type": "authorizer.kubernetes.io/cel", "condition": "a"}
                ]
            }}
        });
        let one = |status| normalized(with_one_shape_of_conditions(status));
        assert_eq!(one(chain.clone()), one(map.clone()));
        // Another effect is another answer.
        let mut other = map.clone();
        other["conditionalDecision"]["conditionsMap"]["denyConditions"] =
            other["conditionalDecision"]["conditionsMap"]["noOpinionConditions"].take();
        assert_ne!(one(chain.clone()), one(other));
        // So is an id without the domain, and the old type, in the new shape.
        let mut bare = map.clone();
        bare["conditionalDecision"]["conditionsMap"]["allowConditions"][0]["id"] = "policy0".into();
        assert_ne!(one(chain.clone()), one(bare));
        let mut old_type = map;
        old_type["conditionalDecision"]["conditionsMap"]["allowConditions"][0]["type"] =
            OLD_CEL_CONDITION_TYPE.into();
        assert_ne!(one(chain), one(old_type));
    }

    #[test]
    fn the_attribute_an_error_names_at_random_does_not_count() {
        let error = |attribute: &str| {
            Value::String(format!(
                "attribute `{attribute}` on `io::k8s::authentication::groups::\"0b7f7f0e-3c5e-4f58-9d0a-2f6a0c0d1e2f\"` should not exist"
            ))
        };
        assert_eq!(
            normalized(error("resourceCombined")),
            normalized(error("apiGroup"))
        );
        // Other errors keep their text.
        assert_ne!(
            normalized(Value::String("attribute `a` on `b` is missing".into())),
            normalized(Value::String("attribute `c` on `b` is missing".into()))
        );
    }
}
