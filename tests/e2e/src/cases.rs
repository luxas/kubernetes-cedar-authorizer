//! How a case of `tests/testfiles` runs on kind (the format is in `tests/testfiles/README.md`).
//!
//! A case runs once for each sub-case of `perform`, in order, or once when it has none. Each run:
//! 1. The admin runs the `setup` steps of the sub-case.
//! 2. The SubjectAccessReview of the request goes to the API server (create `subjectaccessreviews` as the admin).
//!    Its decision must be the case's decision for the response type of the webhook, or `on_kind`, where an
//!    authorizer behind the webhook (RBAC) decides. A conditional decision does not show in a SubjectAccessReview
//!    (the API server of `conditional_authz_4` fills `conditionsChain` only in a SelfSubjectAccessReview), so a
//!    conditional case also sends a SelfSubjectAccessReview as the user, and its chain must be the case's.
//! 3. With a sub-case, the request goes to the API server as the user with the sub-case's body, and the real
//!    outcome (and message and items) must be the sub-case's, which shows that the SubjectAccessReview agrees with
//!    the request.
//! 4. The admin runs the `cleanup` steps of the sub-case, always.
//!
//! A problem is reported with its sub-case, `<case-id>[i]` (and its `name`, if any), and so is an error.
//!
//! A case that expects `http_error` (the webhook answers HTTP 500) expects the API server to deny the
//! SubjectAccessReview (the webhook has `failurePolicy: Deny`) with the body of the webhook's answer in the
//! evaluation error.

use std::future::Future;

use anyhow::{bail, Context, Result};
use nonempty::NonEmpty;
use testcases::case::{Perform, Run, Step, Verb};
use testcases::sar::{ConditionSet, Decision};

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

/// Runs the case `id`. `want` is its decision for the response type of the webhook. Returns None when it passed,
/// else the problems. An error means the setup, the SubjectAccessReview or the request could not be sent at all.
pub async fn run_case(a: &Api, id: &str, run: &Run, want: &Decision) -> Result<Option<String>> {
    each_sub_case(id, run, |perform| sub_case(a, run, perform, want)).await
}

