// Prefix matching on the user name: the users e2e-ci-* may get configmaps.

// Prefix matching on the user name.
permit(
    principal is k8s::User,
    action == k8s::Action::"get",
    resource is core::configmaps
) when {
    principal.username like "e2e-ci-*"
};
