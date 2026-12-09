"""Cluster lifecycle for the kind end-to-end harness: certificates, configuration, kind, webhook."""

import base64
import json
import os
import shutil
import subprocess
import time

HERE = os.path.dirname(os.path.abspath(__file__))
E2E = os.path.dirname(HERE)

# Mounted into the node at /kca (host directory). The real webhook finds its files here.
NODE_DIR = "/kca"


def sh(*cmd, check=True, input=None, capture=True, timeout=600, env=None):
    r = subprocess.run(cmd, input=input, text=True, capture_output=capture, timeout=timeout, env=env)
    if check and r.returncode != 0:
        raise RuntimeError(f"{' '.join(cmd)} failed ({r.returncode}):\n{r.stdout}\n{r.stderr}")
    return r


def load_versions():
    """Read versions.env (KEY=value lines, with ${VAR:-default} for the two overridable ones)."""
    v = {}
    for line in open(os.path.join(E2E, "versions.env")):
        line = line.strip()
        if not line or line.startswith("#"):
            continue
        k, _, val = line.partition("=")
        if val.startswith("${") and ":-" in val:
            name, _, default = val[2:-1].partition(":-")
            val = os.environ.get(name, default)
        v[k] = val
    return v


def gen_certs(certdir):
    """Test certificates are generated at run time: a CA and a server certificate for 127.0.0.1."""
    os.makedirs(certdir, exist_ok=True)
    p = lambda n: os.path.join(certdir, n)
    sh("openssl", "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "2", "-subj", "/CN=kca-e2e-ca",
       "-keyout", p("ca.key"), "-out", p("ca.crt"))
    sh("openssl", "req", "-newkey", "rsa:2048", "-nodes", "-subj", "/CN=kca-e2e-webhook",
       "-keyout", p("server.key"), "-out", p("server.csr"))
    with open(p("san.cnf"), "w") as f:
        f.write("subjectAltName=IP:127.0.0.1,DNS:localhost\n")
    sh("openssl", "x509", "-req", "-in", p("server.csr"), "-CA", p("ca.crt"), "-CAkey", p("ca.key"),
       "-CAcreateserial", "-days", "2", "-extfile", p("san.cnf"), "-out", p("server.crt"))
    os.chmod(p("server.key"), 0o644)  # the webhook runs as another user in the node; the key is a throwaway
    # the API server's client certificate for the webhook (the real webhook requires one when it has a client CA)
    sh("openssl", "req", "-newkey", "rsa:2048", "-nodes", "-subj", "/CN=kca-e2e-apiserver",
       "-keyout", p("client.key"), "-out", p("client.csr"))
    with open(p("client.cnf"), "w") as f:
        f.write("extendedKeyUsage=clientAuth\n")
    sh("openssl", "x509", "-req", "-in", p("client.csr"), "-CA", p("ca.crt"), "-CAkey", p("ca.key"),
       "-CAcreateserial", "-days", "2", "-extfile", p("client.cnf"), "-out", p("client.crt"))
    os.chmod(p("client.key"), 0o644)  # read by the API server in the node and by curl through docker exec


def webhook_kubeconfig():
    cluster = lambda path: {"server": f"https://127.0.0.1:8443{path}", "certificate-authority": f"{NODE_DIR}/certs/ca.crt"}
    return {
        "apiVersion": "v1", "kind": "Config",
        "clusters": [{"name": "authorize", "cluster": cluster("/authorize")},
                     {"name": "conditions", "cluster": cluster("/conditionsreview")}],
        "users": [{"name": "apiserver", "user": {"client-certificate": f"{NODE_DIR}/certs/client.crt",
                                                  "client-key": f"{NODE_DIR}/certs/client.key"}}],
        "contexts": [{"name": "default", "context": {"cluster": "authorize", "user": "apiserver"}},
                     {"name": "conditions", "context": {"cluster": "conditions", "user": "apiserver"}}],
        "current-context": "default",
    }


