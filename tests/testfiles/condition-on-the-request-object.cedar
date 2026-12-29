// A condition on the object of the request: a writer may create a secret of type Opaque only.

// Create a secret of type Opaque.
permit(
    principal is k8s::User,
    action == k8s::Action::"create",
    resource is core::secrets
) when {
    principal.groups.contains("writers") &&
    resource has request.v1.type &&
    resource.request.v1.type == "Opaque"
};
