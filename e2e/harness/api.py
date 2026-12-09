"""A minimal Kubernetes API client (standard library only) that acts as the admin and impersonates users."""

import base64
import http.client
import json
import os
import ssl
import tempfile
import urllib.parse


def deep_merge(dst, src):
    for k, v in src.items():
        if isinstance(v, dict) and isinstance(dst.get(k), dict):
            deep_merge(dst[k], v)
        else:
            dst[k] = v
    return dst


class Response:
    def __init__(self, status, body):
        self.status = status
        self.body = body

    @property
    def message(self):
        if isinstance(self.body, dict):
            return self.body.get("message", "")
        return str(self.body)

    @property
    def outcome(self):
        if 200 <= self.status < 300:
            return "allowed"
        if self.status == 403:
            return "forbidden"
        return f"status-{self.status}"


class Api:
    def __init__(self, kubeconfig_json_path, tmpdir):
        kc = json.load(open(kubeconfig_json_path))
        cluster = kc["clusters"][0]["cluster"]
        user = kc["users"][0]["user"]
        u = urllib.parse.urlparse(cluster["server"])
        self.host, self.port = u.hostname, u.port
        assert self.host in ("127.0.0.1", "localhost"), f"refusing a non-loopback API server {self.host}"
        files = {}
        for key, blob in (("ca", cluster["certificate-authority-data"]), ("crt", user["client-certificate-data"]),
                          ("key", user["client-key-data"])):
            path = os.path.join(tmpdir, f"api-{key}.pem")
            fd = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
            with os.fdopen(fd, "wb") as f:
                f.write(base64.b64decode(blob))
            files[key] = path
        self.ctx = ssl.create_default_context(cafile=files["ca"])
        self.ctx.load_cert_chain(files["crt"], files["key"])

    def request(self, method, path, body=None, user=None, groups=(), content_type="application/json", timeout=60, extra=None):
        headers = [("Accept", "application/json")]
        if user:
            headers.append(("Impersonate-User", user))
        for g in groups:
            headers.append(("Impersonate-Group", g))
        for k, vals in (extra or {}).items():
            for v in vals:
                headers.append(("Impersonate-Extra-" + urllib.parse.quote(k, safe=""), v))
        data = None
        if body is not None:
            data = json.dumps(body).encode()
            headers.append(("Content-Type", content_type))
        conn = http.client.HTTPSConnection(self.host, self.port, context=self.ctx, timeout=timeout)
        try:
            conn.putrequest(method, path)
            for k, v in headers:
                conn.putheader(k, v)
            if data is not None:
                conn.putheader("Content-Length", str(len(data)))
            conn.endheaders(data)
            resp = conn.getresponse()
            raw = resp.read()
        finally:
            conn.close()
        try:
            parsed = json.loads(raw) if raw else {}
        except ValueError:
            parsed = {"message": raw.decode(errors="replace")}
        return Response(resp.status, parsed)


def resource_path(group, version, resource, namespace=None, name=None, subresource=None):
    base = f"/api/{version}" if not group else f"/apis/{group}/{version}"
    if namespace:
        base += f"/namespaces/{namespace}"
    base += f"/{resource}"
    if name:
        base += f"/{name}"
    if subresource:
        base += f"/{subresource}"
    return base
