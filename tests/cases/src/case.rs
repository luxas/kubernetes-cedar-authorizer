//! The case files in `tests/testfiles`, read by both test suites (the format is in `tests/testfiles/README.md`).
//!
//! A file `<name>.yaml` names its schema and lists cases; it runs against the policy set `<name>.cedar` beside it.
//! Every case has a `request`, from which its SubjectAccessReview is built, and the decision of the webhook for each
//! response type (`cel` and `cedar`). With `perform`, the kind suite also sends the request itself as the user, once
//! for each sub-case, with the sub-case's body.
//!
//! The integration suite posts the SubjectAccessReview of every case to the webhook, once for each response
//! type. The kind suite runs the files whose schema is the one of the cluster: it posts the SubjectAccessReview to
//! the API server, and for a case with `perform` sends the request too, once for each sub-case.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

use k8s_openapi::api::authorization::v1::{
    FieldSelectorAttributes, LabelSelectorAttributes, NonResourceAttributes, ResourceAttributes,
    SubjectAccessReviewSpec,
};
use k8s_openapi::apimachinery::pkg::apis::meta::v1::{
    FieldSelectorRequirement, LabelSelectorRequirement,
};
use serde::de::{DeserializeOwned, Error as _};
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

/// What a case runs and expects. `load_files` checks it (`Run::check`).
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Run {
    pub request: Request,
    /// Kind only: the sub-cases that send the request itself as the user, each with its own body, and what each
    /// gets. Empty or absent: the request is not sent.
    #[serde(default)]
    pub perform: Vec<Perform>,
    /// The decision with `AUTHORIZATION_RESPONSE_TYPE=cel`.
    pub cel: Decision,
    /// The decision with `AUTHORIZATION_RESPONSE_TYPE=cedar`, the default. Equal to `cel` unless both are
    /// conditional.
    pub cedar: Decision,
    /// Kind only, a deviation: the decision the API server gives when it differs from the webhook's, because an
    /// authorizer behind the webhook (RBAC) decides.
    pub on_kind: Option<Decision>,
}

impl Run {
    /// Fails unless an unconditional decision is the same for both response types, the request is valid, and a
    /// performed request can be sent.
    fn check(&self) -> Result<(), String> {
        if !(self.cel.is_conditional() && self.cedar.is_conditional()) && self.cel != self.cedar {
            return Err("an unconditional decision is the same for cel and cedar".into());
        }
        self.request.check()?;
        for p in &self.perform {
            self.request.step(p)?;
        }
        Ok(())
    }
}

/// A sub-case: the request sent with a body, what it really gets, and the steps of the admin around it.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Perform {
    /// A short name of the sub-case for the report.
    pub name: Option<String>,
    /// The body of a create, update or patch. The SubjectAccessReview has none, so only the request carries it.
    pub body: Option<Value>,
    pub outcome: Outcome,
    /// The exact message of the answer, where the case states it.
    pub message: Option<String>,
    pub expect_items: Option<Vec<String>>,
    /// Steps of the admin before the request and after it (always).
    #[serde(default)]
    pub setup: Vec<Step>,
    #[serde(default)]
    pub cleanup: Vec<Step>,
}

/// The real outcome of a request: 2xx or 403.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Outcome {
    Allowed,
    Forbidden,
}

/// A request of a user, with the fields of the SubjectAccessReview.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub user: String,
    #[serde(default)]
    pub groups: Vec<String>,
    pub uid: Option<String>,
    /// The extra values of the user, by key.
    #[serde(default)]
    pub extra: BTreeMap<String, Vec<String>>,
    /// As the SubjectAccessReview states it, for example `get` or `*`.
    pub verb: String,
    /// `resource: {...}` or `non_resource: {...}`.
    #[serde(flatten)]
    pub attributes: Attributes,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Attributes {
    Resource(Box<ResourceRequest>),
    NonResource(NonResourceRequest),
}

