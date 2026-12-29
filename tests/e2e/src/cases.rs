//! How a case of `tests/testfiles` runs on kind (the format is in `tests/testfiles/README.md`).
//!
//! For each case:
//! 1. The admin runs the `setup` steps of `perform`.
//! 2. The SubjectAccessReview of the request goes to the API server (create `subjectaccessreviews` as the admin).
//!    Its decision must be the case's decision for the response type of the webhook, or `on_kind`, where an
//!    authorizer behind the webhook (RBAC) decides. A conditional decision does not show in a SubjectAccessReview
//!    (the API server of `conditional_authz_4` fills `conditionsChain` only in a SelfSubjectAccessReview), so a
//!    conditional case also sends a SelfSubjectAccessReview as the user, and its chain must be the case's.
//! 3. With `perform`, the request goes to the API server as the user, and the real outcome (and message and
//!    items) must be the expected one, which shows that the SubjectAccessReview agrees with the request.
//! 4. The admin runs the `cleanup` steps, always.

use anyhow::{bail, Result};
use nonempty::NonEmpty;
use testcases::case::{Run, Step, Verb};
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

/// Runs the case. `want` is its decision for the response type of the webhook. Returns None when it passed, else
/// the problems. An error means the setup, the SubjectAccessReview or the request could not be sent at all.
pub async fn run_case(a: &Api, run: &Run, want: &Decision) -> Result<Option<String>> {
    let mut problems = vec![];
    let result = steps(a, run, want, &mut problems).await;
    for s in run.perform.iter().flat_map(|p| &p.cleanup) {
        if let Err(e) = admin_step(a, s).await {
            // a failed cleanup must not hide the result
            problems.push(format!("cleanup failed: {e}"));
        }
    }
    result?;
    Ok(if problems.is_empty() {
        None
    } else {
        Some(problems.join("; "))
    })
}

async fn steps(a: &Api, run: &Run, want: &Decision, problems: &mut Vec<String>) -> Result<()> {
    for s in run.perform.iter().flat_map(|p| &p.setup) {
        admin_step(a, s).await?;
    }
    let spec = run.request.spec();

    let got = a.review(&spec).await?;
    let want_review = run.on_kind.as_ref().unwrap_or(want);
    // observed on conditional_authz_4: a conditional decision of the webhook shows in a SubjectAccessReview as no
    // opinion
    let seen = matches!(got, Decision::NoOpinion(_)) && want_review.is_conditional();
    if !seen && !got.matches(want_review) {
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
        if !own.matches(&want_own) {
            problems.push(format!(
                "SelfSubjectAccessReview: expected {want_own:?}, got {own:?}"
            ));
        }
    }

    let Some(perform) = &run.perform else {
        return Ok(());
    };
    let step = run.request.step().map_err(anyhow::Error::msg)?;
    let client = a.impersonating(&run.request.user, &run.request.groups)?;
    let r = send(&client, &step).await?;
    let expect = format!("{:?}", perform.outcome).to_lowercase();
    if r.outcome() != expect {
        problems.push(format!(
            "request ({} {}): expected {expect}, got {}: {}",
            step.verb.as_str(),
            step.resource,
            r.outcome(),
            head(&r.message)
        ));
    } else if let Some(want) = perform
        .message_contains
        .as_deref()
        .filter(|w| !r.message.contains(w))
    {
        problems.push(format!(
            "request: message does not contain {want:?}: {}",
            head(&r.message)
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
