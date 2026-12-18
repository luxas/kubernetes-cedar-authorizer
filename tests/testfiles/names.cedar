// Policies that read the name or the namespace of the resource, on the generated schema. There the name is a string
// and the namespace is the entity k8s::Namespace; at authorization the webhook knows the namespace's name only as
// the id of that entity, so `resource.namespace.name` is unknown: a permit on it does not allow a read, and a write
// is conditional on it, evaluated on the Namespace of the write (looked up at /conditionsreview, or the API
// server's namespaceObject).

// e2e-name-reader may get the configmap cm-1.
permit (
    principal is k8s::User,
    action == k8s::Action::"get",
    resource is core::configmaps
) when {
    principal.username == "e2e-name-reader" &&
    resource.name == "cm-1"
};

// e2e-namespace-reader may get the configmaps of the namespace e2e-ns.
permit (
    principal is k8s::User,
    action == k8s::Action::"get",
    resource is core::configmaps
) when {
    principal.username == "e2e-namespace-reader" &&
    resource has namespace &&
    resource.namespace.name == "e2e-ns"
};

// e2e-name-forbidden may get every configmap but cm-1.
permit (
    principal is k8s::User,
    action == k8s::Action::"get",
    resource is core::configmaps
) when {
    principal.username == "e2e-name-forbidden"
};

forbid (
    principal is k8s::User,
    action == k8s::Action::"get",
    resource is core::configmaps
) when {
    principal.username == "e2e-name-forbidden" &&
    resource.name == "cm-1"
};

// e2e-namespace-forbidden may get every configmap but those of the namespace e2e-ns.
permit (
    principal is k8s::User,
    action == k8s::Action::"get",
    resource is core::configmaps
) when {
    principal.username == "e2e-namespace-forbidden"
};

forbid (
    principal is k8s::User,
    action == k8s::Action::"get",
    resource is core::configmaps
) when {
    principal.username == "e2e-namespace-forbidden" &&
    resource has namespace &&
    resource.namespace.name == "e2e-ns"
};

// e2e-namespace-equal may get the configmaps of the namespace e2e-ns, named as the entity it is on this schema.
permit (
    principal is k8s::User,
    action == k8s::Action::"get",
    resource is core::configmaps
) when {
    principal.username == "e2e-namespace-equal" &&
    resource has namespace &&
    resource.namespace == k8s::Namespace::"e2e-ns"
};

// e2e-namespace-in may get the configmaps in the namespace e2e-ns.
permit (
    principal is k8s::User,
    action == k8s::Action::"get",
    resource is core::configmaps
) when {
    principal.username == "e2e-namespace-in" &&
    resource has namespace &&
    resource.namespace in k8s::Namespace::"e2e-ns"
};

// e2e-namespace-lister may list the configmaps of the namespace e2e-ns: a list across namespaces is allowed only
// when its field selector selects that namespace.
permit (
    principal is k8s::User,
    action == k8s::Action::"list",
    resource is core::configmaps
) when {
    principal.username == "e2e-namespace-lister" &&
    resource.namespace == k8s::Namespace::"e2e-ns"
};

// e2e-namespace-excluder may list the configmaps of every namespace but kube-system: a list is allowed when its field
// selector leaves that namespace out.
permit (
    principal is k8s::User,
    action == k8s::Action::"list",
    resource is core::configmaps
) when {
    principal.username == "e2e-namespace-excluder" &&
    resource.namespace != k8s::Namespace::"kube-system"
};

// e2e-namespace-writer may create configmaps in a namespace named e2e-ns: on a write, a condition on the name of the
// namespace entity.
permit (
    principal is k8s::User,
    action == k8s::Action::"create",
    resource is core::configmaps
) when {
    principal.username == "e2e-namespace-writer" &&
    resource has namespace &&
    resource.namespace.name == "e2e-ns"
};

// e2e-namespace-write-forbidden may create every configmap but those of a namespace named e2e-ns: on a write, the
// forbid is a condition on the name of the namespace entity.
permit (
    principal is k8s::User,
    action == k8s::Action::"create",
    resource is core::configmaps
) when {
    principal.username == "e2e-namespace-write-forbidden"
};

forbid (
    principal is k8s::User,
    action == k8s::Action::"create",
    resource is core::configmaps
) when {
    principal.username == "e2e-namespace-write-forbidden" &&
    resource has namespace &&
    resource.namespace.name == "e2e-ns"
};

// e2e-fixed-entity-writer may create configmaps when an attribute of a fixed entity holds. The webhook knows only the
// id of such an entity, so a write whose condition reads it is NoOpinion.
permit (
    principal is k8s::User,
    action == k8s::Action::"create",
    resource is core::configmaps
) when {
    principal.username == "e2e-fixed-entity-writer" &&
    k8s::User::"alice".username == "alice"
};

// e2e-if-entity-forbidden may create every configmap but where a forbid reads a fixed namespace entity through an
// `if`: the same rule, so the write is NoOpinion.
permit (
    principal is k8s::User,
    action == k8s::Action::"create",
    resource is core::configmaps
) when {
    principal.username == "e2e-if-entity-forbidden"
};

forbid (
    principal is k8s::User,
    action == k8s::Action::"create",
    resource is core::configmaps
) when {
    principal.username == "e2e-if-entity-forbidden" &&
    resource has request &&
    (if resource.request.metadata.labels.hasTag("k") then k8s::Namespace::"other" else k8s::Namespace::"another")
        has metadata
};

// e2e-node-lister may list the nodes that have the label pool: decided from the label selector of the list. Nodes
// have no namespace, so a namespace in the field selector does not enter the decision.
permit (
    principal is k8s::User,
    action == k8s::Action::"list",
    resource is core::nodes
) when {
    principal.username == "e2e-node-lister" &&
    resource has stored &&
    resource.stored.metadata.labels.hasTag("pool")
};

// e2e-if-namespace-forbidden may create every configmap but where a forbid reads the namespace of the write through
// an `if`: the conditions review looks the Namespace up, which has metadata, so the forbid applies.
permit (
    principal is k8s::User,
    action == k8s::Action::"create",
    resource is core::configmaps
) when {
    principal.username == "e2e-if-namespace-forbidden"
};

forbid (
    principal is k8s::User,
    action == k8s::Action::"create",
    resource is core::configmaps
) when {
    principal.username == "e2e-if-namespace-forbidden" &&
    resource has request &&
    (if resource.request.metadata.labels.hasTag("k") then resource.namespace else resource.namespace) has metadata
};
