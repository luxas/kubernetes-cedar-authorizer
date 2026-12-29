//! The case files in `tests/testfiles`, read by both test suites (the format is in `tests/testfiles/README.md`).
//!
//! A file `<name>.yaml` names its schema and lists cases; it runs against the policy set `<name>.cedar` beside it.
//! Every case has a `request`, from which its SubjectAccessReview is built, and the decision of the webhook for each
//! response type (`cel` and `cedar`). With `perform`, the kind suite also sends the request itself as the user.
//!
//! The integration suite posts the SubjectAccessReview of every case to the webhook, once for each response
//! type. The kind suite runs the files whose schema is the one of the cluster: it posts the SubjectAccessReview to
//! the API server, and for a case with `perform` sends the request too.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use k8s_openapi::api::authorization::v1::{
    FieldSelectorAttributes, LabelSelectorAttributes, NonResourceAttributes, ResourceAttributes,
    SubjectAccessReviewSpec,
};
use k8s_openapi::apimachinery::pkg::apis::meta::v1::{
    FieldSelectorRequirement, LabelSelectorRequirement,
};
use serde::{Deserialize, Deserializer};
use serde_json::Value;

use crate::sar::Decision;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CaseFile {
    /// The schema of the policies, a path relative to the case file.
    schema: PathBuf,
    /// Absent: true. False keeps the file out of the kind suite.
    #[serde(default = "yes")]
    kind_e2e: bool,
    cases: Vec<Case>,
}

fn yes() -> bool {
    true
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Case {
    pub id: String,
    #[allow(dead_code)] // describes the case in the file
    pub title: String,
    pub status: Status,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Run(Run),
    /// Kept out of both suites; `run` is what the case runs once it is live.
    Pending(Pending),
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pending {
    /// Never empty: what the core does instead.
    #[serde(deserialize_with = "non_empty")]
    pub reason: String,
    pub run: Run,
}

fn non_empty<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let s = String::deserialize(d)?;
    if s.trim().is_empty() {
        return Err(serde::de::Error::custom("an empty string"));
    }
    Ok(s)
}

/// What a case runs and expects.
#[derive(Clone, Debug, Deserialize)]
#[serde(try_from = "RawRun")]
pub struct Run {
    pub request: Request,
    /// Kind only: send the request itself as the user, and what it gets.
    pub perform: Option<Perform>,
    /// The decision with `AUTHORIZATION_RESPONSE_TYPE=cel`.
    pub cel: Decision,
    /// The decision with `AUTHORIZATION_RESPONSE_TYPE=cedar`, the default. Equal to `cel` unless both are
    /// conditional.
    pub cedar: Decision,
    /// Kind only, a deviation: the decision the API server gives when it differs from the webhook's, because an
    /// authorizer behind the webhook (RBAC) decides.
    pub on_kind: Option<Decision>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawRun {
    request: Request,
    perform: Option<RawPerform>,
    cel: Decision,
    cedar: Decision,
    on_kind: Option<Decision>,
}

impl TryFrom<RawRun> for Run {
    type Error = String;

    fn try_from(r: RawRun) -> Result<Run, String> {
        if !(r.cel.is_conditional() && r.cedar.is_conditional()) && r.cel != r.cedar {
            return Err("an unconditional decision is the same for cel and cedar".into());
        }
        r.request.check()?;
        let perform = match r.perform {
            Some(p) => Some(Perform {
                request_step: r.request.step()?,
                outcome: p.outcome,
                message: p.message,
                expect_items: p.expect_items,
                setup: p.setup,
                cleanup: p.cleanup,
            }),
            None => None,
        };
        Ok(Run {
            request: r.request,
            perform,
            cel: r.cel,
            cedar: r.cedar,
            on_kind: r.on_kind,
        })
    }
}

/// What a performed request really gets, and the steps of the admin around it.
#[derive(Clone, Debug)]
pub struct Perform {
    /// The request as the kind suite sends it.
    pub request_step: Step,
    pub outcome: Outcome,
    /// The exact message of the answer, where the case states it.
    pub message: Option<String>,
    pub expect_items: Option<Vec<String>>,
    /// Steps of the admin before the request and after it (always).
    pub setup: Vec<Step>,
    pub cleanup: Vec<Step>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawPerform {
    outcome: Outcome,
    message: Option<String>,
    expect_items: Option<Vec<String>>,
    #[serde(default)]
    setup: Vec<Step>,
    #[serde(default)]
    cleanup: Vec<Step>,
}

/// The real outcome of a request: 2xx or 403.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Outcome {
    Allowed,
    Forbidden,
}

/// A request of a user, with the fields of the SubjectAccessReview: a resource request has `resource`, a
/// non-resource request `path` (and only `user`, `groups`, `verb` and `path`).
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub user: String,
    #[serde(default)]
    pub groups: Vec<String>,
    /// As the SubjectAccessReview states it, for example `get` or `*`.
    pub verb: String,
    /// Absent: the core group.
    #[serde(default)]
    pub group: String,
    #[serde(default = "default_version")]
    pub version: String,
    pub resource: Option<String>,
    /// Absent or `""`: all namespaces, as in the SubjectAccessReview.
    #[serde(default)]
    pub namespace: String,
    pub name: Option<String>,
    pub subresource: Option<String>,
    pub label_selector: Option<Vec<Requirement>>,
    pub field_selector: Option<Vec<Requirement>>,
    /// The body of a performed create, update or patch.
    pub body: Option<Value>,
    /// The path of a non-resource request.
    pub path: Option<String>,
}

/// A requirement of a label or field selector, as the SubjectAccessReview states it.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Requirement {
    pub key: String,
    pub operator: Operator,
    pub values: Option<Vec<String>>,
}

