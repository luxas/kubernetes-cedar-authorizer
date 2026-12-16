// Policies without conditions on the request body: the guide's RBAC-like examples. They only use the
// principal, the action and the resource type.

// Members of cm-readers can read configmaps.
permit(
    principal is k8s::User,
    action in [k8s::Action::"get", k8s::Action::"list"],
    resource is core::configmaps
) when {
    principal.groups.contains("cm-readers")
};

// Prefix matching on the user name.
permit(
    principal is k8s::User,
    action == k8s::Action::"get",
    resource is core::configmaps
) when {
    principal.username like "e2e-ci-*"
};

// A subresource.
permit(
    principal is k8s::User,
    action == k8s::Action::"create",
    resource is core::serviceaccounts_token
) when {
    principal.username == "e2e-token-requester"
};

// A forbid. It is NoOpinion, not Deny: the RBAC authorizer after this one decides (case rbac-forbid-is-no-opinion-rbac-grant-allows).
forbid(
    principal is k8s::User,
    action,
    resource is core::configmaps
) when {
    principal.username == "e2e-denied"
};

// Members of cm-deleters can delete configmaps.
permit(
    principal is k8s::User,
    action == k8s::Action::"delete",
    resource is core::configmaps
) when {
    principal.groups.contains("cm-deleters")
};
