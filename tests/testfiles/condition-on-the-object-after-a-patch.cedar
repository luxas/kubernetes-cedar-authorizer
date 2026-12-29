// A condition on the object of an update, and of a patch (the object after the patch); the stored
// object is not read.

// Update or patch a configmap when the object of the request (for a patch: the object after the patch) has data
// team equal to the user name. The stored object is not read.
permit(
    principal is k8s::User,
    action in [k8s::Action::"update", k8s::Action::"patch"],
    resource is core::configmaps
) when {
    principal.groups.contains("writers") &&
    resource has request.v1.data &&
    resource.request.v1.data.hasTag("team") &&
    resource.request.v1.data.getTag("team") == principal.username
};
