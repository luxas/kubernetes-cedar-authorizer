// A subresource as its own entity type: e2e-token-requester may create serviceaccounts/token.

// A subresource has its own entity type, resource_subresource (case rbac-subresource-token-create-allowed).
permit(
    principal is k8s::User,
    action == k8s::Action::"create",
    resource is core::serviceaccounts_token
) when {
    principal.username == "e2e-token-requester"
};
