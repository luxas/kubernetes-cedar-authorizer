//! The kind cluster: certificates, configuration, kind, and the webhook as a static pod.
//!
//! The cluster runs a Kubernetes node image built from the conditional_authz_4 branch of
//! https://github.com/luxas/kubernetes (`make node-image`). The webhook runs as a static pod and answers
//! the API server's SubjectAccessReviews on https://127.0.0.1:8443/authorize.

use std::collections::BTreeMap;
use std::hash::{DefaultHasher, Hasher};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant, SystemTime};

use anyhow::{bail, Context, Result};
use rcgen::{BasicConstraints, CertificateParams, DnType, IsCa, KeyPair, KeyUsagePurpose};
use serde_json::{json, Value};
use tokio::process::Command;

/// Mounted into the node at /kubernetes-cedar-authorizer (host directory); the webhook finds its files here.
const NODE_DIR: &str = "/kubernetes-cedar-authorizer";
const MANIFEST: &str = "/etc/kubernetes/manifests/kubernetes-cedar-authorizer.json";
const PARKED: &str = "/root/kubernetes-cedar-authorizer.json";
/// The file in the work directory of a cluster that kind writes the credentials of the cluster to.
pub const KUBECONFIG: &str = "kubeconfig.yaml";

pub struct Output {
    pub ok: bool,
    pub stdout: String,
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
    if check && !out.status.success() {
        bail!(
            "{} failed ({}):\n{stdout}\n{}",
            cmd.join(" "),
            out.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&out.stderr)
        );
    }
    Ok(Output {
        ok: out.status.success(),
        stdout,
    })
}

pub fn cgroup_v1() -> bool {
    !Path::new("/sys/fs/cgroup/cgroup.controllers").exists()
}

