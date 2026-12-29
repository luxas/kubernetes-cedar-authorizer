// A node may watch the pods scheduled on it, which a field selector on spec.nodeName states.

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

permit (
    principal is k8s::Node,
    action == k8s::Action::"watch",
    resource is core::pods
)
when { resource has stored.v1.spec.nodeName && resource.stored.v1.spec.nodeName == principal.nodeName };