/// The operator of a selector requirement.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
pub enum Operator {
    In,
    NotIn,
    Exists,
    DoesNotExist,
}

impl Request {
    /// Fails unless the request has exactly one of `resource` and `path`, and a non-resource request has no field
    /// of a resource request.
    fn check(&self) -> Result<(), String> {
        match (&self.resource, &self.path) {
            (Some(_), None) => Ok(()),
            (None, Some(_)) => {
                let resource_fields = [
                    !self.group.is_empty(),
                    self.version != default_version(),
                    !self.namespace.is_empty(),
                    self.name.is_some(),
                    self.subresource.is_some(),
                    self.label_selector.is_some(),
                    self.field_selector.is_some(),
                    self.body.is_some(),
                ];
                if resource_fields.contains(&true) {
                    return Err(
                        "a non-resource request has only user, groups, verb and path".into(),
                    );
                }
                Ok(())
            }
            _ => Err("a request needs exactly one of resource and path".into()),
        }
    }

    /// The SubjectAccessReview spec of the request.
    pub fn spec(&self) -> SubjectAccessReviewSpec {
        let label_selector = self
            .label_selector
            .as_ref()
            .map(|reqs| LabelSelectorAttributes {
                raw_selector: None,
                requirements: Some(
                    reqs.iter()
                        .map(|q| LabelSelectorRequirement {
                            key: q.key.clone(),
                            operator: format!("{:?}", q.operator),
                            values: q.values.clone(),
                        })
                        .collect(),
                ),
            });
        let field_selector = self
            .field_selector
            .as_ref()
            .map(|reqs| FieldSelectorAttributes {
                raw_selector: None,
                requirements: Some(
                    reqs.iter()
                        .map(|q| FieldSelectorRequirement {
                            key: q.key.clone(),
                            operator: format!("{:?}", q.operator),
                            values: q.values.clone(),
                        })
                        .collect(),
                ),
            });
        let resource_attributes = self.resource.as_ref().map(|resource| ResourceAttributes {
            group: Some(self.group.clone()),
            name: self.name.clone(),
            namespace: Some(self.namespace.clone()),
            resource: Some(resource.clone()),
            subresource: self.subresource.clone(),
            verb: Some(self.verb.clone()),
            version: Some(self.version.clone()),
            label_selector,
            field_selector,
        });
        let non_resource_attributes = self.path.as_ref().map(|path| NonResourceAttributes {
            path: Some(path.clone()),
            verb: Some(self.verb.clone()),
        });
        SubjectAccessReviewSpec {
            user: Some(self.user.clone()),
            groups: Some(self.groups.clone()).filter(|g| !g.is_empty()),
            resource_attributes,
            non_resource_attributes,
            ..Default::default()
        }
    }

