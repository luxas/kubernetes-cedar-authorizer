"""Cluster lifecycle for the kind end-to-end harness: certificates, configuration, kind, webhook.

The cluster runs a Kubernetes node image built from the conditional_authz_4 branch of
https://github.com/luxas/kubernetes (make node-image). The webhook runs as a static pod and answers
the API server's SubjectAccessReviews on https://127.0.0.1:8443/authorize.
"""

import json
import os
import shutil
import subprocess
import time

HERE = os.path.dirname(os.path.abspath(__file__))
E2E = os.path.dirname(HERE)
REPO = os.path.dirname(E2E)

# Mounted into the node at /kca (host directory); the webhook finds its files here.
NODE_DIR = "/kca"
MANIFEST = "/etc/kubernetes/manifests/cedar-authorizer-webhook.json"
PARKED = "/root/cedar-authorizer-webhook.json"


def sh(*cmd, check=True, input=None, timeout=600, env=None):
    r = subprocess.run(cmd, input=input, text=True, capture_output=True, timeout=timeout, env=env)
    if check and r.returncode != 0:
        raise RuntimeError(f"{' '.join(cmd)} failed ({r.returncode}):\n{r.stdout}\n{r.stderr}")
    return r


def cgroup_v1():
    return not os.path.exists("/sys/fs/cgroup/cgroup.controllers")


def gen_certs(certdir):
    """Throwaway certificates, made at every run: a CA and a server certificate for 127.0.0.1."""
    os.makedirs(certdir, exist_ok=True)
    p = lambda n: os.path.join(certdir, n)
    sh("openssl", "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "2", "-subj", "/CN=e2e-ca",
       "-keyout", p("ca.key"), "-out", p("ca.crt"))
    sh("openssl", "req", "-newkey", "rsa:2048", "-nodes", "-subj", "/CN=e2e-webhook",
       "-keyout", p("server.key"), "-out", p("server.csr"))
    with open(p("san.cnf"), "w") as f:
        f.write("subjectAltName=IP:127.0.0.1,DNS:localhost\n")
    sh("openssl", "x509", "-req", "-in", p("server.csr"), "-CA", p("ca.crt"), "-CAkey", p("ca.key"),
       "-CAcreateserial", "-CAserial", p("ca.srl"), "-days", "2", "-extfile", p("san.cnf"), "-out", p("server.crt"))
    os.chmod(p("server.key"), 0o644)  # read inside the node by another user; the key is a throwaway


def webhook_kubeconfig():
    return {
        "apiVersion": "v1", "kind": "Config",
        "clusters": [{"name": "cedar", "cluster": {"server": "https://127.0.0.1:8443/authorize",
                                                   "certificate-authority": f"{NODE_DIR}/certs/ca.crt"}}],
        "users": [{"name": "apiserver", "user": {}}],
        "contexts": [{"name": "default", "context": {"cluster": "cedar", "user": "apiserver"}}],
        "current-context": "default",
    }


def authorization_configuration():
    """The Cedar webhook sits between Node and RBAC.

    Only users named e2e-* (and the service accounts of namespace e2e-ns) are sent to the webhook, so the
    control plane never depends on it. failurePolicy Deny makes an unreachable webhook fail closed for them.
    """
    return {
        "apiVersion": "apiserver.config.k8s.io/v1", "kind": "AuthorizationConfiguration",
        "authorizers": [
            {"type": "Node", "name": "node"},
            {"type": "Webhook", "name": "cedar", "webhook": {
                "timeout": "10s", "subjectAccessReviewVersion": "v1", "matchConditionSubjectAccessReviewVersion": "v1",
                "failurePolicy": "Deny", "authorizedTTL": "1ms", "unauthorizedTTL": "1ms",
                "connectionInfo": {"type": "KubeConfigFile", "kubeConfigFile": f"{NODE_DIR}/webhook-kubeconfig.json"},
                "matchConditions": [{"expression":
                    "request.user.startsWith('e2e-') || request.user.startsWith('system:serviceaccount:e2e-ns:')"}],
            }},
            {"type": "RBAC", "name": "rbac"},
        ],
    }


def kind_config(name, node_image):
    patch = {
        "kind": "ClusterConfiguration",
        "apiServer": {
            "extraArgs": {"authorization-config": f"{NODE_DIR}/authorization-config.json",
                          "enable-admission-plugins": "AuthorizationConditionsEnforcer"},
            "extraVolumes": [{"name": "kca", "hostPath": NODE_DIR, "mountPath": NODE_DIR, "readOnly": True}],
        },
    }
    kubelet, containerd = {"kind": "KubeletConfiguration"}, []
    if cgroup_v1():
        # A cgroup v1 host: the kubelet of this Kubernetes version refuses to start unless failCgroupV1 is
        # false, and the systemd cgroup driver cannot create its slices inside the kind node, so the kubelet
        # and containerd both use cgroupfs. cgroup v2 hosts keep kind's defaults.
        kubelet.update({"failCgroupV1": False, "cgroupDriver": "cgroupfs"})
        containerd = ['[plugins."io.containerd.grpc.v1.cri".containerd.runtimes.runc.options]\n  SystemdCgroup = false']
    return {
        "kind": "Cluster", "apiVersion": "kind.x-k8s.io/v1alpha4", "name": name,
        "featureGates": {"AuthorizeNodeWithSelectors": True, "AuthorizeWithSelectors": True,
                         "ConditionalAuthorization": True},
        # The API server port is published on the loopback interface only.
        "networking": {"apiServerAddress": "127.0.0.1", "apiServerPort": 0},
        "nodes": [{"role": "control-plane", "image": node_image,
                   "extraMounts": [{"hostPath": "HOSTDIR", "containerPath": NODE_DIR}],
                   "kubeadmConfigPatches": [json.dumps(patch), json.dumps(kubelet)]}],
        "containerdConfigPatches": containerd,
    }


