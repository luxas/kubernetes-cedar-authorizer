//! The kind cluster: certificates, configuration, kind, and the webhook as a static pod.
//!
//! The cluster runs the kind node image of Kubernetes v1.38.0, built from the release tarball (make
//! node-image, `demo/versions.env`). The webhook runs as a static pod and answers the API server's
//! SubjectAccessReviews on https://127.0.0.1:8443/authorize and its AuthorizationConditionsReviews on
//! https://127.0.0.1:8443/conditionsreview. At a conditions review that needs it, the webhook reads the Namespace
//! of the write from the API server, as the user `system:authorizer:kubernetes-cedar-authorizer`, with the
//! kubeconfig `WEBHOOK_CREDENTIAL` and the RBAC objects `demo/webhook-rbac.yaml`.

use std::collections::BTreeMap;
use std::hash::{DefaultHasher, Hasher};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use testcases::certs::gen_certs;
use tokio::process::Command;

/// Mounted into the node at /kubernetes-cedar-authorizer (host directory); the webhook finds its files here.
const NODE_DIR: &str = "/kubernetes-cedar-authorizer";
const MANIFEST: &str = "/etc/kubernetes/manifests/kubernetes-cedar-authorizer.json";
const PARKED: &str = "/root/kubernetes-cedar-authorizer.json";
/// The file in the work directory of a cluster that kind writes the credentials of the cluster to.
pub const KUBECONFIG: &str = "kubeconfig.yaml";
/// The kubeconfig of the webhook as a client of the API server, in `NODE_DIR`.
const WEBHOOK_CREDENTIAL: &str = "webhook-credential.yaml";

pub struct Output {
    pub ok: bool,
    pub stdout: String,
    pub stderr: String,
}

/// Runs a command to the end (killed after `timeout`). Fails when `check` is set and the exit code is not 0.
async fn sh(cmd: &[&str], check: bool, timeout: u64, envs: &[(&str, &Path)]) -> Result<Output> {
    let mut c = Command::new(cmd[0]);
    c.args(&cmd[1..]).stdin(Stdio::null()).kill_on_drop(true);
    for (k, v) in envs {
        c.env(k, v);
    }
    let out = tokio::time::timeout(Duration::from_secs(timeout), c.output())
        .await
        .with_context(|| format!("{} timed out after {timeout}s", cmd.join(" ")))?
        .with_context(|| format!("starting {}", cmd[0]))?;
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    if check && !out.status.success() {
        bail!(
            "{} failed ({}):\n{stdout}\n{stderr}",
            cmd.join(" "),
            out.status.code().unwrap_or(-1),
        );
    }
    Ok(Output {
        ok: out.status.success(),
        stdout,
        stderr,
    })
}

/// Whether the docker daemon that runs the kind node uses cgroup v1, from what `docker info -f
/// '{{.CgroupVersion}}'` prints. The daemon decides, not this host: Docker Desktop runs it in a VM.
fn cgroup_v1(cgroup_version: &str) -> Result<bool> {
    match cgroup_version.trim() {
        "1" => Ok(true),
        "2" => Ok(false),
        v => bail!("docker info reports the cgroup version {v:?}, expected 1 or 2"),
    }
}

/// The id of an image in the node, from what `crictl inspecti -o json <image>` prints: the digest of its config,
/// which the kubelet resolves. The id on the host can differ: with the containerd image store, docker reports the
/// digest of the index instead.
fn node_image_id(inspecti: &str) -> Result<String> {
    let v: Value =
        serde_json::from_str(inspecti).context("parsing the output of crictl inspecti")?;
    match v["status"]["id"].as_str() {
        Some(id) if id.starts_with("sha256:") => Ok(id.to_string()),
        _ => bail!("crictl inspecti gave no image id: {inspecti}"),
    }
}

/// The image that the manifest of the static pod names.
fn pinned_image(manifest: &str) -> Option<String> {
    let pod: Value = serde_json::from_str(manifest).ok()?;
    pod["spec"]["containers"][0]["image"]
        .as_str()
        .map(str::to_string)
}

/// The last `n` lines of a kubelet journal that mention one of `words`.
fn journal_lines<'a>(journal: &'a str, words: &[&str], n: usize) -> Vec<&'a str> {
    let lines: Vec<&str> = journal
        .lines()
        .filter(|l| words.iter().any(|w| l.contains(w)))
        .collect();
    lines[lines.len().saturating_sub(n)..].to_vec()
}

