//! The Namespace of a write, read from the API server for `/conditionsreview`: one direct, uncached `GET` per
//! review that needs it, with the credential of the kubeconfig at `KUBECONFIG`. The webhook's user needs `get` on
//! `namespaces` (localdev/webhook-rbac.yaml).
//! shortcut: no cache; add an informer when a lookup per review costs too much.

use std::time::Duration;

use k8s_openapi::api::core::v1::Namespace;
use kca_core::namespaces::{LookupError, NamespaceSource};

/// Below the timeout of the conditions review: 3s in the local flow
/// (`localdev/apiserver-authz-config-with-webhook.yaml`), 10s in the kind harness.
const TIMEOUT: Duration = Duration::from_secs(2);

/// The API server's Namespaces, or none without a credential.
pub struct Namespaces(Option<kube::Client>);

impl Namespaces {
    /// No source: every lookup fails.
    pub fn none() -> Self {
        Self(None)
    }

    /// The client of the kubeconfig at `KUBECONFIG`; without that variable, no source, so that the webhook never
    /// picks up another credential of its environment.
    pub async fn from_env() -> Result<Self, Box<dyn std::error::Error>> {
        if std::env::var_os("KUBECONFIG").is_none() {
            tracing::warn!(
                "KUBECONFIG is not set: a conditions review that needs the Namespace gets the failure decision"
            );
            return Ok(Self(None));
        }
        let config =
            kube::Config::from_kubeconfig(&kube::config::KubeConfigOptions::default()).await?;
        Ok(Self(Some(kube::Client::try_from(config)?)))
    }
}

impl NamespaceSource for Namespaces {
    async fn metadata(&self, namespace: &str) -> Result<serde_json::Value, LookupError> {
        let Some(client) = &self.0 else {
            return Err(LookupError::NoSource);
        };
        let api = kube::Api::<Namespace>::all(client.clone());
        match tokio::time::timeout(TIMEOUT, api.get(namespace)).await {
            Err(_) => Err(LookupError::Timeout),
            Ok(Err(kube::Error::Api(e))) if e.code == 404 => Err(LookupError::NotFound),
            Ok(Err(e)) => Err(LookupError::Failed(e.to_string())),
            Ok(Ok(found)) => {
                serde_json::to_value(found.metadata).map_err(|e| LookupError::Failed(e.to_string()))
            }
        }
    }
}
