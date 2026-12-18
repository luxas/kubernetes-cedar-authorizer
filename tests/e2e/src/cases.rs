//! How a case of `tests/testfiles` runs on kind (the format is described in `kca_cases::case`).
//!
//! For each case:
//! 1. The admin runs the `setup` steps.
//! 2. The SubjectAccessReview of the case goes to the API server (create `subjectaccessreviews` as the admin).
//!    Its answer must be the `answer` of the case, or the `on_kind` kind, where an authorizer behind the webhook
//!    (RBAC) decides. That review does not say it handles conditional decisions, so a conditional answer shows as no
//!    opinion (the decision the conditions fail closed to). A conditional case also sends the review as a client
//!    that handles them: the `ConditionsMap` of the webhook (authorizer `cedar`) in its `status.conditionalDecision`
//!    must be the case's one of the response type the webhook runs with (`--response-type`: `cel`, and the API
//!    server evaluates the conditions itself, or `cedar`, and it asks `/conditionsreview`). For an
//!    `on_kind: allow` case it is Allow: RBAC allows after the webhook, so every outcome is Allow.
//! 3. A case with a `request` sends it as the user, and the real outcome (and message and items) must be the
//!    expected one, which shows that the SubjectAccessReview agrees with the request.
//! 4. The admin runs the `cleanup` steps, always.

use anyhow::{bail, Result};
use kca_cases::case::{Case, Step};
use kca_cases::sar::{self, Kind};

use crate::api::{send, Api};

async fn admin_step(a: &Api, step: &Step) -> Result<()> {
    let r = send(a.admin(), step).await?;
    if r.status >= 300
        && r.status != 409
        && !(step.verb == kca_cases::case::Verb::Delete && r.status == 404)
    {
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

/// Runs the case. Returns None when it passed, else the problems. An error means the setup, the
/// SubjectAccessReview or the request could not be sent at all.
/// `cedar`: the webhook answers `cedar` conditions, else `cel` ones.
pub async fn run_case(a: &Api, c: &Case, cedar: bool) -> Result<Option<String>> {
    let mut problems = vec![];
    let result = steps(a, c, cedar, &mut problems).await;
    for s in &c.cleanup {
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

async fn steps(a: &Api, c: &Case, cedar: bool, problems: &mut Vec<String>) -> Result<()> {
    for s in &c.setup {
        admin_step(a, s).await?;
    }
    let spec = c.spec();
    let want = c.answer.as_ref().expect("validated");

    let answer = a.review(&spec).await?;
    answer.check_shape().map_err(anyhow::Error::msg)?;
    let want_kind = c.on_kind.unwrap_or(want.kind);
    // a conditional decision of the webhook shows in a SubjectAccessReview of a client that does not handle conditions
    // as the decision it fails closed to: no opinion, as the webhook writes no Deny condition
    let seen = match answer.kind() {
        Kind::NoOpinion if want_kind == Kind::Conditional => Kind::Conditional,
        k => k,
    };
    if seen != want_kind {
        problems.push(format!(
            "SubjectAccessReview: expected {want_kind:?}, got {:?}: {}",
            answer.kind(),
            head(answer.reason())
        ));
    }
    if want.kind == Kind::Conditional {
        let want_map = match cedar {
            true => want.cedar.as_ref(),
            false => want.cel.as_ref(),
        }
        .expect("validated");
        let own = a.conditional_review(&spec).await?;
        if c.on_kind == Some(Kind::Allow) {
            // observed on v1.38.0-rc.0: when RBAC allows after the webhook, every outcome of the union is Allow (the
            // conditions of the webhook can only allow or have no opinion), and the API server answers Allow.
            if own.kind() != Kind::Allow {
                problems.push(format!(
                    "SubjectAccessReview with authorizationOptions: expected allow (RBAC allows after the conditions), got {:?}: {:?}",
                    own.kind(),
                    own.conditional_decision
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
                .and_then(|(_, leaf)| leaf.conditions_map());
            if sar::normalized(got_map) != sar::normalized(Some(want_map)) {
                problems.push(format!(
                    "SubjectAccessReview with authorizationOptions: expected the conditions {want_map:?}, got {:?}",
                    own.conditional_decision
                ));
            }
        }
    }

    let Some(step) = &c.request else {
        return Ok(());
    };
    let user = c.user.as_deref().expect("validated");
    let client = a.impersonating(user, &c.groups)?;
    let r = send(&client, step).await?;
    let expect = format!("{:?}", c.outcome.expect("validated")).to_lowercase();
    if r.outcome() != expect {
        problems.push(format!(
            "request ({} {}): expected {expect}, got {}: {}",
            step.verb.as_str(),
            step.resource,
            r.outcome(),
            head(&r.message)
        ));
    } else if let Some(want) = c
        .message_contains
        .as_deref()
        .filter(|w| !r.message.contains(w))
    {
        problems.push(format!(
            "request: message does not contain {want:?}: {}",
            head(&r.message)
        ));
    } else if let Some(want) = &c.expect_items {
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
