//! How a case of `tests/testfiles` runs on kind (the format is in `tests/testfiles/README.md`).
//!
//! A case runs once with each of its bodies, the `allowed` ones and then the `denied` ones, or once when it has
//! none. Each run:
//! 1. The admin runs the `setup` steps of the body.
//! 2. The SubjectAccessReview of the request goes to the API server (create `subjectaccessreviews` as the admin).
//!    Its decision must be the case's decision for the response type of the webhook, or `on_kind`, where an
//!    authorizer behind the webhook (RBAC) decides. That review does not say it handles conditional decisions, so a
//!    conditional decision shows as no opinion (the decision the conditions fail closed to). A conditional case also
//!    sends the review as a client that handles them (`spec.authorizationOptions`): the `ConditionsMap` of the
//!    webhook (authorizer `cedar`) in its `status.conditionalDecision` must be the case's. Where RBAC allows after
//!    the webhook (`on_kind` allow), every outcome is Allow, and so is the answer.
//! 3. With a body, the request goes to the API server as the user with the body, and the real outcome (2xx for
//!    `allowed`, 403 for `denied`, and the message and items where stated) must be the body's, which shows that the
//!    SubjectAccessReview agrees with the request.
//! 4. The admin deletes the objects that the setup steps and the request created, newest first (`deletions`),
//!    also when the case failed or a step could not be sent.
//!
//! A problem is reported with its body, `<case-id> allowed[i]` or `<case-id> denied[i]` (and its `name`, if any),
//! and so is an error.
//!
//! A case that expects `http_error` (the webhook answers HTTP 500) expects the API server to deny the
//! SubjectAccessReview (the webhook has `failurePolicy: Deny`) with the body of the webhook's answer in the
//! evaluation error.

use std::future::Future;

use anyhow::{bail, Context, Result};
use testcases::case::{Outcome, Perform, Run, Step, Verb};
use testcases::sar::Decision;

use crate::api::{send, Api, Reply};

async fn admin_step(a: &Api, step: &Step) -> Result<()> {
    let r = send(a.admin(), step).await?;
    if r.status >= 300 && r.status != 409 && !(step.verb == Verb::Delete && r.status == 404) {
        bail!(
            "admin step failed ({}): {step:?} -> {}",
            r.status,
            r.message
        );
    }
    Ok(())
}

fn head(s: &str) -> String {
    s.chars().take(300).collect()
}

/// A body of a case and what it must get.
type Body<'r> = (Outcome, &'r Perform);

/// Runs the case `id`. `want` is its decision for the response type of the webhook. Returns None when it passed,
/// else the problems. An error means the setup, the SubjectAccessReview or the request could not be sent at all.
pub async fn run_case(a: &Api, id: &str, run: &Run, want: &Decision) -> Result<Option<String>> {
    each_body(id, run, |body| with_body(a, run, body, want)).await
}