fn webhook_kubeconfig() -> Value {
    json!({
        "apiVersion": "v1",
        "kind": "Config",
        "clusters": [
            {
                "name": "cedar",
                "cluster": {
                    "server": "https://127.0.0.1:8443/authorize",
                    "certificate-authority": format!("{NODE_DIR}/certs/ca.crt"),
                },
            },
            {
                "name": "conditions",
                "cluster": {
                    "server": "https://127.0.0.1:8443/conditionsreview",
                    "certificate-authority": format!("{NODE_DIR}/certs/ca.crt"),
                },
            },
        ],
        "users": [
            {
                "name": "apiserver",
                "user": {
                    "client-certificate": format!("{NODE_DIR}/certs/client.crt"),
                    "client-key": format!("{NODE_DIR}/certs/client.key"),
                },
            },
        ],
        "contexts": [
            {
                "name": "default",
                "context": {
                    "cluster": "cedar",
                    "user": "apiserver",
                },
            },
            {
                "name": "conditions",
                "context": {
                    "cluster": "conditions",
                    "user": "apiserver",
                },
            },
        ],
        "current-context": "default",
    })
}

/// The users the API server asks the webhook about: everyone but the `system:` users, the admins of kind
/// (`kubeadm:cluster-admins` and `system:masters`), and the service accounts outside the namespace `e2e-ns`.
/// The control plane never depends on the webhook.
const WEBHOOK_USERS: &str = "(!request.user.startsWith('system:') && !('kubeadm:cluster-admins' in request.groups) \
    && !('system:masters' in request.groups)) || request.user.startsWith('system:serviceaccount:e2e-ns:')";

/// The Cedar webhook sits between Node and RBAC. failurePolicy Deny makes an unreachable webhook fail closed for
/// the users it is asked about. `conditionsReview` sends AuthorizationConditionsReviews to the second context of the
/// kubeconfig; the API server asks the webhook for conditional decisions only when it is set.
fn authorization_configuration() -> Value {
    json!({
        "apiVersion": "apiserver.config.k8s.io/v1",
        "kind": "AuthorizationConfiguration",
        "authorizers": [
            {
                "type": "Node",
                "name": "node",
            },
            {
                "type": "Webhook",
                "name": "cedar",
                "webhook": {
                    "timeout": "10s",
                    "subjectAccessReviewVersion": "v1",
                    "matchConditionSubjectAccessReviewVersion": "v1",
                    "failurePolicy": "Deny",
                    "authorizedTTL": "1ms",
                    "unauthorizedTTL": "1ms",
                    "conditionsReview": {
                        "version": "v1alpha1",
                        "kubeConfigContextName": "conditions",
                    },
                    "connectionInfo": {
                        "type": "KubeConfigFile",
                        "kubeConfigFile": format!("{NODE_DIR}/webhook-kubeconfig.json"),
                    },
                    "matchConditions": [
                        {
                            "expression": WEBHOOK_USERS,
                        },
                    ],
                },
            },
            {
                "type": "RBAC",
                "name": "rbac",
            },
        ],
    })
}

fn kind_config(name: &str, node_image: &str, hostdir: &Path, cgroup_v1: bool) -> Value {
    let patch = json!({
        "kind": "ClusterConfiguration",
        "apiServer": {
            "extraArgs": {
                "authorization-config": format!("{NODE_DIR}/authorization-config.json"),
                "enable-admission-plugins": "AuthorizationConditionsEnforcer",
            },
            "extraVolumes": [
                {
                    "name": "kubernetes-cedar-authorizer",
                    "hostPath": NODE_DIR,
                    "mountPath": NODE_DIR,
                    "readOnly": true,
                },
            ],
        },
    });
    let mut kubelet = json!({
        "kind": "KubeletConfiguration",
    });
    let mut containerd: Vec<&str> = vec![];
    if cgroup_v1 {
        // A cgroup v1 host: the kubelet of this Kubernetes version refuses to start unless failCgroupV1 is
        // false, and the systemd cgroup driver cannot create its slices inside the kind node, so the kubelet
        // and containerd both use cgroupfs. cgroup v2 hosts keep kind's defaults.
        kubelet["failCgroupV1"] = json!(false);
        kubelet["cgroupDriver"] = json!("cgroupfs");
        containerd = vec![
            "[plugins.\"io.containerd.grpc.v1.cri\".containerd.runtimes.runc.options]\n  SystemdCgroup = false",
        ];
    }
    // kind publishes the port of the API server on 127.0.0.1 only, which is its default.
    json!({
        "kind": "Cluster",
        "apiVersion": "kind.x-k8s.io/v1alpha4",
        "name": name,
        // AuthorizeNodeWithSelectors and AuthorizeWithSelectors are GA in this version and have no gate any more.
        "featureGates": {
            "ConditionalAuthorization": true,
        },
        "nodes": [
            {
                "role": "control-plane",
                "image": node_image,
                "extraMounts": [
                    {
                        "hostPath": hostdir,
                        "containerPath": NODE_DIR,
                    },
                ],
                "kubeadmConfigPatches": [patch.to_string(), kubelet.to_string()],
            },
        ],
        "containerdConfigPatches": containerd,
    })
}

