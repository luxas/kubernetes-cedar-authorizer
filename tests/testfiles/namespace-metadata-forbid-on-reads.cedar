// A forbid on the metadata of the Namespace (resource.namespaceMetadata) applies to reads too. A read is not given
// the Namespace, so the read is NoOpinion in every namespace, never Allow past the forbid.
// e2e-nsmeta-reader and e2e-nsmeta-free may read configmaps; e2e-nsmeta-reader not in a namespace with the label
// locked.
permit (
  principal is k8s::User,
  action in
    [k8s::Action::"get",
     k8s::Action::"list",
     k8s::Action::"watch",
     k8s::Action::"deletecollection"],
  resource is core::configmaps
)
when { ["e2e-nsmeta-reader", "e2e-nsmeta-free"].contains(principal.username) };

forbid (
  principal is k8s::User,
  action,
  resource is core::configmaps
)
when
{
  principal.username == "e2e-nsmeta-reader" &&
  resource has namespaceMetadata.labels &&
  resource.namespaceMetadata.labels.hasTag("locked")
};