def authorization_configuration(conditions_review):
    """Structured authorization configuration: the Cedar webhook sits between Node and RBAC.

    Only requests of users named e2e-*, and of the service accounts of the e2e namespace, are sent
    to the webhook, so that the control plane never depends on it. failurePolicy Deny makes an unreachable webhook fail closed for those users.
    """
    webhook = {
        "timeout": "5s",
        "subjectAccessReviewVersion": "v1",
        "matchConditionSubjectAccessReviewVersion": "v1",
        "failurePolicy": "Deny",
        "authorizedTTL": "1ms",
        "unauthorizedTTL": "1ms",
        "connectionInfo": {"type": "KubeConfigFile", "kubeConfigFile": f"{NODE_DIR}/webhook-kubeconfig.json"},
        "matchConditions": [{"expression": "request.user.startsWith('e2e-') || request.user.startsWith('system:serviceaccount:e2e-ns:')"}],
    }
    if conditions_review:
        webhook["conditionsReview"] = {"version": "v1alpha1", "kubeConfigContextName": "conditions"}
    return {
        "apiVersion": "apiserver.config.k8s.io/v1", "kind": "AuthorizationConfiguration",
        "authorizers": [{"type": "Node", "name": "node"},
                        {"type": "Webhook", "name": "cedar", "webhook": webhook},
                        {"type": "RBAC", "name": "rbac"}],
    }


def cgroup_v1():
    return not os.path.exists("/sys/fs/cgroup/cgroup.controllers")


def kind_config(name, node_image, hostdir, profile):
    api_extra = [{"name": "authorization-config", "value": f"{NODE_DIR}/authorization-config.json"}]
    if profile == "gate-off":
        api_extra.append({"name": "feature-gates", "value": "ConditionalAuthorization=false"})
    else:
        api_extra.append({"name": "feature-gates", "value": "ConditionalAuthorization=true"})
    if profile == "enforcer-off":
        api_extra.append({"name": "disable-admission-plugins", "value": "AuthorizationConditionsEnforcer"})
    patch = {
        "kind": "ClusterConfiguration",
        "apiServer": {"extraArgs": api_extra,
                      "extraVolumes": [{"name": "kca", "hostPath": NODE_DIR, "mountPath": NODE_DIR, "readOnly": True}]},
    }
    kubelet, containerd = {"kind": "KubeletConfiguration"}, []
    if cgroup_v1():
        # On a cgroup v1 host the kubelet must be allowed to start (failCgroupV1), and the systemd
        # cgroup driver fails to create kubelet-kubepods.slice inside the kind node, so both the
        # kubelet and containerd use cgroupfs. cgroup v2 hosts keep kind's defaults.
        kubelet.update({"failCgroupV1": False, "cgroupDriver": "cgroupfs"})
        containerd = ['[plugins."io.containerd.grpc.v1.cri".containerd.runtimes.runc.options]\n  SystemdCgroup = false']
    return {
        "kind": "Cluster", "apiVersion": "kind.x-k8s.io/v1alpha4", "name": name,
        # The API server port is published on the loopback interface only.
        "networking": {"apiServerAddress": "127.0.0.1", "apiServerPort": 0},
        "nodes": [{"role": "control-plane", "image": node_image,
                   "extraMounts": [{"hostPath": hostdir, "containerPath": NODE_DIR}],
                   "kubeadmConfigPatches": [json.dumps(patch), json.dumps(kubelet)]}],
        "containerdConfigPatches": containerd,
    }


def webhook_pod(image, env, args, name="cedar-authorizer-webhook", port=8443):
    envs = [{"name": k, "value": v} for k, v in env.items()]
    return {
        "apiVersion": "v1", "kind": "Pod",
        "metadata": {"name": name, "namespace": "kube-system"},
        "spec": {
            "hostNetwork": True, "priorityClassName": "system-node-critical",
            "containers": [{
                "name": name, "image": image, "imagePullPolicy": "IfNotPresent", "env": envs, "args": args,
                # a TCP probe: the kubelet cannot present the client certificate the webhook may require
                "readinessProbe": {"tcpSocket": {"host": "127.0.0.1", "port": port}, "periodSeconds": 1},
                "volumeMounts": [{"name": "kca", "mountPath": NODE_DIR, "readOnly": True}],
            }],
            "volumes": [{"name": "kca", "hostPath": {"path": NODE_DIR, "type": "Directory"}}],
        },
    }


