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
