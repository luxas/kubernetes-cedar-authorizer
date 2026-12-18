// Version `*`: a forbid on the stored object that a deletecollection, a list or a watch selects, and a forbid on the
// metadata of the Namespace of a write, apply as they do in an exact version.
// e2e-any-reader may delete, list and watch the configmaps, but not those with the label frozen.
permit (
  principal is k8s::User,
  action in
    [k8s::Action::"deletecollection",
     k8s::Action::"list",
     k8s::Action::"watch"],
  resource is core::configmaps
)
when { principal.username == "e2e-any-reader" };

forbid (
  principal is k8s::User,
  action in
    [k8s::Action::"deletecollection",
     k8s::Action::"list",
     k8s::Action::"watch"],
  resource is core::configmaps
)
when
{
  principal.username == "e2e-any-reader" &&
  resource has stored.metadata.labels &&
  resource.stored.metadata.labels.hasTag("frozen")
};

// e2e-any-ns-writer may create configmaps, but not in a Namespace with the label locked.
permit (
  principal is k8s::User,
  action == k8s::Action::"create",
  resource is core::configmaps
)
when { principal.username == "e2e-any-ns-writer" };

forbid (
  principal is k8s::User,
  action == k8s::Action::"create",
  resource is core::configmaps
)
when
{
  principal.username == "e2e-any-ns-writer" &&
  resource has namespaceMetadata.labels &&
  resource.namespaceMetadata.labels.hasTag("locked")
};
