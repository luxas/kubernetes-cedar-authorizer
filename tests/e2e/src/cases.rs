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
//! A problem is reported with its sub-case, `<case-id>[i]` (and its `name`, if any).

use std::future::Future;

use anyhow::{bail, Result};
use nonempty::NonEmpty;
use testcases::case::{Perform, Run, Step, Verb};
use testcases::sar::{ConditionSet, Decision};

use crate::api::{send, Api};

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
        problems = one(None).await?;
    }
    for (i, p) in run.perform.iter().enumerate() {
        let name = p
            .name
            .as_ref()
            .map(|n| format!(" ({n})"))
            .unwrap_or_default();
        for m in one(Some(p)).await? {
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
    // observed on conditional_authz_4: a conditional decision of the webhook shows in a SubjectAccessReview as no
    // opinion
    let seen = matches!(got, Decision::NoOpinion(_)) && want_review.is_conditional();
    if !seen && got != *want_review {
        problems.push(format!(
            "SubjectAccessReview: expected {want_review:?}, got {got:?}"
        ));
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
    let client = a.impersonating(&run.request.user, &run.request.groups)?;
    let r = send(&client, step).await?;
    let expect = format!("{:?}", perform.outcome).to_lowercase();
    if r.outcome() != expect {
        problems.push(format!(
            "request ({} {}): expected {expect}, got {}: {}",
            step.verb.as_str(),
            step.resource,
            r.outcome(),
            head(&r.message)
        ));
    } else if let Some(want) = perform.message.as_deref().filter(|w| r.message != *w) {
        problems.push(format!(
            "request: expected the message {want:?}, got {:?}",
            r.message
        ));
    } else if let Some(want) = &perform.expect_items {
        let mut names = r.names.clone();
        names.sort();
        let mut want = want.clone();
        want.sort();
        if names != want {
            problems.push(format!("request: expected items {want:?}, got {names:?}"));
        }
    }
    Ok(())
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
}
