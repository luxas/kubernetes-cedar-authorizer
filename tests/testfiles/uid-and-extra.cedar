// A user named by its uid and an extra value; the kind suite impersonates both.

// A user named by its uid and an extra value (cases rbac-uid-and-extra-*); the kind suite impersonates both.
permit(
    principal is k8s::User,
    action == k8s::Action::"get",
    resource is core::configmaps
) when {
    principal has uid &&
    principal.uid == "e2e-uid-1" &&
    principal.extra.hasTag("example.org/team") &&
    principal.extra.getTag("example.org/team").contains("e2e")
};
