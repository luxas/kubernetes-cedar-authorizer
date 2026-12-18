//! The case files in `tests/testfiles`, read by both test suites (the format is in `tests/testfiles/README.md`).
//!
//! A file `<name>.yaml` names its schema and lists cases; it runs against the policy set `<name>.cedar` beside it.
//! Every case has a `request`, from which its SubjectAccessReview is built, and the decision of the webhook for each
//! response type (`cedar`, and `cel`, which defaults to `cedar`). With `allowed` and `denied`, the kind suite also
//! sends the request itself as the user, once with each body.
//!
//! The integration suite posts the SubjectAccessReview of every case to the webhook, once for each response
//! type. The kind suite runs the files whose schema is the one of the cluster: it posts the SubjectAccessReview to
//! the API server, and for a case with bodies sends the request too, once with each body.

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
    /// Why the kind suite does not run the file; absent: it runs. Never empty.
    #[serde(default, deserialize_with = "some_non_empty")]
    kind_e2e_skipped: Option<String>,
    cases: Vec<Case>,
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

fn some_non_empty<'de, D: Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    non_empty(d).map(Some)
}

/// What a case runs and expects, in the order of the file: the request, what it must get, and the bodies it is
/// sent with. `load_files` checks it (`Run::check`).
#[derive(Clone, Debug, Deserialize)]
#[serde(from = "RunFields")]
pub struct Run {
    pub request: Request,
    /// The decision with `AUTHORIZATION_RESPONSE_TYPE=cedar`, the default.
    pub cedar: Decision,
    /// The decision with `AUTHORIZATION_RESPONSE_TYPE=cel`: absent or null in the file, the one of `cedar`. It
    /// differs from `cedar` only when both are conditional.
    pub cel: Decision,
    /// Kind only, a deviation: the decision the API server gives when it differs from the webhook's, because an
    /// authorizer behind the webhook (RBAC) decides.
    pub on_kind: Option<Decision>,
    /// Kind only: the bodies with which the request, sent as the user, is allowed (2xx).
    pub allowed: Vec<Perform>,
    /// Kind only: the bodies with which the request, sent as the user, is denied (403).
    pub denied: Vec<Perform>,
    /// Why the case has no body, so that only its SubjectAccessReview runs on kind. In a file that runs on kind a
    /// case has bodies or this, never both (`load_files`).
    pub sar_only: Option<SarOnly>,
}

/// Why a case of a file that runs on kind has no body: one of these phrases.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
pub enum SarOnly {
    /// A wildcard (verb, group, version or resource `*`) cannot be sent as a request.
    #[serde(rename = "a wildcard request")]
    Wildcard,
    /// The kind suite performs get (of a named object), list, watch, create, update, patch and delete, and of a
    /// subresource only create.
    #[serde(rename = "a verb the kind suite cannot perform")]
    Verb,
    /// The API server answers the request itself with an error that is not about authorization.
    #[serde(rename = "a request the API server rejects")]
    Rejected,
    /// The request needs a namespace other than e2e-ns, which the harness cannot create and delete.
    #[serde(rename = "a namespace the harness cannot create and delete")]
    Namespace,
}

/// The fields of a run as the file has them.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RunFields {
    request: Request,
    cedar: Decision,
    #[serde(default)]
    cel: Option<Decision>,
    on_kind: Option<Decision>,
    #[serde(default)]
    allowed: Vec<Perform>,
    #[serde(default)]
    denied: Vec<Perform>,
    sar_only: Option<SarOnly>,
}

impl From<RunFields> for Run {
    fn from(f: RunFields) -> Run {
        Run {
            cel: f.cel.unwrap_or_else(|| f.cedar.clone()),
            request: f.request,
            cedar: f.cedar,
            on_kind: f.on_kind,
            allowed: f.allowed,
            denied: f.denied,
            sar_only: f.sar_only,
        }
    }
}

impl Run {
    /// The bodies with what each must get: the allowed ones, then the denied ones.
    pub fn performs(&self) -> impl Iterator<Item = (Outcome, &Perform)> {
        let allowed = self.allowed.iter().map(|p| (Outcome::Allowed, p));
        allowed.chain(self.denied.iter().map(|p| (Outcome::Denied, p)))
    }

