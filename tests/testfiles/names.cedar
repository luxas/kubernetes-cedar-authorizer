// Policies that read the name or the namespace of the resource, on the generated schema. There the name is a string
// and the namespace is the entity k8s::Namespace; the webhook knows the namespace's name only as the id of that
// entity, so `resource.namespace.name` is unknown and a permit on it does not allow.

// e2e-name-reader may get the configmap cm-1.
permit (
    principal is k8s::User,
    action == k8s::Action::"get",
    resource is core::configmaps
) when {
    principal.username == "e2e-name-reader" &&
    resource.name == "cm-1"
};

// e2e-namespace-reader may get the configmaps of the namespace e2e-ns.
permit (
    principal is k8s::User,
    action == k8s::Action::"get",
    resource is core::configmaps
) when {
    principal.username == "e2e-namespace-reader" &&
    resource has namespace &&
    resource.namespace.name == "e2e-ns"
};

// e2e-name-forbidden may get every configmap but cm-1.
permit (
    principal is k8s::User,
    action == k8s::Action::"get",
    resource is core::configmaps
) when {
    principal.username == "e2e-name-forbidden"
};

forbid (
    principal is k8s::User,
    action == k8s::Action::"get",
    resource is core::configmaps
) when {
    principal.username == "e2e-name-forbidden" &&
    resource.name == "cm-1"
};

// e2e-namespace-forbidden may get every configmap but those of the namespace e2e-ns.
permit (
    principal is k8s::User,
    action == k8s::Action::"get",
    resource is core::configmaps
) when {
    principal.username == "e2e-namespace-forbidden"
};

forbid (
    principal is k8s::User,
    action == k8s::Action::"get",
    resource is core::configmaps
) when {
    principal.username == "e2e-namespace-forbidden" &&
    resource has namespace &&
    resource.namespace.name == "e2e-ns"
};
