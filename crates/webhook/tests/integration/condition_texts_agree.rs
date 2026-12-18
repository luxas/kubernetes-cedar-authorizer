//! The proof for a re-recorded condition text: where the recorded Cedar text of a condition was re-recorded, the old
//! and the new text give the same result. Each text is read with the pinned Cedar, without product code.
//!
//! - The move to cedar-policy/cedar@4c2733f (Cedar 4.16) changed only how the same policy is printed (`x has type`
//!   for `x has "type"`, `x.type` for `x["type"]`). `rerecorded/before-cedar-4.16.yaml` keeps the texts the fork
//!   printed; each must be equal, in Cedar's JSON form of a policy, to its text in `rerecorded/before-request-paths.yaml`:
//!   the same policy, so the same result on every object.
//! - The conditions then changed how they name the unknown object: by the request's path (`resource.request.v1`)
//!   in Cedar's JSON policy format, where they named a generated entity id (`core::V1Secret::"<uuid1>"`) in Cedar
//!   text. `rerecorded/before-request-paths.yaml` keeps the texts before; each is evaluated with the text its case
//!   records now on the objects of the case (`rerecorded/objects.yaml`), and the results (true, false or an error)
//!   must be the same.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::Deserialize;
use serde_json::{json, Value};
use testcases::case::{case_files, load_files};
use testcases::sar::Decision;

const TESTFILES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/testfiles");

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Before {
    file: String,
    case: String,
    id: String,
    condition: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Objects {
    file: String,
    case: String,
    /// The path below `resource` of the object the condition reads (`request.v1`); the old text names it `<uuid1>`.
    path: String,
    objects: Vec<serde_json::Map<String, Value>>,
}

fn before(file: &str) -> Vec<Before> {
    serde_saphyr::from_str(
        &std::fs::read_to_string(Path::new(TESTFILES).join("rerecorded").join(file)).unwrap(),
    )
    .unwrap()
}

fn policy_json(text: &str) -> Value {
    text.parse::<cedar_policy::Policy>()
        .unwrap_or_else(|e| panic!("{e}: {text}"))
        .to_json()
        .unwrap()
}

/// The `cedar` conditions the case files record now, by `(file, case, id)`, in the cases that run and in the pending
/// ones.
fn recorded_now() -> BTreeMap<(String, String, String), String> {
    let sets = load_files(&case_files(Path::new(TESTFILES)).unwrap()).unwrap();
    let mut now = BTreeMap::new();
    for set in &sets {
        let pending = set.pending().map(|(case, pending)| (case, &pending.run));
        for (case, run) in set.runnable().chain(pending) {
            let Decision::Conditional(map) = &run.cedar else {
                continue;
            };
            for c in map.deny.iter().chain(&map.no_opinion).chain(&map.allow) {
                now.insert(
                    (set.name.clone(), case.id.clone(), c.id.clone()),
                    c.condition.clone(),
                );
            }
        }
    }
    now
}

fn keys(texts: &[Before]) -> BTreeSet<(String, String, String)> {
    texts
        .iter()
        .map(|b| (b.file.clone(), b.case.clone(), b.id.clone()))
        .collect()
}

#[test]
fn the_cedar_texts_rerecorded_for_cedar_4_16_are_the_same_policies() {
    let fork = before("before-cedar-4.16.yaml");
    let pinned = before("before-request-paths.yaml");
    assert_eq!(keys(&fork), keys(&pinned));
    assert_eq!(
        fork.len(),
        16,
        "the Cedar conditions of the 11 conditional cases, one of them pending"
    );

    let mut changed = 0;
    for b in &fork {
        let p = pinned
            .iter()
            .find(|p| (&p.file, &p.case, &p.id) == (&b.file, &b.case, &b.id))
            .unwrap();
        assert_eq!(
            policy_json(&b.condition),
            policy_json(&p.condition),
            "{}/{} {}: the old and the new text are not the same policy",
            b.file,
            b.case,
            b.id
        );
        if b.condition != p.condition {
            changed += 1;
        }
    }
    // Not vacuous: the texts did change, all but `permit(..) when { true };`, which both print the same.
    assert_eq!(changed, 15);
}

/// A YAML value of an object as Cedar entity JSON: a map of strings (`data`, `labels`, `stringData`) is an entity
/// whose tags are its entries, as the schema declares such maps.
fn attribute(value: &Value, id: &str, entities: &mut Vec<Value>) -> Value {
    match value {
        Value::Object(map) => {
            let tags: serde_json::Map<String, Value> = map
                .iter()
                .map(|(k, v)| (k.clone(), json!(v.as_str().unwrap())))
                .collect();
            let uid = json!({"type": "Map", "id": id});
            entities.push(json!({"uid": uid, "attrs": {}, "parents": [], "tags": tags}));
            json!({ "__entity": uid })
        }
        Value::String(s) => json!(s),
        other => panic!("an object field that is not a string or a map: {other:?}"),
    }
}

/// The entities of one object: the old text's entity `<uuid1>` with the object's fields, and the resource, whose
/// attribute at `path` is that entity.
fn entities(path: &str, object: &serde_json::Map<String, Value>) -> Value {
    let mut entities = vec![];
    let attrs: serde_json::Map<String, Value> = object
        .iter()
        .map(|(k, v)| {
            let k = k.as_str();
            (
                k.to_string(),
                attribute(v, &format!("<uuid1>/{k}"), &mut entities),
            )
        })
        .collect();
    // The entity type is the one of the old text; Cedar evaluates without a schema here, so one name serves.
    let object_uid = |entity_type: &str| json!({"type": entity_type, "id": "<uuid1>"});
    for entity_type in ["core::V1Secret", "core::V1ConfigMap", "meta::V1ObjectMeta"] {
        entities.push(json!({"uid": object_uid(entity_type), "attrs": attrs, "parents": []}));
    }
    let object_type = match path {
        "request.metadata" | "stored.metadata" | "namespaceMetadata" => "meta::V1ObjectMeta",
        _ => match object.contains_key("data") {
            true => "core::V1ConfigMap",
            false => "core::V1Secret",
        },
    };
    let mut value = json!({ "__entity": object_uid(object_type) });
    for part in path.split('.').rev() {
        value = json!({ part: value });
    }
    entities.push(json!({"uid": {"type": "Resource", "id": "r"}, "attrs": value, "parents": []}));
    Value::Array(entities)
}

/// The result of one policy on the entities: true, false or an error.
fn evaluate(policy: cedar_policy::Policy, entities: &cedar_policy::Entities) -> &'static str {
    let request = cedar_policy::Request::new(
        r#"User::"u""#.parse().unwrap(),
        r#"Action::"a""#.parse().unwrap(),
        r#"Resource::"r""#.parse().unwrap(),
        cedar_policy::Context::empty(),
        None,
    )
    .unwrap();
    let policies = cedar_policy::PolicySet::from_policies([policy]).unwrap();
    let response = cedar_policy::Authorizer::new().is_authorized(&request, &policies, entities);
    if response.diagnostics().errors().next().is_some() {
        "error"
    } else if response.diagnostics().reason().next().is_some() {
        "true"
    } else {
        "false"
    }
}

