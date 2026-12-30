// Impersonation: members of oidc-front-proxy may impersonate the users oidc:*.

// oidc-front-proxy group members can impersonate users with the oidc: prefix
permit (
    principal is k8s::User,
    action == k8s::Action::"impersonate",
    resource is io::k8s::authentication::users
) when {
    principal.groups.contains("oidc-front-proxy") &&
    resource.name like "oidc:*"
};
