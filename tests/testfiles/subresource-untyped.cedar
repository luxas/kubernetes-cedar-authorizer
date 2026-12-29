// Subresources that the policies name as an untyped resource: create pods/status (create does not
// apply to core::pods_status), get pods/foo, and connect pods/exec (its versions are record types).

// create pods/status: create does not apply to core::pods_status (the schema has it for get, patch and update), so the
// request is authorized as an untyped resource.
permit(
    principal is k8s::User,
    action in [k8s::Action::"create", k8s::Action::"get"],
    resource
) when {
    principal.username == "e2e-create-user" &&
    resource.apiGroup == "" &&
    ["pods", "pods/status", "pods/foo"].contains(resource.resourceCombined) &&
    resource has namespace && resource.namespace == "e2e-ns" &&
    resource has name && resource.name == "p"
};

// connect pods/exec: its versions are record types (the exec options), not entity types, so the request is
// authorized as an untyped resource.
permit(
    principal is k8s::User,
    action == k8s::Action::"connect",
    resource
) when {
    principal.username == "e2e-exec-user" &&
    resource.apiGroup == "" &&
    resource.resourceCombined == "pods/exec" &&
    resource has namespace && resource.namespace == "e2e-ns" &&
    resource has name && resource.name == "p"
};