/// Runs `one` with each body in order, or once with None when the case has none, and joins the problems, each
/// with its body.
async fn each_body<'r, F, Fut>(id: &str, run: &'r Run, mut one: F) -> Result<Option<String>>
where
    F: FnMut(Option<Body<'r>>) -> Fut,
    Fut: Future<Output = Result<Vec<String>>>,
{
    let mut problems = vec![];
    if run.performs().next().is_none() {
        problems = one(None).await.with_context(|| id.to_string())?;
    }
    let mut seen = [0, 0];
    for (outcome, p) in run.performs() {
        let (list, i) = match outcome {
            Outcome::Allowed => ("allowed", &mut seen[0]),
            Outcome::Denied => ("denied", &mut seen[1]),
        };
        let name = p
            .name
            .as_ref()
            .map(|n| format!(" ({n})"))
            .unwrap_or_default();
        let label = format!("{id} {list}[{i}]{name}");
        *i += 1;
        for m in one(Some((outcome, p)))
            .await
            .with_context(|| label.clone())?
        {
            problems.push(format!("{label}: {m}"));
        }
    }
    Ok(if problems.is_empty() {
        None
    } else {
        Some(problems.join("; "))
    })
}

/// One run of the case, with the body if any: its problems. The objects that it created are deleted after it,
/// whatever happened.
async fn with_body(
    a: &Api,
    run: &Run,
    body: Option<Body<'_>>,
    want: &Decision,
) -> Result<Vec<String>> {
    let mut problems = vec![];
    let mut sent = vec![];
    let result = steps(a, run, body, want, &mut problems, &mut sent).await;
    for s in deletions(&sent) {
        if let Err(e) = admin_step(a, &s).await {
            // a failed cleanup must not hide the result
            problems.push(format!("cleanup failed: {e}"));
        }
    }
    result?;
    Ok(problems)
}

/// The deletes that undo the creates among the steps sent, newest first: an object that a create of the admin or
/// of the user made, by the name in its body. A create of a subresource makes no object.
fn deletions(sent: &[Step]) -> Vec<Step> {
    sent.iter()
        .rev()
        .filter(|s| s.verb == Verb::Create && s.subresource.is_none())
        .filter_map(|s| {
            let name = s.body.as_ref()?["metadata"]["name"].as_str()?;
            Some(Step {
                verb: Verb::Delete,
                name: Some(name.to_string()),
                body: None,
                label_selector: None,
                field_selector: None,
                ..s.clone()
            })
        })
        .collect()
}

/// Runs the case with the body, and records in `sent` the steps of the admin that it ran and the request if it
/// got 2xx: what may have created an object.
async fn steps(
    a: &Api,
    run: &Run,
    body: Option<Body<'_>>,
    want: &Decision,
    problems: &mut Vec<String>,
    sent: &mut Vec<Step>,
) -> Result<()> {
    for s in body.iter().flat_map(|(_, p)| &p.setup) {
        admin_step(a, s).await?;
        sent.push(s.clone());
    }
    let spec = run.request.spec();

    let got = a.review(&spec).await?;
    let want_review = run.on_kind.as_ref().unwrap_or(want);
    if let Some(p) = review_problem(want_review, &got) {
        problems.push(p);
    }
    if let Decision::Conditional(want_map) = want {
        let own = a.conditional_review(&spec).await?;
        if matches!(run.on_kind, Some(Decision::Allow(_))) {
            // observed on v1.38.0: when RBAC allows after the webhook, every outcome of the union is Allow (the
            // conditions of the webhook can only allow or have no opinion), and the API server answers Allow.
            if !matches!(own.decision, Decision::Allow(_)) {
                problems.push(format!(
                    "SubjectAccessReview with authorizationOptions: expected allow (RBAC allows after the conditions), got {:?}: {:?}",
                    own.decision, own.conditional_decision
                ));
            }
        } else {
            let leaves = own
                .conditional_decision
                .as_ref()
                .map(|decision| decision.leaves())
                .unwrap_or_default();
            let got_map = leaves
                .iter()
                .find(|(name, leaf)| {
                    name == "cedar" || (name.is_empty() && leaf.r#type == "ConditionsMap")
                })
                .map(|(_, leaf)| leaf.conditions_map());
            if !matches!(&got_map, Some(Ok(Some(m))) if m == want_map) {
                problems.push(format!(
                    "SubjectAccessReview with authorizationOptions: expected the conditions {want_map:?}, got {:?}",
                    own.conditional_decision
                ));
            }
        }
    }

    let Some((outcome, perform)) = body else {
        return Ok(());
    };
    let step = run.request.step(perform).map_err(anyhow::Error::msg)?;
    let req = &run.request;
    let client = a.impersonating(&req.user, &req.groups, req.uid.as_deref(), &req.extra)?;
    let r = send(&client, &step).await?;
    if (200..300).contains(&r.status) {
        sent.push(step.clone());
    }
    if let Some(p) = reply_problem(outcome, perform, &step, &r) {
        problems.push(p);
    }
    Ok(())
}

/// The name of the webhook in the authorization configuration of the cluster (`cluster.rs`).
const WEBHOOK_AUTHORIZER: &str = "cedar";

/// The problem of the decision `got` of the API server's SubjectAccessReview, if it is not `want`.
fn review_problem(want: &Decision, got: &Decision) -> Option<String> {
    let ok = match (want, got) {
        // a conditional decision of the webhook shows in a SubjectAccessReview of a client that does not handle
        // conditions as the decision it fails closed to: no opinion, as the webhook writes no Deny condition
        (Decision::Conditional(_), Decision::NoOpinion(_)) => true,
        // the API server puts the name of the authorizer before the reason of one that has no opinion
        (Decision::NoOpinion(w), Decision::NoOpinion(g)) => {
            w.evaluation_error == g.evaluation_error
                && g.reason
                    == w.reason
                        .as_ref()
                        .map(|r| format!("{WEBHOOK_AUTHORIZER}: {r}"))
        }
        (Decision::HttpError(body), Decision::Deny(d)) => d
            .evaluation_error
            .as_deref()
            .is_some_and(|e| e.contains(body.as_str())),
        _ => got == want,
    };
    (!ok).then(|| format!("SubjectAccessReview: expected {want:?}, got {got:?}"))
}

/// The problem of the reply to the performed request, if it is not what the body expects: the outcome, then the
/// exact message and the items, where the body states them.
fn reply_problem(outcome: Outcome, perform: &Perform, step: &Step, r: &Reply) -> Option<String> {
    let expect = match outcome {
        Outcome::Allowed => "allowed",
        Outcome::Denied => "forbidden",
    };
    if r.outcome() != expect {
        return Some(format!(
            "request ({} {}): expected {expect}, got {}: {}",
            step.verb.as_str(),
            step.resource,
            r.outcome(),
            head(&r.message)
        ));
    }
    if let Some(want) = perform.message.as_deref().filter(|w| r.message != *w) {
        return Some(format!(
            "request: expected the message {want:?}, got {:?}",
            r.message
        ));
    }
    if let Some(want) = &perform.expect_items {
        let mut names = r.names.clone();
        names.sort();
        let mut want = want.clone();
        want.sort();
        if names != want {
            return Some(format!("request: expected items {want:?}, got {names:?}"));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    fn run(allowed: serde_json::Value, denied: serde_json::Value) -> Run {
        serde_json::from_value(serde_json::json!({
            "request": {"user": "u", "verb": "create", "resource": {"version": "v1", "resource": "secrets"}},
            "cedar": {"allow": {}},
            "allowed": allowed,
            "denied": denied,
        }))
        .unwrap()
    }

    /// Runs the bodies with a stand-in for the cluster that gets `got` for each one: the bodies it saw, and the
    /// problems.
    fn each(run: &Run, got: Outcome) -> (Vec<Option<String>>, Option<String>) {
        let seen = RefCell::new(vec![]);
        let problems = futures::executor::block_on(each_body("c", run, |b| {
            seen.borrow_mut().push(b.map(|(_, p)| {
                p.body.as_ref().unwrap()["type"]
                    .as_str()
                    .unwrap()
                    .to_string()
            }));
            let problem = b
                .filter(|(o, _)| *o != got)
                .map(|(o, _)| format!("expected {o:?}"));
            async move { Ok(problem.into_iter().collect()) }
        }))
        .unwrap();
        (seen.into_inner(), problems)
    }

    #[test]
    fn a_case_runs_with_each_body_in_order() {
        let r = run(
            serde_json::json!([{"name": "a", "body": {"type": "A"}}, {"body": {"type": "C"}}]),
            serde_json::json!([{"body": {"type": "B"}}]),
        );
        let (seen, problems) = each(&r, Outcome::Allowed);
        let types = ["A", "C", "B"].map(|t| Some(t.to_string()));
        assert_eq!(seen, types);
        assert_eq!(problems.as_deref(), Some("c denied[0]: expected Denied"));
        let (seen, problems) = each(&r, Outcome::Denied);
        assert_eq!(seen.len(), 3);
        assert_eq!(
            problems.as_deref(),
            Some("c allowed[0] (a): expected Allowed; c allowed[1]: expected Allowed")
        );
        // no body: the case runs once
        let (seen, problems) = each(
            &run(serde_json::json!([]), serde_json::json!([])),
            Outcome::Allowed,
        );
        assert_eq!((seen, problems), (vec![None], None));
    }

    #[test]
    fn an_error_names_its_body() {
        let r = run(
            serde_json::json!([{"body": {"type": "A"}}]),
            serde_json::json!([{"name": "b", "body": {"type": "B"}}]),
        );
        let err = futures::executor::block_on(each_body("c", &r, |b| {
            let fail = b.is_some_and(|(_, p)| p.name.is_some());
            async move {
                if fail {
                    bail!("admin step failed")
                }
                Ok(vec![])
            }
        }))
        .unwrap_err();
        assert_eq!(format!("{err:#}"), "c denied[0] (b): admin step failed");
        let err = futures::executor::block_on(each_body(
            "c",
            &run(serde_json::json!([]), serde_json::json!([])),
            |_| async { bail!("no") },
        ))
        .unwrap_err();
        assert_eq!(format!("{err:#}"), "c: no");
    }

    #[test]
    fn the_objects_that_a_run_created_are_deleted_newest_first() {
        let step = |v: serde_json::Value| -> Step { serde_json::from_value(v).unwrap() };
        let sent = [
            step(
                serde_json::json!({"verb": "create", "group": "rbac.authorization.k8s.io", "version": "v1",
                "resource": "roles", "namespace": "ns", "body": {"metadata": {"name": "r"}}}),
            ),
            step(
                serde_json::json!({"verb": "update", "version": "v1", "resource": "secrets", "namespace": "ns",
                "name": "s", "body": {"metadata": {"name": "s"}}}),
            ),
            // a subresource: no object
            step(
                serde_json::json!({"verb": "create", "version": "v1", "resource": "serviceaccounts",
                "namespace": "ns", "name": "sa", "subresource": "token", "body": {"metadata": {"name": "t"}}}),
            ),
            step(
                serde_json::json!({"verb": "create", "version": "v1", "resource": "configmaps",
                "namespace": "ns", "body": {"metadata": {"name": "c"}, "data": {"a": "b"}}}),
            ),
        ];
        let deletes: Vec<String> = deletions(&sent)
            .iter()
            .map(|s| {
                assert!(
                    s.body.is_none() && s.label_selector.is_none() && s.field_selector.is_none()
                );
                format!(
                    "{} {}/{}/{} {}/{}",
                    s.verb.as_str(),
                    s.group,
                    s.version,
                    s.resource,
                    s.namespace,
                    s.name.as_deref().unwrap()
                )
            })
            .collect();
        assert_eq!(
            deletes,
            [
                "delete /v1/configmaps ns/c",
                "delete rbac.authorization.k8s.io/v1/roles ns/r"
            ]
        );
        assert!(deletions(&[]).is_empty());
    }

    fn decision(v: serde_json::Value) -> Decision {
        serde_json::from_value(v).unwrap()
    }

    #[test]
    fn a_no_opinion_has_the_name_of_the_webhook_before_its_reason() {
        let want = decision(
            serde_json::json!({"no_opinion": {"reason": "no allow policy matched action get"}}),
        );
        let got = |r: &str| decision(serde_json::json!({"no_opinion": {"reason": r}}));
        assert_eq!(
            review_problem(&want, &got("cedar: no allow policy matched action get")),
            None
        );
        assert!(review_problem(&want, &got("no allow policy matched action get")).is_some());
        assert!(review_problem(&want, &got("cedar: another reason")).is_some());
    }

    #[test]
    fn an_http_error_is_a_denial_with_the_body() {
        let want = decision(serde_json::json!({"http_error": "verb gett is not supported"}));
        let deny = |e: &str| decision(serde_json::json!({"deny": {"evaluation_error": e}}));
        let got = deny(
            "an error on the server (\"verb gett is not supported\") has prevented the request",
        );
        assert_eq!(review_problem(&want, &got), None);
        assert!(review_problem(&want, &deny("another error")).is_some());
        assert!(review_problem(&want, &decision(serde_json::json!({"deny": {}}))).is_some());
        assert!(review_problem(&want, &decision(serde_json::json!({"no_opinion": {}}))).is_some());
        assert!(review_problem(&want, &decision(serde_json::json!({"allow": {}}))).is_some());
        // the other decisions as before
        let allow = decision(serde_json::json!({"allow": {}}));
        assert_eq!(review_problem(&allow, &allow), None);
        assert!(review_problem(&allow, &decision(serde_json::json!({"no_opinion": {}}))).is_some());
        let conditional = decision(
            serde_json::json!({"conditional": {"allow": [{"id": "a", "type": "t", "condition": "c"}]}}),
        );
        assert_eq!(
            review_problem(
                &conditional,
                &decision(serde_json::json!({"no_opinion": {}}))
            ),
            None
        );
    }

    #[test]
    fn a_decision_case_fails_on_the_denial_of_an_http_error() {
        // what the API server answers when the webhook answers HTTP 500
        let got = decision(serde_json::json!({"deny": {
            "evaluation_error": "an error on the server (\"verb gett is not supported\") has prevented the request"
        }}));
        for want in [
            serde_json::json!({"allow": {}}),
            serde_json::json!({"no_opinion": {}}),
            serde_json::json!({"conditional": {"allow": [{"id": "a", "type": "t", "condition": "c"}]}}),
        ] {
            assert!(
                review_problem(&decision(want.clone()), &got).is_some(),
                "{want}"
            );
        }
    }

    #[test]
    fn a_reply_is_checked_for_its_outcome_message_and_items() {
        let perform = |v: serde_json::Value| -> Perform { serde_json::from_value(v).unwrap() };
        let step: Step = serde_json::from_value(
            serde_json::json!({"verb": "list", "version": "v1", "resource": "pods"}),
        )
        .unwrap();
        let reply = |status, message: &str, names: &[&str]| Reply {
            status,
            message: message.into(),
            names: names.iter().map(|n| n.to_string()).collect(),
        };
        let p = perform(serde_json::json!({"message": "no"}));
        let denied = |r: &Reply| reply_problem(Outcome::Denied, &p, &step, r);
        assert_eq!(denied(&reply(403, "no", &[])), None);
        assert!(denied(&reply(403, "other", &[])).is_some());
        assert!(denied(&reply(200, "no", &[])).is_some());
        let p = perform(serde_json::json!({"expect_items": ["b", "a"]}));
        let allowed = |r: &Reply| reply_problem(Outcome::Allowed, &p, &step, r);
        assert_eq!(allowed(&reply(200, "", &["a", "b"])), None);
        assert!(allowed(&reply(200, "", &["a"])).is_some());
        assert!(allowed(&reply(403, "", &["a", "b"])).is_some());
    }
}
