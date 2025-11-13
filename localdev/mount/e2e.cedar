@name("Demo secret policy")
permit (
    principal is k8s::User,
    action in [k8s::Action::"create", k8s::Action::"update"],
    resource is core::secrets
) when {
    principal.username == "micahhausler" &&
    resource has request.v1.type &&
    resource.request.v1.type == "kubernetes.io/tls"
};

@name("Demo secret read policy")
permit (
    principal is k8s::User,
    action in [k8s::Action::"list", k8s::Action::"watch"],
    resource is core::secrets
) when {
    principal.username == "micahhausler" &&
    resource has stored.v1.type &&
    resource.stored.v1.type == "kubernetes.io/tls"
};

@name("Demo ABAC policy")
permit (
    principal is k8s::User,
    action == k8s::Action::"create",
    resource is core::configmaps
) when {
    principal.username == "micahhausler" &&
    resource has request.metadata.labels &&
    resource.request.metadata.labels.hasTag("owner") &&
    resource.request.metadata.labels.getTag("owner") == principal.username
};

@name("Demo ABAC policy")
permit (
    principal is k8s::User,
    action in [k8s::Action::"list", k8s::Action::"watch"],
    resource is core::configmaps
) when {
    principal.username == "micahhausler" &&
    resource has stored.metadata.labels &&
    resource.stored.metadata.labels.hasTag("owner") &&
    resource.stored.metadata.labels.getTag("owner") == principal.username
};