#[test]
fn the_cedar_texts_rerecorded_for_request_paths_evaluate_alike_on_the_objects() {
    let old = before("before-request-paths.yaml");
    // The cases of the re-record; a case added after it (the file `versions`, a service in `conditional`) was
    // recorded with paths from the start.
    let cases: BTreeSet<(&String, &String)> = old.iter().map(|b| (&b.file, &b.case)).collect();
    let now: BTreeMap<_, _> = recorded_now()
        .into_iter()
        .filter(|((file, case, _), _)| cases.contains(&(file, case)))
        .collect();
    // Every Cedar condition recorded now in those cases has its text of before, and the other way round.
    assert_eq!(keys(&old), now.keys().cloned().collect());
    let objects: Vec<Objects> = serde_saphyr::from_str(
        &std::fs::read_to_string(Path::new(TESTFILES).join("rerecorded/objects.yaml")).unwrap(),
    )
    .unwrap();

    let mut results = BTreeMap::new();
    for b in &old {
        let new_text = &now[&(b.file.clone(), b.case.clone(), b.id.clone())];
        assert_ne!(
            &b.condition, new_text,
            "{}/{} {}: not re-recorded",
            b.file, b.case, b.id
        );
        let case = objects
            .iter()
            .find(|o| (&o.file, &o.case) == (&b.file, &b.case))
            .unwrap_or_else(|| panic!("{}/{}: no objects", b.file, b.case));
        // Each condition must hold on some object and not on another, so that a changed constant or path shows.
        // The one exception is a condition that is `true` whatever the object.
        let mut seen = BTreeSet::new();
        for object in &case.objects {
            let entities =
                cedar_policy::Entities::from_json_value(entities(&case.path, object), None)
                    .unwrap();
            let old_policy: cedar_policy::Policy = b.condition.parse().unwrap();
            let new_policy =
                cedar_policy::Policy::from_json(None, serde_json::from_str(new_text).unwrap())
                    .unwrap();
            let (old_result, new_result) = (
                evaluate(old_policy, &entities),
                evaluate(new_policy, &entities),
            );
            assert_eq!(
                old_result, new_result,
                "{}/{} {} on {object:?}: the old and the new text evaluate differently",
                b.file, b.case, b.id
            );
            *results.entry(new_result).or_insert(0) += 1;
            seen.insert(new_result);
        }
        let always_true =
            policy_json(&b.condition)["conditions"][0]["body"] == json!({"Value": true});
        if !always_true {
            assert!(
                seen.contains("true") && seen.contains("false"),
                "{}/{} {}: the objects do not make it both true and false: {seen:?}",
                b.file,
                b.case,
                b.id
            );
        }
    }
    // Not vacuous: the objects make conditions both true and false.
    assert!(results.get("true").is_some_and(|n| *n > 0), "{results:?}");
    assert!(results.get("false").is_some_and(|n| *n > 0), "{results:?}");
    println!("results on the objects: {results:?}");
}