/// Throwaway certificates, made when the cluster is created: a CA (ca.crt, ca.key) and a server certificate for
/// 127.0.0.1 and localhost signed by it (server.crt, server.key).
// shortcut: valid for a year and kept while the cluster is reused; a cluster older than that needs
// `make kind-delete`. Renew them on start if clusters ever live that long.
fn gen_certs(dir: &Path) -> Result<()> {
    std::fs::create_dir_all(dir)?;
    let not_after = SystemTime::now() + Duration::from_secs(365 * 24 * 60 * 60);
    let mut ca = CertificateParams::default();
    ca.distinguished_name
        .push(DnType::CommonName, "kubernetes-cedar-authorizer-ca");
    ca.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    ca.key_usages = vec![KeyUsagePurpose::KeyCertSign, KeyUsagePurpose::CrlSign];
    ca.not_after = not_after.into();
    let ca_key = KeyPair::generate()?;
    let ca_cert = ca.self_signed(&ca_key)?;
    let mut server =
        CertificateParams::new(vec!["127.0.0.1".to_string(), "localhost".to_string()])?;
    server
        .distinguished_name
        .push(DnType::CommonName, "kubernetes-cedar-authorizer");
    server.not_after = not_after.into();
    let key = KeyPair::generate()?;
    let cert = server.signed_by(&key, &ca_cert, &ca_key)?;
    std::fs::write(dir.join("ca.crt"), ca_cert.pem())?;
    std::fs::write(dir.join("ca.key"), ca_key.serialize_pem())?;
    std::fs::write(dir.join("server.crt"), cert.pem())?;
    let key_path = dir.join("server.key");
    std::fs::write(&key_path, key.serialize_pem())?;
    // read inside the node by another user; the key is a throwaway
    std::fs::set_permissions(&key_path, std::fs::Permissions::from_mode(0o644))?;
    Ok(())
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
        ],
        "users": [
            {
                "name": "apiserver",
                "user": {},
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
/// the users it is asked about.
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
        containerd = vec!["[plugins.\"io.containerd.grpc.v1.cri\".containerd.runtimes.runc.options]\n  SystemdCgroup = false"];
    }
    // kind publishes the port of the API server on 127.0.0.1 only, which is its default.
    json!({
        "kind": "Cluster",
        "apiVersion": "kind.x-k8s.io/v1alpha4",
        "name": name,
        "featureGates": {
            "AuthorizeNodeWithSelectors": true,
            "AuthorizeWithSelectors": true,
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

/// The static pod of the webhook. `image` pins the exact image (its id), and `files` identifies the policies and the
/// schema it reads at start, so the kubelet recreates the pod when either changes.
fn webhook_pod(image: &str, files: &str, env: &BTreeMap<&str, String>) -> Value {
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
                    "image": image,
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
    /// AUTHORIZATION_RESPONSE_TYPE of the webhook
    pub response_type: String,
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
    /// made with the same kind configuration, and waits until the webhook is ready. Every run writes the
    /// configuration, the policies and the schema, and loads the webhook image; the webhook restarts only when its
    /// image, policies or schema changed. A cluster that cannot be reused is an error: `stop` deletes it.
    pub async fn start(&self) -> Result<()> {
        let cfg = &self.cfg;
        let kind_cfg = serde_json::to_string(&kind_config(
            &cfg.name,
            &cfg.node_image,
            &self.hostdir,
            cgroup_v1(),
        ))?;
        let cfg_path = cfg.workdir.join("kind-config.json");
        let kind_env = self.kind_env();
        let reuse = self.exists().await?;
        if reuse {
            let same_config = std::fs::read_to_string(&cfg_path).ok().as_deref() == Some(&kind_cfg);
            let running = sh(
                &["docker", "inspect", "-f", "{{.State.Running}}", &self.node],
                false,
                60,
                &[],
            )
            .await?
            .stdout
                == "true\n";
            if !same_config || !running || !self.hostdir.join("certs/ca.crt").exists() {
                bail!(
                    "a kind cluster named {} exists, but it is not running or was not made from {} with this \
                     configuration (node image, mounts, cgroup settings); delete it first with `make kind-delete` \
                     (the `stop` command)",
                    cfg.name,
                    cfg.workdir.display()
                );
            }
        } else {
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
        }
        // kind skips an image that the node already has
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
        // The image id, which the kubelet resolves for an image that `kind load` brought in. The image has no
        // registry digest in the node, so `<name>@sha256:<digest>` would not be found.
        let image_id = sh(
            &[
                "docker",
                "image",
                "inspect",
                "-f",
                "{{.Id}}",
                &cfg.webhook_image,
            ],
            true,
            60,
            &[],
        )
        .await?
        .stdout
        .trim()
        .to_string();
        let env = BTreeMap::from([
            ("TLS_CERT_PATH", format!("{NODE_DIR}/certs/server.crt")),
            ("TLS_KEY_PATH", format!("{NODE_DIR}/certs/server.key")),
            (
                "CEDAR_SCHEMA_FILE",
                format!("{NODE_DIR}/schema.cedarschema"),
            ),
            ("CEDAR_POLICY_FILE", format!("{NODE_DIR}/policy.cedar")),
            ("AUTHORIZATION_RESPONSE_TYPE", cfg.response_type.clone()),
            ("PORT", "8443".to_string()),
        ]);
        let pod = serde_json::to_string(&webhook_pod(&image_id, &self.files_hash()?, &env))?;
        let current = sh(
            &["docker", "exec", &self.node, "cat", MANIFEST],
            false,
            60,
            &[],
        )
        .await?;
        if !(current.ok && current.stdout == pod) {
            if current.ok {
                // the old webhook must stop first, or the wait below would see it ready
                sh(
                    &["docker", "exec", &self.node, "rm", MANIFEST],
                    true,
                    60,
                    &[],
                )
                .await?;
                self.wait_webhook_gone(120).await?;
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
        }
        self.wait_webhook(240).await
    }

    /// Whether kind has a cluster of this name.
    async fn exists(&self) -> Result<bool> {
        let out = sh(&["kind", "get", "clusters"], true, 60, &[]).await?;
        Ok(out.stdout.lines().any(|l| l == self.cfg.name))
    }

    /// Identifies the policies and the schema in the mounted directory, which the webhook reads at start.
    fn files_hash(&self) -> Result<String> {
        let mut h = DefaultHasher::new();
        for f in ["policy.cedar", "schema.cedarschema"] {
            h.write(&std::fs::read(self.hostdir.join(f))?);
            h.write_u8(0);
        }
        Ok(format!("{:016x}", h.finish()))
    }

    /// The body of the answer to a request that the node makes to the webhook, None when it did not answer.
    async fn node_curl(&self, path: &str, timeout: u64) -> Option<String> {
        let (t, ca, url) = (
            timeout.to_string(),
            format!("{NODE_DIR}/certs/ca.crt"),
            format!("https://127.0.0.1:8443{path}"),
        );
        let r = sh(
            &[
                "docker",
                "exec",
                &self.node,
                "curl",
                "-s",
                "--max-time",
                &t,
                "--cacert",
                &ca,
                &url,
            ],
            false,
            600,
            &[],
        )
        .await
        .ok()?;
        r.ok.then_some(r.stdout)
    }

    /// Waits until the webhook no longer answers, after its manifest was removed.
    async fn wait_webhook_gone(&self, timeout: u64) -> Result<()> {
        let end = Instant::now() + Duration::from_secs(timeout);
        while self.node_curl("/readyz", 2).await.is_some() {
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
        let end = Instant::now() + Duration::from_secs(timeout);
        while Instant::now() < end {
            if self.node_curl("/readyz", 5).await.is_some() {
                return Ok(());
            }
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
        bail!("the webhook did not become ready on https://127.0.0.1:8443/readyz inside the node")
    }

    /// Loads another policy set: the webhook reads its policies once at start, so it is restarted.
    pub async fn set_policies(&mut self, policy_file: &Path) -> Result<()> {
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
        sh(
            &["docker", "exec", &self.node, "mv", PARKED, MANIFEST],
            true,
            600,
            &[],
        )
        .await?;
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
}
