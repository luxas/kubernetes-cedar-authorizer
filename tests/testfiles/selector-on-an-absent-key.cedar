// A selector on a key that an object may not have: scheduledwatch may watch the pods that have a node
// name.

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

// scheduledwatch may watch the pods that are scheduled: the ones that have a node name (cases scheduledwatch-*).
permit (
    principal is k8s::User,
    action == k8s::Action::"watch",
    resource is core::pods
)
when { principal.username == "scheduledwatch" && resource has stored.v1.spec.nodeName };
