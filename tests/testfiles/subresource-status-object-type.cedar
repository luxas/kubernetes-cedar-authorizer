// The schema types the object of pods/status as V1PodStatus, but the API server sends a whole Pod: a condition on
// the request object of pods/status would read the wrong shape.
permit (
  principal is k8s::User,
  action == k8s::Action::"update",
  resource is core::pods_status
)
when { principal.username == "e2e-status-phase" };

forbid (
  principal is k8s::User,
  action == k8s::Action::"update",
  resource is core::pods_status
)
when
{
  principal.username == "e2e-status-phase" &&
  resource has request &&
  resource.request has v1 &&
  resource.request.v1 has phase &&
  resource.request.v1.phase == "Succeeded"
};

permit (
  principal is k8s::User,
  action == k8s::Action::"update",
  resource is core::pods_status
)
when
{
  principal.username == "e2e-status-reader" &&
  resource has request &&
  resource.request has v1 &&
  resource.request.v1 has phase &&
  resource.request.v1.phase == "Running"
};

permit (
  principal is k8s::User,
  action,
  resource
)
when { principal.username == "e2e-status-stored" };

forbid (
  principal is k8s::User,
  action,
  resource is core::pods_status
)
when
{
  principal.username == "e2e-status-stored" &&
  resource has stored &&
  resource.stored has v1 &&
  resource.stored.v1 has phase &&
  resource.stored.v1.phase == "Succeeded"
};
