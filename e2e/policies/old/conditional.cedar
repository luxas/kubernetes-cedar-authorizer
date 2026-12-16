// Conditions on the request body and on the stored object, on scalar fields: secret.type.
// (No policy has a condition on a data key: the cases that need one are pending.)

// Create a secret of type Opaque.
permit(
    principal is k8s::User,
    action == k8s::Action::"create",
    resource is core::Secret
) when {
    principal.groups.contains("writers") &&
    resource has request.v1.type &&
    resource.request.v1.type == "Opaque"
};

// Update a secret only when the stored object has type Opaque.
permit(
    principal is k8s::User,
    action == k8s::Action::"update",
    resource is core::Secret
) when {
    principal.groups.contains("writers") &&
    resource has stored.v1.type &&
    resource.stored.v1.type == "Opaque"
};

// Delete a secret only when the stored object is not of type basic-auth.
permit(
    principal is k8s::User,
    action == k8s::Action::"delete",
    resource is core::Secret
) when {
    principal.groups.contains("writers") &&
    resource has stored.v1.type &&
    resource.stored.v1.type != "kubernetes.io/basic-auth"
};

// Not here: a forbid with a condition on the request body (case cond-forbid-request-body, pending).
