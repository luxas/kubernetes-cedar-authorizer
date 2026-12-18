// A service with the label team may be created: the object, whose targetPort is an int-or-string, is read at
// /conditionsreview as the schema types it.
permit (
  principal is k8s::User,
  action == k8s::Action::"create",
  resource is core::services
)
when
{
  principal.username == "e2e-w12" &&
  resource has request.metadata.labels &&
  resource.request.metadata.labels.hasTag("team")
};
