// A forbid is NoOpinion, not Deny, so that the RBAC authorizer after the webhook decides.

// A forbid. It is NoOpinion, not Deny: the RBAC authorizer after this one decides (case rbac-forbid-is-no-opinion-rbac-grant-allows).
forbid(
    principal is k8s::User,
    action,
    resource is core::configmaps
) when {
    principal.username == "e2e-denied"
};
