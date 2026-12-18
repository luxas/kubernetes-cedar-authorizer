// deletecollection is decided from its selectors, like list and watch: the user may delete, in one request, the
// configmaps that carry its own name in the owner label.
permit (
    principal is k8s::User,
    action == k8s::Action::"deletecollection",
    resource is core::configmaps
) when {
    principal.username == "e2e-janitor" &&
    resource has stored.metadata.labels &&
    resource.stored.metadata.labels.hasTag("owner") &&
    resource.stored.metadata.labels.getTag("owner") == principal.username
};
