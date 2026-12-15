// Conditions on the request body and on the stored object, on scalar fields: secret.type.
// (A condition on a map key, such as labels or data, needs has(map['key']) in CEL, which is not valid CEL.)

// Create a secret of type Opaque.
permit(
    principal is k8s::User,
    action == k8s::Action::"create",
    resource is core::secrets
) when {
    principal.groups.contains("writers") &&
    resource has request.v1.type &&
    resource.request.v1.type == "Opaque"
};

// Update a secret only when the stored object has type Opaque.
permit(
    principal is k8s::User,
    action == k8s::Action::"update",
    resource is core::secrets
) when {
    principal.groups.contains("writers") &&
    resource has stored.v1.type &&
    resource.stored.v1.type == "Opaque"
};

// Delete a secret only when the stored object is not of type basic-auth.
permit(
    principal is k8s::User,
    action == k8s::Action::"delete",
    resource is core::secrets
) when {
    principal.groups.contains("writers") &&
    resource has stored.v1.type &&
    resource.stored.v1.type != "kubernetes.io/basic-auth"
};

// Not here: a forbid with a condition on the request body. The CEL translation of the old core fails
// on it ("unexpected internal error compiling expression") and then fails every create (case
// cond-forbid-request-body, pending).
