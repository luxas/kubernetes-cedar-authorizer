@name("Demo secret write policy")
permit (
    principal is k8s::User,
    action in [k8s::Action::"create", k8s::Action::"update"],
    resource is core::Secret
) when {
    principal.username == "e2e-alice" &&
    resource has request.v1.type &&
    resource.request.v1.type == "kubernetes.io/basic-auth"
};

@name("Demo secret read policy")
permit (
    principal is k8s::User,
    action in [k8s::Action::"list", k8s::Action::"watch"],
    resource is core::Secret
) when {
    principal.username == "e2e-alice" &&
    resource has stored.v1.type &&
    resource.stored.v1.type == "kubernetes.io/basic-auth"
};

@name("Demo configmap write policy")
permit (
    principal is k8s::User,
    action == k8s::Action::"create",
    resource is core::ConfigMap
) when {
    principal.username == "e2e-alice" &&
    resource has request.v1.metadata.labels.owner &&
    resource.request.v1.metadata.labels.owner == principal.username
};

@name("Demo configmap read policy")
permit (
    principal is k8s::User,
    action in [k8s::Action::"list", k8s::Action::"watch"],
    resource is core::ConfigMap
) when {
    principal.username == "e2e-alice" &&
    resource has stored.v1.metadata.labels.owner &&
    resource.stored.v1.metadata.labels.owner == principal.username
};
