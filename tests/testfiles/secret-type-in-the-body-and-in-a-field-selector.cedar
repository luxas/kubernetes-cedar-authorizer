// The demo of the README for secrets: alice may create a secret of type basic-auth, and list and watch
// only the secrets of that type, with a field selector.

@name("Demo secret write policy")
permit (
    principal is k8s::User,
    action in [k8s::Action::"create", k8s::Action::"update"],
    resource is core::secrets
) when {
    principal.username == "e2e-alice" &&
    resource has request.v1.type &&
    resource.request.v1.type == "kubernetes.io/basic-auth"
};

@name("Demo secret read policy")
permit (
    principal is k8s::User,
    action in [k8s::Action::"list", k8s::Action::"watch"],
    resource is core::secrets
) when {
    principal.username == "e2e-alice" &&
    resource has stored.v1.type &&
    resource.stored.v1.type == "kubernetes.io/basic-auth"
};
