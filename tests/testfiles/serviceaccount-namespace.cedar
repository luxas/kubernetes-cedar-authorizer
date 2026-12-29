// A service account may create pods in its own namespace when the namespace has a label.

// (resource has namespace && resource.namespace.name == "supersecret") ||
forbid (
    principal,
    action in [k8s::Action::"*"], // Testing that the entity hierarchy is correctly propagated to TPE
    resource
)
when
{
    resource has namespace &&
    resource.namespace == "supersecret"
} unless {
    principal has username && principal.username == "superadmin"
};

@allow("unconstrained-apigroup")
permit (
    principal is k8s::ServiceAccount,
    action in [k8s::Action::"create", k8s::Action::"list"], // <- list is a static false, remove it
    resource
)
when
{
    resource.apiGroup == "" &&
    resource.resourceCombined == "pods" &&
    resource has namespace &&
    resource.namespace == principal.serviceAccountNamespace &&
    resource has namespaceMetadata.labels &&
    resource.namespaceMetadata.labels.hasTag("serviceaccounts-allowed") &&
    resource.namespaceMetadata.labels.getTag("serviceaccounts-allowed") == "true"
};

// CEL condition:
// has(namespaceObject.labels) &&
// has(namespaceObject.labels["serviceaccounts-allowed"]) &&
// namespaceObject.labels["serviceaccounts-allowed"] == "true"
