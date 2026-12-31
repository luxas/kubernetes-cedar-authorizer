//! The Namespace of a write, for the conditions that read it at `/conditionsreview`: `resource.namespaceMetadata`
//! of a type that declares it, and the attributes of the namespace entity of the generated schema
//! (`resource.namespace.name`, `.metadata`). Core does no I/O: the caller looks the Namespace up.

use std::future::Future;

/// Where the `metadata` of a Namespace comes from.
pub trait NamespaceSource: Send + Sync {
    /// The `metadata` of the Namespace, as JSON.
    fn metadata(
        &self,
        namespace: &str,
    ) -> impl Future<Output = Result<serde_json::Value, LookupError>> + Send;
}

/// Why the Namespace could not be read. Each one makes the conditions review the failure decision of its map.
#[derive(Debug, thiserror::Error)]
pub enum LookupError {
    #[error("this webhook has no credential to read Namespaces")]
    NoSource,
    #[error("the Namespace does not exist")]
    NotFound,
    #[error("the lookup of the Namespace timed out")]
    Timeout,
    #[error("the lookup of the Namespace failed: {0}")]
    Failed(String),
}

/// No source: every lookup fails.
pub struct NoNamespaceSource;

impl NamespaceSource for NoNamespaceSource {
    async fn metadata(&self, _namespace: &str) -> Result<serde_json::Value, LookupError> {
        Err(LookupError::NoSource)
    }
}