    /// Fails unless an unconditional decision is the same for both response types, the request is valid, a
    /// performed request can be sent, every create without a subresource (a setup step or the request) has
    /// `body.metadata.name`, and the bodies agree with the decision (`check_outcomes`).
    fn check(&self) -> Result<(), String> {
        if !(self.cel.is_conditional() && self.cedar.is_conditional()) && self.cel != self.cedar {
            return Err("an unconditional decision is the same for cel and cedar".into());
        }
        self.request.check()?;
        for (_, p) in self.performs() {
            let request = self.request.step(p)?;
            // The kind suite deletes a created object, and finds one left over, by its name.
            for s in p.setup.iter().chain([&request]) {
                let named = s
                    .body
                    .as_ref()
                    .is_some_and(|b| b["metadata"]["name"].is_string());
                if s.verb == Verb::Create && s.subresource.is_none() && !named {
                    return Err(format!(
                        "a create of {} has no body.metadata.name",
                        s.resource
                    ));
                }
            }
        }
        self.check_outcomes()
    }

    /// A case with bodies shows its decision on the API server (`on_kind` where set, else `cedar`): allow with
    /// allowed bodies only, deny, no opinion or an HTTP error with denied bodies only, and a conditional decision
    /// with at least one of each.
    fn check_outcomes(&self) -> Result<(), String> {
        let (allowed, denied) = (!self.allowed.is_empty(), !self.denied.is_empty());
        if !allowed && !denied {
            return Ok(());
        }
        let decision = self.on_kind.as_ref().unwrap_or(&self.cedar);
        let (name, ok) = match decision {
            Decision::Allow(_) => ("allow", allowed && !denied),
            Decision::Conditional(_) => ("a conditional decision", allowed && denied),
            Decision::Deny(_) => ("deny", denied && !allowed),
            Decision::NoOpinion(_) => ("no opinion", denied && !allowed),
            Decision::HttpError(_) => ("an HTTP error", denied && !allowed),
        };
        if ok {
            return Ok(());
        }
        Err(match decision {
            Decision::Allow(_) => format!("{name} needs allowed bodies and no denied ones"),
            Decision::Conditional(_) => format!("{name} needs an allowed and a denied body"),
            _ => format!("{name} needs denied bodies and no allowed ones"),
        })
    }
}

/// A body of a performed request, with the steps of the admin before it. The objects that the steps and the
/// request create are deleted after it by the kind suite.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Perform {
    /// A short name for the report.
    pub name: Option<String>,
    /// Steps of the admin before the request.
    #[serde(default)]
    pub setup: Vec<Step>,
    /// The body of a create, update or patch. The SubjectAccessReview has none, so only the request carries it.
    pub body: Option<Value>,
    /// The exact message of the answer, where the case states it.
    pub message: Option<String>,
    pub expect_items: Option<Vec<String>>,
}

/// The real outcome of a request: 2xx or 403.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Outcome {
    Allowed,
    Denied,
}

/// A request of a user, with the fields of the SubjectAccessReview.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    /// Absent: a user name of the case's own (`random_user`), for a case whose answer does not depend on it.
    #[serde(default = "random_user")]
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

