// A condition on the stored object: a writer may update a secret that is stored with type Opaque,
// and delete one that is not of type basic-auth.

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
