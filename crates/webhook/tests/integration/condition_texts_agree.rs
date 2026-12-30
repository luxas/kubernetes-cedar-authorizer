//! The proof for a re-recorded condition text: where the recorded Cedar text of a condition was re-recorded, the old
//! and the new text are the same policy.
//!
//! The move to cedar-policy/cedar@4c2733f (Cedar 4.16) changed how the same policy is printed (`x has type` for
//! `x has "type"`, `x.type` for `x["type"]`). `tests/testfiles/rerecorded/before-cedar-4.16.yaml` keeps the texts as
//! they were. Each old text and the text its case records now are parsed with the pinned Cedar, without product code, and
//! must be equal in Cedar's JSON form of a policy: the same policy, so the same result on every object.

use std::path::Path;

use serde::Deserialize;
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

fn policy_json(text: &str) -> serde_json::Value {
    text.parse::<cedar_policy::Policy>()
        .unwrap_or_else(|e| panic!("{e}: {text}"))
        .to_json()
        .unwrap()
}

#[test]
fn the_cedar_texts_rerecorded_for_cedar_4_16_are_the_same_policies() {
    let before: Vec<Before> = serde_saphyr::from_str(
        &std::fs::read_to_string(Path::new(TESTFILES).join("rerecorded/before-cedar-4.16.yaml"))
            .unwrap(),
    )
    .unwrap();
    let sets = load_files(&case_files(Path::new(TESTFILES)).unwrap()).unwrap();

    // Every Cedar condition recorded now has its text of before, and the other way round, in the cases that run and
    // in the pending ones.
    let mut now = vec![];
    for set in &sets {
        let pending = set.pending().map(|(case, pending)| (case, &pending.run));
        for (case, run) in set.runnable().chain(pending) {
            let Decision::Conditional(map) = &run.cedar else {
                continue;
            };
            for c in map.deny.iter().chain(&map.no_opinion).chain(&map.allow) {
                now.push((
                    set.name.clone(),
                    case.id.clone(),
                    c.id.clone(),
                    c.condition.clone(),
                ));
            }
        }
    }
    let mut keys_now: Vec<_> = now.iter().map(|(f, c, i, _)| (f, c, i)).collect();
    let mut keys_before: Vec<_> = before.iter().map(|b| (&b.file, &b.case, &b.id)).collect();
    keys_now.sort();
    keys_before.sort();
    assert_eq!(keys_now, keys_before);
    assert_eq!(
        now.len(),
        16,
        "the Cedar conditions of the 11 conditional cases, one of them pending"
    );

    let mut changed = 0;
    for b in &before {
        let (_, _, _, text) = now
            .iter()
            .find(|(f, c, i, _)| (f, c, i) == (&b.file, &b.case, &b.id))
            .unwrap();
        assert_eq!(
            policy_json(&b.condition),
            policy_json(text),
            "{}/{} {}: the old and the new text are not the same policy",
            b.file,
            b.case,
            b.id
        );
        if &b.condition != text {
            changed += 1;
        }
    }
    // Not vacuous: the texts did change, all but `permit(..) when { true };`, which both print the same.
    assert_eq!(changed, 15);
}