    /// The request as a step that the kind suite sends. Fails for what it cannot send.
    fn step(&self) -> Result<Step, String> {
        let Some(resource) = &self.resource else {
            return Err("only a resource request can be performed".into());
        };
        let verb = match self.verb.as_str() {
            "create" => Verb::Create,
            "get" => Verb::Get,
            "list" => Verb::List,
            "watch" => Verb::Watch,
            "update" => Verb::Update,
            "patch" => Verb::Patch,
            "delete" => Verb::Delete,
            v => return Err(format!("the verb {v:?} cannot be performed")),
        };
        let selector = |reqs: &Option<Vec<Requirement>>| -> Result<Option<String>, String> {
            reqs.as_ref()
                .map(|reqs| {
                    reqs.iter()
                        .map(selector_text)
                        .collect::<Result<Vec<_>, _>>()
                        .map(|parts| parts.join(","))
                })
                .transpose()
        };
        Ok(Step {
            verb,
            resource: resource.clone(),
            group: self.group.clone(),
            version: self.version.clone(),
            namespace: self.namespace.clone(),
            name: self.name.clone(),
            subresource: self.subresource.clone(),
            body: self.body.clone(),
            label_selector: selector(&self.label_selector)?,
            field_selector: selector(&self.field_selector)?,
        })
    }
}

/// The selector text that the API server turns into the requirement. `key=value` is read as `In` with one value.
fn selector_text(q: &Requirement) -> Result<String, String> {
    let values = q.values.clone().unwrap_or_default().join(",");
    match (q.operator, q.values.as_deref().unwrap_or_default()) {
        (Operator::In, [value]) => Ok(format!("{}={value}", q.key)),
        (Operator::In, [_, _, ..]) => Ok(format!("{} in ({values})", q.key)),
        (Operator::NotIn, [_, ..]) => Ok(format!("{} notin ({values})", q.key)),
        (Operator::Exists, []) => Ok(q.key.clone()),
        (Operator::DoesNotExist, []) => Ok(format!("!{}", q.key)),
        _ => Err(format!("the requirement {q:?} has no selector text")),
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
    pub fn as_str(self) -> String {
        format!("{self:?}").to_lowercase()
    }
}

fn default_version() -> String {
    "v1".into()
}

/// A request that the kind suite sends: a step of the admin, or a performed request.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
    pub verb: Verb,
    pub resource: String,
    #[serde(default)]
    pub group: String,
    #[serde(default = "default_version")]
    pub version: String,
    /// Absent or `""`: all namespaces, or a resource that has none.
    #[serde(default)]
    pub namespace: String,
    pub name: Option<String>,
    pub subresource: Option<String>,
    pub body: Option<Value>,
    pub label_selector: Option<String>,
    pub field_selector: Option<String>,
}

/// The cases of one file, in file order, and the files they need.
pub struct PolicySet {
    pub name: String,
    pub policy_file: PathBuf,
    pub schema_file: PathBuf,
    /// Whether the kind suite runs the file (`kind_e2e`, default true).
    pub kind_e2e: bool,
    pub cases: Vec<Case>,
}

impl PolicySet {
    pub fn runnable(&self) -> impl Iterator<Item = (&Case, &Run)> {
        self.cases.iter().filter_map(|c| match &c.status {
            Status::Run(run) => Some((c, run)),
            Status::Pending(_) => None,
        })
    }

    pub fn pending(&self) -> impl Iterator<Item = (&Case, &Pending)> {
        self.cases.iter().filter_map(|c| match &c.status {
            Status::Pending(p) => Some((c, p)),
            Status::Run(_) => None,
        })
    }
}