def webhook_pod(image, env):
    return {
        "apiVersion": "v1", "kind": "Pod",
        "metadata": {"name": "cedar-authorizer-webhook", "namespace": "kube-system"},
        "spec": {
            "hostNetwork": True, "priorityClassName": "system-node-critical",
            "containers": [{
                "name": "webhook", "image": image, "imagePullPolicy": "IfNotPresent",
                "env": [{"name": k, "value": v} for k, v in env.items()],
                "readinessProbe": {"tcpSocket": {"host": "127.0.0.1", "port": 8443}, "periodSeconds": 1},
                "volumeMounts": [{"name": "kca", "mountPath": NODE_DIR, "readOnly": True}],
            }],
            "volumes": [{"name": "kca", "hostPath": {"path": NODE_DIR, "type": "Directory"}}],
        },
    }


class Cluster:
    def __init__(self, workdir, name, node_image, webhook_image, schema_file, response_type="cel"):
        self.workdir, self.name, self.node_image = workdir, name, node_image
        self.node = f"{name}-control-plane"
        self.webhook_image, self.schema_file, self.response_type = webhook_image, schema_file, response_type
        self.hostdir = os.path.join(workdir, "kca")
        self.kubeconfig = os.path.join(workdir, "kubeconfig.json")
        # kind writes the cluster's credentials to this file, never to ~/.kube/config
        self.kind_env = dict(os.environ, KUBECONFIG=os.path.join(workdir, "kind.kubeconfig"))
        self.restarts = 0

    def write_json(self, rel, obj):
        with open(os.path.join(self.hostdir, rel), "w") as f:
            json.dump(obj, f, indent=1)

    def up(self):
        shutil.rmtree(self.workdir, ignore_errors=True)
        os.makedirs(self.hostdir)
        os.chmod(self.workdir, 0o700)
        gen_certs(os.path.join(self.hostdir, "certs"))
        self.write_json("webhook-kubeconfig.json", webhook_kubeconfig())
        self.write_json("authorization-config.json", authorization_configuration())
        shutil.copy(self.schema_file, os.path.join(self.hostdir, "schema.cedarschema"))
        open(os.path.join(self.hostdir, "policy.cedar"), "w").close()
        cfg = kind_config(self.name, self.node_image)
        cfg["nodes"][0]["extraMounts"][0]["hostPath"] = self.hostdir
        cfg_path = os.path.join(self.workdir, "kind-config.json")
        with open(cfg_path, "w") as f:
            json.dump(cfg, f)
        sh("kind", "delete", "cluster", "--name", self.name, check=False, env=self.kind_env)
        sh("kind", "create", "cluster", "--config", cfg_path, "--wait", "300s", timeout=900, env=self.kind_env)
        sh("kind", "load", "docker-image", self.webhook_image, "--name", self.name, timeout=600, env=self.kind_env)
        env = {"TLS_CERT_PATH": f"{NODE_DIR}/certs/server.crt", "TLS_KEY_PATH": f"{NODE_DIR}/certs/server.key",
               "CEDAR_SCHEMA_FILE": f"{NODE_DIR}/schema.cedarschema", "CEDAR_POLICY_FILE": f"{NODE_DIR}/policy.cedar",
               "AUTHORIZATION_RESPONSE_TYPE": self.response_type, "PORT": "8443"}
        manifest = os.path.join(self.workdir, "webhook-pod.json")
        with open(manifest, "w") as f:
            json.dump(webhook_pod(self.webhook_image, env), f)
        sh("docker", "cp", manifest, f"{self.node}:{MANIFEST}")
        self.wait_webhook()
        kc = sh("kubectl", "config", "view", "--raw", "-o", "json", "--kubeconfig", self.kind_env["KUBECONFIG"]).stdout
        with open(self.kubeconfig, "w") as f:
            f.write(kc)

    def node_curl(self, path, timeout=5):
        r = sh("docker", "exec", self.node, "curl", "-s", "--max-time", str(timeout), "--cacert", f"{NODE_DIR}/certs/ca.crt",
               f"https://127.0.0.1:8443{path}", check=False)
        return r.stdout if r.returncode == 0 else None

    def wait_webhook(self, timeout=240):
        end = time.time() + timeout
        while time.time() < end:
            if self.node_curl("/readyz") is not None:
                return
            time.sleep(2)
        raise RuntimeError("the webhook did not become ready on https://127.0.0.1:8443/readyz inside the node")

    def set_policies(self, policy_file):
        """Load another policy set: the webhook reads its policies once at start, so it is restarted."""
        shutil.copy(policy_file, os.path.join(self.hostdir, "policy.cedar"))
        sh("docker", "exec", self.node, "mv", MANIFEST, PARKED)
        end = time.time() + 120
        while time.time() < end and self.node_curl("/readyz", timeout=2) is not None:
            time.sleep(1)
        sh("docker", "exec", self.node, "mv", PARKED, MANIFEST)
        self.wait_webhook()
        self.restarts += 1

    def logs(self):
        r = sh("docker", "exec", self.node, "sh", "-c",
               "crictl logs $(crictl ps -a -q --name '^webhook$' | head -1) 2>&1 | tail -200", check=False)
        return r.stdout

    def down(self):
        sh("kind", "delete", "cluster", "--name", self.name, check=False, env=self.kind_env)