/// The resource attributes of the SubjectAccessReview.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResourceRequest {
    /// Absent: the core group.
    #[serde(default)]
    pub group: String,
    pub version: String,
    pub resource: String,
    /// Absent or `""`: all namespaces, as in the SubjectAccessReview.
    #[serde(default)]
    pub namespace: String,
    pub name: Option<String>,
    pub subresource: Option<String>,
    #[serde(default, deserialize_with = "requirements")]
    pub label_selector: Option<Vec<LabelSelectorRequirement>>,
    #[serde(default, deserialize_with = "requirements")]
    pub field_selector: Option<Vec<FieldSelectorRequirement>>,
}

/// Selector requirements of `k8s-openapi`, which ignores unknown keys: here a key other than `key`, `operator`
/// and `values` (such as `value`) fails.
fn requirements<'de, D: Deserializer<'de>, T: DeserializeOwned>(
    d: D,
) -> Result<Option<Vec<T>>, D::Error> {
    let Some(reqs) = Option::<Vec<serde_json::Map<String, Value>>>::deserialize(d)? else {
        return Ok(None);
    };
    reqs.into_iter()
        .map(|req| {
            if let Some(k) = req
                .keys()
                .find(|k| !["key", "operator", "values"].contains(&k.as_str()))
            {
                return Err(D::Error::custom(format!(
                    "unknown field `{k}` in a selector requirement"
                )));
            }
            serde_json::from_value(Value::Object(req)).map_err(D::Error::custom)
        })
        .collect::<Result<Vec<T>, _>>()
        .map(Some)
}

/// The non-resource attributes of the SubjectAccessReview.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NonResourceRequest {
    pub path: String,
}

/// The operators of a label or field selector requirement.
const OPERATORS: [&str; 4] = ["In", "NotIn", "Exists", "DoesNotExist"];

impl Request {
    /// Fails on a selector requirement with an unknown operator.
    fn check(&self) -> Result<(), String> {
        let Attributes::Resource(r) = &self.attributes else {
            return Ok(());
        };
        let label = r.label_selector.iter().flatten().map(|q| &q.operator);
        let field = r.field_selector.iter().flatten().map(|q| &q.operator);
        match label
            .chain(field)
            .find(|o| !OPERATORS.contains(&o.as_str()))
        {
            Some(o) => Err(format!("the unknown selector operator {o:?}")),
            None => Ok(()),
        }
    }

    /// The SubjectAccessReview spec of the request.
    pub fn spec(&self) -> SubjectAccessReviewSpec {
        let (resource_attributes, non_resource_attributes) =
            match &self.attributes {
                Attributes::Resource(r) => (
                    Some(ResourceAttributes {
                        group: Some(r.group.clone()),
                        name: r.name.clone(),
                        namespace: Some(r.namespace.clone()),
                        resource: Some(r.resource.clone()),
                        subresource: r.subresource.clone(),
                        verb: Some(self.verb.clone()),
                        version: Some(r.version.clone()),
                        label_selector: r.label_selector.clone().map(|reqs| {
                            LabelSelectorAttributes {
                                raw_selector: None,
                                requirements: Some(reqs),
                            }
                        }),
                        field_selector: r.field_selector.clone().map(|reqs| {
                            FieldSelectorAttributes {
                                raw_selector: None,
                                requirements: Some(reqs),
                            }
                        }),
                    }),
                    None,
                ),
                Attributes::NonResource(n) => (
                    None,
                    Some(NonResourceAttributes {
                        path: Some(n.path.clone()),
                        verb: Some(self.verb.clone()),
                    }),
                ),
            };
        SubjectAccessReviewSpec {
            user: Some(self.user.clone()),
            groups: Some(self.groups.clone()).filter(|g| !g.is_empty()),
            uid: self.uid.clone(),
            extra: Some(self.extra.clone()).filter(|e| !e.is_empty()),
            resource_attributes,
            non_resource_attributes,
        }
    }

