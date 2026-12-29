// Grants to groups, without conditions: members of cm-readers may get and list configmaps, members of
// cm-deleters may delete them.

// Members of cm-readers can read configmaps.
permit(
    principal is k8s::User,
    action in [k8s::Action::"get", k8s::Action::"list"],
    resource is core::configmaps
) when {
    principal.groups.contains("cm-readers")
};

// Members of cm-deleters can delete configmaps.
permit(
    principal is k8s::User,
    action == k8s::Action::"delete",
    resource is core::configmaps
) when {
    principal.groups.contains("cm-deleters")
};