/// The case files of a directory, sorted by path.
pub fn case_files(dir: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut paths: Vec<PathBuf> = std::fs::read_dir(dir)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|e| e == "yaml"))
        .collect();
    paths.sort();
    Ok(paths)
}

/// Loads the files. Fails on a malformed case, a missing policy or schema file and a repeated id.
pub fn load_files(paths: &[PathBuf]) -> Result<Vec<PolicySet>, String> {
    let mut sets: Vec<PolicySet> = vec![];
    for path in paths {
        let p = path.display();
        let text = std::fs::read_to_string(path).map_err(|e| format!("{p}: {e}"))?;
        let file: CaseFile = serde_saphyr::from_str(&text).map_err(|e| format!("{p}: {e}"))?;
        let policy_file = path.with_extension("cedar");
        let schema_file = path.parent().unwrap_or(Path::new(".")).join(&file.schema);
        for (kind, f) in [("policy", &policy_file), ("schema", &schema_file)] {
            if !f.is_file() {
                return Err(format!("{p}: no {kind} file {}", f.display()));
            }
        }
        sets.push(PolicySet {
            name: path.file_stem().unwrap().to_string_lossy().into_owned(),
            policy_file,
            schema_file,
            kind_e2e: file.kind_e2e,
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
        return Err(format!("duplicate case ids: {dup:?}"));
    }
    Ok(sets)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(yaml: &str) -> Result<Run, String> {
        serde_saphyr::from_str(yaml).map_err(|e| e.to_string())
    }

    const ALLOW: &str = "cel: {allow: {}}\ncedar: {allow: {}}\n";

    #[test]
    fn the_case_files_are_valid() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../testfiles");
        let sets = load_files(&case_files(&dir).unwrap()).unwrap();
        let count = |name: &str| {
            let set = sets.iter().find(|s| s.name == name).unwrap();
            (
                set.cases.len(),
                set.runnable().count(),
                set.pending().count(),
            )
        };
        // (cases, cases that run, pending cases)
        assert_eq!(count("simple"), (37, 35, 2));
        assert_eq!(count("conditional"), (10, 10, 0));
        assert_eq!(count("demo"), (15, 15, 0));
        assert_eq!(count("rbac"), (14, 12, 2));
        assert_eq!(count("subresource"), (4, 1, 3));
        assert_eq!(sets.len(), 5);
    }

    #[test]
    fn a_request_builds_its_spec_and_step() {
        let r = run(&format!(
            "request: {{user: u, groups: [g], verb: list, resource: secrets, \
             field_selector: [{{key: type, operator: In, values: [Opaque]}}], \
             label_selector: [{{key: a, operator: NotIn, values: [x, y]}}, {{key: b, operator: Exists}}]}}\n\
             perform: {{outcome: allowed}}\n{ALLOW}"
        ))
        .unwrap();
        let spec = r.request.spec();
        let attrs = spec.resource_attributes.unwrap();
        assert_eq!(spec.user.as_deref(), Some("u"));
        assert_eq!(spec.groups, Some(vec!["g".to_string()]));
        // no namespace: all namespaces
        assert_eq!(attrs.namespace.as_deref(), Some(""));
        assert_eq!(attrs.group.as_deref(), Some(""));
        assert_eq!(attrs.version.as_deref(), Some("v1"));
        assert_eq!(attrs.verb.as_deref(), Some("list"));
        let req = attrs.field_selector.unwrap().requirements.unwrap();
        assert_eq!(
            (req[0].key.as_str(), req[0].operator.as_str()),
            ("type", "In")
        );
        let step = &r.perform.as_ref().unwrap().request_step;
        assert_eq!(step.namespace, "");
        assert_eq!(step.field_selector.as_deref(), Some("type=Opaque"));
        assert_eq!(step.label_selector.as_deref(), Some("a notin (x,y),b"));

        let r = run(&format!(
            "request: {{user: u, verb: get, resource: pods, namespace: n}}\n\
             perform: {{outcome: allowed}}\n{ALLOW}"
        ))
        .unwrap();
        let attrs = r.request.spec().resource_attributes.unwrap();
        assert_eq!(attrs.namespace.as_deref(), Some("n"));
        assert_eq!(r.perform.unwrap().request_step.namespace, "n");
    }

    #[test]
    fn a_non_resource_request_has_a_path() {
        let r = run(&format!(
            "request: {{user: u, verb: get, path: /metrics}}\n{ALLOW}"
        ))
        .unwrap();
        let attrs = r.request.spec().non_resource_attributes.unwrap();
        assert_eq!(attrs.path.as_deref(), Some("/metrics"));
        assert!(run(&format!(
            "request: {{user: u, verb: get, path: /m, namespace: n}}\n{ALLOW}"
        ))
        .is_err());
        assert!(run(&format!("request: {{user: u, verb: get}}\n{ALLOW}")).is_err());
    }

    #[test]
    fn only_a_sendable_request_is_performed() {
        let perform = "perform: {outcome: allowed}\n";
        assert!(run(&format!(
            "request: {{user: u, verb: '*', resource: pods}}\n{perform}{ALLOW}"
        ))
        .is_err());
        assert!(run(&format!(
            "request: {{user: u, verb: get, path: /m}}\n{perform}{ALLOW}"
        ))
        .is_err());
        assert!(run(&format!(
            "request: {{user: u, verb: '*', resource: pods}}\n{ALLOW}"
        ))
        .is_ok());
    }

    #[test]
    fn an_unconditional_decision_is_the_same_for_both_types() {
        let request = "request: {user: u, verb: get, resource: pods}\n";
        assert!(run(&format!(
            "{request}cel: {{allow: {{}}}}\ncedar: {{deny: {{}}}}\n"
        ))
        .is_err());
        assert!(run(&format!("{request}cel: {{allow: {{}}}}\n")).is_err());
        assert!(run(&format!(
            "{request}cel: {{conditional: []}}\ncedar: {{conditional: []}}\n"
        ))
        .is_err());
    }

    #[test]
    fn a_stated_reason_is_not_empty() {
        let request = "request: {user: u, verb: get, resource: pods}\n";
        let decisions = |reason: &str| {
            format!("{request}cel: {{no_opinion: {{reason: {reason}}}}}\ncedar: {{no_opinion: {{reason: {reason}}}}}\n")
        };
        assert!(run(&decisions("why")).is_ok());
        assert!(run(&decisions("''")).is_err());
    }

    #[test]
    fn an_unknown_operator_fails_to_load_and_the_verb_is_sent_as_written() {
        let r = run(&format!(
            "request: {{user: u, verb: gett, resource: pods}}\n{ALLOW}"
        ))
        .unwrap();
        let attrs = r.request.spec().resource_attributes.unwrap();
        assert_eq!(attrs.verb.as_deref(), Some("gett"));
        assert!(run(&format!(
            "request: {{user: u, verb: get, resource: pods, label_selector: [{{key: a, operator: Equals, values: [x]}}]}}\n{ALLOW}"
        ))
        .is_err());
        let r = run(&format!(
            "request: {{user: u, verb: constrainedimpersonate, resource: users}}\n{ALLOW}"
        ))
        .unwrap();
        let attrs = r.request.spec().resource_attributes.unwrap();
        assert_eq!(attrs.verb.as_deref(), Some("constrainedimpersonate"));
        let r = run(&format!(
            "request: {{user: u, verb: '*', resource: pods}}\n{ALLOW}"
        ))
        .unwrap();
        assert_eq!(
            r.request
                .spec()
                .resource_attributes
                .unwrap()
                .verb
                .as_deref(),
            Some("*")
        );
    }

    #[test]
    fn a_pending_case_needs_a_reason() {
        let case = |status: &str| {
            serde_saphyr::from_str::<Case>(&format!(
                "id: a\ntitle: t\nstatus:\n  pending:\n{status}    run:\n      request: {{user: u, verb: get, resource: pods}}\n      cel: {{allow: {{}}}}\n      cedar: {{allow: {{}}}}\n"
            ))
        };
        assert!(case("    reason: why\n").is_ok());
        assert!(case("    reason: ''\n").is_err());
        assert!(case("").is_err());
    }
}
