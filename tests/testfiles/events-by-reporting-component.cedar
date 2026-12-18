// A field selector with an empty value selects the objects without the field and those whose field is present and
// "", as Go reads it: an Event keeps its reportingComponent "" (Kubernetes writes it without omitempty).
// e2e-event-reader may read the events, but not those with an empty reportingComponent.
permit (
  principal is k8s::User,
  action in
    [k8s::Action::"deletecollection",
     k8s::Action::"list",
     k8s::Action::"watch"],
  resource is core::events
)
when { principal.username == "e2e-event-reader" };

forbid (
  principal is k8s::User,
  action,
  resource is core::events
)
when
{
  principal.username == "e2e-event-reader" &&
  resource has stored.v1.reportingComponent &&
  resource.stored.v1.reportingComponent == ""
};

// e2e-event-has-reader may read the events, but not those that have a reportingComponent at all.
permit (
  principal is k8s::User,
  action in
    [k8s::Action::"deletecollection",
     k8s::Action::"list",
     k8s::Action::"watch"],
  resource is core::events
)
when { principal.username == "e2e-event-has-reader" };

forbid (
  principal is k8s::User,
  action,
  resource is core::events
)
when
{
  principal.username == "e2e-event-has-reader" &&
  resource has stored.v1.reportingComponent
};
