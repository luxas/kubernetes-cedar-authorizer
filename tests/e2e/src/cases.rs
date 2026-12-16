//! The case files in `testfiles/` and how a case runs against the API server.
//!
//! A case file `<name>.yaml` lists cases, and the policy set they run against is `<name>.cedar` beside it. A case is a list of steps
//! that a user (impersonated by the admin) sends to the API server, each with the expected outcome. A case
//! with `status: pending` is not run and needs a `reason`; it is listed in the summary and never counted
//! as passed.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use serde::Deserialize;
use serde_json::Value;

use crate::api::{resource_path, Api};

pub const NAMESPACE: &str = "e2e-ns";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CaseFile {
    cases: Vec<Case>,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    #[default]
    Run,
    Pending,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Expect {
    Allowed,
    Forbidden,
}

impl Expect {
    fn as_str(self) -> &'static str {
        match self {
            Expect::Allowed => "allowed",
            Expect::Forbidden => "forbidden",
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Verb {
    Create,
    Get,
    List,
    Watch,
    Update,
    Patch,
    Delete,
}

impl Verb {
    fn method(self) -> &'static str {
        match self {
            Verb::Create => "POST",
            Verb::Get | Verb::List | Verb::Watch => "GET",
            Verb::Update => "PUT",
            Verb::Patch => "PATCH",
            Verb::Delete => "DELETE",
        }
    }
    fn as_str(self) -> String {
        format!("{self:?}").to_lowercase()
    }
}

fn default_version() -> String {
    "v1".into()
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
    pub verb: Verb,
    pub resource: String,
    #[serde(default)]
    pub group: String,
    #[serde(default = "default_version")]
    pub version: String,
    /// Absent: the namespace `e2e-ns`. Empty: none.
    pub namespace: Option<String>,
    #[serde(default)]
    pub cluster_scoped: bool,
    pub name: Option<String>,
    pub subresource: Option<String>,
    pub body: Option<Value>,
    pub label_selector: Option<String>,
    pub field_selector: Option<String>,
    /// Overrides the groups of the case for this step.
    pub groups: Option<Vec<String>>,
    pub expect: Option<Expect>,
    pub message_contains: Option<String>,
    pub expect_items: Option<Vec<String>>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Case {
    pub id: String,
    #[allow(dead_code)] // describes the case in the file
    pub title: String,
    #[serde(default)]
    pub status: Status,
    pub reason: Option<String>,
    /// The user is `e2e-<user>`, by default `e2e-<id>`.
    pub user: Option<String>,
    #[serde(default)]
    pub groups: Vec<String>,
    #[serde(default)]
    pub setup: Vec<Step>,
    pub steps: Vec<Step>,
    #[serde(default)]
    pub cleanup: Vec<Step>,
}

/// The cases of one file, in file order, and the policy file beside it.
pub struct PolicySet {
    pub policy_file: PathBuf,
    pub cases: Vec<Case>,
}

impl PolicySet {
    pub fn runnable(&self) -> impl Iterator<Item = &Case> {
        self.cases.iter().filter(|c| c.status == Status::Run)
    }
}

/// Loads the files that match the globs, in sorted path order. Fails on a malformed case.
pub fn load_cases(patterns: &[String]) -> Result<Vec<PolicySet>> {
    let mut paths = vec![];
    for pat in patterns {
        for p in glob::glob(pat).with_context(|| format!("bad glob {pat}"))? {
            paths.push(p?);
        }
    }
    paths.sort();
    let mut sets: Vec<PolicySet> = vec![];
    for path in paths {
        let text = std::fs::read_to_string(&path).with_context(|| path.display().to_string())?;
        let file: CaseFile =
            serde_yaml::from_str(&text).with_context(|| path.display().to_string())?;
        for c in &file.cases {
            validate_case(c, &path)?;
        }
        let policy_file = path.with_extension("cedar");
        if !policy_file.is_file() {
            bail!(
                "{}: no policy file {} beside it",
                path.display(),
                policy_file.display()
            );
        }
        sets.push(PolicySet {
            policy_file,
            cases: file.cases,
        });
    }
    let mut seen = HashSet::new();
    let mut dup: Vec<&str> = vec![];
    for c in sets.iter().flat_map(|s| &s.cases) {
        if !seen.insert(c.id.as_str()) {
            dup.push(&c.id);
        }
    }
    if !dup.is_empty() {
        dup.sort();
        bail!("duplicate case ids: {dup:?}");
    }
    Ok(sets)
}

fn validate_case(c: &Case, path: &Path) -> Result<()> {
    let p = path.display();
    if c.status == Status::Pending && c.reason.as_deref().unwrap_or("").is_empty() {
        bail!("{p}: pending case {} needs a reason", c.id);
    }
    for s in &c.steps {
        if s.expect.is_none() {
            bail!("{p}: case {}: step needs expect allowed or forbidden", c.id);
        }
    }
    Ok(())
}

async fn do_step(
    a: &Api,
    step: &Step,
    user: Option<&str>,
    default_groups: &[String],
) -> Result<crate::api::Response> {
    let ns = if step.cluster_scoped {
        None
    } else {
        Some(step.namespace.as_deref().unwrap_or(NAMESPACE))
    };
    let mut path = resource_path(
        &step.group,
        &step.version,
        &step.resource,
        ns,
        step.name.as_deref(),
        step.subresource.as_deref(),
    );
    let mut query = form_urlencoded::Serializer::new(String::new());
    if let Some(s) = step.label_selector.as_deref().filter(|s| !s.is_empty()) {
        query.append_pair("labelSelector", s);
    }
    if let Some(s) = step.field_selector.as_deref().filter(|s| !s.is_empty()) {
        query.append_pair("fieldSelector", s);
    }
    if step.verb == Verb::Watch {
        query
            .append_pair("watch", "true")
            .append_pair("timeoutSeconds", "1");
    }
    let query = query.finish();
    if !query.is_empty() {
        path = format!("{path}?{query}");
    }
    let ctype = if step.verb == Verb::Patch {
        "application/merge-patch+json"
    } else {
        "application/json"
    };
    let groups = step.groups.as_deref().unwrap_or(default_groups);
    a.request(
        step.verb.method(),
        &path,
        step.body.as_ref(),
        user,
        groups,
        ctype,
    )
    .await
}

async fn admin_step(a: &Api, step: &Step) -> Result<()> {
    let r = do_step(a, step, None, &[]).await?;
    if r.status >= 300 && r.status != 409 && !(step.verb == Verb::Delete && r.status == 404) {
        bail!(
            "admin step failed ({}): {step:?} -> {}",
            r.status,
            r.message()
        );
    }
    Ok(())
}

fn head(s: &str) -> String {
    s.chars().take(300).collect()
}

/// Runs the setup, the steps as the user and then the cleanup (always). Returns None when the case passed,
/// else the problems. An error means the setup or a step could not be sent at all.
pub async fn run_case(a: &Api, c: &Case) -> Result<Option<String>> {
    let user = format!("e2e-{}", c.user.as_deref().unwrap_or(&c.id));
    let mut problems = vec![];
    let result = steps(a, c, &user, &mut problems).await;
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

async fn steps(a: &Api, c: &Case, user: &str, problems: &mut Vec<String>) -> Result<()> {
    for s in &c.setup {
        admin_step(a, s).await?;
    }
    for (i, s) in c.steps.iter().enumerate() {
        let n = i + 1;
        let expect = s.expect.expect("validated").as_str();
        let r = do_step(a, s, Some(user), &c.groups).await?;
        let msg = r.message();
        if r.outcome() != expect {
            problems.push(format!(
                "step {n} ({} {}): expected {expect}, got {}: {}",
                s.verb.as_str(),
                s.resource,
                r.outcome(),
                head(&msg)
            ));
        } else if let Some(want) = s.message_contains.as_deref().filter(|w| !msg.contains(w)) {
            problems.push(format!(
                "step {n}: message does not contain {want:?}: {}",
                head(&msg)
            ));
        } else if let (Some(want), Verb::List) = (&s.expect_items, s.verb) {
            let mut names: Vec<String> = r.body["items"]
                .as_array()
                .map(|v| {
                    v.iter()
                        .filter_map(|x| x["metadata"]["name"].as_str().map(String::from))
                        .collect()
                })
                .unwrap_or_default();
            names.sort();
            let mut want = want.clone();
            want.sort();
            if names != want {
                problems.push(format!("step {n}: expected items {want:?}, got {names:?}"));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_case_files_are_valid() {
        let pattern = format!("{}/testfiles/*.yaml", env!("CARGO_MANIFEST_DIR"));
        let sets = load_cases(&[pattern]).unwrap();
        let cases: Vec<_> = sets.iter().flat_map(|s| &s.cases).collect();
        assert_eq!(sets.len(), 3);
        assert_eq!(cases.len(), 38);
        assert_eq!(cases.iter().filter(|c| c.status == Status::Run).count(), 36);
    }

    #[test]
    fn a_pending_case_needs_a_reason() {
        let c: Case =
            serde_yaml::from_str("{id: a, title: t, status: pending, steps: []}").unwrap();
        assert!(validate_case(&c, Path::new("f.yaml")).is_err());
    }

    #[test]
    fn a_step_needs_an_expectation() {
        let c: Case =
            serde_yaml::from_str("{id: a, title: t, steps: [{verb: get, resource: pods}]}")
                .unwrap();
        assert!(validate_case(&c, Path::new("f.yaml")).is_err());
    }
}
