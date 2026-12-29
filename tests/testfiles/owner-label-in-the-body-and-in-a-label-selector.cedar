// The demo of the README for configmaps: alice may create a configmap labelled with her own name as
// owner, and list only those, with a label selector.

@name("Demo configmap write policy")
permit (
    principal is k8s::User,
    action == k8s::Action::"create",
    resource is core::configmaps
) when {
    principal.username == "e2e-alice" &&
    resource has request.metadata.labels &&
    resource.request.metadata.labels.hasTag("owner") &&
    resource.request.metadata.labels.getTag("owner") == principal.username
};

@name("Demo configmap read policy")
permit (
    principal is k8s::User,
    action in [k8s::Action::"list", k8s::Action::"watch"],
    resource is core::configmaps
) when {
    principal.username == "e2e-alice" &&
    resource has stored.metadata.labels &&
    resource.stored.metadata.labels.hasTag("owner") &&
    resource.stored.metadata.labels.getTag("owner") == principal.username
};