    /// The request with the body of the sub-case, as a step that the kind suite sends. Fails for what it cannot
    /// send.
    pub fn step(&self, perform: &Perform) -> Result<Step, String> {
        let Attributes::Resource(r) = &self.attributes else {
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
        let label = r
            .label_selector
            .as_ref()
            .map(|reqs| selector(reqs.iter().map(|q| (&q.key, &q.operator, &q.values))));
        let field = r
            .field_selector
            .as_ref()
            .map(|reqs| selector(reqs.iter().map(|q| (&q.key, &q.operator, &q.values))));
        Ok(Step {
            verb,
            resource: r.resource.clone(),
            group: r.group.clone(),
            version: r.version.clone(),
            namespace: r.namespace.clone(),
            name: r.name.clone(),
            subresource: r.subresource.clone(),
            body: perform.body.clone(),
            label_selector: label.transpose()?,
            field_selector: field.transpose()?,
        })
    }
}

/// The selector text of the requirements (key, operator, values), joined with commas.
fn selector<'a>(
    reqs: impl Iterator<Item = (&'a String, &'a String, &'a Option<Vec<String>>)>,
) -> Result<String, String> {
    reqs.map(|(key, operator, values)| selector_text(key, operator, values))
        .collect::<Result<Vec<_>, _>>()
        .map(|parts| parts.join(","))
}

/// The selector text that the API server turns into the requirement. `key=value` is read as `In` with one value.
fn selector_text(
    key: &str,
    operator: &str,
    values: &Option<Vec<String>>,
) -> Result<String, String> {
    let values = values.as_deref().unwrap_or_default();
    let joined = values.join(",");
    match (operator, values) {
        ("In", [value]) => Ok(format!("{key}={value}")),
        ("In", [_, _, ..]) => Ok(format!("{key} in ({joined})")),
        ("NotIn", [_, ..]) => Ok(format!("{key} notin ({joined})")),
        ("Exists", []) => Ok(key.to_string()),
        ("DoesNotExist", []) => Ok(format!("!{key}")),
        _ => Err(format!(
            "the requirement {key} {operator} {values:?} has no selector text"
        )),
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

/// A request that the kind suite sends: a step of the admin, or a performed request.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
    pub verb: Verb,
    pub resource: String,
    #[serde(default)]
    pub group: String,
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

/// Loads the files. Fails on a malformed case (`Run::check`), a missing policy or schema file and a repeated id.
pub fn load_files(paths: &[PathBuf]) -> Result<Vec<PolicySet>, String> {
    let mut sets: Vec<PolicySet> = vec![];
    for path in paths {
        let p = path.display();
        let text = std::fs::read_to_string(path).map_err(|e| format!("{p}: {e}"))?;
        let file: CaseFile = serde_saphyr::from_str(&text).map_err(|e| format!("{p}: {e}"))?;
        for c in &file.cases {
            let run = match &c.status {
                Status::Run(run) => run,
                Status::Pending(p) => &p.run,
            };
            run.check()
                .map_err(|e| format!("{p}: case {}: {e}", c.id))?;
        }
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

    /// A run as `load_files` reads it: deserialized and checked.
    fn run(yaml: &str) -> Result<Run, String> {
        let run: Run = serde_saphyr::from_str(yaml).map_err(|e| e.to_string())?;
        run.check()?;
        Ok(run)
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
        assert_eq!(count("simple"), (44, 35, 9));
        assert_eq!(count("conditional"), (8, 8, 0));
        assert_eq!(count("demo"), (12, 12, 0));
        assert_eq!(count("rbac"), (15, 14, 1));
        assert_eq!(count("subresource"), (4, 2, 2));
        assert_eq!(sets.len(), 5);
    }

    #[test]
    fn a_malformed_case_fails_to_load() {
        let dir = std::env::temp_dir().join(format!("testcases-load-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.cedar"), "").unwrap();
        std::fs::write(dir.join("s.cedarschema"), "").unwrap();
        let load = |status: &str| {
            let text =
                format!("schema: s.cedarschema\ncases:\n- id: c\n  title: t\n  status:\n{status}");
            std::fs::write(dir.join("a.yaml"), text).unwrap();
            load_files(&[dir.join("a.yaml")]).map(|_| ())
        };
        let request = "request: {user: u, verb: get, resource: {version: v1, resource: pods}}";
        assert_eq!(
            load(&format!(
                "    run:\n      {request}\n      cel: {{allow: {{}}}}\n      cedar: {{allow: {{}}}}\n"
            )),
            Ok(())
        );
        let malformed = |indent: &str| {
            format!(
                "{indent}{request}\n{indent}cel: {{allow: {{}}}}\n{indent}cedar: {{deny: {{}}}}\n"
            )
        };
        let err = load(&format!("    run:\n{}", malformed("      "))).unwrap_err();
        assert!(
            err.ends_with("case c: an unconditional decision is the same for cel and cedar"),
            "{err}"
        );
        // a pending case is checked too
        let pending = format!(
            "    pending:\n      reason: why\n      run:\n{}",
            malformed("        ")
        );
        let err = load(&pending).unwrap_err();
        assert!(err.ends_with("the same for cel and cedar"), "{err}");
        // a performed request that the kind suite cannot send
        let err = load(
            "    run:\n      request: {user: u, verb: '*', resource: {version: v1, resource: pods}}\n      \
             perform: [{outcome: allowed}]\n      cel: {allow: {}}\n      cedar: {allow: {}}\n",
        )
        .unwrap_err();
        assert!(
            err.ends_with("case c: the verb \"*\" cannot be performed"),
            "{err}"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_request_builds_its_spec_and_step() {
        let r = run(&format!(
            "request: {{user: u, groups: [g], verb: list, resource: {{version: v1, resource: secrets, \
             field_selector: [{{key: type, operator: In, values: [Opaque]}}], \
             label_selector: [{{key: a, operator: NotIn, values: [x, z]}}, {{key: b, operator: Exists}}]}}}}\n\
             perform: [{{outcome: allowed}}]\n{ALLOW}"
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
        let step = r.request.step(&r.perform[0]).unwrap();
        assert_eq!(step.namespace, "");
        assert_eq!(step.field_selector.as_deref(), Some("type=Opaque"));
        assert_eq!(step.label_selector.as_deref(), Some("a notin (x,z),b"));

        let r = run(&format!(
            "request: {{user: u, verb: get, resource: {{group: apps, version: v1beta1, resource: deployments, \
             namespace: ns}}}}\nperform: [{{outcome: allowed}}]\n{ALLOW}"
        ))
        .unwrap();
        let attrs = r.request.spec().resource_attributes.unwrap();
        assert_eq!(attrs.namespace.as_deref(), Some("ns"));
        assert_eq!(attrs.group.as_deref(), Some("apps"));
        assert_eq!(attrs.version.as_deref(), Some("v1beta1"));
        let step = r.request.step(&r.perform[0]).unwrap();
        assert_eq!(
            (step.namespace.as_str(), step.version.as_str()),
            ("ns", "v1beta1")
        );
    }

    #[test]
    fn each_sub_case_sends_its_own_body() {
        let r = run(&format!(
            "request: {{user: u, verb: create, resource: {{version: v1, resource: secrets, namespace: ns}}}}\n\
             perform:\n\
             - {{name: a, body: {{type: A}}, outcome: allowed, cleanup: [{{verb: delete, version: v1, resource: secrets}}]}}\n\
             - {{body: {{type: B}}, outcome: forbidden, message: no}}\n{ALLOW}"
        ))
        .unwrap();
        assert_eq!(r.perform.len(), 2);
        let (a, b) = (&r.perform[0], &r.perform[1]);
        assert_eq!((a.name.as_deref(), b.name.as_deref()), (Some("a"), None));
        assert_eq!(
            (a.outcome, b.outcome),
            (Outcome::Allowed, Outcome::Forbidden)
        );
        assert_eq!((a.cleanup.len(), b.cleanup.len()), (1, 0));
        let body = |p: &Perform| r.request.step(p).unwrap().body.unwrap()["type"].clone();
        assert_eq!((body(a), body(b)), ("A".into(), "B".into()));
        // the SubjectAccessReview has no body
        assert!(run(&format!(
            "request: {{user: u, verb: create, resource: {{version: v1, resource: secrets, body: {{type: A}}}}}}\n{ALLOW}"
        ))
        .is_err());
        let r = run(&format!(
            "request: {{user: u, verb: '*', resource: {{version: v1, resource: pods}}}}\nperform: []\n{ALLOW}"
        ))
        .unwrap();
        assert!(r.perform.is_empty());
    }

    #[test]
    fn a_resource_request_and_a_step_state_their_version() {
        assert!(run(&format!(
            "request: {{user: u, verb: get, resource: {{resource: pods}}}}\n{ALLOW}"
        ))
        .is_err());
        let step = |s: &str| serde_saphyr::from_str::<Step>(s).map(|_| ());
        assert!(step("{verb: get, version: v1, resource: pods}").is_ok());
        assert!(step("{verb: get, resource: pods}").is_err());
    }

    #[test]
    fn a_non_resource_request_has_a_path() {
        let r = run(&format!(
            "request: {{user: u, verb: get, non_resource: {{path: /metrics}}}}\n{ALLOW}"
        ))
        .unwrap();
        let spec = r.request.spec();
        assert!(spec.resource_attributes.is_none());
        let attrs = spec.non_resource_attributes.unwrap();
        assert_eq!(attrs.path.as_deref(), Some("/metrics"));
        assert_eq!(attrs.verb.as_deref(), Some("get"));
        assert!(run(&format!(
            "request: {{user: u, verb: get, non_resource: {{path: /m, namespace: n}}}}\n{ALLOW}"
        ))
        .is_err());
        assert!(run(&format!("request: {{user: u, verb: get}}\n{ALLOW}")).is_err());
        assert!(run(&format!(
            "request: {{user: u, verb: get, non_resource: {{path: /m}}, \
             resource: {{version: v1, resource: pods}}}}\n{ALLOW}"
        ))
        .is_err());
    }

    #[test]
    fn only_a_sendable_request_is_performed() {
        let perform = "perform: [{outcome: allowed}]\n";
        assert!(run(&format!(
            "request: {{user: u, verb: '*', resource: {{version: v1, resource: pods}}}}\n{perform}{ALLOW}"
        ))
        .is_err());
        assert!(run(&format!(
            "request: {{user: u, verb: get, non_resource: {{path: /m}}}}\n{perform}{ALLOW}"
        ))
        .is_err());
        assert!(run(&format!(
            "request: {{user: u, verb: list, resource: {{version: v1, resource: pods, \
             label_selector: [{{key: a, operator: In}}]}}}}\n{perform}{ALLOW}"
        ))
        .is_err());
        assert!(run(&format!(
            "request: {{user: u, verb: '*', resource: {{version: v1, resource: pods}}}}\n{ALLOW}"
        ))
        .is_ok());
    }

    #[test]
    fn an_unconditional_decision_is_the_same_for_both_types() {
        let request = "request: {user: u, verb: get, resource: {version: v1, resource: pods}}\n";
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
        let request = "request: {user: u, verb: get, resource: {version: v1, resource: pods}}\n";
        let decisions = |reason: &str| {
            format!("{request}cel: {{no_opinion: {{reason: {reason}}}}}\ncedar: {{no_opinion: {{reason: {reason}}}}}\n")
        };
        assert!(run(&decisions("why")).is_ok());
        assert!(run(&decisions("''")).is_err());
    }

    #[test]
    fn an_unknown_operator_fails_to_load_and_the_verb_is_sent_as_written() {
        let r = run(&format!(
            "request: {{user: u, verb: gett, resource: {{version: v1, resource: pods}}}}\n{ALLOW}"
        ))
        .unwrap();
        let attrs = r.request.spec().resource_attributes.unwrap();
        assert_eq!(attrs.verb.as_deref(), Some("gett"));
        for selector in ["label_selector", "field_selector"] {
            let request = |operator: &str| {
                format!(
                    "request: {{user: u, verb: get, resource: {{version: v1, resource: pods, \
                     {selector}: [{{key: a, operator: {operator}, values: [x]}}]}}}}\n{ALLOW}"
                )
            };
            assert!(run(&request("In")).is_ok());
            assert_eq!(
                run(&request("Equals")).unwrap_err(),
                "the unknown selector operator \"Equals\""
            );
        }
        let r = run(&format!(
            "request: {{user: u, verb: constrainedimpersonate, resource: {{version: v1, resource: users}}}}\n{ALLOW}"
        ))
        .unwrap();
        let attrs = r.request.spec().resource_attributes.unwrap();
        assert_eq!(attrs.verb.as_deref(), Some("constrainedimpersonate"));
        let r = run(&format!(
            "request: {{user: u, verb: '*', resource: {{version: v1, resource: pods}}}}\n{ALLOW}"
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
    fn the_uid_and_the_extra_values_are_sent() {
        let r = run(&format!(
            "request: {{user: u, uid: u-1, extra: {{example.org/a: [x, y]}}, verb: get, \
             resource: {{version: v1, resource: pods}}}}\n{ALLOW}"
        ))
        .unwrap();
        let spec = r.request.spec();
        assert_eq!(spec.uid.as_deref(), Some("u-1"));
        let extra = spec.extra.unwrap();
        assert_eq!(extra.len(), 1);
        assert_eq!(extra["example.org/a"], ["x", "y"]);
        // none stated: none sent
        let r = run(&format!(
            "request: {{user: u, verb: get, resource: {{version: v1, resource: pods}}}}\n{ALLOW}"
        ))
        .unwrap();
        let spec = r.request.spec();
        assert_eq!((spec.uid, spec.extra), (None, None));
    }

    #[test]
    fn an_unknown_key_in_a_selector_requirement_fails() {
        for selector in ["label_selector", "field_selector"] {
            let request = |req: &str| {
                format!(
                    "request: {{user: u, verb: list, resource: {{version: v1, resource: pods, \
                     {selector}: [{req}]}}}}\n{ALLOW}"
                )
            };
            let r = run(&request("{key: a, operator: In, values: [x]}")).unwrap();
            let attrs = r.request.spec().resource_attributes.unwrap();
            let values = match selector {
                "label_selector" => attrs.label_selector.unwrap().requirements.unwrap()[0]
                    .values
                    .clone(),
                _ => attrs.field_selector.unwrap().requirements.unwrap()[0]
                    .values
                    .clone(),
            };
            assert_eq!(values, Some(vec!["x".to_string()]));
            let err = run(&request("{key: a, operator: In, value: [x]}")).unwrap_err();
            assert!(err.contains("unknown field `value`"), "{err}");
        }
    }

    #[test]
    fn an_http_error_is_a_decision_of_its_own() {
        let request = "request: {user: u, verb: gett, resource: {version: v1, resource: pods}}\n";
        let r = run(&format!(
            "{request}cel: {{http_error: 'verb gett is not supported'}}\n\
             cedar: {{http_error: 'verb gett is not supported'}}\n"
        ))
        .unwrap();
        assert_eq!(
            r.cel,
            Decision::HttpError("verb gett is not supported".into())
        );
        assert!(!r.cel.is_conditional());
        assert!(run(&format!(
            "{request}cel: {{http_error: a}}\ncedar: {{http_error: b}}\n"
        ))
        .is_err());
    }

    #[test]
    fn a_pending_case_needs_a_reason() {
        let case = |status: &str| {
            serde_saphyr::from_str::<Case>(&format!(
                "id: a\ntitle: t\nstatus:\n  pending:\n{status}    run:\n      request: {{user: u, verb: get, resource: {{version: v1, resource: pods}}}}\n      cel: {{allow: {{}}}}\n      cedar: {{allow: {{}}}}\n"
            ))
        };
        assert!(case("    reason: why\n").is_ok());
        assert!(case("    reason: ''\n").is_err());
        assert!(case("").is_err());
    }
}