/// The static pod of the webhook. `image_id` pins the exact image (not the tag `cfg.webhook_image`), and `files`
/// identifies the policies and the schema it reads at start, so the kubelet recreates the pod when either changes.
fn webhook_pod(image_id: &str, files: &str) -> Value {
    let env = BTreeMap::from([
        ("TLS_CERT_PATH", format!("{NODE_DIR}/certs/server.crt")),
        ("TLS_KEY_PATH", format!("{NODE_DIR}/certs/server.key")),
        (
            "CEDAR_SCHEMA_FILE",
            format!("{NODE_DIR}/schema.cedarschema"),
        ),
        ("CEDAR_POLICY_FILE", format!("{NODE_DIR}/policy.cedar")),
        ("CEDAR_CLIENT_CA_FILE", format!("{NODE_DIR}/certs/ca.crt")),
        ("KUBECONFIG", format!("{NODE_DIR}/{WEBHOOK_CREDENTIAL}")),
        ("PORT", "8443".to_string()),
    ]);
    let env: Vec<Value> = env
        .iter()
        .map(|(k, v)| {
            json!({
                "name": k,
                "value": v,
            })
        })
        .collect();
    json!({
        "apiVersion": "v1",
        "kind": "Pod",
        "metadata": {
            "name": "kubernetes-cedar-authorizer",
            "namespace": "kube-system",
            "annotations": {
                "kubernetes-cedar-authorizer/files": files,
            },
        },
        "spec": {
            "hostNetwork": true,
            "priorityClassName": "system-node-critical",
            "containers": [
                {
                    "name": "webhook",
                    "image": image_id,
                    "imagePullPolicy": "Never",
                    "env": env,
                    "readinessProbe": {
                        "tcpSocket": {
                            "host": "127.0.0.1",
                            "port": 8443,
                        },
                        "periodSeconds": 1,
                    },
                    "volumeMounts": [
                        {
                            "name": "kubernetes-cedar-authorizer",
                            "mountPath": NODE_DIR,
                            "readOnly": true,
                        },
                    ],
                },
            ],
            "volumes": [
                {
                    "name": "kubernetes-cedar-authorizer",
                    "hostPath": {
                        "path": NODE_DIR,
                        "type": "Directory",
                    },
                },
            ],
        },
    })
}

/// What `start` finds about the kind cluster of its name, when kind has one.
struct Found {
    /// The work directory made the cluster with the kind configuration that `start` would use now.
    same_config: bool,
    running: bool,
    /// The node mounts the mount directory of this work directory at NODE_DIR (see `same_ca`).
    mounted: bool,
}

/// Whether `start` reuses the cluster of its name: not when kind has none; yes when it runs, was made with the same
/// configuration and mounts this work directory. Any other cluster is an error.
fn reuse(found: Option<Found>, name: &str, workdir: &Path) -> Result<bool> {
    let Some(f) = found else {
        return Ok(false);
    };
    let why: Vec<&str> = if f.running && !f.mounted {
        // The cluster of another work directory: any other reason would only follow from that.
        vec!["its node does not mount this work directory"]
    } else {
        [
            (f.running, "it is not running"),
            (
                f.same_config,
                "this work directory did not make it with this configuration (node image, mounts, cgroup settings)",
            ),
        ]
        .into_iter()
        .filter_map(|(ok, why)| (!ok).then_some(why))
        .collect()
    };
    if !why.is_empty() {
        bail!(
            "a kind cluster named {name} exists, but {}; it cannot be used from {}, delete it first with \
             `make kind-delete` (the `stop` command)",
            why.join(", "),
            workdir.display()
        );
    }
    Ok(true)
}

/// Whether the node mounts this work directory: the CA certificate it reads under NODE_DIR (`node`) is the one in
/// this work directory (`local`), which is new for every cluster. None is a file that could not be read. This does
/// not depend on how docker names the mounted path, which differs on Docker Desktop.
fn same_ca(node: Option<&[u8]>, local: Option<&[u8]>) -> bool {
    matches!((node, local), (Some(n), Some(l)) if !l.is_empty() && n == l)
}

/// Whether the static pod must be replaced: the node has no manifest (`current` is None) or another one.
fn pod_changed(current: Option<&str>, wanted: &str) -> bool {
    current != Some(wanted)
}

/// What `start` needs.
pub struct Config {
    /// Holds the certificates and configuration of the cluster; emptied at start.
    pub workdir: PathBuf,
    pub name: String,
    pub node_image: String,
    /// docker image of the webhook, already built; loaded into the node with `kind load`
    pub webhook_image: String,
    pub policy_file: PathBuf,
    pub schema_file: PathBuf,
    /// Where kind writes the credentials of the cluster (<workdir>/kubeconfig.yaml).
    pub kubeconfig: PathBuf,
}

pub struct Cluster {
    cfg: Config,
    node: String,
    hostdir: PathBuf,
    /// The restarts of the webhook by `set_policies`.
    pub restarts: u32,
}

