// Impersonation: members of oidc-front-proxy may impersonate the users oidc:*, and (constrained) the
// groups oidc:* of such a user.

// oidc-front-proxy group members can impersonate users with the oidc: prefix
permit (
    principal is k8s::User,
    action in [k8s::Action::"constrainedimpersonate", k8s::Action::"impersonate"],
    resource is io::k8s::authentication::users
) when {
    principal.groups.contains("oidc-front-proxy") &&
    resource.name like "oidc:*"
};

// Unconditional Allow.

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

// CEL Condition: request.user.username.startsWith("oidc:")