class Cluster:
    def __init__(self, workdir, profile="active", webhook_image=None, webhook_args=None, extra_env=None, fixture_image=None):
        self.v = load_versions()
        self.name = self.v["CLUSTER_NAME"]
        self.node = f"{self.name}-control-plane"
        self.workdir = workdir
        self.hostdir = os.path.join(workdir, "kca")
        self.profile = profile
        self.webhook_image = webhook_image
        self.webhook_args = webhook_args or []
        self.extra_env = extra_env or {}
        self.fixture_image = fixture_image
        self.counter_base = {}
        self.kubeconfig = os.path.join(workdir, "kubeconfig.json")
        # kind writes the cluster's credentials to $KUBECONFIG; keep them in the work directory so
        # that the user's ~/.kube/config (and its current-context) is never touched.
        self.kind_env = dict(os.environ, KUBECONFIG=os.path.join(workdir, "kind.kubeconfig"))

    def write_json(self, rel, obj):
        with open(os.path.join(self.hostdir, rel), "w") as f:
            json.dump(obj, f, indent=1)

    def up(self, policies_dir=None, schema_file=None, standin_rules=None, resource_types_file=None):
        shutil.rmtree(self.workdir, ignore_errors=True)
        os.makedirs(self.hostdir)
        os.chmod(self.workdir, 0o700)  # the throwaway server key below is world-readable for the node only
        gen_certs(os.path.join(self.hostdir, "certs"))
        self.write_json("webhook-kubeconfig.json", webhook_kubeconfig())
        self.write_json("authorization-config.json", authorization_configuration(self.profile != "gate-off"))
        if policies_dir:
            shutil.copytree(policies_dir, os.path.join(self.hostdir, "policies"))
        if schema_file:
            shutil.copy(schema_file, os.path.join(self.hostdir, "schema.cedarschema"))
        if resource_types_file:
            shutil.copy(resource_types_file, os.path.join(self.hostdir, "resource-types.json"))
        if standin_rules is not None:
            self.write_json("standin-rules.json", standin_rules)
        cfg = os.path.join(self.workdir, "kind-config.json")
        with open(cfg, "w") as f:
            json.dump(kind_config(self.name, self.v["NODE_IMAGE"], self.hostdir, self.profile), f)
        sh("kind", "delete", "cluster", "--name", self.name, check=False, env=self.kind_env)
        sh("kind", "create", "cluster", "--config", cfg, "--wait", "180s", timeout=900, env=self.kind_env)
        sh("kind", "load", "docker-image", self.webhook_image, "--name", self.name, timeout=600, env=self.kind_env)
        env = {"TLS_CERT_PATH": f"{NODE_DIR}/certs/server.crt", "TLS_KEY_PATH": f"{NODE_DIR}/certs/server.key",
               "LISTEN_ADDR": "127.0.0.1:8443", "CEDAR_SCHEMA_FILE": f"{NODE_DIR}/schema.cedarschema",
               "CEDAR_POLICY_DIR": f"{NODE_DIR}/policies"}
        if standin_rules is not None:
            env["STANDIN_RULES_FILE"] = f"{NODE_DIR}/standin-rules.json"
        if resource_types_file:
            env["CEDAR_RESOURCE_TYPES_FILE"] = f"{NODE_DIR}/resource-types.json"
            env["CEDAR_CLIENT_CA_FILE"] = f"{NODE_DIR}/certs/ca.crt"  # the API server must present a client certificate
        env.update(self.extra_env)
        manifest = os.path.join(self.workdir, "webhook-pod.json")
        with open(manifest, "w") as f:
            json.dump(webhook_pod(self.webhook_image, env, self.webhook_args), f)
        sh("docker", "cp", manifest, f"{self.node}:/etc/kubernetes/manifests/cedar-authorizer-webhook.json")
        if self.fixture_image:
            # CRD conversion fixture (ScalableWidget), the same binary in convert mode on port 8444.
            if self.fixture_image != self.webhook_image:
                sh("kind", "load", "docker-image", self.fixture_image, "--name", self.name, timeout=600, env=self.kind_env)
            fenv = {"STANDIN_MODE": "convert", "LISTEN_ADDR": "127.0.0.1:8444",
                    "TLS_CERT_PATH": env["TLS_CERT_PATH"], "TLS_KEY_PATH": env["TLS_KEY_PATH"]}
            fmanifest = os.path.join(self.workdir, "conversion-pod.json")
            with open(fmanifest, "w") as f:
                json.dump(webhook_pod(self.fixture_image, fenv, [], "conversion-fixture", 8444), f)
            sh("docker", "cp", fmanifest, f"{self.node}:/etc/kubernetes/manifests/conversion-fixture.json")
        self.wait_webhook()
        kc = sh("kubectl", "config", "view", "--raw", "-o", "json", "--kubeconfig", self.kind_env["KUBECONFIG"]).stdout
        with open(self.kubeconfig, "w") as f:
            f.write(kc)

    def node_curl(self, path, timeout=5):
        r = sh("docker", "exec", self.node, "curl", "-s", "--max-time", str(timeout), "--cacert", f"{NODE_DIR}/certs/ca.crt",
               "--cert", f"{NODE_DIR}/certs/client.crt", "--key", f"{NODE_DIR}/certs/client.key",
               f"https://127.0.0.1:8443{path}", check=False)
        return r.stdout if r.returncode == 0 else None

    def wait_webhook(self, timeout=240):
        end = time.time() + timeout
        while time.time() < end:
            if self.node_curl("/readyz") is not None:
                return
            time.sleep(2)
        raise RuntimeError("the webhook did not become ready on https://127.0.0.1:8443/readyz inside the node")

    MANIFEST = "/etc/kubernetes/manifests/cedar-authorizer-webhook.json"
    PARKED = "/root/cedar-authorizer-webhook.json"

    def webhook_down(self, timeout=120):
        """Stop the webhook (the kubelet removes the static pod when its manifest goes away).
        Its review counters restart from zero, so they are carried over first."""
        c = self.counters()
        if c and "conditionsReviewsByUser" in c:
            for k, v in c["conditionsReviewsByUser"].items():
                self.counter_base[k] = self.counter_base.get(k, 0) + v
        sh("docker", "exec", self.node, "mv", self.MANIFEST, self.PARKED)
        end = time.time() + timeout
        while time.time() < end:
            if self.node_curl("/readyz", timeout=2) is None:
                return
            time.sleep(1)
        raise RuntimeError("the webhook is still answering after its manifest was removed")

    def webhook_up(self):
        r = sh("docker", "exec", self.node, "test", "-e", self.PARKED, check=False)
        if r.returncode == 0:
            sh("docker", "exec", self.node, "mv", self.PARKED, self.MANIFEST)
        self.wait_webhook()

    def etcdctl(self, *args):
        """etcdctl inside the etcd static pod, with the node's etcd client certificates."""
        cid = sh("docker", "exec", self.node, "crictl", "ps", "-q", "--name", "^etcd$").stdout.strip().splitlines()[0]
        return sh("docker", "exec", self.node, "crictl", "exec", cid, "etcdctl",
                  "--endpoints=https://127.0.0.1:2379", "--cacert=/etc/kubernetes/pki/etcd/ca.crt",
                  "--cert=/etc/kubernetes/pki/etcd/server.crt", "--key=/etc/kubernetes/pki/etcd/server.key", *args)

    def counters(self):
        """The webhook's counters plus those of its earlier processes in this run."""
        out = self.node_curl("/debug/counters")
        if not out:
            return None
        c = json.loads(out)
        if "conditionsReviewsByUser" in c:
            for k, v in self.counter_base.items():
                c["conditionsReviewsByUser"][k] = c["conditionsReviewsByUser"].get(k, 0) + v
        return c

    def down(self):
        sh("kind", "delete", "cluster", "--name", self.name, check=False, env=self.kind_env)