/// A user name of its own: `e2e-` and 16 random hex digits, drawn anew for each case that states no user, in each
/// run. The failure messages of both suites name the user.
pub fn random_user() -> String {
    use std::hash::{BuildHasher, Hasher};
    // each RandomState has keys of its own: random for the process, and then changed for each new state
    let n = std::collections::hash_map::RandomState::new()
        .build_hasher()
        .finish();
    format!("e2e-{n:016x}")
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

    /// The request with the body, as a step that the kind suite sends. Fails for what it cannot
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
        let field = r.field_selector.as_ref().map(|reqs| {
            reqs.iter()
                .map(|q| field_selector_text(&q.key, &q.operator, &q.values))
                .collect::<Result<Vec<_>, _>>()
                .map(|parts| parts.join(","))
        });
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

/// The field selector text of a requirement. A field selector knows only `=` and `!=` (apimachinery
/// fields/selector.go), and a SubjectAccessReview only `In` and `NotIn` with one value, so other requirements
/// cannot be performed.
fn field_selector_text(
    key: &str,
    operator: &str,
    values: &Option<Vec<String>>,
) -> Result<String, String> {
    match (operator, values.as_deref().unwrap_or_default()) {
        ("In", [value]) => Ok(format!("{key}={value}")),
        ("NotIn", [value]) => Ok(format!("{key}!={value}")),
        (_, values) => Err(format!(
            "the field requirement {key} {operator} {values:?} cannot be performed: a field selector has only = and != with one value"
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
    /// Why the kind suite does not run the file (`kind_e2e_skipped`); `None`: it runs.
    pub kind_e2e_skipped: Option<String>,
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
            // a case of a file that runs on kind runs there with a body, or says why it has none
            let bodies = run.performs().next().is_some();
            match (bodies, run.sar_only.is_some()) {
                (true, true) => {
                    return Err(format!("{p}: case {}: bodies and sar_only", c.id));
                }
                (false, false) if file.kind_e2e_skipped.is_none() => {
                    return Err(format!(
                        "{p}: case {}: no body on kind, and no sar_only that says why",
                        c.id
                    ));
                }
                // the file gives its reason once, in kind_e2e_skipped
                (_, true) if file.kind_e2e_skipped.is_some() => {
                    return Err(format!(
                        "{p}: case {}: sar_only in a file with kind_e2e_skipped",
                        c.id
                    ));
                }
                _ => {}
            }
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
            kind_e2e_skipped: file.kind_e2e_skipped,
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
        let cases = sets.iter().flat_map(|s| &s.cases).count();
        let running: usize = sets.iter().map(|s| s.runnable().count()).sum();
        let pending: usize = sets.iter().map(|s| s.pending().count()).sum();
        // (policy sets, cases, cases that run, pending cases)
        assert_eq!((sets.len(), cases, running, pending), (44, 186, 182, 4));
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
                "    run:\n      {request}\n      cel: {{allow: {{}}}}\n      cedar: {{allow: {{}}}}\n      \
                 allowed: [{{}}]\n"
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
             allowed: [{}]\n      cel: {allow: {}}\n      cedar: {allow: {}}\n",
        )
        .unwrap_err();
        assert!(
            err.ends_with("case c: the verb \"*\" cannot be performed"),
            "{err}"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_file_skipped_on_kind_has_a_reason() {
        let dir = std::env::temp_dir().join(format!("testcases-skip-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.cedar"), "").unwrap();
        std::fs::write(dir.join("s.cedarschema"), "").unwrap();
        let load = |top: &str| {
            let text = format!(
                "schema: s.cedarschema\n{top}cases:\n- id: c\n  title: t\n  status:\n    run:\n      \
                 request: {{user: u, verb: get, resource: {{version: v1, resource: pods}}}}\n      \
                 cedar: {{allow: {{}}}}\n      allowed: [{{}}]\n"
            );
            std::fs::write(dir.join("a.yaml"), text).unwrap();
            load_files(&[dir.join("a.yaml")]).map(|mut s| s.remove(0).kind_e2e_skipped)
        };
        assert_eq!(load(""), Ok(None));
        assert_eq!(
            load("kind_e2e_skipped: RBAC decides it first\n"),
            Ok(Some("RBAC decides it first".into()))
        );
        for empty in ["''", "' '"] {
            let err = load(&format!("kind_e2e_skipped: {empty}\n")).unwrap_err();
            assert!(err.contains("an empty string"), "{err}");
        }
        let err = load("kind_e2e: false\n").unwrap_err();
        assert!(err.contains("unknown field"), "{err}");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_case_on_kind_has_a_body_or_says_why_not() {
        let dir = std::env::temp_dir().join(format!("testcases-sar-only-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.cedar"), "").unwrap();
        std::fs::write(dir.join("s.cedarschema"), "").unwrap();
        let load = |top: &str, run: &str| {
            let text = format!(
                "schema: s.cedarschema\n{top}cases:\n- id: c\n  title: t\n  status:\n    run:\n      \
                 request: {{user: u, verb: get, resource: {{version: v1, resource: pods, name: p}}}}\n      \
                 cedar: {{allow: {{}}}}\n{run}"
            );
            std::fs::write(dir.join("a.yaml"), text).unwrap();
            load_files(&[dir.join("a.yaml")]).map(|mut s| match &s.remove(0).cases[0].status {
                Status::Run(r) => r.sar_only,
                Status::Pending(p) => p.run.sar_only,
            })
        };
        let body = "      allowed: [{}]\n";
        let wildcard = "      sar_only: a wildcard request\n";
        assert_eq!(load("", body), Ok(None));
        assert_eq!(load("", wildcard), Ok(Some(SarOnly::Wildcard)));
        for (phrase, want) in [
            ("a verb the kind suite cannot perform", SarOnly::Verb),
            ("a request the API server rejects", SarOnly::Rejected),
            (
                "a namespace the harness cannot create and delete",
                SarOnly::Namespace,
            ),
        ] {
            assert_eq!(
                load("", &format!("      sar_only: {phrase}\n")),
                Ok(Some(want))
            );
        }
        let err = load("", "").unwrap_err();
        assert!(
            err.ends_with("case c: no body on kind, and no sar_only that says why"),
            "{err}"
        );
        let err = load("", &format!("{body}{wildcard}")).unwrap_err();
        assert!(err.ends_with("case c: bodies and sar_only"), "{err}");
        let err = load("", "      sar_only: some other reason\n").unwrap_err();
        assert!(err.contains("unknown variant"), "{err}");
        // a file that does not run on kind needs neither, and has no sar_only
        assert_eq!(load("kind_e2e_skipped: RBAC decides it\n", ""), Ok(None));
        let err = load("kind_e2e_skipped: RBAC decides it\n", wildcard).unwrap_err();
        assert!(
            err.ends_with("case c: sar_only in a file with kind_e2e_skipped"),
            "{err}"
        );
        // a pending case is checked too
        let pending = |run: &str| {
            let text = format!(
                "schema: s.cedarschema\ncases:\n- id: c\n  title: t\n  status:\n    pending:\n      reason: why\n      \
                 run:\n        request: {{user: u, verb: get, resource: {{version: v1, resource: pods, name: p}}}}\n        \
                 cedar: {{allow: {{}}}}\n{run}"
            );
            std::fs::write(dir.join("a.yaml"), text).unwrap();
            load_files(&[dir.join("a.yaml")]).map(|mut s| match &s.remove(0).cases[0].status {
                Status::Pending(p) => p.run.sar_only,
                Status::Run(_) => panic!("pending"),
            })
        };
        let err = pending("").unwrap_err();
        assert!(
            err.ends_with("case c: no body on kind, and no sar_only that says why"),
            "{err}"
        );
        assert_eq!(
            pending("        sar_only: a wildcard request\n"),
            Ok(Some(SarOnly::Wildcard))
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A field selector knows only `key=value` and `key!=value`: NotIn with one value is sent as `!=`, and a
    /// requirement with several values, or another operator, cannot be performed (load error).
    #[test]
    fn a_field_selector_is_sent_with_equals_and_not_equals() {
        let request = |reqs: &str| {
            format!(
                "request: {{user: u, verb: watch, resource: {{version: v1, resource: pods, field_selector: [{reqs}]}}}}\n"
            )
        };
        let one = request(
            "{key: spec.nodeName, operator: In, values: [node-2]}, \
             {key: metadata.namespace, operator: NotIn, values: [supersecret]}",
        );
        let r = run(&format!(
            "{one}denied: [{{}}]\ncedar: {{no_opinion: {{}}}}\n"
        ))
        .unwrap();
        let step = r.request.step(&r.denied[0]).unwrap();
        assert_eq!(
            step.field_selector.as_deref(),
            Some("spec.nodeName=node-2,metadata.namespace!=supersecret")
        );
        for reqs in [
            "{key: spec.nodeName, operator: In, values: [a, b]}",
            "{key: spec.nodeName, operator: NotIn, values: [a, b]}",
            "{key: spec.nodeName, operator: Exists}",
        ] {
            let err = run(&format!(
                "{}denied: [{{}}]\ncedar: {{no_opinion: {{}}}}\n",
                request(reqs)
            ))
            .unwrap_err();
            assert!(
                err.contains(
                    "cannot be performed: a field selector has only = and != with one value"
                ),
                "{err}"
            );
        }
        // without a body the requirement is only in the SubjectAccessReview, and loads
        assert!(run(&format!(
            "{}cedar: {{no_opinion: {{}}}}\n",
            request("{key: spec.nodeName, operator: In, values: [a, b]}")
        ))
        .is_ok());
    }

    #[test]
    fn a_request_builds_its_spec_and_step() {
        let r = run(&format!(
            "request: {{user: u, groups: [g], verb: list, resource: {{version: v1, resource: secrets, \
             field_selector: [{{key: type, operator: In, values: [Opaque]}}], \
             label_selector: [{{key: a, operator: NotIn, values: [x, z]}}, {{key: b, operator: Exists}}]}}}}\n\
             allowed: [{{}}]\n{ALLOW}"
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
        let step = r.request.step(&r.allowed[0]).unwrap();
        assert_eq!(step.namespace, "");
        assert_eq!(step.field_selector.as_deref(), Some("type=Opaque"));
        assert_eq!(step.label_selector.as_deref(), Some("a notin (x,z),b"));

        let r = run(&format!(
            "request: {{user: u, verb: get, resource: {{group: apps, version: v1beta1, resource: deployments, \
             namespace: ns}}}}\nallowed: [{{}}]\n{ALLOW}"
        ))
        .unwrap();
        let attrs = r.request.spec().resource_attributes.unwrap();
        assert_eq!(attrs.namespace.as_deref(), Some("ns"));
        assert_eq!(attrs.group.as_deref(), Some("apps"));
        assert_eq!(attrs.version.as_deref(), Some("v1beta1"));
        let step = r.request.step(&r.allowed[0]).unwrap();
        assert_eq!(
            (step.namespace.as_str(), step.version.as_str()),
            ("ns", "v1beta1")
        );
    }

    #[test]
    fn each_body_is_sent_on_its_own() {
        let r = run(
            "request: {user: u, verb: create, resource: {version: v1, resource: secrets, namespace: ns}}\n\
             cedar: {conditional: {allow: [{id: a, type: t, condition: c}]}}\n\
             allowed:\n\
             - name: a\n\
             \x20 setup: [{verb: create, version: v1, resource: configmaps, body: {metadata: {name: c}}}]\n\
             \x20 body: {metadata: {name: a}, type: A}\n\
             denied:\n\
             - {body: {metadata: {name: b}, type: B}, message: no}\n",
        )
        .unwrap();
        let performs: Vec<_> = r.performs().collect();
        assert_eq!(performs.len(), 2);
        let ((oa, a), (ob, b)) = (performs[0], performs[1]);
        assert_eq!((oa, ob), (Outcome::Allowed, Outcome::Denied));
        assert_eq!((a.name.as_deref(), b.name.as_deref()), (Some("a"), None));
        assert_eq!((a.setup.len(), b.setup.len()), (1, 0));
        assert_eq!(b.message.as_deref(), Some("no"));
        let body = |p: &Perform| r.request.step(p).unwrap().body.unwrap()["type"].clone();
        assert_eq!((body(a), body(b)), ("A".into(), "B".into()));
        // the outcome and the cleanup are not fields of a body
        let create = "request: {user: u, verb: create, resource: {version: v1, resource: secrets}}";
        let with = |fields: &str| run(&format!("{create}\nallowed: [{{{fields}}}]\n{ALLOW}"));
        assert!(with("body: {metadata: {name: obj}}").is_ok());
        for field in ["outcome: allowed", "cleanup: []"] {
            assert!(with(&format!("body: {{metadata: {{name: obj}}}}, {field}")).is_err());
        }
        // nor a stale or misspelt key at the level of the run
        let get = "request: {user: u, verb: get, resource: {version: v1, resource: pods}}";
        assert!(run(&format!("{get}\n{ALLOW}")).is_ok());
        for key in ["perform: []", "alowed: [{}]"] {
            let err = run(&format!("{get}\n{key}\n{ALLOW}")).unwrap_err();
            assert!(err.contains("unknown field"), "{key}: {err}");
        }
        // the SubjectAccessReview has no body
        assert!(run(&format!(
            "request: {{user: u, verb: create, resource: {{version: v1, resource: secrets, body: {{type: A}}}}}}\n{ALLOW}"
        ))
        .is_err());
        let r = run(&format!(
            "request: {{user: u, verb: '*', resource: {{version: v1, resource: pods}}}}\nallowed: []\n{ALLOW}"
        ))
        .unwrap();
        assert_eq!(r.performs().count(), 0);
    }

    #[test]
    fn a_create_names_its_object() {
        let create = |resource: &str, setup: &str, body: &str| {
            run(&format!(
                "request: {{user: u, verb: create, resource: {{version: v1, {resource}}}}}\n\
                 allowed: [{{setup: [{setup}], body: {body}}}]\n{ALLOW}"
            ))
            .map(|_| ())
        };
        let step = "{verb: create, version: v1, resource: configmaps, body: {metadata: {name: c}}}";
        let named = "{metadata: {name: obj}}";
        assert_eq!(create("resource: secrets", step, named), Ok(()));
        let unnamed = "{metadata: {generateName: n-}}";
        let err = create("resource: secrets", step, unnamed).unwrap_err();
        assert_eq!(err, "a create of secrets has no body.metadata.name");
        let err = create(
            "resource: secrets",
            "{verb: create, version: v1, resource: configmaps}",
            named,
        );
        assert_eq!(
            err.unwrap_err(),
            "a create of configmaps has no body.metadata.name"
        );
        // a create of a subresource makes no object of its own, and other verbs create none
        assert_eq!(
            create("resource: pods, subresource: eviction", step, unnamed),
            Ok(())
        );
        let patch = "{verb: patch, version: v1, resource: configmaps, name: c, body: {data: {}}}";
        assert_eq!(create("resource: secrets", patch, named), Ok(()));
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
        let perform = "allowed: [{}]\n";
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
            "request: {{user: u, verb: frobnicate, resource: {{version: v1, resource: users}}}}\n{ALLOW}"
        ))
        .unwrap();
        let attrs = r.request.spec().resource_attributes.unwrap();
        assert_eq!(attrs.verb.as_deref(), Some("frobnicate"));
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

    #[test]
    fn the_cel_decision_defaults_to_the_cedar_one() {
        let request = "request: {user: u, verb: get, resource: {version: v1, resource: pods}}\n";
        for cedar in [
            "{allow: {reason: r}}",
            "{no_opinion: {}}",
            "{conditional: {allow: [{id: a, type: t, condition: c}]}}",
        ] {
            let want: Decision = serde_saphyr::from_str(cedar).unwrap();
            for cel in ["", "cel: null\n", "cel: ~\n"] {
                let r = run(&format!("{request}cedar: {cedar}\n{cel}")).unwrap();
                assert_eq!((&r.cedar, &r.cel), (&want, &want), "{cedar} {cel:?}");
            }
        }
        // a stated cel is kept
        let r = run(&format!(
            "{request}cedar: {{conditional: {{allow: [{{id: a, type: t, condition: c}}]}}}}\ncel: {{conditional: {{allow: [{{id: b, type: t, condition: c}}]}}}}\n"
        ))
        .unwrap();
        assert_ne!(r.cel, r.cedar);
        // cedar is required
        assert!(run(&format!("{request}cel: {{allow: {{}}}}\n")).is_err());
    }

    #[test]
    fn the_bodies_agree_with_the_decision() {
        let check = |decision: &str, on_kind: &str, allowed: usize, denied: usize| {
            let bodies = |n: usize| vec!["{}"; n].join(", ");
            run(&format!(
                "request: {{user: u, verb: get, resource: {{version: v1, resource: pods}}}}\n\
                 cedar: {decision}\n{on_kind}allowed: [{}]\ndenied: [{}]\n",
                bodies(allowed),
                bodies(denied)
            ))
            .map(|_| ())
        };
        let allow = "{allow: {}}";
        let conditional = "{conditional: {allow: [{id: a, type: t, condition: c}]}}";
        for (decision, ok) in [
            (allow, [true, false, false]),
            ("{deny: {}}", [false, true, false]),
            ("{no_opinion: {}}", [false, true, false]),
            ("{http_error: e}", [false, true, false]),
            (conditional, [false, false, true]),
        ] {
            // only allowed, only denied, both
            for ((a, d), ok) in [(1, 0), (0, 1), (1, 1)].into_iter().zip(ok) {
                assert_eq!(check(decision, "", a, d).is_ok(), ok, "{decision} {a} {d}");
            }
            // no body: nothing to agree with
            assert!(check(decision, "", 0, 0).is_ok(), "{decision}");
        }
        assert_eq!(
            check(allow, "", 1, 1).unwrap_err(),
            "allow needs allowed bodies and no denied ones"
        );
        assert_eq!(
            check(conditional, "", 2, 0).unwrap_err(),
            "a conditional decision needs an allowed and a denied body"
        );
        assert_eq!(
            check("{no_opinion: {}}", "", 1, 0).unwrap_err(),
            "no opinion needs denied bodies and no allowed ones"
        );
        // where an authorizer after the webhook decides, the bodies agree with on_kind
        let on_kind = "on_kind: {allow: {}}\n";
        assert!(check("{no_opinion: {}}", on_kind, 1, 0).is_ok());
        assert!(check("{no_opinion: {}}", on_kind, 0, 1).is_err());
        assert!(check(conditional, on_kind, 1, 0).is_ok());
    }

    #[test]
    fn bodies_that_disagree_with_the_decision_fail_to_load() {
        let dir = std::env::temp_dir().join(format!("testcases-outcomes-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.cedar"), "").unwrap();
        std::fs::write(dir.join("s.cedarschema"), "").unwrap();
        let load = |status: &str| {
            let text =
                format!("schema: s.cedarschema\ncases:\n- id: c\n  title: t\n  status:\n{status}");
            std::fs::write(dir.join("a.yaml"), text).unwrap();
            load_files(&[dir.join("a.yaml")]).map(|_| ())
        };
        let run = "request: {user: u, verb: get, resource: {version: v1, resource: pods}}\n\
                   {i}cedar: {allow: {}}\n{i}denied: [{}]\n";
        let live = format!("    run:\n      {}", run.replace("{i}", "      "));
        let err = load(&live).unwrap_err();
        assert!(
            err.ends_with("case c: allow needs allowed bodies and no denied ones"),
            "{err}"
        );
        // a pending case is checked too
        let pending = format!(
            "    pending:\n      reason: why\n      run:\n        {}",
            run.replace("{i}", "        ")
        );
        assert!(load(&pending).is_err());
        let fixed = live.replace("cedar: {allow: {}}", "cedar: {no_opinion: {}}");
        assert_eq!(load(&fixed), Ok(()));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_case_without_a_user_gets_one_of_its_own() {
        let request = |user: &str| {
            run(&format!(
                "request: {{{user}verb: get, resource: {{version: v1, resource: pods}}}}\n{ALLOW}"
            ))
            .unwrap()
            .request
        };
        assert_eq!(request("user: e2e-a, ").user, "e2e-a");
        let (a, b) = (request("").user, request("").user);
        for u in [&a, &b] {
            let digits = u.strip_prefix("e2e-").unwrap_or_else(|| panic!("{u}"));
            assert_eq!(digits.len(), 16, "{u}");
            assert!(digits.chars().all(|c| c.is_ascii_hexdigit()), "{u}");
        }
        assert_ne!(a, b);
        assert_eq!(request("").spec().user.unwrap().len(), 20);
        let users: HashSet<String> = (0..1000).map(|_| random_user()).collect();
        assert_eq!(users.len(), 1000);
    }
}
