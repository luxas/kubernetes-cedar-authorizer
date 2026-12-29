// update pods/status: the entity of the type core::pods_status, whose version is V1PodStatus.

// update pods/status: the entity of the type core::pods_status, whose version is V1PodStatus, not V1Pod.
permit(
    principal is k8s::User,
    action == k8s::Action::"update",
    resource is core::pods_status
) when {
    principal.username == "e2e-status-updater"
};
