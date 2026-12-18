// Writes in a version the schema does not declare (v3; the generated schema declares v1 for configmaps). The object
// shows apiVersion, kind and metadata in every version, and its typed version only in a declared one, so the
// version alone never denies: a policy that reads no field of the object answers as in v1, and one that reads
// request.v1 does not find it.

// e2e-version-any may create every configmap.
permit (
    principal is k8s::User,
    action == k8s::Action::"create",
    resource is core::configmaps
) when {
    principal.username == "e2e-version-any"
};

// e2e-version-data may create a configmap whose data has the key "team".
permit (
    principal is k8s::User,
    action == k8s::Action::"create",
    resource is core::configmaps
) when {
    principal.username == "e2e-version-data" &&
    resource has request.v1.data &&
    resource.request.v1.data.hasTag("team")
};

// e2e-version-labels may create a configmap with the label "team".
permit (
    principal is k8s::User,
    action == k8s::Action::"create",
    resource is core::configmaps
) when {
    principal.username == "e2e-version-labels" &&
    resource has request.metadata.labels &&
    resource.request.metadata.labels.hasTag("team")
};

// e2e-version-frozen may create every configmap but one with the label "frozen".
permit (
    principal is k8s::User,
    action == k8s::Action::"create",
    resource is core::configmaps
) when {
    principal.username == "e2e-version-frozen"
};

forbid (
    principal is k8s::User,
    action == k8s::Action::"create",
    resource is core::configmaps
) when {
    principal.username == "e2e-version-frozen" &&
    resource has request.metadata.labels &&
    resource.request.metadata.labels.hasTag("frozen")
};

// e2e-version-danger may create every configmap but one whose data has the key "danger".
permit (
    principal is k8s::User,
    action == k8s::Action::"create",
    resource is core::configmaps
) when {
    principal.username == "e2e-version-danger"
};

forbid (
    principal is k8s::User,
    action == k8s::Action::"create",
    resource is core::configmaps
) when {
    principal.username == "e2e-version-danger" &&
    resource has request.v1.data &&
    resource.request.v1.data.hasTag("danger")
};

// e2e-version-lister may list the configmaps with the label "team": decided from the label selector of the list.
permit (
    principal is k8s::User,
    action == k8s::Action::"list",
    resource is core::configmaps
) when {
    principal.username == "e2e-version-lister" &&
    resource has stored &&
    resource.stored.metadata.labels.hasTag("team")
};

// e2e-version-stored-frozen may update every configmap but one whose stored object has the label "frozen".
permit (
    principal is k8s::User,
    action == k8s::Action::"update",
    resource is core::configmaps
) when {
    principal.username == "e2e-version-stored-frozen"
};

forbid (
    principal is k8s::User,
    action == k8s::Action::"update",
    resource is core::configmaps
) when {
    principal.username == "e2e-version-stored-frozen" &&
    resource has stored &&
    resource.stored.metadata.labels.hasTag("frozen")
};

// e2e-version-stored-frozen-deleter may delete every configmap but one whose stored object has the label "frozen".
permit (
    principal is k8s::User,
    action == k8s::Action::"delete",
    resource is core::configmaps
) when {
    principal.username == "e2e-version-stored-frozen-deleter"
};

forbid (
    principal is k8s::User,
    action == k8s::Action::"delete",
    resource is core::configmaps
) when {
    principal.username == "e2e-version-stored-frozen-deleter" &&
    resource has stored &&
    resource.stored.metadata.labels.hasTag("frozen")
};

// e2e-version-lister-danger may list the configmaps with the label "team", but not one whose data has the key
// "danger". A list in any version (*) may return the objects in v1, so the forbid applies there too.
permit (
    principal is k8s::User,
    action == k8s::Action::"list",
    resource is core::configmaps
) when {
    principal.username == "e2e-version-lister-danger" &&
    resource has stored &&
    resource.stored.metadata.labels.hasTag("team")
};

// e2e-version-reader-danger may list every configmap but one whose data has the key "danger".
permit (
    principal is k8s::User,
    action == k8s::Action::"list",
    resource is core::configmaps
) when {
    principal.username == "e2e-version-reader-danger"
};

forbid (
    principal is k8s::User,
    action == k8s::Action::"list",
    resource is core::configmaps
) when {
    (principal.username == "e2e-version-lister-danger" || principal.username == "e2e-version-reader-danger") &&
    resource has stored.v1.data &&
    resource.stored.v1.data.hasTag("danger")
};

// e2e-version-getter may get every configmap; e2e-version-getter-danger too, but not one whose stored data has the
// key "danger": a get is a read of the stored object.
permit (
    principal is k8s::User,
    action == k8s::Action::"get",
    resource is core::configmaps
) when {
    principal.username == "e2e-version-getter" || principal.username == "e2e-version-getter-danger"
};

forbid (
    principal is k8s::User,
    action == k8s::Action::"get",
    resource is core::configmaps
) when {
    principal.username == "e2e-version-getter-danger" &&
    resource has stored.v1.data &&
    resource.stored.v1.data.hasTag("danger")
};