impl Cluster {
    pub fn new(cfg: Config) -> Cluster {
        Cluster {
            node: format!("{}-control-plane", cfg.name),
            hostdir: cfg.workdir.join("mount"),
            cfg,
            restarts: 0,
        }
    }

    fn write_json(&self, rel: &str, v: &Value) -> Result<()> {
        Ok(std::fs::write(
            self.hostdir.join(rel),
            serde_json::to_string_pretty(v)?,
        )?)
    }

    fn kind_env(&self) -> Vec<(&'static str, &Path)> {
        kind_env(&self.cfg.kubeconfig)
    }

    /// Creates the cluster with the webhook, or reuses a running cluster of the same name that this work directory
    /// made with the same kind configuration and whose node mounts it, and waits until the webhook is ready. Every
    /// run writes the configuration, the policies and the schema, and loads the webhook image; the webhook restarts
    /// only when its image, policies or schema changed. A cluster that cannot be reused is an error: `stop` deletes
    /// it.
    pub async fn start(&self) -> Result<()> {
        let (mut up, mut image_id) = (false, None);
        let result = self.start_steps(&mut up, &mut image_id).await;
        if result.is_err() && up {
            self.diagnose(image_id.as_deref()).await;
        }
        result
    }

    /// The steps of `start`. `up` is set once the cluster runs, and `image_id` once the image is pinned, so that a
    /// failure after that point can be diagnosed.
    async fn start_steps(&self, up: &mut bool, image_id: &mut Option<String>) -> Result<()> {
        let cfg = &self.cfg;
        let cgroup_version = sh(
            &["docker", "info", "-f", "{{.CgroupVersion}}"],
            true,
            60,
            &[],
        )
        .await?
        .stdout;
        let cgroup_v1 = cgroup_v1(&cgroup_version)?;
        eprintln!(
            "start: the docker daemon uses cgroup v{}",
            cgroup_version.trim()
        );
        let kind_cfg = serde_json::to_string(&kind_config(
            &cfg.name,
            &cfg.node_image,
            &self.hostdir,
            cgroup_v1,
        ))?;
        let cfg_path = cfg.workdir.join("kind-config.json");
        let kind_env = self.kind_env();
        let found = if self.exists().await? {
            let running = sh(
                &["docker", "inspect", "-f", "{{.State.Running}}", &self.node],
                false,
                60,
                &[],
            )
            .await?;
            let node_ca = self
                .node_sh(&["cat", &format!("{NODE_DIR}/certs/ca.crt")])
                .await?;
            Some(Found {
                same_config: std::fs::read_to_string(&cfg_path).ok().as_deref() == Some(&kind_cfg),
                running: running.stdout == "true\n",
                // Another work directory may have made a cluster of the same name after this one's was deleted.
                mounted: same_ca(
                    node_ca.ok.then_some(node_ca.stdout.as_bytes()),
                    std::fs::read(self.hostdir.join("certs/ca.crt"))
                        .ok()
                        .as_deref(),
                ),
            })
        } else {
            None
        };
        let reuse = reuse(found, &cfg.name, &cfg.workdir)?;
        if reuse {
            eprintln!(
                "start: reusing the running cluster {}: same kind configuration, and its node mounts {}",
                cfg.name,
                self.hostdir.display()
            );
            // a cluster made before the webhook required a client certificate has none to present
            if !self.hostdir.join("certs/client.crt").exists() {
                bail!(
                    "the cluster {} has no client certificate for the API server: delete it (make kind-delete)",
                    cfg.name
                );
            }
        } else {
            eprintln!("start: kind has no cluster named {}, creating it", cfg.name);
            let _ = std::fs::remove_dir_all(&self.hostdir);
            std::fs::create_dir_all(&self.hostdir)?;
            std::fs::set_permissions(&cfg.workdir, std::fs::Permissions::from_mode(0o700))?;
            gen_certs(&self.hostdir.join("certs"))?;
        }
        // Written in place, never replaced: the node mounts the directory.
        self.write_json("webhook-kubeconfig.json", &webhook_kubeconfig())?;
        self.write_json("authorization-config.json", &authorization_configuration())?;
        std::fs::copy(&cfg.schema_file, self.hostdir.join("schema.cedarschema"))
            .with_context(|| format!("copying {}", cfg.schema_file.display()))?;
        std::fs::copy(&cfg.policy_file, self.hostdir.join("policy.cedar"))
            .with_context(|| format!("copying {}", cfg.policy_file.display()))?;
        if reuse {
            *up = true;
            // the credentials, in case the kubeconfig was removed
            sh(
                &["kind", "export", "kubeconfig", "--name", &cfg.name],
                true,
                60,
                &kind_env,
            )
            .await?;
        } else {
            std::fs::write(&cfg_path, &kind_cfg)?;
            let cfg_path = cfg_path.to_string_lossy().into_owned();
            sh(
                &[
                    "kind", "create", "cluster", "--config", &cfg_path, "--wait", "300s",
                ],
                true,
                900,
                &kind_env,
            )
            .await?;
            *up = true;
            eprintln!("start: created the cluster {}", cfg.name);
        }
        // kind skips an image that the node already has
        eprintln!(
            "start: loading the image {} into the node",
            cfg.webhook_image
        );
        sh(
            &[
                "kind",
                "load",
                "docker-image",
                &cfg.webhook_image,
                "--name",
                &cfg.name,
            ],
            true,
            600,
            &kind_env,
        )
        .await?;
        self.webhook_credential().await?;
        // The pod names the image by its id in the node, which pins the exact image. An image that `kind load`
        // brought in has no registry digest in the node, so `<name>@sha256:<digest>` would not be found.
        let inspecti = sh(
            &[
                "docker",
                "exec",
                &self.node,
                "crictl",
                "inspecti",
                "-o",
                "json",
                &cfg.webhook_image,
            ],
            true,
            60,
            &[],
        )
        .await?;
        let id = node_image_id(&inspecti.stdout)?;
        let host_id = sh(
            &[
                "docker",
                "image",
                "inspect",
                "-f",
                "{{.Id}}",
                &cfg.webhook_image,
            ],
            false,
            60,
            &[],
        )
        .await
        .map(|o| o.stdout.trim().to_string())
        .unwrap_or_default();
        eprintln!(
            "start: the image {} has the id {id} in the node (docker on the host reports {host_id})",
            cfg.webhook_image
        );
        let pod = serde_json::to_string(&webhook_pod(&id, &self.files_hash()?))?;
        *image_id = Some(id);
        let current = sh(
            &["docker", "exec", &self.node, "cat", MANIFEST],
            false,
            60,
            &[],
        )
        .await?;
        let current = current.ok.then_some(current.stdout);
        if pod_changed(current.as_deref(), &pod) {
            if current.is_some() {
                eprintln!(
                    "start: the image, policies, schema or settings changed, replacing the webhook manifest"
                );
                // the old webhook must stop first, or the wait below would see it ready
                sh(
                    &["docker", "exec", &self.node, "rm", MANIFEST],
                    true,
                    60,
                    &[],
                )
                .await?;
                self.wait_webhook_gone(120).await?;
            } else {
                eprintln!("start: writing the webhook manifest");
            }
            let manifest = cfg.workdir.join("webhook-pod.json");
            std::fs::write(&manifest, &pod)?;
            let dest = format!("{}:{MANIFEST}", self.node);
            sh(
                &["docker", "cp", &manifest.to_string_lossy(), &dest],
                true,
                600,
                &[],
            )
            .await?;
        } else {
            eprintln!("start: the webhook manifest is unchanged");
        }
        self.wait_webhook(240).await
    }