/// Runs `one` for each sub-case in order, or once with None when the case has none, and joins the problems, each
/// with its sub-case.
async fn each_sub_case<'r, F, Fut>(id: &str, run: &'r Run, mut one: F) -> Result<Option<String>>
where
    F: FnMut(Option<&'r Perform>) -> Fut,
    Fut: Future<Output = Result<Vec<String>>>,
{
    let mut problems = vec![];
    if run.perform.is_empty() {
        problems = one(None).await.with_context(|| id.to_string())?;
    }
    for (i, p) in run.perform.iter().enumerate() {
        let name = p
            .name
            .as_ref()
            .map(|n| format!(" ({n})"))
            .unwrap_or_default();
        for m in one(Some(p))
            .await
            .with_context(|| format!("{id}[{i}]{name}"))?
        {
            problems.push(format!("{id}[{i}]{name}: {m}"));
        }
    }
    Ok(if problems.is_empty() {
        None
    } else {
        Some(problems.join("; "))
    })
}

/// One run of the case, with the sub-case `perform`: its problems.
async fn sub_case(
    a: &Api,
    run: &Run,
    perform: Option<&Perform>,
    want: &Decision,
) -> Result<Vec<String>> {
    let mut problems = vec![];
    let result = steps(a, run, perform, want, &mut problems).await;
    for s in perform.iter().flat_map(|p| &p.cleanup) {
        if let Err(e) = admin_step(a, s).await {
            // a failed cleanup must not hide the result
            problems.push(format!("cleanup failed: {e}"));
        }
    }
    result?;
    Ok(problems)
}

async fn steps(
    a: &Api,
    run: &Run,
    perform: Option<&Perform>,
    want: &Decision,
    problems: &mut Vec<String>,
) -> Result<()> {
    for s in perform.iter().flat_map(|p| &p.setup) {
        admin_step(a, s).await?;
    }
    let spec = run.request.spec();

    let got = a.review(&spec).await?;
    let want_review = run.on_kind.as_ref().unwrap_or(want);
    if let Some(p) = review_problem(want_review, &got) {
        problems.push(p);
    }
    if let Decision::Conditional(chain) = want {
        // An authorizer after the webhook that allows adds its own set, which is unconditionally allowed.
        let mut want_chain: NonEmpty<ConditionSet> = chain.clone();
        if matches!(run.on_kind, Some(Decision::Allow(_))) {
            want_chain.push(ConditionSet::Allowed);
        }
        let want_own = Decision::Conditional(want_chain);
        let own = a.self_review(&spec).await?;
        if own != want_own {
            problems.push(format!(
                "SelfSubjectAccessReview: expected {want_own:?}, got {own:?}"
            ));
        }
    }

    let Some(perform) = perform else {
        return Ok(());
    };
    let step = &run.request.step(perform).map_err(anyhow::Error::msg)?;
    let req = &run.request;
    let client = a.impersonating(&req.user, &req.groups, req.uid.as_deref(), &req.extra)?;
    let r = send(&client, step).await?;
    if let Some(p) = reply_problem(perform, step, &r) {
        problems.push(p);
    }
    Ok(())
}

/// The problem of the decision `got` of the API server's SubjectAccessReview, if it is not `want`.
fn review_problem(want: &Decision, got: &Decision) -> Option<String> {
    let ok = match (want, got) {
        // observed on conditional_authz_4: a conditional decision of the webhook shows in a SubjectAccessReview as
        // no opinion
        (Decision::Conditional(_), Decision::NoOpinion(_)) => true,
        (Decision::HttpError(body), Decision::Deny(d)) => d
            .evaluation_error
            .as_deref()
            .is_some_and(|e| e.contains(body.as_str())),
        _ => got == want,
    };
    (!ok).then(|| format!("SubjectAccessReview: expected {want:?}, got {got:?}"))
}

/// The problem of the reply to the performed request, if it is not what the sub-case expects: the outcome, then
/// the exact message and the items, where the sub-case states them.
fn reply_problem(perform: &Perform, step: &Step, r: &Reply) -> Option<String> {
    let expect = format!("{:?}", perform.outcome).to_lowercase();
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

    use testcases::case::Outcome;

    use super::*;

    fn run(perform: serde_json::Value) -> Run {
        serde_json::from_value(serde_json::json!({
            "request": {"user": "u", "verb": "create", "resource": {"version": "v1", "resource": "secrets"}},
            "perform": perform,
            "cel": {"allow": {}},
            "cedar": {"allow": {}},
        }))
        .unwrap()
    }

    /// Runs the sub-cases with a stand-in for the cluster that gets `got` for each body: the sub-cases it saw, and
    /// the problems.
    fn each(run: &Run, got: Outcome) -> (Vec<Option<String>>, Option<String>) {
        let seen = RefCell::new(vec![]);
        let problems = futures::executor::block_on(each_sub_case("c", run, |p| {
            seen.borrow_mut().push(p.map(|p| {
                p.body.as_ref().unwrap()["type"]
                    .as_str()
                    .unwrap()
                    .to_string()
            }));
            let problem = p
                .filter(|p| p.outcome != got)
                .map(|p| format!("expected {:?}", p.outcome));
            async move { Ok(problem.into_iter().collect()) }
        }))
        .unwrap();
        (seen.into_inner(), problems)
    }

    #[test]
    fn a_case_runs_each_sub_case_in_order() {
        let r = run(serde_json::json!([
            {"name": "a", "body": {"type": "A"}, "outcome": "allowed"},
            {"body": {"type": "B"}, "outcome": "forbidden"},
        ]));
        let (seen, problems) = each(&r, Outcome::Allowed);
        assert_eq!(seen, [Some("A".to_string()), Some("B".to_string())]);
        assert_eq!(problems.as_deref(), Some("c[1]: expected Forbidden"));
        let (seen, problems) = each(&r, Outcome::Forbidden);
        assert_eq!(seen.len(), 2);
        assert_eq!(problems.as_deref(), Some("c[0] (a): expected Allowed"));
        // no sub-case: the case runs once
        let (seen, problems) = each(&run(serde_json::json!([])), Outcome::Allowed);
        assert_eq!((seen, problems), (vec![None], None));
    }

    #[test]
    fn an_error_names_its_sub_case() {
        let r = run(serde_json::json!([
            {"body": {"type": "A"}, "outcome": "allowed"},
            {"name": "b", "body": {"type": "B"}, "outcome": "allowed"},
        ]));
        let err = futures::executor::block_on(each_sub_case("c", &r, |p| {
            let fail = p.is_some_and(|p| p.name.is_some());
            async move {
                if fail {
                    bail!("admin step failed")
                }
                Ok(vec![])
            }
        }))
        .unwrap_err();
        assert_eq!(format!("{err:#}"), "c[1] (b): admin step failed");
        let err = futures::executor::block_on(each_sub_case(
            "c",
            &run(serde_json::json!([])),
            |_| async { bail!("no") },
        ))
        .unwrap_err();
        assert_eq!(format!("{err:#}"), "c: no");
    }

    fn decision(v: serde_json::Value) -> Decision {
        serde_json::from_value(v).unwrap()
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
        let conditional = decision(serde_json::json!({"conditional": [{"allowed": true}]}));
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
            serde_json::json!({"conditional": [{"allowed": true}]}),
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
        let p = perform(serde_json::json!({"outcome": "forbidden", "message": "no"}));
        assert_eq!(reply_problem(&p, &step, &reply(403, "no", &[])), None);
        assert!(reply_problem(&p, &step, &reply(403, "other", &[])).is_some());
        assert!(reply_problem(&p, &step, &reply(200, "", &[])).is_some());
        let p = perform(serde_json::json!({"outcome": "allowed", "expect_items": ["b", "a"]}));
        assert_eq!(reply_problem(&p, &step, &reply(200, "", &["a", "b"])), None);
        assert!(reply_problem(&p, &step, &reply(200, "", &["a"])).is_some());
    }
}
