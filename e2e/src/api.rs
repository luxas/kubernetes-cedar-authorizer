//! A minimal Kubernetes API client that acts as the admin and impersonates users.

use std::path::Path;
use std::time::Duration;

use anyhow::{bail, Context, Result};
use http_body_util::BodyExt;
use kube::client::Body;
use kube::config::{KubeConfigOptions, Kubeconfig};
use kube::{Client, Config};
use serde_json::Value;

pub struct Response {
    pub status: u16,
    pub body: Value,
}

impl Response {
    pub fn message(&self) -> String {
        match &self.body {
            Value::Object(o) => o
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            other => other.to_string(),
        }
    }

    /// `allowed` for 2xx, `forbidden` for 403, else `status-<code>`.
    pub fn outcome(&self) -> String {
        match self.status {
            200..=299 => "allowed".into(),
            403 => "forbidden".into(),
            s => format!("status-{s}"),
        }
    }
}

pub struct Api {
    client: Client,
}

impl Api {
    /// Reads the credentials of the admin from the kubeconfig that kind wrote.
    pub async fn new(kubeconfig: &Path) -> Result<Api> {
        let kc = Kubeconfig::read_from(kubeconfig).context("reading the kind kubeconfig")?;
        let config = Config::from_custom_kubeconfig(kc, &KubeConfigOptions::default()).await?;
        let host = config.cluster_url.host().unwrap_or_default().to_string();
        if host != "127.0.0.1" && host != "localhost" {
            bail!("refusing a non-loopback API server {host}");
        }
        Ok(Api {
            client: Client::try_from(config)?,
        })
    }

    /// Sends the request as `user` with `groups` (impersonation) or, without a user, as the admin.
    pub async fn request(
        &self,
        method: &str,
        path: &str,
        body: Option<&Value>,
        user: Option<&str>,
        groups: &[String],
        content_type: &str,
    ) -> Result<Response> {
        let mut req = http::Request::builder()
            .method(method)
            .uri(path)
            .header("Accept", "application/json");
        if let Some(user) = user {
            req = req.header("Impersonate-User", user);
        }
        for g in groups {
            req = req.header("Impersonate-Group", g);
        }
        let data = match body {
            Some(b) => {
                req = req.header("Content-Type", content_type);
                serde_json::to_vec(b)?
            }
            None => Vec::new(),
        };
        let req = req.body(Body::from(data))?;
        let (status, raw) = tokio::time::timeout(Duration::from_secs(60), async {
            let resp = self.client.send(req).await?;
            let status = resp.status().as_u16();
            let raw = resp.into_body().collect().await?.to_bytes();
            anyhow::Ok((status, raw))
        })
        .await
        .context("the API server did not answer in 60s")??;
        let body = if raw.is_empty() {
            Value::Object(Default::default())
        } else {
            serde_json::from_slice(&raw)
                .unwrap_or_else(|_| serde_json::json!({"message": String::from_utf8_lossy(&raw)}))
        };
        Ok(Response { status, body })
    }
}

pub fn resource_path(
    group: &str,
    version: &str,
    resource: &str,
    namespace: Option<&str>,
    name: Option<&str>,
    subresource: Option<&str>,
) -> String {
    let mut p = if group.is_empty() {
        format!("/api/{version}")
    } else {
        format!("/apis/{group}/{version}")
    };
    for (prefix, part) in [
        ("/namespaces/", namespace),
        ("/", Some(resource)),
        ("/", name),
        ("/", subresource),
    ] {
        if let Some(part) = part.filter(|s| !s.is_empty()) {
            p.push_str(prefix);
            p.push_str(part);
        }
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths() {
        assert_eq!(
            resource_path("", "v1", "pods", Some("ns"), Some("p"), Some("log")),
            "/api/v1/namespaces/ns/pods/p/log"
        );
        assert_eq!(
            resource_path("apps", "v1", "deployments", None, None, None),
            "/apis/apps/v1/deployments"
        );
    }

    #[test]
    fn outcomes() {
        let r = |status| Response {
            status,
            body: Value::Null,
        };
        assert_eq!(r(201).outcome(), "allowed");
        assert_eq!(r(403).outcome(), "forbidden");
        assert_eq!(r(404).outcome(), "status-404");
    }
}