    /// Prints what the node knows about the webhook, after `start` failed. Every part is best-effort: its own
    /// failure is printed and the next part runs.
    async fn diagnose(&self, image_id: Option<&str>) {
        eprintln!("--- diagnostics of the webhook in the node {}", self.node);
        self.show(&["crictl", "ps", "-a", "--name", "^webhook$"])
            .await;
        let last = self
            .node_sh(&[
                "crictl",
                "ps",
                "-a",
                "-q",
                "--latest",
                "--name",
                "^webhook$",
            ])
            .await
            .map(|o| o.stdout.trim().to_string())
            .unwrap_or_default();
        if last.is_empty() {
            eprintln!("--- no webhook container in the node");
        } else {
            self.show(&["crictl", "logs", "--tail", "50", &last]).await;
        }
        let manifest = self
            .node_sh(&["cat", MANIFEST])
            .await
            .ok()
            .filter(|o| o.ok)
            .map(|o| o.stdout);
        eprintln!(
            "--- the manifest {MANIFEST} is in the node: {}",
            if manifest.is_some() { "yes" } else { "no" }
        );
        // the image that the manifest pins, else the one that `start` meant to pin
        let pinned = manifest.as_deref().and_then(pinned_image);
        let image = pinned
            .as_deref()
            .or(image_id)
            .unwrap_or(&self.cfg.webhook_image);
        let found = self.show(&["crictl", "inspecti", image]).await;
        eprintln!(
            "--- the node has the image {image}: {}",
            if found { "yes" } else { "no" }
        );
        let pod = format!("kubernetes-cedar-authorizer-{}", self.node);
        self.show(&[
            "kubectl",
            "--kubeconfig",
            "/etc/kubernetes/admin.conf",
            "--request-timeout=10s",
            "-n",
            "kube-system",
            "describe",
            "pod",
            &pod,
        ])
        .await;
        let cmd = ["journalctl", "-u", "kubelet", "--no-pager", "-n", "5000"];
        match self.node_sh(&cmd).await {
            Ok(o) => {
                // ErrImageNeverPull: the kubelet does not find the pinned image in the node
                let words = [
                    pod.as_str(),
                    image,
                    self.cfg.webhook_image.as_str(),
                    "ErrImageNeverPull",
                ];
                eprintln!(
                    "--- the last kubelet journal lines that mention the pod, the image or ErrImageNeverPull"
                );
                for l in journal_lines(&o.stdout, &words, 30) {
                    eprintln!("{l}");
                }
            }
            Err(e) => eprintln!("--- {}: {e:#}", cmd.join(" ")),
        }
        eprintln!("--- end of the diagnostics");
    }

