// Constrained impersonation of groups: a condition on the impersonated user (context.impersonatedPrincipal).

// oidc-front-proxy group members can impersonate groups with the oidc: prefix, but only if the impersonated user also has the oidc: prefix
permit (
    principal is k8s::User,
    action == k8s::Action::"constrainedimpersonate",
    resource is io::k8s::authentication::groups
) when {
    principal.groups.contains("oidc-front-proxy") &&
    resource.name like "oidc:*" &&
    context.impersonatedPrincipal.username like "oidc:*"
};
