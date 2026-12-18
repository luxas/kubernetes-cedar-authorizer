// A policy that reads the metadata of the Namespace of a write, on the generated schema with namespaceMetadata
// (namespace.yaml sets namespace_metadata). The webhook reads the Namespace from the API server at
// /conditionsreview.

// e2e-namespace-labels may create configmaps in a namespace with the label configmaps-allowed: "true".
permit (
    principal is k8s::User,
    action == k8s::Action::"create",
    resource is core::configmaps
) when {
    principal.username == "e2e-namespace-labels" &&
    resource has namespaceMetadata.labels &&
    resource.namespaceMetadata.labels.hasTag("configmaps-allowed") &&
    resource.namespaceMetadata.labels.getTag("configmaps-allowed") == "true"
};