    /// Runs a command in the node; a failing command is not an error.
    async fn node_sh(&self, cmd: &[&str]) -> Result<Output> {
        let mut full = vec!["docker", "exec", &self.node];
        full.extend_from_slice(cmd);
        sh(&full, false, 60, &[]).await
    }

    /// Prints a command run in the node and what it printed; true when it succeeded.
    async fn show(&self, cmd: &[&str]) -> bool {
        match self.node_sh(cmd).await {
            Ok(o) => {
                let status = if o.ok { "" } else { " (failed)" };
                eprintln!("--- {}{status}", cmd.join(" "));
                eprintln!("{}{}", o.stdout, o.stderr);
                o.ok
            }
            Err(e) => {
                eprintln!("--- {}: {e:#}", cmd.join(" "));
                false
            }
        }
    }

    /// Whether kind has a cluster of this name.
    async fn exists(&self) -> Result<bool> {
        let out = sh(&["kind", "get", "clusters"], true, 60, &[]).await?;
        Ok(out.stdout.lines().any(|l| l == self.cfg.name))
    }

    /// Identifies the policies and the schema in the mounted directory, which the webhook reads at start.
    /// The webhook's credential: a kubeconfig of the user `system:authorizer:kubernetes-cedar-authorizer` from
    /// kubeadm, made once per cluster and owned by the webhook's user (uid 65532, the image's nonroot user), and the
    /// RBAC objects that let it get Namespaces, applied on every start.
    async fn webhook_credential(&self) -> Result<()> {
        let make = format!(
            "test -s {NODE_DIR}/{WEBHOOK_CREDENTIAL} || (umask 077 && kubeadm kubeconfig user \
             --org system:authorizers --client-name system:authorizer:kubernetes-cedar-authorizer \
             --validity-period 48h > {NODE_DIR}/{WEBHOOK_CREDENTIAL}.new \
             && chown 65532:65532 {NODE_DIR}/{WEBHOOK_CREDENTIAL}.new \
             && mv {NODE_DIR}/{WEBHOOK_CREDENTIAL}.new {NODE_DIR}/{WEBHOOK_CREDENTIAL})"
        );
        sh(
            &["docker", "exec", &self.node, "sh", "-c", &make],
            true,
            120,
            &[],
        )
        .await?;
        std::fs::write(
            self.hostdir.join("webhook-rbac.yaml"),
            include_str!("../../../demo/webhook-rbac.yaml"),
        )?;
        let rbac = format!("{NODE_DIR}/webhook-rbac.yaml");
        sh(
            &[
                "docker",
                "exec",
                &self.node,
                "kubectl",
                "--kubeconfig",
                "/etc/kubernetes/admin.conf",
                "apply",
                "-f",
                &rbac,
            ],
            true,
            120,
            &[],
        )
        .await?;
        Ok(())
    }

    fn files_hash(&self) -> Result<String> {
        let mut h = DefaultHasher::new();
        for f in ["policy.cedar", "schema.cedarschema"] {
            h.write(&std::fs::read(self.hostdir.join(f))?);
            h.write_u8(0);
        }
        Ok(format!("{:016x}", h.finish()))
    }

    /// The body of the answer to a request that the node makes to the webhook, None when it did not answer.
    /// With `client_certificate`, the node presents the API server's client certificate, which the webhook requires.
    async fn node_curl(
        &self,
        path: &str,
        timeout: u64,
        client_certificate: bool,
    ) -> Option<String> {
        let (t, ca, url) = (
            timeout.to_string(),
            format!("{NODE_DIR}/certs/ca.crt"),
            format!("https://127.0.0.1:8443{path}"),
        );
        let (cert, key) = (
            format!("{NODE_DIR}/certs/client.crt"),
            format!("{NODE_DIR}/certs/client.key"),
        );
        let mut cmd = vec![
            "docker",
            "exec",
            &self.node,
            "curl",
            "-s",
            "--max-time",
            &t,
            "--cacert",
            &ca,
        ];
        if client_certificate {
            cmd.extend(["--cert", &cert, "--key", &key]);
        }
        cmd.push(&url);
        let r = sh(&cmd, false, 600, &[]).await.ok()?;
        r.ok.then_some(r.stdout)
    }

