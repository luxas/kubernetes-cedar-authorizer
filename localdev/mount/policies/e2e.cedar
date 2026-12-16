@id("demo-secret-write")
permit (
    principal is k8s::User,
    action in [k8s::Action::"create", k8s::Action::"update"],
    resource is core::Secret
) when {
    principal.username == "alice" &&
    resource has request && resource.request has v1 && resource.request.v1 has type &&
    resource.request.v1.type == "kubernetes.io/basic-auth"
};

// alice can list and watch the basic-auth secrets: a read is allowed only if every secret it can return is
@id("demo-secret-read")
permit (
    principal is k8s::User,
    action in [k8s::Action::"list", k8s::Action::"watch"],
    resource is core::Secret
) when {
    principal.username == "alice" &&
    resource has stored && resource.stored has v1 && resource.stored.v1 has type &&
    resource.stored.v1.type == "kubernetes.io/basic-auth"
};

@id("demo-configmap-write")
permit (
    principal is k8s::User,
    action == k8s::Action::"create",
    resource is core::ConfigMap
) when {
    principal.username == "alice" &&
    resource has request && resource.request has v1 && resource.request.v1 has metadata &&
    resource.request.v1.metadata has labels && resource.request.v1.metadata.labels has owner &&
    resource.request.v1.metadata.labels.owner == principal.username
};
