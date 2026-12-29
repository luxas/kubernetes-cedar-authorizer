// admin and superadmin may do anything, and a forbid on the namespace supersecret that excepts
// superadmin: the forbid makes every request of admin that may reach supersecret NoOpinion.

permit (
    principal is k8s::User,
    action,
    resource
)
// Even though the have this weird residual in the beginning (whenever namespace=*), the principals should be allowed to perform */*
when { ["admin", "superadmin"].contains(principal.username) };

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