    /// Waits until the webhook no longer answers, after its manifest was removed.
    async fn wait_webhook_gone(&self, timeout: u64) -> Result<()> {
        let end = Instant::now() + Duration::from_secs(timeout);
        while self.node_curl("/readyz", 2, true).await.is_some() {
            if Instant::now() >= end {
                bail!(
                    "the webhook still answered /readyz {timeout}s after its manifest was removed"
                );
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
        Ok(())
    }

    async fn wait_webhook(&self, timeout: u64) -> Result<()> {
        eprintln!("waiting for the webhook to answer /readyz in the node");
        let start = Instant::now();
        let mut logged = 0;
        while start.elapsed() < Duration::from_secs(timeout) {
            if self.node_curl("/readyz", 5, true).await.is_some() {
                // mutual TLS: a client without the certificate gets no answer
                if self.node_curl("/readyz", 5, false).await.is_some() {
                    bail!("the webhook answered a client without a client certificate");
                }
                eprintln!(
                    "the webhook answered /readyz after {}s",
                    start.elapsed().as_secs()
                );
                return Ok(());
            }
            let secs = start.elapsed().as_secs();
            if secs >= logged + 10 {
                logged = secs;
                eprintln!("still waiting for /readyz after {secs}s");
            }
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
        bail!("the webhook did not become ready on https://127.0.0.1:8443/readyz inside the node in {timeout}s")
    }

    /// Loads another policy set: the webhook reads its policies once at start, so it is restarted.
    pub async fn set_policies(&mut self, policy_file: &Path) -> Result<()> {
        // The files annotation of the manifest names the files and the restart, so that every set is a static pod of
        // its own uid: the kubelet keeps the crash-loop back-off of a uid, and the webhook stops with exit code 0 on
        // SIGTERM, which it counts as a restart. A `start` by hand after `e2e --keep` sees another annotation and
        // replaces the manifest.
        std::fs::copy(policy_file, self.hostdir.join("policy.cedar"))?;
        sh(
            &["docker", "exec", &self.node, "mv", MANIFEST, PARKED],
            true,
            600,
            &[],
        )
        .await?;
        // the old webhook must stop first, or the next set would run against its policies
        self.wait_webhook_gone(120).await?;
        let parked = sh(
            &["docker", "exec", &self.node, "cat", PARKED],
            true,
            60,
            &[],
        )
        .await?;
        let mut pod: Value = serde_json::from_str(&parked.stdout).context("the parked manifest")?;
        pod["metadata"]["annotations"]["kubernetes-cedar-authorizer/files"] =
            json!(format!("{}-{}", self.files_hash()?, self.restarts + 1));
        let manifest = self.cfg.workdir.join("webhook-pod.json");
        std::fs::write(&manifest, serde_json::to_string(&pod)?)?;
        let dest = format!("{}:{MANIFEST}", self.node);
        sh(
            &["docker", "cp", &manifest.to_string_lossy(), &dest],
            true,
            600,
            &[],
        )
        .await?;
        sh(&["docker", "exec", &self.node, "rm", PARKED], true, 60, &[]).await?;
        self.wait_webhook(240).await?;
        self.restarts += 1;
        Ok(())
    }

    pub async fn stop(&self) {
        stop(&self.cfg.name, &self.cfg.kubeconfig).await
    }
}

fn kind_env(kubeconfig: &Path) -> Vec<(&'static str, &Path)> {
    vec![("KUBECONFIG", kubeconfig)]
}

/// Deletes the cluster; a missing cluster is not an error.
pub async fn stop(name: &str, kubeconfig: &Path) {
    let _ = sh(
        &["kind", "delete", "cluster", "--name", name],
        false,
        600,
        &kind_env(kubeconfig),
    )
    .await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cgroup_v1_host_gets_cgroupfs() {
        let patches = |v1| {
            let cfg = kind_config("c", "img", Path::new("/w/mount"), v1);
            let kubelet: Value =
                serde_json::from_str(cfg["nodes"][0]["kubeadmConfigPatches"][1].as_str().unwrap())
                    .unwrap();
            (kubelet, cfg["containerdConfigPatches"].clone())
        };
        let (kubelet, containerd) = patches(true);
        assert_eq!(kubelet["failCgroupV1"], json!(false));
        assert_eq!(kubelet["cgroupDriver"], json!("cgroupfs"));
        assert_eq!(containerd.as_array().unwrap().len(), 1);
        let (kubelet, containerd) = patches(false);
        assert_eq!(
            kubelet,
            json!({
                "kind": "KubeletConfiguration",
            })
        );
        assert_eq!(containerd, json!([]));
    }

    #[test]
    fn the_webhook_sits_between_node_and_rbac() {
        let cfg = authorization_configuration();
        let types: Vec<_> = cfg["authorizers"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| a["type"].as_str().unwrap())
            .collect();
        assert_eq!(types, ["Node", "Webhook", "RBAC"]);
        assert_eq!(cfg["authorizers"][1]["webhook"]["failurePolicy"], "Deny");
    }

    const GOOD: Found = Found {
        same_config: true,
        running: true,
        mounted: true,
    };

    #[test]
    fn start_reuses_only_a_matching_running_cluster() {
        let workdir = Path::new("/w/c");
        assert!(!reuse(None, "c", workdir).unwrap());
        assert!(reuse(Some(GOOD), "c", workdir).unwrap());
        for bad in [
            Found {
                same_config: false,
                ..GOOD
            },
            Found {
                running: false,
                ..GOOD
            },
            Found {
                mounted: false,
                ..GOOD
            },
        ] {
            let err = reuse(Some(bad), "c", workdir).unwrap_err().to_string();
            assert!(err.contains("make kind-delete"), "{err}");
        }
        // the cluster of another work directory: only that reason
        let err = reuse(
            Some(Found {
                mounted: false,
                same_config: false,
                ..GOOD
            }),
            "c",
            workdir,
        )
        .unwrap_err()
        .to_string();
        assert!(
            err.contains("exists, but its node does not mount this work directory; it cannot"),
            "{err}"
        );
        // a stopped node cannot show what it mounts
        let err = reuse(
            Some(Found {
                running: false,
                mounted: false,
                ..GOOD
            }),
            "c",
            workdir,
        )
        .unwrap_err()
        .to_string();
        assert!(
            err.contains("exists, but it is not running; it cannot"),
            "{err}"
        );
    }

    #[test]
    fn the_node_must_see_the_ca_of_this_work_directory() {
        let ca = b"-----BEGIN CERTIFICATE-----\nA\n-----END CERTIFICATE-----\n".as_slice();
        let other = b"-----BEGIN CERTIFICATE-----\nB\n-----END CERTIFICATE-----\n".as_slice();
        assert!(same_ca(Some(ca), Some(ca)));
        assert!(!same_ca(Some(other), Some(ca)));
        assert!(!same_ca(Some(&ca[..ca.len() - 1]), Some(ca)));
        assert!(!same_ca(None, Some(ca)));
        assert!(!same_ca(Some(ca), None));
        assert!(!same_ca(None, None));
        assert!(!same_ca(Some(b""), Some(b"")));
    }

    #[test]
    fn gen_certs_writes_only_the_ca_certificate_and_the_server_and_client_pairs() {
        let dir = std::env::temp_dir().join(format!("gen-certs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        gen_certs(&dir).unwrap();
        let mut names: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(
            names,
            [
                "ca.crt",
                "client.crt",
                "client.key",
                "server.crt",
                "server.key"
            ]
        );
    }

    #[test]
    fn the_cgroup_version_comes_from_docker() {
        assert!(cgroup_v1("1\n").unwrap());
        assert!(!cgroup_v1("2\n").unwrap());
        for v in ["", "3", "v2"] {
            let err = cgroup_v1(v).unwrap_err().to_string();
            assert!(err.contains(&format!("{v:?}")), "{err}");
        }
    }

    #[test]
    fn the_image_id_is_the_one_in_the_node() {
        // what crictl inspecti -o json prints, shortened
        let inspecti = json!({
            "status": {
                "id": "sha256:4f0d",
                "repoTags": [
                    "docker.io/library/kubernetes-cedar-authorizer:latest",
                ],
                "repoDigests": [],
            },
            "info": {},
        })
        .to_string();
        assert_eq!(node_image_id(&inspecti).unwrap(), "sha256:4f0d");
        assert!(node_image_id(r#"{"status": {"id": "4f0d"}}"#).is_err());
        assert!(node_image_id("{}").is_err());
        assert!(node_image_id("").is_err());
    }

    #[test]
    fn the_journal_keeps_the_last_lines_that_mention_the_pod() {
        let journal = "a pod-x 1\nb other\nc img-y 2\nd pod-x 3\n";
        assert_eq!(
            journal_lines(journal, &["pod-x", "img-y"], 2),
            ["c img-y 2", "d pod-x 3"]
        );
        assert_eq!(journal_lines(journal, &["none"], 30), Vec::<&str>::new());
    }

    #[test]
    fn the_pod_is_replaced_only_when_it_changed() {
        assert!(pod_changed(None, "pod"));
        assert!(pod_changed(Some("old pod"), "pod"));
        assert!(!pod_changed(Some("pod"), "pod"));
    }

    #[test]
    fn the_pod_names_the_image_by_its_id() {
        let pod = webhook_pod("sha256:0123abcd", "files");
        assert_eq!(pod["spec"]["containers"][0]["image"], "sha256:0123abcd");
        assert_eq!(
            pinned_image(&pod.to_string()).as_deref(),
            Some("sha256:0123abcd")
        );
        assert_eq!(pinned_image(""), None);
        assert_eq!(pod["spec"]["containers"][0]["imagePullPolicy"], "Never");
        assert_eq!(
            pod["metadata"]["annotations"]["kubernetes-cedar-authorizer/files"],
            "files"
        );
    }
}
